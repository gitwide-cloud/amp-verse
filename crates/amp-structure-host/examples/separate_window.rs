//! Explicit disposable PCM diagnostic. No music discovery or preparation publication.
use amp_structure_host::{
    decoder::{Decoder, Tool},
    process, section_decode, section_inference, section_job,
    section_stems::{self, Pcm},
    separator::{Admission, Separator},
};
use std::{
    io::Write,
    path::{Path, PathBuf},
};
fn run() -> Result<(), String> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let proposal = args.first().is_some_and(|arg| arg == "--proposal");
    if proposal {
        args.remove(0);
    }
    let classify = args.first().is_some_and(|arg| arg == "--classify");
    if classify {
        args.remove(0);
    }
    let decoder = if args.first().is_some_and(|arg| arg == "--mp3") {
        if args.len() < 5 {
            return Err("Expected --mp3 FFMPEG SHA FFPROBE SHA".into());
        }
        let decoder = Decoder {
            ffmpeg: Tool::selected(PathBuf::from(&args[1]), args[2].clone())?,
            ffprobe: Tool::selected(PathBuf::from(&args[3]), args[4].clone())?,
            native: None,
        };
        args.drain(0..5);
        Some(decoder)
    } else {
        None
    };
    if args.len() != 10 {
        return Err(
            "Expected HEADER PIN WORKER SHA MODEL SHA PCM SHA JOB NEW_OUTPUT_DIRECTORY".into(),
        );
    }
    let bundle = amp_structure::section_bundle::inspect(Path::new(&args[0]), &args[1])
        .map_err(|e| e.to_string())?;
    let separator = Separator::selected(
        Tool::selected(PathBuf::from(&args[2]), args[3].clone())?,
        Tool::selected(PathBuf::from(&args[4]), args[5].clone())?,
    )?;
    let pcm = Path::new(&args[6]);
    amp_structure::pack::original_path(pcm).map_err(|e| e.to_string())?;
    let output = Path::new(&args[9]);
    if !output.is_absolute() || output.try_exists().map_err(|e| e.to_string())? {
        return Err("Choose a new absolute output directory".into());
    }
    amp_structure::pack::original_path(output.parent().ok_or("Output parent missing")?)
        .map_err(|e| e.to_string())?;
    let (_control, mut stop) = process::cancellation();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    if proposal {
        let decoder = decoder
            .as_ref()
            .ok_or("A complete proposal requires explicit MP3 tools")?;
        let job = amp_structure_host::job::Job {
            source: pcm.to_owned(),
            source_sha256: args[7].clone(),
            base_revision_sha256: "0".repeat(64),
            job_id: args[8].clone(),
        };
        let result = runtime.block_on(section_job::analyze(
            &bundle,
            decoder,
            &separator,
            &job,
            output.parent().ok_or("Output parent missing")?,
            &[],
            &mut stop,
        ))?;
        std::fs::create_dir(output).map_err(|e| e.to_string())?;
        let mut target =
            std::fs::File::create_new(output.join("proposal.json")).map_err(|e| e.to_string())?;
        target
            .write_all(&serde_json::to_vec(result.proposal()).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        target.sync_all().map_err(|e| e.to_string())?;
        println!(
            "{}",
            serde_json::json!({"status":"passed","proposal":result.proposal(),"preparation_written":false})
        );
        return Ok(());
    }
    let mut admission = Admission::acquire()?;
    let decoded = if let Some(decoder) = decoder.as_ref() {
        Some(runtime.block_on(section_decode::prepare(
            decoder,
            pcm,
            &args[7],
            output.parent().ok_or("Output parent missing")?,
            &mut admission,
            &mut stop,
        ))?)
    } else {
        None
    };
    let raw = if decoded.is_none() {
        let bytes = std::fs::metadata(pcm).map_err(|e| e.to_string())?.len();
        if !bytes.is_multiple_of(8)
            || bytes > (amp_structure_host::section_audio::MAX_SAMPLES * 8) as u64
        {
            return Err("PCM shape or complete-song bound differs".into());
        }
        Some(Pcm::selected(
            pcm.to_owned(),
            args[7].clone(),
            (bytes / 8) as usize,
        )?)
    } else {
        None
    };
    let snapshot = decoded
        .as_ref()
        .map(|value| &value.pcm)
        .or(raw.as_ref())
        .ok_or("PCM snapshot missing")?;
    let result = runtime.block_on(section_stems::separate(
        &bundle,
        &separator,
        snapshot,
        output.parent().ok_or("Output parent missing")?,
        &mut admission,
        &mut stop,
    ))?;
    let logits = if classify {
        Some(runtime.block_on(section_inference::classify(
            &bundle,
            &result,
            &section_inference::Identity {
                job_id: args[8].clone(),
                source_sha256: args[7].clone(),
                base_revision_sha256: "0".repeat(64),
            },
            &mut admission,
            &mut stop,
        ))?)
    } else {
        None
    };
    std::fs::create_dir(output).map_err(|e| e.to_string())?;
    let peak = result.peak_worker_rss_bytes;
    let seconds = result.inference_seconds;
    let mut files = Vec::new();
    for asset in &result.assets {
        let file = &asset.file;
        amp_structure::pack::asset(result.directory(), asset, result.frames * 4)
            .map_err(|e| e.to_string())?;
        let mut target = std::fs::File::create_new(output.join(file)).map_err(|e| e.to_string())?;
        let mut source =
            std::fs::File::open(result.directory().join(file)).map_err(|e| e.to_string())?;
        let copied = std::io::copy(&mut source, &mut target).map_err(|e| e.to_string())?;
        if copied != asset.bytes as u64 {
            return Err("Stem export length differs".into());
        }
        target.sync_all().map_err(|e| e.to_string())?;
        files.push(serde_json::json!({"file":file,"bytes":asset.bytes,"sha256":asset.sha256}));
    }
    let classification = if let Some(logits) = logits {
        let sections = logits.sections(&[])?;
        let data: Vec<_> = logits
            .values
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut target = std::fs::File::create_new(output.join("section-logits.f32"))
            .map_err(|e| e.to_string())?;
        target.write_all(&data).map_err(|e| e.to_string())?;
        target.sync_all().map_err(|e| e.to_string())?;
        serde_json::json!({"frames":logits.frames,"features":logits.features_receipt,"inference":logits.inference_receipt,"sections":sections})
    } else {
        serde_json::Value::Null
    };
    println!(
        "{}",
        serde_json::json!({"status":"passed","job_id":args[8],"frames":result.frames,"windows":result.windows,"source_sha256":args[7],"worker_sha256":args[3],"model_sha256":args[5],"runtime_sha256":bundle.worker().manifest().runtime.sha256,"parts":files,"peak_worker_rss_bytes":peak,"inference_seconds":seconds,"classification":classification,"decode":decoded.as_ref().map(|value|&value.provenance),"source_unchanged":true,"preparation_written":false})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Section separator: {error}");
        std::process::exit(1);
    }
}
