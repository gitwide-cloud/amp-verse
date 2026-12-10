//! Optional backup copy of the library to another folder (a NAS share or a
//! local drive). New and changed songs and the library's own data folder are
//! copied; nothing in the backup is ever deleted, and originals are only read.
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub copied: usize,
    pub unchanged: usize,
    pub failed: usize,
}

fn same(source: &std::fs::Metadata, target: &Path) -> bool {
    std::fs::metadata(target).is_ok_and(|t| {
        t.len() == source.len()
            && match (source.modified(), t.modified()) {
                // Network shares round timestamps; allow two seconds.
                (Ok(a), Ok(b)) => a
                    .duration_since(b)
                    .or_else(|_| b.duration_since(a))
                    .is_ok_and(|d| d.as_secs() <= 2),
                _ => false,
            }
    })
}

fn copy_one(source: &Path, target: &Path) -> Result<bool, String> {
    let meta = std::fs::metadata(source).map_err(|e| e.to_string())?;
    if same(&meta, target) {
        return Ok(false);
    }
    let parent = target.parent().ok_or("Backup path has no folder")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let partial = target.with_file_name(format!(
        ".{}.amp-backup",
        target
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    std::fs::copy(source, &partial).map_err(|e| e.to_string())?;
    if let Ok(modified) = meta.modified() {
        let _ = std::fs::File::options()
            .write(true)
            .open(&partial)
            .and_then(|f| f.set_modified(modified));
    }
    std::fs::rename(&partial, target).map_err(|e| {
        let _ = std::fs::remove_file(&partial);
        e.to_string()
    })?;
    Ok(true)
}

fn data_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            data_files(&entry.path(), out);
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
}

/// Refuses folders that would copy the library into itself.
pub(crate) fn usable(root: &Path, folder: &Path) -> Result<PathBuf, String> {
    let root = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let folder = std::fs::canonicalize(folder)
        .map_err(|_| "The backup folder cannot be reached".to_owned())?;
    if folder.starts_with(&root) || root.starts_with(&folder) {
        return Err("Choose a backup folder outside the music library".into());
    }
    Ok(folder)
}

/// One pass: library songs, then the library data folder (`ampdj`).
pub(crate) fn pass(
    root: &Path,
    tracks: &[PathBuf],
    folder: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&Summary, usize),
) -> Result<Summary, String> {
    let folder = usable(root, folder)?;
    let mut sources: Vec<(PathBuf, PathBuf)> = tracks
        .iter()
        .filter_map(|relative| Some((amp_core::resolve(root, relative).ok()?, relative.clone())))
        .collect();
    let mut data = Vec::new();
    data_files(&root.join("ampdj"), &mut data);
    sources.extend(data.into_iter().filter_map(|path| {
        let relative = path.strip_prefix(root).ok()?.to_path_buf();
        // Lock and partial files are transient.
        let name = relative.file_name()?.to_string_lossy();
        (!name.ends_with(".lock") && !name.ends_with(".tmp")).then_some((path, relative))
    }));
    let mut summary = Summary::default();
    for (source, relative) in &sources {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress(&summary, sources.len());
        match copy_one(source, &folder.join(relative)) {
            Ok(true) => summary.copied += 1,
            Ok(false) => summary.unchanged += 1,
            Err(_) => summary.failed += 1,
        }
    }
    progress(&summary, sources.len());
    Ok(summary)
}

/// Runs a pass in the background after each library change while enabled.
#[derive(Default)]
pub(crate) struct Backup {
    worker: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    started: Option<(PathBuf, u64)>,
    finished: Option<(PathBuf, u64)>,
    pub status: Arc<Mutex<String>>,
}
impl Drop for Backup {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Backup {
    fn stop(&mut self) {
        if let Some((cancel, _)) = &self.worker {
            cancel.store(true, Ordering::Relaxed);
        }
        self.worker = None;
        self.started = None;
    }
    pub(crate) fn tick(
        &mut self,
        folder: Option<&Path>,
        root: &Path,
        library: Option<&amp_core::Library>,
        generation: u64,
    ) {
        let (Some(folder), Some(library)) = (folder, library) else {
            if self.worker.is_some() {
                self.stop();
                *self.status.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
            }
            return;
        };
        let key = (folder.to_path_buf(), generation);
        if self.worker.as_ref().is_some_and(|(_, h)| h.is_finished()) {
            self.worker = None;
            self.finished = self.started.take();
        }
        if self.worker.is_some() && self.started.as_ref() != Some(&key) {
            self.stop();
        }
        if self.worker.is_some() || self.finished.as_ref() == Some(&key) {
            return;
        }
        let tracks: Vec<PathBuf> = library.tracks.iter().map(|t| t.path.clone()).collect();
        let (root, folder) = (root.to_path_buf(), folder.to_path_buf());
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, status) = (cancel.clone(), self.status.clone());
        let handle = std::thread::spawn(move || {
            let set = |text: String| *status.lock().unwrap_or_else(|e| e.into_inner()) = text;
            match pass(&root, &tracks, &folder, &stop, |s, total| {
                set(format!(
                    "Backing up: {} of {total} files checked, {} copied",
                    s.copied + s.unchanged + s.failed,
                    s.copied
                ))
            }) {
                Ok(s) if !stop.load(Ordering::Relaxed) => set(format!(
                    "Backup up to date ({} copied this time{})",
                    s.copied,
                    if s.failed > 0 {
                        format!(", {} could not be copied", s.failed)
                    } else {
                        String::new()
                    }
                )),
                Ok(_) => {}
                Err(e) => set(format!("Backup paused: {e}")),
            }
        });
        self.started = Some(key);
        self.worker = Some((cancel, handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_new_and_changed_files_and_never_deletes() {
        let root = tempfile::tempdir().unwrap();
        let backup = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("Artist")).unwrap();
        std::fs::write(root.path().join("Artist/a.mp3"), b"a").unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(root.path().join("ampdj/library.json"), b"{}").unwrap();
        std::fs::write(root.path().join("ampdj/x.lock"), b"").unwrap();
        std::fs::write(backup.path().join("old.mp3"), b"kept").unwrap();
        let tracks = [PathBuf::from("Artist/a.mp3")];
        let cancel = AtomicBool::new(false);
        let first = pass(root.path(), &tracks, backup.path(), &cancel, |_, _| {}).unwrap();
        assert_eq!((first.copied, first.unchanged, first.failed), (2, 0, 0));
        assert_eq!(
            std::fs::read(backup.path().join("Artist/a.mp3")).unwrap(),
            b"a"
        );
        assert!(backup.path().join("ampdj/library.json").exists());
        assert!(!backup.path().join("ampdj/x.lock").exists());
        let second = pass(root.path(), &tracks, backup.path(), &cancel, |_, _| {}).unwrap();
        assert_eq!((second.copied, second.unchanged), (0, 2));
        std::fs::write(root.path().join("Artist/a.mp3"), b"changed").unwrap();
        let third = pass(root.path(), &tracks, backup.path(), &cancel, |_, _| {}).unwrap();
        assert_eq!(third.copied, 1);
        assert_eq!(
            std::fs::read(backup.path().join("Artist/a.mp3")).unwrap(),
            b"changed"
        );
        assert_eq!(
            std::fs::read(backup.path().join("old.mp3")).unwrap(),
            b"kept"
        );
    }
    #[test]
    fn refuses_a_folder_inside_the_library() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("Backup")).unwrap();
        let cancel = AtomicBool::new(false);
        assert!(
            pass(
                root.path(),
                &[],
                &root.path().join("Backup"),
                &cancel,
                |_, _| {}
            )
            .is_err()
        );
        assert!(
            pass(
                &root.path().join("Backup"),
                &[],
                root.path(),
                &cancel,
                |_, _| {}
            )
            .is_err()
        );
    }
}
