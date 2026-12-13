//! Event-driven global preparation. A scan is admitted only by startup/explicit
//! enable/actual filesystem change; queue wakes never imply another full scan.
use serde::Serialize;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Default, Serialize)]
pub struct Progress {
    pub enabled: bool,
    pub scanning: bool,
    pub paused_for_radio: bool,
    pub total: usize,
    pub completed: usize,
    pub reused_or_claimed: usize,
    pub failed: usize,
    pub knowledge_inserted: usize,
    pub knowledge_error: Option<String>,
    pub workers: usize,
    pub error: Option<String>,
    pub refresh_mode: String,
    pub configured_interval_unsupported: bool,
}
#[derive(Default)]
struct Signals {
    pending: bool,
    scan: bool,
    retry: bool,
}
pub struct Worker {
    pub enabled: AtomicBool,
    pub pause_for_radio: AtomicBool,
    started: AtomicBool,
    stopped: AtomicBool,
    progress: crate::status_events::Tracked<Progress>,
    host: Arc<Mutex<std::sync::Weak<crate::Cast>>>,
    signals: Mutex<Signals>,
    changed: Condvar,
}
impl Worker {
    pub(crate) fn attach_events(&self, hub: &Arc<crate::status_events::Hub>) {
        self.progress.attach(hub);
    }

    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            enabled: AtomicBool::new(false),
            pause_for_radio: AtomicBool::new(true),
            started: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            progress: crate::status_events::Tracked::detached(
                Progress {
                    refresh_mode: "events".into(),
                    ..Progress::default()
                },
                crate::status_events::Topic::Status,
            ),
            host: Default::default(),
            signals: Default::default(),
            changed: Condvar::new(),
        })
    }
    /// Called only by an actual enqueue, radio-stop, peer-task/addon event or user
    /// action. scan=true is reserved for explicit refresh/enable or a real file edit.
    pub fn wake(&self, scan: bool, retry_failed: bool) {
        let mut signal = self.signals.lock().unwrap();
        signal.pending = true;
        signal.scan |= scan;
        signal.retry |= retry_failed;
        self.changed.notify_one();
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wake(false, false);
    }
    pub fn snapshot(&self) -> Progress {
        let mut p = self.progress.lock().unwrap().clone();
        p.enabled = self.enabled.load(Ordering::Relaxed);
        p
    }
    pub(crate) fn follow(&self, cast: &Arc<crate::Cast>) {
        *self.host.lock().unwrap() = Arc::downgrade(cast);
        self.wake(false, false);
    }
    fn wait(&self) -> Option<(bool, bool)> {
        let mut signal = self.signals.lock().unwrap();
        while !signal.pending && !self.stopped.load(Ordering::Acquire) {
            signal = self.changed.wait(signal).unwrap();
        }
        if self.stopped.load(Ordering::Acquire) {
            return None;
        }
        signal.pending = false;
        // Preserve scan/retry requests while paused. Resume will explicitly wake.
        if !self.enabled.load(Ordering::Relaxed) {
            return Some((false, false));
        }
        let result = (signal.scan, signal.retry);
        signal.scan = false;
        signal.retry = false;
        Some(result)
    }
    pub fn start(
        self: &Arc<Self>,
        cast: &Arc<crate::Cast>,
        workers: usize,
        interval: u64,
        pause_for_radio: bool,
    ) {
        self.follow(cast);
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        self.pause_for_radio
            .store(pause_for_radio, Ordering::Relaxed);
        self.progress
            .lock()
            .unwrap()
            .configured_interval_unsupported = interval != 0;
        self.wake(true, false); // One initial scan only if explicitly enabled.
        let state = self.clone();
        std::thread::spawn(move || {
            let mut queue: Option<amp_core::analysis_queue::Queue> = None;
            while let Some((scan, retry)) = state.wait() {
                if !state.enabled.load(Ordering::Relaxed) {
                    continue;
                }
                let Some(host) = state.host.lock().unwrap().upgrade() else {
                    return;
                };
                if let Err(error) = crate::playlist_sync::verify_library(&host) {
                    state.progress.lock().unwrap().error = Some(error);
                    continue;
                }
                let radio_busy = {
                    let _operation = host.operation.blocking_lock();
                    state.pause_for_radio.load(Ordering::Relaxed)
                        && host.station.blocking_lock().running
                };
                if radio_busy {
                    let mut pending = state.signals.lock().unwrap();
                    pending.scan |= scan;
                    pending.retry |= retry;
                    state.progress.lock().unwrap().paused_for_radio = true;
                    continue;
                }
                if queue.is_none() {
                    match amp_core::analysis_queue::Queue::for_library(&host.root, "cast") {
                        Ok(q) => {
                            match q.seed_known(&host.tracks) {
                                Ok(added) if added > 0 => host.library_events.publish("tasks"),
                                Ok(_) => (),
                                Err(error) => state.progress.lock().unwrap().error = Some(error),
                            }
                            queue = Some(q);
                        }
                        Err(error) => {
                            state.progress.lock().unwrap().error = Some(error);
                            continue;
                        }
                    }
                }
                let queue = queue.as_ref().unwrap();
                if retry {
                    let _ = queue.retry_failed();
                }
                if scan {
                    state.progress.lock().unwrap().scanning = true;
                    let result = amp_core::scan_job_inputs(&host.root)
                        .map_err(|e| e.to_string())
                        .and_then(|library| queue.enqueue_discovered_tracks(&library.tracks));
                    let mut progress = state.progress.lock().unwrap();
                    progress.scanning = false;
                    match result {
                        Ok(added) if added > 0 => host.library_events.publish("tasks"),
                        Ok(_) => (),
                        Err(error) => progress.error = Some(error),
                    }
                }
                state.process(&host, queue, workers, &|root, path, force| {
                    amp_core::library_engine::analyze_job(root, path, force)
                });
            }
        });
    }
    fn process<F>(
        &self,
        host: &crate::Cast,
        queue: &amp_core::analysis_queue::Queue,
        workers: usize,
        analyze: &F,
    ) where
        F: Fn(
                &std::path::Path,
                &std::path::Path,
                bool,
            ) -> Result<amp_core::coordination::AnalysisResult, String>
            + Sync,
    {
        let count = amp_core::batch::workers(workers, 32).max(1);
        let slots = vec![(); count];
        amp_core::batch::for_each(&slots, count, |_| {
            loop {
                let busy = {
                    let _operation = host.operation.blocking_lock();
                    self.pause_for_radio.load(Ordering::Relaxed)
                        && host.station.blocking_lock().running
                };
                self.progress.lock().unwrap().paused_for_radio = busy;
                if self.stopped.load(Ordering::Acquire)
                    || !self.enabled.load(Ordering::Relaxed)
                    || busy
                {
                    break;
                }
                if let Err(error) = crate::playlist_sync::verify_library(host) {
                    self.progress.lock().unwrap().error = Some(error);
                    break;
                }
                let job = match queue.next() {
                    Ok(Some(job)) => job,
                    Ok(None) => break,
                    Err(error) => {
                        self.progress.lock().unwrap().error = Some(error);
                        break;
                    }
                };
                let heartbeat = queue.keep_alive(&job);
                let outcome = analyze(&host.root, &job.path, job.force);
                drop(heartbeat);
                let busy = matches!(
                    &outcome,
                    Ok(amp_core::coordination::AnalysisResult::Skipped(
                        amp_core::coordination::Skip::Busy
                    ))
                ) || outcome
                    .as_ref()
                    .is_err_and(|error| amp_core::analysis_queue::Queue::temporary_failure(error));
                let result = if busy {
                    queue.release_pending(&job)
                } else {
                    queue.finish(&job, outcome.as_ref().map(|_| ()).map_err(String::as_str))
                };
                if let Ok(amp_core::coordination::AnalysisResult::Prepared(prep)) = &outcome {
                    match crate::knowledge::index_preparation(host, prep) {
                        Ok(inserted) => {
                            self.progress.lock().unwrap().knowledge_inserted += inserted
                        }
                        Err(error) => self.progress.lock().unwrap().knowledge_error = Some(error),
                    }
                    if job.path.starts_with("AMP Imports") {
                        let _ = crate::ingestion::publish_preparation_generation(&host.root);
                    }
                    host.library_events.publish("preparation");
                }
                {
                    let mut p = self.progress.lock().unwrap();
                    p.workers = count;
                    match outcome {
                        Ok(amp_core::coordination::AnalysisResult::Prepared(_)) => p.completed += 1,
                        Ok(_) => p.reused_or_claimed += 1,
                        Err(error) => {
                            p.failed += 1;
                            p.error = Some(error);
                        }
                    }
                    if let Err(error) = result {
                        p.error = Some(error);
                    }
                    if let Ok(stats) = queue.stats() {
                        p.total = stats.total;
                    }
                }
                host.library_events.publish("analysis");
                if busy {
                    break;
                } // A real dependency/peer event can wake this claim.
            }
            true
        });
    }
}

pub(super) fn watch(host: &Arc<crate::catalog::Catalog>) -> tokio::task::JoinHandle<()> {
    let weak = Arc::downgrade(host);
    let mut changes = host.events.subscribe();
    tokio::spawn(async move {
        let mut previous = changes.borrow_and_update().changes.clone();
        while changes.changed().await.is_ok() {
            let latest = changes.borrow_and_update().changes.clone();
            let Some(host) = weak.upgrade() else { return };
            let cast = host.current();
            if latest.catalog != previous.catalog {
                cast.analysis.wake(true, false);
            } else if latest.tasks != previous.tasks
                || latest.preparation != previous.preparation
                || latest.library != previous.library
            {
                cast.analysis.wake(false, false);
            }
            if latest.preparation != previous.preparation || latest.library != previous.library {
                cast.ingest_analysis.wake(false);
            }
            previous = latest;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_wakes_preserve_explicit_scan_without_consuming_work() {
        let worker = Worker::new();
        worker.wake(true, true);
        assert_eq!(worker.wait(), Some((false, false)));
        assert!(worker.signals.lock().unwrap().scan);
        worker.enabled.store(true, Ordering::Relaxed);
        worker.wake(false, false);
        assert_eq!(worker.wait(), Some((true, true)));
        assert!(!worker.signals.lock().unwrap().pending);
        worker.stop();
        assert_eq!(worker.wait(), None);
    }
    #[test]
    fn paused_global_queue_has_no_claim_and_busy_yields_without_spin() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("song.wav"), b"fixture").unwrap();
        let host = crate::Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let queue =
            amp_core::analysis_queue::Queue::open(&root.path().join("jobs.ampdb"), root.path())
                .unwrap();
        queue.enqueue([("song.wav".into(), false)]).unwrap();
        host.analysis.enabled.store(true, Ordering::Relaxed);
        host.station.blocking_lock().running = true;
        host.analysis.process(&host, &queue, 1, &|_, _, _| {
            panic!("radio must pause queue")
        });
        assert_eq!(
            queue
                .job_state(std::path::Path::new("song.wav"))
                .unwrap()
                .as_deref(),
            Some("pending")
        );
        host.station.blocking_lock().running = false;
        let calls = std::sync::atomic::AtomicUsize::new(0);
        host.analysis.process(&host, &queue, 1, &|_, _, _| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(amp_core::coordination::AnalysisResult::Skipped(
                amp_core::coordination::Skip::Busy,
            ))
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(
            queue
                .job_state(std::path::Path::new("song.wav"))
                .unwrap()
                .as_deref(),
            Some("pending")
        );
    }
}
