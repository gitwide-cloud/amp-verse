//! One owned process tree, bounded streams and push cancellation; no status loop.
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use std::{
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::watch,
};
type Result<T> = std::result::Result<T, String>;
pub struct Control {
    flag: Arc<AtomicBool>,
    signal: watch::Sender<bool>,
}
pub struct Stop {
    pub flag: Arc<AtomicBool>,
    signal: watch::Receiver<bool>,
}
pub fn cancellation() -> (Control, Stop) {
    let flag = Arc::new(AtomicBool::new(false));
    let (tx, rx) = watch::channel(false);
    (
        Control {
            flag: flag.clone(),
            signal: tx,
        },
        Stop { flag, signal: rx },
    )
}
impl Control {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.signal.send_replace(true);
    }
}
impl Drop for Control {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Stop {
    async fn cancelled(&mut self) {
        if self.flag.load(Ordering::Acquire) {
            return;
        }
        // Only the false->true notification or controller loss can wake this wait.
        let _ = self.signal.changed().await;
    }
}
struct Owned {
    child: Box<dyn ChildWrapper>,
    reaped: bool,
}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.start_kill();
        }
    }
}
async fn bounded(reader: impl AsyncRead + Unpin, maximum: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err("Worker stream exceeds its bound".into());
    }
    Ok(bytes)
}
pub async fn run(
    mut command: Command,
    input: &[u8],
    stop: &mut Stop,
    deadline: Duration,
) -> Result<Vec<u8>> {
    if input.len() > 65536 || deadline.is_zero() || deadline > Duration::from_secs(130) {
        return Err("Invalid worker process bounds".into());
    }
    if stop.flag.load(Ordering::Acquire) {
        return Err("Worker cancelled before launch".into());
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut command = CommandWrap::from(command);
    command.wrap(KillOnDrop);
    #[cfg(windows)]
    command
        .wrap(process_wrap::tokio::CreationFlags(
            windows::Win32::System::Threading::CREATE_NO_WINDOW,
        ))
        .wrap(process_wrap::tokio::JobObject);
    #[cfg(unix)]
    command.wrap(process_wrap::tokio::ProcessGroup::leader());
    let mut owner = Owned {
        child: command.spawn().map_err(|e| e.to_string())?,
        reaped: false,
    };
    let mut stdin = owner
        .child
        .stdin()
        .take()
        .ok_or("Worker stdin unavailable")?;
    let stdout = owner
        .child
        .stdout()
        .take()
        .ok_or("Worker stdout unavailable")?;
    let stderr = owner
        .child
        .stderr()
        .take()
        .ok_or("Worker stderr unavailable")?;
    let result = {
        let operation = async {
            let write = async {
                stdin.write_all(input).await.map_err(|e| e.to_string())?;
                drop(stdin);
                Ok::<_, String>(())
            };
            let wait = async { owner.child.wait().await.map_err(|e| e.to_string()) };
            let (_, out, err, status) = tokio::try_join!(
                write,
                bounded(stdout, 1024 * 1024),
                bounded(stderr, 65536),
                wait
            )?;
            Ok::<_, String>((out, err, status))
        };
        tokio::select! {
            biased;
            _=stop.cancelled()=>Err("Worker cancelled".into()),
            _=tokio::time::sleep(deadline)=>Err("Worker deadline exceeded".into()),
            value=operation=>value,
        }
    };
    match result {
        Ok((output, error, status)) => {
            owner.reaped = true;
            if stop.flag.load(Ordering::Acquire) {
                return Err("Worker cancelled before result acceptance".into());
            }
            if !status.success() {
                return Err(format!(
                    "Worker failed ({status}): {}",
                    String::from_utf8_lossy(&error)
                ));
            }
            Ok(output)
        }
        Err(error) => {
            let kill = owner.child.start_kill();
            match tokio::time::timeout(Duration::from_millis(1500), owner.child.wait()).await {
                Ok(Ok(_)) => {
                    owner.reaped = true;
                    Err(error)
                }
                other => Err(format!(
                    "{error}; process cleanup failed (kill: {kill:?}, wait: {other:?})"
                )),
            }
        }
    }
}
#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
