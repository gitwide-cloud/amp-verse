//! Per-user credentials. Windows uses DPAPI; Unix storage is restricted to 0700/0600.
#[cfg(windows)]
mod platform {
    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *mut core::ffi::c_void,
            prompt: *mut core::ffi::c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut core::ffi::c_void,
            prompt: *mut core::ffi::c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }
    pub fn convert(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
        if bytes.len() > 65536 {
            return Err("Credential exceeds bound".into());
        }
        let input = Blob {
            size: bytes.len() as u32,
            data: bytes.as_ptr().cast_mut(),
        };
        let mut output = Blob {
            size: 0,
            data: core::ptr::null_mut(),
        };
        // DPAPI binds to the current Windows user; UI_FORBIDDEN prevents prompts.
        let ok = unsafe {
            if protect {
                CryptProtectData(
                    &input,
                    core::ptr::null(),
                    core::ptr::null(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    1,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &input,
                    core::ptr::null_mut(),
                    core::ptr::null(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    1,
                    &mut output,
                )
            }
        };
        if ok == 0 {
            return Err(
                "Windows could not access this account's protected station credential".into(),
            );
        }
        let result = if output.size == 0 {
            Vec::new()
        } else if output.data.is_null() {
            return Err("Invalid protected credential output".into());
        } else {
            unsafe { core::slice::from_raw_parts(output.data, output.size as usize).to_vec() }
        };
        unsafe {
            LocalFree(output.data.cast());
        }
        Ok(result)
    }
}
pub fn seal(bytes: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        platform::convert(bytes, true)
    }
    #[cfg(not(windows))]
    {
        Ok(bytes.to_vec())
    }
}
pub fn open(bytes: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        platform::convert(bytes, false)
    }
    #[cfg(not(windows))]
    {
        Ok(bytes.to_vec())
    }
}
fn server_access_path(root: &std::path::Path, id: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    root.join(format!("{:x}.json", Sha256::digest(id.as_bytes())))
}
fn write_server_access(root: &std::path::Path, id: &str, password: &str) -> Result<(), String> {
    if password.len() > 1024 {
        return Err("Server password exceeds its limit".into());
    }
    let payload = serde_json::to_vec(&serde_json::json!({"server_id":id,"password":password}))
        .map_err(|e| e.to_string())?;
    crate::playlist_sync::save(&server_access_path(root, id), &seal(&payload)?)
}
fn read_server_access(root: &std::path::Path, id: &str) -> Result<Option<String>, String> {
    let bytes = match std::fs::read(server_access_path(root, id)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if bytes.len() > 65536 {
        return Err("Saved server access exceeds its limit".into());
    }
    let secret: Vec<u8> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let value: serde_json::Value =
        serde_json::from_slice(&open(&secret)?).map_err(|e| e.to_string())?;
    if value["server_id"] != id {
        return Err("Saved server access belongs to a different device".into());
    }
    Ok(Some(
        value["password"]
            .as_str()
            .ok_or("Saved server password unavailable")?
            .into(),
    ))
}
pub fn remember_server(id: &str, password: &str) -> Result<(), String> {
    write_server_access(
        &amp_core::coordination::device_config_dir()?.join("server-access"),
        id,
        password,
    )
}
pub fn server_password(id: &str) -> Result<Option<String>, String> {
    read_server_access(
        &amp_core::coordination::device_config_dir()?.join("server-access"),
        id,
    )
}
pub fn forget_server(id: &str) -> Result<(), String> {
    let path = server_access_path(
        &amp_core::coordination::device_config_dir()?.join("server-access"),
        id,
    );
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn credential_roundtrip() {
        let secret = b"fixture-only-credential";
        let protected = super::seal(secret).unwrap();
        assert_eq!(super::open(&protected).unwrap(), secret);
        #[cfg(windows)]
        assert_ne!(protected, secret);
    }
    #[test]
    fn saved_server_access_is_scoped_and_uses_existing_private_storage() {
        let temp = tempfile::tempdir().unwrap();
        super::write_server_access(temp.path(), "office", "fixture-password").unwrap();
        assert_eq!(
            super::read_server_access(temp.path(), "office")
                .unwrap()
                .as_deref(),
            Some("fixture-password")
        );
        assert!(
            super::read_server_access(temp.path(), "other-server")
                .unwrap()
                .is_none()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(super::server_access_path(temp.path(), "office"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }
}
