use ort::{execution_providers::CPUExecutionProvider, session::Session, value::Tensor};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read, path::Path, time::Instant};
mod chunk_proof;
mod chunking;
mod ffmpeg_decode;
mod frontend;
mod native_hq;
mod postprocess;
mod resample;
mod wav_decode;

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
    event_counts: [usize; 2],
    #[serde(default)]
    waveform: Option<Waveform>,
}
#[derive(Deserialize)]
struct Waveform {
    #[serde(flatten)]
    file: FixtureFile,
    samples: usize,
    sample_rate: u32,
    #[serde(default)]
    wav: Option<EncodedFile>,
    #[serde(default)]
    mp3: Option<EncodedFile>,
}
#[derive(Deserialize)]
struct EncodedFile {
    channels: usize,
    sample_rate: u32,
    samples: usize,
    #[serde(default)]
    resampled: Option<FixtureFile>,
    decoded: FixtureFile,
    mean: FixtureFile,
    #[serde(flatten)]
    file: FixtureFile,
    bytes: usize,
}
fn validate_encoded_source(name: &str, encoded: &EncodedFile, is_mp3: bool) -> Result<usize> {
    let (channels, rate) = match (name, is_mp3) {
        ("generated-pcm16-mono", false) => (1, 22050),
        ("generated-pcm16-stereo", false) | ("generated-mp3-stereo", true) => (2, 22050),
        ("generated-mp3-stereo-44100", true) => (2, 44100),
        ("generated-mp3-stereo-48000", true) => (2, 48000),
        _ => return Err("Unexpected encoded oracle identity".into()),
    };
    if encoded.sample_rate != rate
        || encoded.channels != channels
        || encoded.samples == 0
        || encoded.samples > rate as usize * 30
        || encoded.bytes > 16 * 1024 * 1024
        || encoded.bytes > encoded.samples * 4 + 65536
        || encoded.resampled.is_some() != (rate != 22050)
    {
        return Err("Encoded source identity or absolute byte/sample bound differs".into());
    }
    Ok(channels)
}
fn validate_model_cases(cases: &[Case]) -> Result<()> {
    let expected = [
        "seeded-log-mel-128",
        "seeded-log-mel-300",
        "seeded-log-mel-511",
        "seeded-log-mel-1500",
        "synthetic-audio-upstream-frontend",
        "generated-pcm16-mono",
        "generated-pcm16-stereo",
        "generated-mp3-stereo",
        "generated-mp3-stereo-44100",
        "generated-mp3-stereo-48000",
    ];
    let names: std::collections::BTreeSet<_> =
        cases.iter().map(|case| case.name.as_str()).collect();
    if cases.len() != expected.len() || names != expected.into_iter().collect() {
        return Err("Mandatory model fixture identities differ".into());
    }
    for case in cases {
        let encoded = case.name.starts_with("generated-");
        let synthetic = case.name == "synthetic-audio-upstream-frontend";
        if case.waveform.is_some() != (encoded || synthetic) {
            return Err("Required generated waveform missing or seed waveform substituted".into());
        }
        if let Some(waveform) = &case.waveform {
            if (waveform.wav.is_some() || waveform.mp3.is_some()) != encoded
                || waveform.wav.is_some() && waveform.mp3.is_some()
            {
                return Err(
                    "Required encoded source missing or synthetic source substituted".into(),
                );
            }
        } else if case
            .name
            .strip_prefix("seeded-log-mel-")
            .and_then(|n| n.parse::<usize>().ok())
            != Some(case.frames)
        {
            return Err("Seed frame identity differs".into());
        }
    }
    Ok(())
}
#[derive(Deserialize)]
struct Fixtures {
    version: u32,
    model_sha256: String,
    checkpoint_sha256: String,
    cases: Vec<Case>,
    event_cases: Vec<Case>,
    chunk_cases: Vec<chunk_proof::ChunkCase>,
    resample_cases: Vec<resample::Case>,
    resample_library_sha256: String,
    resample_abi: serde_json::Value,
    resample_oracle: serde_json::Value,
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

fn fixture_bytes(root: &Path, file: &FixtureFile, bytes_expected: usize) -> Result<Vec<u8>> {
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
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() != bytes_expected as u64
    {
        return Err("Generated fixture type or size changed".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)?
        .take(bytes_expected as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() != bytes_expected || format!("{:x}", Sha256::digest(&bytes)) != file.sha256 {
        return Err("Generated fixture changed while reading".into());
    }
    Ok(bytes)
}

fn floats(root: &Path, file: &FixtureFile, count: usize) -> Result<Vec<f32>> {
    let bytes = fixture_bytes(
        root,
        file,
        count.checked_mul(4).ok_or("Fixture size overflow")?,
    )?;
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

fn doubles(root: &Path, file: &FixtureFile, count: usize) -> Result<Vec<f64>> {
    let bytes = fixture_bytes(
        root,
        file,
        count.checked_mul(8).ok_or("Event fixture size overflow")?,
    )?;
    let values: Vec<_> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect();
    if values.iter().any(|value| !value.is_finite()) {
        return Err("Float64 fixture contains non-finite values".into());
    }
    Ok(values)
}

struct EventComparison {
    counts: [usize; 2],
    errors_ms: [f64; 2],
}
fn verify_events(
    root: &Path,
    case: &Case,
    beat: &[f32],
    downbeat: &[f32],
    max_error_seconds: f64,
) -> Result<EventComparison> {
    if case.event_counts.iter().any(|&count| count > case.frames) {
        return Err("Event count exceeds frame bound".into());
    }
    let decoded = if case.frames > 1500 {
        postprocess::whole_piece_events(beat, downbeat)?
    } else {
        postprocess::events(beat, downbeat)?
    };
    let mut errors_ms = [0.; 2];
    let counts = [decoded.beats.len(), decoded.downbeats.len()];
    for (index, (head, actual)) in [
        ("beat_events", &decoded.beats),
        ("downbeat_events", &decoded.downbeats),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = doubles(
            root,
            case.files.get(head).ok_or("Event fixture missing")?,
            case.event_counts[index],
        )?;
        if actual.len() != expected.len() {
            return Err(format!("{} {head}: event counts differ", case.name).into());
        }
        let error = actual
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0f64, f64::max);
        if error > max_error_seconds {
            return Err(format!(
                "{} {head}: event timing error {error}s exceeds {max_error_seconds}s",
                case.name
            )
            .into());
        }
        errors_ms[index] = error * 1000.;
    }
    Ok(EventComparison { counts, errors_ms })
}

fn run() -> Result<serde_json::Value> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 {
        return Err(
            "Usage: amp-beat-ort-check MODEL FIXTURES RUNTIME_LIBRARY FFMPEG SOXR_LIBRARY".into(),
        );
    }
    let ffmpeg = Path::new(&args[3]).canonicalize()?;
    let model = Path::new(&args[0]);
    let fixture_path = Path::new(&args[1]);
    let runtime = Path::new(&args[2]).canonicalize()?;
    if fs::metadata(fixture_path)?.len() > 65536 || fs::metadata(model)?.len() > 100 * 1024 * 1024 {
        return Err("Experiment input exceeds bounds".into());
    }
    let fixtures: Fixtures = serde_json::from_slice(&fs::read(fixture_path)?)?;
    if fixtures.version != 9
        || fixtures.checkpoint_sha256 != CHECKPOINT
        || fixtures.cases.len() != 10
        || fixtures.event_cases.len() != 8
        || fixtures.chunk_cases.len() != 10
        || fixtures.resample_oracle["wheel_sha256"]
            != "a3f16810dd649ab1f433991d2a9661e9e6a116c2b4101039b53b3c3e90a094fc"
        || fixtures.resample_oracle["python_soxr_version"] != "0.5.0.post1"
        || fingerprint(model)? != fixtures.model_sha256
    {
        return Err("Wrong model or experiment fixture identity".into());
    }
    let root = fixture_path.parent().ok_or("Fixture directory missing")?;
    let resampler = resample::Native::load(
        &Path::new(&args[4]).canonicalize()?,
        &fixtures.resample_library_sha256,
        &fixtures.resample_abi,
    )?;
    let resample_results = resample::verify(root, &resampler, &fixtures.resample_cases)?;
    ort::init_from(runtime.to_str().ok_or("Runtime path is not Unicode")?)
        .with_name("AMP isolated beat model proof")
        .commit()?;
    let mut session = Session::builder()?
        .with_intra_threads(2)?
        .with_inter_threads(1)?
        .with_execution_providers([CPUExecutionProvider::default().build().error_on_failure()])?
        .commit_from_file(model)?;
    let mut results = Vec::new();
    validate_model_cases(&fixtures.cases)?;
    let mut frontend_cases = 0;
    let mut wav_cases = 0;
    let mut mp3_cases = 0;
    for case in fixtures.cases {
        if !(1..=1500).contains(&case.frames)
            || case.event_counts.iter().any(|&count| count > case.frames)
        {
            return Err("Experiment frame count exceeds bounds".into());
        }
        let reference_input = floats(
            root,
            case.files.get("input").ok_or("Input fixture missing")?,
            case.frames * 128,
        )?;
        let mut frontend_error = None;
        let input = if let Some(ref waveform) = case.waveform {
            frontend_cases += 1;
            if waveform.sample_rate != 22050 || waveform.samples > frontend::MAX_SAMPLES {
                return Err("Generated waveform exceeds frontend bounds".into());
            }
            let reference_pcm = floats(root, &waveform.file, waveform.samples)?;
            if waveform.wav.is_some() && waveform.mp3.is_some() {
                return Err("Ambiguous encoded fixture".into());
            }
            let pcm = if let Some(encoded) = waveform.wav.as_ref().or(waveform.mp3.as_ref()) {
                let is_mp3 = waveform.mp3.is_some();
                if is_mp3 {
                    mp3_cases += 1;
                } else {
                    wav_cases += 1;
                }
                let expected_channels = validate_encoded_source(&case.name, encoded, is_mp3)?;
                let bytes = fixture_bytes(root, &encoded.file, encoded.bytes)?;
                let decoded = if is_mp3 {
                    ffmpeg_decode::decode(
                        &ffmpeg,
                        &root.join(&encoded.file.file),
                        encoded.samples,
                        encoded.channels,
                        encoded.sample_rate,
                    )?
                } else {
                    wav_decode::decode(&bytes)?
                };
                if is_mp3 && fingerprint(&root.join(&encoded.file.file))? != encoded.file.sha256 {
                    return Err("Compressed fixture changed during decode".into());
                }
                if encoded.channels != expected_channels
                    || decoded.channels != expected_channels
                    || decoded.interleaved
                        != floats(root, &encoded.decoded, encoded.samples * expected_channels)?
                    || decoded.mean != doubles(root, &encoded.mean, encoded.samples)?
                {
                    return Err(
                        "Encoded channel decode or float64 mean differs from upstream".into(),
                    );
                }
                let mono = if encoded.sample_rate == 22050 {
                    if encoded.resampled.is_some() || encoded.samples != waveform.samples {
                        return Err("Matching-rate fixture must bypass resampling".into());
                    }
                    decoded.mean
                } else {
                    let converted = resampler.convert(&decoded.mean, encoded.sample_rate)?;
                    let expected = doubles(
                        root,
                        encoded
                            .resampled
                            .as_ref()
                            .ok_or("Resampled oracle missing")?,
                        waveform.samples,
                    )?;
                    if converted.samples != expected {
                        return Err("Decoded source-rate resampling differs from upstream".into());
                    }
                    converted.samples
                };
                let decoded: Vec<f32> = mono.iter().map(|&v| v as f32).collect();
                if decoded != reference_pcm {
                    return Err("Decoded/downmixed audio differs from upstream".into());
                }
                decoded
            } else {
                reference_pcm
            };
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
        let (_, beat) = outputs
            .get("beat")
            .ok_or("Beat head missing")?
            .try_extract_tensor::<f32>()?;
        let (_, downbeat) = outputs
            .get("downbeat")
            .ok_or("Downbeat head missing")?
            .try_extract_tensor::<f32>()?;
        let events = verify_events(root, &case, beat, downbeat, 0.01)?;
        results.push(
            json!({"name":case.name,"frames":case.frames,"max_abs_logit_error":errors,
            "rust_frontend_max_abs_error":frontend_error,
            "encoded_source_rate":case.waveform.as_ref().and_then(|w| w.mp3.as_ref().or(w.wav.as_ref())).map(|e| e.sample_rate),
            "resampled_from_source":case.waveform.as_ref().and_then(|w| w.mp3.as_ref()).is_some_and(|e| e.sample_rate != 22050),
            "event_counts":events.counts,"max_event_time_error_ms":events.errors_ms,
            "inference_and_comparison_seconds":started.elapsed().as_secs_f64()}),
        );
    }
    if frontend_cases != 6 || wav_cases != 2 || mp3_cases != 3 {
        return Err(
            "Six frontend fixtures including two WAV and three MP3 cases are required".into(),
        );
    }
    let mut event_results = Vec::new();
    for case in fixtures.event_cases {
        if !(1..=64).contains(&case.frames) || case.waveform.is_some() {
            return Err("Adversarial event fixture exceeds bounds".into());
        }
        let beat = floats(
            root,
            case.files.get("beat").ok_or("Beat fixture missing")?,
            case.frames,
        )?;
        let downbeat = floats(
            root,
            case.files
                .get("downbeat")
                .ok_or("Downbeat fixture missing")?,
            case.frames,
        )?;
        let events = verify_events(root, &case, &beat, &downbeat, 1e-12)?;
        event_results.push(json!({"name":case.name,"event_counts":events.counts,"max_event_time_error_ms":events.errors_ms}));
    }
    let chunk_results = chunk_proof::verify(root, &mut session, &fixtures.chunk_cases)?;
    Ok(
        json!({"status":"passed","scope":"Rust frontend, ORT logits, bounded whole-piece chunks and minimal event synthetic parity only",
        "frontend_cases":frontend_cases,"pcm16_wav_cases":wav_cases,"mp3_cases":mp3_cases,
        "checkpoint_sha256":CHECKPOINT,"model_sha256":fixtures.model_sha256,"cases":results,
        "resample_oracles":resample_results,"resample_abi":fixtures.resample_abi,"resample_oracle":fixtures.resample_oracle,"event_oracles":event_results,"chunk_oracles":chunk_results,"provider":"CPU","open":["production decode/resample and chunk runtime integration","real audio/chunk parity","annotated accuracy","production integration"]}),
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

#[cfg(test)]
mod source_rate_tests {
    use super::*;
    #[test]
    fn malformed_rate_and_large_files_are_rejected_before_fixture_io() {
        let file = || FixtureFile {
            file: "missing".into(),
            sha256: String::new(),
        };
        let mut encoded = EncodedFile {
            channels: 2,
            sample_rate: u32::MAX,
            samples: 10_000_000_000,
            resampled: Some(file()),
            decoded: file(),
            mean: file(),
            file: file(),
            bytes: 20_000_000_000,
        };
        assert!(validate_encoded_source("generated-mp3-stereo-48000", &encoded, true).is_err());
        encoded.sample_rate = 48000;
        encoded.samples = 48000 * 8;
        assert!(validate_encoded_source("generated-mp3-stereo-48000", &encoded, true).is_err());
        encoded.bytes = 100000;
        assert_eq!(
            validate_encoded_source("generated-mp3-stereo-48000", &encoded, true).unwrap(),
            2
        );
        assert!(validate_encoded_source("generated-mp3-stereo-44100", &encoded, true).is_err());
    }
    #[test]
    fn arbitrary_replacement_case_is_not_a_mandatory_oracle() {
        let case = Case {
            name: "replacement".into(),
            frames: 128,
            files: BTreeMap::new(),
            event_counts: [0, 0],
            waveform: None,
        };
        assert!(validate_model_cases(&[case]).is_err());
    }
}
