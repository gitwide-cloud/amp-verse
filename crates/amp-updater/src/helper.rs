use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Serialize, Deserialize)]
pub struct Job {
    pub parent: u32,
    pub destination: PathBuf,
    pub stage: PathBuf,
    pub files: Vec<PathBuf>,
    pub result: PathBuf,
    #[serde(default)]
    pub server: bool,
    #[serde(default)]
    pub arguments: Vec<String>,
}
fn wait(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_ACCESS_RIGHTS, WaitForSingleObject,
        };
        match OpenProcess(PROCESS_ACCESS_RIGHTS(0x00100000), false, pid) {
            Ok(handle) => {
                let result = WaitForSingleObject(handle, 120000).0;
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                if result != 0 {
                    return Err("Application did not close; no files were changed".into());
                }
            }
            Err(error) if error.code().0 as u32 == 0x80070057 => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    #[cfg(not(windows))]
    {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while std::path::Path::new(&format!("/proc/{pid}")).exists() {
            if std::time::Instant::now() > end {
                return Err("Application did not close; no files were changed".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    Ok(())
}
/// Replace the Linux service main process only after its listeners have drained.
#[cfg(target_os = "linux")]
pub fn in_place_command(
    command: std::process::Command,
    job: &std::path::Path,
) -> std::process::Command {
    let mut handoff = std::process::Command::new(command.get_program());
    handoff.arg("--in-place").arg(job);
    handoff
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().ok_or("Missing update job")?;
    let in_place = cfg!(target_os = "linux") && first == "--in-place";
    let path = PathBuf::from(if in_place {
        args.next().ok_or("Missing update job")?
    } else {
        first
    });
    let job: Job = serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if in_place && !job.server {
        return Err("In-place update requires a server job".into());
    }
    if !in_place {
        wait(job.parent)?;
    }
    let outcome = crate::package::install(&job.stage, &job.destination, &job.files);
    if outcome.is_ok() && !job.server {
        // Older local launchers copy this staged file on every launch. A stale
        // copy must never roll a successfully installed release backwards.
        let _ = std::fs::remove_file(job.destination.join("amp-player.next.exe"));
        let _ = std::fs::remove_file(job.destination.join("PENDING_UPDATE.txt"));
    }
    let message = match &outcome {
        Ok(()) => "Update installed".to_string(),
        Err(e) => format!("Update failed: {e}"),
    };
    let _ = std::fs::write(&job.result, message);
    let exe = job.destination.join(if cfg!(windows) {
        if job.server {
            "amp-cast.exe"
        } else {
            "amp-player.exe"
        }
    } else {
        if job.server { "amp-cast" } else { "amp-player" }
    });
    let mut restart = std::process::Command::new(exe);
    restart.args(&job.arguments).current_dir(&job.destination);
    #[cfg(windows)]
    if job.server {
        use std::os::windows::process::CommandExt;
        restart.creation_flags(0x08000000); // Keep a headless server headless.
    }
    // The handoff keeps systemd's main PID, cgroup and supervision intact.
    // Failed transactions also exec the restored server, after recording failure.
    if !in_place {
        restart.spawn().map_err(|e| e.to_string())?;
    }
    // Reclaim the owned download/staging directory after applying the transaction.
    // On Windows the running helper itself remains locked until it exits; large
    // archives and extracted payloads must not accumulate between updates.
    if let (Some(job_root), Some(updates)) = (path.parent(), job.result.parent())
        && job_root.parent() == Some(updates)
        && job.stage == job_root.join("files")
        && job_root
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(".tmp"))
        && !job_root.is_symlink()
        && !job.stage.is_symlink()
    {
        let _ = std::fs::remove_dir_all(&job.stage);
        if let Ok(entries) = std::fs::read_dir(job_root) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let _ = std::fs::remove_dir(job_root);
    }
    #[cfg(target_os = "linux")]
    if in_place {
        use std::os::unix::process::CommandExt;
        return Err(format!("Could not restart server: {}", restart.exec()));
    }
    outcome
}
pub fn main() {
    if let Err(error) = run() {
        let fallback = std::env::temp_dir().join("amp-update-error.txt");
        let _ = std::fs::write(fallback, error);
        std::process::exit(1);
    }
}
