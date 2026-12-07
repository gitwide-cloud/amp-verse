//! Explicit one-job local-pack worker. No library/preparation writes or downloads.
use ort::{execution_providers::CPUExecutionProvider, session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::PathBuf,
    time::{Duration, Instant},
};
#[path = "../../beat_this_ort_check/src/chunking.rs"]
mod chunking;
#[path = "../../beat_this_ort_check/src/frontend.rs"]
mod frontend;
mod limits;
mod pack;
#[path = "../../beat_this_ort_check/src/postprocess.rs"]
mod postprocess;
#[path = "../../beat_this_ort_check/src/wav_decode.rs"]
mod wav_decode;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    protocol: u32,
    operation: String,
    job_id: String,
    source_file: PathBuf,
    source_sha256: String,
    pack_sha256: String,
    base_revision_sha256: String,
}
impl Request {
    fn validate(&self, expected_pack: &str) -> Result<()> {
        if self.protocol != 1
            || self.operation != "beat-events"
            || self.job_id.len() != 32
            || !self
                .job_id
                .bytes()
                .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
            || !self.source_file.is_absolute()
            || self.source_file.as_os_str().len() > 4096
            || !digest(&self.source_sha256)
            || !digest(&self.base_revision_sha256)
            || !digest(&self.pack_sha256)
            || self.pack_sha256 != expected_pack
        {
            return Err("Worker request identity, path or protocol differs".into());
        }
        Ok(())
    }
}
fn median_bpm(beats: &[f64]) -> Option<f64> {
    let mut gaps: Vec<_> = beats
        .windows(2)
        .map(|p| p[1] - p[0])
        .filter(|v| v.is_finite() && *v > 0.)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let middle = gaps.len() / 2;
    let gap = if gaps.len().is_multiple_of(2) {
        (*gaps.get(middle)? + *gaps.get(middle.checked_sub(1)?)?) / 2.
    } else {
        *gaps.get(middle)?
    };
    let bpm = 60. / gap;
    (40. ..=300.).contains(&bpm).then_some(bpm)
}
fn run() -> Result<serde_json::Value> {
    let started = Instant::now();
    let _memory = limits::install(2048)?;
    // One-shot hard deadline. The parent also owns termination/cancellation.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(120));
        std::process::exit(124);
    });
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: amp-beat-worker LOCAL_MANIFEST EXPECTED_MANIFEST_SHA256".into());
    }
    let expected_pack = args[1].to_str().ok_or("Manifest SHA256 is not Unicode")?;
    let mut request_bytes = Vec::new();
    std::io::stdin()
        .take(65537)
        .read_to_end(&mut request_bytes)?;
    if request_bytes.len() > 65536 {
        return Err("Worker request exceeds64KiB".into());
    }
    let request: Request = serde_json::from_slice(&request_bytes)?;
    request.validate(expected_pack)?;
    let selected = pack::load(&PathBuf::from(&args[0]), expected_pack)?;
    let bytes = pack::bounded(
        &request.source_file,
        frontend::MAX_WHOLE_SAMPLES * 4 + 65536,
    )?;
    if hash(&bytes) != request.source_sha256 {
        return Err("Selected audio checksum changed".into());
    }
    let decoded = wav_decode::decode(&bytes)?;
    let channels = decoded.channels;
    let sample_count = decoded.interleaved.len() / channels;
    drop(decoded.interleaved);
    let mono: Vec<f32> = decoded.mean.into_iter().map(|v| v as f32).collect();
    let spect = if mono.len() <= frontend::MAX_SAMPLES {
        frontend::log_mel(&mono)?
    } else {
        frontend::log_mel_whole(&mono)?
    };
    let frames = spect.len() / frontend::BINS;
    let plan = chunking::Plan::new(frames)?;
    ort::init_from(
        selected
            .runtime
            .to_str()
            .ok_or("Runtime path is not Unicode")?,
    )
    .with_name("AMP explicit CPU beat worker")
    .with_telemetry(false)
    .commit()?;
    let mut session = Session::builder()?
        .with_intra_threads(2)?
        .with_inter_threads(1)?
        .with_execution_providers([CPUExecutionProvider::default().build().error_on_failure()])?
        .commit_from_memory(&selected.model)?;
    let mut heads = Vec::new();
    for (index, chunk) in plan.chunks().iter().enumerate() {
        let input = plan.input(&spect, index)?;
        let tensor = Tensor::from_array(([1usize, chunk.frames, 128], input.into_boxed_slice()))?;
        let outputs = session.run(ort::inputs!["log_mel"=>tensor])?;
        let mut values = Vec::new();
        for name in ["beat", "downbeat"] {
            let (shape, data) = outputs
                .get(name)
                .ok_or("Beat model output missing")?
                .try_extract_tensor::<f32>()?;
            if **shape != [1, chunk.frames as i64] {
                return Err("Beat model output shape differs".into());
            }
            values.push(data.to_vec());
        }
        heads.push([values.remove(0), values.remove(0)]);
    }
    let merged = plan.merge(&heads)?;
    let events = if frames <= 1500 {
        postprocess::events(&merged[0], &merged[1])?
    } else {
        postprocess::whole_piece_events(&merged[0], &merged[1])?
    };
    let duration = sample_count as f64 / 22050.;
    if events
        .beats
        .iter()
        .chain(&events.downbeats)
        .any(|v| !v.is_finite() || *v < 0. || *v > duration)
    {
        return Err("Beat events fall outside the selected source".into());
    }
    Ok(
        json!({"protocol":1,"operation":"beat-events","engine":"amp-prep-structure-1",
        "job_id":request.job_id,"source_sha256":request.source_sha256,"base_revision_sha256":request.base_revision_sha256,
        "pack_sha256":request.pack_sha256,"model_sha256":selected.manifest.model.sha256,
        "runtime_sha256":selected.manifest.runtime.sha256,"provider":"cpu","telemetry":false,"threads":{"intra":2,"inter":1},
        "source_rate":22050,"channels":channels,"samples":sample_count,"duration":duration,"frames":frames,"chunks":plan.chunks().len(),
        "median_bpm":median_bpm(&events.beats),"beats":events.beats,"downbeats":events.downbeats,
        "confidence":null,"meter":null,"reviewed":false,
        "elapsed_seconds":started.elapsed().as_secs_f64(),"peak_rss_bytes":limits::peak_rss()?,
        "memory_limit_mib":2048,"memory_limit_kind":limits::KIND,"deadline_seconds":120}),
    )
}
fn main() {
    match run().and_then(|result| {
        let output = serde_json::to_vec(&result)?;
        if output.len() > 1024 * 1024 {
            return Err("Worker response exceeds1MiB".into());
        }
        use std::io::Write;
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(&output)?;
        stdout.write_all(b"\n")?;
        Ok(())
    }) {
        Ok(()) => (),
        Err(error) => {
            eprintln!("AMP beat worker: {error}");
            std::process::exit(1);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_rejects_unknown_fields_wrong_pack_and_relative_sources() {
        let mut value = json!({"protocol":1,"operation":"beat-events","job_id":"a".repeat(32),
            "source_file":std::env::temp_dir().join("fixture.wav"),"source_sha256":"b".repeat(64),
            "pack_sha256":"c".repeat(64),"base_revision_sha256":"d".repeat(64)});
        let request: Request = serde_json::from_value(value.clone()).unwrap();
        assert!(request.validate(&"c".repeat(64)).is_ok());
        assert!(request.validate(&"e".repeat(64)).is_err());
        value["source_file"] = json!("relative.wav");
        assert!(
            serde_json::from_value::<Request>(value.clone())
                .unwrap()
                .validate(&"c".repeat(64))
                .is_err()
        );
        value["other"] = json!(true);
        assert!(serde_json::from_value::<Request>(value).is_err());
    }
    #[test]
    fn median_tempo_preserves_variable_spacing_and_unknown_cases() {
        assert_eq!(median_bpm(&[]), None);
        assert_eq!(median_bpm(&[0.]), None);
        assert_eq!(median_bpm(&[0., 0.5, 1.01, 1.51]), Some(120.));
        assert_eq!(median_bpm(&[0., 0.001]), None);
    }
}
