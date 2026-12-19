//! Where an uploaded song goes on the server.
//!
//! - New recordings are filed as `AMP Imports/Artist/Album/NN Title (Version).ext`.
//! - If the server already has the same recording and version in an equal or
//!   better copy, the upload is not stored; the sender is told it's covered.
//! - If the upload is better and the same file type, it takes the old file's
//!   place: same path, so cues, playlists and Smart Playlist picks stay
//!   attached. The old file moves to `ampdj/replaced/…` (never deleted).
//! - If the upload is better but a different file type (MP3 → FLAC), it's
//!   stored beside the old song and both are marked, so the owner can switch
//!   playlists over later; moving playlist entries between paths is not done
//!   automatically.
use amp_core::import_organize::{self, Decision, Info};
use amp_core::{Library, Preparation};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) enum Placement {
    Stored(PathBuf),
    /// The server's copy is as good or better; nothing was stored.
    Covered(PathBuf),
    /// The upload took this song's place; the old file is kept under
    /// `ampdj/replaced/` and named in the song's `replaced_copy` note.
    Replaced(PathBuf),
    /// A better copy in another file type: stored beside the old song, which
    /// is retired. Playlists follow it by name (`old`, `new`).
    Upgraded {
        old: PathBuf,
        new: PathBuf,
    },
}

#[derive(Default, Serialize, Deserialize)]
struct Cached {
    size: u64,
    modified: u64,
    info: Info,
}

const INDEX: &str = "ampdj/import-index.json";

fn stamp(file: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(file).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((meta.len(), modified))
}

/// Tags for every library song, read once and cached by size and time.
fn library_infos(root: &Path, library: &Library) -> Vec<(PathBuf, Info)> {
    let file = root.join(INDEX);
    let mut cache: BTreeMap<String, Cached> = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut changed = false;
    let mut out = Vec::with_capacity(library.tracks.len());
    let mut seen = std::collections::BTreeSet::new();
    for track in &library.tracks {
        let key = crate::player_control::portable_path(&track.path);
        seen.insert(key.clone());
        let Ok(audio) = amp_core::resolve(root, &track.path) else {
            continue;
        };
        let Some((size, modified)) = stamp(&audio) else {
            continue;
        };
        let info = match cache.get(&key) {
            Some(c) if c.size == size && c.modified == modified => c.info.clone(),
            _ => {
                let info = import_organize::read(&audio);
                cache.insert(
                    key,
                    Cached {
                        size,
                        modified,
                        info: info.clone(),
                    },
                );
                changed = true;
                info
            }
        };
        out.push((track.path.clone(), info));
    }
    let before = cache.len();
    cache.retain(|k, _| seen.contains(k));
    if changed || cache.len() != before {
        // A lost cache only costs a re-read next time.
        if let Ok(bytes) = serde_json::to_vec(&cache)
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(root.join("ampdj"))
            && std::io::Write::write_all(&mut temp, &bytes).is_ok()
        {
            let _ = temp.persist(&file);
        }
    }
    out
}

fn covered_record(root: &Path, hash: &str) -> PathBuf {
    root.join("ampdj/music-ingest")
        .join(format!("{hash}.covered.json"))
}

/// An upload we chose not to store because a better copy exists.
pub(super) fn covered(root: &Path, hash: &str) -> Option<PathBuf> {
    let bytes = std::fs::read(covered_record(root, hash)).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let path = PathBuf::from(value["relative_path"].as_str()?.replace('\\', "/"));
    amp_core::resolve(root, &path)
        .ok()
        .filter(|f| f.is_file())
        .map(|_| path)
}

fn remember_covered(root: &Path, hash: &str, path: &Path) -> Result<(), String> {
    let dir = root.join("ampdj/music-ingest");
    amp_core::coordination::directory(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    std::io::Write::write_all(
        &mut temp,
        serde_json::json!({"relative_path":crate::player_control::portable_path(path)})
            .to_string()
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    temp.persist(covered_record(root, hash))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// What the import learned, kept with the song.
fn import_note(info: &Info, name: &str) -> serde_json::Value {
    let (title, featured) = import_organize::clean_title(&info.title);
    serde_json::json!({
        "artist": info.artist,
        "title": title,
        "featured": featured,
        "album": info.album,
        "version": import_organize::version(info).label(),
        "quality": import_organize::quality(info),
        "bitrate": info.bitrate,
        "lossless": info.lossless,
        "original_name": name,
    })
}

fn tag(preparation: &mut Preparation, info: &Info, name: &str) {
    preparation
        .extensions
        .insert("import".into(), import_note(info, name));
    let label = import_organize::version(info).label();
    if label.is_empty() {
        preparation.extensions.remove("version");
    } else {
        preparation
            .extensions
            .insert("version".into(), serde_json::json!(label));
    }
}

/// The upload's info with Genius's artist, title, album and year.
fn labelled(info: &Info, m: &amp_core::genius_labels::Candidate) -> Info {
    let version = import_organize::version(info).label();
    let title = if version.is_empty() || version == "Music video" && info.title.is_empty() {
        m.title.clone()
    } else {
        amp_core::playlist_text_import::recording_title(&m.title, &version)
    };
    Info {
        artist: m
            .artist
            .split(" feat")
            .next()
            .unwrap_or(&m.artist)
            .trim()
            .to_string(),
        title,
        album: if version.is_empty() {
            m.album.clone()
        } else {
            info.album.clone()
        },
        year: m.date.get(..4).and_then(|y| y.parse().ok()).or(info.year),
        ..info.clone()
    }
}

/// Records what Genius found (or that it found nothing) on a stored song.
fn record_genius(preparation: &mut Preparation, found: &Option<Option<super::genius::Found>>) {
    if let Some(found) = found {
        let (m, genres) = match found {
            Some((m, g)) => (Some(m), g.as_slice()),
            None => (None, [].as_slice()),
        };
        amp_core::genius_labels::apply(preparation, m, genres);
    }
}

fn sanitize_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

fn store(
    root: &Path,
    staged: tempfile::NamedTempFile,
    relative: PathBuf,
    preparation: Preparation,
) -> Result<Placement, String> {
    let destination = root.join(&relative);
    std::fs::create_dir_all(destination.parent().ok_or("Missing folder")?)
        .map_err(|e| e.to_string())?;
    staged
        .persist_noclobber(&destination)
        .map_err(|e| e.to_string())?;
    amp_core::preparation::save(root, &relative, &preparation)?;
    Ok(Placement::Stored(relative))
}

/// Moves a song into `ampdj/replaced/<time>-<hash>/…`; never deletes it.
fn retire(root: &Path, path: &Path, hash: &str) -> Result<PathBuf, String> {
    let retired = PathBuf::from("ampdj/replaced")
        .join(format!(
            "{}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            &hash[..12]
        ))
        .join(path);
    std::fs::create_dir_all(root.join(&retired).parent().ok_or("Missing folder")?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(root.join(path), root.join(&retired)).map_err(|e| e.to_string())?;
    Ok(retired)
}

/// Files the staged upload. The caller holds the publication lock.
pub(super) fn place(
    root: &Path,
    library: &Library,
    staged: tempfile::NamedTempFile,
    hash: &str,
    extension: &str,
    name: &str,
    genius: Option<&Result<Option<super::genius::Found>, String>>,
) -> Result<Placement, String> {
    let name = sanitize_name(name);
    let mut info = import_organize::read_as(staged.path(), extension, &name);
    // Genius's labels name the file; the version (live, remix, …) comes from
    // the upload's own title.
    let found = match genius {
        Some(Ok(found)) => Some(found.clone()),
        _ => None,
    };
    if let Some(Some((m, _))) = &found {
        info = labelled(&info, m);
    }
    let existing = library_infos(root, library);
    let decision = import_organize::decide(&info, &existing);
    let new_preparation = |better_than: Option<&Path>| {
        let mut p = Preparation {
            source_sha256: Some(hash.to_string()),
            ..Default::default()
        };
        tag(&mut p, &info, &name);
        record_genius(&mut p, &found);
        if let Some(old) = better_than {
            p.extensions.insert(
                "better_copy_of".into(),
                serde_json::json!(crate::player_control::portable_path(old)),
            );
        }
        p
    };
    match decision {
        Decision::KeepExisting(path) => {
            remember_covered(root, hash, &path)?;
            Ok(Placement::Covered(path))
        }
        Decision::Replace(path)
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
                // Only songs that live in the main library folder are moved.
                && root.join(&path).is_file() =>
        {
            let current = root.join(&path);
            let (mut preparation, revision) =
                amp_core::preparation::load_with_revision(&current).unwrap_or_default();
            let retired = retire(root, &path, hash)?;
            if let Err(e) = staged.persist_noclobber(&current) {
                // Put the old song back; nothing changed.
                let _ = std::fs::rename(root.join(&retired), &current);
                return Err(e.to_string());
            }
            // Cues, energy edits and tags stay; the new copy is analysed again.
            preparation.source_sha256 = Some(hash.to_string());
            tag(&mut preparation, &info, &name);
            record_genius(&mut preparation, &found);
            preparation.extensions.insert(
                "replaced_copy".into(),
                serde_json::json!(crate::player_control::portable_path(&retired)),
            );
            amp_core::preparation::save_if_unchanged(
                root,
                &path,
                &preparation,
                revision.as_deref(),
            )?;
            Ok(Placement::Replaced(path))
        }
        Decision::Replace(path) if root.join(&path).is_file() => {
            // Same folder and name as the old song, new file type.
            let wanted = path.with_extension(extension.to_ascii_lowercase());
            let relative = import_organize::free_path(root, &wanted);
            let current = root.join(&path);
            let mut preparation = amp_core::preparation::load(&current).unwrap_or_default();
            let retired = retire(root, &path, hash)?;
            preparation.source_sha256 = Some(hash.to_string());
            preparation
                .extensions
                .remove(amp_core::song_registry::ID_FIELD);
            tag(&mut preparation, &info, &name);
            record_genius(&mut preparation, &found);
            preparation.extensions.insert(
                "replaced_copy".into(),
                serde_json::json!(crate::player_control::portable_path(&retired)),
            );
            if let Err(e) = store(root, staged, relative.clone(), preparation) {
                // Put the old song back; nothing changed.
                let _ = std::fs::rename(root.join(&retired), &current);
                return Err(e);
            }
            Ok(Placement::Upgraded {
                old: path,
                new: relative,
            })
        }
        Decision::Replace(path) => {
            // The old copy lives in another music source; keep both.
            let relative =
                import_organize::free_path(root, &import_organize::organized_path(&info));
            store(root, staged, relative, new_preparation(Some(&path)))
        }
        Decision::New => {
            let relative =
                import_organize::free_path(root, &import_organize::organized_path(&info));
            store(root, staged, relative, new_preparation(None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(root: &Path) -> Library {
        amp_core::scan(root).unwrap()
    }

    fn sha(bytes: &[u8]) -> String {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(bytes))
    }

    fn staged(root: &Path, bytes: &[u8]) -> tempfile::NamedTempFile {
        std::fs::create_dir_all(root.join("ampdj")).unwrap();
        let mut f = tempfile::NamedTempFile::new_in(root.join("ampdj")).unwrap();
        std::io::Write::write_all(&mut f, bytes).unwrap();
        f
    }

    #[test]
    fn untagged_upload_is_filed_by_its_name_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lib = library(root);
        let placed = place(
            root,
            &lib,
            staged(root, b"audio bytes"),
            &sha(b"audio bytes"),
            "mp3",
            "/sdcard/Music/Daft Punk - One More Time (Official Audio).mp3",
            None,
        )
        .unwrap();
        let Placement::Stored(path) = placed else {
            panic!("stored")
        };
        assert_eq!(
            path,
            PathBuf::from("AMP Imports/Daft Punk/Singles/One More Time.mp3")
        );
        assert!(root.join(&path).is_file());
        let p = amp_core::preparation::load(&root.join(&path)).unwrap();
        assert_eq!(p.source_sha256, Some(sha(b"audio bytes")));
        assert_eq!(p.extensions["import"]["title"], "One More Time");
        assert_eq!(
            p.extensions["import"]["original_name"],
            "Daft Punk - One More Time (Official Audio).mp3",
            "only the file name is kept, never the sender's folders"
        );
    }

    #[test]
    fn versions_get_a_tag_and_their_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lib = library(root);
        let Placement::Stored(path) = place(
            root,
            &lib,
            staged(root, b"live"),
            &sha(b"live"),
            "mp3",
            "Band - Run (Live at Wembley).mp3",
            None,
        )
        .unwrap() else {
            panic!("stored")
        };
        assert_eq!(
            path,
            PathBuf::from("AMP Imports/Band/Singles/Run (Live).mp3")
        );
        let p = amp_core::preparation::load(&root.join(&path)).unwrap();
        assert_eq!(p.extensions["version"], "Live");
    }

    #[test]
    fn covered_uploads_are_remembered_for_the_next_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Music")).unwrap();
        std::fs::write(root.join("Music/song.mp3"), b"x").unwrap();
        remember_covered(root, &"c".repeat(64), Path::new("Music/song.mp3")).unwrap();
        assert_eq!(
            covered(root, &"c".repeat(64)),
            Some(PathBuf::from("Music/song.mp3"))
        );
        std::fs::remove_file(root.join("Music/song.mp3")).unwrap();
        assert_eq!(
            covered(root, &"c".repeat(64)),
            None,
            "a missing song isn't cover"
        );
    }

    /// A short silent WAV with RIFF INFO title and artist tags.
    fn wav(
        rate: u32,
        channels: u16,
        bits: u16,
        seconds: u32,
        title: &str,
        artist: &str,
    ) -> Vec<u8> {
        let block = channels * bits / 8;
        let data = vec![0u8; (rate * seconds * u32::from(block)) as usize];
        let chunk = |id: &[u8], text: &str| {
            let mut v = id.to_vec();
            let mut body = text.as_bytes().to_vec();
            body.push(0);
            if body.len() % 2 == 1 {
                body.push(0);
            }
            v.extend((body.len() as u32).to_le_bytes());
            v.extend(body);
            v
        };
        let mut info = b"INFO".to_vec();
        info.extend(chunk(b"INAM", title));
        info.extend(chunk(b"IART", artist));
        let mut out = b"RIFF".to_vec();
        let mut body = b"WAVE".to_vec();
        body.extend(b"fmt ");
        body.extend(16u32.to_le_bytes());
        body.extend(1u16.to_le_bytes());
        body.extend(channels.to_le_bytes());
        body.extend(rate.to_le_bytes());
        body.extend((rate * u32::from(block)).to_le_bytes());
        body.extend(block.to_le_bytes());
        body.extend(bits.to_le_bytes());
        body.extend(b"LIST");
        body.extend((info.len() as u32).to_le_bytes());
        body.extend(info);
        body.extend(b"data");
        body.extend((data.len() as u32).to_le_bytes());
        body.extend(data);
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn a_better_copy_takes_the_old_place_and_keeps_its_cues() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Music")).unwrap();
        let old = wav(8000, 1, 8, 6, "Run", "The Band");
        std::fs::write(root.join("Music/run.wav"), &old).unwrap();
        let cues = Preparation {
            manual_override: true,
            manual_cues: vec![amp_core::preparation::Cue {
                id: "manual-hot-cue-1".into(),
                label: "Drop".into(),
                seconds: 2.,
                kind: "hot_cue".into(),
                number: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        };
        amp_core::preparation::save(root, Path::new("Music/run.wav"), &cues).unwrap();
        let lib = library(root);
        let better = wav(22050, 2, 16, 6, "Run (Official Audio)", "Band");
        let placed = place(
            root,
            &lib,
            staged(root, &better),
            &sha(&better),
            "wav",
            "run.wav",
            None,
        )
        .unwrap();
        let Placement::Replaced(path) = placed else {
            panic!("replaced in place")
        };
        assert_eq!(
            path,
            PathBuf::from("Music/run.wav"),
            "same path, so playlists keep working"
        );
        assert_eq!(std::fs::read(root.join(&path)).unwrap(), better);
        let p = amp_core::preparation::load(&root.join(&path)).unwrap();
        assert_eq!(p.manual_cues.len(), 1, "cues follow the song");
        assert_eq!(p.source_sha256, Some(sha(&better)));
        let retired = p.extensions["replaced_copy"].as_str().unwrap();
        assert!(retired.starts_with("ampdj/replaced/"));
        assert_eq!(
            std::fs::read(root.join(retired)).unwrap(),
            old,
            "the old file is kept"
        );

        // The same low-quality copy sent again is covered, not stored.
        let lib = library(root);
        let worse = wav(8000, 1, 8, 6, "Run", "The Band");
        let placed = place(
            root,
            &lib,
            staged(root, &worse),
            &sha(&worse),
            "wav",
            "run.wav",
            None,
        )
        .unwrap();
        assert!(matches!(placed, Placement::Covered(ref p) if p == Path::new("Music/run.wav")));
        assert_eq!(
            covered(root, &sha(&worse)),
            Some(PathBuf::from("Music/run.wav"))
        );
    }

    #[test]
    fn genius_labels_name_the_file_and_keep_the_version() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let lib = library(root);
        let found = amp_core::genius_labels::Candidate {
            recording: "00000001-0000-0000-0000-000000000001".into(),
            release: "00000002-0000-0000-0000-000000000002".into(),
            title: "One More Time".into(),
            artist: "Daft Punk feat. Romanthony".into(),
            album: "Discovery".into(),
            date: "2001-03-12".into(),
            score: 100,
            length: None,
            release_type: "Album".into(),
            secondary: false,
        };
        let genius = Ok(Some((found, vec!["house".to_string()])));
        let Placement::Stored(path) = place(
            root,
            &lib,
            staged(root, b"yt"),
            &sha(b"yt"),
            "mp3",
            "daft punk one more time (official video).mp3",
            Some(&genius),
        )
        .unwrap() else {
            panic!("stored")
        };
        assert_eq!(
            path,
            PathBuf::from("AMP Imports/Daft Punk/Singles/One More Time (Music video).mp3"),
            "Genius names it; the music-video take stays separate from the album"
        );
        let p = amp_core::preparation::load(&root.join(&path)).unwrap();
        assert_eq!(p.extensions["version"], "Music video");
        assert_eq!(p.extensions["genres"], serde_json::json!(["house"]));
        assert_eq!(p.extensions["genius_labels"]["engine"], "Genius");
    }

    /// A short silent AIFF with NAME and AUTH text chunks.
    fn aiff(rate: u16, seconds: u32, title: &str, artist: &str) -> Vec<u8> {
        let frames = u32::from(rate) * seconds;
        let mut comm = Vec::new();
        comm.extend(2i16.to_be_bytes());
        comm.extend(frames.to_be_bytes());
        comm.extend(16i16.to_be_bytes());
        // 80-bit extended sample rate.
        let exp = 15 - rate.leading_zeros() as u16;
        comm.extend((16383 + exp).to_be_bytes());
        comm.extend((u64::from(rate) << (63 - exp)).to_be_bytes());
        let text = |id: &[u8], value: &str| {
            let mut v = id.to_vec();
            let mut body = value.as_bytes().to_vec();
            v.extend((body.len() as u32).to_be_bytes());
            if body.len() % 2 == 1 {
                body.push(0);
            }
            v.extend(body);
            v
        };
        let mut body = b"AIFF".to_vec();
        body.extend(b"COMM");
        body.extend((comm.len() as u32).to_be_bytes());
        body.extend(comm);
        body.extend(text(b"NAME", title));
        body.extend(text(b"AUTH", artist));
        let data = vec![0u8; (frames * 4) as usize];
        body.extend(b"SSND");
        body.extend((data.len() as u32 + 8).to_be_bytes());
        body.extend([0u8; 8]);
        body.extend(data);
        let mut out = b"FORM".to_vec();
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    #[test]
    fn a_better_copy_in_another_format_retires_the_old_one_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Music")).unwrap();
        let old = wav(8000, 1, 8, 6, "Run", "The Band");
        std::fs::write(root.join("Music/run.wav"), &old).unwrap();
        let lib = library(root);
        let better = aiff(32000, 6, "Run", "The Band");
        let info = amp_core::import_organize::read_as(
            &{
                let f = staged(root, &better);
                let p = f.path().to_path_buf();
                std::mem::forget(f);
                p
            },
            "aiff",
            "run.aiff",
        );
        assert_eq!(info.title, "Run", "fixture tags are readable");
        let placed = place(
            root,
            &lib,
            staged(root, &better),
            &sha(&better),
            "aiff",
            "run.aiff",
            None,
        )
        .unwrap();
        let Placement::Upgraded { old: was, new } = placed else {
            panic!("upgraded")
        };
        assert_eq!(
            (was.as_path(), new.as_path()),
            (Path::new("Music/run.wav"), Path::new("Music/run.aiff"))
        );
        assert!(!root.join("Music/run.wav").exists());
        let p = amp_core::preparation::load(&root.join(&new)).unwrap();
        let retired = p.extensions["replaced_copy"].as_str().unwrap();
        assert_eq!(
            std::fs::read(root.join(retired)).unwrap(),
            old,
            "the old file is kept"
        );
    }
}
