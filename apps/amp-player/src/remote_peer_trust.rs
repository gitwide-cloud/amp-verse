use amp_core::{coordination, device_auth, server_registry::Role};
use axum::http::HeaderMap;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Read,
    sync::{Mutex, OnceLock},
    time::Duration,
};

const ROSTER_PREFIX: &str = "AMP-PEER-ROSTER-1\n";
const MAX_ROSTER_BYTES: u64 = 256 * 1024;
const MAX_NONCES: usize = 4096;
const SKEW_MILLIS: u64 = device_auth::MAX_SKEW_SECONDS * 1000;

#[derive(Clone)]
pub(super) struct Peer {
    id: String,
    key: String,
}

#[derive(Deserialize)]
struct Device {
    device_id: String,
    public_key: String,
}

#[derive(Deserialize)]
struct Roster {
    version: u32,
    server_id: String,
    library_id: String,
    device_id: String,
    challenge: String,
    devices: Vec<Device>,
}

#[derive(Deserialize)]
struct SignedRoster {
    public_key: String,
    signature: String,
    payload: String,
}

fn keys() -> Option<HashMap<String, String>> {
    let server = crate::saved_servers::selected(Role::Library).ok()??;
    if server.kind != "library" || server.library_id.is_empty() {
        return None;
    }
    let me = device_auth::DeviceKey::load().ok()?;
    let challenge = coordination::token();
    let url = format!("{}/api/devices/keys?challenge={challenge}", server.base);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(2)))
        .build()
        .into();
    if crate::device_pairing::ensure(&agent, &server.base, &server.id)
        != crate::device_pairing::Pairing::Paired
    {
        return None;
    }
    let mut response = crate::device_pairing::sign(agent.get(&url), "GET", &url)
        .header("x-amp-server", &server.id)
        .header("x-amp-library", &server.library_id)
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_ROSTER_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_ROSTER_BYTES {
        return None;
    }
    #[derive(Deserialize)]
    struct Reply {
        roster: SignedRoster,
    }
    let proof = serde_json::from_slice::<Reply>(&bytes).ok()?.roster;
    if !device_auth::valid_public_key(&proof.public_key)
        || !device_auth::verify(
            &proof.public_key,
            &format!("{ROSTER_PREFIX}{}", proof.payload),
            &proof.signature,
        )
    {
        return None;
    }
    let roster: Roster = serde_json::from_str(&proof.payload).ok()?;
    if roster.version != 1
        || roster.server_id != server.id
        || roster.library_id != server.library_id
        || roster.device_id != me.id()
        || roster.challenge != challenge
        || roster.devices.len() > 500
    {
        return None;
    }
    let mut keys = HashMap::with_capacity(roster.devices.len());
    for device in roster.devices {
        if !device_auth::safe_token(&device.device_id)
            || !device_auth::valid_public_key(&device.public_key)
            || keys.insert(device.device_id, device.public_key).is_some()
        {
            return None;
        }
    }
    if keys.get(me.id()).map(String::as_str) != Some(me.public_key()) {
        return None;
    }
    if !accept_server_key(&server.id, &server.library_id, &proof.public_key) {
        return None;
    }
    Some(keys)
}

fn accept_server_key(server: &str, library: &str, public_key: &str) -> bool {
    (|| -> Option<bool> {
        let root = coordination::device_config_dir().ok()?.join("peer-trust");
        coordination::directory(&root).ok()?;
        let identity = Sha256::digest(format!("{server}\n{library}"));
        let pin = root.join(format!("{identity:x}.json"));
        let _lock = coordination::Lock::acquire(&pin).ok()?;
        match std::fs::File::open(&pin) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(1024).read_to_end(&mut bytes).ok()?;
                let saved: String = serde_json::from_slice(&bytes).ok()?;
                Some(saved == public_key)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                coordination::atomic_write(&pin, &public_key).ok()?;
                Some(true)
            }
            Err(_) => None,
        }
    })()
    .unwrap_or(false)
}

pub(super) fn authorize(
    headers: &HeaderMap,
    method: &str,
    path: &str,
    session: &str,
    body: &[u8],
) -> Option<Peer> {
    let header = |name| headers.get(name)?.to_str().ok();
    let id = header(device_auth::DEVICE)?;
    let nonce = header(device_auth::NONCE)?;
    let time: u64 = header(device_auth::TIME)?.parse().ok()?;
    let signature = header(device_auth::SIGNATURE)?;
    if !device_auth::safe_token(id) || !device_auth::safe_token(nonce) || signature.len() > 128 {
        return None;
    }
    let now = coordination::now().ok()?;
    let instant = if time.abs_diff(now) <= SKEW_MILLIS {
        time
    } else {
        time.checked_mul(1000)
            .filter(|ms| ms.abs_diff(now) <= SKEW_MILLIS)?
    };
    let key = keys()?.remove(id)?;
    let target = device_auth::control_target(path, session, body);
    if !device_auth::verify(
        &key,
        &device_auth::message(method, &target, id, time, nonce),
        signature,
    ) {
        return None;
    }
    type Nonces = Mutex<HashMap<(String, String), u64>>;
    static NONCES: OnceLock<Nonces> = OnceLock::new();
    let mut used = NONCES.get_or_init(Mutex::default).lock().ok()?;
    let entry = (id.to_owned(), nonce.to_owned());
    used.retain(|_, expiry| *expiry >= now);
    if used.len() >= MAX_NONCES || used.contains_key(&entry) {
        return None;
    }
    used.insert(entry, instant.saturating_add(SKEW_MILLIS));
    Some(Peer { id: id.into(), key })
}

impl Peer {
    pub(super) fn still_allowed(&self) -> bool {
        keys().is_some_and(|keys| keys.get(&self.id) == Some(&self.key))
    }
}
