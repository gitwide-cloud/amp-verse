//! One owned process tree, bounded streams and push cancellation; no status loop.
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use std::{
    process::{ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{mpsc, watch},
    task::JoinSet,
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
        if !self.flag.load(Ordering::Acquire) {
            let _ = self.signal.changed().await;
        }
    }
}
struct Owned {
    child: Box<dyn ChildWrapper>,
    cleaned: bool,
}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.cleaned {
            let _ = self.child.start_kill();
        }
    }
}
enum Pipe {
    Input,
    Output(Vec<u8>),
    Error(Vec<u8>),
}
enum Outcome {
    Parent(std::io::Result<ExitStatus>),
    Stopped(String),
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
fn notify(result: Result<Pipe>, signal: &mpsc::Sender<String>) -> Result<Pipe> {
    if let Err(error) = &result {
        // Exactly three tasks can report once each; capacity is three. If the
        // receiver is gone, cleanup still consumes this task's retained result.
        let _ = signal.try_send(error.clone());
    }
    result
}
fn absent(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(libc::ESRCH)
    }
    #[cfg(not(unix))]
    {
        let _ = error;
        false
    }
}
async fn drain(jobs: &mut JoinSet<Result<Pipe>>) -> Result<(Vec<u8>, Vec<u8>)> {
    let (mut output, mut error, mut failure) = (None, None, None);
    while let Some(result) = jobs.join_next().await {
        match result {
            Ok(Ok(Pipe::Input)) => (),
            Ok(Ok(Pipe::Output(bytes))) => output = Some(bytes),
            Ok(Ok(Pipe::Error(bytes))) => error = Some(bytes),
            Ok(Err(reason)) => {
                if failure.is_none() {
                    failure = Some(reason);
                }
            }
            Err(reason) => {
                if failure.is_none() {
                    failure = Some(reason.to_string());
                }
            }
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    Ok((
        output.ok_or("Worker stdout incomplete")?,
        error.ok_or("Worker stderr incomplete")?,
    ))
}
pub async fn run(
    command: Command,
    input: &[u8],
    stop: &mut Stop,
    deadline: Duration,
) -> Result<Vec<u8>> {
    run_bounded(command, input, stop, deadline, 1024 * 1024).await
}

/// Decoder output has a distinct explicit cap; worker JSON keeps its 1 MiB cap.
pub async fn run_bounded(
    command: Command,
    input: &[u8],
    stop: &mut Stop,
    deadline: Duration,
    stdout_limit: usize,
) -> Result<Vec<u8>> {
    if stdout_limit == 0 || stdout_limit > (30_000 * 441 - 1) * 4 {
        return Err("Invalid worker process bounds".into());
    }
    run_transport(
        command,
        input,
        stop,
        deadline,
        Bounds {
            input: 65536,
            output: stdout_limit,
            seconds: 130,
            reject_stderr: false,
        },
    )
    .await
}
/// One explicit offline SCNet CPU window, never a change to live playback's broker.
pub async fn run_stem_chunk(command: Command, input: &[u8], stop: &mut Stop) -> Result<Vec<u8>> {
    run_transport(
        command,
        input,
        stop,
        Duration::from_secs(60),
        Bounds {
            input: crate::stem_window::MAX_INPUT,
            output: crate::stem_window::MAX_OUTPUT,
            seconds: 60,
            reject_stderr: false,
        },
    )
    .await
}
/// The section child has its own 240-second deadline; allow bounded cleanup margin.
pub async fn run_section(command: Command, input: &[u8], stop: &mut Stop) -> Result<Vec<u8>> {
    run_transport(
        command,
        input,
        stop,
        Duration::from_secs(250),
        Bounds {
            input: 16384,
            output: 1024 * 1024,
            seconds: 250,
            reject_stderr: false,
        },
    )
    .await
}
/// Complete stereo44100 snapshot has its own cap; beat/JSON caps are unchanged.
pub async fn run_section_decode(command: Command, stop: &mut Stop) -> Result<Vec<u8>> {
    run_transport(
        command,
        b"",
        stop,
        Duration::from_secs(60),
        Bounds {
            input: 0,
            output: crate::section_audio::MAX_SAMPLES * 8,
            seconds: 60,
            reject_stderr: true,
        },
    )
    .await
}
struct Bounds {
    input: usize,
    output: usize,
    seconds: u64,
    reject_stderr: bool,
}
async fn run_transport(
    mut command: Command,
    input: &[u8],
    stop: &mut Stop,
    deadline: Duration,
    bounds: Bounds,
) -> Result<Vec<u8>> {
    if input.len() > bounds.input
        || deadline.is_zero()
        || deadline > Duration::from_secs(bounds.seconds)
    {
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
        cleaned: false,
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
    let mut jobs = JoinSet::new();
    let (signal, mut faults) = mpsc::channel(3);
    let bytes = input.to_vec();
    let tx = signal.clone();
    jobs.spawn(async move {
        let result = stdin
            .write_all(&bytes)
            .await
            .map(|_| Pipe::Input)
            .map_err(|e| e.to_string());
        drop(stdin);
        notify(result, &tx)
    });
    let tx = signal.clone();
    jobs.spawn(async move { notify(bounded(stdout, bounds.output).await.map(Pipe::Output), &tx) });
    jobs.spawn(async move { notify(bounded(stderr, 65536).await.map(Pipe::Error), &signal) });
    let outcome = tokio::select! {
        biased;
        _=stop.cancelled()=>Outcome::Stopped("Worker cancelled".into()),
        Some(error)=faults.recv()=>Outcome::Stopped(error),
        _=tokio::time::sleep(deadline)=>Outcome::Stopped("Worker deadline exceeded".into()),
        // Borrow the native child below the tree wrapper, without consuming the
        // wrapper/Job Object. Waiting for the whole tree here can hide parent exit.
        status=owner.child.inner_mut().wait()=>Outcome::Parent(status),
    };
    let reason = match &outcome {
        Outcome::Stopped(reason) => reason.clone(),
        Outcome::Parent(Err(error)) => format!("Worker exit wait failed: {error}"),
        Outcome::Parent(Ok(status)) => format!("Worker exited ({status})"),
    };
    // Terminate remaining namespace members after EVERY parent outcome, even a
    // successful parent with a live detached-stdio descendant. Never wait on the
    // tree before termination: wrappers can otherwise start an unbounded reaper.
    if let Err(error) = owner.child.start_kill()
        && !absent(&error)
    {
        jobs.abort_all();
        return Err(format!("{reason}; cannot terminate owned tree: {error}"));
    }
    let cleanup = async {
        owner.child.wait().await.map_err(|e| e.to_string())?;
        owner.cleaned = true;
        Ok::<_, String>(drain(&mut jobs).await)
    };
    let pipes = match tokio::time::timeout(Duration::from_millis(1500), cleanup).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            jobs.abort_all();
            return Err(format!("{reason}; process cleanup failed: {error}"));
        }
        Err(_) => {
            jobs.abort_all();
            return Err(format!("{reason}; process cleanup exceeded1500ms"));
        }
    };
    if stop.flag.load(Ordering::Acquire) {
        return Err("Worker cancelled before result acceptance".into());
    }
    match outcome {
        Outcome::Stopped(reason) => Err(reason),
        Outcome::Parent(Err(error)) => Err(format!("Worker exit wait failed: {error}")),
        Outcome::Parent(Ok(status)) if !status.success() => {
            let diagnostic = match pipes {
                Ok((_, error)) => String::from_utf8_lossy(&error).into_owned(),
                Err(error) => format!("IO capture failed: {error}"),
            };
            Err(format!("Worker failed ({status}): {diagnostic}"))
        }
        Outcome::Parent(Ok(_)) => pipes.and_then(|(output, error)| {
            if bounds.reject_stderr && !error.is_empty() {
                Err(format!(
                    "Decoder reported errors: {}",
                    String::from_utf8_lossy(&error)
                ))
            } else {
                Ok(output)
            }
        }),
    }
}
#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
