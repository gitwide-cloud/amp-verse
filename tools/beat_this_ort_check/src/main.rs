use ort::{execution_providers::CPUExecutionProvider, session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read, path::Path, time::Instant};
mod frontend;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CHECKPOINT: &str = "8c328b45f59d8dd3dff219253ff6a8d6482be57d0133a29140e2febbf8eb8331";

#[derive(Deserialize)]
struct FixtureFile {
    file: String,
    sha256: String,
}
#[derive(Deserialize)]
struct Case {
    name: String,
    frames: usize,
    files: BTreeMap<String, FixtureFile>,
    #[serde(default)]
    waveform: Option<Waveform>,
}
#[derive(Deserialize)]
struct Waveform {
    #[serde(flatten)]
    file: FixtureFile,
    samples: usize,
    sample_rate: u32,
}
#[derive(Deserialize)]
struct Fixtures {
    version: u32,
    model_sha256: String,
    checkpoint_sha256: String,
    cases: Vec<Case>,
}

fn fingerprint(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn floats(root: &Path, file: &FixtureFile, count: usize) -> Result<Vec<f32>> {
    let name = Path::new(&file.file);
    if name.components().count() != 1
        || !matches!(
            name.components().next(),
            Some(std::path::Component::Normal(_))
        )
    {
        return Err("Fixture must name a local generated file".into());
    }
    let path = root.join(name);
    let bytes_expected = count.checked_mul(4).ok_or("Fixture size overflow")?;
    if fs::metadata(&path)?.len() != bytes_expected as u64 || fingerprint(&path)? != file.sha256 {
        return Err("Generated fixture size or hash changed".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)?
        .take(bytes_expected as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() != bytes_expected {
        return Err("Generated fixture changed while reading".into());
    }
    let values: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    if values.iter().any(|v| !v.is_finite()) {
        return Err("Generated fixture contains non-finite samples".into());
    }
    Ok(values)
}

fn run() -> Result<serde_json::Value> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("Usage: amp-beat-ort-check MODEL FIXTURES RUNTIME_LIBRARY".into());
    }
    let model = Path::new(&args[0]);
    let fixture_path = Path::new(&args[1]);
    let runtime = Path::new(&args[2]).canonicalize()?;
    if fs::metadata(fixture_path)?.len() > 65536 || fs::metadata(model)?.len() > 100 * 1024 * 1024 {
        return Err("Experiment input exceeds bounds".into());
    }
    let fixtures: Fixtures = serde_json::from_slice(&fs::read(fixture_path)?)?;
    if fixtures.version != 2
        || fixtures.checkpoint_sha256 != CHECKPOINT
        || fixtures.cases.len() != 5
        || fingerprint(model)? != fixtures.model_sha256
    {
        return Err("Wrong model or experiment fixture identity".into());
    }
    let root = fixture_path.parent().ok_or("Fixture directory missing")?;
    ort::init_from(runtime.to_str().ok_or("Runtime path is not Unicode")?)
        .with_name("AMP isolated beat model proof")
        .commit()?;
    let mut session = Session::builder()?
        .with_intra_threads(2)?
        .with_inter_threads(1)?
        .with_execution_providers([CPUExecutionProvider::default().build().error_on_failure()])?
        .commit_from_file(model)?;
    let mut results = Vec::new();
    let mut frontend_cases = 0;
    for case in fixtures.cases {
        if !(1..=1500).contains(&case.frames) {
            return Err("Experiment frame count exceeds bounds".into());
        }
        let reference_input = floats(
            root,
            case.files.get("input").ok_or("Input fixture missing")?,
            case.frames * 128,
        )?;
        let mut frontend_error = None;
        let input = if let Some(waveform) = case.waveform {
            frontend_cases += 1;
            if waveform.sample_rate != 22050 || waveform.samples > frontend::MAX_SAMPLES {
                return Err("Generated waveform exceeds frontend bounds".into());
            }
            let pcm = floats(root, &waveform.file, waveform.samples)?;
            let calculated = frontend::log_mel(&pcm)?;
            if calculated.len() != reference_input.len() {
                return Err("Rust frontend frame layout differs from upstream".into());
            }
            let max_error = calculated
                .iter()
                .zip(&reference_input)
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            if max_error > 0.001 {
                return Err(
                    format!("Rust log-mel frontend error exceeds 0.001: {max_error}").into(),
                );
            }
            frontend_error = Some(max_error);
            calculated
        } else {
            reference_input
        };
        let tensor = Tensor::from_array(([1usize, case.frames, 128], input.into_boxed_slice()))?;
        let started = Instant::now();
        let outputs = session.run(ort::inputs!["log_mel" => tensor])?;
        let mut errors = Vec::new();
        for head in ["beat", "downbeat"] {
            let (shape, actual) = outputs
                .get(head)
                .ok_or("Model head missing")?
                .try_extract_tensor::<f32>()?;
            if **shape != [1, case.frames as i64] {
                return Err("Rust model output shape differs".into());
            }
            let expected = floats(
                root,
                case.files.get(head).ok_or("Reference head missing")?,
                case.frames,
            )?;
            let mut max_error = 0f32;
            for (old, new) in expected.iter().zip(actual) {
                let error = (old - new).abs();
                if !new.is_finite() || error > 0.001 + 0.0001 * old.abs() {
                    return Err(format!("{} {head}: Rust/PyTorch logits differ", case.name).into());
                }
                max_error = max_error.max(error);
            }
            errors.push(max_error);
        }
        results.push(
            json!({"name":case.name,"frames":case.frames,"max_abs_logit_error":errors,
            "rust_frontend_max_abs_error":frontend_error,
            "inference_and_comparison_seconds":started.elapsed().as_secs_f64()}),
        );
    }
    if frontend_cases != 1 {
        return Err("Exactly one generated-audio frontend fixture is required".into());
    }
    Ok(
        json!({"status":"passed","scope":"Rust frontend and ORT synthetic logit parity only",
        "frontend_cases":frontend_cases,
        "checkpoint_sha256":CHECKPOINT,"model_sha256":fixtures.model_sha256,"cases":results,
        "provider":"CPU","open":["Rust frontend and postprocessor","real audio/chunk parity","annotated accuracy","production integration"]}),
    )
}

fn main() {
    match run() {
        Ok(report) => println!("{report}"),
        Err(error) => {
            println!("{}", json!({"status":"failed","error":error.to_string()}));
            std::process::exit(1);
        }
    }
}
