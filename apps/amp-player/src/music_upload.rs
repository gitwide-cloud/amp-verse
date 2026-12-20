//! Copies songs that exist only on this computer to the connected server.
//!
//! Opt-in (Library setup). Each song is identified by its SHA-256; the server
//! is asked whether it already has those bytes and only missing songs are
//! sent. Originals on this computer are never changed. When this computer
//! already uses the server's library (same library identity) nothing is sent.
use crate::library_assets::Authority;
use amp_core::paths::Slashed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

/// The server refuses larger songs.
const MAX_SONG: u64 = 512 * 1024 * 1024;

pub(crate) trait Ingest {
    fn present(&self, sha256: &str, size: u64) -> Result<bool, String>;
    fn upload(&self, sha256: &str, size: u64, extension: &str, file: &Path) -> Result<(), String>;
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Known {
    size: u64,
    modified: u128,
    sha256: String,
    on_server: bool,
}
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub checked: usize,
    pub sent: usize,
    pub already_there: usize,
    pub skipped: usize,
}

fn modified(meta: &std::fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}
fn digest(path: &Path, cancel: &AtomicBool) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Stopped".into());
        }
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(format!("{:x}", hash.finalize()));
        }
        hash.update(&buffer[..n]);
    }
}
fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
}
fn receipt_key(file: &Path) -> String {
    // Native paths may not be UTF-8. Hash their lossless OS encoding rather
    // than merging distinct names through replacement characters.
    format!(
        "file:v1:{:x}",
        Sha256::digest(file.as_os_str().as_encoded_bytes())
    )
}
fn load_cache(path: &Path) -> BTreeMap<String, Known> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn save_cache(path: &Path, cache: &BTreeMap<String, Known>) -> Result<(), String> {
    let bytes = serde_json::to_vec(cache).map_err(|e| e.to_string())?;
    crate::addon_root::atomic_write(path, &bytes)
}

/// One pass over `tracks` (library-relative paths under `root`).
pub(crate) fn pass(
    root: &Path,
    tracks: &[PathBuf],
    ingest: &dyn Ingest,
    cache_path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(&Summary, usize),
) -> Result<Summary, String> {
    let mut cache = load_cache(cache_path);
    let mut summary = Summary::default();
    let mut unsaved = 0;
    for relative in tracks {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        progress(&summary, tracks.len());
        summary.checked += 1;
        let (Ok(file), Some(ext)) = (amp_core::resolve(root, relative), extension(relative)) else {
            summary.skipped += 1;
            continue;
        };
        // resolve() supplies the canonical physical file. Relative names are not
        // unique across libraries sharing this server's upload cache. Old relative
        // entries intentionally miss once, so another root cannot inherit a receipt.
        let key = receipt_key(&file);
        let Ok(meta) = std::fs::metadata(&file) else {
            summary.skipped += 1;
            continue;
        };
        if meta.len() == 0 || meta.len() > MAX_SONG {
            summary.skipped += 1;
            continue;
        }
        let stamp = modified(&meta);
        let known = cache
            .get(&key)
            .filter(|k| k.size == meta.len() && k.modified == stamp && stamp != 0);
        if known.is_some_and(|k| k.on_server) {
            summary.already_there += 1;
            continue;
        }
        let sha256 = match known {
            Some(k) => k.sha256.clone(),
            None => match digest(&file, cancel) {
                Ok(h) => h,
                Err(_) if cancel.load(Ordering::Relaxed) => break,
                Err(_) => {
                    summary.skipped += 1;
                    continue;
                }
            },
        };
        let present = ingest.present(&sha256, meta.len())?;
        if present {
            summary.already_there += 1;
        } else {
            // The file must still be what was hashed.
            let now = std::fs::metadata(&file).map_err(|e| e.to_string())?;
            if now.len() != meta.len() || modified(&now) != stamp {
                summary.skipped += 1;
                continue;
            }
            ingest.upload(&sha256, meta.len(), &ext, &file)?;
            summary.sent += 1;
        }
        cache.insert(
            key,
            Known {
                size: meta.len(),
                modified: stamp,
                sha256,
                on_server: true,
            },
        );
        unsaved += 1;
        if unsaved >= 8 {
            save_cache(cache_path, &cache)?;
            unsaved = 0;
        }
    }
    save_cache(cache_path, &cache)?;
    progress(&summary, tracks.len());
    Ok(summary)
}

/// HTTP client for the server's ingest API.
struct Http {
    authority: Authority,
    agent: ureq::Agent,
}
impl Http {
    fn new(authority: Authority) -> Self {
        let agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .timeout_connect(Some(std::time::Duration::from_secs(5)))
            .timeout_global(Some(std::time::Duration::from_secs(15 * 60)))
            .build()
            .into();
        Self { authority, agent }
    }
    fn url(&self, path: &str) -> String {
        format!("{}{}", self.authority.base.trim_end_matches('/'), path)
    }
    fn reply(
        &self,
        mut response: ureq::http::Response<ureq::Body>,
        sha256: &str,
    ) -> Result<serde_json::Value, String> {
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(65536)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        match status {
            200 => {}
            401 | 403 => return Err("The server needs its access code to receive songs".into()),
            429 => return Err("busy".into()),
            _ => {
                return Err(value["error"]
                    .as_str()
                    .unwrap_or("The server could not receive songs")
                    .into());
            }
        }
        if value["sha256"] != sha256
            || value["server_id"] != self.authority.server
            || value["library_id"] != self.authority.library
        {
            return Err("Server identity changed; copying stopped".into());
        }
        Ok(value)
    }
    /// The server handles one transfer at a time; wait briefly when it is busy.
    fn retry(
        &self,
        mut call: impl FnMut() -> Result<serde_json::Value, String>,
    ) -> Result<serde_json::Value, String> {
        for wait in [1, 2, 4, 8] {
            match call() {
                Err(e) if e == "busy" => std::thread::sleep(std::time::Duration::from_secs(wait)),
                other => return other,
            }
        }
        call().map_err(|e| {
            if e == "busy" {
                "The server is busy; will retry later".into()
            } else {
                e
            }
        })
    }
}
impl Http {
    fn share_catalog(&self, songs: &[serde_json::Value]) -> Result<(), String> {
        let a = &self.authority;
        let url = self.url("/api/library/devices/catalog");
        let body = serde_json::json!({ "songs": songs }).to_string();
        let response = crate::device_pairing::sign(self.agent.put(&url), "PUT", &url)
            .header("x-amp-password", &a.password)
            .header("x-amp-server", &a.server)
            .header("x-amp-library", &a.library)
            .header("content-type", "application/json")
            .send(body)
            .map_err(|e| e.to_string())?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(format!("status {}", response.status()))
        }
    }
}
impl Http {
    fn signed_get(&self, path: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
        let a = &self.authority;
        let url = self.url(path);
        crate::device_pairing::sign(self.agent.get(&url), "GET", &url)
            .header("x-amp-password", &a.password)
            .header("x-amp-server", &a.server)
            .header("x-amp-library", &a.library)
            .call()
            .map_err(|e| e.to_string())
    }
    fn signed_post(&self, path: &str) -> Result<(), String> {
        let a = &self.authority;
        let url = self.url(path);
        let response = crate::device_pairing::sign(self.agent.post(&url), "POST", &url)
            .header("x-amp-password", &a.password)
            .header("x-amp-server", &a.server)
            .header("x-amp-library", &a.library)
            .send_empty()
            .map_err(|e| e.to_string())?;
        response
            .status()
            .is_success()
            .then_some(())
            .ok_or_else(|| format!("status {}", response.status()))
    }
}

/// The same audio conversion the Downloader uses (first audio track, MP3,
/// 44.1 kHz), at 256 kbps so music videos keep their quality.
fn to_mp3(source: &Path, target: &Path) -> Result<(), String> {
    let output = amp_core::command("ffmpeg")
        .args([
            "-hide_banner",
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-i",
        ])
        .arg(source)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-codec:a",
            "libmp3lame",
            "-ar",
            "44100",
            "-b:a",
            "256k",
            "-f",
            "mp3",
        ])
        .arg(target)
        .output()
        .map_err(|e| format!("FFmpeg is needed to convert videos: {e}"))?;
    if output.status.success() && target.is_file() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(300)
            .collect())
    }
}

/// Converts up to `limit` waiting videos: download, convert, send the MP3
/// through Music backup (so Genius files and names it), then mark it done.
fn convert_videos(http: &Http, cancel: &AtomicBool, limit: usize) -> Result<usize, String> {
    let mut response = http.signed_get("/api/library/convert-queue")?;
    if !response.status().is_success() {
        return Err(format!("queue status {}", response.status()));
    }
    let value: serde_json::Value = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_json()
        .map_err(|e| e.to_string())?;
    let mut converted = 0;
    for video in value["videos"].as_array().into_iter().flatten().take(limit) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let hash = video["sha256"].as_str().unwrap_or("");
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let name = video["name"].as_str().unwrap_or("Video");
        let stem: String = Path::new(name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Video")
            .chars()
            .map(|c| {
                if "/\\:*?\"<>|".contains(c) || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let work = tempfile::tempdir().map_err(|e| e.to_string())?;
        let source = work.path().join("source.video");
        let mut download = http.signed_get(&format!("/api/library/convert-queue/{hash}/source"))?;
        if !download.status().is_success() {
            continue;
        }
        let mut file = std::fs::File::create(&source).map_err(|e| e.to_string())?;
        std::io::copy(
            &mut download
                .body_mut()
                .with_config()
                .limit(4 * 1024 * 1024 * 1024)
                .reader(),
            &mut file,
        )
        .map_err(|e| e.to_string())?;
        drop(file);
        let mp3 = work.path().join(format!("{stem}.mp3"));
        if let Err(e) = to_mp3(&source, &mp3) {
            eprintln!("{name}: {e}");
            continue;
        }
        let sha256 = digest(&mp3, cancel)?;
        let size = std::fs::metadata(&mp3).map_err(|e| e.to_string())?.len();
        if !http.present(&sha256, size)? {
            http.upload(&sha256, size, "mp3", &mp3)?;
        }
        http.signed_post(&format!("/api/library/convert-queue/{hash}/done"))?;
        converted += 1;
    }
    Ok(converted)
}

/// What this computer tells the server about one song (never the audio).
struct Listed {
    path: PathBuf,
    title: String,
    artist: String,
    album: String,
    bpm: Option<f64>,
    key: String,
}
impl Listed {
    fn of(track: &amp_core::Track) -> Self {
        let text = |key: &str| crate::track_columns::cell(track, key).trim().to_string();
        Self {
            path: track.path.clone(),
            title: track.title.clone(),
            artist: text("artist"),
            album: text("album"),
            bpm: track.preparation.bpm,
            key: track
                .preparation
                .harmonic_key
                .clone()
                .or(track.preparation.key.clone())
                .unwrap_or_default(),
        }
    }
}
fn catalog(
    root: &Path,
    listed: &[Listed],
    cache: &BTreeMap<String, Known>,
) -> Vec<serde_json::Value> {
    listed
        .iter()
        .take(100_000)
        .map(|song| {
            let sha256 = amp_core::resolve(root, &song.path)
                .ok()
                .and_then(|file| cache.get(&receipt_key(&file)))
                .map(|k| k.sha256.clone());
            serde_json::json!({
                "id": song.path.slashed(),
                "title": song.title, "artist": song.artist, "album": song.album,
                "bpm": song.bpm, "key": song.key, "sha256": sha256,
            })
        })
        .collect()
}
impl Ingest for Http {
    fn present(&self, sha256: &str, size: u64) -> Result<bool, String> {
        let a = &self.authority;
        crate::device_pairing::ensure(&self.agent, &a.base, &a.server);
        let value = self.retry(|| {
            let url = self.url("/api/library/ingest/lookup");
            let response = crate::device_pairing::sign(self.agent.post(&url), "POST", &url)
                .header("x-amp-password", &a.password)
                .header("x-amp-server", &a.server)
                .header("x-amp-library", &a.library)
                .send_json(serde_json::json!({"sha256":sha256,"size":size}))
                .map_err(|e| e.to_string())?;
            self.reply(response, sha256)
        })?;
        Ok(value["present"] == true)
    }
    fn upload(&self, sha256: &str, size: u64, extension: &str, file: &Path) -> Result<(), String> {
        let a = &self.authority;
        let value = self.retry(|| {
            let mut reader = std::fs::File::open(file).map_err(|e| e.to_string())?;
            let url = self.url(&format!("/api/library/ingest/{sha256}"));
            let response = crate::device_pairing::sign(self.agent.put(&url), "PUT", &url)
                .header("x-amp-password", &a.password)
                .header("x-amp-server", &a.server)
                .header("x-amp-library", &a.library)
                .header("x-amp-content-size", size.to_string())
                .header("x-amp-extension", extension)
                .header("x-amp-filename", encoded_name(file))
                .header("content-type", "application/octet-stream")
                .send(ureq::SendBody::from_reader(&mut reader))
                .map_err(|e| e.to_string())?;
            self.reply(response, sha256)
        })?;
        if value["present"] != true {
            return Err("The server did not keep the song".into());
        }
        Ok(())
    }
}

/// The file name only (never its folders), percent-encoded for a header. The
/// server uses it for untagged songs named "Artist - Title.mp3".
fn encoded_name(file: &Path) -> String {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut out = String::new();
    for b in name.bytes().take(400) {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Runs passes in the background while the option is on and a server is connected.
#[derive(Default)]
pub(crate) struct Uploader {
    worker: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    finished: Option<(String, String, u64)>,
    started: Option<(String, String, u64)>,
    pub status: Arc<Mutex<String>>,
}
impl Drop for Uploader {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Uploader {
    fn cancel(&self) {
        if let Some((cancel, _)) = &self.worker {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    pub(crate) fn tick(
        &mut self,
        enabled: bool,
        authority: Option<Authority>,
        root: &Path,
        library: Option<&amp_core::Library>,
        generation: u64,
        downloader: bool,
    ) {
        if self.worker.as_ref().is_some_and(|(_, h)| h.is_finished())
            && let Some((cancel, _)) = self.worker.take()
        {
            let started = self.started.take();
            if !cancel.load(Ordering::Relaxed) {
                self.finished = started;
            }
        }
        let (true, Some(authority), Some(library)) = (enabled, authority, library) else {
            self.cancel();
            let attempted = self.finished.take().is_some();
            if self.worker.is_some() || attempted {
                self.status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
            }
            return;
        };
        let key = (
            authority.server.clone(),
            authority.library.clone(),
            generation,
        );
        if self.worker.is_some() {
            if self.started.as_ref() != Some(&key) {
                // A cancelled pass may still be writing its receipts. Keep ownership
                // of the worker until it exits before starting a replacement pass.
                self.cancel();
            }
            return;
        }
        if self.finished.as_ref() == Some(&key) {
            return;
        }
        if amp_core::coordination::existing_library_id(root).as_deref() == Some(&authority.library)
        {
            *self.status.lock().unwrap_or_else(|e| e.into_inner()) =
                "This computer already uses the server's library; nothing to copy.".into();
            self.finished = Some(key);
            return;
        }
        let Some(cache_path) = crate::theme::settings_path().map(|p| {
            p.with_file_name("music-upload").join(format!(
                "{:x}.json",
                Sha256::digest(format!("{}\n{}", authority.server, authority.library))
            ))
        }) else {
            return;
        };
        let tracks: Vec<PathBuf> = library.tracks.iter().map(|t| t.path.clone()).collect();
        let listed: Vec<Listed> = library.tracks.iter().map(Listed::of).collect();
        let root = root.to_path_buf();
        let cancel = Arc::new(AtomicBool::new(false));
        let status = self.status.clone();
        let stop = cancel.clone();
        let handle = std::thread::spawn(move || {
            let set = |text: String| {
                let mut current = status.lock().unwrap_or_else(|e| e.into_inner());
                if !stop.load(Ordering::Relaxed) {
                    *current = text;
                }
            };
            let http = Http::new(authority);
            // Device cards count backups from this list: share what is known
            // before the pass, which can take hours, and again after it.
            let share = |http: &Http| {
                let songs = catalog(&root, &listed, &load_cache(&cache_path));
                if let Err(e) = http.share_catalog(&songs) {
                    eprintln!("Song list not shared: {e}");
                }
            };
            share(&http);
            let result = pass(&root, &tracks, &http, &cache_path, &stop, |s, total| {
                set(format!(
                    "Copying local songs to the server: {} of {total} checked, {} sent",
                    s.checked, s.sent
                ))
            });
            if !stop.load(Ordering::Relaxed) {
                // Shared even when the pass stopped on an error, so counts
                // include every song sent so far.
                share(&http);
            }
            if result.is_ok() && !stop.load(Ordering::Relaxed) {
                // The Downloader turns the server's waiting videos into MP3s.
                if downloader {
                    match convert_videos(&http, &stop, 3) {
                        Ok(0) => {}
                        Ok(n) => set(format!(
                            "Downloader converted {n} video(s) to MP3 on the server"
                        )),
                        Err(e) => eprintln!("Video conversion: {e}"),
                    }
                }
            }
            match result {
                Ok(s) if !stop.load(Ordering::Relaxed) => set(format!(
                    "Server has all {} local songs ({} sent this time{})",
                    s.already_there + s.sent,
                    s.sent,
                    if s.skipped > 0 {
                        format!(", {} skipped", s.skipped)
                    } else {
                        String::new()
                    }
                )),
                Ok(_) => {}
                Err(e) => set(format!("Copying songs paused: {e}")),
            }
        });
        self.started = Some(key);
        self.worker = Some((cancel, handle));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct Fake {
        server: RefCell<BTreeMap<String, Vec<u8>>>,
        lookups: RefCell<usize>,
    }
    impl Ingest for Fake {
        fn present(&self, sha256: &str, _: u64) -> Result<bool, String> {
            *self.lookups.borrow_mut() += 1;
            Ok(self.server.borrow().contains_key(sha256))
        }
        fn upload(&self, sha256: &str, _: u64, _: &str, file: &Path) -> Result<(), String> {
            self.server
                .borrow_mut()
                .insert(sha256.into(), std::fs::read(file).unwrap());
            Ok(())
        }
    }
    #[test]
    fn reconnect_clears_a_finished_backup_attempt() {
        let mut uploader = Uploader::default();
        uploader.finished = Some(("server".into(), "library".into(), 1));
        *uploader.status.lock().unwrap() = "Copying songs paused: connection lost".into();
        uploader.tick(true, None, Path::new("."), None, 1, false);
        assert!(uploader.finished.is_none());
        assert!(uploader.status.lock().unwrap().is_empty());
    }

    #[test]
    fn disconnect_retains_the_worker_until_its_receipts_are_finished() {
        let mut uploader = Uploader::default();
        let cancel = Arc::new(AtomicBool::new(false));
        let (release, waiting) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || waiting.recv().unwrap());
        uploader.worker = Some((cancel.clone(), worker));
        uploader.started = Some(("server".into(), "library".into(), 1));

        uploader.tick(true, None, Path::new("."), None, 1, false);
        assert!(cancel.load(Ordering::Relaxed));
        assert!(uploader.worker.is_some());
        assert!(uploader.started.is_some());

        release.send(()).unwrap();
        let (_, worker) = uploader.worker.take().unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn sends_only_missing_songs_and_remembers_them() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let cache = state.path().join("cache.json");
        std::fs::write(root.path().join("a.mp3"), b"song a").unwrap();
        std::fs::write(root.path().join("b.mp3"), b"song b").unwrap();
        std::fs::write(root.path().join("notes.txt.part"), b"x").unwrap();
        let fake = Fake::default();
        fake.server.borrow_mut().insert(
            format!("{:x}", Sha256::digest(b"song a")),
            b"song a".to_vec(),
        );
        let tracks = [
            PathBuf::from("a.mp3"),
            PathBuf::from("b.mp3"),
            PathBuf::from("../x.mp3"),
        ];
        let cancel = AtomicBool::new(false);
        let first = pass(root.path(), &tracks, &fake, &cache, &cancel, |_, _| {}).unwrap();
        assert_eq!((first.sent, first.already_there, first.skipped), (1, 1, 1));
        assert_eq!(fake.server.borrow().len(), 2);
        // Unchanged songs are not hashed or looked up again.
        let lookups = *fake.lookups.borrow();
        let second = pass(root.path(), &tracks, &fake, &cache, &cancel, |_, _| {}).unwrap();
        assert_eq!((second.sent, second.already_there), (0, 2));
        assert_eq!(*fake.lookups.borrow(), lookups);
        // Originals are untouched.
        assert_eq!(std::fs::read(root.path().join("b.mp3")).unwrap(), b"song b");
    }
    #[test]
    fn same_relative_name_in_another_library_does_not_reuse_upload_receipt() {
        let roots = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let state = tempfile::tempdir().unwrap();
        let cache = state.path().join("cache.json");
        let stamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for (root, bytes) in roots.iter().zip([b"song a", b"song b"]) {
            let path = root.path().join("a.mp3");
            std::fs::write(&path, bytes).unwrap();
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(stamp)
                .unwrap();
        }
        let tracks = [PathBuf::from("a.mp3")];
        let fake = Fake::default();
        let cancel = AtomicBool::new(false);
        for root in &roots {
            let result = pass(root.path(), &tracks, &fake, &cache, &cancel, |_, _| {}).unwrap();
            assert_eq!((result.sent, result.already_there), (1, 0));
        }
        assert_eq!(fake.server.borrow().len(), 2);
        let lookups = *fake.lookups.borrow();
        let again = pass(roots[1].path(), &tracks, &fake, &cache, &cancel, |_, _| {}).unwrap();
        assert_eq!((again.sent, again.already_there), (0, 1));
        assert_eq!(*fake.lookups.borrow(), lookups);
        for (root, bytes) in roots.iter().zip([b"song a", b"song b"]) {
            assert_eq!(std::fs::read(root.path().join("a.mp3")).unwrap(), bytes);
        }
    }

    #[cfg(unix)]
    #[test]
    fn receipt_keys_preserve_distinct_non_utf8_paths() {
        use std::os::unix::ffi::OsStringExt;
        let a = PathBuf::from(std::ffi::OsString::from_vec(
            b"/music/a\xff/song.mp3".to_vec(),
        ));
        let b = PathBuf::from(std::ffi::OsString::from_vec(
            b"/music/a\xfe/song.mp3".to_vec(),
        ));
        assert_eq!(a.to_string_lossy(), b.to_string_lossy());
        assert_ne!(receipt_key(&a), receipt_key(&b));
        assert_eq!(receipt_key(&a), receipt_key(&a));
    }

    #[test]
    fn stops_when_cancelled() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.mp3"), b"song a").unwrap();
        let fake = Fake::default();
        let cancel = AtomicBool::new(true);
        let done = pass(
            root.path(),
            &[PathBuf::from("a.mp3")],
            &fake,
            &state.path().join("c.json"),
            &cancel,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(done.sent, 0);
        assert!(fake.server.borrow().is_empty());
    }

    fn wav(value: i16) -> Vec<u8> {
        let samples = 800u32;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + samples * 2).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend((samples * 2).to_le_bytes());
        for _ in 0..samples {
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }

    /// Real server, real HTTP: a local-only song arrives once, with the access code.
    #[test]
    fn copies_to_a_real_server_over_http() {
        if std::process::Command::new("ffprobe")
            .arg("-version")
            .output()
            .is_err()
        {
            eprintln!("ffprobe unavailable; skipping");
            return;
        }
        let server_root = tempfile::tempdir().unwrap();
        std::fs::write(server_root.path().join("existing.wav"), wav(1)).unwrap();
        let local = tempfile::tempdir().unwrap();
        std::fs::write(local.path().join("existing.wav"), wav(1)).unwrap();
        std::fs::write(local.path().join("new.wav"), wav(2)).unwrap();
        let state = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (base, server, library) = runtime.block_on(async {
            let id = amp_core::coordination::library_id(server_root.path()).unwrap();
            let host = amp_cast::catalog::Catalog::loading(
                server_root.path().into(),
                Some("secret".into()),
                "server".into(),
                "station".into(),
                "Radio".into(),
            );
            host.publish_initial(
                server_root.path().into(),
                amp_core::scan(server_root.path()).unwrap(),
                id.clone(),
            )
            .await;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let app = host.router();
            tokio::spawn(async move {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                .unwrap();
            });
            (format!("http://{address}"), "server".to_owned(), id)
        });
        let tracks = [PathBuf::from("existing.wav"), PathBuf::from("new.wav")];
        let cancel = AtomicBool::new(false);
        let mut authority = Authority {
            base,
            server,
            library,
            password: "wrong".into(),
        };
        let denied = pass(
            local.path(),
            &tracks,
            &Http::new(authority.clone()),
            &state.path().join("c.json"),
            &cancel,
            |_, _| {},
        );
        assert!(denied.unwrap_err().contains("access code"));
        authority.password = "secret".into();
        let done = pass(
            local.path(),
            &tracks,
            &Http::new(authority),
            &state.path().join("c.json"),
            &cancel,
            |_, _| {},
        )
        .unwrap();
        assert_eq!((done.sent, done.already_there), (1, 1));
        let received = walk(server_root.path());
        assert!(received.iter().any(|p| std::fs::read(p).unwrap() == wav(2)));
        drop(runtime);
    }
    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
        out
    }
}

#[cfg(test)]
mod name_tests {
    #[test]
    fn upload_name_is_the_file_name_only_and_header_safe() {
        assert_eq!(
            super::encoded_name(std::path::Path::new(
                "/home/p/Music/Daft Punk - Ö (Live).mp3"
            )),
            "Daft%20Punk%20-%20%C3%96%20%28Live%29.mp3"
        );
    }

    #[test]
    fn song_list_carries_details_and_known_hashes_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.mp3"), b"x").unwrap();
        let file = amp_core::resolve(dir.path(), std::path::Path::new("a.mp3")).unwrap();
        let mut cache = std::collections::BTreeMap::new();
        cache.insert(
            super::receipt_key(&file),
            super::Known {
                size: 1,
                modified: 1,
                sha256: "d".repeat(64),
                on_server: true,
            },
        );
        let listed = [super::Listed {
            path: "a.mp3".into(),
            title: "Run".into(),
            artist: "Band".into(),
            album: String::new(),
            bpm: Some(124.),
            key: "8A".into(),
        }];
        let songs = super::catalog(dir.path(), &listed, &cache);
        assert_eq!(songs[0]["id"], "a.mp3");
        assert_eq!(songs[0]["sha256"], "d".repeat(64));
        assert_eq!(songs[0]["bpm"], 124.);
        assert!(songs[0].get("audio").is_none());
    }
}
