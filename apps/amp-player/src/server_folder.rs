//! Server music folders this computer can open directly.
//!
//! Filled from a server's advertised `music_locations` when Library setup's
//! "Open the server's music folder directly" option is on, and only for a
//! folder holding the same library identity. Songs are still checked against
//! the server's checksum; anything else falls back to streaming.
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

static FOLDERS: Mutex<BTreeMap<(String, String), PathBuf>> = Mutex::new(BTreeMap::new());

/// Called with a server's public status (on a worker thread: it may touch the network share).
pub(crate) fn learn(server: &str, library: &str, status: &serde_json::Value) {
    let found = if crate::library_setup::load().use_server_music_folder {
        let locations: Vec<String> = status["music_locations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
            .filter(|v| !v.is_empty() && v.len() <= 1024)
            .take(8)
            .map(str::to_owned)
            .collect();
        amp_core::music_location::reachable(&locations, library)
    } else {
        None
    };
    remember(server, library, found);
}
pub(crate) fn remember(server: &str, library: &str, folder: Option<PathBuf>) {
    let mut folders = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
    let key = (server.to_owned(), library.to_owned());
    match folder {
        Some(folder) => {
            folders.insert(key, folder);
        }
        None => {
            folders.remove(&key);
        }
    }
}
pub(crate) fn direct(server: &str, library: &str) -> Option<PathBuf> {
    FOLDERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&(server.to_owned(), library.to_owned()))
        .cloned()
}
/// Copies `portable_path` (library-relative, `/`-separated) from `folder`.
pub(crate) fn copy(
    folder: &Path,
    portable_path: &str,
    output: &mut dyn Write,
    limit: u64,
) -> Result<(), String> {
    let source = amp_core::resolve(folder, Path::new(portable_path)).map_err(|e| e.to_string())?;
    let mut file = std::fs::File::open(source).map_err(|e| e.to_string())?;
    let mut buffer = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        total += n as u64;
        if total > limit {
            return Err("Song is larger than the server reported".into());
        }
        output.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_only_inside_the_folder_and_within_the_size() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Artist")).unwrap();
        std::fs::write(dir.path().join("Artist/song.mp3"), b"12345").unwrap();
        let mut out = Vec::new();
        copy(dir.path(), "Artist/song.mp3", &mut out, 5).unwrap();
        assert_eq!(out, b"12345");
        assert!(copy(dir.path(), "Artist/song.mp3", &mut Vec::new(), 4).is_err());
        assert!(copy(dir.path(), "../outside.mp3", &mut Vec::new(), 99).is_err());
        assert!(copy(dir.path(), "/etc/passwd", &mut Vec::new(), 99).is_err());
    }
    #[test]
    fn remembered_per_server_and_library() {
        remember("s", "l", Some(PathBuf::from("/music")));
        assert_eq!(direct("s", "l"), Some(PathBuf::from("/music")));
        assert_eq!(direct("s", "other"), None);
        remember("s", "l", None);
        assert_eq!(direct("s", "l"), None);
    }
}
