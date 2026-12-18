//! Explicit one-window native separation using selected assets. No source-file writes.
use crate::{Result, decoder::Tool, job, process, stem_window};
use amp_structure::section_bundle;
use std::sync::atomic::Ordering;
use tokio::process::Command;
const MODEL: &str = "98228931494151762a1c4ab1ec7899a894b1f81fd4a509921a9d2f9bacc50845";
/// Hold for the complete section job, including decode, separation and classification.
/// A mutable borrow serializes stages; the shared permit excludes concurrent beat jobs.
pub struct Admission {
    _permit: job::Permit,
}
impl Admission {
    pub fn acquire() -> Result<Self> {
        Ok(Self {
            _permit: job::Permit::sections()?,
        })
    }
}
pub struct Separator {
    worker: Tool,
    model: Tool,
}
impl Separator {
    pub fn selected(worker: Tool, model: Tool) -> Result<Self> {
        if model.sha256 != MODEL {
            return Err("Detailed section analysis requires the pinned SCNet model".into());
        }
        worker.verify()?;
        model.verify()?;
        Ok(Self { worker, model })
    }
    fn command(&self, bundle: &section_bundle::Bundle) -> Command {
        let mut command = Command::new(self.worker.path());
        // Restrict allocator fragmentation in the short-lived CPU separation worker.
        // Keep the existing process and independent inference limits intact.
        #[cfg(target_os = "linux")]
        command
            .env("MALLOC_ARENA_MAX", "2")
            .env("MALLOC_TRIM_THRESHOLD_", "131072");
        command
            .arg("--model")
            .arg(self.model.path())
            .args([
                "--provider",
                "cpu",
                "--requests",
                "1",
                "--memory-mib",
                "3072",
            ])
            .env("ORT_DYLIB_PATH", bundle.worker().runtime());
        command
    }
    pub async fn separate(
        &self,
        bundle: &section_bundle::Bundle,
        request: &stem_window::Request,
        _admission: &mut Admission,
        stop: &mut process::Stop,
    ) -> Result<stem_window::Separated> {
        if stop.flag.load(Ordering::Acquire) {
            return Err("Section separation cancelled before verification".into());
        }
        self.worker.verify()?;
        self.model.verify()?;
        bundle
            .worker()
            .verify_runtime()
            .map_err(|e| e.to_string())?;
        let response =
            process::run_stem_chunk(self.command(bundle), request.encoded(), stop).await?;
        self.worker.verify()?;
        self.model.verify()?;
        bundle
            .worker()
            .verify_runtime()
            .map_err(|e| e.to_string())?;
        if stop.flag.load(Ordering::Acquire) {
            return Err("Section separation cancelled before acceptance".into());
        }
        request.decode(&response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_unrelated_model_is_rejected_without_executing_it() {
        let root = tempfile::tempdir().unwrap();
        let worker = root.path().join("worker");
        let model = root.path().join("model");
        std::fs::write(&worker, b"not executable").unwrap();
        std::fs::write(&model, b"not SCNet").unwrap();
        let worker = Tool::selected(worker, crate::hash(b"not executable")).unwrap();
        let model = Tool::selected(model, crate::hash(b"not SCNet")).unwrap();
        assert!(Separator::selected(worker, model).is_err());
    }
}
