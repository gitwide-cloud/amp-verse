//! Bounded event-driven persistence; no disk reads or writes on a handoff caller.
use super::{End, Journal, Reason, Transition};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum ExportFormat {
    Json,
    Csv,
}
#[derive(Clone, Default)]
pub struct View {
    pub ready: bool,
    pub last_id: Option<String>,
    pub outgoing: String,
    pub incoming: String,
    pub flagged: bool,
    pub count: usize,
    pub flagged_count: usize,
    pub error: Option<String>,
    pub exported: Option<PathBuf>,
}
type Notifier = Mutex<Option<Arc<dyn Fn() + Send + Sync>>>;
type Wake = Arc<Notifier>;
enum Event {
    End {
        id: String,
        end: End,
    },
    DismissErrors,
    FlagLast {
        reason: Option<Reason>,
        timestamp_ms: u64,
    },
    Record(Box<Transition>),
    Flag {
        id: String,
        reason: Option<Reason>,
        timestamp_ms: u64,
    },
    Export {
        path: PathBuf,
        format: ExportFormat,
    },
    Flush(mpsc::SyncSender<Result<(), String>>),
    Bytes {
        format: ExportFormat,
        done: mpsc::SyncSender<Result<Vec<u8>, String>>,
    },
}
pub struct Store {
    sender: mpsc::SyncSender<Event>,
    view: Arc<Mutex<View>>,
    wake: Wake,
}
impl Store {
    pub fn at(mut path: PathBuf) -> Self {
        let (sender, receiver) = mpsc::sync_channel(128);
        let view = Arc::new(Mutex::new(View::default()));
        let wake: Wake = Arc::default();
        let state = view.clone();
        let notify = wake.clone();
        let worker = std::thread::Builder::new()
            .name("transition-reports".into())
            .spawn(move || {
                let owner = (|| {
                    crate::coordination::directory(
                        path.parent().ok_or("Missing transition report folder")?,
                    )?;
                    path=location(&path)?;
                    crate::coordination::Lock::acquire(&path)
                })();
                let loaded=match &owner {Ok(_)=>read(&path),Err(error)=>Err(error.clone())};
                let (mut journal, read_error) = match loaded {
                    Ok(journal) => (journal, None),
                    Err(error) => (Journal::default(), Some(error)),
                };
                let mut error = read_error.clone();
                let mut operation_errors = std::collections::VecDeque::new();
                let mut write_error = None;
                let mut exported = None;
                let mut dirty=false;
                publish(&state, &notify, &journal, &error, &exported);
                while let Ok(first) = receiver.recv() {
                    let mut flushes = Vec::new();
                    let mut accept = |event| {
                        if let Event::Flush(done) = event {
                            flushes.push(done);
                            return;
                        }
                        if let Event::Bytes { format, done } = event {
                            let result = match &read_error {
                                Some(error) => Err(error.clone()),
                                None => export_bytes(&journal, format),
                            };
                            let _ = done.try_send(result);
                            return;
                        }
                        if matches!(event,Event::DismissErrors){operation_errors.clear();return;}
                        if read_error.is_some() {
                            return;
                        }
                        let result = match event {
                            Event::End{id,end}=>journal.end(&id,end).map(|()|dirty=true),
                            Event::FlagLast{reason,timestamp_ms}=>{
                                let last=journal.records.back().map(|record|record.id.clone()).ok_or("No completed mix has been recorded yet".to_string());
                                last.and_then(|id|journal.flag(&id,reason,timestamp_ms)).map(|()|dirty=true)
                            }
                            Event::Record(record) => {
                                journal.record(*record).map(|()| dirty = true)
                            }
                            Event::Flag {
                                id,
                                reason,
                                timestamp_ms,
                            } => journal.flag(&id, reason, timestamp_ms).map(|()| {
                                dirty = true;
                            }),
                            Event::Export { path: destination, format } => {
                                let bytes = export_bytes(&journal, format);
                                (|| {
                                    let lock=PathBuf::from(format!("{}.lock",path.display()));
                                    if same_location(&path,&destination)? || same_location(&lock,&destination)? {return Err("Choose an export file separate from transition history and its ownership lock".into());}
                                    bytes.and_then(|bytes|write_export(&destination,&bytes)).map(|()|exported=Some(destination))
                                })()
                            }
                            Event::Flush(_) | Event::Bytes { .. } | Event::DismissErrors => Ok(()),
                        };
                        if let Err(failure) = result {
                            operation_errors.push_back(failure);
                            while operation_errors.len()>16{operation_errors.pop_front();}
                        }
                    };
                    accept(first);
                    for _ in 1..16 {
                        if let Ok(event)=receiver.try_recv(){accept(event);}else{break;}
                    }
                    if dirty {
                        write_error = serde_json::to_vec(&journal)
                            .map_err(|e| e.to_string())
                            .and_then(|bytes| write_export(&path, &bytes))
                            .err();
                        dirty=write_error.is_some();
                    }
                    error = read_error
                        .clone()
                        .or(write_error.clone())
                        .or(operation_errors.back().cloned());
                    publish(&state, &notify, &journal, &error, &exported);
                    for done in flushes {
                        let _ = done.send(error.clone().map_or(Ok(()), Err));
                    }
                }
            });
        if let Err(error) = worker
            && let Ok(mut state) = view.lock()
        {
            state.error = Some(format!("Transition report worker could not start: {error}"));
        }
        Self { sender, view, wake }
    }
    pub fn set_wake(&self, wake: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
        let callback: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        *self
            .wake
            .lock()
            .map_err(|_| "Transition notifications unavailable")? = Some(callback.clone());
        callback();
        Ok(())
    }
    pub fn dismiss_errors(&self) -> Result<(), String> {
        self.send(Event::DismissErrors)
    }
    pub fn flag_last(&self, reason: Option<Reason>, timestamp_ms: u64) -> Result<(), String> {
        self.send(Event::FlagLast {
            reason,
            timestamp_ms,
        })
    }
    pub fn end(&self, id: String, end: End) -> Result<(), String> {
        self.send(Event::End { id, end })
    }
    pub fn view(&self) -> Result<View, String> {
        self.view
            .lock()
            .map(|v| v.clone())
            .map_err(|_| "Transition report status unavailable".into())
    }
    fn send(&self, event: Event) -> Result<(), String> {
        self.sender
            .try_send(event)
            .map_err(|_| "Transition report queue is busy or closed".into())
    }
    pub fn record(&self, report: Transition) -> Result<(), String> {
        report.validate()?;
        self.send(Event::Record(Box::new(report)))
    }
    pub fn flag(
        &self,
        id: String,
        reason: Option<Reason>,
        timestamp_ms: u64,
    ) -> Result<(), String> {
        self.send(Event::Flag {
            id,
            reason,
            timestamp_ms,
        })
    }
    pub fn export(&self, path: PathBuf, format: ExportFormat) -> Result<(), String> {
        self.send(Event::Export { path, format })
    }
    /// Blocking request for an explicit download. Never call from an audio/UI thread.
    pub fn flagged_bytes(&self, format: ExportFormat) -> Result<Vec<u8>, String> {
        let (done, reply) = mpsc::sync_channel(1);
        self.send(Event::Bytes { format, done })?;
        reply
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "Transition report export did not finish".to_string())?
    }
    pub fn flush(&self) -> Result<(), String> {
        let (done, reply) = mpsc::sync_channel(1);
        self.send(Event::Flush(done))?;
        reply
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "Transition report save did not finish")?
    }
}
fn export_bytes(journal: &Journal, format: ExportFormat) -> Result<Vec<u8>, String> {
    match format {
        ExportFormat::Json => journal.flagged_json(),
        ExportFormat::Csv => journal.flagged_csv().map(String::into_bytes),
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
fn read(path: &Path) -> Result<Journal, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Journal::default()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Transition history exceeds its size limit; original file retained".into());
    }
    let journal: Journal = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Transition history retained without replacement: {e}"))?;
    journal.validate()?;
    Ok(journal)
}
fn publish(
    view: &Mutex<View>,
    wake: &Notifier,
    journal: &Journal,
    error: &Option<String>,
    exported: &Option<PathBuf>,
) {
    if let Ok(mut view) = view.lock() {
        let last = journal.records.back();
        *view = View {
            ready: true,
            last_id: last.map(|r| r.id.clone()),
            outgoing: last.map(|r| r.outgoing.title.clone()).unwrap_or_default(),
            incoming: last.map(|r| r.incoming.title.clone()).unwrap_or_default(),
            flagged: last.is_some_and(|r| r.flag.is_some()),
            count: journal.records.len(),
            flagged_count: journal.records.iter().filter(|r| r.flag.is_some()).count(),
            error: error.clone(),
            exported: exported.clone(),
        };
    }
    let callback = wake.lock().ok().and_then(|wake| wake.clone());
    if let Some(callback) = callback {
        callback();
    }
}
fn write_export(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Choose an export folder")?;
    match std::fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() || m.file_type().is_symlink() => {
            return Err("Export must be a regular file".into());
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => {}
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    std::fs::File::open(parent)
        .and_then(|file| file.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn same_location(a: &Path, b: &Path) -> Result<bool, String> {
    let a = location(a)?;
    let b = location(b)?;
    #[cfg(windows)]
    return Ok(a
        .to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy()));
    #[cfg(not(windows))]
    Ok(a == b)
}
fn location(path: &Path) -> Result<PathBuf, String> {
    match std::fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            std::fs::canonicalize(parent)
                .map(|p| p.join(path.file_name().unwrap_or_default()))
                .map_err(|e| e.to_string())
        }
        Err(error) => Err(error.to_string()),
    }
}
