//! One event-driven worker for explicitly ingested originals. Never seeds or drains
//! the global analysis queue, and never changes its enabled/scanner settings.
use super::*;
use amp_core::analysis_queue::Queue;
use std::sync::{
    Mutex as StdMutex,
    atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Default, Serialize)]
pub(super) struct Progress {
    pub pending: usize,
    pub completed: usize,
    pub failed: usize,
    pub paused_for_radio: bool,
    pub manually_paused: bool,
    #[serde(skip)]
    pub error: Option<String>,
}
pub(super) struct Worker {
    started: AtomicBool,
    stopped: AtomicBool,
    retry: AtomicBool,
    wake: tokio::sync::Notify,
    queue: StdMutex<Option<(String, Queue)>>,
    namespace: &'static str,
    paused: AtomicBool,
    progress: crate::status_events::Tracked<Progress>,
}
impl Worker {
    pub(crate) fn attach_events(&self, hub: &Arc<crate::status_events::Hub>) {
        self.progress.attach(hub);
    }

    pub fn new() -> Arc<Self> {
        Self::with_namespace("cast-ingest")
    }
    pub fn refresh() -> Arc<Self> {
        Self::with_namespace("cast-refresh")
    }
    fn with_namespace(namespace: &'static str) -> Arc<Self> {
        Arc::new(Self {
            namespace,
            paused: AtomicBool::new(false),
            started: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            retry: AtomicBool::new(false),
            wake: tokio::sync::Notify::new(),
            queue: StdMutex::new(None),
            progress: crate::status_events::Tracked::detached(
                Progress::default(),
                crate::status_events::Topic::Status,
            ),
        })
    }
    pub fn snapshot(&self) -> Progress {
        let mut progress = self.progress.lock().unwrap().clone();
        progress.manually_paused = self.paused.load(Ordering::Acquire);
        progress
    }
    pub fn wake(&self, retry_failed: bool) {
        if retry_failed {
            self.retry.store(true, Ordering::Release);
        }
        self.wake.notify_one();
    }
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wake(false);
    }
    fn queue_key(cast: &Cast) -> Result<String, String> {
        Ok(format!(
            "{}:{}:{}",
            cast.root.display(),
            cast.library_id.as_deref().ok_or("Library not ready")?,
            cast.server_id
        ))
    }
    fn queue(&self, cast: &Cast) -> Result<Queue, String> {
        let library = cast.library_id.as_deref().ok_or("Library not ready")?;
        let key = Self::queue_key(cast)?;
        let mut queue = self
            .queue
            .lock()
            .map_err(|_| "Analysis queue unavailable")?;
        if queue.as_ref().is_none_or(|(saved, _)| saved != &key) {
            *queue = Some((
                key,
                Queue::isolated_for_library(
                    &cast.root,
                    &format!("{}:{}", self.namespace, cast.server_id),
                    library,
                )?,
            ));
        }
        Ok(queue.as_ref().unwrap().1.clone())
    }
    pub fn enqueue_refresh(&self, cast: &Cast, paths: &[PathBuf]) -> Result<usize, String> {
        playlist_sync::verify_library(cast)?;
        let queue = self.queue(cast)?;
        let count = queue.replace_refresh_scope(paths)?;
        self.paused.store(false, Ordering::Release);
        self.update(&queue, None);
        self.wake(false);
        Ok(count)
    }
    pub fn pause(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        self.wake(false);
    }
    pub fn enqueue(&self, cast: &Cast, path: PathBuf) -> Result<String, String> {
        playlist_sync::verify_library(cast)?;
        let queue = self.queue(cast)?;
        queue.enqueue([(path.clone(), false)])?;
        self.update(&queue, None);
        let state = queue.job_state(&path)?.unwrap_or_else(|| "pending".into());
        self.wake(false);
        Ok(state)
    }
    fn update(&self, queue: &Queue, error: Option<String>) {
        let mut state = self.progress.lock().unwrap();
        if let Ok(stats) = queue.stats() {
            state.pending = stats.pending;
            state.completed = stats.done;
            state.failed = stats.failed;
        }
        if error.is_some() {
            state.error = error;
        }
    }
    pub fn start(self: &Arc<Self>, host: &Arc<catalog::Catalog>) {
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
        let weak = Arc::downgrade(host);
        let worker = self.clone();
        self.wake(true); // Resume only this durable ingest queue once on server startup.
        tokio::spawn(async move {
            loop {
                worker.wake.notified().await;
                if worker.stopped.load(Ordering::Acquire) {
                    return;
                }
                let Some(host) = weak.upgrade() else { return };
                let cast = host.current();
                drop(host);
                let run = worker.clone();
                if let Err(error) = tokio::task::spawn_blocking(move || run.drain(&cast)).await {
                    worker.progress.lock().unwrap().error = Some(error.to_string());
                }
            }
        });
    }
    fn drain(&self, cast: &Cast) {
        self.drain_with(cast, |root, path, force| {
            amp_core::library_engine::analyze_job(root, path, force)
        });
    }
    fn drain_with(
        &self,
        cast: &Cast,
        mut process: impl FnMut(
            &std::path::Path,
            &std::path::Path,
            bool,
        ) -> Result<amp_core::coordination::AnalysisResult, String>,
    ) {
        let result = (|| -> Result<(), String> {
            playlist_sync::verify_library(cast)?;
            let queue = self.queue(cast)?;
            if self.retry.swap(false, Ordering::AcqRel) {
                queue.retry_failed()?;
            }
            loop {
                if self.stopped.load(Ordering::Acquire) || self.paused.load(Ordering::Acquire) {
                    break;
                }
                let paused = {
                    // Source replacement may briefly stop the old station under its
                    // operation lock. Observe the committed state after that change.
                    let _operation = cast.operation.blocking_lock();
                    cast.analysis.pause_for_radio.load(Ordering::Relaxed)
                        && cast.station.blocking_lock().running
                };
                self.progress.lock().unwrap().paused_for_radio = paused;
                if paused {
                    break;
                }
                playlist_sync::verify_library(cast)?;
                let Some(job) = queue.next()? else { break };
                let heartbeat = queue.keep_alive(&job);
                let outcome = process(&cast.root, &job.path, job.force);
                drop(heartbeat);
                match &outcome {
                    Ok(amp_core::coordination::AnalysisResult::Skipped(
                        amp_core::coordination::Skip::Busy,
                    )) => {
                        queue.release_pending(&job)?;
                        self.update(&queue, None);
                        break; // Actual peer/dependency event resumes; no timed probing.
                    }
                    Ok(amp_core::coordination::AnalysisResult::Prepared(prep)) => {
                        queue.finish(&job, Ok(()))?;
                        if let Err(error) = knowledge::index_preparation(cast, prep) {
                            self.progress.lock().unwrap().error = Some(error);
                        }
                        ingestion::publish_preparation_generation(&cast.root)?;
                        cast.library_events.publish("preparation");
                    }
                    Ok(_) => {
                        queue.finish(&job, Ok(()))?;
                    }
                    Err(error) if Queue::temporary_failure(error) => {
                        queue.release_pending(&job)?;
                        self.update(&queue, None);
                        break;
                    }
                    Err(error) => {
                        queue.finish(&job, Err(error))?;
                        self.progress.lock().unwrap().error = Some(error.clone());
                    }
                }
                self.update(&queue, None);
                cast.library_events.publish("analysis");
            }
            self.update(&queue, None);
            Ok(())
        })();
        if let Err(error) = result {
            self.progress.lock().unwrap().error = Some(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Arc<Cast>, Queue, Queue) {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("import.wav"), b"fixture audio").unwrap();
        std::fs::write(root.path().join("unrelated.wav"), b"unrelated audio").unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let ingest = Queue::open(&root.path().join("ingest.ampdb"), root.path()).unwrap();
        let global = Queue::open(&root.path().join("global.ampdb"), root.path()).unwrap();
        ingest.enqueue([("import.wav".into(), false)]).unwrap();
        global.enqueue([("unrelated.wav".into(), false)]).unwrap();
        *cast.ingest_analysis.queue.lock().unwrap() =
            Some((Worker::queue_key(&cast).unwrap(), ingest.clone()));
        (root, cast, ingest, global)
    }
    #[test]
    fn explicit_ingest_runs_while_global_disabled_without_claiming_global_jobs() {
        let (_root, cast, ingest, global) = fixture();
        assert!(!cast.analysis.enabled.load(Ordering::Relaxed));
        let mut paths = vec![];
        cast.ingest_analysis.drain_with(&cast, |_, path, _| {
            paths.push(path.to_owned());
            Err("Explicit engine unavailable".into())
        });
        assert_eq!(paths, [PathBuf::from("import.wav")]);
        assert_eq!(
            ingest
                .job_state(std::path::Path::new("import.wav"))
                .unwrap()
                .as_deref(),
            Some("failed")
        );
        assert_eq!(
            global
                .job_state(std::path::Path::new("unrelated.wav"))
                .unwrap()
                .as_deref(),
            Some("pending")
        );
        assert!(!cast.analysis.enabled.load(Ordering::Relaxed));
        assert_eq!(cast.ingest_analysis.snapshot().failed, 1);
        assert_eq!(cast.ingest_analysis.snapshot().pending, 0);
    }
    #[test]
    fn radio_pause_does_not_consume_ingest_and_actual_wake_can_resume_it() {
        let (_root, cast, ingest, global) = fixture();
        cast.station.blocking_lock().running = true;
        cast.ingest_analysis
            .drain_with(&cast, |_, _, _| panic!("analysis must pause for radio"));
        assert_eq!(
            ingest
                .job_state(std::path::Path::new("import.wav"))
                .unwrap()
                .as_deref(),
            Some("pending")
        );
        assert!(cast.ingest_analysis.snapshot().paused_for_radio);
        cast.station.blocking_lock().running = false;
        let mut count = 0;
        cast.ingest_analysis.drain_with(&cast, |_, _, _| {
            count += 1;
            Err("fixture failure".into())
        });
        assert_eq!(count, 1);
        assert!(!cast.ingest_analysis.snapshot().paused_for_radio);
        assert_eq!(global.stats().unwrap().pending, 1);
    }
    #[test]
    fn busy_claim_stays_pending_without_spin_and_retry_is_explicit() {
        let (_root, cast, ingest, _) = fixture();
        let mut count = 0;
        cast.ingest_analysis.drain_with(&cast, |_, _, _| {
            count += 1;
            Ok(amp_core::coordination::AnalysisResult::Skipped(
                amp_core::coordination::Skip::Busy,
            ))
        });
        assert_eq!(count, 1);
        assert_eq!(
            ingest
                .job_state(std::path::Path::new("import.wav"))
                .unwrap()
                .as_deref(),
            Some("pending")
        );
        cast.ingest_analysis
            .drain_with(&cast, |_, _, _| Err("Addon not installed".into()));
        assert_eq!(
            ingest
                .job_state(std::path::Path::new("import.wav"))
                .unwrap()
                .as_deref(),
            Some("failed")
        );
        cast.ingest_analysis.drain_with(&cast, |_, _, _| {
            panic!("failed jobs await actual availability event")
        });
        cast.ingest_analysis.wake(true);
        let mut retried = false;
        cast.ingest_analysis.drain_with(&cast, |_, _, _| {
            retried = true;
            Err("fixture".into())
        });
        assert!(retried);
    }
    #[test]
    fn replaced_root_retains_all_pending_work_without_running_it() {
        let (root, cast, ingest, global) = fixture();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"replacement"}"#,
        )
        .unwrap();
        cast.ingest_analysis.drain_with(&cast, |_, _, _| {
            panic!("replacement library must not analyze")
        });
        assert!(cast.ingest_analysis.snapshot().error.is_some());
        assert_eq!(ingest.stats().unwrap().pending, 1);
        assert_eq!(global.stats().unwrap().pending, 1);
    }
    #[test]
    fn explicit_refresh_is_scoped_and_keeps_the_global_scanner_disabled() {
        let (root, cast, ingest, global) = fixture();
        let refresh = Queue::open(&root.path().join("refresh.ampdb"), root.path()).unwrap();
        *cast.refresh_analysis.queue.lock().unwrap() =
            Some((Worker::queue_key(&cast).unwrap(), refresh.clone()));
        assert_eq!(
            cast.refresh_analysis
                .enqueue_refresh(&cast, &["import.wav".into()])
                .unwrap(),
            1
        );
        cast.refresh_analysis.pause(true);
        cast.refresh_analysis
            .drain_with(&cast, |_, _, _| panic!("paused refresh must wait"));
        assert!(cast.refresh_analysis.snapshot().manually_paused);
        cast.refresh_analysis.pause(false);
        let mut called = 0;
        cast.refresh_analysis.drain_with(&cast, |_, path, force| {
            assert_eq!(path, std::path::Path::new("import.wav"));
            assert!(force);
            called += 1;
            Err("fixture engine unavailable".into())
        });
        assert_eq!(called, 1);
        assert_eq!(global.stats().unwrap().pending, 1);
        assert_eq!(ingest.stats().unwrap().pending, 1);
        assert!(!cast.analysis.enabled.load(Ordering::Relaxed));
        assert_eq!(
            std::fs::read(root.path().join("import.wav")).unwrap(),
            b"fixture audio"
        );
    }
}
