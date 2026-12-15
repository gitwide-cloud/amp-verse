use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

const PASSWORD_FILE: &str = "management-password";
const MAX_PASSWORD_BYTES: u64 = 128;

pub(super) fn for_service(
    config_dir: &Path,
    configured: Option<String>,
) -> io::Result<Option<String>> {
    if configured.is_some() {
        return Ok(configured);
    }

    let path = config_dir.join(PASSWORD_FILE);
    if let Some(password) = read_saved(&path)? {
        return Ok(Some(password));
    }
    // A service update must not change credentials on an existing server.
    if config_dir.join("server.json").try_exists()? {
        return Ok(None);
    }

    fs::create_dir_all(config_dir)?;
    let password = amp_core::coordination::token();
    let mut staged = tempfile::NamedTempFile::new_in(config_dir)?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    writeln!(staged, "{password}")?;
    staged.as_file().sync_all()?;
    match staged.persist_noclobber(&path) {
        Ok(_) => {
            File::open(config_dir)?.sync_all()?;
            Ok(Some(password))
        }
        Err(err) if err.error.kind() == io::ErrorKind::AlreadyExists => {
            read_saved(&path)?.map(Some).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "The server password was removed during setup",
                )
            })
        }
        Err(err) => Err(err.error),
    }
}

fn read_saved(path: &Path) -> io::Result<Option<String>> {
    let metadata = match path.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "The server password must be a private file owned by the service",
        ));
    }
    let mut value = String::new();
    File::open(path)?
        .take(MAX_PASSWORD_BYTES + 1)
        .read_to_string(&mut value)?;
    let password = value.trim_end_matches('\n');
    if value.len() as u64 > MAX_PASSWORD_BYTES
        || password.len() < 16
        || !password.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The saved server password is invalid",
        ));
    }
    Ok(Some(password.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_service_saves_one_private_password_for_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let first = for_service(dir.path(), None).unwrap().unwrap();
        fs::write(dir.path().join("server.json"), b"{}").unwrap();
        assert_eq!(for_service(dir.path(), None).unwrap(), Some(first));
        let saved = fs::metadata(dir.path().join(PASSWORD_FILE)).unwrap();
        assert_eq!(saved.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn upgrade_keeps_existing_setup_and_explicit_passwords() {
        let dir = tempfile::tempdir().unwrap();
        let explicit = Some("fixture-admin-password".to_owned());
        assert_eq!(for_service(dir.path(), explicit.clone()).unwrap(), explicit);
        assert!(!dir.path().join(PASSWORD_FILE).exists());
        fs::write(dir.path().join("server.json"), b"{}").unwrap();
        assert_eq!(for_service(dir.path(), None).unwrap(), None);
        assert!(!dir.path().join(PASSWORD_FILE).exists());
    }

    #[test]
    fn simultaneous_initialization_keeps_one_password() {
        let dir = tempfile::tempdir().unwrap();
        let gate = std::sync::Barrier::new(2);
        let passwords = std::thread::scope(|scope| {
            let first = scope.spawn(|| {
                gate.wait();
                for_service(dir.path(), None).unwrap()
            });
            gate.wait();
            let second = for_service(dir.path(), None).unwrap();
            (first.join().unwrap(), second)
        });
        assert!(passwords.0.is_some());
        assert_eq!(passwords.0, passwords.1);
    }

    #[test]
    fn an_insecure_or_damaged_saved_password_stops_the_service() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PASSWORD_FILE);
        for_service(dir.path(), None).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            for_service(dir.path(), None).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, b"").unwrap();
        assert_eq!(
            for_service(dir.path(), None).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
