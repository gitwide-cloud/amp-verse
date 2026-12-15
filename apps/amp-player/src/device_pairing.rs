//! Signs this computer's requests to an AMP Verse server and pairs it
//! automatically, so syncing playlists and sending music need no password.
use amp_core::device_auth::{self, DeviceKey};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    Paired,
    Pending,
    Banned,
    Blocked,
    /// An older server, or the server couldn't be reached.
    Unavailable,
}

type Seen = Mutex<HashMap<String, (Pairing, Instant)>>;
fn seen() -> &'static Seen {
    static SEEN: OnceLock<Seen> = OnceLock::new();
    SEEN.get_or_init(Default::default)
}

/// Pairs again on the next request, so servers learn a changed name.
fn forget() {
    if let Ok(mut seen) = seen().lock() {
        seen.clear();
    }
}

pub(crate) fn rename(name: &str) -> Result<String, String> {
    let saved = device_auth::set_device_name(name)?;
    forget();
    Ok(saved)
}

/// Pairs with the server at `base` once per run (again after a few minutes
/// if it didn't pair). Failures are not errors: the saved password still works.
pub fn ensure(agent: &ureq::Agent, base: &str, server_id: &str) -> Pairing {
    let seen = seen();
    let base = base.trim_end_matches('/').to_owned();
    if let Some((pairing, at)) = seen.lock().ok().and_then(|s| s.get(&base).copied())
        && (pairing == Pairing::Paired || at.elapsed() < Duration::from_secs(300))
    {
        return pairing;
    }
    let pairing = pair(agent, &base, server_id);
    if let Ok(mut seen) = seen.lock() {
        seen.insert(base, (pairing, Instant::now()));
    }
    pairing
}

fn pair(agent: &ureq::Agent, base: &str, server_id: &str) -> Pairing {
    let Some(key) = key() else {
        return Pairing::Unavailable;
    };
    let url = format!("{base}/api/devices/pair");
    let body = serde_json::json!({
        "name": device_auth::device_name(),
        "public_key": key.public_key(),
        "platform": "desktop",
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

/// Shows and changes this computer's name. Servers learn the new name the
/// next time this computer connects.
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
