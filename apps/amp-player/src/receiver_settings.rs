//! Desktop receiver preferences are independent of the selected remote station.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Preferences {
    pub enabled: bool,
    pub password: String,
}
fn path() -> Result<PathBuf, String> {
    crate::theme::settings_path()
        .map(|p| p.with_file_name("receiver.json"))
        .ok_or_else(|| "Settings folder unavailable".into())
}
pub(crate) fn load() -> Result<Preferences, String> {
    load_from(&path()?)
}
fn load_from(path: &std::path::Path) -> Result<Preferences, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(e) => Err(e.to_string()),
    }
}
pub(crate) fn save(value: &Preferences) -> Result<(), String> {
    save_to(&path()?, value)
}
fn save_to(path: &std::path::Path, value: &Preferences) -> Result<(), String> {
    use std::io::Write;
    let parent = path.parent().ok_or("Settings folder unavailable")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec(value).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receiver_preferences_survive_restart_without_touching_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("receiver.json");
        let existing = dir.path().join("theme.txt");
        std::fs::write(&existing, "classic").unwrap();
        assert!(!load_from(&path).unwrap().enabled);
        save_to(
            &path,
            &Preferences {
                enabled: true,
                password: "fixture-only".into(),
            },
        )
        .unwrap();
        let restored = load_from(&path).unwrap();
        assert!(restored.enabled);
        assert_eq!(restored.password, "fixture-only");
        assert_eq!(std::fs::read_to_string(existing).unwrap(), "classic");
        std::fs::write(&path, "broken").unwrap();
        assert!(
            load_from(&path).is_err(),
            "Do not replace unreadable preferences with defaults"
        );
    }
}
