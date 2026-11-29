//! Private Library assets for local Player/DJ decoding; no station, queue or output commands.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Authority {
    pub base: String,
    pub server: String,
    pub library: String,
    pub password: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: String,
    pub title: String,
}
#[derive(Clone)]
pub struct Prepared {
    pub root: PathBuf,
    pub track: amp_core::Track,
}
struct Entry {
    bytes: u64,
    used: u64,
    track: amp_core::Track,
}
/// Implementations must refuse redirects and must not put credentials in URLs.
pub trait Source {
    fn json(&self, authority: &Authority, path: &str, private: bool) -> Result<Value, String>;
    fn audio(
        &self,
        authority: &Authority,
        path: &str,
        output: &mut dyn Write,
        limit: u64,
    ) -> Result<(), String>;
}
pub struct Http {
    agent: ureq::Agent,
}
impl Default for Http {
    fn default() -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .max_redirects(0)
                .proxy(None)
                .timeout_global(Some(std::time::Duration::from_secs(120)))
                .build()
                .into(),
        }
    }
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn query(path: &str, fields: &[(&str, &str)]) -> Result<String, String> {
    let mut url = ureq::http::Uri::try_from(path).map_err(error)?.to_string();
    url.push('?');
    for (i, (key, value)) in fields.iter().enumerate() {
        if i > 0 {
            url.push('&');
        }
        url.push_str(key);
        url.push('=');
        for byte in value.as_bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(byte) {
                url.push(*byte as char);
            } else {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Ok(url)
}
impl Source for Http {
    fn json(&self, a: &Authority, path: &str, private: bool) -> Result<Value, String> {
        let agent = if path == "/api/status" {
            ureq::Agent::config_builder()
                .max_redirects(0)
                .proxy(None)
                .timeout_connect(Some(std::time::Duration::from_millis(700)))
                .timeout_global(Some(std::time::Duration::from_secs(2)))
                .build()
                .into()
        } else {
            self.agent.clone()
        };
        let request = agent.get(format!("{}{}", a.base.trim_end_matches('/'), path));
        let mut response = if private {
            request
                .header("x-amp-password", &a.password)
                .header("x-amp-server", &a.server)
                .header("x-amp-library", &a.library)
                .call()
        } else {
            request.call()
        }
        .map_err(error)?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(4 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err("Library response exceeds limit".into());
        }
        serde_json::from_slice(&bytes).map_err(error)
    }
    fn audio(
        &self,
        a: &Authority,
        path: &str,
        output: &mut dyn Write,
        limit: u64,
    ) -> Result<(), String> {
        let mut response = self
            .agent
            .get(format!("{}{}", a.base.trim_end_matches('/'), path))
            .header("x-amp-password", &a.password)
            .header("x-amp-server", &a.server)
            .header("x-amp-library", &a.library)
            .call()
            .map_err(error)?;
        let copied = std::io::copy(&mut response.body_mut().as_reader().take(limit + 1), output)
            .map_err(error)?;
        if copied != limit {
            return Err("Library audio changed during transfer".into());
        }
        Ok(())
    }
}
fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}
fn verify(source: &impl Source, a: &Authority) -> Result<(), String> {
    let url: ureq::http::Uri = a.base.parse().map_err(error)?;
    if !matches!(url.scheme_str(), Some("http" | "https"))
        || url.authority().is_none()
        || url.authority().is_some_and(|v| v.as_str().contains('@'))
        || url.path_and_query().is_some_and(|v| v.as_str() != "/")
    {
        return Err("Invalid Library authority".into());
    }
    let status = source.json(a, "/api/status", false)?;
    if status["server_id"].as_str() != Some(a.server.as_str())
        || status["library_id"].as_str() != Some(a.library.as_str())
        || a.server.is_empty()
        || a.library.is_empty()
    {
        return Err("Library authority changed; no saved password was sent".into());
    }
    Ok(())
}
fn save_preparation(
    root: &Path,
    relative: &Path,
    preparation: &amp_core::Preparation,
) -> Result<(), String> {
    let path = amp_core::preparation::portable(&root.join(relative));
    let parent = path.parent().ok_or("Missing cache metadata parent")?;
    std::fs::create_dir_all(parent).map_err(error)?;
    let mut stage = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    stage
        .write_all(&serde_json::to_vec(preparation).map_err(error)?)
        .map_err(error)?;
    stage.as_file_mut().sync_all().map_err(error)?;
    stage.persist(path).map_err(error)?;
    Ok(())
}
/// A small private working window, separate from explicit persistent Offline downloads.
/// Pinned paths are supplied by the playback owner and can never be evicted.
pub struct Cache {
    directory: tempfile::TempDir,
    entries: BTreeMap<PathBuf, Entry>,
    max_bytes: u64,
    max_tracks: usize,
    clock: u64,
}
impl Cache {
    pub fn new(max_bytes: u64, max_tracks: usize) -> Result<Self, String> {
        if max_bytes == 0 || max_tracks == 0 {
            return Err("Choose a nonempty Library cache window".into());
        }
        let directory = tempfile::Builder::new()
            .prefix("amp-library-playback-")
            .tempdir()
            .map_err(error)?;
        amp_core::coordination::library_id(directory.path())?;
        Ok(Self {
            directory,
            entries: BTreeMap::new(),
            max_bytes,
            max_tracks,
            clock: 0,
        })
    }
    pub fn save_offline(
        source: &impl Source,
        a: &Authority,
        id: &str,
        name: &str,
        destination: &Path,
    ) -> Result<PathBuf, String> {
        let items = Self::playlist(source, a, id)?;
        let stage = tempfile::Builder::new()
            .prefix(".amp-library-offline-")
            .tempdir_in(destination)
            .map_err(error)?;
        amp_core::coordination::library_id(stage.path())?;
        let mut window = Self::new(2 * 1024 * 1024 * 1024, 1)?;
        let mut paths = Vec::new();
        for item in items {
            let prepared = window.prepare(source, a, &item, &[])?;
            let path = prepared.track.path.clone();
            if !stage.path().join(&path).is_file() {
                std::fs::copy(prepared.root.join(&path), stage.path().join(&path))
                    .map_err(error)?;
                save_preparation(stage.path(), &path, &prepared.track.preparation)?;
            }
            paths.push(path);
        }
        let document = serde_json::json!({"version":1,"name":name,"tracks":paths,"library_source":{"server_id":a.server,"library_id":a.library,"playlist_id":id},"offline_changes":"local_only"});
        std::fs::write(
            stage.path().join("playlist.json"),
            serde_json::to_vec_pretty(&document).map_err(error)?,
        )
        .map_err(error)?;
        let target = destination.join(format!("AMP-Library-{}", amp_core::coordination::token()));
        std::fs::rename(stage.path(), &target).map_err(error)?;
        Ok(target)
    }
    pub fn playlist(source: &impl Source, a: &Authority, id: &str) -> Result<Vec<Item>, String> {
        verify(source, a)?;
        let path = query(
            "/api/player/playlist",
            &[("library_id", &a.library), ("playlist_id", id)],
        )?;
        let snapshot = source.json(a, &path, true)?;
        if snapshot["library_id"].as_str() != Some(a.library.as_str())
            || snapshot["playlist_id"].as_str() != Some(id)
            || !matches!(
                snapshot["selection_mode"].as_str(),
                Some("ordered" | "eligible_snapshot")
            )
        {
            return Err("Saved Library playlist identity changed".into());
        }
        let tracks = snapshot["tracks"]
            .as_array()
            .ok_or("Saved Library tracks unavailable")?;
        if tracks.len() > 20000 {
            return Err("Saved Library playlist exceeds limit".into());
        }
        tracks
            .iter()
            .map(|track| {
                let path = track["path"].as_str().ok_or("Missing Library track path")?;
                if !valid_path(path) {
                    return Err("Invalid Library track path".into());
                }
                Ok(Item {
                    path: path.into(),
                    title: track["title"].as_str().unwrap_or(path).into(),
                })
            })
            .collect()
    }
    pub fn prepare(
        &mut self,
        source: &impl Source,
        a: &Authority,
        item: &Item,
        pinned: &[PathBuf],
    ) -> Result<Prepared, String> {
        self.prepare_guarded(source, a, item, || pinned.to_vec())
    }
    pub fn prepare_guarded(
        &mut self,
        source: &impl Source,
        a: &Authority,
        item: &Item,
        current_pins: impl Fn() -> Vec<PathBuf>,
    ) -> Result<Prepared, String> {
        if !valid_path(&item.path) {
            return Err("Invalid Library track path".into());
        }
        verify(source, a)?;
        let metadata = source.json(
            a,
            &query(
                "/api/player/metadata",
                &[("library_id", &a.library), ("path", &item.path)],
            )?,
            true,
        )?;
        if metadata["server_id"].as_str() != Some(a.server.as_str())
            || metadata["library_id"].as_str() != Some(a.library.as_str())
            || metadata["path"].as_str() != Some(item.path.as_str())
        {
            return Err("Library track authority changed".into());
        }
        let size = metadata["bytes"]
            .as_u64()
            .filter(|v| *v > 0 && *v <= self.max_bytes.min(2 * 1024 * 1024 * 1024))
            .ok_or("Track exceeds Library working cache budget")?;
        let checksum = metadata["sha256"]
            .as_str()
            .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("Missing Library audio checksum")?;
        if metadata["preparation_available"] == true && metadata["preparation_current"] != true {
            return Err("Server analysis is stale; refresh it before local mixing".into());
        }
        let mut preparation: amp_core::Preparation =
            serde_json::from_value(metadata["preparation"].clone()).map_err(error)?;
        preparation.validate()?;
        preparation.source_sha256 = Some(checksum.into());
        preparation
            .extensions
            .entry("title".into())
            .or_insert_with(|| serde_json::json!(item.title));
        preparation.extensions.insert(
            "library_source".into(),
            serde_json::json!({"server_id":a.server,"library_id":a.library,"path":item.path}),
        );
        let key = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(&a.server, &a.library, &item.path, checksum))
                    .map_err(error)?
            )
        );
        let ext = Path::new(&item.path)
            .extension()
            .and_then(|v| v.to_str())
            .filter(|v| {
                !v.is_empty() && v.len() <= 8 && v.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            .unwrap_or("audio");
        let relative = PathBuf::from(format!("{key}.{ext}"));
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(&relative) {
            entry.used = self.clock;
            entry.track.preparation = preparation;
            save_preparation(self.directory.path(), &relative, &entry.track.preparation)?;
            return Ok(Prepared {
                root: self.directory.path().into(),
                track: entry.track.clone(),
            });
        }
        // Stage first: a failed fetch never destroys an old playable cache item.
        let mut stage = tempfile::NamedTempFile::new_in(self.directory.path()).map_err(error)?;
        source.audio(
            a,
            &query(
                "/api/player/audio",
                &[
                    ("library_id", &a.library),
                    ("path", &item.path),
                    ("download", "true"),
                ],
            )?,
            stage.as_file_mut(),
            size,
        )?;
        stage.as_file_mut().sync_all().map_err(error)?;
        let mut reader = std::fs::File::open(stage.path()).map_err(error)?;
        let mut hash = Sha256::new();
        let mut buffer = [0; 65536];
        let mut bytes = 0;
        loop {
            let n = reader.read(&mut buffer).map_err(error)?;
            if n == 0 {
                break;
            }
            bytes += n as u64;
            hash.update(&buffer[..n]);
        }
        if bytes != size || format!("{:x}", hash.finalize()) != checksum {
            return Err("Library audio integrity check failed; prior cache kept".into());
        }
        let pinned = current_pins();
        let mut removable = self
            .entries
            .iter()
            .filter(|(path, _)| !pinned.contains(path))
            .map(|(path, value)| (value.used, path.clone(), value.bytes))
            .collect::<Vec<_>>();
        removable.sort();
        let mut count = self.entries.len() + 1;
        let mut used = self.entries.values().map(|v| v.bytes).sum::<u64>() + size;
        let mut evict = Vec::new();
        for (_, path, bytes) in removable {
            if count <= self.max_tracks && used <= self.max_bytes {
                break;
            }
            count -= 1;
            used -= bytes;
            evict.push(path);
        }
        if count > self.max_tracks || used > self.max_bytes {
            return Err(
                "Library working cache is pinned by current playback; existing mix kept".into(),
            );
        }
        stage
            .persist(self.directory.path().join(&relative))
            .map_err(error)?;
        let track = amp_core::Track {
            path: relative.clone(),
            title: item.title.clone(),
            preparation,
        };
        if let Err(error) = save_preparation(self.directory.path(), &relative, &track.preparation) {
            let _ = std::fs::remove_file(self.directory.path().join(&relative));
            return Err(error);
        }
        for path in evict {
            self.entries.remove(&path);
            let _ = std::fs::remove_file(amp_core::preparation::portable(
                &self.directory.path().join(&path),
            ));
            let _ = std::fs::remove_file(self.directory.path().join(path));
        }
        self.entries.insert(
            relative,
            Entry {
                bytes: size,
                used: self.clock,
                track: track.clone(),
            },
        );
        Ok(Prepared {
            root: self.directory.path().into(),
            track,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct Fixture {
        calls: Mutex<Vec<(String, bool)>>,
        wrong: bool,
        corrupt: bool,
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                wrong: false,
                corrupt: false,
            }
        }
    }
    impl Source for Fixture {
        fn json(&self, _: &Authority, path: &str, private: bool) -> Result<Value, String> {
            self.calls.lock().unwrap().push((path.into(), private));
            Ok(if path == "/api/status" {
                serde_json::json!({"server_id":if self.wrong{"other"}else{"s"},"library_id":"l"})
            } else if path.starts_with("/api/player/playlist?") {
                serde_json::json!({"library_id":"l","playlist_id":"normal_x","selection_mode":"ordered","tracks":[{"path":"song.mp3","title":"Song"},{"path":"song.mp3","title":"Song"}]})
            } else {
                serde_json::json!({"server_id":"s","library_id":"l","path":if path.contains("other.mp3"){"other.mp3"}else{"song.mp3"},"bytes":5,"sha256":format!("{:x}",Sha256::digest(b"audio")),"preparation":amp_core::Preparation::default()})
            })
        }
        fn audio(
            &self,
            _: &Authority,
            path: &str,
            output: &mut dyn Write,
            _: u64,
        ) -> Result<(), String> {
            self.calls.lock().unwrap().push((path.into(), true));
            output
                .write_all(if self.corrupt { b"wrong" } else { b"audio" })
                .map_err(error)
        }
    }
    fn authority() -> Authority {
        Authority {
            base: "http://192.168.1.2:8787".into(),
            server: "s".into(),
            library: "l".into(),
            password: "secret".into(),
        }
    }
    fn item() -> Item {
        Item {
            path: "song.mp3".into(),
            title: "Song".into(),
        }
    }
    #[test]
    fn saved_playlist_is_read_only_and_preserves_occurrences() {
        let source = Fixture::new();
        let items = Cache::playlist(&source, &authority(), "normal_x").unwrap();
        assert_eq!(items, vec![item(), item()]);
        assert!(
            source
                .calls
                .lock()
                .unwrap()
                .iter()
                .all(|(p, _)| !p.contains("/play?") && !p.contains("/start"))
        );
    }
    #[test]
    fn authority_mismatch_never_requests_private_assets() {
        let mut source = Fixture::new();
        source.wrong = true;
        assert!(Cache::playlist(&source, &authority(), "normal_x").is_err());
        assert_eq!(
            *source.calls.lock().unwrap(),
            vec![("/api/status".into(), false)]
        );
    }
    #[test]
    fn working_cache_is_local_transactional_and_respects_pins() {
        let source = Fixture::new();
        let mut cache = Cache::new(10, 1).unwrap();
        let prepared = cache.prepare(&source, &authority(), &item(), &[]).unwrap();
        assert_eq!(
            std::fs::read(prepared.root.join(&prepared.track.path)).unwrap(),
            b"audio"
        );
        let other = Item {
            path: "other.mp3".into(),
            title: "Other".into(),
        };
        assert!(
            cache
                .prepare(
                    &source,
                    &authority(),
                    &other,
                    &[prepared.track.path.clone()]
                )
                .err()
                .unwrap()
                .contains("pinned")
        );
        let mut bad = Fixture::new();
        bad.corrupt = true;
        assert!(cache.prepare(&bad, &authority(), &other, &[]).is_err());
        assert_eq!(
            std::fs::read(prepared.root.join(prepared.track.path)).unwrap(),
            b"audio"
        );
    }
    #[test]
    fn explicit_offline_copy_preserves_duplicates_and_excludes_credentials() {
        let source = Fixture::new();
        let destination = tempfile::tempdir().unwrap();
        let saved = Cache::save_offline(
            &source,
            &authority(),
            "normal_x",
            "Saved mix",
            destination.path(),
        )
        .unwrap();
        let json = std::fs::read_to_string(saved.join("playlist.json")).unwrap();
        assert!(!json.contains("secret"));
        let list = amp_core::Playlist::load(&saved.join("playlist.json"), &saved).unwrap();
        assert_eq!(list.tracks.len(), 2);
        assert_eq!(list.tracks[0], list.tracks[1]);
        assert_eq!(
            std::fs::read(saved.join(&list.tracks[0])).unwrap(),
            b"audio"
        );
    }
    #[test]
    fn private_server_assets_preserve_cues_without_starting_station_or_sharing() {
        let source = tempfile::tempdir().unwrap();
        std::fs::write(source.path().join("song.wav"), b"unchanged original").unwrap();
        let mut prep = amp_core::Preparation {
            bpm: Some(128.),
            ..Default::default()
        };
        prep.manual_cues.push(amp_core::preparation::Cue {
            id: "drop".into(),
            label: "Drop".into(),
            seconds: 1.25,
            ..Default::default()
        });
        amp_core::preparation::save(source.path(), Path::new("song.wav"), &prep).unwrap();
        std::fs::create_dir_all(source.path().join("ampdj/playlists")).unwrap();
        std::fs::write(
            source.path().join("ampdj/playlists/remote.json"),
            br#"{"version":1,"name":"Remote fixture","tracks":["song.wav","song.wav"]}"#,
        )
        .unwrap();
        let cast = amp_cast::Cast::new(
            source.path().into(),
            amp_core::scan(source.path()).unwrap(),
            Some("secret".into()),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let server = std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(listener.local_addr().unwrap()).unwrap();
                axum::serve(listener, amp_cast::router(cast))
                    .with_graceful_shutdown(async {
                        let _ = stopped.await;
                    })
                    .await
                    .unwrap();
            })
        });
        let base = format!("http://{}", rx.recv().unwrap());
        let http = Http::default();
        let mut a = Authority {
            base,
            server: String::new(),
            library: String::new(),
            password: "secret".into(),
        };
        let before = http.json(&a, "/api/status", false).unwrap();
        a.server = before["server_id"].as_str().unwrap().into();
        a.library = before["library_id"].as_str().unwrap().into();
        let documents = http.json(&a, "/api/sync/v1/playlists", true).unwrap();
        let id = documents["documents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|value| value["document"]["name"] == "Remote fixture")
            .unwrap()["document_id"]
            .as_str()
            .unwrap();
        let items = Cache::playlist(&http, &a, id).unwrap();
        assert_eq!(items.len(), 2);
        let mut window = Cache::new(1024, 2).unwrap();
        let ready = window.prepare(&http, &a, &items[0], &[]).unwrap();
        assert_eq!(
            std::fs::read(ready.root.join(&ready.track.path)).unwrap(),
            b"unchanged original"
        );
        assert_eq!(ready.track.preparation.manual_cues[0].seconds, 1.25);
        let after = http.json(&a, "/api/status", false).unwrap();
        for field in ["running", "source", "server_output", "listeners"] {
            assert_eq!(
                before[field], after[field],
                "Private Library GET changed {field}"
            );
        }
        assert_eq!(after["capabilities"]["smart_sharing"], false);
        assert_eq!(
            amp_core::preparation::load(&source.path().join("song.wav"))
                .unwrap()
                .manual_cues[0]
                .seconds,
            1.25
        );
        let _ = stop.send(());
        server.join().unwrap();
    }
}
