//! Visible beta adoption/rollback, with every filesystem operation on a worker.
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
#[derive(Default)]
pub struct Panel {
    root: PathBuf,
    rx: Option<mpsc::Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    state: State,
    status: String,
    working: bool,
    ready: bool,
    snapshot: Option<crate::library_cache::Snapshot>,
}
#[derive(Default)]
struct State {
    active: bool,
    activation_issue: Option<String>,
    backup: Option<PathBuf>,
    requested: bool,
    backup_parent: Option<PathBuf>,
}
enum Event {
    State(Result<State, String>),
    Progress(String),
    Done(Result<(String, Box<crate::library_cache::Snapshot>), String>),
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
fn pointer(root: &Path) -> PathBuf {
    root.join("ampdj/permanent-id-beta.json")
}
fn request(root: &Path) -> PathBuf {
    root.join(".amp-permanent-ids-request.json")
}
fn consume_request(root: &Path, rollback: bool) -> Result<(), String> {
    if !rollback {
        // Recheck after status inspection, before consuming queued intent or hashing.
        amp_core::song_registry::validate_activation_scope(root)?;
    }
    match std::fs::remove_file(request(root)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
fn read(root: &Path) -> Result<State, String> {
    let marker: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("ampdj/library.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let trial = if pointer(root).exists() {
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(pointer(root)).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?
    } else {
        serde_json::Value::Null
    };
    let pending = if request(root).exists() {
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(request(root)).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?
    } else {
        serde_json::Value::Null
    };
    if !trial.is_null() && (trial["version"] != 1 || trial["library_id"] != marker["id"]) {
        return Err("Saved rollback belongs to another library".into());
    }
    let requested =
        pending["version"] == 1 && pending["library_id"] == marker["id"] && marker["version"] != 3;
    Ok(State {
        active: marker["version"] == 3,
        activation_issue: if marker["version"] == 3 {
            None
        } else {
            amp_core::song_registry::validate_activation_scope(root).err()
        },
        backup: trial["backup"].as_str().map(PathBuf::from),
        requested,
        backup_parent: pending["backup_parent"].as_str().map(PathBuf::from),
    })
}
impl Panel {
    pub fn library_changed(&mut self) {
        if !self.working {
            self.root = PathBuf::new();
            self.ready = false;
            self.rx = None;
        }
    }
    pub fn busy(&self) -> bool {
        self.working
    }
    fn inspect(&mut self, ctx: &egui::Context, root: &Path) {
        self.root = root.into();
        self.state = State::default();
        self.ready = false;
        let root = root.to_path_buf();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Event::State(read(&root)));
            ctx.request_repaint();
        });
    }
    fn start(&mut self, ctx: &egui::Context, rollback: bool) {
        let root = self.root.clone();
        let backup = self.state.backup.clone();
        let parent = self.state.backup_parent.clone().unwrap_or_else(|| {
            root.parent()
                .unwrap_or(&root)
                .join(".ampverse-library-backups")
        });
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.working = true;
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        let ctx = ctx.clone();
        self.status = if rollback {
            "Saving current library data before rollback…"
        } else {
            "Backing up library data before enabling permanent IDs…"
        }
        .into();
        std::thread::spawn(move || {
            let result = (|| {
                // Consume a queued request once. Failure/cancel requires an explicit retry.
                consume_request(&root, rollback)?;
                if rollback {
                    let safety = amp_core::song_registry::rollback_library(
                        &root,
                        &backup.ok_or("No rollback backup is saved")?,
                    )?;
                    return Ok(format!(
                        "Path IDs restored. Later library edits are preserved in {}",
                        safety.path.display()
                    ));
                }
                let plan = amp_core::song_registry::prepare_scan(&root, |p| {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Canceled; backup retained".into());
                    }
                    if p.completed % 32 == 0 {
                        let _ = tx.send(Event::Progress(format!(
                            "Preparing permanent song IDs · {}/{}",
                            p.completed, p.total
                        )));
                        ctx.request_repaint();
                    }
                    Ok(())
                })?
                .into_preparation_migration(&amp_core::coordination::device_id()?)?;
                let stage = plan.stage(|_| {
                    if cancel.load(Ordering::Relaxed) {
                        Err("Canceled; backup retained".into())
                    } else {
                        Ok(())
                    }
                })?;
                let saved = stage.activate_with_backup(
                    &plan,
                    &parent,
                    |_| {
                        if cancel.load(Ordering::Relaxed) {
                            Err("Canceled; original authority retained".into())
                        } else {
                            Ok(())
                        }
                    },
                    |done, total| {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("Canceled; original authority retained".into());
                        }
                        if done % 32 == 0 || done == total {
                            let _ = tx.send(Event::Progress(format!(
                                "Backing up library data · {done}/{total}"
                            )));
                            ctx.request_repaint();
                        }
                        Ok(())
                    },
                )?;
                if request(&root).exists() {
                    std::fs::remove_file(request(&root)).map_err(|e| e.to_string())?;
                }
                Ok(format!(
                    "Permanent song IDs enabled. Rollback backup: {}",
                    saved.path.display()
                ))
            })()
            .and_then(|message| {
                crate::library_cache::remember_authority(&root)?;
                crate::library_cache::scan(&root).map(|snapshot| {
                    let message = match crate::library_cache::save(&root, &snapshot) {
                        Ok(()) => message,
                        Err(error) => format!("{message}. Startup cache not saved: {error}"),
                    };
                    (message, Box::new(snapshot))
                })
            });
            let _ = tx.send(Event::Done(result));
            ctx.request_repaint();
        });
    }
    /// Called for every tab so an owner's queued activation can run when idle.
    /// Returns true only after a completed explicit data operation needs reload.
    pub fn tick(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        blocked: bool,
    ) -> Option<crate::library_cache::Snapshot> {
        if root.as_os_str().is_empty() {
            return None;
        }
        if self.root != root && !self.working {
            self.inspect(ctx, root);
        }
        let mut done = false;
        let mut inspected = false;
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                match event {
                    Event::State(result) => match result {
                        Ok(state) => {
                            self.state = state;
                            self.ready = true;
                            inspected = true;
                        }
                        Err(error) => {
                            self.status = error;
                            inspected = true;
                        }
                    },
                    Event::Progress(status) => self.status = status,
                    Event::Done(result) => {
                        self.working = false;
                        match result {
                            Ok((status, snapshot)) => {
                                self.status = status;
                                self.snapshot = Some(*snapshot);
                            }
                            Err(e) => self.status = format!("Library change stopped: {e}"),
                        };
                        done = true;
                    }
                }
            }
        }
        if inspected {
            self.rx = None;
        }
        if done {
            self.state.requested = false;
            self.rx = None;
            self.inspect(ctx, root);
            return self.snapshot.take();
        }
        if self.state.requested
            && self.state.activation_issue.is_none()
            && !blocked
            && !self.working
        {
            self.state.requested = false;
            self.start(ctx, false);
        }
        None
    }
    pub fn show(&mut self, ui: &mut egui::Ui, blocked: bool) {
        let admitted = !blocked && self.ready && self.rx.is_none();
        ui.group(|ui| {
            ui.strong("Permanent song IDs · beta");
            ui.label(if self.state.active {
                "Songs stay linked when files move or are renamed."
            } else {
                "Keep playlists and cues linked when files move. A complete library-data backup is saved first."
            });
            if self.working {
                ui.spinner();
                ui.label(&self.status);
                if ui.button("Cancel after current step").clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            } else {
                if !self.ready && self.rx.is_none() && ui.button("Retry library status").clicked() {
                    self.inspect(ui.ctx(), &self.root.clone());
                }
                ui.horizontal_wrapped(|ui| {
                    if !self.state.active && ui.add_enabled(admitted && self.state.activation_issue.is_none(),egui::Button::new("Back up and enable permanent IDs")).clicked() {
                        self.start(ui.ctx(), false);
                    }
                    if self.state.backup.is_some() && ui.add_enabled(admitted,egui::Button::new("Roll back to path IDs")).clicked() {
                        self.start(ui.ctx(), true);
                    }
                });
                if let Some(issue) = &self.state.activation_issue {
                    ui.colored_label(crate::ORANGE, issue);
                    ui.weak("Your library and additional music sources stay available. No migration has started.");
                }
                if blocked {
                    ui.weak("Available when playback, analysis and library loading are idle.");
                }
                if let Some(path) = &self.state.backup {
                    ui.weak(format!("Pre-activation backup: {}",path.display()));
                    ui.weak("Rollback restores that snapshot. Later library edits are saved separately first.");
                }
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_library_is_not_queued_and_foreign_request_is_ignored() {
        let temp = tempfile::tempdir().unwrap();
        amp_core::coordination::library_id(temp.path()).unwrap();
        assert!(!read(temp.path()).unwrap().requested);
        std::fs::write(
            request(temp.path()),
            br#"{"version":1,"library_id":"other"}"#,
        )
        .unwrap();
        assert!(!read(temp.path()).unwrap().requested);
    }
    #[test]
    fn additional_source_issue_is_visible_before_any_audio_hashing_or_request_consumption() {
        let main = tempfile::tempdir().unwrap();
        let extra = tempfile::tempdir().unwrap();
        let song = extra.path().join("one.wav");
        std::fs::write(&song, b"source audio stays intact").unwrap();
        amp_core::music_sources::add_file(main.path(), &song).unwrap();
        let queued = br#"{"version":1,"library_id":"fixture"}"#;
        std::fs::write(request(main.path()), queued).unwrap();
        assert!(consume_request(main.path(), false).is_err());
        assert_eq!(std::fs::read(request(main.path())).unwrap(), queued);
        let state = read(main.path()).unwrap();
        assert!(!state.active);
        assert!(
            state
                .activation_issue
                .unwrap()
                .contains("Additional-source ownership")
        );
        assert!(!main.path().join("ampdj/song-registry.json").exists());
        assert!(!extra.path().join("ampdj/song-registry.json").exists());
        assert_eq!(std::fs::read(song).unwrap(), b"source audio stays intact");
    }
}
