//! Signs this computer's requests to an AMP Verse server and pairs it
//! automatically, so syncing playlists and sending music need no password.
use amp_core::device_auth::{self, DeviceKey};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

fn key() -> Option<&'static DeviceKey> {
    static KEY: OnceLock<Option<DeviceKey>> = OnceLock::new();
    KEY.get_or_init(|| DeviceKey::load().ok()).as_ref()
}

/// Adds this device's signature to a request for `url`.
pub fn sign<B>(
    request: ureq::RequestBuilder<B>,
    method: &str,
    url: &str,
) -> ureq::RequestBuilder<B> {
    let Some(key) = key() else {
        return request;
    };
    key.headers(method, &device_auth::path_and_query(url))
        .into_iter()
        .fold(request, |request, (name, value)| {
            request.header(name, value)
        })
}

pub fn control_headers(
    method: &str,
    path: &str,
    session: &str,
    body: &[u8],
) -> Vec<(&'static str, String)> {
    key()
        .map(|key| {
            key.headers(method, &device_auth::control_target(path, session, body))
                .into()
        })
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    Paired,
    Pending,
    Banned,
    Blocked,
    /// An older server, or the server couldn't be reached.
    Unavailable,
}

type Seen = Mutex<HashMap<(String, String, bool), (Pairing, Instant)>>;
static NAME_GENERATION: AtomicU64 = AtomicU64::new(0);
fn seen() -> &'static Seen {
    static SEEN: OnceLock<Seen> = OnceLock::new();
    SEEN.get_or_init(Default::default)
}

/// Pairs again on the next request, so servers learn a changed name.
fn forget() {
    if let Ok(mut seen) = seen().lock() {
        NAME_GENERATION.fetch_add(1, Ordering::Relaxed);
        seen.clear();
    }
}

pub(crate) fn rename(name: &str) -> Result<String, String> {
    let saved = device_auth::set_device_name(name)?;
    forget();
    static RENAMES: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
    let queue = RENAMES.get_or_init(|| {
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while receive.recv().is_ok() {
                update_saved_servers();
            }
        });
        send
    });
    let _ = queue.try_send(());
    Ok(saved)
}

fn update_saved_servers() {
    let Ok(servers) = crate::saved_servers::all() else {
        return;
    };
    let name = device_auth::device_name();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    for server in servers
        .into_iter()
        .filter(|server| server.kind == "library")
    {
        let Ok(server) =
            crate::saved_servers::verify_address(&server.id, &server.kind, &server.base)
        else {
            continue;
        };
        let url = format!("{}/api/devices/self", server.base.trim_end_matches('/'));
        // Only an already paired device can send a name update. Older or
        // offline servers still learn it on the next normal pairing request.
        let _ = sign(agent.put(&url), "PUT", &url)
            .header("x-amp-server", &server.id)
            .send_json(serde_json::json!({"name": &name}));
    }
}

/// Pairs with the server at `base` once per run (again after a few minutes
/// if it didn't pair). Failures are not errors: the saved password still works.
pub fn ensure(agent: &ureq::Agent, base: &str, server_id: &str) -> Pairing {
    ensure_scope(agent, base, server_id, false)
}

pub(super) fn ensure_receiver(agent: &ureq::Agent, base: &str, server_id: &str) -> Pairing {
    ensure_scope(agent, base, server_id, true)
}

fn ensure_scope(agent: &ureq::Agent, base: &str, server_id: &str, receiver_only: bool) -> Pairing {
    let seen = seen();
    let base = base.trim_end_matches('/');
    let key = (base.to_owned(), server_id.to_owned(), receiver_only);
    let generation = NAME_GENERATION.load(Ordering::Relaxed);
    if let Some((pairing, at)) = seen.lock().ok().and_then(|s| s.get(&key).copied())
        && (pairing == Pairing::Paired || at.elapsed() < Duration::from_secs(300))
    {
        return pairing;
    }
    let pairing = pair(agent, base, server_id, receiver_only);
    if let Ok(mut seen) = seen.lock()
        && generation == NAME_GENERATION.load(Ordering::Relaxed)
    {
        seen.insert(key, (pairing, Instant::now()));
    }
    pairing
}

fn pair(agent: &ureq::Agent, base: &str, server_id: &str, receiver_only: bool) -> Pairing {
    let Some(key) = key() else {
        return Pairing::Unavailable;
    };
    let url = format!("{base}/api/devices/pair");
    let body = serde_json::json!({
        "name": device_auth::device_name(),
        "public_key": key.public_key(),
        "platform": "desktop",
        "receiver_only": receiver_only,
    });
    let response = sign(agent.post(&url), "POST", &url)
        .header("x-amp-server", server_id)
        .config()
        .http_status_as_error(false)
        .build()
        .send_json(body);
    let Ok(mut response) = response else {
        return Pairing::Unavailable;
    };
    if response.status().as_u16() == 403 {
        return Pairing::Blocked;
    }
    if response.status().as_u16() != 200 {
        return Pairing::Unavailable;
    }
    let value: serde_json::Value = response.body_mut().read_json().unwrap_or_default();
    match value["status"].as_str() {
        Some("paired") => Pairing::Paired,
        Some("pending") => Pairing::Pending,
        Some("banned") => Pairing::Banned,
        _ => Pairing::Unavailable,
    }
}

/// Shows and changes this computer's name.
pub fn name_controls(ui: &mut egui::Ui) {
    let id = egui::Id::unique("device-name-edit");
    let mut name = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(device_auth::device_name);
    ui.horizontal(|ui| {
        ui.label("This computer's name");
        ui.add(egui::TextEdit::singleline(&mut name).char_limit(device_auth::MAX_NAME));
        if ui.button("Save").clicked() {
            match rename(&name) {
                Ok(saved) => {
                    name = saved;
                    ui.data_mut(|d| d.remove::<String>(id.with("error")));
                }
                Err(error) => {
                    ui.data_mut(|d| d.insert_temp(id.with("error"), error));
                }
            }
        }
    });
    if let Some(error) = ui.data(|d| d.get_temp::<String>(id.with("error"))) {
        ui.colored_label(ui.visuals().warn_fg_color, error);
    }
    ui.label("Other devices and the server see your playlists under this name.");
    ui.data_mut(|d| d.insert_temp(id, name));
}
