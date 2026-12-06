//! One explicit Update action: resolve release, verify, stage, hand off installation.
use crate::update_package::Manifest;
use eframe::egui;
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
pub const GITHUB: &str = "https://github.com/gitwide-cloud/amp-verse";
#[derive(Default)]
pub struct Updater {
    rx: Option<mpsc::Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    status: String,
    loaded_result: bool,
    installing: bool,
}
enum Event {
    Progress(String),
    Ready(PathBuf),
    Finished(Result<(), String>),
}
fn release_url(tag: &str, name: &str) -> Result<String, String> {
    let mut url = url::Url::parse(&format!("{GITHUB}/releases/download/")).unwrap();
    url.path_segments_mut()
        .map_err(|_| "Invalid release URL")?
        .pop_if_empty()
        .push(tag)
        .push(name);
    Ok(url.to_string())
}
fn read(
    url: &str,
    limit: u64,
    cancel: &AtomicBool,
    tx: &mpsc::Sender<Event>,
) -> Result<Vec<u8>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled; installed files were kept".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(1800)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", "AMPVerse-Updater")
        .call()
        .map_err(|e| format!("Update download failed: {e}"))?;
    let mut output = Vec::new();
    let mut buffer = [0; 65536];
    let mut input = response.body_mut().as_reader();
    let mut last = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Update cancelled; installed files were kept".into());
        }
        let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if output.len() as u64 + n as u64 > limit {
            return Err("Update exceeds expected size".into());
        }
        output.extend_from_slice(&buffer[..n]);
        if output.len() / 1048576 > last {
            last = output.len() / 1048576;
            let _ = tx.send(Event::Progress(format!("Downloading… {last} MB")));
        }
    }
    Ok(output)
}

fn stage(cancel: &AtomicBool, tx: &mpsc::Sender<Event>) -> Result<Option<PathBuf>, String> {
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let Some(update) =
        amp_updater::delivery::resolve(env!("CARGO_PKG_VERSION"), &platform, cancel)?
    else {
        return Ok(None);
    };
    let tag = update.tag.as_str();
    let manifest = Manifest {
        schema: 1,
        version: update.version,
        packages: update.packages,
    };
    let package = &update.package;
    let _ = tx.send(Event::Progress(format!(
        "Downloading {}…",
        manifest.version
    )));
    let bytes = read(&release_url(tag, &package.name)?, package.size, cancel, tx)?;
    let root = crate::theme::settings_path()
        .ok_or("Settings folder unavailable")?
        .parent()
        .ok_or("Settings folder unavailable")?
        .join("updates");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let temp = tempfile::TempDir::new_in(&root).map_err(|e| e.to_string())?;
    let archive = temp.path().join(&package.name);
    std::fs::write(&archive, bytes).map_err(|e| e.to_string())?;
    crate::update_package::verify(&archive, package)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled".into());
    }
    let stage = temp.path().join("files");
    let mut files = crate::update_package::extract(&archive, &stage)?;
    // A standalone server has its own update action and can keep broadcasting.
    // Never overwrite its running executable during a desktop-only update.
    files.retain(|p| {
        !matches!(
            p.to_str(),
            Some("amp-cast" | "amp-cast.exe" | "amp-server-update" | "amp-server-update.exe")
        )
    });
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let destination = exe
        .parent()
        .ok_or("Application folder missing")?
        .to_path_buf();
    let player = if cfg!(windows) {
        "amp-player.exe"
    } else {
        "amp-player"
    };
    let helper = if cfg!(windows) {
        "amp-update.exe"
    } else {
        "amp-update"
    };
    if !files.contains(&PathBuf::from(player)) || !files.contains(&PathBuf::from(helper)) {
        return Err("Update package is incomplete; current installation retained".into());
    }
    let engine_name = if cfg!(windows) {
        "amp-engine.exe"
    } else {
        "amp-engine"
    };
    if destination.join("addons").join(engine_name).is_file() {
        let key = format!("engine-{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let engine = manifest
            .packages
            .get(&key)
            .filter(|p| crate::update_package::valid_package(p))
            .ok_or("Matching analysis-engine update is missing; installed app retained")?;
        let engine_file = temp.path().join(&engine.name);
        std::fs::write(
            &engine_file,
            read(&release_url(tag, &engine.name)?, engine.size, cancel, tx)?,
        )
        .map_err(|e| e.to_string())?;
        crate::update_package::verify(&engine_file, engine)?;
        let relative = PathBuf::from("addons").join(engine_name);
        std::fs::create_dir_all(stage.join("addons")).map_err(|e| e.to_string())?;
        std::fs::copy(&engine_file, stage.join(&relative)).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                stage.join(&relative),
                std::fs::Permissions::from_mode(0o755),
            )
            .map_err(|e| e.to_string())?;
        }
        if !files.contains(&relative) {
            files.push(relative);
        }
    }
    let probe = tempfile::NamedTempFile::new_in(&destination)
        .map_err(|e| format!("Application folder is not writable: {e}"))?;
    drop(probe);
    let runner = temp.path().join(helper);
    std::fs::copy(stage.join(helper), &runner).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let job = temp.path().join("job.json");
    let result = root.join("last-result.txt");
    let mut output = std::fs::File::create(&job).map_err(|e| e.to_string())?;
    output.write_all(&serde_json::to_vec(&serde_json::json!({"parent":std::process::id(),"destination":destination,"stage":stage,"files":files,"result":result})).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    output.sync_all().map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled".into());
    }
    let kept = temp.keep();
    Ok(Some(kept.join("job.json")))
}
impl Updater {
    pub fn running(&self) -> bool {
        self.rx.is_some() || self.installing
    }
    pub fn status(&self) -> &str {
        &self.status
    }
    pub fn start(&mut self) {
        if self.running() {
            return;
        }
        self.loaded_result = true;
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = "Checking for updates…".into();
        std::thread::spawn(move || match stage(&cancel, &tx) {
            Ok(Some(job)) => {
                let _ = tx.send(Event::Ready(job));
            }
            Ok(None) => {
                let _ = tx.send(Event::Finished(Ok(())));
            }
            Err(e) => {
                let _ = tx.send(Event::Finished(Err(e)));
            }
        });
    }
    /// Consume worker events even when the Add-ons screen is no longer visible.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if !self.loaded_result {
            self.loaded_result = true;
            if let Some(path) = crate::theme::settings_path()
                .and_then(|p| p.parent().map(|p| p.join("updates/last-result.txt")))
                && let Ok(result) = std::fs::read_to_string(path)
            {
                self.status = result;
            }
        }
        let mut disconnected = false;
        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        for event in events {
            match event {
                Event::Progress(s) => self.status = s,
                Event::Finished(result) => {
                    self.status = result.err().unwrap_or_else(|| "Already up to date".into());
                }
                Event::Ready(job) => {
                    if self.cancel.load(Ordering::Relaxed) {
                        self.status = "Update cancelled; downloaded files retained".into();
                        continue;
                    }
                    let helper = job.parent().unwrap().join(if cfg!(windows) {
                        "amp-update.exe"
                    } else {
                        "amp-update"
                    });
                    let mut cmd = std::process::Command::new(helper);
                    cmd.arg(job);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x08000000);
                    }
                    match cmd.spawn() {
                        Ok(_) => {
                            self.installing = true;
                            self.status = "Installing update and restarting…".into();
                            ctx.send_viewport_cmd_to(
                                egui::ViewportId::ROOT,
                                egui::ViewportCommand::Close,
                            );
                        }
                        Err(e) => self.status = format!("Could not start installer: {e}"),
                    }
                }
            }
        }
        if disconnected {
            self.rx = None;
        }
        if self.running() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    pub fn show_status(&mut self, ui: &mut egui::Ui) {
        let running = self.running();
        ui.hyperlink_to("GitHub", GITHUB);
        if running && !self.installing && ui.button("Cancel update").clicked() {
            self.cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling…".into();
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.weak(format!(
            "Installed {} · Update downloads, installs and restarts the app.",
            env!("CARGO_PKG_VERSION")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_update_never_connects() {
        let (tx, _) = mpsc::channel();
        let error = read("https://invalid.invalid", 100, &AtomicBool::new(true), &tx).unwrap_err();
        assert!(error.contains("cancelled"));
    }
    #[test]
    fn download_reads_exact_bytes_and_reports_progress() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/package", listener.local_addr().unwrap());
        let bytes = vec![42u8; 2 * 1024 * 1024];
        let sent = bytes.clone();
        let worker = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 8192];
            let _ = socket.read(&mut request).unwrap();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                sent.len()
            )
            .unwrap();
            socket.write_all(&sent).unwrap();
        });
        let (tx, rx) = mpsc::channel();
        assert_eq!(
            read(&url, bytes.len() as u64, &AtomicBool::new(false), &tx).unwrap(),
            bytes
        );
        worker.join().unwrap();
        assert!(rx.try_iter().any(|e| matches!(e, Event::Progress(_))));
    }
}
