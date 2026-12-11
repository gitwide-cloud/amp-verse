//! Stable per-user overrides, with read-only migration from portable installations.
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub struct Roots {
    exe: Option<PathBuf>,
    read: Vec<PathBuf>,
}
impl Roots {
    /// `exe` is the executable's parent; `user` is the complete user add-on
    /// directory. Portable reads may use `exe/addons` until a user copy exists.
    /// Writes always use the first configured directory, or return an error;
    /// writability never changes which installation takes precedence.
    pub fn new(exe: Option<PathBuf>, user: Option<PathBuf>) -> Self {
        let mut read = Vec::new();
        for path in [user, exe.as_ref().map(|p| p.join("addons"))]
            .into_iter()
            .flatten()
        {
            if !read.contains(&path) {
                read.push(path);
            }
        }
        Self { exe, read }
    }
    pub fn candidates(&self, name: &str) -> Vec<PathBuf> {
        self.read.iter().map(|p| p.join(name)).collect()
    }
    pub fn winner(&self, name: &str) -> Option<PathBuf> {
        for path in self.candidates(name) {
            if path.with_file_name(format!("{name}.disabled")).exists() {
                return None;
            }
            // Do not silently bypass an unreadable or damaged higher-priority copy.
            if path.try_exists().unwrap_or(true) {
                return Some(path);
            }
        }
        None
    }
    pub fn write(&self, name: &str) -> Result<PathBuf, String> {
        let directory = self.read.first().ok_or("Add-on storage unavailable")?;
        std::fs::create_dir_all(directory)
            .map_err(|e| format!("Cannot create add-on storage: {e}"))?;
        let _probe = tempfile::NamedTempFile::new_in(directory)
            .map_err(|e| format!("Add-on storage is not writable: {e}"))?;
        Ok(directory.join(name))
    }
    pub fn remove(&self, name: &str) -> Result<(), String> {
        let target = self.write(name)?;
        // A user tombstone prevents an executable-side copy reappearing after removal.
        atomic_write(
            &target.with_file_name(format!("{name}.disabled")),
            b"disabled",
        )?;
        if target.exists() {
            std::fs::remove_file(target).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
pub fn roots() -> &'static Roots {
    static ROOTS: OnceLock<Roots> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        #[cfg(windows)]
        let user =
            std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("AMPVerse/addons"));
        #[cfg(not(windows))]
        let user = std::env::var_os("XDG_DATA_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
            .map(|p| p.join("amp-verse/addons"));
        Roots::new(exe, user)
    })
}
pub fn winner(name: &str) -> Option<PathBuf> {
    roots().winner(name)
}
pub fn write(name: &str) -> Result<PathBuf, String> {
    roots().write(name)
}
pub fn beside_exe(name: &str) -> Option<PathBuf> {
    roots().exe.as_ref().map(|p| p.join(name))
}
pub fn reactivate(name: &str) -> Result<(), String> {
    let marker = write(name)?.with_file_name(format!("{name}.disabled"));
    match std::fs::remove_file(marker) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Missing add-on directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn bounded_read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut data = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > limit {
        return Err("Add-on file exceeds size limit".into());
    }
    Ok(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_read_accepts_exact_limit_and_rejects_one_extra_byte() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("podcasts.ampplugin");
        std::fs::write(&path, vec![b' '; 65536]).unwrap();
        assert_eq!(bounded_read(&path, 65536).unwrap().len(), 65536);
        std::fs::write(&path, vec![b' '; 65537]).unwrap();
        assert!(bounded_read(&path, 65536).is_err());
    }
    #[test]
    fn migration_update_removal_and_reinstall_use_one_policy() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("app");
        let user = temp.path().join("user");
        std::fs::create_dir_all(exe.join("addons")).unwrap();
        let shared = exe.join("addons/test");
        std::fs::write(&shared, b"old").unwrap();
        let roots = Roots::new(Some(exe), Some(user.clone()));
        assert_eq!(roots.winner("test"), Some(shared.clone()));
        atomic_write(&roots.write("test").unwrap(), b"new").unwrap();
        assert_eq!(roots.winner("test"), Some(user.join("test")));
        roots.remove("test").unwrap();
        assert_eq!(roots.winner("test"), None);
        assert_eq!(std::fs::read(shared).unwrap(), b"old");
        atomic_write(&roots.write("test").unwrap(), b"again").unwrap();
        std::fs::remove_file(user.join("test.disabled")).unwrap();
        assert_eq!(roots.winner("test"), Some(user.join("test")));
    }
    #[test]
    fn unavailable_user_storage_never_redirects_writes() {
        let temp = tempfile::tempdir().unwrap();
        let blocked = temp.path().join("file");
        std::fs::write(&blocked, b"keep").unwrap();
        let roots = Roots::new(Some(temp.path().into()), Some(blocked));
        assert!(roots.write("test").is_err());
        assert!(!temp.path().join("addons/test").exists());
    }
}
