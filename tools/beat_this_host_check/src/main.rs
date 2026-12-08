//! Generated-fixture process -> typed response -> guarded proposal integration.
//! Refuses existing output directories and never accepts an owner library path.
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
}
fn arguments() -> Result<Arguments> {
    let mut args = std::env::args_os().skip(1);
    let mut get = || {
        args.next()
            .ok_or("Expected WORKER WORKER_SHA MANIFEST PACK_SHA ORACLES NEW_OUTPUT".to_string())
    };
    let value = Arguments {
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
    };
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
    if oracles.protocol != 1
        || names
            != BTreeSet::from([
                "generated-pcm16-mono",
                "generated-pcm16-stereo",
                "generated-pcm16-whole",
                "generated-float32-mono",
                "generated-float32-stereo",
            ])
        || oracles.cases.len() != 5
        || oracles.model_sha256 != field(&manifest["model"], "sha256")?
        || oracles.checkpoint_sha256 != field(&manifest, "checkpoint_sha256")?
    {
        return Err("Mandatory pinned worker oracles differ".into());
    }
    fs::create_dir(&args.output).map_err(|e| e.to_string())?;
    let mut reports = Vec::new();
    for case in oracles.cases {
        if case.source != format!("{}.wav", case.name)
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
        let relative = Path::new("song.wav");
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
            Duration::from_secs(180),
        )? {
            Claimed::Owned(lease) => lease,
            _ => return Err("Owned fixture lease unavailable".into()),
        };
        let job = amp_core::coordination::token().replace('-', "");
        let base_hash = hash(revision.as_deref().unwrap_or_default());
        let request = json!({"protocol":1,"operation":"beat-events","job_id":job,"source_file":audio.canonicalize().map_err(|e|e.to_string())?,"source_sha256":case.source_sha256,"pack_sha256":args.pack_sha,"base_revision_sha256":base_hash});
        let input = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        let (_control, mut stop) = process::cancellation();
        let mut command = tokio::process::Command::new(&args.worker);
        command.arg(&args.manifest).arg(&args.pack_sha);
        let response = process::run(command, &input, &mut stop, Duration::from_secs(130)).await?;
        let expected = wire::Expected {
            job: wire::JobIdentity {
                job_id: job.clone(),
                source_sha256: case.source_sha256.clone(),
                pack_sha256: args.pack_sha.clone(),
                base_revision_sha256: base_hash,
            },
            model: wire::ModelIdentity {
                model_sha256: oracles.model_sha256.clone(),
                runtime_sha256: field(&manifest["runtime"], "sha256")?.into(),
            },
            samples: (case.duration * 22050.).round() as usize,
            channels: if case.name.ends_with("-stereo") { 2 } else { 1 },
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
        {
            return Err("Published proposal attribution differs".into());
        }
        reports.push(json!({"case":case.name,"job_id":job,"max_event_error_ms":errors,"active_preparation_unchanged":true,"audio_unchanged":true,"proposal_count":1,"result":proposal}));
        root.close()
            .map_err(|e| format!("Owned fixture cleanup failed: {e}"))?;
        if hash(&read(&source, 30_000 * 441 * 8 + 65536)?) != case.source_sha256 {
            return Err("Original generated source changed".into());
        }
    }
    let report = json!({"status":"passed","scope":"generated native PCM16/float32 process -> typed response -> reviewed proposal fixture, not installed/real-song accuracy","worker_sha256":args.worker_sha,"pack_sha256":args.pack_sha,"cases":reports,"owner_media_touched":false});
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
