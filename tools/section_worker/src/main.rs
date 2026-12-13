//! One bounded section-inference job. Host/frontend/model-store integration is separate.
use amp_structure::{pack, section_pack};
use ort::{
    execution_providers::CPUExecutionProvider, session::Session, tensor::TensorElementType,
    value::Tensor,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
mod frontend;
#[path = "../../beat_this_worker/src/limits.rs"]
mod limits;
mod stems;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_FRAMES: usize = frontend::MAX_FRAMES;
const INPUT_CHANNELS: usize = 4;
const BANDS: usize = frontend::BANDS;
const OUTPUTS: usize = 13;
const DEADLINE: u64 = 240;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[cfg(target_os = "linux")]
fn process_peak_rss() -> Result<u64> {
    // Unlike getrusage, /proc's high-water mark resets across exec.
    parse_peak_rss(&std::fs::read_to_string("/proc/self/status")?)
}
#[cfg(target_os = "linux")]
fn parse_peak_rss(status: &str) -> Result<u64> {
    let fields: Vec<_> = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .ok_or("Worker memory high-water mark unavailable")?
        .split_whitespace()
        .collect();
    if fields.len() != 2 || fields[1] != "kB" {
        return Err("Worker memory telemetry units differ".into());
    }
    fields[0]
        .parse::<u64>()?
        .checked_mul(1024)
        .ok_or_else(|| "Worker memory telemetry overflow".into())
}
#[cfg(not(target_os = "linux"))]
fn process_peak_rss() -> Result<u64> {
    limits::peak_rss()
}
fn hex(value: &str, length: usize) -> bool {
    value.len() == length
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
    source_sha256: String,
    base_revision_sha256: String,
    pack_sha256: String,
    input: PathBuf,
    input_sha256: String,
    frames: usize,
    output: PathBuf,
}
impl Request {
    fn validate(&self, pin: &str) -> Result<()> {
        if self.protocol != 1
            || self.operation != "section-logits"
            || !hex(&self.job_id, 32)
            || [
                &self.source_sha256,
                &self.base_revision_sha256,
                &self.pack_sha256,
                &self.input_sha256,
            ]
            .into_iter()
            .any(|s| !hex(s, 64))
            || self.pack_sha256 != pin
            || !(1..=MAX_FRAMES).contains(&self.frames)
            || !self.input.is_absolute()
            || !self.output.is_absolute()
            || self.input.as_os_str().len() > 4096
            || self.output.as_os_str().len() > 4096
            || self.output.file_name().and_then(|v| v.to_str())
                != Some(format!("section-logits-{}.f32", self.job_id).as_str())
        {
            return Err("Section request identity, operation or bounded window differs".into());
        }
        pack::original_path(&self.input)?;
        pack::original_path(self.output.parent().ok_or("Missing output directory")?)?;
        if self
            .output
            .parent()
            .ok_or("Missing output directory")?
            .canonicalize()?
            != self
                .input
                .parent()
                .ok_or("Missing input directory")?
                .canonicalize()?
        {
            return Err("Section output must stay in the input job directory".into());
        }
        if self.output.try_exists()? {
            return Err("Section job output already exists; it was kept".into());
        }
        Ok(())
    }
}
fn decode(bytes: &[u8], frames: usize) -> Result<Vec<f32>> {
    if !(1..=MAX_FRAMES).contains(&frames) || bytes.len() != INPUT_CHANNELS * frames * BANDS * 4 {
        return Err("Expected finite [1,4,T,81] float32 feature window".into());
    }
    let values: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    if values.iter().any(|v| !v.is_finite()) {
        return Err("Section features contain nonfinite values".into());
    }
    Ok(values)
}
/// Accumulate logits, never per-fold probabilities. Exactly eight successful folds are required.
struct Ensemble {
    sum: Vec<f64>,
    folds: usize,
}
impl Ensemble {
    fn new(frames: usize) -> Self {
        Self {
            sum: vec![0.; frames * OUTPUTS],
            folds: 0,
        }
    }
    fn add(&mut self, values: &[f32]) -> Result<()> {
        if self.folds >= 8
            || values.len() != self.sum.len()
            || values.iter().any(|v| !v.is_finite())
        {
            return Err("Section fold output shape or values differ".into());
        }
        for (sum, value) in self.sum.iter_mut().zip(values) {
            *sum += f64::from(*value);
        }
        self.folds += 1;
        Ok(())
    }
    fn finish(self) -> Result<Vec<u8>> {
        if self.folds != 8 {
            return Err("All eight section folds must complete".into());
        }
        Ok(self
            .sum
            .into_iter()
            .flat_map(|v| ((v / 8.) as f32).to_le_bytes())
            .collect())
    }
}
fn infer(index: &section_pack::Index, values: &[f32], frames: usize) -> Result<Vec<u8>> {
    let mut ensemble = Ensemble::new(frames);
    for fold in 0..8 {
        // Session, input and output are released at each iteration. Only the accumulator survives.
        let model = index.read_model(fold)?;
        let mut session = Session::builder()?
            .with_intra_threads(2)?
            .with_inter_threads(1)?
            .with_parallel_execution(false)?
            .with_memory_pattern(false)?
            .with_execution_providers([CPUExecutionProvider::default()
                .with_arena_allocator(false)
                .build()
                .error_on_failure()])?
            .commit_from_memory(&model)?;
        drop(model);
        if session.inputs.len() != 1
            || session.inputs[0].name != "spec"
            || session.inputs[0].input_type.tensor_type() != Some(TensorElementType::Float32)
            || !session.inputs[0]
                .input_type
                .tensor_shape()
                .is_some_and(|s| **s == [1, 4, -1, 81])
            || session.outputs.len() != 1
            || session.outputs[0].name != "logits"
            || session.outputs[0].output_type.tensor_type() != Some(TensorElementType::Float32)
        {
            return Err("Section model tensor contract differs".into());
        }
        let input =
            Tensor::from_array(([1usize, 4, frames, 81], values.to_vec().into_boxed_slice()))?;
        let result = session.run(ort::inputs!["spec"=>input])?;
        let (shape, output) = result["logits"].try_extract_tensor::<f32>()?;
        if **shape != [1, frames as i64, 13] {
            return Err("Section fold tensor shape differs".into());
        }
        ensemble.add(output)?;
    }
    ensemble.finish()
}
fn run() -> Result<serde_json::Value> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("Expected SECTION_MANIFEST MANIFEST_SHA256".into());
    }
    let started = Instant::now();
    let index = section_pack::inspect(Path::new(&args[0]), &args[1])?;
    index.verify_running_worker()?;
    let mut request = Vec::new();
    std::io::stdin().take(16385).read_to_end(&mut request)?;
    if request.len() > 16384 {
        return Err("Section request exceeds its byte limit".into());
    }
    let request: Request = serde_json::from_slice(&request)?;
    request.validate(&args[1])?;
    let input = pack::bounded(&request.input, INPUT_CHANNELS * MAX_FRAMES * BANDS * 4)?;
    if hash(&input) != request.input_sha256 {
        return Err("Section input fingerprint differs".into());
    }
    let values = decode(&input, request.frames)?;
    drop(input);
    index.verify_runtime()?;
    ort::init_from(
        index
            .runtime()
            .to_str()
            .ok_or("Runtime path is not Unicode")?,
    )
    .with_name("AMP optional section worker")
    .commit()?;
    let bytes = infer(&index, &values, request.frames)?;
    index.verify_runtime()?;
    let mut output = std::fs::File::create_new(&request.output)?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(
        json!({"protocol":1,"operation":"section-logits","engine":"amp-prep-structure-1","job_id":request.job_id,"source_sha256":request.source_sha256,"base_revision_sha256":request.base_revision_sha256,"pack_sha256":request.pack_sha256,"input_sha256":request.input_sha256,"model_sha256":section_pack::MODELS,"runtime_sha256":index.manifest().runtime.sha256,"frames":request.frames,"shape":[1,request.frames,13],"output_sha256":hash(&bytes),"output_bytes":bytes.len(),"provider":"CPUExecutionProvider","threads":{"intra":2,"inter":1},"elapsed_seconds":started.elapsed().as_secs_f64(),"peak_rss_bytes":process_peak_rss()?,"legacy_process_high_water_bytes":limits::peak_rss()?,"memory_limit_mib":2048,"memory_limit_kind":limits::KIND,"deadline_seconds":DEADLINE,"reviewed":false,"preparation_written":false}),
    )
}
fn execute() -> Result<serde_json::Value> {
    let _memory = limits::install(2048)?;
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(DEADLINE));
        eprintln!("Section analysis stopped: job exceeded its deadline");
        std::process::exit(124);
    });
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--prepare-stems") {
        if args.len() != 2 {
            return Err("Expected --prepare-stems REQUEST_SHA256".into());
        }
        stems::run(&args[1])
    } else {
        run()
    }
}
fn main() {
    match execute() {
        Ok(report) => println!("{report}"),
        Err(error) => {
            eprintln!("Section analysis stopped: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_memory_receipt_requires_a_complete_bounded_high_water_mark() {
        assert_eq!(
            parse_peak_rss("Name: worker\nVmHWM: 2048 kB\n").unwrap(),
            2097152
        );
        assert!(parse_peak_rss("VmHWM: 2048 MB").is_err());
        assert!(parse_peak_rss("VmRSS: 2048 kB").is_err());
        assert!(parse_peak_rss("VmHWM: 18446744073709551615 kB").is_err());
    }
    #[test]
    fn logits_are_averaged_before_any_nonlinear_activation() {
        let mut ensemble = Ensemble::new(1);
        for i in 0..8 {
            ensemble.add(&[i as f32; 13]).unwrap();
        }
        let bytes = ensemble.finish().unwrap();
        assert_eq!(bytes.len(), 52);
        assert_eq!(f32::from_le_bytes(bytes[..4].try_into().unwrap()), 3.5);
        let mut partial = Ensemble::new(1);
        partial.add(&[0.; 13]).unwrap();
        assert!(partial.finish().is_err());
    }
    #[test]
    fn failed_or_extra_folds_cannot_produce_an_incomplete_result() {
        let mut e = Ensemble::new(1);
        assert!(e.add(&[0.; 12]).is_err());
        assert!(e.add(&[f32::NAN; 13]).is_err());
        for _ in 0..8 {
            e.add(&[f32::MAX; 13]).unwrap();
        }
        assert!(e.add(&[0.; 13]).is_err());
        let bytes = e.finish().unwrap();
        assert_eq!(f32::from_le_bytes(bytes[..4].try_into().unwrap()), f32::MAX);
    }
    #[test]
    fn input_windows_cannot_silently_truncate_long_or_partial_audio_features() {
        assert!(decode(&[0; 4 * 81 * 4], 1).is_ok());
        assert!(decode(&[0; 4 * 81 * 4 - 1], 1).is_err());
        assert!(decode(&[], 0).is_err());
        assert!(decode(&[], MAX_FRAMES + 1).is_err());
        let mut bytes = vec![0; 4 * 81 * 4];
        bytes[..4].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(decode(&bytes, 1).is_err());
    }

    #[test]
    fn job_outputs_stay_local_and_existing_files_survive_validation() {
        let job = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let input = job.path().join("features.f32");
        std::fs::write(&input, [0; 4 * 81 * 4]).unwrap();
        let id = "a".repeat(32);
        let mut request = Request {
            protocol: 1,
            operation: "section-logits".into(),
            job_id: id.clone(),
            source_sha256: "b".repeat(64),
            base_revision_sha256: "c".repeat(64),
            pack_sha256: "d".repeat(64),
            input,
            input_sha256: "e".repeat(64),
            frames: 1,
            output: job.path().join(format!("section-logits-{id}.f32")),
        };
        request.validate(&"d".repeat(64)).unwrap();
        let local = request.output.clone();
        request.output = other.path().join(local.file_name().unwrap());
        assert!(request.validate(&"d".repeat(64)).is_err());
        request.output = local;
        std::fs::write(&request.output, b"existing result").unwrap();
        assert!(request.validate(&"d".repeat(64)).is_err());
        assert_eq!(std::fs::read(&request.output).unwrap(), b"existing result");
    }
}
