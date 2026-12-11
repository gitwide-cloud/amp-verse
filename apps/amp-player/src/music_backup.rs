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

/// Library data (playlists, cues, tags) is small and can change without its
/// size or a coarse timestamp changing, so it is compared by content.
fn same_content(source: &Path, target: &Path) -> bool {
    match (std::fs::read(source), std::fs::read(target)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_one(source: &Path, target: &Path, by_content: bool) -> Result<bool, String> {
    let meta = std::fs::metadata(source).map_err(|e| e.to_string())?;
    let unchanged = if by_content {
        same_content(source, target)
    } else {
        same(&meta, target)
    };
    if unchanged {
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

/// Backups always go in this subfolder of the chosen folder, never loose in it.
pub(crate) const BACKUP_DIR: &str = "AMP Verse Backup";
const OWNER_FILE: &str = ".amp-backup-owner";

/// True when `dir` itself is the root of an AMP library (its own `ampdj` or
/// `.ampverse` identity). Libraries this computer uses are checked by path
/// against the registered music sources.
fn inside_a_library(dir: &Path) -> bool {
    dir.join("ampdj/library.json").is_file() || dir.join(".ampverse/library.json").is_file()
}

/// Checks the chosen folder against the library root and every registered
/// music source: it may not be inside or contain any of them, and may not be
/// inside any other AMP library. Returns the dedicated backup directory.
pub(crate) fn usable(root: &Path, folder: &Path) -> Result<PathBuf, String> {
    let mut sources = vec![root.to_path_buf()];
    sources.extend(
        amp_core::music_sources::list(root)
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.root),
    );
    usable_with(&sources, folder)
}
fn usable_with(sources: &[PathBuf], folder: &Path) -> Result<PathBuf, String> {
    let folder = std::fs::canonicalize(folder)
        .map_err(|_| "The backup folder cannot be reached".to_owned())?;
    for source in sources {
        // A source that is offline right now cannot be checked by path; refuse
        // to guess and pause until it is reachable again.
        let Ok(source) = std::fs::canonicalize(source) else {
            return Err(format!(
                "Music folder {} is not reachable; backup paused",
                source.display()
            ));
        };
        if folder.starts_with(&source) || source.starts_with(&folder) {
            return Err("Choose a backup folder outside every music folder".into());
        }
    }
    if inside_a_library(&folder) {
        return Err("That folder belongs to another AMP library; choose an empty folder".into());
    }
    Ok(folder.join(BACKUP_DIR))
}

/// Claims the backup directory for this library, or refuses one that another
/// library already uses. A library without an identity yet is "unidentified".
fn claim(backup: &Path, owner: &str) -> Result<(), String> {
    std::fs::create_dir_all(backup).map_err(|e| e.to_string())?;
    let marker = backup.join(OWNER_FILE);
    match std::fs::read_to_string(&marker) {
        Ok(existing) if existing.trim() == owner => Ok(()),
        Ok(_) => Err("This backup folder is used by another library; choose another folder".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Only claim an empty directory, so files of another tool or an
            // older layout are never overwritten.
            let empty = std::fs::read_dir(backup)
                .map_err(|e| e.to_string())?
                .next()
                .is_none();
            if !empty {
                return Err(format!(
                    "{} already has files that AMP Verse did not put there; choose another folder",
                    backup.display()
                ));
            }
            std::fs::write(&marker, owner).map_err(|e| e.to_string())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Lock and partial files are transient and never backed up.
fn transient(name: &str) -> bool {
    name.ends_with(".lock") || name.ends_with(".tmp") || name.contains(".tmp-")
}

/// A fingerprint of the library data folder (names, sizes, modification
/// times). Playlist, cue and tag saves change it even when they do not change
/// the library generation, so the backup runs after every committed change.
fn data_stamp(root: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut files = Vec::new();
    data_files(&root.join("ampdj"), &mut files);
    files.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for file in files {
        if file
            .file_name()
            .is_some_and(|n| transient(&n.to_string_lossy()))
        {
            continue;
        }
        file.hash(&mut hasher);
        if let Ok(meta) = std::fs::metadata(&file) {
            meta.len().hash(&mut hasher);
            meta.modified().ok().hash(&mut hasher);
        }
    }
    hasher.finish()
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
    let owner = match amp_core::coordination::existing_library_id(root) {
        Some(id) => id,
        // A record that exists but cannot be validated is never treated as
        // "no identity": that could let two libraries share one backup.
        None if root.join("ampdj/library.json").exists() => {
            return Err("The library identity could not be read; backup paused".into());
        }
        None => "unidentified".into(),
    };
    claim(&folder, &owner)?;
    let mut sources: Vec<(PathBuf, PathBuf, bool)> = tracks
        .iter()
        .filter_map(|relative| {
            Some((
                amp_core::resolve(root, relative).ok()?,
                relative.clone(),
                false,
            ))
        })
        .collect();
    let mut data = Vec::new();
    data_files(&root.join("ampdj"), &mut data);
    sources.extend(data.into_iter().filter_map(|path| {
        let relative = path.strip_prefix(root).ok()?.to_path_buf();
        // Lock and partial files are transient.
        let name = relative.file_name()?.to_string_lossy();
        (!transient(&name)).then_some((path, relative, true))
    }));
    let mut summary = Summary::default();
    for (source, relative, by_content) in &sources {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress(&summary, sources.len());
        match copy_one(source, &folder.join(relative), *by_content) {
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
    started: Option<(PathBuf, u64, u64)>,
    finished: Option<(PathBuf, u64, u64)>,
    /// The data folder fingerprint, read on a helper thread (a NAS walk may
    /// be slow) at most every 15 seconds.
    stamp: Arc<std::sync::atomic::AtomicU64>,
    stamp_busy: Arc<AtomicBool>,
    stamp_read: Option<std::time::Instant>,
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
        if self
            .stamp_read
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(15))
            && !self.stamp_busy.swap(true, Ordering::AcqRel)
        {
            self.stamp_read = Some(std::time::Instant::now());
            let (stamp, busy, root) = (
                self.stamp.clone(),
                self.stamp_busy.clone(),
                root.to_path_buf(),
            );
            std::thread::spawn(move || {
                stamp.store(data_stamp(&root), Ordering::Release);
                busy.store(false, Ordering::Release);
            });
        }
        let stamp = self.stamp.load(Ordering::Acquire);
        let key = (folder.to_path_buf(), generation, stamp);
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
    fn unreadable_identity_pauses_instead_of_sharing_a_backup() {
        let root = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(root.path().join("ampdj/library.json"), b"{}").unwrap();
        let error = pass(
            root.path(),
            &[],
            parent.path(),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap_err();
        assert!(error.contains("identity"), "{error}");
    }
    #[test]
    fn library_data_is_compared_by_content() {
        let dir = tempfile::tempdir().unwrap();
        let (source, target) = (dir.path().join("a.json"), dir.path().join("b.json"));
        std::fs::write(&source, b"[1]").unwrap();
        std::fs::write(&target, b"[2]").unwrap();
        // Same size, and a timestamp within the network-share tolerance.
        let when = std::fs::metadata(&source).unwrap().modified().unwrap();
        std::fs::File::options()
            .write(true)
            .open(&target)
            .unwrap()
            .set_modified(when)
            .unwrap();
        assert!(
            !copy_one(&source, &target, false).unwrap(),
            "songs use size and time"
        );
        assert!(copy_one(&source, &target, true).unwrap());
        assert_eq!(std::fs::read(&target).unwrap(), b"[1]");
        assert!(!copy_one(&source, &target, true).unwrap());
    }
    #[test]
    fn data_stamp_changes_when_a_playlist_is_saved() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj/playlists")).unwrap();
        let before = data_stamp(root.path());
        std::fs::write(root.path().join("ampdj/playlists/p.json"), b"[]").unwrap();
        assert_ne!(before, data_stamp(root.path()));
        let saved = data_stamp(root.path());
        std::fs::write(root.path().join("ampdj/playlists/p.json.lock"), b"").unwrap();
        assert_eq!(saved, data_stamp(root.path()), "lock files are ignored");
    }
    #[test]
    fn copies_new_and_changed_files_and_never_deletes() {
        let root = tempfile::tempdir().unwrap();
        let backup_parent = tempfile::tempdir().unwrap();
        let backup = backup_parent.path().join(BACKUP_DIR);
        std::fs::create_dir_all(root.path().join("Artist")).unwrap();
        std::fs::write(root.path().join("Artist/a.mp3"), b"a").unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        let id = "6f1c2a1e-6c39-4a77-9b8e-2a64d1b1c0de";
        std::fs::write(
            root.path().join("ampdj/library.json"),
            format!(r#"{{"version":1,"id":"{id}"}}"#),
        )
        .unwrap();
        std::fs::write(root.path().join("ampdj/x.lock"), b"").unwrap();
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join(OWNER_FILE), id).unwrap();
        std::fs::write(backup.join("old.mp3"), b"kept").unwrap();
        let tracks = [PathBuf::from("Artist/a.mp3")];
        let cancel = AtomicBool::new(false);
        let first = pass(
            root.path(),
            &tracks,
            backup_parent.path(),
            &cancel,
            |_, _| {},
        )
        .unwrap();
        assert_eq!((first.copied, first.unchanged, first.failed), (2, 0, 0));
        assert_eq!(std::fs::read(backup.join("Artist/a.mp3")).unwrap(), b"a");
        assert!(backup.join("ampdj/library.json").exists());
        assert!(!backup.join("ampdj/x.lock").exists());
        let second = pass(
            root.path(),
            &tracks,
            backup_parent.path(),
            &cancel,
            |_, _| {},
        )
        .unwrap();
        assert_eq!((second.copied, second.unchanged), (0, 2));
        std::fs::write(root.path().join("Artist/a.mp3"), b"changed").unwrap();
        let third = pass(
            root.path(),
            &tracks,
            backup_parent.path(),
            &cancel,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(third.copied, 1);
        assert_eq!(
            std::fs::read(backup.join("Artist/a.mp3")).unwrap(),
            b"changed"
        );
        assert_eq!(std::fs::read(backup.join("old.mp3")).unwrap(), b"kept");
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
    fn library(id: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            format!(r#"{{"version":1,"id":"{id}"}}"#),
        )
        .unwrap();
        std::fs::write(root.path().join("song.mp3"), id).unwrap();
        root
    }
    #[test]
    fn two_libraries_can_never_overwrite_each_other() {
        let a = library("6b1f0c3e-1d7a-4f2b-9a5e-0c1d2e3f4a5b");
        let b = library("7c2a1d4f-2e8b-4a3c-8b6f-1d2e3f4a5b6c");
        let cancel = AtomicBool::new(false);
        let tracks = [PathBuf::from("song.mp3")];
        // Library B's own folder is refused for A, and once B is one of A's
        // music sources, anything inside it is refused too.
        assert!(pass(a.path(), &tracks, b.path(), &cancel, |_, _| {}).is_err());
        amp_core::music_sources::add(a.path(), b.path()).unwrap();
        std::fs::create_dir_all(b.path().join("Backups")).unwrap();
        assert!(
            pass(
                a.path(),
                &tracks,
                &b.path().join("Backups"),
                &cancel,
                |_, _| {}
            )
            .is_err()
        );
        // A shared backup folder is claimed by the first library only.
        let shared = tempfile::tempdir().unwrap();
        pass(a.path(), &tracks, shared.path(), &cancel, |_, _| {}).unwrap();
        let refused = pass(b.path(), &tracks, shared.path(), &cancel, |_, _| {}).unwrap_err();
        assert!(refused.contains("another library"), "{refused}");
        let copy = shared.path().join(BACKUP_DIR);
        assert_eq!(
            std::fs::read(copy.join("song.mp3")).unwrap(),
            a.path()
                .join("song.mp3")
                .to_str()
                .map(|_| b"6b1f0c3e-1d7a-4f2b-9a5e-0c1d2e3f4a5b".to_vec())
                .unwrap()
        );
        assert!(
            std::fs::read_to_string(copy.join("ampdj/library.json"))
                .unwrap()
                .contains("6b1f0c3e")
        );
        // Library data of both stays untouched.
        assert!(
            std::fs::read_to_string(b.path().join("ampdj/library.json"))
                .unwrap()
                .contains("7c2a1d4f")
        );
    }
    #[test]
    fn never_claims_a_folder_with_unknown_files() {
        let a = library("6b1f0c3e-1d7a-4f2b-9a5e-0c1d2e3f4a5b");
        let target = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(target.path().join(BACKUP_DIR)).unwrap();
        std::fs::write(target.path().join(BACKUP_DIR).join("theirs.txt"), b"x").unwrap();
        let cancel = AtomicBool::new(false);
        assert!(pass(a.path(), &[], target.path(), &cancel, |_, _| {}).is_err());
        assert_eq!(
            std::fs::read(target.path().join(BACKUP_DIR).join("theirs.txt")).unwrap(),
            b"x"
        );
    }
}
