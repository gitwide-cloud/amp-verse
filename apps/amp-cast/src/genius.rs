//! Labels newly imported songs from MusicBrainz in the background: title,
//! artist, album, year and genres, only where the song has none (see
//! `amp_core::genius_labels`). One request per 1.1 seconds, as MusicBrainz asks.
//! Turn it off with `"genius_labels": false` in the server's server.json.
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, mpsc},
    time::{Duration, Instant},
};

const USER_AGENT: &str = concat!(
    "AMPVerse-Server/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/gitwide-cloud/amp-verse)"
);

static QUEUE: OnceLock<Mutex<mpsc::Sender<(PathBuf, PathBuf)>>> = OnceLock::new();

/// Queues one song (path relative to the main music folder).
pub(super) fn request(cast: &super::Cast, relative: &Path) {
    if !enabled(cast) {
        return;
    }
    let sender = QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(PathBuf, PathBuf)>();
        std::thread::Builder::new()
            .name("web-labels".into())
            .spawn(move || {
                for (root, relative) in rx {
                    if let Err(e) = label(&root, &relative, &fetch) {
                        eprintln!("Web labels for {}: {e}", relative.display());
                    }
                }
            })
            .ok();
        Mutex::new(tx)
    });
    if let Ok(sender) = sender.lock() {
        let _ = sender.send((cast.root.clone(), relative.to_path_buf()));
    }
}

fn fetch(url: &str) -> Result<serde_json::Value, String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().map_err(|_| "label lock")?;
        if let Some(previous) = *last {
            std::thread::sleep(Duration::from_millis(1100).saturating_sub(previous.elapsed()));
        }
        *last = Some(Instant::now());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > 2 * 1024 * 1024 {
        return Err("response too large".into());
    }
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What Genius knows about a song: the matching recording and its genres.
pub(super) type Found = (amp_core::genius_labels::Candidate, Vec<String>);

/// Looks a song up. `Ok(None)` means no confident match; `Err` means the
/// lookup itself failed (offline), so it can be tried again later.
pub(super) fn lookup(
    artist: &str,
    title: &str,
    duration: Option<f64>,
    fetch: &dyn Fn(&str) -> Result<serde_json::Value, String>,
) -> Result<Option<Found>, String> {
    let Some(query) = amp_core::genius_labels::query(artist, title) else {
        return Ok(None);
    };
    let value = fetch(&format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=10",
        encode(&query)
    ))?;
    let candidates = amp_core::genius_labels::parse(&value);
    let Some(found) =
        amp_core::genius_labels::choose(artist, title, duration, &candidates).cloned()
    else {
        return Ok(None);
    };
    let genres = fetch(&format!(
        "https://musicbrainz.org/ws/2/recording/{}?inc=genres&fmt=json",
        found.recording
    ))
    .map(|v| amp_core::genius_labels::parse_genres(&v))
    .unwrap_or_default();
    Ok(Some((found, genres)))
}

/// Whether Genius labels are on for this server.
pub(super) fn enabled(cast: &super::Cast) -> bool {
    cast.config_dir
        .lock()
        .ok()
        .and_then(|d| d.clone())
        .and_then(|d| super::config::Config::load(&d).ok())
        .is_some_and(|c| c.genius_labels)
}

/// Looks up a song being filed, before it gets its name. Never fails the
/// upload: a failed lookup returns `Err` and the background labeller retries.
pub(super) fn lookup_for_filing(
    info: &amp_core::import_organize::Info,
) -> Result<Option<Found>, String> {
    let (title, _) = amp_core::import_organize::clean_title(&info.title);
    lookup(&info.artist, &title, info.duration, &fetch)
}

fn label(
    root: &Path,
    relative: &Path,
    fetch: &dyn Fn(&str) -> Result<serde_json::Value, String>,
) -> Result<(), String> {
    let audio = root.join(relative);
    let (preparation, revision) = amp_core::preparation::load_with_revision(&audio)?;
    if amp_core::genius_labels::checked(&preparation) {
        return Ok(());
    }
    let tags = amp_core::import_organize::read(&audio);
    let note = preparation
        .extensions
        .get("import")
        .cloned()
        .unwrap_or_default();
    let text = |key: &str, fallback: &str| {
        note[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback)
            .to_string()
    };
    let artist = text("artist", &tags.artist);
    let title = text("title", &tags.title);
    let (found, genres) = match lookup(&artist, &title, tags.duration, fetch)? {
        Some((m, g)) => (Some(m), g),
        None => (None, Vec::new()),
    };
    // Analysis may save the same song meanwhile; re-read and try again
    // rather than overwrite it.
    let (mut preparation, mut revision) = (preparation, revision);
    let mut last = String::new();
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(3));
            (preparation, revision) = amp_core::preparation::load_with_revision(&audio)?;
            if amp_core::genius_labels::checked(&preparation) {
                return Ok(());
            }
        }
        amp_core::genius_labels::apply(&mut preparation, found.as_ref(), &genres);
        match amp_core::preparation::save_if_unchanged(
            root,
            relative,
            &preparation,
            revision.as_deref(),
        ) {
            Ok(()) => return super::ingestion::publish_preparation_generation(root),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_an_imported_song_once_and_keeps_owner_edits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let relative = Path::new("AMP Imports/Daft Punk/Singles/One More Time.mp3");
        std::fs::create_dir_all(root.join(relative).parent().unwrap()).unwrap();
        std::fs::write(root.join(relative), b"not really audio").unwrap();
        let mut p = amp_core::Preparation::default();
        p.extensions.insert(
            "import".into(),
            serde_json::json!({"artist":"Daft Punk","title":"One More Time"}),
        );
        p.extensions
            .insert("album".into(), serde_json::json!("Mine"));
        amp_core::preparation::save(root, relative, &p).unwrap();
        let calls = std::cell::Cell::new(0);
        let id = "00000001-0000-0000-0000-000000000001";
        let release = "00000002-0000-0000-0000-000000000002";
        let fake = |url: &str| -> Result<serde_json::Value, String> {
            calls.set(calls.get() + 1);
            if url.contains("inc=genres") {
                return Ok(serde_json::json!({"genres":[{"name":"house","count":3}]}));
            }
            assert!(url.contains("recording%3A%22One%20More%20Time%22"));
            Ok(
                serde_json::json!({"recordings":[{"id":id,"score":100,"title":"One More Time",
                "artist-credit":[{"name":"Daft Punk"}],
                "releases":[{"id":release,"title":"Discovery","date":"2001-03-12","release-group":{"primary-type":"Album"}}]}]}),
            )
        };
        label(root, relative, &fake).unwrap();
        let saved = amp_core::preparation::load(&root.join(relative)).unwrap();
        assert_eq!(saved.extensions["title"], "One More Time");
        assert_eq!(saved.extensions["genres"], serde_json::json!(["house"]));
        assert_eq!(saved.extensions["album"], "Mine", "the owner's album stays");
        assert_eq!(saved.extensions["genius_labels"]["recording"], id);
        label(root, relative, &fake).unwrap();
        assert_eq!(calls.get(), 2, "a labelled song isn't searched again");
    }
}
