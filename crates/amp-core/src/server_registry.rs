//! Local connection identity shared by Library, Cast and Remote. Contains no audio or secrets.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
const MAX_SERVERS: usize = 1000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Server {
    pub id: String,
    pub base: String,
    pub name: String,
    #[serde(default)]
    pub alias: String,
    pub kind: String,
    #[serde(default)]
    pub library_id: String,
    #[serde(default)]
    pub station_id: String,
    #[serde(default)]
    pub capabilities: Value,
    #[serde(default)]
    pub password_required: bool,
    #[serde(skip)]
    pub online: bool,
}
impl Server {
    pub fn label(&self) -> &str {
        if self.alias.is_empty() {
            &self.name
        } else {
            &self.alias
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Listen,
    Remote,
    Library,
}
#[derive(Clone, Serialize, Deserialize)]
struct Document {
    version: u32,
    #[serde(default = "existing_registry_is_authoritative")]
    legacy_library_imported: bool,
    servers: BTreeMap<String, Server>,
    selected: BTreeMap<Role, String>,
}
impl Document {
    fn validate(&self, bytes: usize) -> Result<(), String> {
        if bytes > MAX_DOCUMENT_BYTES {
            return Err("Saved server list exceeds its limit".into());
        }
        if self.version != 1 || self.servers.len() > MAX_SERVERS {
            return Err("Unsupported saved server list".into());
        }
        Ok(())
    }
}
fn existing_registry_is_authoritative() -> bool {
    true
}
pub struct Registry {
    path: PathBuf,
    document: Document,
    revision: u64,
}
impl Registry {
    pub fn load(path: &Path) -> Result<Self, String> {
        let document = match std::fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > MAX_DOCUMENT_BYTES {
                    return Err("Saved server list exceeds its limit".into());
                }
                let value: Document = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                value.validate(bytes.len())?;
                value
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Document {
                version: 1,
                legacy_library_imported: false,
                servers: BTreeMap::new(),
                selected: BTreeMap::new(),
            },
            Err(e) => return Err(e.to_string()),
        };
        Ok(Self {
            path: path.into(),
            document,
            revision: 0,
        })
    }
    pub fn all(&self) -> Vec<Server> {
        self.document.servers.values().cloned().collect()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn selected(&self, role: Role) -> Option<Server> {
        self.document
            .selected
            .get(&role)
            .and_then(|id| self.document.servers.get(id))
            .cloned()
    }
    /// Import old Library pairing once. Removal must remain authoritative after restart.
    pub fn import_legacy_library(&mut self, server: Option<Server>) -> Result<bool, String> {
        if self.document.legacy_library_imported {
            return Ok(false);
        }
        if let Some(server) = server
            && !self.document.selected.contains_key(&Role::Library)
        {
            let id = server.id.clone();
            if !self.document.servers.contains_key(&id) {
                self.remember(server)?;
            }
            self.select(Role::Library, &id)?;
        }
        let mut next = self.document.clone();
        next.legacy_library_imported = true;
        self.commit(next)?;
        Ok(true)
    }
    /// A delayed background reply cannot undo a user's removal or address edit.
    pub fn remember_if_current(
        &mut self,
        previous: &Server,
        verified: Server,
    ) -> Result<bool, String> {
        if previous.id != verified.id {
            return Err("Server identity changed".into());
        }
        if !self
            .document
            .servers
            .get(&previous.id)
            .is_some_and(|current| current.base == previous.base)
        {
            return Ok(false);
        }
        self.remember(verified)?;
        Ok(true)
    }
    fn commit(&mut self, next: Document) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&next).map_err(|error| error.to_string())?;
        next.validate(bytes.len())?;
        let parent = self
            .path
            .parent()
            .ok_or("Server registry directory unavailable")?;
        crate::coordination::directory(parent)?;
        crate::coordination::atomic_write(&self.path, &next)?;
        self.document = next;
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    /// Call only after checking this stable identity against the public endpoint.
    pub fn remember(&mut self, mut server: Server) -> Result<(), String> {
        let url = url::Url::parse(&server.base).map_err(|_| "Invalid server address")?;
        if server.id.is_empty()
            || server.id.len() > 256
            || server.id.chars().any(char::is_control)
            || !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
        {
            return Err("Verified server identity and address required".into());
        }
        server.base = url.as_str().trim_end_matches('/').into();
        if let Some(old) = self.document.servers.get(&server.id) {
            server.alias = old.alias.clone();
            if server.library_id.is_empty() {
                server.library_id = old.library_id.clone()
            }
            if server.station_id.is_empty() {
                server.station_id = old.station_id.clone()
            }
            if old == &server {
                return Ok(());
            }
        }
        if !self.document.servers.contains_key(&server.id)
            && self.document.servers.len() >= MAX_SERVERS
        {
            return Err("Saved server list is full".into());
        }
        if serde_json::to_vec(&server)
            .map_err(|e| e.to_string())?
            .len()
            > 16384
        {
            return Err("Server description too large".into());
        }
        let mut next = self.document.clone();
        next.servers.insert(server.id.clone(), server);
        self.commit(next)
    }
    pub fn select(&mut self, role: Role, id: &str) -> Result<(), String> {
        if !self.document.servers.contains_key(id) {
            return Err("Choose a saved server first".into());
        }
        if self
            .document
            .selected
            .get(&role)
            .is_some_and(|selected| selected == id)
        {
            return Ok(());
        }
        let mut next = self.document.clone();
        next.selected.insert(role, id.into());
        self.commit(next)
    }
    pub fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        if name.len() > 200 {
            return Err("Server name too long".into());
        }
        let mut next = self.document.clone();
        next.servers
            .get_mut(id)
            .ok_or("Saved server unavailable")?
            .alias = name.trim().into();
        self.commit(next)
    }
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let mut next = self.document.clone();
        next.servers.remove(id);
        next.selected.retain(|_, value| value != id);
        self.commit(next)
    }
    pub fn offline(&mut self, id: &str) {
        if let Some(server) = self.document.servers.get_mut(id) {
            server.online = false;
            self.revision = self.revision.wrapping_add(1)
        }
    }
}
pub fn shared() -> Result<&'static Mutex<Registry>, String> {
    static REGISTRY: OnceLock<Result<Mutex<Registry>, String>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            Registry::load(&crate::coordination::device_config_dir()?.join("servers.json"))
                .map(Mutex::new)
        })
        .as_ref()
        .map_err(Clone::clone)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn server(id: &str, base: &str) -> Server {
        Server {
            id: id.into(),
            base: base.into(),
            name: id.into(),
            alias: String::new(),
            kind: "library".into(),
            library_id: "shared-music".into(),
            station_id: "radio".into(),
            capabilities: serde_json::json!({"library":true}),
            password_required: false,
            online: true,
        }
    }
    #[test]
    fn whole_document_limit_preserves_file_and_memory_on_rejected_discovery() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("servers.json");
        let mut registry = Registry::load(&path).unwrap();
        let mut next = registry.document.clone();
        for index in 0..340 {
            let mut entry = server(&format!("fixture-{index}"), "http://music-box:8787");
            entry.capabilities = serde_json::json!({"description":"x".repeat(13000)});
            assert!(serde_json::to_vec(&entry).unwrap().len() < 16384);
            next.servers.insert(entry.id.clone(), entry);
        }
        while serde_json::to_vec_pretty(&next).unwrap().len() > MAX_DOCUMENT_BYTES {
            next.servers.pop_last();
        }
        registry.commit(next).unwrap();
        let before = std::fs::read(&path).unwrap();
        let revision = registry.revision;
        let count = registry.all().len();
        let mut extra = server("one-more", "http://another-box:8787");
        extra.capabilities = serde_json::json!({"description":"x".repeat(13000)});
        assert!(registry.remember(extra).unwrap_err().contains("limit"));
        assert_eq!(registry.revision, revision);
        assert_eq!(registry.all().len(), count);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let reopened = Registry::load(&path).unwrap();
        assert_eq!(reopened.all().len(), count);
        assert!(!reopened.document.servers.contains_key("one-more"));
    }
    #[test]
    fn unsupported_document_cannot_replace_a_readable_registry() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("servers.json");
        let mut registry = Registry::load(&path).unwrap();
        registry
            .remember(server("fixture", "http://music-box:8787"))
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut invalid = registry.document.clone();
        invalid.version = 2;
        assert!(registry.commit(invalid).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(Registry::load(&path).unwrap().all().len(), 1);
    }
    #[test]
    fn restart_retains_history_and_separate_roles_without_assuming_online() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("servers.json");
        let mut first = Registry::load(&path).unwrap();
        first
            .remember(server("office", "http://office:8787"))
            .unwrap();
        first
            .remember(server("sager", "http://sager:8790"))
            .unwrap();
        first.select(Role::Library, "office").unwrap();
        first.select(Role::Listen, "office").unwrap();
        first.select(Role::Remote, "sager").unwrap();
        let next = Registry::load(&path).unwrap();
        assert_eq!(next.all().len(), 2);
        assert_eq!(next.selected(Role::Library).unwrap().id, "office");
        assert_eq!(next.selected(Role::Remote).unwrap().id, "sager");
        assert!(!next.selected(Role::Listen).unwrap().online);
    }
    #[test]
    fn duplicate_discovery_and_ip_change_keep_alias_and_offline_rows() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::load(&temp.path().join("servers.json")).unwrap();
        registry
            .remember(server("office", "http://192.168.1.10:8787"))
            .unwrap();
        registry.rename("office", "Office music").unwrap();
        registry.offline("office");
        assert_eq!(registry.all().len(), 1);
        registry
            .remember(server("office", "http://192.168.1.20:8787"))
            .unwrap();
        assert_eq!(registry.all().len(), 1);
        assert_eq!(registry.all()[0].label(), "Office music");
        assert_eq!(registry.all()[0].base, "http://192.168.1.20:8787");
    }
    #[test]
    fn background_reply_cannot_restore_removed_server_or_undo_address_edit() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::load(&temp.path().join("servers.json")).unwrap();
        let old = server("office", "http://old:8787");
        registry.remember(old.clone()).unwrap();
        registry
            .remember(server("office", "http://edited:8787"))
            .unwrap();
        assert!(!registry.remember_if_current(&old, old.clone()).unwrap());
        assert_eq!(registry.all()[0].base, "http://edited:8787");
        registry.remove("office").unwrap();
        assert!(!registry.remember_if_current(&old, old.clone()).unwrap());
        assert!(registry.all().is_empty());
    }
    #[test]
    fn removing_one_server_preserves_other_role_and_music_is_not_in_registry() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::load(&temp.path().join("servers.json")).unwrap();
        registry
            .remember(server("office", "http://office:8787"))
            .unwrap();
        registry
            .remember(server("sager", "http://sager:8790"))
            .unwrap();
        registry.select(Role::Library, "office").unwrap();
        registry.select(Role::Remote, "sager").unwrap();
        registry.remove("office").unwrap();
        assert!(registry.selected(Role::Library).is_none());
        assert_eq!(registry.selected(Role::Remote).unwrap().id, "sager");
    }
    #[test]
    fn old_library_pairing_imports_once_and_cannot_restore_removed_server_after_restart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("servers.json");
        let mut registry = Registry::load(&path).unwrap();
        let legacy = server("office", "http://office:8787");
        assert!(
            registry
                .import_legacy_library(Some(legacy.clone()))
                .unwrap()
        );
        assert_eq!(registry.selected(Role::Library).unwrap().id, "office");
        registry.remove("office").unwrap();
        let mut restarted = Registry::load(&path).unwrap();
        assert!(!restarted.import_legacy_library(Some(legacy)).unwrap());
        assert!(restarted.all().is_empty());
        assert!(restarted.selected(Role::Library).is_none());
    }
    #[test]
    fn legacy_import_never_overrides_a_new_selected_library() {
        let temp = tempfile::tempdir().unwrap();
        let mut registry = Registry::load(&temp.path().join("servers.json")).unwrap();
        registry
            .remember(server("sager", "http://sager:8790"))
            .unwrap();
        registry.select(Role::Library, "sager").unwrap();
        registry
            .import_legacy_library(Some(server("office", "http://office:8787")))
            .unwrap();
        assert_eq!(registry.selected(Role::Library).unwrap().id, "sager");
        assert_eq!(registry.all().len(), 1);
    }
    #[test]
    fn existing_registry_without_migration_marker_cannot_revive_old_pairing() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("servers.json");
        std::fs::write(&path, r#"{"version":1,"servers":{},"selected":{}}"#).unwrap();
        let mut registry = Registry::load(&path).unwrap();
        assert!(
            !registry
                .import_legacy_library(Some(server("office", "http://office:8787")))
                .unwrap()
        );
        assert!(registry.all().is_empty());
    }
}
