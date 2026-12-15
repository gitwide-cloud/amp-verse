//! Conservative playlist sync. Pending intents are never replayed after interruption.
use super::*;
use amp_core::playlist_sync_contract::{self as contract, Action, Kind, Operation, TrackRef};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_SNAPSHOT: usize = 4 * 1024 * 1024;
const MAX_RECORD: usize = 2 * 1024 * 1024;
pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/sync/v1/playlists", get(snapshot))
        .route("/api/sync/v1/playlist-operations", post(apply))
        .route(
            "/api/sync/v1/playlists/{id}/visibility",
            axum::routing::put(set_visibility),
        )
}
fn error(code: StatusCode, message: impl ToString) -> Response {
    (code, Json(json!({"error":message.to_string()}))).into_response()
}
/// Who is changing a playlist: a paired device, the server password, or both.
#[derive(Clone, Debug, Default)]
pub(super) struct Actor {
    pub device: Option<String>,
    pub password: bool,
}
impl Actor {
    fn of(c: &Cast, h: &HeaderMap) -> Self {
        Self {
            device: devices::verified(h).map(str::to_owned),
            password: c.authorized(h),
        }
    }
    #[cfg(test)]
    fn server() -> Self {
        Self {
            device: None,
            password: true,
        }
    }
}
const NOT_OWNER: &str =
    "Only the device that made this playlist can change it. Use Copy to my playlists instead.";
const SERVER_PLAYLIST: &str = "This is a server playlist. Enter the server password to change it.";
/// Playlists belong to the device that made them; the password doesn't change
/// that. Playlists without an owner are server playlists and need the password.
fn permitted(current: Option<&Value>, actor: &Actor) -> Result<(), &'static str> {
    let Some(current) = current else {
        return Ok(());
    };
    match contract::owner(current) {
        Some(owner) if actor.device.as_deref() == Some(owner) => Ok(()),
        Some(_) => Err(NOT_OWNER),
        None if actor.password => Ok(()),
        None => Err(SERVER_PLAYLIST),
    }
}
/// The stored playlist (or Smart Playlist rules) an operation would change.
fn stored(c: &Cast, op: &Operation) -> Result<Option<Value>, String> {
    Ok(match op.kind {
        Kind::Normal => {
            raw(&normal_path(c, &op.document_id)?)?.filter(|v| !contract::is_deleted(v))
        }
        Kind::Smart => smart_raw(c)?.and_then(|settings| {
            settings["playlists"].as_array().and_then(|rules| {
                rules
                    .iter()
                    .find(|r| r["id"].as_str() == op.document_id.strip_prefix("smart_"))
                    .cloned()
            })
        }),
    })
}
fn now() -> u64 {
    amp_core::coordination::now().unwrap_or(0)
}
pub(super) fn authority_failure(c: &Cast, h: &HeaderMap) -> Option<Response> {
    access_failure(c, h, false)
}
/// Syncing from the server is a read: it needs no access code.
pub(super) fn read_failure(c: &Cast, h: &HeaderMap) -> Option<Response> {
    access_failure(c, h, true)
}
fn access_failure(c: &Cast, h: &HeaderMap, read: bool) -> Option<Response> {
    // Authenticate first: never reveal binding diagnostics to a rejected caller.
    let mut credentials = h.clone();
    credentials.remove("x-amp-server");
    // This copy is used only to choose an error, never to grant access.
    let granted = if read {
        c.can_read(&credentials)
    } else {
        c.device_write_allowed(&credentials)
    };
    if !c.password.as_ref().is_none_or(|p| !p.is_empty()) || !granted {
        return Some(
            (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "code": "playlist_access_denied", "error": "Playlist access denied"
                })),
            )
                .into_response(),
        );
    }
    if c.library_id.is_none()
        || h.get("x-amp-server").and_then(|v| v.to_str().ok()) != Some(c.server_id.as_str())
        || h.get("x-amp-library").and_then(|v| v.to_str().ok()) != c.library_id.as_deref()
    {
        return Some((StatusCode::FORBIDDEN, Json(json!({
            "code": "playlist_binding_changed",
            "error": "Server pairing changed. Reconnect to the server and enable playlist sync again. Local edits are retained."
        }))).into_response());
    }
    None
}
fn raw(path: &Path) -> Result<Option<Value>, String> {
    let bytes = if let Some(b) = amp_core::catalog_db::read(path)? {
        Some(b)
    } else {
        match fs::File::open(path) {
            Ok(file) => {
                if file.metadata().map_err(|e| e.to_string())?.len() > MAX_RECORD as u64 {
                    return Err("Playlist record exceeds read bound".into());
                }
                let mut b = Vec::new();
                file.take(MAX_RECORD as u64 + 1)
                    .read_to_end(&mut b)
                    .map_err(|e| e.to_string())?;
                Some(b)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        }
    };
    bytes
        .map(|b| {
            if b.len() > MAX_RECORD {
                return Err("Playlist record exceeds read bound".into());
            }
            let mut v: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
            amp_core::coordination::adopt_legacy(&mut v)?;
            Ok(v)
        })
        .transpose()
}
fn rev(v: &Value) -> Value {
    v.get("_amp_sync").cloned().unwrap_or(Value::Null)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VisibilityChange {
    visibility: contract::Visibility,
    expected_revision: Value,
}

async fn set_visibility(
    State(cast): State<Arc<Cast>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    Json(change): Json<VisibilityChange>,
) -> Response {
    if let Some(response) = authority_failure(&cast, &headers) {
        return response;
    }
    let Some(device) = devices::verified(&headers).map(str::to_owned) else {
        return error(StatusCode::FORBIDDEN, NOT_OWNER);
    };
    match tokio::task::spawn_blocking(move || change_visibility(&cast, &id, &device, change)).await
    {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err((status, message))) => error(status, message),
        Err(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Could not save playlist visibility",
        ),
    }
}

fn change_visibility(
    cast: &Cast,
    id: &str,
    device: &str,
    change: VisibilityChange,
) -> Result<(), (StatusCode, &'static str)> {
    let unavailable = (
        StatusCode::SERVICE_UNAVAILABLE,
        "Could not read the saved playlist",
    );
    let missing = (StatusCode::NOT_FOUND, "Playlist unavailable");
    let changed = (
        StatusCode::CONFLICT,
        "This playlist changed. Reopen it and try again.",
    );
    verify_library(cast).map_err(|_| unavailable)?;
    let (path, mut stored, smart_id) = if let Some(id) = id.strip_prefix("smart_") {
        (
            smart_path(cast),
            smart_raw(cast).map_err(|_| unavailable)?.ok_or(missing)?,
            Some(id),
        )
    } else {
        let path = normal_path(cast, id).map_err(|_| missing)?;
        let stored = raw(&path)
            .map_err(|_| unavailable)?
            .filter(|v| !contract::is_deleted(v));
        (path, stored.ok_or(missing)?, None)
    };
    let revision = rev(&stored);
    let playlist = if let Some(id) = smart_id {
        stored["playlists"]
            .as_array_mut()
            .and_then(|playlists| playlists.iter_mut().find(|playlist| playlist["id"] == id))
            .ok_or(missing)?
    } else {
        &mut stored
    };
    if contract::owner(playlist) != Some(device) || contract::is_phone_source_document(playlist) {
        return Err(missing);
    }
    let visibility = json!(change.visibility);
    if playlist[contract::VISIBILITY] == visibility
        && playlist.get(contract::SHARE_GENERATION).is_some()
    {
        return Ok(());
    }
    if change.expected_revision != revision {
        return Err(changed);
    }
    playlist[contract::VISIBILITY] = visibility;
    playlist[contract::SHARE_GENERATION] = json!(amp_core::coordination::token());
    let library = cast.library_id.as_deref().ok_or(unavailable)?;
    if serde_json::to_vec(&stored).map_err(|_| unavailable)?.len() > MAX_RECORD {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Playlist is too large to save",
        ));
    }
    amp_core::coordination::save_document(&path, &stored, library).map_err(|problem| {
        if problem.starts_with("Playlist/rules changed") {
            changed
        } else {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Could not save playlist visibility",
            )
        }
    })?;
    cast.library_events.publish("playlists");
    Ok(())
}

fn normal_path(c: &Cast, id: &str) -> Result<PathBuf, String> {
    let stem = id
        .strip_prefix("normal_")
        .filter(|s| amp_core::playlist_sync_contract::safe_existing_id(s))
        .ok_or("Invalid playlist ID")?;
    let folder = c.root.join("ampdj/playlists");
    checked_path(c, &folder)?;
    if folder.exists()
        && !folder
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(&c.root)
    {
        return Err("Playlist folder leaves library".into());
    }
    let p = folder.join(format!("{stem}.json"));
    if p.exists()
        && !p
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(&c.root)
    {
        return Err("Playlist leaves library".into());
    }
    Ok(p)
}
fn checked_path(c: &Cast, path: &Path) -> Result<(), String> {
    let existing = path
        .ancestors()
        .find(|p| p.exists())
        .ok_or("Missing library parent")?;
    // Windows canonical paths carry the extended-length prefix. Compare two
    // canonical paths so an ordinary valid root is not mistaken for an escape.
    let canonical_root = c.root.canonicalize().map_err(|e| e.to_string())?;
    if !existing
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(&canonical_root)
    {
        return Err("Playlist path leaves library".into());
    }
    Ok(())
}
fn smart_path(c: &Cast) -> PathBuf {
    c.root.join("ampdj/smart-playlists.json")
}
fn smart_raw(c: &Cast) -> Result<Option<Value>, String> {
    let path = smart_path(c);
    checked_path(c, &path)?;
    raw(&path)
}

pub(super) fn sharing_source(c: &Cast, id: &str) -> Result<Option<Value>, String> {
    if let Some(smart_id) = id.strip_prefix("smart_") {
        return Ok(smart_raw(c)?.and_then(|settings| {
            settings["playlists"]
                .as_array()?
                .iter()
                .find(|rules| rules["id"] == smart_id)
                .cloned()
        }));
    }
    let path = normal_path(c, id)?;
    Ok(raw(&path)?.filter(|value| !contract::is_deleted(value)))
}
fn wire_normal(c: &Cast, id: &str, stored: &Value) -> Result<Value, String> {
    if stored["version"].as_u64() != Some(1) {
        return Err("Unsupported normal playlist version".into());
    }
    let mut document = stored.clone();
    let fields = document.as_object_mut().ok_or("Invalid playlist")?;
    fields.remove("_amp_sync");
    let owner = fields.remove(contract::OWNER).unwrap_or(Value::Null);
    let visibility = fields.remove(contract::VISIBILITY);
    fields.remove(contract::SHARE_GENERATION);
    let entries = stored["tracks"]
        .as_array()
        .ok_or("Invalid ordered tracks")?;
    if entries.len() > 20000 {
        return Err("Playlist exceeds ordered-reference bound".into());
    }
    let tracks = entries
        .iter()
        .map(|p| {
            let path = p.as_str().ok_or("Invalid track path")?.replace('\\', "/");
            let reference = TrackRef {
                library_id: c.library_id.clone().ok_or("Missing Library ID")?,
                track_key: format!("song_{:x}", Sha256::digest(path.as_bytes())),
                relative_path: path,
            };
            reference.validate(c.library_id.as_deref().unwrap())?;
            serde_json::to_value(reference).map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, String>>()?;
    document["tracks"] = json!(tracks);
    let mut envelope = json!({"document_id":id,"kind":"normal","document_version":1,"revision":rev(stored),"owner_device":owner,"document":document});
    if let Some(visibility) = visibility {
        envelope["visibility"] = visibility;
    }
    Ok(envelope)
}
fn canonical(c: &Cast, op: &Operation) -> Result<Value, String> {
    match op.kind {
        Kind::Normal => Ok(match raw(&normal_path(c, &op.document_id)?)? {
            Some(v) if contract::is_deleted(&v) => {
                json!({"document_id":op.document_id,"kind":"normal","deleted":true,"revision":rev(&v)})
            }
            Some(v) => wire_normal(c, &op.document_id, &v)?,
            None => Value::Null,
        }),
        Kind::Smart => {
            let Some(settings) = smart_raw(c)? else {
                return Ok(Value::Null);
            };
            Ok(settings["playlists"]
                .as_array()
                .ok_or("Invalid smart settings")?
                .iter()
                .find(|p| p["id"].as_str() == op.document_id.strip_prefix("smart_"))
                .map(|p| wire_smart(&settings, p))
                .unwrap_or_else(|| {
                    let deleted = op
                        .document_id
                        .strip_prefix("smart_")
                        .is_some_and(|id| settings[contract::DELETED_RULES].get(id).is_some());
                    if deleted {
                        json!({"document_id":op.document_id,"kind":"smart","deleted":true,"revision":rev(&settings)})
                    } else {
                        Value::Null
                    }
                }))
        }
    }
}
fn wire_smart(settings: &Value, rules: &Value) -> Value {
    let mut document = rules.clone();
    let owner = document
        .as_object_mut()
        .and_then(|o| o.remove(contract::OWNER))
        .unwrap_or(Value::Null);
    let visibility = document
        .as_object_mut()
        .and_then(|fields| fields.remove(contract::VISIBILITY));
    if let Some(fields) = document.as_object_mut() {
        fields.remove(contract::SHARE_GENERATION);
    }
    let mut envelope = json!({"document_id":format!("smart_{}",rules["id"].as_str().unwrap_or_default()),"kind":"smart","document_version":settings["version"],"revision":rev(settings),"owner_device":owner,"document":document});
    if let Some(visibility) = visibility {
        envelope["visibility"] = visibility;
    }
    envelope
}
pub(super) fn verify_library(c: &Cast) -> Result<(), String> {
    let path = c.root.join("ampdj/library.json");
    checked_path(c, &path)?;
    let identity = raw(&path)?.ok_or("Canonical library identity unavailable")?;
    if identity["id"].as_str() != c.library_id.as_deref() {
        return Err("Mounted library identity changed".into());
    }
    Ok(())
}
struct SnapshotBudget {
    used: usize,
    hash: Sha256,
}
struct BudgetWriter<'a> {
    remaining: usize,
    written: usize,
    hash: &'a mut Sha256,
}
impl Write for BudgetWriter<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if b.len() > self.remaining {
            return Err(std::io::Error::other(
                "Playlist snapshot exceeds response bound",
            ));
        }
        self.remaining -= b.len();
        self.written += b.len();
        self.hash.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl SnapshotBudget {
    fn new() -> Self {
        let mut hash = Sha256::new();
        hash.update(b"[");
        Self { used: 2, hash }
    }
    fn push(&mut self, documents: &mut Vec<Value>, document: Value) -> Result<(), String> {
        if documents.len() >= 1000 {
            return Err("Playlist snapshot exceeds document bound".into());
        }
        if !documents.is_empty() {
            self.used = self.used.checked_add(1).ok_or("Snapshot bound overflow")?;
            self.hash.update(b",");
        }
        let remaining = MAX_SNAPSHOT
            .checked_sub(self.used)
            .ok_or("Playlist snapshot exceeds response bound")?;
        let mut writer = BudgetWriter {
            remaining,
            written: 0,
            hash: &mut self.hash,
        };
        serde_json::to_writer(&mut writer, &document).map_err(|e| e.to_string())?;
        self.used += writer.written;
        documents.push(document);
        Ok(())
    }
    fn finish(mut self) -> String {
        self.hash.update(b"]");
        format!("{:x}", self.hash.finalize())
    }
}
#[cfg(test)]
fn collect(c: &Cast) -> Result<Value, String> {
    collect_for(c, None)
}
pub(super) struct PlaylistViewer<'a> {
    id: Option<&'a str>,
    library: Option<&'a str>,
    paired: bool,
    devices: std::collections::BTreeMap<String, (String, devices::Status)>,
    grants: playlist_access::AccessBook,
}
impl<'a> PlaylistViewer<'a> {
    pub(super) fn new(cast: &'a Cast, id: Option<&'a str>) -> Self {
        let devices = cast
            .config_dir
            .lock()
            .ok()
            .and_then(|d| d.clone())
            .map(|dir| cast.devices.summary(&dir))
            .unwrap_or_default();
        let paired = id
            .and_then(|id| devices.get(id))
            .is_some_and(|(_, status)| *status == devices::Status::Paired);
        Self {
            id,
            library: cast.library_id.as_deref(),
            paired,
            devices,
            grants: playlist_access::AccessBook::for_viewer(cast, id.filter(|_| paired)),
        }
    }

    pub(super) fn read(&self, id: &str, document: &Value) -> contract::PlaylistRead {
        if contract::owner(document).is_some_and(|owner| {
            self.id != Some(owner)
                && self.devices.get(owner).is_some_and(|(_, status)| {
                    matches!(status, devices::Status::Banned | devices::Status::Blocked)
                })
        }) {
            contract::PlaylistRead::Hidden
        } else if let (Some(library), Some(viewer), Some(owner)) =
            (self.library, self.id, contract::owner(document))
            && self.paired
            && self
                .devices
                .get(owner)
                .is_some_and(|(_, status)| *status == devices::Status::Paired)
            && self.grants.permits(library, id, document, viewer)
        {
            contract::PlaylistRead::Full
        } else {
            contract::playlist_read(document, self.id, self.paired)
        }
    }

    pub(super) fn can_read(&self, id: &str, document: &Value) -> bool {
        self.read(id, document) == contract::PlaylistRead::Full
    }

    pub(super) fn can_read_smart(&self, document: &Value) -> bool {
        document["id"]
            .as_str()
            .is_some_and(|id| self.can_read(&format!("smart_{id}"), document))
    }
}

/// The playlists `viewer` may see: a banned or blocked device's playlists are
/// hidden from everyone but that device. Deleted playlists are listed under
/// `deleted` so each device removes its copy.
fn collect_for(c: &Cast, viewer: Option<&str>) -> Result<Value, String> {
    verify_library(c)?;
    let viewer = PlaylistViewer::new(c, viewer);
    let label = |mut envelope: Value| {
        if let Some((name, _)) = envelope["owner_device"]
            .as_str()
            .and_then(|o| viewer.devices.get(o))
        {
            envelope["owner_name"] = json!(name);
        }
        envelope
    };
    let mut deleted = Vec::new();
    let mut documents = Vec::new();
    // Older clients require a full playlist in every `documents` entry.
    let mut locked_playlists = Vec::new();
    let mut budget = SnapshotBudget::new();
    let mut paths = amp_core::catalog_db::playlist_paths(&c.root)?;
    paths.sort();
    if paths.len() > 1000 {
        return Err("Playlist snapshot exceeds document bound".into());
    }
    for path in paths {
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(".json.conflict-"))
        {
            continue;
        }
        if path.parent() != Some(c.root.join("ampdj/playlists").as_path()) {
            return Err(
                "unsupported_unenrolled_playlist_path: outside conventional playlist root".into(),
            );
        }
        let id = format!(
            "normal_{}",
            path.file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Invalid playlist filename")?
        );
        let checked = normal_path(c, &id)?;
        if checked != path {
            return Err("unsupported_unenrolled_playlist_path: exact mapping unavailable".into());
        }
        if let Some(v) = raw(&checked)? {
            if contract::is_deleted(&v) {
                if deleted.len() < 1000 {
                    deleted.push(json!({"document_id":id,"kind":"normal","revision":rev(&v)}));
                }
                continue;
            }
            match viewer.read(&id, &v) {
                contract::PlaylistRead::Hidden => {}
                contract::PlaylistRead::NameOnly => {
                    budget.push(
                        &mut locked_playlists,
                        label(locked_playlist(&id, "normal", &v)),
                    )?;
                }
                contract::PlaylistRead::Full => {
                    budget.push(&mut documents, label(wire_normal(c, &id, &v)?))?;
                }
            }
        }
    }
    let mut smart_revision = Value::Null;
    let mut smart_document_version = 1;
    if let Some(settings) = smart_raw(c)? {
        let typed: amp_core::show::Settings =
            serde_json::from_value(settings.clone()).map_err(|e| e.to_string())?;
        typed.validate()?;
        smart_document_version = typed.version;
        smart_revision = rev(&settings);
        for rules in settings["playlists"]
            .as_array()
            .ok_or("Invalid smart settings")?
        {
            let id = format!("smart_{}", rules["id"].as_str().ok_or("Invalid smart ID")?);
            match viewer.read(&id, rules) {
                contract::PlaylistRead::Hidden => {}
                contract::PlaylistRead::NameOnly => budget.push(
                    &mut locked_playlists,
                    label(locked_playlist(&id, "smart", rules)),
                )?,
                contract::PlaylistRead::Full => {
                    budget.push(&mut documents, label(wire_smart(&settings, rules)))?;
                }
            }
        }
        if let Some(gone) = settings[contract::DELETED_RULES].as_object() {
            for id in gone.keys().take(1000usize.saturating_sub(deleted.len())) {
                deleted.push(json!({"document_id":format!("smart_{id}"),"kind":"smart","revision":smart_revision}));
            }
        }
    }
    let paired_devices: Vec<_> = if viewer.paired {
        viewer
            .devices
            .iter()
            .filter(|(_, (_, status))| *status == devices::Status::Paired)
            .map(|(id, (name, _))| json!({"id":id,"name":name}))
            .collect()
    } else {
        Vec::new()
    };
    let playback = amp_core::loudness::settings::load(&c.root)?;
    let mut token_hash = Sha256::new();
    token_hash.update(budget.finish().as_bytes());
    token_hash.update(serde_json::to_vec(&playback).map_err(|e| e.to_string())?);
    token_hash.update(serde_json::to_vec(&paired_devices).map_err(|e| e.to_string())?);
    let token = format!("{:x}", token_hash.finalize());
    let response = json!({"protocol":1,"server_id":c.server_id,"library_id":c.library_id,"snapshot_token":token,"playback":playback,"documents":documents,"locked_playlists":locked_playlists,"playlist_visibility":true,"playlist_access":true,"paired_devices":paired_devices,"smart_revision":smart_revision,"deleted":deleted,"deletes_supported":true,"automatic_client_sync":false,"max_smart_document_version":5,"smart_document_version":smart_document_version});
    let mut hash = Sha256::new();
    let mut writer = BudgetWriter {
        remaining: MAX_SNAPSHOT,
        written: 0,
        hash: &mut hash,
    };
    serde_json::to_writer(&mut writer, &response).map_err(|e| e.to_string())?;
    Ok(response)
}

fn locked_playlist(id: &str, kind: &str, document: &Value) -> Value {
    json!({
        "document_id": id,
        "kind": kind,
        "owner_device": contract::owner(document),
        "locked": true,
        "name": document["name"],
    })
}

async fn snapshot(State(c): State<Arc<Cast>>, h: HeaderMap) -> Response {
    if let Some(response) = read_failure(&c, &h) {
        return response;
    }
    let viewer = devices::verified(&h).map(str::to_owned);
    match tokio::task::spawn_blocking(move || collect_for(&c, viewer.as_deref())).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
        Err(e) => error(StatusCode::SERVICE_UNAVAILABLE, e),
    }
}
#[derive(serde::Serialize, Deserialize)]
struct Ledger {
    request_digest: String,
    proposal: Operation,
    #[serde(default)]
    result: Option<Value>,
}
fn sync_parent(p: &Path) -> Result<(), String> {
    #[cfg(not(unix))]
    let _ = p;
    #[cfg(unix)]
    fs::File::open(p.parent().ok_or("Missing ledger parent")?)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn uncertain(c: &Cast, op: &Operation, reason: impl ToString) -> Value {
    let current = canonical(c, op);
    json!({"status":"uncertain","operation_id":op.operation_id,"proposal":op,"current":current.as_ref().ok(),"current_error":current.err(),"reason":reason.to_string(),"retry_publication":false})
}
fn publish(c: &Cast, op: &Operation, actor: &Actor) -> Result<(), String> {
    verify_library(c)?;
    let (path, current, mut proposed) = match op.kind {
        Kind::Normal => {
            let path = normal_path(c, &op.document_id)?;
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let path = normal_path(c, &op.document_id)?;
            let current = raw(&path)?;
            let live = current.as_ref().filter(|v| !contract::is_deleted(v));
            if (op.action == Action::Create) != current.is_none()
                || (op.action != Action::Create && live.is_none())
            {
                return Err("Create/update existence conflict".into());
            }
            permitted(live, actor)?;
            let owner = if op.action == Action::Create {
                actor.device.clone().map(Value::String)
            } else {
                live.and_then(|live| live.get(contract::OWNER).cloned())
            };
            let mut p = if op.action == Action::Delete {
                let live = live.ok_or("Playlist already deleted")?;
                json!({"version":1,"name":live["name"],"tracks":[],
                    contract::DELETED:{"at":now(),"by":op.device_id}})
            } else {
                let mut p = op.document.clone().ok_or("Missing document")?;
                let refs: Vec<TrackRef> =
                    serde_json::from_value(p["tracks"].clone()).map_err(|e| e.to_string())?;
                p["tracks"] = json!(
                    refs.into_iter()
                        .map(|r| r.relative_path)
                        .collect::<Vec<_>>()
                );
                p
            };
            if let Some(owner) = owner {
                p[contract::OWNER] = owner;
            }
            if let Some(visibility) = op.creation_visibility {
                p[contract::VISIBILITY] = json!(visibility);
                p[contract::SHARE_GENERATION] = json!(amp_core::coordination::token());
            }
            (path, current, p)
        }
        Kind::Smart => {
            let path = smart_path(c);
            checked_path(c, &path)?;
            fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            if !path
                .parent()
                .unwrap()
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(&c.root)
            {
                return Err("Smart folder leaves library".into());
            }
            if path.exists()
                && !path
                    .canonicalize()
                    .map_err(|e| e.to_string())?
                    .starts_with(&c.root)
            {
                return Err("Smart settings leave library".into());
            }
            let current = raw(&path)?;
            if current
                .as_ref()
                .and_then(|v| v["version"].as_u64())
                .is_some_and(|v| v > u64::from(op.document_version))
            {
                return Err("Smart document schema downgrade rejected".into());
            }
            let mut p = current
                .clone()
                .unwrap_or_else(|| json!({"version":op.document_version,"playlists":[]}));
            let rules = p["playlists"]
                .as_array_mut()
                .ok_or("Invalid smart settings")?;
            let index = rules
                .iter()
                .position(|r| r["id"].as_str() == op.document_id.strip_prefix("smart_"));
            if (op.action == Action::Create) != index.is_none() {
                return Err("Create/update existence conflict".into());
            }
            permitted(index.map(|i| &rules[i]), actor)?;
            let id = op
                .document_id
                .strip_prefix("smart_")
                .unwrap_or_default()
                .to_owned();
            if op.action == Action::Delete {
                rules.remove(index.ok_or("Smart Playlist already deleted")?);
                let gone = p
                    .as_object_mut()
                    .ok_or("Invalid smart settings")?
                    .entry(contract::DELETED_RULES)
                    .or_insert_with(|| json!({}));
                gone.as_object_mut()
                    .ok_or("Invalid smart settings")?
                    .insert(id, json!({"at":now(),"by":op.device_id}));
            } else {
                let previous_hint = index
                    .and_then(|i| rules[i].get("source_root_hint"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let requested_hint = op
                    .document
                    .as_ref()
                    .and_then(|d| d.get("source_root_hint"))
                    .cloned()
                    .unwrap_or(Value::Null);
                if previous_hint != requested_hint {
                    return Err(
                        "Source root hints are opaque and cannot be remapped by synchronization"
                            .into(),
                    );
                }
                let owner = match index {
                    Some(i) => rules[i].get(contract::OWNER).cloned(),
                    None => actor.device.clone().map(Value::String),
                };
                let mut document = op.document.clone().ok_or("Missing document")?;
                if let Some(owner) = owner {
                    document[contract::OWNER] = owner;
                }
                if let Some(visibility) = op.creation_visibility {
                    document[contract::VISIBILITY] = json!(visibility);
                    document[contract::SHARE_GENERATION] = json!(amp_core::coordination::token());
                }
                if let Some(i) = index {
                    rules[i] = document;
                } else {
                    rules.push(document);
                }
                if let Some(gone) = p
                    .get_mut(contract::DELETED_RULES)
                    .and_then(Value::as_object_mut)
                {
                    gone.remove(&id);
                }
            }
            p["version"] = json!(op.document_version);
            let typed: amp_core::show::Settings =
                serde_json::from_value(p.clone()).map_err(|e| e.to_string())?;
            typed.validate()?;
            (path, current, p)
        }
    };
    let current_rev = current.as_ref().map(rev).filter(|r| !r.is_null());
    if current_rev != op.base_revision {
        return Err("Revision conflict; canonical version retained".into());
    }
    if let Some(base) = &op.base_revision {
        proposed["_amp_sync"] = base.clone();
    } else {
        proposed
            .as_object_mut()
            .ok_or("Expected document")?
            .remove("_amp_sync");
    }
    // Existing writer locks and rechecks the baseline, including catalog-aware publication.
    amp_core::coordination::save_document(&path, &proposed, &op.library_id)
}
#[cfg(test)]
fn execute(c: &Cast, op: Operation) -> Result<(StatusCode, Value), String> {
    execute_as(c, op, &Actor::server())
}
fn execute_as(c: &Cast, op: Operation, actor: &Actor) -> Result<(StatusCode, Value), String> {
    op.validate(
        &c.server_id,
        c.library_id.as_deref().ok_or("Missing Library ID")?,
    )?;
    verify_library(c)?;
    let digest = op.request_digest()?;
    let config = c
        .config_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or("Private server config required")?;
    let dir = config.join("playlist-sync/operations");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    sync_parent(&dir)?;
    sync_parent(dir.parent().unwrap())?;
    let key = format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(&json!([
                op.server_id,
                op.library_id,
                op.device_id,
                op.operation_id
            ]))
            .unwrap()
        )
    );
    let path = dir.join(format!("{key}.json"));
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let old: Ledger = match fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
            {
                Some(v) => v,
                None => {
                    return Ok((
                        StatusCode::CONFLICT,
                        uncertain(c, &op, "Incomplete intent; review retained request"),
                    ));
                }
            };
            if old.request_digest != digest {
                return Ok((
                    StatusCode::CONFLICT,
                    json!({"status":"operation_id_reused","operation_id":op.operation_id}),
                ));
            }
            return Ok(if let Some(result) = old.result {
                // Windows FlushFileBuffers requires a handle opened with write access.
                if let Err(e) = fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.sync_all())
                    .map_err(|e| e.to_string())
                    .and_then(|_| sync_parent(&path))
                {
                    return Ok((StatusCode::CONFLICT, uncertain(c, &op, e)));
                }
                (StatusCode::OK, result)
            } else {
                (
                    StatusCode::CONFLICT,
                    uncertain(
                        c,
                        &old.proposal,
                        "Unacknowledged intent; publication must not be replayed",
                    ),
                )
            });
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut ledger = Ledger {
        request_digest: digest,
        proposal: op.clone(),
        result: None,
    };
    file.write_all(&serde_json::to_vec(&ledger).map_err(|e| e.to_string())?)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    drop(file);
    sync_parent(&path)?;
    if let Err(e) = publish(c, &op, actor) {
        return Ok((StatusCode::CONFLICT, uncertain(c, &op, e)));
    }
    // Read-back is necessary but not sufficient if another writer interleaved.
    let current = match canonical(c, &op) {
        Ok(v) => v,
        Err(e) => return Ok((StatusCode::CONFLICT, uncertain(c, &op, e))),
    };
    let published = match op.action {
        Action::Delete => current["deleted"] == true,
        _ => {
            let expected = op.document.as_ref().unwrap();
            let mut read_doc = current["document"].clone();
            // Publication adds internal revision only; wire document retains all user fields.
            if op.kind == Kind::Normal {
                read_doc.as_object_mut().map(|o| o.remove("_amp_sync"));
            }
            &read_doc == expected
        }
    };
    if !published {
        return Ok((
            StatusCode::CONFLICT,
            uncertain(c, &op, "Publication interleaved before acknowledgment"),
        ));
    }
    let result = json!({"protocol":1,"server_id":c.server_id,"library_id":c.library_id,"status":"applied","operation_id":op.operation_id,"canonical":current});
    ledger.result = Some(result.clone());
    if let Err(e) = amp_core::coordination::atomic_write(&path, &ledger) {
        return Ok((StatusCode::CONFLICT, uncertain(c, &op, e)));
    }
    Ok((StatusCode::OK, result))
}
async fn apply(State(c): State<Arc<Cast>>, h: HeaderMap, Json(op): Json<Operation>) -> Response {
    if let Some(response) = authority_failure(&c, &h) {
        return response;
    }
    if let Err(e) = op.validate(&c.server_id, c.library_id.as_deref().unwrap()) {
        return error(StatusCode::BAD_REQUEST, e);
    }
    // A paired device writes only under its own ID.
    if !c.authorized(&h) && devices::verified(&h).is_some_and(|device| device != op.device_id) {
        return error(
            StatusCode::FORBIDDEN,
            "This device can only change its own playlists.",
        );
    }
    let actor = Actor::of(&c, &h);
    if op.creation_visibility.is_some() && actor.device.is_none() {
        return error(
            StatusCode::FORBIDDEN,
            "Pair this device to share its playlists",
        );
    }
    match tokio::task::spawn_blocking(move || {
        // Refuse cleanly before recording an intent; publication checks again.
        if let Err(reason) = stored(&c, &op)
            .and_then(|current| permitted(current.as_ref(), &actor).map_err(str::to_owned))
        {
            return Ok((
                StatusCode::FORBIDDEN,
                json!({"code":"playlist_not_yours","error":reason}),
            ));
        }
        execute_as(&c, op, &actor)
    })
    .await
    {
        Ok(Ok((code, v))) => (code, Json(v)).into_response(),
        Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
        Err(e) => error(StatusCode::SERVICE_UNAVAILABLE, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amp_core::playlist_sync_contract::PROTOCOL;
    use axum::http::Request;
    use tower::ServiceExt;
    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        config: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("music");
            let config = dir.path().join("private");
            fs::create_dir_all(&root).unwrap();
            fs::create_dir_all(&config).unwrap();
            let root = root.canonicalize().unwrap();
            Self {
                _dir: dir,
                root,
                config,
            }
        }
        fn cast(&self) -> Arc<Cast> {
            let c = Cast::with_identity(
                self.root.clone(),
                amp_core::scan(&self.root).unwrap(),
                Some("secret".into()),
                "server".into(),
                "station".into(),
                "Fixture".into(),
            );
            *c.config_dir.lock().unwrap() = Some(self.config.clone());
            c
        }
        fn op(&self, id: &str) -> Operation {
            let c = self.cast();
            let library = c.library_id.clone().unwrap();
            let path = "missing/song.mp3";
            let track = json!({"library_id":library,"relative_path":path,"track_key":format!("song_{:x}",Sha256::digest(path.as_bytes()))});
            Operation {
                protocol: PROTOCOL,
                operation_id: id.into(),
                device_id: "phone".into(),
                server_id: "server".into(),
                library_id: library,
                document_id: "normal_saved".into(),
                kind: Kind::Normal,
                document_version: 1,
                action: Action::Create,
                creation_visibility: None,
                base_revision: None,
                document: Some(
                    json!({"version":1,"name":"Keep","companion_available":true,"tracks":[track.clone(),track],"future":{"preserved":true}}),
                ),
            }
        }
        fn intent(&self, op: &Operation) {
            let dir = self.config.join("playlist-sync/operations");
            fs::create_dir_all(&dir).unwrap();
            let key = format!(
                "{:x}",
                Sha256::digest(
                    serde_json::to_vec(&json!([
                        op.server_id,
                        op.library_id,
                        op.device_id,
                        op.operation_id
                    ]))
                    .unwrap()
                )
            );
            amp_core::coordination::atomic_write(
                &dir.join(format!("{key}.json")),
                &Ledger {
                    request_digest: op.request_digest().unwrap(),
                    proposal: op.clone(),
                    result: None,
                },
            )
            .unwrap();
        }
    }
    #[test]
    fn normal_roundtrip_keeps_order_duplicates_unresolved_and_extensions() {
        let f = Fixture::new();
        let c = f.cast();
        let op = f.op("one");
        let (status, result) = execute(&c, op.clone()).unwrap();
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["canonical"]["document"], op.document.unwrap());
        let snapshot = collect(&c).unwrap();
        assert_eq!(snapshot["documents"].as_array().unwrap().len(), 1);
        let stored = raw(&f.root.join("ampdj/playlists/saved.json"))
            .unwrap()
            .unwrap();
        assert_eq!(
            stored["tracks"],
            json!(["missing/song.mp3", "missing/song.mp3"])
        );
        assert_eq!(stored["companion_available"], true);
        assert_eq!(stored["future"]["preserved"], true);
        amp_core::catalog_db::compact(&f.root).unwrap();
        assert_eq!(
            collect(&f.cast()).unwrap()["documents"],
            snapshot["documents"]
        );
    }
    #[test]
    fn smart_roundtrip_preserves_container_and_rule_extensions() {
        let f = Fixture::new();
        let c = f.cast();
        fs::create_dir_all(f.root.join("ampdj")).unwrap();
        let mut settings = serde_json::to_value(amp_core::show::Settings::default()).unwrap();
        settings["future_container"] = json!({"keep":1});
        settings["playlists"][0]["source_root_hint"] = json!("C:\\Music");
        amp_core::coordination::atomic_write(&smart_path(&c), &settings).unwrap();
        let current = raw(&smart_path(&c)).unwrap().unwrap();
        let mut op = f.op("smart");
        op.kind = Kind::Smart;
        op.action = Action::Update;
        op.document_id = "smart_demo".into();
        op.base_revision = Some(rev(&current));
        let mut rules = current["playlists"][0].clone();
        rules["future_rule"] = json!({"keep":2});
        rules["companion_available"] = json!(true);
        op.document = Some(rules.clone());
        let (status, result) = execute(&c, op).unwrap();
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["canonical"]["document"], rules);
        assert_eq!(
            raw(&smart_path(&c)).unwrap().unwrap()["future_container"],
            json!({"keep":1})
        );
    }
    #[test]
    fn durable_ack_replays_exact_request_but_rejects_reused_id() {
        let f = Fixture::new();
        let op = f.op("repeat");
        let (status, ack) = execute(&f.cast(), op.clone()).unwrap();
        assert_eq!(status, StatusCode::OK);
        let (status, replayed) = execute(&f.cast(), op.clone()).unwrap();
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ack, replayed);
        let mut changed = op;
        changed.document.as_mut().unwrap()["name"] = json!("Changed");
        let (status, error) = execute(&f.cast(), changed).unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error["status"], "operation_id_reused");
        assert_eq!(
            collect(&f.cast()).unwrap()["documents"][0]["document"]["name"],
            "Keep"
        );
    }
    #[test]
    fn stale_cas_preserves_latest_and_unacknowledged_proposal() {
        let f = Fixture::new();
        let (_, ack) = execute(&f.cast(), f.op("create")).unwrap();
        let mut first = f.op("first");
        first.action = Action::Update;
        first.base_revision = Some(ack["canonical"]["revision"].clone());
        first.document.as_mut().unwrap()["name"] = json!("First");
        let mut stale = first.clone();
        stale.operation_id = "stale".into();
        stale.document.as_mut().unwrap()["name"] = json!("Stale");
        assert_eq!(execute(&f.cast(), first).unwrap().0, StatusCode::OK);
        let (status, result) = execute(&f.cast(), stale.clone()).unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(result["proposal"]["document"]["name"], "Stale");
        assert_eq!(result["current"]["document"]["name"], "First");
        assert_eq!(execute(&f.cast(), stale).unwrap().1["status"], "uncertain");
    }
    #[test]
    fn interrupted_intent_never_publishes_or_replays() {
        let f = Fixture::new();
        let op = f.op("crash-intent");
        f.intent(&op);
        let (status, result) = execute(&f.cast(), op).unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(result["status"], "uncertain");
        assert!(!f.root.join("ampdj/playlists/saved.json").exists());
    }
    #[test]
    fn interrupted_after_publish_never_infers_ack_or_overwrites_later_edit() {
        let f = Fixture::new();
        let op = f.op("crash-publish");
        f.intent(&op);
        publish(&f.cast(), &op, &Actor::server()).unwrap();
        let (_, interrupted) = execute(&f.cast(), op.clone()).unwrap();
        assert_eq!(interrupted["status"], "uncertain");
        let old = canonical(&f.cast(), &op).unwrap();
        let mut later = f.op("later");
        later.action = Action::Update;
        later.base_revision = Some(old["revision"].clone());
        later.document.as_mut().unwrap()["name"] = json!("Desktop later");
        assert_eq!(execute(&f.cast(), later).unwrap().0, StatusCode::OK);
        let (status, result) = execute(&f.cast(), op.clone()).unwrap();
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(result["status"], "uncertain");
        assert_eq!(result["current"]["document"]["name"], "Desktop later");
        assert_eq!(
            canonical(&f.cast(), &op).unwrap()["revision"],
            result["current"]["revision"]
        );
    }
    #[test]
    fn concurrent_duplicate_operation_publishes_once() {
        let f = Fixture::new();
        let c = f.cast();
        let op = f.op("concurrent");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let a = {
            let c = c.clone();
            let op = op.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                execute(&c, op).unwrap()
            })
        };
        barrier.wait();
        let b = execute(&c, op.clone()).unwrap();
        let a = a.join().unwrap();
        assert!(a.0 == StatusCode::OK || b.0 == StatusCode::OK);
        assert_eq!(canonical(&c, &op).unwrap()["revision"]["revision"], 1);
    }
    #[test]
    fn smart_create_uses_container_baseline_and_does_not_replace_other_rules() {
        let f = Fixture::new();
        let c = f.cast();
        let mut op = f.op("smart-first");
        op.kind = Kind::Smart;
        op.document_id = "smart_demo".into();
        op.document =
            Some(serde_json::to_value(&amp_core::show::Settings::default().playlists[0]).unwrap());
        let (_, ack) = execute(&c, op.clone()).unwrap();
        assert_eq!(ack["status"], "applied");
        op.operation_id = "smart-next".into();
        op.document_id = "smart_second".into();
        op.base_revision = Some(ack["canonical"]["revision"].clone());
        op.document.as_mut().unwrap()["id"] = json!("second");
        assert_eq!(execute(&c, op).unwrap().0, StatusCode::OK);
        assert_eq!(
            collect(&c).unwrap()["documents"].as_array().unwrap().len(),
            2
        );
    }
    #[test]
    fn wrong_mounted_library_and_conflict_artifacts_are_not_published() {
        let f = Fixture::new();
        let c = f.cast();
        let op = f.op("library-changed");
        fs::create_dir_all(f.root.join("ampdj/playlists")).unwrap();
        fs::write(
            f.root
                .join("ampdj/playlists/saved.json.conflict-retained.json"),
            b"not a canonical playlist",
        )
        .unwrap();
        assert_eq!(collect(&c).unwrap()["documents"], json!([]));
        amp_core::coordination::atomic_write(
            &f.root.join("ampdj/library.json"),
            &json!({"version":1,"id":"other"}),
        )
        .unwrap();
        assert!(execute(&c, op).is_err());
        assert!(!f.config.join("playlist-sync").exists());
    }
    #[cfg(unix)]
    #[test]
    fn symbolic_link_cannot_redirect_playlist_publication() {
        let f = Fixture::new();
        let c = f.cast();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), f.root.join("ampdj/playlists")).unwrap();
        assert!(execute(&c, f.op("symlink")).unwrap().1["status"] == "uncertain");
        assert!(!outside.path().join("saved.json").exists());
    }
    #[tokio::test]
    async fn snapshot_distinguishes_stale_pairing_without_disclosing_to_unauthorized_callers() {
        let f = Fixture::new();
        let c = f.cast();
        for (password, expected) in [
            ("secret", "playlist_binding_changed"),
            ("wrong", "playlist_access_denied"),
        ] {
            let response = router(c.clone())
                .oneshot(
                    Request::get("/api/sync/v1/playlists")
                        .header("x-amp-password", password)
                        .header("x-amp-server", "old-server")
                        .header("x-amp-library", c.library_id.as_deref().unwrap())
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["code"], expected);
            assert!(body.get("server_id").is_none());
            assert!(body.get("library_id").is_none());
        }
        assert!(!f.config.join("playlist-sync").exists());
    }

    struct Device {
        _dir: tempfile::TempDir,
        key: amp_core::device_auth::DeviceKey,
    }
    fn device(id: &str) -> Device {
        let dir = tempfile::tempdir().unwrap();
        let key = amp_core::device_auth::DeviceKey::load_from(dir.path(), id.into()).unwrap();
        Device { _dir: dir, key }
    }
    async fn send(
        c: &Arc<Cast>,
        who: Option<&Device>,
        password: bool,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .header("x-amp-server", "server")
            .header("x-amp-library", c.library_id.clone().unwrap());
        if password {
            request = request.header("x-amp-password", "secret");
        }
        if let Some(who) = who {
            for (name, value) in who.key.headers(method, path) {
                request = request.header(name, value);
            }
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let response = router(c.clone())
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }
    async fn pair(c: &Arc<Cast>, who: &Device) {
        let body = json!({"name":who.key.id(),"public_key":who.key.public_key()});
        assert_eq!(
            send(c, Some(who), false, "POST", "/api/devices/pair", Some(body))
                .await
                .0,
            StatusCode::OK
        );
    }
    async fn post(
        c: &Arc<Cast>,
        who: Option<&Device>,
        password: bool,
        op: &Operation,
    ) -> (StatusCode, Value) {
        send(
            c,
            who,
            password,
            "POST",
            "/api/sync/v1/playlist-operations",
            Some(serde_json::to_value(op).unwrap()),
        )
        .await
    }
    async fn snapshot_for(c: &Arc<Cast>, who: Option<&Device>) -> Value {
        send(c, who, false, "GET", "/api/sync/v1/playlists", None)
            .await
            .1
    }
    #[tokio::test]
    async fn paired_playlist_view_includes_devices_without_playlists() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, tablet) = (device("phone"), device("tablet"));
        pair(&c, &phone).await;
        let before = snapshot_for(&c, Some(&phone)).await;
        pair(&c, &tablet).await;
        let after = snapshot_for(&c, Some(&phone)).await;
        assert_eq!(
            after["paired_devices"],
            json!([{"id":"phone","name":"phone"},{"id":"tablet","name":"tablet"}])
        );
        assert_eq!(before["documents"], after["documents"]);
        assert_ne!(before["snapshot_token"], after["snapshot_token"]);
        assert_eq!(collect_for(&c, None).unwrap()["paired_devices"], json!([]));
    }
    #[tokio::test]
    async fn playlist_snapshot_limits_visibility_before_encoding_tracks() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, laptop) = (device("phone"), device("laptop"));
        pair(&c, &phone).await;
        pair(&c, &laptop).await;
        assert_eq!(
            post(&c, Some(&phone), false, &f.op("mine")).await.0,
            StatusCode::OK
        );
        let path = normal_path(&c, "normal_saved").unwrap();
        let mut stored = raw(&path).unwrap().unwrap();
        let public = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(
            public["documents"][0]["document"]["tracks"]
                .as_array()
                .unwrap()
                .len(),
            2
        );

        stored[contract::VISIBILITY] = json!("unlisted");
        amp_core::coordination::atomic_write(&path, &stored).unwrap();
        let unlisted = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(unlisted["documents"], json!([]));
        assert_eq!(
            unlisted["locked_playlists"],
            json!([{
                "document_id": "normal_saved", "kind": "normal", "owner_device": "phone",
                "owner_name": "phone", "locked": true, "name": "Keep"
            }])
        );
        assert_ne!(public["snapshot_token"], unlisted["snapshot_token"]);
        let unpaired = collect_for(&c, None).unwrap();
        assert_eq!(unpaired["documents"], json!([]));
        assert_eq!(unpaired["locked_playlists"], json!([]));

        stored[contract::VISIBILITY] = json!("private");
        amp_core::coordination::atomic_write(&path, &stored).unwrap();
        let private = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(private["documents"], json!([]));
        assert_eq!(private["locked_playlists"], json!([]));
        assert_ne!(unlisted["snapshot_token"], private["snapshot_token"]);
        let own = snapshot_for(&c, Some(&phone)).await;
        assert_eq!(own["documents"][0]["visibility"], "private");
        assert!(
            own["documents"][0]["document"]
                .get(contract::VISIBILITY)
                .is_none()
        );
        assert_eq!(
            own["documents"][0]["document"]["tracks"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let mut update = f.op("rename-mine");
        update.action = Action::Update;
        update.base_revision = Some(own["documents"][0]["revision"].clone());
        update.document.as_mut().unwrap()["name"] = json!("Still private");
        let (status, response) = post(&c, Some(&phone), false, &update).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["canonical"]["visibility"], "private");
    }

    #[tokio::test]
    async fn approved_playlist_access_is_scoped_to_the_requesting_device() {
        let f = Fixture::new();
        let c = f.cast();
        let (owner, laptop, other) = (device("phone"), device("laptop"), device("other"));
        for client in [&owner, &laptop, &other] {
            pair(&c, client).await;
        }
        let mut create = f.op("unlisted");
        create.creation_visibility = Some(contract::Visibility::Unlisted);
        assert_eq!(
            post(&c, Some(&owner), false, &create).await.0,
            StatusCode::OK
        );
        let request = json!({"document_id":"normal_saved"});
        assert_eq!(
            send(
                &c,
                None,
                false,
                "POST",
                "/api/requests",
                Some(request.clone())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        let (status, asked) = send(
            &c,
            Some(&laptop),
            false,
            "POST",
            "/api/requests",
            Some(request),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let answer = format!("/api/requests/{}/answer", asked["id"].as_str().unwrap());
        let share = json!({"share":true});
        assert_eq!(
            send(
                &c,
                Some(&other),
                false,
                "POST",
                &answer,
                Some(share.clone())
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            send(&c, Some(&owner), false, "POST", &answer, Some(share))
                .await
                .0,
            StatusCode::OK
        );

        let followed = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(followed["documents"][0]["document_id"], "normal_saved");
        assert_eq!(followed["documents"][0]["visibility"], "unlisted");
        assert_eq!(followed["locked_playlists"], json!([]));
        let stranger = snapshot_for(&c, Some(&other)).await;
        assert_eq!(stranger["documents"], json!([]));
        assert_eq!(
            stranger["locked_playlists"][0]["document_id"],
            "normal_saved"
        );
    }

    #[tokio::test]
    async fn private_link_gives_paired_read_access_until_visibility_changes() {
        let f = Fixture::new();
        let c = f.cast();
        let (owner, laptop, other) = (device("phone"), device("laptop"), device("other"));
        for client in [&owner, &laptop, &other] {
            pair(&c, client).await;
        }
        let mut create = f.op("private-link");
        create.creation_visibility = Some(contract::Visibility::Private);
        let (status, created) = post(&c, Some(&owner), false, &create).await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let (status, link) = send(
            &c,
            Some(&owner),
            false,
            "POST",
            "/api/playlist-links",
            Some(json!({"document_id":"normal_saved"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{link}");
        let redeem = json!({"code":link["code"]});
        assert_eq!(
            send(
                &c,
                None,
                false,
                "POST",
                "/api/playlist-links/open",
                Some(redeem.clone())
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(
                &c,
                Some(&laptop),
                false,
                "POST",
                "/api/playlist-links/open",
                Some(redeem.clone())
            )
            .await
            .0,
            StatusCode::OK
        );
        let own = snapshot_for(&c, Some(&owner)).await;
        let followed = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(followed["documents"], own["documents"]);
        assert!(
            snapshot_for(&c, Some(&other)).await["documents"]
                .as_array()
                .unwrap()
                .is_empty()
        );

        let revision = &own["documents"][0]["revision"];
        let path = "/api/sync/v1/playlists/normal_saved/visibility";
        assert_eq!(
            send(
                &c,
                Some(&owner),
                false,
                "PUT",
                path,
                Some(json!({"visibility":"unlisted","expected_revision":revision}))
            )
            .await
            .0,
            StatusCode::NO_CONTENT
        );
        let after = snapshot_for(&c, Some(&owner)).await;
        assert_eq!(send(&c, Some(&owner), false, "PUT", path, Some(json!({"visibility":"private","expected_revision":after["documents"][0]["revision"]}))).await.0, StatusCode::NO_CONTENT);
        assert_eq!(
            send(
                &c,
                Some(&laptop),
                false,
                "POST",
                "/api/playlist-links/open",
                Some(redeem)
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            snapshot_for(&c, Some(&laptop)).await["documents"],
            json!([])
        );
    }

    #[tokio::test]
    async fn new_private_playlist_is_hidden_from_its_first_snapshot() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, laptop) = (device("phone"), device("laptop"));
        pair(&c, &phone).await;
        pair(&c, &laptop).await;
        let mut create = f.op("private-on-create");
        create.creation_visibility = Some(contract::Visibility::Private);
        assert_eq!(post(&c, None, true, &create).await.0, StatusCode::FORBIDDEN);
        let (status, result) = post(&c, Some(&phone), false, &create).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["canonical"]["visibility"], "private");
        assert_eq!(
            result["canonical"]["document"],
            *create.document.as_ref().unwrap()
        );
        let other = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(other["documents"], json!([]));
        assert_eq!(other["locked_playlists"], json!([]));
    }

    #[tokio::test]
    async fn visibility_changes_apply_only_to_the_owners_playlist() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, laptop) = (device("phone"), device("laptop"));
        pair(&c, &phone).await;
        pair(&c, &laptop).await;
        let (status, created) = post(&c, Some(&phone), false, &f.op("mine")).await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let path = "/api/sync/v1/playlists/normal_saved/visibility";
        let revision = &created["canonical"]["revision"];
        let change = json!({"visibility":"private", "expected_revision":revision});

        assert_eq!(
            send(&c, Some(&laptop), false, "PUT", path, Some(change.clone()))
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            send(&c, None, true, "PUT", path, Some(change.clone()))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            send(&c, Some(&phone), false, "PUT", path, Some(change.clone()))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            send(&c, Some(&phone), false, "PUT", path, Some(change))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        let stale = json!({"visibility":"public", "expected_revision":revision});
        assert_eq!(
            send(&c, Some(&phone), false, "PUT", path, Some(stale))
                .await
                .0,
            StatusCode::CONFLICT
        );

        let owner_view = snapshot_for(&c, Some(&phone)).await;
        assert_eq!(owner_view["documents"][0]["visibility"], "private");
        assert_eq!(
            owner_view["documents"][0]["document"],
            created["canonical"]["document"]
        );
        let other_view = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(other_view["documents"], json!([]));
        assert_eq!(other_view["locked_playlists"], json!([]));
    }

    #[tokio::test]
    async fn locked_playlist_is_unavailable_on_library_read_surfaces() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, laptop) = (device("phone"), device("laptop"));
        pair(&c, &phone).await;
        pair(&c, &laptop).await;
        assert_eq!(
            post(&c, Some(&phone), false, &f.op("mine")).await.0,
            StatusCode::OK
        );
        let path = normal_path(&c, "normal_saved").unwrap();
        let mut stored = raw(&path).unwrap().unwrap();
        stored[contract::VISIBILITY] = json!("unlisted");
        amp_core::coordination::atomic_write(&path, &stored).unwrap();

        let mut settings = serde_json::to_value(amp_core::show::Settings::default()).unwrap();
        let smart = &mut settings["playlists"][0];
        let smart_id = format!("smart_{}", smart["id"].as_str().unwrap());
        smart["name"] = json!("Hidden mix");
        smart[contract::OWNER] = json!("phone");
        smart[contract::VISIBILITY] = json!("private");
        amp_core::coordination::atomic_write(&smart_path(&c), &settings).unwrap();

        for id in ["normal_saved", &smart_id] {
            let library = c.library_id.as_deref().unwrap();
            let query = format!("library_id={library}&playlist_id={id}");
            let contents = format!("/api/player/playlist/contents?{query}");
            let stream = format!("/api/player/playlist?{query}");
            assert_eq!(
                send(&c, Some(&laptop), false, "GET", &contents, None)
                    .await
                    .0,
                StatusCode::NOT_FOUND
            );
            assert_eq!(
                send(&c, Some(&laptop), false, "GET", &stream, None).await.0,
                StatusCode::NOT_FOUND
            );
            assert_eq!(
                send(&c, Some(&phone), false, "GET", &contents, None)
                    .await
                    .0,
                StatusCode::OK
            );
        }

        let (status, studio) = send(&c, None, true, "GET", "/api/studio/playlists", None).await;
        assert_eq!(status, StatusCode::OK, "{studio}");
        assert!(!studio.to_string().contains("Hidden mix"));
        assert!(!studio.to_string().contains("normal_saved"));
    }

    #[tokio::test]
    async fn playlists_belong_to_the_device_that_made_them() {
        let f = Fixture::new();
        let c = f.cast();
        let (phone, laptop) = (device("phone"), device("laptop"));
        pair(&c, &phone).await;
        pair(&c, &laptop).await;
        let created = post(&c, Some(&phone), false, &f.op("mine")).await;
        assert_eq!(created.0, StatusCode::OK, "{}", created.1);
        let snapshot = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(snapshot["documents"][0]["owner_device"], "phone");
        assert_eq!(snapshot["documents"][0]["owner_name"], "phone");
        assert!(
            snapshot["documents"][0]["document"]
                .get(contract::OWNER)
                .is_none()
        );
        let mut edit = f.op("edit");
        edit.action = Action::Update;
        edit.base_revision = Some(created.1["canonical"]["revision"].clone());
        edit.document.as_mut().unwrap()["name"] = json!("Changed");
        // Another device can't change it, and neither can the server password.
        let mut other = edit.clone();
        other.device_id = "laptop".into();
        let refused = post(&c, Some(&laptop), false, &other).await;
        assert_eq!(
            (refused.0, refused.1["code"].clone()),
            (StatusCode::FORBIDDEN, json!("playlist_not_yours"))
        );
        assert_eq!(post(&c, None, true, &edit).await.0, StatusCode::FORBIDDEN);
        let edited = post(&c, Some(&phone), false, &edit).await;
        assert_eq!(edited.0, StatusCode::OK, "{}", edited.1);
        // The owner deletes it: it leaves every device's list and isn't a playlist anymore.
        let mut delete = f.op("delete");
        delete.action = Action::Delete;
        delete.document = None;
        delete.base_revision = Some(edited.1["canonical"]["revision"].clone());
        let deleted = post(&c, Some(&phone), false, &delete).await;
        assert_eq!(deleted.0, StatusCode::OK, "{}", deleted.1);
        assert_eq!(deleted.1["canonical"]["deleted"], true);
        let snapshot = snapshot_for(&c, Some(&laptop)).await;
        assert_eq!(snapshot["documents"], json!([]));
        assert_eq!(snapshot["deleted"][0]["document_id"], "normal_saved");
        assert!(
            amp_core::Playlist::load(&f.root.join("ampdj/playlists/saved.json"), &f.root).is_err()
        );
        assert!(
            super::sharing::lists(&c)
                .unwrap()
                .iter()
                .all(|l| l["id"] != "normal_saved")
        );
    }
    #[tokio::test]
    async fn server_playlists_need_the_password_and_banned_devices_are_hidden() {
        let f = Fixture::new();
        let c = f.cast();
        let phone = device("phone");
        pair(&c, &phone).await;
        // Made with the password, not by a device: a server playlist.
        let created = post(&c, None, true, &f.op("server-made")).await;
        assert_eq!(created.0, StatusCode::OK);
        let mut edit = f.op("phone-edit");
        edit.action = Action::Update;
        edit.base_revision = Some(created.1["canonical"]["revision"].clone());
        let refused = post(&c, Some(&phone), false, &edit).await;
        assert_eq!(refused.1["error"], SERVER_PLAYLIST);
        assert_eq!(post(&c, Some(&phone), true, &edit).await.0, StatusCode::OK);
        // A banned device's playlists disappear for everyone else.
        let mut own = f.op("phone-own");
        own.document_id = "normal_phones".into();
        assert_eq!(post(&c, Some(&phone), false, &own).await.0, StatusCode::OK);
        let admin = Request::post("/api/devices/phone/ban")
            .header("x-amp-password", "secret")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router(c.clone()).oneshot(admin).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        let others = snapshot_for(&c, None).await;
        assert!(
            others["documents"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["document_id"] != "normal_phones")
        );
        let itself = snapshot_for(&c, Some(&phone)).await;
        assert!(
            itself["documents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["document_id"] == "normal_phones")
        );
    }
    #[test]
    fn smart_playlists_delete_with_a_tombstone_and_can_be_made_again() {
        let f = Fixture::new();
        let c = f.cast();
        let mut op = f.op("smart-make");
        op.kind = Kind::Smart;
        op.document_id = "smart_demo".into();
        op.document =
            Some(serde_json::to_value(&amp_core::show::Settings::default().playlists[0]).unwrap());
        op.document.as_mut().unwrap()["id"] = json!("demo");
        let (_, made) = execute(&c, op.clone()).unwrap();
        assert_eq!(made["status"], "applied", "{made}");
        let mut delete = op.clone();
        delete.operation_id = "smart-delete".into();
        delete.action = Action::Delete;
        delete.document = None;
        delete.base_revision = Some(made["canonical"]["revision"].clone());
        let (status, gone) = execute(&c, delete).unwrap();
        assert_eq!(status, StatusCode::OK, "{gone}");
        let snapshot = collect(&c).unwrap();
        assert!(
            snapshot["documents"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["document_id"] != "smart_demo")
        );
        assert!(
            snapshot["deleted"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["document_id"] == "smart_demo")
        );
        let mut again = op;
        again.operation_id = "smart-again".into();
        again.base_revision = Some(snapshot["smart_revision"].clone());
        assert_eq!(execute(&c, again).unwrap().0, StatusCode::OK);
        let snapshot = collect(&c).unwrap();
        assert!(
            snapshot["deleted"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["document_id"] != "smart_demo")
        );
    }
    #[tokio::test]
    async fn paired_devices_sync_their_own_playlists_without_the_password() {
        let f = Fixture::new();
        let c = f.cast();
        let keys = tempfile::tempdir().unwrap();
        let phone =
            amp_core::device_auth::DeviceKey::load_from(keys.path(), "phone".into()).unwrap();
        let signed = |method: &str, path: &str, body: Vec<u8>| {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .header("x-amp-server", "server")
                .header("x-amp-library", c.library_id.clone().unwrap());
            for (name, value) in phone.headers(method, path) {
                request = request.header(name, value);
            }
            request.body(Body::from(body)).unwrap()
        };
        let op = f.op("paired");
        let post = |op: &Operation| {
            signed(
                "POST",
                "/api/sync/v1/playlist-operations",
                serde_json::to_vec(op).unwrap(),
            )
        };
        // Not paired yet: the password is still needed.
        assert_eq!(
            router(c.clone()).oneshot(post(&op)).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let pair = json!({"name":"Phone","public_key":phone.public_key()})
            .to_string()
            .into_bytes();
        assert_eq!(
            router(c.clone())
                .oneshot(signed("POST", "/api/devices/pair", pair))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            router(c.clone()).oneshot(post(&op)).await.unwrap().status(),
            StatusCode::OK
        );
        // A paired device can't write under another device's name.
        let mut other = f.op("other");
        other.device_id = "laptop".into();
        assert_eq!(
            router(c.clone())
                .oneshot(post(&other))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    #[tokio::test]
    async fn auth_authority_and_delete_reject_before_ledger_writes() {
        let f = Fixture::new();
        let c = f.cast();
        let op = f.op("unauthorized");
        for (password, server, library) in [
            ("wrong", "server", op.library_id.as_str()),
            ("secret", "other", op.library_id.as_str()),
            ("secret", "server", "other"),
        ] {
            let request = Request::post("/api/sync/v1/playlist-operations")
                .header("content-type", "application/json")
                .header("x-amp-password", password)
                .header("x-amp-server", server)
                .header("x-amp-library", library)
                .body(Body::from(serde_json::to_vec(&op).unwrap()))
                .unwrap();
            assert_eq!(
                router(c.clone()).oneshot(request).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        let mut delete = op;
        delete.action = Action::Delete;
        let request = Request::post("/api/sync/v1/playlist-operations")
            .header("content-type", "application/json")
            .header("x-amp-password", "secret")
            .header("x-amp-server", "server")
            .header("x-amp-library", &delete.library_id)
            .body(Body::from(serde_json::to_vec(&delete).unwrap()))
            .unwrap();
        assert_eq!(
            router(c).oneshot(request).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert!(!f.config.join("playlist-sync").exists());
    }

    #[tokio::test]
    async fn invalid_empty_configured_secret_cannot_read_or_create_ledger() {
        let f = Fixture::new();
        let op = f.op("public-identities");
        {
            let password = Some(String::new());
            let c = Cast::with_identity(
                f.root.clone(),
                amp_core::scan(&f.root).unwrap(),
                password,
                "server".into(),
                "station".into(),
                "Fixture".into(),
            );
            *c.config_dir.lock().unwrap() = Some(f.config.clone());
            for (method, path, body) in [
                ("GET", "/api/sync/v1/playlists", Body::empty()),
                (
                    "POST",
                    "/api/sync/v1/playlist-operations",
                    Body::from(serde_json::to_vec(&op).unwrap()),
                ),
            ] {
                let req = Request::builder()
                    .method(method)
                    .uri(path)
                    .header("content-type", "application/json")
                    .header("x-amp-server", "server")
                    .header("x-amp-library", &op.library_id)
                    .header("x-amp-password", "")
                    .body(body)
                    .unwrap();
                assert_eq!(
                    router(c.clone()).oneshot(req).await.unwrap().status(),
                    StatusCode::FORBIDDEN
                );
            }
        }
        assert!(!f.config.join("playlist-sync").exists());
    }
    #[tokio::test]
    async fn trusted_lan_sync_honors_no_code_mode_but_keeps_identity_and_cross_site_guards() {
        let f = Fixture::new();
        let op = f.op("trusted-lan");
        let c = Cast::with_identity(
            f.root.clone(),
            amp_core::scan(&f.root).unwrap(),
            None,
            "server".into(),
            "station".into(),
            "Fixture".into(),
        );
        *c.config_dir.lock().unwrap() = Some(f.config.clone());
        for (server, library, cross_site) in [
            ("other", op.library_id.as_str(), false),
            ("server", "other", false),
            ("server", op.library_id.as_str(), true),
        ] {
            let mut request = Request::post("/api/sync/v1/playlist-operations")
                .header("content-type", "application/json")
                .header("x-amp-server", server)
                .header("x-amp-library", library);
            if cross_site {
                request = request.header("sec-fetch-site", "cross-site");
            }
            let response = router(c.clone())
                .oneshot(
                    request
                        .body(Body::from(serde_json::to_vec(&op).unwrap()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        assert!(!f.config.join("playlist-sync").exists());
        let response = router(c.clone())
            .oneshot(
                Request::get("/api/sync/v1/playlists")
                    .header("x-amp-server", "server")
                    .header("x-amp-library", &op.library_id)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response = router(c)
            .oneshot(
                Request::post("/api/sync/v1/playlist-operations")
                    .header("content-type", "application/json")
                    .header("x-amp-server", "server")
                    .header("x-amp-library", &op.library_id)
                    .body(Body::from(serde_json::to_vec(&op).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let reply: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(reply["status"], "applied");
    }
    #[test]
    fn legacy_space_dot_unicode_ids_roundtrip_exactly_without_new_id_relaxation() {
        let f = Fixture::new();
        let c = f.cast();
        fs::create_dir_all(f.root.join("ampdj/playlists")).unwrap();
        let stem = "Party mix.v2 – café";
        let path = f.root.join("ampdj/playlists").join(format!("{stem}.json"));
        amp_core::coordination::atomic_write(&path,&json!({"version":1,"name":"Legacy","tracks":["missing/song.mp3"],"companion_available":true})).unwrap();
        let snapshot = collect(&c).unwrap();
        let original = &snapshot["documents"][0];
        assert_eq!(original["document_id"], format!("normal_{stem}"));
        let mut op = f.op("legacy");
        op.action = Action::Update;
        op.document_id = format!("normal_{stem}");
        op.base_revision = Some(original["revision"].clone());
        op.document = Some(original["document"].clone());
        op.document.as_mut().unwrap()["name"] = json!("Edited");
        assert_eq!(execute(&c, op.clone()).unwrap().0, StatusCode::OK);
        assert_eq!(raw(&path).unwrap().unwrap()["name"], "Edited");
        op.action = Action::Create;
        op.base_revision = None;
        assert!(op.validate("server", &op.library_id).is_err());
        amp_core::catalog_db::compact(&f.root).unwrap();
        assert_eq!(
            collect(&f.cast()).unwrap()["documents"][0]["document_id"],
            format!("normal_{stem}")
        );
    }
    #[test]
    fn nested_packed_playlist_is_reported_instead_of_flattened() {
        let f = Fixture::new();
        let c = f.cast();
        amp_core::catalog_db::compact(&f.root).unwrap();
        let nested = f.root.join("ampdj/playlists/nested/saved.json");
        assert!(
            amp_core::catalog_db::write(
                &nested,
                &serde_json::to_vec(&json!({"version":1,"name":"Nested","tracks":[]})).unwrap()
            )
            .unwrap()
        );
        assert!(
            collect(&c)
                .unwrap_err()
                .contains("unsupported_unenrolled_playlist_path")
        );
        assert!(!f.root.join("ampdj/playlists/saved.json").exists());
    }
    #[test]
    fn snapshot_budget_stops_before_append_and_loose_reads_are_bounded() {
        let mut budget = SnapshotBudget::new();
        let mut documents = Vec::new();
        let first = json!({"padding":"x".repeat(MAX_SNAPSHOT/2)});
        budget.push(&mut documents, first.clone()).unwrap();
        assert!(budget.push(&mut documents, first).is_err());
        assert_eq!(documents.len(), 1);
        let mut small = SnapshotBudget::new();
        let mut values = Vec::new();
        small.push(&mut values, json!({"a":1})).unwrap();
        small.push(&mut values, json!({"b":2})).unwrap();
        assert_eq!(
            small.finish(),
            format!("{:x}", Sha256::digest(serde_json::to_vec(&values).unwrap()))
        );
        let f = Fixture::new();
        let path = f._dir.path().join("oversized.json");
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_RECORD as u64 + 1)
            .unwrap();
        assert!(raw(&path).unwrap_err().contains("read bound"));
    }
}
