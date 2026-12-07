//! Explicit fixture runner: existing downloads remain at their source paths.
use amp_core::{Library, Playlist};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::PathBuf};

fn hash(path: &std::path::Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut input = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hash.finalize().to_vec())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root =
        PathBuf::from(args.next().ok_or("Pass the test download directory")?).canonicalize()?;
    let snapshot = PathBuf::from(args.next().ok_or("Pass the playlist preview JSON")?);
    let preview: serde_json::Value = serde_json::from_slice(&std::fs::read(snapshot)?)?;
    let library: Library = amp_core::scan(&root)?;
    let original_hashes: BTreeMap<_, _> = library
        .tracks
        .iter()
        .map(|track| hash(&root.join(&track.path)).map(|digest| (track.path.clone(), digest)))
        .collect::<Result<_, _>>()?;
    let mut by_url = BTreeMap::new();
    for track in &library.tracks {
        let audio = amp_core::resolve(&root, &track.path)?;
        let mut sidecar = audio.as_os_str().to_os_string();
        sidecar.push(".json");
        let metadata: serde_json::Value =
            serde_json::from_slice(&std::fs::read(PathBuf::from(sidecar))?)?;
        let url = metadata["source_url"]
            .as_str()
            .ok_or("Missing source URL")?;
        // Source labels are proposals on fresh records; existing preparation wins.
        let (mut preparation, revision) = amp_core::preparation::load_with_revision(&audio)?;
        if revision.is_none()
            && !preparation.manual_override
            && preparation.analysis.is_none()
            && preparation.manual_cues.is_empty()
        {
            for key in ["title", "artist"] {
                if let Some(value) = metadata[key].as_str().filter(|s| !s.trim().is_empty()) {
                    preparation.extensions.insert(
                        key.into(),
                        serde_json::json!(value.chars().take(512).collect::<String>()),
                    );
                }
            }
            preparation.extensions.insert(
                "metadata_source".into(),
                serde_json::json!("download provider; not reviewed"),
            );
            amp_core::preparation::save_if_unchanged(&root, &track.path, &preparation, None)?;
        }
        by_url.insert(url.to_owned(), track.path.clone());
    }
    let entries = preview["items"]
        .as_array()
        .ok_or("Missing preview entries")?;
    let mut tracks = Vec::new();
    for entry in entries {
        if entry["available"] != true {
            continue;
        }
        let url = entry["url"].as_str().ok_or("Missing entry URL")?;
        tracks.push(
            by_url
                .get(url)
                .ok_or("Playlist is not fully downloaded yet")?
                .clone(),
        );
    }
    if tracks.is_empty() {
        return Err("No downloaded playlist tracks".into());
    }
    let before: Vec<_> = tracks
        .iter()
        .map(|path| {
            original_hashes
                .get(path)
                .cloned()
                .ok_or("Missing original audio hash")
        })
        .collect::<Result<_, _>>()?;
    let destination = root.join("ampdj/playlists/downloader-test.json");
    if destination.exists() || amp_core::catalog_db::read(&destination)?.is_some() {
        return Err("Test playlist already exists; refusing overwrite".into());
    }
    std::fs::create_dir_all(destination.parent().ok_or("Playlist has no parent")?)?;
    let playlist = Playlist {
        song_references: Vec::new(),
        version: 1,
        name: "Downloaded playlist test".into(),
        tracks,
        sync: None,
        companion_available: false,
    };
    playlist.save_in_library(&destination, &root)?;
    let loaded = Playlist::load(&destination, &root)?;
    if loaded.tracks != playlist.tracks {
        return Err("Saved playlist order changed".into());
    }
    for (path, expected) in playlist.tracks.iter().zip(&before) {
        if &hash(&root.join(path))? != expected {
            return Err("Audio changed during playlist save".into());
        }
    }
    let reference = tempfile::tempdir_in(root.parent().ok_or("Test root has no parent")?)?;
    amp_core::music_sources::add_file(reference.path(), &root.join(&playlist.tracks[0]))?;
    let referenced = amp_core::scan(reference.path())?;
    if referenced.tracks.len() != 1
        || amp_core::resolve(reference.path(), &referenced.tracks[0].path)?
            != root.join(&playlist.tracks[0]).canonicalize()?
    {
        return Err("Source reference imported siblings or changed location".into());
    }
    println!(
        "{}",
        serde_json::json!({"tracks":loaded.tracks.len(),"playlist":destination,"order_preserved":true,"audio_hashes_unchanged":true,"reference_without_copy":true})
    );
    Ok(())
}
