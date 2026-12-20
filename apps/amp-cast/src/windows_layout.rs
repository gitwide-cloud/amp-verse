//! One Windows server installation. A server installed the old way, or one that
//! only ever received core updates, takes on the installed layout the first time
//! it starts: a launch file, its saved sign-in, Start menu and desktop shortcuts,
//! start with Windows, and the tray icon that opens the web UI.
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// The installed launcher, beside amp-cast.exe.
pub const LAUNCHER: &str = "launch-windows-installed.ps1";
/// Set by the launcher on the server it starts. A server started any other way
/// (an old shortcut, a restart after an update) opens the tray itself.
pub const LAUNCHED_BY: &str = "AMP_VERSE_LAUNCHER";
/// Hands the running server's password to the launcher once, so it can save it
/// with Windows' per-user protection. The launcher removes it before starting
/// anything else.
pub const SAVE_PASSWORD: &str = "AMP_ADOPT_PASSWORD";

/// What the running server knows about itself.
pub struct Facts {
    pub app_dir: PathBuf,
    pub music: PathBuf,
    pub profile: PathBuf,
    pub device: PathBuf,
    pub bind: SocketAddr,
    pub password: Option<String>,
    pub from_launcher: bool,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Create this file; an existing one is never replaced.
    Write(PathBuf, Value),
    /// Run the launcher in tray mode: shortcuts, start with Windows, tray icon.
    OpenTray { save_password: bool },
}

pub fn plan(facts: &Facts) -> Vec<Step> {
    let mut steps = Vec::new();
    // A desktop folder that also hosts the server is the desktop's to manage.
    if !facts.app_dir.join(LAUNCHER).is_file()
        || facts.app_dir.join("amp-player.exe").exists()
        || facts.app_dir.join("amp-player").exists()
    {
        return steps;
    }
    let launch = facts.app_dir.join("installed-launch.json");
    if !launch.exists() {
        let host = match facts.bind.ip() {
            ip if ip.is_unspecified() || ip.is_loopback() => "127.0.0.1".to_string(),
            ip => ip.to_string(),
        };
        // An installed server is reachable on the local network. One that only
        // listened on this computer opens up on its next launch.
        let bind = if facts.bind.ip().is_loopback() {
            SocketAddr::from(([0, 0, 0, 0], facts.bind.port()))
        } else {
            facts.bind
        };
        let mut value = json!({
            "schema": 1,
            "role": "Server",
            "music": facts.music,
            "profile": facts.profile,
            "bind": bind.to_string(),
            "web_url": format!("http://{host}:{}/#cast", facts.bind.port()),
            "fixture": false,
            "adopted": true,
        });
        // Keep the device identity where it already is, so pairings survive.
        if facts.device != facts.profile.join("device") {
            value["device"] = json!(facts.device);
        }
        steps.push(Step::Write(launch, value));
    }
    let auth = facts.profile.join("server-auth-mode.json");
    if !auth.exists() {
        steps.push(Step::Write(
            auth,
            json!({"protected": facts.password.is_some()}),
        ));
    }
    let save_password =
        facts.password.is_some() && !facts.profile.join("lan-control.dpapi").exists();
    if !facts.from_launcher || save_password {
        steps.push(Step::OpenTray { save_password });
    }
    steps
}

/// Carry out the plan. Never stops the server: failures are reported and the
/// server keeps running as it is.
pub fn settle(facts: &Facts) -> Result<(), String> {
    for step in plan(facts) {
        match step {
            Step::Write(path, value) => write_new(&path, &value)?,
            Step::OpenTray { save_password } => open_tray(facts, save_password)?,
        }
    }
    Ok(())
}

fn write_new(path: &Path, value: &Value) -> Result<(), String> {
    use std::io::Write;
    let text = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file
            .write_all(&text)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("Could not write {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!("Could not write {}: {e}", path.display())),
    }
}

#[cfg(windows)]
fn open_tray(facts: &Facts, save_password: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let system = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
    let powershell = PathBuf::from(system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut command = std::process::Command::new(powershell);
    command
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(facts.app_dir.join(LAUNCHER))
        .args(["-Mode", "Tray"])
        .current_dir(&facts.app_dir)
        .env_remove(LAUNCHED_BY)
        .env_remove("AMP_CAST_PASSWORD")
        .creation_flags(0x08000000);
    match (&facts.password, save_password) {
        (Some(password), true) => command.env(SAVE_PASSWORD, password),
        _ => command.env_remove(SAVE_PASSWORD),
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open the server tray: {e}"))
}

#[cfg(not(windows))]
fn open_tray(_: &Facts, _: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(app: &Path, profile: &Path) -> Facts {
        Facts {
            app_dir: app.to_path_buf(),
            music: PathBuf::from("/music"),
            profile: profile.to_path_buf(),
            device: profile.join("device"),
            bind: "0.0.0.0:8787".parse().unwrap(),
            password: Some("secret".into()),
            from_launcher: false,
        }
    }

    #[test]
    fn an_old_server_gets_the_installed_layout_and_keeps_its_identity() {
        let app = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        std::fs::write(app.path().join(LAUNCHER), b"launcher").unwrap();
        let mut old = facts(app.path(), profile.path());
        old.device = PathBuf::from("/elsewhere/device");
        let steps = plan(&old);
        let Step::Write(path, launch) = &steps[0] else {
            panic!("launch file first")
        };
        assert_eq!(path, &app.path().join("installed-launch.json"));
        assert_eq!(launch["role"], "Server");
        assert_eq!(launch["bind"], "0.0.0.0:8787");
        assert_eq!(launch["web_url"], "http://127.0.0.1:8787/#cast");
        assert_eq!(launch["device"], "/elsewhere/device");
        assert_eq!(launch["profile"], json!(profile.path()));
        assert_eq!(
            steps[1],
            Step::Write(
                profile.path().join("server-auth-mode.json"),
                json!({"protected": true})
            )
        );
        assert_eq!(
            steps[2],
            Step::OpenTray {
                save_password: true
            }
        );

        settle(&old).unwrap();
        // Written once; a second start changes nothing it already wrote.
        std::fs::write(profile.path().join("lan-control.dpapi"), b"saved").unwrap();
        let mut again = facts(app.path(), profile.path());
        again.from_launcher = true;
        assert!(plan(&again).is_empty());
        let saved: Value = serde_json::from_slice(
            &std::fs::read(app.path().join("installed-launch.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(saved["device"], "/elsewhere/device");
    }

    #[test]
    fn a_server_started_another_way_still_opens_its_tray() {
        let app = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        std::fs::write(app.path().join(LAUNCHER), b"launcher").unwrap();
        std::fs::write(app.path().join("installed-launch.json"), b"{}").unwrap();
        std::fs::write(profile.path().join("server-auth-mode.json"), b"{}").unwrap();
        std::fs::write(profile.path().join("lan-control.dpapi"), b"saved").unwrap();
        let started = facts(app.path(), profile.path());
        assert_eq!(
            plan(&started),
            vec![Step::OpenTray {
                save_password: false
            }]
        );
        let mut open = facts(app.path(), profile.path());
        open.password = None;
        open.from_launcher = true;
        assert!(plan(&open).is_empty());
    }

    #[test]
    fn desktop_folders_and_core_only_folders_are_left_alone() {
        let app = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        assert!(plan(&facts(app.path(), profile.path())).is_empty());
        std::fs::write(app.path().join(LAUNCHER), b"launcher").unwrap();
        std::fs::write(app.path().join("amp-player.exe"), b"desktop").unwrap();
        assert!(plan(&facts(app.path(), profile.path())).is_empty());
    }

    #[test]
    fn a_server_bound_to_one_address_opens_on_that_address() {
        let app = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        std::fs::write(app.path().join(LAUNCHER), b"launcher").unwrap();
        let mut one = facts(app.path(), profile.path());
        one.bind = "192.168.1.20:8787".parse().unwrap();
        one.password = None;
        let Step::Write(_, launch) = &plan(&one)[0] else {
            panic!()
        };
        assert_eq!(launch["web_url"], "http://192.168.1.20:8787/#cast");
        assert!(launch.get("device").is_none());
    }

    #[test]
    fn a_server_that_only_listened_locally_opens_to_the_local_network() {
        let app = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        std::fs::write(app.path().join(LAUNCHER), b"launcher").unwrap();
        let mut local = facts(app.path(), profile.path());
        local.bind = "127.0.0.1:8787".parse().unwrap();
        let Step::Write(_, launch) = &plan(&local)[0] else {
            panic!()
        };
        assert_eq!(launch["bind"], "0.0.0.0:8787");
        assert_eq!(launch["web_url"], "http://127.0.0.1:8787/#cast");
    }
}
