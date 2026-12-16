//! Paired devices.
//!
//! A device pairs itself the first time it reaches the server, with no
//! password, while "Automatic pairing" is on. Otherwise it waits in Pending
//! until someone approves it with the server password. After pairing, its
//! signed requests may sync its own playlists and send music without the
//! password. Managing devices always needs the server password.
use super::*;
use amp_core::device_auth;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Mutex as StdMutex,
};

/// Set by [`verify_device`] on requests signed by a paired or banned device.
/// Anything a client sends under this name is removed first.
pub(crate) const VERIFIED: &str = "x-amp-verified-device";
pub(super) const LINKED_RECEIVER: &str = "x-amp-verified-linked-receiver";
const MAX_DEVICES: usize = 500;
const MAX_NONCES: usize = 4096;
const PAIR_PATH: &str = "/api/devices/pair";
use crate::pairing_link::SIGNATURE_PREFIX as ROSTER_SIGNATURE_PREFIX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Pending,
    Paired,
    Banned,
    Blocked,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Device {
    pub name: String,
    #[serde(default)]
    pub platform: String,
    pub public_key: String,
    pub status: Status,
    pub first_seen: u64,
    pub last_seen: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Book {
    version: u32,
    auto_pairing: bool,
    devices: BTreeMap<String, Device>,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            version: 1,
            auto_pairing: true,
            devices: BTreeMap::new(),
        }
    }
}

/// Recently used nonces, oldest first, plus a set for quick lookup.
type Nonces = (VecDeque<(String, u64)>, HashSet<String>);

#[derive(Default)]
pub(crate) struct Registry {
    state: StdMutex<Option<(PathBuf, Book)>>,
    nonces: StdMutex<Nonces>,
}

/// Marks a request whose device signature was already checked, so nested
/// routers don't check (and reject as a replay) the same request twice.
#[derive(Clone)]
struct Checked;

fn now() -> u64 {
    amp_core::coordination::now().unwrap_or(0)
}

const MAX_SKEW_MILLIS: u64 = device_auth::MAX_SKEW_SECONDS * 1000;

fn signature_time_is_current(wire_time: u64, now_millis: u64) -> bool {
    // Android writes Unix seconds. Existing native clients write milliseconds.
    // Verify the signature over the original wire value.
    now_millis.abs_diff(wire_time) <= MAX_SKEW_MILLIS
        || wire_time
            .checked_mul(1000)
            .is_some_and(|millis| now_millis.abs_diff(millis) <= MAX_SKEW_MILLIS)
}

use device_auth::clean_name;

impl Registry {
    fn with<T>(&self, dir: &Path, f: impl FnOnce(&mut Book) -> T) -> Result<T, String> {
        let mut guard = self.state.lock().map_err(|_| "Device list unavailable")?;
        if guard.as_ref().is_none_or(|(loaded, _)| loaded != dir) {
            let state = match std::fs::read(dir.join("devices.json")) {
                Ok(bytes) => serde_json::from_slice::<Book>(&bytes)
                    .map_err(|_| "The device list is damaged")?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
                Err(e) => return Err(e.to_string()),
            };
            if state.version != 1 {
                return Err("The device list is from a newer version".into());
            }
            *guard = Some((dir.to_owned(), state));
        }
        let (_, state) = guard.as_mut().unwrap();
        Ok(f(state))
    }

    fn save(&self, dir: &Path) -> Result<(), String> {
        let state = self.with(dir, |s| s.clone())?;
        amp_core::coordination::directory(dir)?;
        amp_core::coordination::atomic_write(&dir.join("devices.json"), &state)
    }

    /// Records a nonce; false when it was already used.
    fn fresh_nonce(&self, device: &str, nonce: &str, received_at: u64) -> bool {
        let Ok(mut guard) = self.nonces.lock() else {
            return false;
        };
        let (order, seen) = &mut *guard;
        let horizon = received_at.saturating_sub(MAX_SKEW_MILLIS * 2);
        while order
            .front()
            .is_some_and(|(_, t)| *t < horizon || order.len() >= MAX_NONCES)
        {
            let (key, _) = order.pop_front().unwrap();
            seen.remove(&key);
        }
        let key = format!("{device}\n{nonce}");
        if !seen.insert(key.clone()) {
            return false;
        }
        order.push_back((key, received_at));
        true
    }

    /// Checks a request's device signature against `public_key`, or against
    /// the stored key when `public_key` is `None`.
    fn check(
        &self,
        dir: &Path,
        method: &str,
        path: &str,
        headers: &HeaderMap,
        public_key: Option<&str>,
    ) -> Option<(String, Option<Status>)> {
        let header = |name| headers.get(name).and_then(|v| v.to_str().ok());
        let device = header(device_auth::DEVICE)?;
        let nonce = header(device_auth::NONCE)?;
        let time: u64 = header(device_auth::TIME)?.parse().ok()?;
        let signature = header(device_auth::SIGNATURE)?;
        let received_at = now();
        if !device_auth::safe_token(device)
            || !device_auth::safe_token(nonce)
            || !signature_time_is_current(time, received_at)
        {
            return None;
        }
        let stored = self
            .with(dir, |s| {
                s.devices
                    .get(device)
                    .map(|d| (d.public_key.clone(), d.status))
            })
            .ok()?;
        let key = match (public_key, &stored) {
            (Some(offered), Some((known, _))) if offered != known => return None,
            (Some(offered), _) => offered.to_owned(),
            (None, Some((known, _))) => known.clone(),
            (None, None) => return None,
        };
        let message = device_auth::message(method, path, device, time, nonce);
        if !device_auth::verify(&key, &message, signature)
            || !self.fresh_nonce(device, nonce, received_at)
        {
            return None;
        }
        let status = stored.map(|(_, status)| status);
        if status.is_some() {
            let _ = self.touch(dir, device);
        }
        Some((device.to_owned(), status))
    }

    /// Updates last-seen, writing to disk at most once a minute per device.
    fn touch(&self, dir: &Path, device: &str) -> Result<(), String> {
        let stale = self.with(dir, |s| {
            s.devices.get_mut(device).is_some_and(|d| {
                let now = now();
                let stale = now.saturating_sub(d.last_seen) >= 60;
                d.last_seen = now;
                stale
            })
        })?;
        if stale { self.save(dir) } else { Ok(()) }
    }

    pub(crate) fn status(&self, dir: &Path, device: &str) -> Option<Status> {
        self.with(dir, |s| s.devices.get(device).map(|d| d.status))
            .ok()
            .flatten()
    }

    /// Every known device's name and status, for labelling playlists.
    pub(crate) fn summary(&self, dir: &Path) -> BTreeMap<String, (String, Status)> {
        self.with(dir, |s| {
            s.devices
                .iter()
                .map(|(id, d)| (id.clone(), (d.name.clone(), d.status)))
                .collect()
        })
        .unwrap_or_default()
    }

    /// Public keys of every paired device.
    fn keys(&self, dir: &Path) -> Result<Vec<serde_json::Value>, String> {
        self.with(dir, |book| paired_public_keys(book))
    }

    fn keys_for(&self, dir: &Path, viewer: &str) -> Result<Option<Vec<serde_json::Value>>, String> {
        self.with(dir, |book| {
            book.devices
                .get(viewer)
                .filter(|device| device.status == Status::Paired)
                .map(|_| paired_public_keys(book))
        })
    }
}

fn paired_public_keys(book: &Book) -> Vec<serde_json::Value> {
    book.devices
        .iter()
        .filter(|(_, device)| device.status == Status::Paired)
        .map(|(id, device)| json!({"device_id":id,"name":device.name,"public_key":device.public_key}))
        .collect()
}

fn config_dir(cast: &Cast) -> Option<PathBuf> {
    cast.config_dir.lock().ok()?.clone()
}

/// Checks a device signature once per request. Signed requests from paired
/// (and banned) devices are marked with [`VERIFIED`].
pub(crate) async fn verify_device(
    State(cast): State<Arc<Cast>>,
    mut request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if request.extensions().get::<Checked>().is_none() {
        request.headers_mut().remove(VERIFIED);
        request.headers_mut().remove(LINKED_RECEIVER);
        request.extensions_mut().insert(Checked);
        if request.headers().contains_key(device_auth::SIGNATURE)
            && let Some(dir) = config_dir(&cast)
        {
            let method = request.method().as_str().to_owned();
            let path = request
                .uri()
                .path_and_query()
                .map_or("/", |p| p.as_str())
                .to_owned();
            // Pairing checks its own signature against the offered key.
            if path != PAIR_PATH {
                let receiver = matches!(
                    request.uri().path(),
                    "/api/receiver/start" | "/api/receiver/audio" | "/api/receiver/stop"
                ) && cast.request_allowed(request.headers());
                let headers = request.headers().clone();
                let verified = tokio::task::spawn_blocking(move || {
                    let checked = cast.devices.check(&dir, &method, &path, &headers, None);
                    if let Some((id, Some(Status::Paired | Status::Banned))) = &checked {
                        return Some((VERIFIED, id.clone()));
                    }
                    if !receiver {
                        return None;
                    }
                    let device = headers.get(device_auth::DEVICE)?.to_str().ok()?;
                    let nonce = headers.get(device_auth::NONCE)?.to_str().ok()?;
                    let time = headers
                        .get(device_auth::TIME)?
                        .to_str()
                        .ok()?
                        .parse()
                        .ok()?;
                    if !device_auth::safe_token(device)
                        || !device_auth::safe_token(nonce)
                        || !signature_time_is_current(time, now())
                        || matches!(
                            cast.devices.status(&dir, device),
                            Some(Status::Banned | Status::Blocked)
                        )
                    {
                        return None;
                    }
                    let key =
                        cast.pairing_link
                            .key(&dir, &cast.server_id, &cast.station_name, device)?;
                    if checked.is_some() {
                        let same_key = cast
                            .devices
                            .with(&dir, |book| {
                                book.devices
                                    .get(device)
                                    .is_some_and(|record| record.public_key == key)
                            })
                            .ok()?;
                        if !same_key {
                            return None;
                        }
                    } else {
                        cast.devices
                            .check(&dir, &method, &path, &headers, Some(&key))?;
                    }
                    Some((LINKED_RECEIVER, device.to_owned()))
                })
                .await
                .ok()
                .flatten();
                if let Some((header, id)) = verified
                    && let Ok(value) = HeaderValue::from_str(&id)
                {
                    request.headers_mut().insert(header, value);
                }
            }
        }
    }
    next.run(request).await
}

pub(crate) fn verified(headers: &HeaderMap) -> Option<&str> {
    headers.get(VERIFIED).and_then(|v| v.to_str().ok())
}

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route(PAIR_PATH, post(pair))
        .route("/api/devices/self", get(own).put(rename))
        .route("/api/devices/keys", get(keys))
        .route("/api/devices", get(list))
        .route("/api/devices/settings", put(settings).post(settings))
        .route("/api/devices/{id}/{action}", post(manage))
}

fn reply(code: StatusCode, message: &str) -> Response {
    (code, Json(json!({"error":message}))).into_response()
}

#[derive(Deserialize)]
struct PairRequest {
    name: String,
    public_key: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    receiver_only: bool,
}

async fn pair(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(body): Json<PairRequest>,
) -> Response {
    if !cast.request_allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(dir) = config_dir(&cast) else {
        return reply(StatusCode::SERVICE_UNAVAILABLE, "Pairing isn't ready yet.");
    };
    let Some(name) = clean_name(&body.name) else {
        return reply(StatusCode::BAD_REQUEST, "Give this device a name.");
    };
    if !device_auth::valid_public_key(&body.public_key) {
        return reply(StatusCode::BAD_REQUEST, "This device's key isn't usable.");
    }
    let registry = cast.devices.clone();
    let receiver = cast.clone();
    let platform: String = body.platform.chars().take(32).collect();
    let result = tokio::task::spawn_blocking(move || {
        let Some((id, known)) =
            registry.check(&dir, "POST", PAIR_PATH, &headers, Some(&body.public_key))
        else {
            return Err((
                StatusCode::UNAUTHORIZED,
                "This device couldn't prove who it is. Check that its clock is right.",
            ));
        };
        if body.receiver_only && receiver.pairing_link.active() {
            let status = match known {
                Some(status @ (Status::Banned | Status::Blocked | Status::Paired)) => status,
                _ if receiver
                    .pairing_link
                    .key(&dir, &receiver.server_id, &receiver.station_name, &id)
                    .as_deref()
                    == Some(body.public_key.as_str()) =>
                {
                    Status::Paired
                }
                _ => Status::Pending,
            };
            return Ok((status, Vec::new(), false));
        }
        let (status, roster_changed) = registry
            .with(&dir, |s| {
                let now = now();
                if known.is_none() && s.devices.len() >= MAX_DEVICES {
                    return None;
                }
                let auto = s.auto_pairing;
                let device = s.devices.entry(id.clone()).or_insert_with(|| Device {
                    name: name.clone(),
                    platform: platform.clone(),
                    public_key: body.public_key.clone(),
                    status: if auto {
                        Status::Paired
                    } else {
                        Status::Pending
                    },
                    first_seen: now,
                    last_seen: now,
                });
                let was_paired = known.is_some() && device.status == Status::Paired;
                let renamed = device.name != name;
                device.last_seen = now;
                // The device proved it holds the key, so it may update its name.
                device.name = name.clone();
                if device.status == Status::Pending && auto {
                    device.status = Status::Paired;
                }
                Some((
                    device.status,
                    device.status == Status::Paired && (!was_paired || renamed),
                ))
            })
            .map_err(|_| {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The device list is unavailable.",
                )
            })?
            .ok_or((
                StatusCode::INSUFFICIENT_STORAGE,
                "This server has too many devices.",
            ))?;
        registry.save(&dir).map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "The device list couldn't be saved.",
            )
        })?;
        let keys = if status == Status::Paired {
            registry.keys(&dir).unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok((status, keys, roster_changed))
    })
    .await;
    match result {
        Ok(Ok((Status::Blocked, _, _))) => reply(
            StatusCode::FORBIDDEN,
            "This server has blocked this device.",
        ),
        Ok(Ok((status, keys, roster_changed))) => {
            if roster_changed {
                cast.library_events.publish("playlists");
            }
            Json(json!({"status":status,"devices":keys})).into_response()
        }
        Ok(Err((code, message))) => reply(code, message),
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "Pairing failed. Try again.",
        ),
    }
}

/// A paired device's view of itself plus the other devices' public keys.
async fn own(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    let (Some(id), Some(dir)) = (verified(&headers), config_dir(&cast)) else {
        return reply(StatusCode::UNAUTHORIZED, "This device isn't paired.");
    };
    let status = cast.devices.status(&dir, id);
    let name = cast
        .devices
        .with(&dir, |s| s.devices.get(id).map(|d| d.name.clone()))
        .ok()
        .flatten();
    Json(json!({"device_id":id,"name":name,"status":status})).into_response()
}

#[derive(Deserialize)]
struct KeysQuery {
    challenge: Option<String>,
}

async fn keys(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<KeysQuery>,
) -> Response {
    let (Some(id), Some(dir)) = (verified(&headers), config_dir(&cast)) else {
        return reply(StatusCode::UNAUTHORIZED, "This device isn't paired.");
    };
    if let Some(challenge) = &query.challenge {
        if challenge.len() < 32 || !device_auth::safe_token(challenge) {
            return reply(StatusCode::BAD_REQUEST, "The device check is invalid.");
        }
        if headers.get("x-amp-server").and_then(|v| v.to_str().ok())
            != Some(cast.server_id.as_str())
        {
            return reply(StatusCode::CONFLICT, "The selected server changed.");
        }
    }
    let id = id.to_owned();
    let work = tokio::task::spawn_blocking(move || -> Result<Option<serde_json::Value>, String> {
        let Some(devices) = cast.devices.keys_for(&dir, &id)? else {
            return Ok(None);
        };
        let mut response = json!({"devices":devices});
        if let Some(challenge) = query.challenge {
            let signer =
                device_auth::DeviceKey::load_from(&dir.join("peer-trust"), cast.server_id.clone())?;
            let roster = json!({
                "version":1, "server_id":cast.server_id, "library_id":cast.library_id,
                "device_id":id, "challenge":challenge, "devices":response["devices"],
            })
            .to_string();
            response["roster"] = json!({
                "public_key":signer.public_key(),
                "signature":signer.sign(&format!("{ROSTER_SIGNATURE_PREFIX}{roster}")),
                "payload":roster,
            });
        }
        Ok(Some(response))
    })
    .await;
    match work {
        Ok(Ok(Some(response))) => Json(response).into_response(),
        Ok(Ok(None)) => reply(StatusCode::FORBIDDEN, "This device isn't paired."),
        _ => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The device list is unavailable.",
        ),
    }
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

/// A device may change its own name; nothing else.
async fn rename(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(body): Json<Rename>,
) -> Response {
    let (Some(id), Some(dir)) = (verified(&headers).map(str::to_owned), config_dir(&cast)) else {
        return reply(StatusCode::UNAUTHORIZED, "This device isn't paired.");
    };
    let Some(name) = clean_name(&body.name) else {
        return reply(StatusCode::BAD_REQUEST, "Give this device a name.");
    };
    let registry = cast.devices.clone();
    let saved = tokio::task::spawn_blocking(move || {
        registry.with(&dir, |s| {
            if let Some(d) = s.devices.get_mut(&id) {
                d.name = name;
            }
        })?;
        registry.save(&dir)
    })
    .await;
    match saved {
        Ok(Ok(())) => {
            cast.library_events.publish("playlists");
            StatusCode::NO_CONTENT.into_response()
        }
        _ => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The new name couldn't be saved.",
        ),
    }
}

/// Every device with its status, for the server's Devices settings.
async fn list(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(dir) = config_dir(&cast) else {
        return reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The device list is unavailable.",
        );
    };
    let listed = cast.devices.with(&dir, |s| {
        json!({
            "auto_pairing": s.auto_pairing,
            "devices": s.devices.iter().map(|(id, d)| json!({
                "device_id": id, "name": d.name, "platform": d.platform,
                "status": d.status, "first_seen": d.first_seen, "last_seen": d.last_seen,
            })).collect::<Vec<_>>(),
        })
    });
    match listed {
        Ok(value) => Json(value).into_response(),
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The device list is unavailable.",
        ),
    }
}

#[derive(Deserialize)]
struct Settings {
    auto_pairing: bool,
}

async fn settings(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(body): Json<Settings>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(dir) = config_dir(&cast) else {
        return reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The device list is unavailable.",
        );
    };
    let registry = cast.devices.clone();
    let saved = tokio::task::spawn_blocking(move || {
        registry.with(&dir, |s| s.auto_pairing = body.auto_pairing)?;
        registry.save(&dir)
    })
    .await;
    match saved {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        _ => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The setting couldn't be saved.",
        ),
    }
}

/// Approve, Ban, Unban, Block, Unblock or Unpair, with the server password.
async fn manage(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    axum::extract::Path((id, action)): axum::extract::Path<(String, String)>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(dir) = config_dir(&cast) else {
        return reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "The device list is unavailable.",
        );
    };
    let registry = cast.devices.clone();
    let done = tokio::task::spawn_blocking(move || {
        let changed = registry.with(&dir, |s| {
            let Some(status) = s.devices.get(&id).map(|d| d.status) else {
                return Err((StatusCode::NOT_FOUND, "That device isn't on this server."));
            };
            let next = match (action.as_str(), status) {
                ("approve", Status::Pending) => Some(Status::Paired),
                ("ban", Status::Paired) => Some(Status::Banned),
                ("unban", Status::Banned) => Some(Status::Paired),
                ("block", Status::Pending | Status::Paired | Status::Banned) => {
                    Some(Status::Blocked)
                }
                ("unblock", Status::Blocked) => Some(Status::Paired),
                ("unpair", Status::Pending | Status::Paired | Status::Banned) => None,
                _ => {
                    return Err((
                        StatusCode::CONFLICT,
                        "That can't be done to this device now.",
                    ));
                }
            };
            match next {
                Some(next) => s.devices.get_mut(&id).unwrap().status = next,
                None => {
                    s.devices.remove(&id);
                }
            }
            Ok(())
        });
        match changed {
            Ok(Ok(())) => registry.save(&dir).map_err(|_| {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The device list couldn't be saved.",
                )
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err((
                StatusCode::SERVICE_UNAVAILABLE,
                "The device list is unavailable.",
            )),
        }
    })
    .await;
    match done {
        Ok(Ok(())) => {
            cast.library_events.publish("playlists");
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(Err((code, message))) => reply(code, message),
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "That didn't work. Try again.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amp_core::device_auth::DeviceKey;
    use axum::http::Request;
    use tower::ServiceExt;

    struct Fixture {
        _dir: tempfile::TempDir,
        cast: Arc<Cast>,
        app: Router,
    }

    fn fixture(password: Option<&str>) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        std::fs::create_dir_all(&root).unwrap();
        let library = amp_core::scan(&root).unwrap();
        let cast = Cast::new(root, library, password.map(str::to_owned));
        *cast.config_dir.lock().unwrap() = Some(dir.path().join("private"));
        let app = router(cast.clone());
        Fixture {
            _dir: dir,
            cast,
            app,
        }
    }

    fn key(name: &str) -> (tempfile::TempDir, DeviceKey) {
        let dir = tempfile::tempdir().unwrap();
        let key = DeviceKey::load_from(dir.path(), name.into()).unwrap();
        (dir, key)
    }

    fn signed(
        key: &DeviceKey,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Request<Body> {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in key.headers(method, path) {
            request = request.header(name, value);
        }
        match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
            None => request.body(Body::empty()).unwrap(),
        }
    }

    async fn call(app: &Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    async fn pair(app: &Router, key: &DeviceKey, name: &str) -> (StatusCode, serde_json::Value) {
        let body = json!({"name":name,"public_key":key.public_key(),"platform":"test"});
        call(app, signed(key, "POST", PAIR_PATH, Some(body))).await
    }

    #[tokio::test]
    async fn android_seconds_and_native_milliseconds_work_on_the_same_server() {
        let f = fixture(Some("secret"));
        let (_dir, phone) = key("android-seconds");
        let unix_seconds = now() / 1000;
        let body = json!({"name":"Phone","public_key":phone.public_key(),"platform":"android"});
        let request = || {
            let nonce = "android-test-nonce";
            let message = device_auth::message("POST", PAIR_PATH, phone.id(), unix_seconds, nonce);
            Request::builder()
                .method("POST")
                .uri(PAIR_PATH)
                .header("content-type", "application/json")
                .header(device_auth::DEVICE, phone.id())
                .header(device_auth::TIME, unix_seconds.to_string())
                .header(device_auth::NONCE, nonce)
                .header(device_auth::SIGNATURE, phone.sign(&message))
                .body(Body::from(body.to_string()))
                .unwrap()
        };
        let (status, response) = call(&f.app, request()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["status"], "paired");
        assert_eq!(call(&f.app, request()).await.0, StatusCode::UNAUTHORIZED);
        let (_dir, native) = key("native-milliseconds");
        assert_eq!(pair(&f.app, &native, "Desktop").await.0, StatusCode::OK);
        assert!(!signature_time_is_current(unix_seconds - 301, now()));
    }

    fn admin(method: &str, path: &str, body: Option<serde_json::Value>) -> Request<Body> {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("x-amp-password", "secret");
        match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
            None => request.body(Body::empty()).unwrap(),
        }
    }

    #[tokio::test]
    async fn paired_devices_can_verify_a_roster_bound_to_their_request() {
        let f = fixture(Some("secret"));
        let (_phone_dir, phone) = key("phone-test");
        let (_desktop_dir, desktop) = key("desktop-test");
        assert_eq!(pair(&f.app, &phone, "Phone").await.0, StatusCode::OK);
        assert_eq!(pair(&f.app, &desktop, "Desktop").await.0, StatusCode::OK);
        let challenge = "device-check-386b3698-d3a3-404d-bd6e-86b854160726";
        let path = format!("/api/devices/keys?challenge={challenge}");
        let request = |device: &DeviceKey| {
            let mut request = signed(device, "GET", &path, None);
            request
                .headers_mut()
                .insert("x-amp-server", f.cast.server_id.parse().unwrap());
            request
        };
        let (status, response) = call(&f.app, request(&phone)).await;
        assert_eq!(status, StatusCode::OK);
        let roster = &response["roster"];
        let payload = roster["payload"].as_str().unwrap();
        let key = roster["public_key"].as_str().unwrap();
        assert!(device_auth::verify(
            key,
            &format!("{ROSTER_SIGNATURE_PREFIX}{payload}"),
            roster["signature"].as_str().unwrap(),
        ));
        let payload: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(payload["device_id"], phone.id());
        assert_eq!(payload["server_id"], f.cast.server_id);
        assert_eq!(payload["challenge"], challenge);
        assert_eq!(payload["devices"], response["devices"]);

        call(&f.app, admin("POST", "/api/devices/desktop-test/ban", None)).await;
        let (status, response) = call(&f.app, request(&phone)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["roster"]["public_key"], key);
        let payload: serde_json::Value =
            serde_json::from_str(response["roster"]["payload"].as_str().unwrap()).unwrap();
        assert_eq!(payload["devices"].as_array().unwrap().len(), 1);
        assert_eq!(payload["devices"][0]["device_id"], phone.id());
        assert_eq!(
            call(&f.app, request(&desktop)).await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn devices_pair_automatically_and_share_public_keys() {
        let f = fixture(Some("secret"));
        let (_a, phone) = key("phone-1");
        let (_b, laptop) = key("laptop-1");
        let (status, body) = pair(&f.app, &phone, "Phone").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "paired");
        let (_, body) = pair(&f.app, &laptop, "Laptop").await;
        assert_eq!(body["devices"].as_array().unwrap().len(), 2);
        let (status, body) = call(&f.app, signed(&phone, "GET", "/api/devices/keys", None)).await;
        assert_eq!(status, StatusCode::OK);
        let keys: Vec<_> = body["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["public_key"].clone())
            .collect();
        assert!(keys.contains(&json!(laptop.public_key())));
        // Paired devices may sync and send music; managing needs the password.
        let mut headers = HeaderMap::new();
        headers.insert(VERIFIED, HeaderValue::from_static("phone-1"));
        assert!(f.cast.device_write_allowed(&headers));
        assert!(!f.cast.authorized(&headers));
        let (status, _) = call(&f.app, signed(&phone, "GET", "/api/devices", None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn signatures_cannot_be_forged_replayed_or_claimed_by_another_key() {
        let f = fixture(Some("secret"));
        let (_a, phone) = key("phone-1");
        pair(&f.app, &phone, "Phone").await;
        // A different key can't take over an existing device ID.
        let (_b, thief) = key("phone-1");
        let (status, _) = pair(&f.app, &thief, "Thief").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(&f.app, signed(&thief, "GET", "/api/devices/keys", None)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // The same signed request can't be used twice.
        let request = || {
            let mut r = Request::builder().uri("/api/devices/keys");
            for (n, v) in phone.headers("GET", "/api/devices/keys") {
                r = r.header(n, v);
            }
            r
        };
        let first = request();
        let headers = first.headers_ref().unwrap().clone();
        assert_eq!(
            call(&f.app, first.body(Body::empty()).unwrap()).await.0,
            StatusCode::OK
        );
        let mut again = Request::builder().uri("/api/devices/keys");
        for (n, v) in &headers {
            again = again.header(n, v);
        }
        assert_eq!(
            call(&f.app, again.body(Body::empty()).unwrap()).await.0,
            StatusCode::UNAUTHORIZED
        );
        // A signature for one path doesn't work on another.
        let mut moved = Request::builder().uri("/api/devices/self");
        for (n, v) in phone.headers("GET", "/api/devices/keys") {
            moved = moved.header(n, v);
        }
        assert_eq!(
            call(&f.app, moved.body(Body::empty()).unwrap()).await.0,
            StatusCode::UNAUTHORIZED
        );
        // Clients can't set the verified marker themselves.
        let fake = Request::builder()
            .uri("/api/devices/self")
            .header(VERIFIED, "phone-1")
            .body(Body::empty())
            .unwrap();
        assert_eq!(call(&f.app, fake).await.0, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn paired_devices_request_answer_and_leave_live_audio_without_server_password() {
        use sha2::{Digest, Sha256};

        let f = fixture(Some("fixture-management-code"));
        let (_host, host) = key("join-host");
        let (_guest, guest) = key("join-guest");
        let (_observer, observer) = key("join-observer");
        for (device, name) in [
            (&host, "Windows"),
            (&guest, "Phone"),
            (&observer, "Observer"),
        ] {
            assert_eq!(pair(&f.app, device, name).await.0, StatusCode::OK);
        }
        let listen =
            |device: &DeviceKey, method: &str, path: &str, body: Option<serde_json::Value>| {
                let path = body.as_ref().map_or_else(
                    || path.to_owned(),
                    |body| format!("{path}?sha256={:x}", Sha256::digest(body.to_string())),
                );
                let mut request = signed(device, method, &path, body);
                request
                    .headers_mut()
                    .insert("x-amp-server", f.cast.server_id.parse().unwrap());
                request.extensions_mut().insert(axum::extract::ConnectInfo(
                    "192.168.1.50:45000"
                        .parse::<std::net::SocketAddr>()
                        .unwrap(),
                ));
                request
            };
        let presence = json!({"now_playing":{"title":"Audio fixture"},"joinable":"ask"});
        assert_eq!(
            call(
                &f.app,
                listen(&host, "PUT", "/api/presence", Some(presence))
            )
            .await
            .0,
            StatusCode::NO_CONTENT,
        );
        let (status, peers) = call(&f.app, listen(&guest, "GET", "/api/presence", None)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(peers["devices"][0]["name"], "Windows");
        let (status, request) = call(
            &f.app,
            listen(
                &guest,
                "POST",
                "/api/join",
                Some(json!({"device_id":host.id()})),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let resource = format!("/api/join/{}", request["id"].as_str().unwrap());
        let token = "1513ccdf-8254-4411-936a-a556686785b2";
        let answer = || Some(json!({"port":9000,"token":token}));
        assert_eq!(
            call(&f.app, listen(&observer, "PUT", &resource, answer()))
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            call(&f.app, listen(&host, "PUT", &resource, answer()))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        let (_, ready) = call(&f.app, listen(&guest, "GET", "/api/join", None)).await;
        assert_eq!(
            ready["requests"][0]["stream"],
            format!("http://192.168.1.50:9000/live/{token}.mp3")
        );
        let (_, hidden) = call(&f.app, listen(&observer, "GET", "/api/join", None)).await;
        assert_eq!(hidden["requests"], json!([]));
        assert_eq!(
            call(&f.app, listen(&guest, "DELETE", &resource, None))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        let (_, stopped) = call(&f.app, listen(&host, "GET", "/api/join", None)).await;
        assert_eq!(stopped["requests"][0]["status"], "left");
        assert!(stopped["requests"][0]["stream"].is_null());
        let (_, still_playing) = call(&f.app, listen(&guest, "GET", "/api/presence", None)).await;
        assert_eq!(
            still_playing["devices"][0]["now_playing"]["title"],
            "Audio fixture"
        );
    }

    #[tokio::test]
    async fn pending_ban_block_and_unpair_follow_the_server() {
        let f = fixture(Some("secret"));
        let (status, _) = call(
            &f.app,
            admin(
                "PUT",
                "/api/devices/settings",
                Some(json!({"auto_pairing":false})),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_a, phone) = key("phone-1");
        let (_, body) = pair(&f.app, &phone, "Phone").await;
        assert_eq!(body["status"], "pending");
        assert_eq!(
            call(&f.app, signed(&phone, "GET", "/api/devices/self", None))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        // Management needs the password.
        let unsigned = Request::builder()
            .method("POST")
            .uri("/api/devices/phone-1/approve")
            .body(Body::empty())
            .unwrap();
        assert_eq!(call(&f.app, unsigned).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(
            call(&f.app, admin("POST", "/api/devices/phone-1/approve", None))
                .await
                .0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            call(&f.app, signed(&phone, "GET", "/api/devices/self", None))
                .await
                .1["status"],
            "paired"
        );
        // Banned devices still sync their own playlists, but leave the shared keys.
        call(&f.app, admin("POST", "/api/devices/phone-1/ban", None)).await;
        let (status, body) = call(&f.app, signed(&phone, "GET", "/api/devices/self", None)).await;
        assert_eq!(
            (status, body["status"].clone()),
            (StatusCode::OK, json!("banned"))
        );
        assert_eq!(
            call(&f.app, signed(&phone, "GET", "/api/devices/keys", None))
                .await
                .0,
            StatusCode::FORBIDDEN
        );
        // Blocked devices are shut out and can't pair again.
        call(&f.app, admin("POST", "/api/devices/phone-1/block", None)).await;
        assert_eq!(
            call(&f.app, signed(&phone, "GET", "/api/devices/self", None))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(pair(&f.app, &phone, "Phone").await.0, StatusCode::FORBIDDEN);
        call(&f.app, admin("POST", "/api/devices/phone-1/unblock", None)).await;
        assert_eq!(
            call(&f.app, signed(&phone, "GET", "/api/devices/self", None))
                .await
                .0,
            StatusCode::OK
        );
        // Unpair removes it; with automatic pairing on it pairs again.
        call(&f.app, admin("POST", "/api/devices/phone-1/unpair", None)).await;
        call(
            &f.app,
            admin(
                "PUT",
                "/api/devices/settings",
                Some(json!({"auto_pairing":true})),
            ),
        )
        .await;
        let (_, listed) = call(&f.app, admin("GET", "/api/devices", None)).await;
        assert!(listed["devices"].as_array().unwrap().is_empty());
        assert_eq!(pair(&f.app, &phone, "Phone").await.1["status"], "paired");
        // Renaming reaches the server and survives a restart.
        let (status, _) = call(
            &f.app,
            signed(
                &phone,
                "PUT",
                "/api/devices/self",
                Some(json!({"name":"Pedro's phone"})),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let restarted = fixture(Some("secret"));
        *restarted.cast.config_dir.lock().unwrap() = f.cast.config_dir.lock().unwrap().clone();
        let (_, listed) = call(&restarted.app, admin("GET", "/api/devices", None)).await;
        assert_eq!(listed["devices"][0]["name"], "Pedro's phone");
    }
}
