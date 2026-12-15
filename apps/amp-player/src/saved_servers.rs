//! Common native connection registry adapter. No playback or automatic station commands.
use amp_core::server_registry::{self, Role, Server};
use serde_json::Value;
use std::io::Read;
fn registry() -> Result<&'static std::sync::Mutex<server_registry::Registry>, String> {
    #[cfg(not(test))]
    {
        server_registry::shared()
    }
    #[cfg(test)]
    {
        static REGISTRY: std::sync::OnceLock<
            Result<std::sync::Mutex<server_registry::Registry>, String>,
        > = std::sync::OnceLock::new();
        static DIRECTORY: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        REGISTRY
            .get_or_init(|| {
                server_registry::Registry::load(
                    &DIRECTORY
                        .get_or_init(|| tempfile::tempdir().expect("test server directory"))
                        .path()
                        .join("servers.json"),
                )
                .map(std::sync::Mutex::new)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}
pub fn all() -> Result<Vec<Server>, String> {
    Ok(registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .all())
}
pub fn selected(role: Role) -> Result<Option<Server>, String> {
    Ok(registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .selected(role))
}
pub fn remember(server: Server) -> Result<(), String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .remember(server)
}
pub fn remember_current(previous: &Server, verified: Server) -> Result<bool, String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .remember_if_current(previous, verified)
}
pub fn offline(id: &str) -> Result<(), String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .offline(id);
    Ok(())
}
pub fn disconnected(base: &str, id: &str) -> Result<(), String> {
    let mut registry = registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?;
    if registry
        .all()
        .iter()
        .any(|server| server.id == id && server.base == base)
    {
        registry.offline(id);
    }
    Ok(())
}
pub fn observed(base: &str, status: &Value) -> Result<(), String> {
    let record = library(base, status)?;
    let mut registry = registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?;
    if let Some(previous) = registry
        .all()
        .into_iter()
        .find(|server| server.id == record.id && server.base == base)
    {
        registry.remember_if_current(&previous, record)?;
    }
    Ok(())
}
pub fn select(role: Role, id: &str) -> Result<(), String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .select(role, id)
}
pub fn import_legacy_library(server: Option<Server>) -> Result<bool, String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .import_legacy_library(server)
}
pub fn library(base: &str, status: &Value) -> Result<Server, String> {
    let id = status["server_id"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("Server identity unavailable")?;
    let library = status["library_id"].as_str().unwrap_or_default();
    Ok(Server {
        id: id.into(),
        base: base.into(),
        name: status["casting"]["host_label"]
            .as_str()
            .or_else(|| status["host_label"].as_str())
            .unwrap_or("AMP Verse server")
            .into(),
        alias: String::new(),
        kind: "library".into(),
        library_id: library.into(),
        station_id: status["station_id"].as_str().unwrap_or_default().into(),
        capabilities: status["capabilities"].clone(),
        password_required: status["password_required"] == true,
        online: true,
    })
}
pub fn control(base: &str, info: &Value, expected: &str) -> Result<Server, String> {
    let id = info["source_id"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("Update this player to remember its stable identity")?;
    if info["protocol"] != 1
        || info["service"] != "amp-control"
        || !expected.is_empty() && expected != id
    {
        return Err("Remote player identity changed".into());
    }
    Ok(Server {
        id: id.into(),
        base: base.into(),
        name: info["name"].as_str().unwrap_or("AMP Verse player").into(),
        alias: String::new(),
        kind: "control".into(),
        library_id: String::new(),
        station_id: String::new(),
        capabilities: info["capabilities"].clone(),
        password_required: info["password_required"] == true,
        online: true,
    })
}
pub fn manage(ui: &mut eframe::egui::Ui, server: &Server) -> Result<(), String> {
    let mut result = Ok(());
    ui.menu_button("Manage", |ui| {
        let key = eframe::egui::Id::unique(("server-alias", &server.id));
        let mut name = ui
            .data_mut(|data| data.get_temp::<String>(key))
            .unwrap_or_else(|| server.label().into());
        ui.label("Display name");
        ui.text_edit_singleline(&mut name);
        ui.data_mut(|data| data.insert_temp(key, name.clone()));
        if ui.button("Save name").clicked() {
            result = (|| {
                registry()?
                    .lock()
                    .map_err(|_| "Saved server registry busy")?
                    .rename(&server.id, &name)
            })();
            ui.close();
        }
        let address_key = eframe::egui::Id::unique(("server-edit-address", &server.id));
        let status_key = eframe::egui::Id::unique(("server-edit-status", &server.id));
        let mut address = ui
            .data_mut(|data| data.get_temp::<String>(address_key))
            .unwrap_or_else(|| server.base.clone());
        ui.label("Server address");
        ui.text_edit_singleline(&mut address);
        ui.data_mut(|data| data.insert_temp(address_key, address.clone()));
        if ui.button("Verify and save address").clicked() {
            let id = server.id.clone();
            let kind = server.kind.clone();
            let previous = server.clone();
            let context = ui.ctx().clone();
            ui.data_mut(|data| {
                data.insert_temp(status_key, "Checking the same server identity…".to_owned())
            });
            std::thread::spawn(move || {
                let checked = verify_address(&id, &kind, &address).and_then(|verified| {
                    if remember_current(&previous, verified)? {
                        Ok(())
                    } else {
                        Err(
                            "Saved server changed while checking. Your latest choice was kept."
                                .into(),
                        )
                    }
                });
                if checked.is_ok() {
                    // A user address edit is a connection event, not a playback command.
                    NETWORK_VERSION.fetch_add(1, std::sync::atomic::Ordering::Release);
                }
                let message = match checked {
                    Ok(()) => "Saved server address updated. Playback is unchanged.".to_owned(),
                    Err(error) => error,
                };
                context.data_mut(|data| data.insert_temp(status_key, message));
                context.request_repaint();
            });
        }
        if let Some(message) = ui.data_mut(|data| data.get_temp::<String>(status_key)) {
            ui.label(message);
        }
        if ui.button("Remove saved server").clicked() {
            result = (|| {
                crate::playlist_sync_secret::forget_server(&server.id)?;
                registry()?
                    .lock()
                    .map_err(|_| "Saved server registry busy")?
                    .remove(&server.id)
            })();
            ui.close();
        }
    });
    result
}

pub(crate) fn verify_address(id: &str, kind: &str, base: &str) -> Result<Server, String> {
    let url = url::Url::parse(base).map_err(|_| "Enter a server address")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("Enter a server address without passwords or page paths".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(3)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    let path = if kind == "control" {
        "/api/v1/identity"
    } else {
        "/api/status"
    };
    let mut response = agent
        .get(format!("{}{path}", base.trim_end_matches('/')))
        .call()
        .map_err(|_| "Saved server unavailable at this address")?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| "Server identity could not be read")?;
    if bytes.len() > 65536 {
        return Err("Server identity is too large".into());
    }
    let info: Value = serde_json::from_slice(&bytes).map_err(|_| "Server identity was invalid")?;
    let record = if kind == "control" {
        control(base, &info, id)?
    } else {
        library(base, &info)?
    };
    if record.id != id {
        return Err("This address belongs to a different server. Saved address was kept.".into());
    }
    Ok(record)
}

static NETWORK_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RECHECKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn network_version() -> u64 {
    NETWORK_VERSION.load(std::sync::atomic::Ordering::Acquire)
}
pub fn start(context: &eframe::egui::Context) -> Result<(), String> {
    let context = context.clone();
    let callback = std::sync::Arc::new(move || network_changed(context.clone()));
    amp_core::network_events::subscribe(callback.clone())?;
    callback();
    Ok(())
}
fn network_changed(context: eframe::egui::Context) {
    use std::sync::atomic::Ordering;
    PENDING.store(true, Ordering::Release);
    if RECHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        loop {
            PENDING.store(false, Ordering::Release);
            let checked = reconnect_metadata();
            if let Err(error) = checked {
                context.data_mut(|data| {
                    data.insert_temp(eframe::egui::Id::unique("server-network-error"), error)
                });
            }
            NETWORK_VERSION.fetch_add(1, Ordering::Release);
            context.request_repaint();
            RECHECKING.store(false, Ordering::Release);
            if !PENDING.load(Ordering::Acquire) || RECHECKING.swap(true, Ordering::AcqRel) {
                break;
            }
        }
    });
}
fn reconnect_metadata() -> Result<(), String> {
    let selected = [Role::Listen, Role::Remote, Role::Library]
        .into_iter()
        .map(selected)
        .collect::<Result<Vec<_>, _>>()?;
    for server in all()? {
        offline(&server.id)?
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut missing = Vec::new();
    for server in selected.into_iter().flatten() {
        if !seen.insert(server.id.clone()) {
            continue;
        }
        match verify_address(&server.id, &server.kind, &server.base) {
            Ok(verified) => {
                remember_current(&server, verified)?;
            }
            Err(_) => missing.push(server),
        }
    }
    if !missing.is_empty() {
        let paths = crate::remote_devices::identity_paths()?;
        for saved in missing {
            if let Some((_, base, kind)) = paths
                .iter()
                .find(|(id, _, kind)| id == &saved.id && kind == &saved.kind)
            {
                remember_current(&saved, verify_address(&saved.id, kind, base)?)?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_observations_keep_alias_and_never_undo_removal_or_address_edits() {
        let id = format!("shared-observation-{}", std::process::id());
        let status = serde_json::json!({"server_id":id,"station_id":"station","library_id":"library","host_label":"Office","capabilities":{"library":true}});
        let first = "http://old-office:8787";
        let second = "http://new-office:8787";
        remember(library(first, &status).unwrap()).unwrap();
        registry()
            .unwrap()
            .lock()
            .unwrap()
            .rename(&id, "My Office")
            .unwrap();
        disconnected(first, &id).unwrap();
        assert!(
            !all()
                .unwrap()
                .into_iter()
                .find(|server| server.id == id)
                .unwrap()
                .online
        );
        observed(first, &status).unwrap();
        let online = all()
            .unwrap()
            .into_iter()
            .find(|server| server.id == id)
            .unwrap();
        assert!(online.online);
        assert_eq!(online.label(), "My Office");
        remember(library(second, &status).unwrap()).unwrap();
        disconnected(first, &id).unwrap();
        observed(first, &status).unwrap();
        let edited = all()
            .unwrap()
            .into_iter()
            .find(|server| server.id == id)
            .unwrap();
        assert_eq!(edited.base, second);
        assert!(edited.online);
        assert_eq!(edited.label(), "My Office");
        registry().unwrap().lock().unwrap().remove(&id).unwrap();
        observed(second, &status).unwrap();
        assert!(!all().unwrap().iter().any(|server| server.id == id));
    }
}
