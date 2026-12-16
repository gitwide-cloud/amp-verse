//! Reads one explicitly trusted server's signed device directory for Cast receivers.
use crate::Cast;
use amp_core::{
    coordination,
    device_auth::{self, DeviceKey},
};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Read,
    net::IpAddr,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(super) const SIGNATURE_PREFIX: &str = "AMP-PEER-ROSTER-1\n";
const CACHE_TIME: Duration = Duration::from_secs(5);
const MAX_REPLY: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Authority {
    base: String,
    server_id: String,
    library_id: String,
    public_key: String,
}

impl Authority {
    fn checked(mut self, local_id: &str) -> Result<Self, String> {
        let uri: ureq::http::Uri = self
            .base
            .trim_end_matches('/')
            .parse()
            .map_err(|_| "Enter the address of the main server.")?;
        let host = uri.host().unwrap_or("").trim_matches(['[', ']']);
        let local = host.parse::<IpAddr>().is_ok_and(|ip| match ip {
            IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
            IpAddr::V6(ip) => ip.is_unique_local() || ip.is_loopback(),
        });
        if !local
            || uri.scheme_str() != Some("http")
            || uri.path() != "/"
            || uri.query().is_some()
            || uri
                .authority()
                .is_none_or(|value| value.as_str().contains('@'))
            || !device_auth::safe_token(&self.server_id)
            || self.server_id == local_id
            || !device_auth::safe_token(&self.library_id)
            || !device_auth::valid_public_key(&self.public_key)
        {
            return Err(
                "Use the pairing details from another AMP Verse server and its local IP address."
                    .into(),
            );
        }
        self.base = format!("http://{}", uri.authority().unwrap());
        Ok(self)
    }
}

#[derive(Default)]
struct Cache {
    checked: Option<Instant>,
    keys: HashMap<String, String>,
    attempted_pair: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Link {
    inner: Mutex<(Option<Authority>, Cache)>,
}

impl Link {
    pub(super) fn load(&self, root: &Path, local_id: &str) -> Result<(), String> {
        let value = match std::fs::read(root.join("pairing-link.json")) {
            Ok(bytes) if bytes.len() <= 4096 => serde_json::from_slice::<Option<Authority>>(&bytes)
                .map_err(|_| "The server pairing link could not be read.")?,
            Ok(_) => return Err("The server pairing link is too large.".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.to_string()),
        };
        let value = value.map(|link| link.checked(local_id)).transpose()?;
        *self
            .inner
            .lock()
            .map_err(|_| "Server pairing is unavailable.")? = (value, Cache::default());
        Ok(())
    }

    pub(super) fn active(&self) -> bool {
        self.inner.lock().is_ok_and(|state| state.0.is_some())
    }

    pub(super) fn key(
        &self,
        root: &Path,
        local_id: &str,
        name: &str,
        device: &str,
    ) -> Option<String> {
        let mut state = self.inner.lock().ok()?;
        let (link, cache) = &mut *state;
        let link = link.as_ref()?;
        if cache.checked.is_none_or(|at| at.elapsed() >= CACHE_TIME) {
            cache.keys = refresh(root, local_id, name, link, cache).unwrap_or_default();
            cache.checked = Some(Instant::now());
        }
        cache.keys.get(device).cloned()
    }
}

#[derive(Deserialize)]
struct SignedRoster {
    public_key: String,
    signature: String,
    payload: String,
}

#[derive(Deserialize)]
struct Roster {
    version: u8,
    server_id: String,
    library_id: String,
    device_id: String,
    challenge: String,
    devices: Vec<Peer>,
}

#[derive(Deserialize)]
struct Peer {
    device_id: String,
    public_key: String,
}

fn verify_roster(
    proof: SignedRoster,
    authority: &Authority,
    device: &DeviceKey,
    challenge: &str,
) -> Result<HashMap<String, String>, String> {
    let mismatch = || "The main server did not prove its pairing identity.".to_owned();
    if proof.public_key != authority.public_key
        || !device_auth::verify(
            &proof.public_key,
            &format!("{SIGNATURE_PREFIX}{}", proof.payload),
            &proof.signature,
        )
    {
        return Err(mismatch());
    }
    let roster: Roster = serde_json::from_str(&proof.payload).map_err(|_| mismatch())?;
    if roster.version != 1
        || roster.server_id != authority.server_id
        || roster.library_id != authority.library_id
        || roster.device_id != device.id()
        || roster.challenge != challenge
        || roster.devices.len() > 500
    {
        return Err(mismatch());
    }
    let mut keys = HashMap::with_capacity(roster.devices.len());
    for peer in roster.devices {
        if !device_auth::safe_token(&peer.device_id)
            || !device_auth::valid_public_key(&peer.public_key)
            || keys.insert(peer.device_id, peer.public_key).is_some()
        {
            return Err(mismatch());
        }
    }
    if keys.remove(device.id()).as_deref() != Some(device.public_key()) {
        return Err(mismatch());
    }
    Ok(keys)
}

fn refresh(
    root: &Path,
    local_id: &str,
    name: &str,
    authority: &Authority,
    cache: &mut Cache,
) -> Result<HashMap<String, String>, String> {
    let device = DeviceKey::load_from(&root.join("pairing-link-device"), local_id.to_owned())?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let challenge = coordination::token();
    let path = format!("/api/devices/keys?challenge={challenge}");
    let url = format!("{}{}", authority.base, path);
    let fetch = || {
        device
            .headers("GET", &path)
            .into_iter()
            .fold(
                agent.get(&url).header("x-amp-server", &authority.server_id),
                |request, (header, value)| request.header(header, value),
            )
            .call()
            .map_err(|error| error.to_string())
    };
    let response = fetch()?;
    if response.status().as_u16() == 401
        && cache
            .attempted_pair
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(30))
    {
        cache.attempted_pair = Some(Instant::now());
        let path = "/api/devices/pair";
        let response = device
            .headers("POST", path)
            .into_iter()
            .fold(
                agent
                    .post(format!("{}{path}", authority.base))
                    .header("x-amp-server", &authority.server_id),
                |request, (header, value)| request.header(header, value),
            )
            .send_json(json!({"name":name,"public_key":device.public_key(),"platform":"server"}))
            .map_err(|error| error.to_string())?;
        if response.status().as_u16() != 200 {
            return Err("The main server has not paired with this receiver.".into());
        }
        drop(response);
        return read_roster(fetch()?, authority, &device, &challenge);
    }
    read_roster(response, authority, &device, &challenge)
}

fn read_roster(
    mut reply: ureq::http::Response<ureq::Body>,
    authority: &Authority,
    device: &DeviceKey,
    challenge: &str,
) -> Result<HashMap<String, String>, String> {
    if reply.status().as_u16() != 200 {
        return Err("Approve this server on the main server's Devices page.".into());
    }
    let mut bytes = Vec::new();
    reply
        .body_mut()
        .as_reader()
        .take(MAX_REPLY + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REPLY {
        return Err("The main server's device list is too large.".into());
    }
    #[derive(Deserialize)]
    struct Reply {
        roster: SignedRoster,
    }
    let proof: Reply = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    verify_roster(proof.roster, authority, device, challenge)
}

pub(super) fn routes() -> Router<std::sync::Arc<Cast>> {
    Router::new().route("/api/devices/pairing-link", get(details).post(save))
}

fn management(cast: &Cast, headers: &HeaderMap) -> Result<std::path::PathBuf, StatusCode> {
    if cast.password.is_none() || !cast.authorized(headers) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    cast.config_dir
        .lock()
        .ok()
        .and_then(|dir| dir.clone())
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
}

async fn details(
    State(cast): State<std::sync::Arc<Cast>>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let dir = management(&cast, &headers)?;
    tokio::task::spawn_blocking(move || {
        let signer = DeviceKey::load_from(&dir.join("peer-trust"), cast.server_id.clone())
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let state = cast
            .pairing_link
            .inner
            .lock()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(Json(
            json!({"server_id":cast.server_id,"library_id":cast.library_id,
            "public_key":signer.public_key(),"authority":state.0}),
        ))
    })
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
}

#[derive(Deserialize)]
struct Edit {
    authority: Option<Authority>,
}

async fn save(
    State(cast): State<std::sync::Arc<Cast>>,
    headers: HeaderMap,
    Json(edit): Json<Edit>,
) -> Response {
    let dir = match management(&cast, &headers) {
        Ok(dir) => dir,
        Err(code) => return code.into_response(),
    };
    let result = tokio::task::spawn_blocking(move || -> Result<Option<Authority>, String> {
        let value = edit
            .authority
            .map(|link| link.checked(&cast.server_id))
            .transpose()?;
        let mut state = cast
            .pairing_link
            .inner
            .lock()
            .map_err(|_| "Server pairing is unavailable.")?;
        coordination::atomic_write(&dir.join("pairing-link.json"), &value)?;
        *state = (value.clone(), Cache::default());
        Ok(value)
    })
    .await;
    match result {
        Ok(Ok(authority)) => Json(json!({"authority":authority})).into_response(),
        Ok(Err(error)) => (StatusCode::BAD_REQUEST, Json(json!({"error":error}))).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, http::Request};
    use std::sync::Arc;
    use tower::ServiceExt;

    fn server(root: &Path) -> Arc<Cast> {
        let cast = Cast::new(
            root.to_owned(),
            amp_core::Library {
                tracks: vec![],
                tree: amp_core::Folder {
                    name: "Test".into(),
                    folders: vec![],
                    tracks: vec![],
                },
            },
            Some("test-management".into()),
        );
        *cast.config_dir.lock().unwrap() = Some(root.to_owned());
        cast
    }

    async fn request(
        app: &Router,
        method: &str,
        path: &str,
        server: &Cast,
        device: Option<&DeviceKey>,
        body: Value,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("x-amp-server", &server.server_id)
            .header("content-type", "application/json");
        if let Some(device) = device {
            for (header, value) in device.headers(method, path) {
                request = request.header(header, value);
            }
        } else {
            request = request.header("x-amp-password", "test-management");
        }
        app.clone()
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn linked_receiver_accepts_a_paired_device_without_granting_library_access() {
        let primary_root = tempfile::tempdir().unwrap();
        let receiver_root = tempfile::tempdir().unwrap();
        let device_root = tempfile::tempdir().unwrap();
        let primary = server(primary_root.path());
        let receiver = server(receiver_root.path());
        let upstream = crate::router(primary.clone());
        let downstream = crate::router(receiver.clone());
        let sender = DeviceKey::load_from(device_root.path(), "test-sender".into()).unwrap();
        let payload =
            json!({"name":"Test sender","public_key":sender.public_key(),"platform":"desktop"});
        assert_eq!(
            request(
                &upstream,
                "POST",
                "/api/devices/pair",
                &primary,
                Some(&sender),
                payload.clone()
            )
            .await
            .status(),
            StatusCode::OK,
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server_task =
            tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
        let proof = DeviceKey::load_from(
            &primary_root.path().join("peer-trust"),
            primary.server_id.clone(),
        )
        .unwrap();
        let authority = json!({"base":base,"server_id":primary.server_id,"library_id":primary.library_id,
            "public_key":proof.public_key()});
        let link = request(
            &downstream,
            "POST",
            "/api/devices/pairing-link",
            &receiver,
            None,
            json!({"authority":authority}),
        )
        .await;
        assert_eq!(link.status(), StatusCode::OK);

        let scoped = request(
            &downstream,
            "POST",
            "/api/devices/pair",
            &receiver,
            Some(&sender),
            json!({"name":"Test sender","public_key":sender.public_key(),"receiver_only":true}),
        )
        .await;
        let value: Value = serde_json::from_slice(
            &axum::body::to_bytes(scoped.into_body(), 4096)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(value["status"], "paired");

        let audio = || {
            request(
                &downstream,
                "POST",
                "/api/receiver/audio",
                &receiver,
                Some(&sender),
                Value::Null,
            )
        };
        assert_eq!(
            audio().await.status(),
            StatusCode::BAD_REQUEST,
            "A linked sender reaches receiver validation"
        );
        assert_eq!(
            request(
                &downstream,
                "GET",
                "/api/devices/self",
                &receiver,
                Some(&sender),
                Value::Null
            )
            .await
            .status(),
            StatusCode::UNAUTHORIZED,
        );
        assert_eq!(
            receiver.devices.status(receiver_root.path(), sender.id()),
            None
        );

        let ban = format!("/api/devices/{}/ban", sender.id());
        assert_eq!(
            request(
                &crate::router(primary.clone()),
                "POST",
                &ban,
                &primary,
                None,
                json!({})
            )
            .await
            .status(),
            StatusCode::NO_CONTENT
        );
        receiver.pairing_link.inner.lock().unwrap().1.checked = None;
        assert_eq!(audio().await.status(), StatusCode::FORBIDDEN);
        server_task.abort();
    }
}
