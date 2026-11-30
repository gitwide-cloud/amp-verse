//! Common native connection registry adapter. No playback or automatic station commands.
use amp_core::server_registry::{self, Role, Server};
use serde_json::Value;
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
pub fn select(role: Role, id: &str) -> Result<(), String> {
    registry()?
        .lock()
        .map_err(|_| "Saved server registry busy")?
        .select(role, id)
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
        let key = eframe::egui::Id::new(("server-alias", &server.id));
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
        if ui.button("Remove saved server").clicked() {
            result = (|| {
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
