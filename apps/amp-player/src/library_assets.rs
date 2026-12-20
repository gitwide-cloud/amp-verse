//! Private Library assets for local Player/DJ decoding; no station, queue or output commands.
pub use crate::library_cache_admission::{Admission, Candidate, Residency};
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
    /// What the song is, from the server, for finding a local copy.
    pub song: Option<amp_core::playlist_versions::Song>,
    pub sha256: Option<String>,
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
    baseline: amp_core::Preparation,
}
/// Public read transports refuse redirects and never send control credentials.
/// `private` requests keep the selected server/library context headers.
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
impl Http {
    pub(crate) fn with_agent(agent: ureq::Agent) -> Self {
        Self { agent }
    }

    pub(crate) fn share(
        &self,
        a: &Authority,
        path: &str,
        request: &Value,
    ) -> Result<Value, String> {
        self.sharing_write(a, "POST", path, request)
    }

    pub(crate) fn set_playlist_visibility(
        &self,
        a: &Authority,
        id: &str,
        visibility: &str,
        revision: &Value,
    ) -> Result<Value, String> {
        let id = url::form_urlencoded::byte_serialize(id.as_bytes())
            .collect::<String>()
            .replace('+', "%20");
        let path = format!("/api/sync/v1/playlists/{id}/visibility");
        self.sharing_write(
            a,
            "PUT",
            &path,
            &serde_json::json!({"visibility":visibility,"expected_revision":revision}),
        )
    }

    fn sharing_write(
        &self,
        a: &Authority,
        method: &str,
        path: &str,
        request: &Value,
    ) -> Result<Value, String> {
        verify(self, a)?;
        let url = format!("{}{}", a.base.trim_end_matches('/'), path);
        let builder = if method == "PUT" {
            self.agent.put(&url)
        } else {
            self.agent.post(&url)
        };
        let mut response = crate::device_pairing::sign(builder, method, &url)
            .header("x-amp-server", &a.server)
            .header("x-amp-library", &a.library)
            .config()
            .http_status_as_error(false)
            .build()
            .send_json(request)
            .map_err(error)?;
        let status = response.status();
        if status == ureq::http::StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let value = read_json_response(&mut response)?;
        if !status.is_success() {
            return Err(value["error"]
                .as_str()
                .unwrap_or("Could not share this playlist")
                .into());
        }
        Ok(value)
    }

    pub(crate) fn sharing_requests(&self, a: &Authority) -> Result<Vec<Value>, String> {
        verify(self, a)?;
        let response = self.json(a, "/api/requests", true)?;
        response["requests"]
            .as_array()
            .cloned()
            .ok_or("Playlist requests are unavailable".into())
    }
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
        let url = format!("{}{}", a.base.trim_end_matches('/'), path);
        let request = agent.get(&url);
        let mut response = if private {
            crate::device_pairing::sign(request, "GET", &url)
                .header("x-amp-server", &a.server)
                .header("x-amp-library", &a.library)
                .call()
        } else {
            request.call()
        }
        .map_err(error)?;
        read_json_response(&mut response)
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

fn read_json_response(response: &mut ureq::http::Response<ureq::Body>) -> Result<Value, String> {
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
fn merge_value(
    base: Option<&Value>,
    local: Option<&Value>,
    remote: Option<&Value>,
    field: &str,
) -> Option<Value> {
    if local == base {
        return remote.cloned();
    }
    if remote == base {
        return local.cloned();
    }
    if let (Some(Value::Object(base)), Some(Value::Object(local)), Some(Value::Object(remote))) =
        (base, local, remote)
    {
        let keys = base
            .keys()
            .chain(local.keys())
            .chain(remote.keys())
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        let mut result = serde_json::Map::new();
        for key in keys {
            if let Some(value) =
                merge_value(base.get(&key), local.get(&key), remote.get(&key), &key)
            {
                result.insert(key, value);
            }
        }
        return Some(Value::Object(result));
    }
    if matches!(field, "cues" | "manual_cues")
        && let (Some(Value::Array(base)), Some(Value::Array(local)), Some(Value::Array(remote))) =
            (base, local, remote)
    {
        let ids = |values: &Vec<Value>| {
            values
                .iter()
                .filter_map(|value| value["id"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        let base_order = ids(base);
        let local_order = ids(local);
        let remote_order = ids(remote);
        let keyed = |values: &Vec<Value>| {
            values
                .iter()
                .map(|value| {
                    value["id"]
                        .as_str()
                        .filter(|id| !id.is_empty())
                        .map(|id| (id.to_owned(), value.clone()))
                })
                .collect::<Option<BTreeMap<_, _>>>()
        };
        if let (Some(base), Some(local), Some(remote)) = (keyed(base), keyed(local), keyed(remote))
        {
            let mut order = if local_order != base_order {
                local_order
            } else {
                remote_order
            };
            for id in local.keys().chain(remote.keys()) {
                if !order.contains(id) {
                    order.push(id.clone());
                }
            }
            return Some(Value::Array(
                order
                    .into_iter()
                    .filter_map(|id| {
                        merge_value(base.get(&id), local.get(&id), remote.get(&id), "")
                    })
                    .collect(),
            ));
        }
    }
    local.cloned()
}
fn merge_local_preparation(
    root: &Path,
    path: &Path,
    baseline: &amp_core::Preparation,
    incoming: &amp_core::Preparation,
) -> Result<amp_core::Preparation, String> {
    let baseline = serde_json::to_value(baseline).map_err(error)?;
    let incoming_json = serde_json::to_value(incoming).map_err(error)?;
    for _ in 0..3 {
        let (local, revision) = amp_core::preparation::load_with_revision(&root.join(path))?;
        let local_json = serde_json::to_value(&local).map_err(error)?;
        let merged = merge_value(Some(&baseline), Some(&local_json), Some(&incoming_json), "")
            .ok_or("Library preparation merge unavailable")?;
        let mut merged: amp_core::Preparation = serde_json::from_value(merged).map_err(error)?;
        merged.source_sha256 = incoming.source_sha256.clone();
        if let Some(source) = incoming.extensions.get("library_source") {
            merged
                .extensions
                .insert("library_source".into(), source.clone());
        }
        merged.validate()?;
        if serde_json::to_value(&merged).map_err(error)? == local_json {
            return Ok(merged);
        }
        match amp_core::preparation::save_if_unchanged(root, path, &merged, revision.as_deref()) {
            Ok(()) => return amp_core::preparation::load(&root.join(path)),
            Err(error) => {
                if amp_core::preparation::revision(&root.join(path)) == revision {
                    return Err(error);
                }
            }
        }
    }
    Err("Local cues changed while refreshing Library metadata; local version kept".into())
}
/// A small private working window, separate from explicit persistent Offline downloads.
/// Pinned paths are supplied by the playback owner and can never be evicted.
pub struct Cache {
    directory: tempfile::TempDir,
    entries: BTreeMap<PathBuf, Entry>,
    max_bytes: u64,
    max_tracks: usize,
    clock: u64,
    residency: Residency,
}
impl Cache {
    pub fn new(max_bytes: u64, max_tracks: usize) -> Result<Self, String> {
        Self::with_residency(max_bytes, max_tracks, Residency::default())
    }
    pub fn with_residency(
        max_bytes: u64,
        max_tracks: usize,
        residency: Residency,
    ) -> Result<Self, String> {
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
            residency,
        })
    }
    pub fn save_offline(
        source: &impl Source,
        a: &Authority,
        id: &str,
        name: &str,
        destination: &Path,
        selected: &std::collections::BTreeSet<String>,
    ) -> Result<PathBuf, String> {
        let items = Self::playlist(source, a, id)?
            .into_iter()
            .filter(|item| selected.contains(&item.path))
            .collect::<Vec<_>>();
        if items.is_empty() {
            return Err("Choose at least one song to download".into());
        }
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
                let song = &track["song"];
                Ok(Item {
                    path: path.into(),
                    title: track["title"].as_str().unwrap_or(path).into(),
                    song: song["title"]
                        .as_str()
                        .filter(|t| !t.is_empty())
                        .map(|title| amp_core::playlist_versions::Song {
                            artist: song["artist"].as_str().unwrap_or("").into(),
                            title: title.into(),
                            version: song["version"].as_str().unwrap_or("").into(),
                        }),
                    sha256: song["sha256"]
                        .as_str()
                        .filter(|h| h.len() == 64)
                        .map(str::to_string),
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
        self.prepare_inner(source, a, item, current_pins, false)
            .map(|(prepared, _)| prepared)
    }
    pub fn prepare_reserved(
        &mut self,
        source: &impl Source,
        a: &Authority,
        item: &Item,
        current_pins: impl Fn() -> Vec<PathBuf>,
    ) -> Result<(Prepared, Candidate), String> {
        let (prepared, candidate) = self.prepare_inner(source, a, item, current_pins, true)?;
        Ok((prepared, candidate.expect("reserved Library candidate")))
    }
    fn prepare_inner(
        &mut self,
        source: &impl Source,
        a: &Authority,
        item: &Item,
        current_pins: impl Fn() -> Vec<PathBuf>,
        reserve: bool,
    ) -> Result<(Prepared, Option<Candidate>), String> {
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
        preparation.extensions.remove("_amp_sync");
        amp_core::preparation::assign_numbers(&mut preparation);
        preparation.validate()?;
        preparation.source_sha256 = Some(checksum.into());
        preparation
            .extensions
            .entry("title".into())
            .or_insert_with(|| serde_json::json!(item.title));
        preparation.extensions.insert(
            "library_source".into(),
            serde_json::json!({"server_id":a.server,"library_id":a.library,"path":item.path,"preparation_revision":metadata["revision"]}),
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
            let merged = merge_local_preparation(
                self.directory.path(),
                &relative,
                &entry.baseline,
                &preparation,
            )?;
            entry.baseline = preparation;
            entry.track.preparation = merged;
            let prepared = Prepared {
                root: self.directory.path().into(),
                track: entry.track.clone(),
            };
            let mut gate = self.residency.lock()?;
            let candidate = reserve.then(|| self.residency.candidate_locked(&mut gate, &relative));
            return Ok((prepared, candidate));
        }
        // Stage first: a failed fetch never destroys an old playable cache item.
        let mut stage = tempfile::NamedTempFile::new_in(self.directory.path()).map_err(error)?;
        // Read straight from the server's music folder when this computer can reach it.
        let direct = crate::server_folder::direct(&a.server, &a.library).is_some_and(|folder| {
            crate::server_folder::copy(&folder, &item.path, stage.as_file_mut(), size).is_ok()
                && file_matches(stage.path(), size, checksum)
        });
        if !direct {
            use std::io::Seek;
            stage.as_file_mut().set_len(0).map_err(error)?;
            stage.as_file_mut().rewind().map_err(error)?;
        }
        if !direct {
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
        }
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
        let mut gate = self.residency.lock()?;
        let pinned = current_pins();
        let mut removable = self
            .entries
            .iter()
            .filter(|(path, _)| !pinned.contains(path) && !gate.held(path))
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
                baseline: track.preparation.clone(),
            },
        );
        let candidate = reserve.then(|| self.residency.candidate_locked(&mut gate, &track.path));
        Ok((
            Prepared {
                root: self.directory.path().into(),
                track,
            },
            candidate,
        ))
    }
}

/// True when `path` has exactly `size` bytes with the given SHA-256.
fn file_matches(path: &Path, size: u64, checksum: &str) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    let mut bytes = 0u64;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                bytes += n as u64;
                hash.update(&buffer[..n]);
            }
            Err(_) => return false,
        }
    }
    bytes == size && format!("{:x}", hash.finalize()) == checksum
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct Fixture {
        calls: Mutex<Vec<(String, bool)>>,
        wrong: bool,
        corrupt: bool,
        extra_playlist_song: bool,
        preparation: Mutex<amp_core::Preparation>,
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                wrong: false,
                corrupt: false,
                extra_playlist_song: false,
                preparation: Mutex::new(amp_core::Preparation::default()),
            }
        }
    }
    impl Source for Fixture {
        fn json(&self, _: &Authority, path: &str, private: bool) -> Result<Value, String> {
            self.calls.lock().unwrap().push((path.into(), private));
            Ok(if path == "/api/status" {
                serde_json::json!({"server_id":if self.wrong{"other"}else{"s"},"library_id":"l"})
            } else if path.starts_with("/api/player/playlist?") {
                let mut tracks = vec![
                    serde_json::json!({"path":"song.mp3","title":"Song"}),
                    serde_json::json!({"path":"song.mp3","title":"Song"}),
                ];
                if self.extra_playlist_song {
                    tracks.insert(1, serde_json::json!({"path":"other.mp3","title":"Other"}));
                }
                serde_json::json!({"library_id":"l","playlist_id":"normal_x","selection_mode":"ordered","tracks":tracks})
            } else {
                serde_json::json!({"server_id":"s","library_id":"l","path":if path.contains("other.mp3"){"other.mp3"}else{"song.mp3"},"bytes":5,"sha256":format!("{:x}",Sha256::digest(b"audio")),"preparation":self.preparation.lock().unwrap().clone()})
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
            password: "unrelated-control-context".into(),
        }
    }
    fn item() -> Item {
        Item {
            path: "song.mp3".into(),
            title: "Song".into(),
            song: None,
            sha256: None,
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
    fn reachable_server_folder_is_read_directly_and_checked() {
        let folder = tempfile::tempdir().unwrap();
        // The network copy is corrupt, so success proves the folder was used.
        let mut network = Fixture::new();
        network.corrupt = true;
        std::fs::write(folder.path().join("song.mp3"), b"audio").unwrap();
        crate::server_folder::remember("s", "l", Some(folder.path().into()));
        let mut cache = Cache::new(10, 1 << 20).unwrap();
        let direct = cache.prepare(&network, &authority(), &item(), &[]);
        // A folder copy that does not match the server's checksum is not trusted.
        std::fs::write(folder.path().join("song.mp3"), b"other").unwrap();
        let mut fresh = Cache::new(10, 1 << 20).unwrap();
        let fallback = fresh.prepare(&Fixture::new(), &authority(), &item(), &[]);
        crate::server_folder::remember("s", "l", None);
        let direct = direct.unwrap();
        assert_eq!(
            std::fs::read(direct.root.join(&direct.track.path)).unwrap(),
            b"audio"
        );
        let fallback = fallback.unwrap();
        assert_eq!(
            std::fs::read(fallback.root.join(&fallback.track.path)).unwrap(),
            b"audio"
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
            song: None,
            sha256: None,
        };
        assert!(
            cache
                .prepare(
                    &source,
                    &authority(),
                    &other,
                    std::slice::from_ref(&prepared.track.path)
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
        let source = Fixture {
            extra_playlist_song: true,
            ..Fixture::new()
        };
        let destination = tempfile::tempdir().unwrap();
        let saved = Cache::save_offline(
            &source,
            &authority(),
            "normal_x",
            "Saved mix",
            destination.path(),
            &["song.mp3".to_owned()].into(),
        )
        .unwrap();
        let json = std::fs::read_to_string(saved.join("playlist.json")).unwrap();
        assert!(!json.contains("secret"));
        let list = amp_core::Playlist::load(&saved.join("playlist.json"), &saved).unwrap();
        assert_eq!(list.tracks.len(), 2);
        assert_eq!(list.tracks[0], list.tracks[1]);
        assert!(
            source
                .calls
                .lock()
                .unwrap()
                .iter()
                .all(|(path, _)| !path.contains("other.mp3"))
        );
        let online = Cache::playlist(&source, &authority(), "normal_x").unwrap();
        assert_eq!(
            online
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>(),
            vec!["song.mp3", "other.mp3", "song.mp3"]
        );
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
            password: "unrelated-control-context".into(),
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
    #[test]
    fn cache_refresh_three_way_merges_local_cue_edits_deletions_and_server_additions() {
        let source = Fixture::new();
        let cue = |id: &str, seconds, number| amp_core::preparation::Cue {
            id: id.into(),
            label: id.into(),
            seconds,
            number: Some(number),
            ..Default::default()
        };
        {
            let mut prep = source.preparation.lock().unwrap();
            prep.bpm = Some(120.);
            prep.manual_cues = vec![cue("a", 1., 1), cue("deleted", 2., 2)];
        }
        let mut cache = Cache::new(10, 2).unwrap();
        let ready = cache.prepare(&source, &authority(), &item(), &[]).unwrap();
        let (local, revision) =
            amp_core::preparation::load_with_revision(&ready.root.join(&ready.track.path)).unwrap();
        let mut local = local;
        local.manual_cues.retain(|cue| cue.id != "deleted");
        local.manual_cues[0].seconds = 9.;
        local.manual_cues[0].label = "Local edit".into();
        local.manual_cues.push(cue("local", 7., 3));
        amp_core::preparation::save_if_unchanged(
            &ready.root,
            &ready.track.path,
            &local,
            revision.as_deref(),
        )
        .unwrap();
        {
            let mut incoming = source.preparation.lock().unwrap();
            incoming.bpm = Some(128.);
            incoming.manual_cues[0].seconds = 3.;
            incoming.manual_cues[0].label = "Server edit".into();
            incoming.manual_cues[1].seconds = 8.;
            incoming.manual_cues.push(cue("server", 5., 4));
        }
        let merged = cache.prepare(&source, &authority(), &item(), &[]).unwrap();
        let prep = amp_core::preparation::load(&merged.root.join(&merged.track.path)).unwrap();
        assert_eq!(prep.bpm, Some(128.));
        let cues = &prep.manual_cues;
        assert_eq!(cues.iter().find(|cue| cue.id == "a").unwrap().seconds, 9.);
        assert_eq!(
            cues.iter().find(|cue| cue.id == "a").unwrap().label,
            "Local edit"
        );
        assert!(cues.iter().any(|cue| cue.id == "local"));
        assert!(cues.iter().any(|cue| cue.id == "server"));
        assert!(!cues.iter().any(|cue| cue.id == "deleted"));
    }
    #[test]
    fn eviction_and_audio_admission_share_one_atomic_publication_gate() {
        let residency = Residency::default();
        let mut cache = Cache::with_residency(10, 1, residency.clone()).unwrap();
        let first = cache
            .prepare(&Fixture::new(), &authority(), &item(), &[])
            .unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            cache.prepare_guarded(
                &Fixture::new(),
                &authority(),
                &Item {
                    path: "other.mp3".into(),
                    title: "Other".into(),
                    song: None,
                    sha256: None,
                },
                || {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Vec::new()
                },
            )
        });
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        let (attempt_tx, attempt_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let candidate = first.clone();
        let gate = residency.clone();
        let ui = std::thread::spawn(move || {
            attempt_tx.send(()).unwrap();
            let allowed = gate
                .admit(&candidate.root, &candidate.track.path, 0)
                .is_ok();
            done_tx.send(allowed).unwrap();
        });
        attempt_rx.recv().unwrap();
        assert!(
            done_rx.try_recv().is_err(),
            "admission crossed an in-progress eviction commit"
        );
        release_tx.send(()).unwrap();
        let _second = worker.join().unwrap().unwrap();
        assert!(
            !done_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap(),
            "an evicted path was admitted for playback"
        );
        ui.join().unwrap();
    }
}
