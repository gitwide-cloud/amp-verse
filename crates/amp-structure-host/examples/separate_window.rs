//! Explicit disposable-window diagnostic. No music discovery or preparation publication.
use amp_structure_host::{
    decoder::Tool,
    process,
    separator::{Admission, Separator},
    stem_window::Request,
};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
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
    let mut bytes = Vec::new();
    std::fs::File::open(pcm)
        .map_err(|e| e.to_string())?
        .take((amp_structure_host::stem_window::MAX_FRAMES * 8 + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if digest(&bytes) != args[7]
        || !bytes.len().is_multiple_of(8)
        || bytes.len() > amp_structure_host::stem_window::MAX_FRAMES * 8
    {
        return Err("PCM identity or shape differs".into());
    }
    let samples: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    let request = Request::new(&args[8], &samples)?;
    let output = Path::new(&args[9]);
    if !output.is_absolute() || output.try_exists().map_err(|e| e.to_string())? {
        return Err("Choose a new absolute output directory".into());
    }
    amp_structure::pack::original_path(output.parent().ok_or("Output parent missing")?)
        .map_err(|e| e.to_string())?;
    let mut admission = Admission::acquire()?;
    let (_control, mut stop) = process::cancellation();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let result =
        runtime.block_on(separator.separate(&bundle, &request, &mut admission, &mut stop))?;
    if digest(
        &amp_structure::pack::bounded(pcm, amp_structure_host::stem_window::MAX_FRAMES * 8)
            .map_err(|e| e.to_string())?,
    ) != args[7]
    {
        return Err("PCM changed during native separation".into());
    }
    std::fs::create_dir(output).map_err(|e| e.to_string())?;
    let peak = result.peak_rss_bytes;
    let seconds = result.inference_seconds;
    let mut files = Vec::new();
    for (name, part) in ["bass", "drums", "other", "vocals"]
        .into_iter()
        .zip(result.into_feature_order())
    {
        let data: Vec<_> = part.into_iter().flat_map(f32::to_le_bytes).collect();
        let file = format!("{name}.f32");
        let mut target =
            std::fs::File::create_new(output.join(&file)).map_err(|e| e.to_string())?;
        target.write_all(&data).map_err(|e| e.to_string())?;
        target.sync_all().map_err(|e| e.to_string())?;
        files.push(serde_json::json!({"file":file,"bytes":data.len(),"sha256":digest(&data)}));
    }
    println!(
        "{}",
        serde_json::json!({"status":"passed","job_id":args[8],"frames":request.frames(),"source_sha256":args[7],"worker_sha256":args[3],"model_sha256":args[5],"runtime_sha256":bundle.worker().manifest().runtime.sha256,"parts":files,"peak_worker_rss_bytes":peak,"inference_seconds":seconds,"source_unchanged":true,"preparation_written":false})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("Section separator: {error}");
        std::process::exit(1);
    }
}
