//! One explicit complete source job. Only returns a proposal candidate; never saves it.
use crate::{
    Result,
    decoder::Decoder,
    hash,
    job::Job,
    process, read, section_decode, section_inference, section_stems,
    separator::{Admission, Separator},
};
use amp_core::functional_sections::Section;
use amp_structure::section_bundle;
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::Ordering};

pub struct Candidate {
    proposal: Value,
}
impl Candidate {
    /// Unreviewed suggestions only. The caller must use the guarded revision/lease API.
    pub fn proposal(&self) -> &Value {
        &self.proposal
    }
}
fn check(stop: &process::Stop) -> Result<()> {
    if stop.flag.load(Ordering::Acquire) {
        return Err("Section suggestion cancelled".into());
    }
    Ok(())
}
fn verify_source(job: &Job, stop: &process::Stop) -> Result<()> {
    check(stop)?;
    if hash(&read(&job.source, 64 * 1024 * 1024)?) != job.source_sha256 {
        return Err("Music changed during detailed analysis; suggestion discarded".into());
    }
    check(stop)
}
pub async fn analyze(
    bundle: &section_bundle::Bundle,
    decoder: &Decoder,
    separator: &Separator,
    job: &Job,
    scratch: &Path,
    downbeats: &[f64],
    stop: &mut process::Stop,
) -> Result<Candidate> {
    check(stop)?;
    let identity = section_inference::Identity {
        job_id: job.job_id.clone(),
        source_sha256: job.source_sha256.clone(),
        base_revision_sha256: job.base_revision_sha256.clone(),
    };
    identity.validate()?;
    if !job.source.is_absolute()
        || downbeats.len() > 32768
        || downbeats
            .iter()
            .any(|value| !value.is_finite() || *value < 0.)
        || downbeats.windows(2).any(|pair| pair[1] <= pair[0])
    {
        return Err("Explicit section source or downbeat events differ".into());
    }
    let mut admission = Admission::acquire()?;
    let decoded = section_decode::prepare(
        decoder,
        &job.source,
        &job.source_sha256,
        scratch,
        &mut admission,
        stop,
    )
    .await?;
    let duration = decoded.frames as f64 / 44100.;
    if downbeats.last().is_some_and(|last| *last > duration) {
        return Err("Section downbeats exceed this exact source duration".into());
    }
    let prepared = section_stems::separate(
        bundle,
        separator,
        &decoded.pcm,
        scratch,
        &mut admission,
        stop,
    )
    .await?;
    let logits =
        section_inference::classify(bundle, &prepared, &identity, &mut admission, stop).await?;
    let sections: Vec<Section> = logits.sections(downbeats)?;
    verify_source(job, stop)?;
    Ok(Candidate {
        proposal: json!({"schema":1,"engine":"amp-prep-structure-1",
        "job_id":identity.job_id,"source_sha256":identity.source_sha256,
        "base_revision_sha256":identity.base_revision_sha256,"duration":duration,
        "sections":sections,"reviewed":false,"preparation_written":false,
        "provenance":{"decoder":decoded.provenance,"separator":{"windows":prepared.windows,
            "peak_worker_rss_bytes":prepared.peak_worker_rss_bytes,"inference_seconds":prepared.inference_seconds},
            "features":logits.features_receipt,"inference":logits.inference_receipt}}),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_or_cancelled_source_cannot_reach_proposal_handoff() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("fixture.mp3");
        std::fs::write(&source, b"original fixture bytes").unwrap();
        let job = Job {
            source: source.clone(),
            source_sha256: hash(b"original fixture bytes"),
            base_revision_sha256: "b".repeat(64),
            job_id: "a".repeat(32),
        };
        let (control, stop) = process::cancellation();
        verify_source(&job, &stop).unwrap();
        std::fs::write(&source, b"new fixture bytes").unwrap();
        assert!(verify_source(&job, &stop).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"new fixture bytes");
        std::fs::write(&source, b"original fixture bytes").unwrap();
        control.cancel();
        assert!(verify_source(&job, &stop).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"original fixture bytes");
    }
}
