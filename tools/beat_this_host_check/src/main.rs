//! Generated-fixture process -> typed response -> guarded proposal integration.
//! Refuses existing output directories and never accepts an owner library path.
mod decoder;
mod native_decode;
#[allow(dead_code)] // Shared fixture adapter also exposes the checker's vector oracle API.
#[path = "../../beat_this_ort_check/src/native_hq.rs"]
mod native_hq;
mod process;
use amp_core::{
    Preparation, beat_worker_protocol as wire,
    coordination::{Claimed, Lease},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};
type Result<T> = std::result::Result<T, String>;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}
fn read(path: &Path, maximum: usize) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Fixture input cannot be a reparse point".into());
        }
    }
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > maximum as u64 {
        return Err("Fixture input type/size differs".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > maximum {
        return Err("Fixture input grew beyond its bound".into());
    }
    Ok(bytes)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    source: String,
    source_sha256: String,
    duration: f64,
    frames: usize,
    chunks: usize,
    beats: Vec<f64>,
    downbeats: Vec<f64>,
    #[serde(default)]
    native_rate: Option<u32>,
    #[serde(default)]
    native_channels: Option<usize>,
    #[serde(default)]
    reference: Option<Reference>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    file: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Oracles {
    protocol: u32,
    model_sha256: String,
    checkpoint_sha256: String,
    cases: Vec<Case>,
}
struct Arguments {
    worker: PathBuf,
    worker_sha: String,
    manifest: PathBuf,
    pack_sha: String,
    oracles: PathBuf,
    output: PathBuf,
    decoder: Option<decoder::Decoder>,
}
fn arguments() -> Result<Arguments> {
    let mut args = std::env::args_os().skip(1);
    let mut get = || {
        args.next()
            .ok_or("Expected WORKER WORKER_SHA MANIFEST PACK_SHA ORACLES NEW_OUTPUT".to_string())
    };
    let mut value = Arguments {
        worker: get()?.into(),
        worker_sha: get()?
            .into_string()
            .map_err(|_| "Worker SHA is not Unicode")?,
        manifest: get()?.into(),
        pack_sha: get()?
            .into_string()
            .map_err(|_| "Pack SHA is not Unicode")?,
        oracles: get()?.into(),
        output: get()?.into(),
        decoder: None,
    };
    if let Some(ffmpeg) = args.next() {
        let mut get = || {
            args.next()
                .ok_or("Decoder requires FFMPEG FFMPEG_SHA FFPROBE FFPROBE_SHA".to_string())
        };
        let ffmpeg_sha = get()?
            .into_string()
            .map_err(|_| "Decoder SHA256 is not Unicode")?;
        let ffprobe = get()?.into();
        let ffprobe_sha = get()?
            .into_string()
            .map_err(|_| "Probe SHA256 is not Unicode")?;
        value.decoder = Some(decoder::Decoder {
            ffmpeg: decoder::Tool::selected(ffmpeg.into(), ffmpeg_sha)?,
            ffprobe: decoder::Tool::selected(ffprobe, ffprobe_sha)?,
            native: None,
        });
        if let Some(mode) = args.next() {
            if mode != "--native-hq" {
                return Err("Expected --native-hq LIB LIB_SHA ABI_JSON".into());
            }
            let mut get = || args.next().ok_or("Native HQ requires LIB LIB_SHA ABI_JSON");
            let library = PathBuf::from(get()?);
            let sha = get()?
                .into_string()
                .map_err(|_| "Native SHA is not Unicode")?;
            if !library.is_absolute() || !digest(&sha) {
                return Err("Native library requires an absolute path and SHA256".into());
            }
            let abi: Value = serde_json::from_slice(&read(&PathBuf::from(get()?), 16384)?)
                .map_err(|e| e.to_string())?;
            let native =
                native_hq::Native::load(&library, &sha, &abi).map_err(|e| e.to_string())?;
            value.decoder.as_mut().ok_or("Decoder missing")?.native =
                Some(native_decode::Selected {
                    library,
                    sha,
                    abi,
                    native,
                });
        }
    }
    if args.next().is_some() {
        return Err("Unexpected fixture argument".into());
    }
    Ok(value)
}
fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing manifest field {key}"))
}
fn relative(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value.is_ascii()
        && !value.contains(['\\', ':'])
        && value
            .split('/')
            .all(|v| !v.is_empty() && v != "." && v != "..")
        && Path::new(value)
            .components()
            .all(|v| matches!(v, Component::Normal(_)))
}
fn selected(args: &Arguments) -> Result<Value> {
    if !args.worker.is_absolute()
        || !args.manifest.is_absolute()
        || !digest(&args.worker_sha)
        || !digest(&args.pack_sha)
    {
        return Err("Explicit absolute worker/manifest paths and hashes required".into());
    }
    let bytes = read(&args.manifest, 65536)?;
    if hash(&bytes) != args.pack_sha {
        return Err("Pinned manifest differs".into());
    }
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if manifest["protocol"] != 1
        || manifest["provider"] != "cpu"
        || manifest["arch"] != "x86_64"
        || manifest["runtime_version"] != "1.22.1"
        || manifest["os"] != if cfg!(windows) { "windows" } else { "linux" }
    {
        return Err("Fixture manifest capabilities differ".into());
    }
    let declared = field(&manifest["worker"], "file")?;
    if !relative(declared) || field(&manifest["worker"], "sha256")? != args.worker_sha {
        return Err("Manifest worker identity differs".into());
    }
    let parent = args.manifest.parent().ok_or("Manifest parent missing")?;
    if parent
        .join(declared)
        .canonicalize()
        .map_err(|e| e.to_string())?
        != args.worker.canonicalize().map_err(|e| e.to_string())?
    {
        return Err("Selected executable is not the manifest worker".into());
    }
    let worker = read(&args.worker, 32 * 1024 * 1024)?;
    if hash(&worker) != args.worker_sha
        || manifest["worker"]["bytes"].as_u64() != Some(worker.len() as u64)
    {
        return Err("Worker changed before launch".into());
    }
    for key in ["model", "runtime"] {
        if !digest(field(&manifest[key], "sha256")?) {
            return Err("Invalid pinned model/runtime identity".into());
        }
    }
    Ok(manifest)
}
fn compare(actual: &[f64], expected: &[f64]) -> Result<f64> {
    if actual.is_empty()
        || actual.len() != expected.len()
        || expected.iter().any(|v| !v.is_finite())
    {
        return Err("Host/reference event counts differ".into());
    }
    let error = actual
        .iter()
        .zip(expected)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max);
    if error > 0.01 {
        return Err("Host/reference event timing differs".into());
    }
    Ok(error * 1000.)
}
async fn verify(args: Arguments) -> Result<Value> {
    let manifest = selected(&args)?;
    let oracles: Oracles =
        serde_json::from_slice(&read(&args.oracles, 65536)?).map_err(|e| e.to_string())?;
    let names: BTreeSet<_> = oracles.cases.iter().map(|v| v.name.as_str()).collect();
    let mut mandatory = BTreeSet::from([
        "generated-pcm16-mono",
        "generated-pcm16-stereo",
        "generated-pcm16-whole",
        "generated-float32-mono",
        "generated-float32-stereo",
    ]);
    if args.decoder.is_some() {
        mandatory.extend([
            "generated-mp3-stereo",
            "generated-mp3-stereo-44100",
            "generated-mp3-stereo-48000",
            "generated-mp3-whole-48000",
        ]);
    }
    if oracles.protocol != if args.decoder.is_some() { 2 } else { 1 }
        || names != mandatory
        || oracles.cases.len() != mandatory.len()
        || oracles.model_sha256 != field(&manifest["model"], "sha256")?
        || oracles.checkpoint_sha256 != field(&manifest, "checkpoint_sha256")?
    {
        return Err("Mandatory pinned worker/decoder oracles differ".into());
    }
    fs::create_dir(&args.output).map_err(|e| e.to_string())?;
    let mut reports = Vec::new();
    for case in oracles.cases {
        let compressed = case.name.starts_with("generated-mp3-");
        let extension = if compressed { "mp3" } else { "wav" };
        if case.source != format!("{}.{extension}", case.name)
            || !digest(&case.source_sha256)
            || !case.duration.is_finite()
            || !(0. ..600.).contains(&case.duration)
        {
            return Err("Generated source descriptor differs".into());
        }
        let source = args
            .oracles
            .parent()
            .ok_or("Oracle parent missing")?
            .join(&case.source);
        let bytes = read(&source, 30_000 * 441 * 8 + 65536)?;
        if hash(&bytes) != case.source_sha256 {
            return Err("Generated source hash differs".into());
        }
        let root = tempfile::Builder::new()
            .prefix("amp-beat-host-")
            .tempdir_in(&args.output)
            .map_err(|e| e.to_string())?;
        let relative = Path::new(if compressed { "song.mp3" } else { "song.wav" });
        let audio = root.path().join(relative);
        fs::write(&audio, &bytes).map_err(|e| e.to_string())?;
        drop(bytes);
        let mut original = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.1),
            cue_in: 1.,
            source_sha256: Some(case.source_sha256.clone()),
            ..Default::default()
        };
        original.manual_cues.push(amp_core::preparation::Cue {
            id: "kept".into(),
            label: "Owner cue".into(),
            seconds: 2.,
            kind: "hotcue".into(),
            number: Some(1),
            ..Default::default()
        });
        original
            .extensions
            .insert("grid_reviewed".into(), json!(true));
        original.extensions.insert(
            "regions".into(),
            json!([{"name":"Kept region","start":1.,"end":3.}]),
        );
        amp_core::preparation::save(root.path(), relative, &original)?;
        let (base, revision) = amp_core::preparation::load_with_revision(&audio)?;
        let lease = match Lease::claim(
            root.path(),
            relative,
            "structure-proposal-1",
            "beat-host-fixture",
            Duration::from_secs(300),
        )? {
            Claimed::Owned(lease) => lease,
            _ => return Err("Owned fixture lease unavailable".into()),
        };
        let (_control, mut stop) = process::cancellation();
        let snapshot = if compressed {
            let expected_rate = match case.name.as_str() {
                "generated-mp3-stereo" => 22050,
                "generated-mp3-stereo-44100" => 44100,
                "generated-mp3-stereo-48000" | "generated-mp3-whole-48000" => 48000,
                _ => return Err("Unknown compressed oracle".into()),
            };
            if case.native_rate != Some(expected_rate) || case.native_channels != Some(2) {
                return Err("Independent compressed source geometry differs".into());
            }
            let decoder = args
                .decoder
                .as_ref()
                .ok_or("Explicit decoder selection missing")?;
            let value = decoder
                .prepare(
                    &audio.canonicalize().map_err(|e| e.to_string())?,
                    &case.source_sha256,
                    expected_rate,
                    2,
                    &args.output,
                    &mut stop,
                )
                .await?;
            let reference = case
                .reference
                .as_ref()
                .ok_or("Independent decoded float reference missing")?;
            if reference.file != format!("{}.host-reference.f32", case.name)
                || !digest(&reference.sha256)
            {
                return Err("Decoded reference identity differs".into());
            }
            let expected = read(&source.with_file_name(&reference.file), 30_000 * 441 * 4)?;
            if hash(&expected) != reference.sha256 || expected.len() != value.samples * 4 {
                return Err("Decoded reference checksum or length differs".into());
            }
            let actual = read(value.file.path(), 30_000 * 441 * 4 + 44)?;
            let actual = actual.get(44..).ok_or("Decoded snapshot header missing")?;
            if actual.len() != expected.len()
                || actual
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(expected.as_chunks::<4>().0)
                    .any(|(a, b)| {
                        let a = f32::from_le_bytes(*a);
                        let b = f32::from_le_bytes(*b);
                        !a.is_finite() || !b.is_finite() || (a - b).abs() > 1e-6
                    })
            {
                return Err(
                    "Rust decoder/model-input waveform differs from independent reference".into(),
                );
            }
            Some(value)
        } else {
            if case.reference.is_some()
                || case.native_rate.is_some()
                || case.native_channels.is_some()
            {
                return Err("WAV fixture cannot substitute decoder metadata".into());
            }
            None
        };
        let worker_source = snapshot.as_ref().map_or(audio.as_path(), |v| v.file.path());
        let worker_sha = snapshot
            .as_ref()
            .map_or(case.source_sha256.clone(), |v| v.sha256.clone());
        let job = amp_core::coordination::token().replace('-', "");
        let base_hash = hash(revision.as_deref().unwrap_or_default());
        let request = json!({"protocol":1,"operation":"beat-events","job_id":job,"source_file":worker_source.canonicalize().map_err(|e|e.to_string())?,"source_sha256":worker_sha,"pack_sha256":args.pack_sha,"base_revision_sha256":base_hash});
        let input = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        let mut command = tokio::process::Command::new(&args.worker);
        command.arg(&args.manifest).arg(&args.pack_sha);
        let response = process::run(command, &input, &mut stop, Duration::from_secs(130)).await?;
        let expected = wire::Expected {
            job: wire::JobIdentity {
                job_id: job.clone(),
                source_sha256: worker_sha,
                pack_sha256: args.pack_sha.clone(),
                base_revision_sha256: base_hash,
            },
            model: wire::ModelIdentity {
                model_sha256: oracles.model_sha256.clone(),
                runtime_sha256: field(&manifest["runtime"], "sha256")?.into(),
            },
            samples: (case.duration * 22050.).round() as usize,
            channels: if !compressed && case.name.ends_with("-stereo") {
                2
            } else {
                1
            },
            memory_limit: if cfg!(windows) {
                wire::MemoryLimit::WindowsJobCommit
            } else {
                wire::MemoryLimit::LinuxAddressSpace
            },
        };
        let validated = wire::validate(&response, &expected)?;
        let errors = [
            compare(validated.beats(), &case.beats)?,
            compare(validated.downbeats(), &case.downbeats)?,
        ];
        let proposal = validated.proposal()?;
        if proposal["frames"].as_u64() != Some(case.frames as u64)
            || proposal["chunks"].as_u64() != Some(case.chunks as u64)
        {
            return Err("Host/oracle geometry differs".into());
        }
        let mut candidate = base.clone();
        // Keep the existing reviewed grid flags tied to its existing scalar BPM.
        // The new estimate is inside the explicitly unreviewed alternative grid.
        candidate
            .extensions
            .insert("structure_grid".into(), proposal.clone());
        if let Some(decoded) = &snapshot {
            candidate.extensions.insert(
                "structure_preprocessing".into(),
                json!({
                    "engine":decoded.provenance["recipe"],"original_source_sha256":case.source_sha256,
                    "native_rate":decoded.native_rate,"native_channels":decoded.native_channels,
                    "worker_input_sha256":decoded.sha256,"worker_samples":decoded.samples,"decoder":decoded.provenance
                }),
            );
        }
        let preprocessing = candidate.extensions.get("structure_preprocessing").cloned();
        amp_core::preparation::publish_proposal_claimed_cancellable(
            root.path(),
            relative,
            &candidate,
            revision.as_deref(),
            &lease,
            &stop.flag,
        )?;
        let mut saved = amp_core::preparation::load(&audio)?;
        let proposals = saved
            .extensions
            .remove("analysis_proposals")
            .ok_or("Host proposal missing")?;
        saved.extensions.remove("analysis_recommendation");
        saved.extensions.remove("_amp_sync");
        let mut unchanged = base;
        unchanged.extensions.remove("_amp_sync");
        let records = proposals.as_object().ok_or("Proposal map differs")?;
        if saved != unchanged
            || records.len() != 1
            || amp_core::preparation::fingerprint(&audio)? != case.source_sha256
        {
            return Err("Host changed active preparation or generated audio".into());
        }
        let record = records.values().next().ok_or("Proposal record missing")?;
        if record["analysis_type"] != "structure-proposal-1"
            || record["proposal"]["structure_grid"] != proposal
            || preprocessing
                .as_ref()
                .is_some_and(|value| record["proposal"]["structure_preprocessing"] != *value)
        {
            return Err("Published proposal attribution differs".into());
        }
        reports.push(json!({"case":case.name,"job_id":job,"max_event_error_ms":errors,"active_preparation_unchanged":true,"audio_unchanged":true,"proposal_count":1,"preprocessing":preprocessing,"result":proposal}));
        drop(snapshot);
        root.close()
            .map_err(|e| format!("Owned fixture cleanup failed: {e}"))?;
        if hash(&read(&source, 30_000 * 441 * 8 + 65536)?) != case.source_sha256 {
            return Err("Original generated source changed".into());
        }
    }
    let report = json!({"status":"passed","scope":"generated WAV and explicit HQ MP3 process -> typed response -> reviewed proposal fixture, not installed/real-song accuracy","worker_sha256":args.worker_sha,"pack_sha256":args.pack_sha,"cases":reports,"owner_media_touched":false});
    let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("Host receipt exceeds its bound".into());
    }
    fs::write(args.output.join("host-report.json"), bytes).map_err(|e| e.to_string())?;
    Ok(
        json!({"status":"passed","cases":reports.len(),"report":args.output.join("host-report.json")}),
    )
}
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let result = match arguments() {
        Ok(args) => verify(args).await,
        Err(error) => Err(error),
    };
    match result {
        Ok(value) => println!("{value}"),
        Err(error) => {
            eprintln!("AMP beat host fixture: {error}");
            std::process::exit(1);
        }
    }
}
