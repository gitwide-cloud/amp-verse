//! Explicit original-file Library handoff; disk work never runs in the UI frame.
use std::{path::PathBuf, sync::mpsc};
pub struct Prepared {
    pub root: PathBuf,
    pub count: usize,
    pub sources: Vec<amp_core::music_sources::Source>,
    pub tracks: Vec<amp_core::Track>,
    pub unreadable: usize,
    pub playlist: Option<amp_core::playlist_import::Saved>,
    pub playlist_record: Option<amp_core::Playlist>,
}
type PlaylistChoices = Result<Vec<(PathBuf, amp_core::Playlist)>, String>;
#[derive(Default)]
pub struct Manager {
    pub source_view: crate::source_import_view::Manager,
    pending: Option<mpsc::Receiver<Result<Prepared, String>>>,
    chooser: Option<Chooser>,
    choices_rx: Option<mpsc::Receiver<PlaylistChoices>>,
    notice: Option<String>,
}
struct Chooser {
    root: PathBuf,
    paths: Vec<PathBuf>,
    name: String,
    existing: bool,
    index: usize,
    choices: Vec<(PathBuf, amp_core::Playlist)>,
    loading: bool,
    error: Option<String>,
}
impl Manager {
    pub fn offer_playlist(
        &mut self,
        root: PathBuf,
        paths: Vec<PathBuf>,
        name: String,
        ctx: eframe::egui::Context,
    ) -> Result<(), String> {
        if self.chooser.is_some() || self.pending.is_some() {
            return Err("Finish the current import before choosing another playlist.".into());
        }
        if paths.is_empty() || paths.len() > 1000 {
            return Err("Choose 1–1000 downloaded songs.".into());
        }
        let list_root = root.clone();
        let (send, receive) = mpsc::channel();
        self.choices_rx = Some(receive);
        std::thread::spawn(move || {
            let result = (|| {
                amp_core::catalog_db::playlist_paths(&list_root)?
                    .into_iter()
                    .map(|path| {
                        amp_core::Playlist::load(&path, &list_root)
                            .map(|p| (path, p))
                            .map_err(|e| e.to_string())
                    })
                    .collect::<Result<Vec<_>, String>>()
            })();
            let _ = send.send(result);
            ctx.request_repaint();
        });
        self.chooser = Some(Chooser {
            root,
            paths,
            name: name.chars().take(180).collect(),
            existing: false,
            index: 0,
            choices: vec![],
            loading: true,
            error: None,
        });
        Ok(())
    }
    pub fn show_playlist_chooser(&mut self, ctx: &eframe::egui::Context) -> Option<String> {
        if let Some(message) = self.notice.clone() {
            let mut open = true;
            eframe::egui::Window::new("Download import needs attention")
                .id(eframe::egui::Id::unique("download-import-notice"))
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(message);
                });
            if !open {
                self.notice = None;
            }
        }

        if let Some(rx) = &self.choices_rx {
            match rx.try_recv() {
                Ok(result) => {
                    if let Some(choice) = &mut self.chooser {
                        choice.loading = false;
                        match result {
                            Ok(choices) => choice.choices = choices,
                            Err(e) => choice.error = Some(e),
                        }
                    }
                    self.choices_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    if let Some(choice) = &mut self.chooser {
                        choice.loading = false;
                        choice.error = Some(
                            "Playlist discovery stopped. Close and reopen this chooser.".into(),
                        );
                    }
                    self.choices_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let choice = self.chooser.as_mut()?;
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        eframe::egui::Window::new("Send downloads to playlist")
            .id(eframe::egui::Id::unique("download-playlist-destination"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} checked files · original files stay in place",
                    choice.paths.len()
                ));
                ui.weak(format!("Library: {}", choice.root.display()));
                ui.radio_value(&mut choice.existing, false, "Create new playlist");
                if !choice.existing {
                    ui.label("Playlist name");
                    ui.text_edit_singleline(&mut choice.name);
                }
                ui.radio_value(&mut choice.existing, true, "Add to existing playlist");
                if choice.existing {
                    if choice.loading {
                        ui.label("Loading saved playlists…");
                    }
                    if let Some(error) = &choice.error {
                        ui.colored_label(eframe::egui::Color32::RED, error);
                    }

                    eframe::egui::ComboBox::from_id_salt("download-existing-playlist")
                        .selected_text(
                            choice
                                .choices
                                .get(choice.index)
                                .map(|(_, p)| p.name.as_str())
                                .unwrap_or("No saved playlists"),
                        )
                        .show_ui(ui, |ui| {
                            for (i, (_, list)) in choice.choices.iter().enumerate() {
                                ui.selectable_value(&mut choice.index, i, &list.name);
                            }
                        });
                    ui.weak("Appends in source order; files already in the playlist are skipped.");
                }
                ui.horizontal(|ui| {
                    confirm = ui
                        .add_enabled(
                            if choice.existing {
                                !choice.loading && !choice.choices.is_empty()
                            } else {
                                !choice.name.trim().is_empty()
                            },
                            eframe::egui::Button::new(if choice.existing {
                                "Add selected songs"
                            } else {
                                "Create playlist"
                            }),
                        )
                        .clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if !open || cancel {
            self.chooser = None;
            return Some("Playlist import canceled; no playlist changed.".into());
        }
        if confirm {
            let choice = self.chooser.take()?;
            let destination = if choice.existing {
                let (path, snapshot) = choice.choices.get(choice.index)?.clone();
                amp_core::playlist_import::Destination::Existing {
                    path,
                    snapshot: Box::new(snapshot),
                }
            } else {
                amp_core::playlist_import::Destination::New(choice.name)
            };
            return Some(
                match self.start_to(
                    choice.root,
                    choice.paths,
                    ctx.clone(),
                    Some(destination),
                    None,
                ) {
                    Ok(()) => "Adding checked downloads to your playlist…".into(),
                    Err(e) => e,
                },
            );
        }
        None
    }
    pub fn start(
        &mut self,
        root: PathBuf,
        paths: Vec<PathBuf>,
        ctx: eframe::egui::Context,
    ) -> Result<(), String> {
        self.start_to(root, paths, ctx, None, None)
    }
    pub fn fill_import(
        &mut self,
        root: PathBuf,
        path: PathBuf,
        import_id: String,
        row_id: String,
        ctx: eframe::egui::Context,
    ) -> Result<(), String> {
        self.start_to(root, vec![path], ctx, None, Some((import_id, row_id)))
    }
    fn start_to(
        &mut self,
        root: PathBuf,
        paths: Vec<PathBuf>,
        ctx: eframe::egui::Context,
        destination: Option<amp_core::playlist_import::Destination>,
        binding: Option<(String, String)>,
    ) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("A Library handoff is already in progress.".into());
        }
        if paths.is_empty() || paths.len() > 1000 {
            return Err("Choose 1–1000 audio files.".into());
        }
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let result = (|| {
                let mut seen = std::collections::BTreeSet::new();
                let mut ordered = Vec::new();
                for path in paths {
                    let path = path.canonicalize().map_err(|e| e.to_string())?;
                    if seen.insert(path.clone()) {
                        ordered.push(path);
                    }
                }
                let paths = ordered;
                let sources = amp_core::music_sources::add_files(&root, &paths)?;
                let canonical_root = root.canonicalize().map_err(|e| e.to_string())?;
                let mut tracks = Vec::new();
                let mut unreadable = 0;
                for audio in &paths {
                    let Some(path) = amp_core::relative_folder(audio, &canonical_root) else {
                        unreadable += 1;
                        continue;
                    };
                    let mut preparation = match amp_core::preparation::load(audio) {
                        Ok(value) => value,
                        Err(_) => {
                            unreadable += 1;
                            continue;
                        }
                    };
                    amp_core::genres::read_embedded(audio, &mut preparation);
                    let title = preparation
                        .extensions
                        .get("title")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            audio
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        });
                    tracks.push(amp_core::Track {
                        path,
                        title,
                        preparation,
                    });
                }
                if let Some((import_id, row_id)) = binding {
                    if unreadable > 0 || tracks.len() != 1 {
                        return Err("The downloaded song could not be read; its playlist position was kept.".into());
                    }
                    amp_core::playlist_source::fill_exact(
                        &root,
                        &import_id,
                        &row_id,
                        &tracks[0].path,
                    )?;
                }
                let playlist = if let Some(destination) = destination {
                    if unreadable > 0 {
                        return Err(format!(
                            "{unreadable} files could not be read; playlist unchanged. Review the checked files and retry."
                        ));
                    }
                    let ordered = tracks.iter().map(|t| t.path.clone()).collect::<Vec<_>>();
                    Some(amp_core::playlist_import::save(
                        &root,
                        destination,
                        &ordered,
                    )?)
                } else {
                    None
                };
                let playlist_record = playlist
                    .as_ref()
                    .map(|saved| {
                        amp_core::Playlist::load(&saved.path, &root).map_err(|e| e.to_string())
                    })
                    .transpose()?;
                Ok(Prepared {
                    root,
                    count: paths.len(),
                    sources,
                    tracks,
                    unreadable,
                    playlist,
                    playlist_record,
                })
            })();
            let _ = send.send(result);
            ctx.request_repaint();
        });
        Ok(())
    }
    pub fn take(&mut self) -> Option<Result<Prepared, String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("Library handoff worker stopped.".into()),
        };
        self.pending = None;
        if let Err(error) = &result {
            self.notice = Some(error.clone());
        }
        Some(result)
    }
}
