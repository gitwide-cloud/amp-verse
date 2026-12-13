//! Explicit local single-MP3 qualification. Prints a proposal, writes no preparation.
use amp_structure_host::{
    decoder::{Decoder, Tool},
    job::{self, Job},
    process,
};
use std::path::PathBuf;
fn main() {
    if let Err(error) = run() {
        eprintln!("AMP beat proposal: {error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 8 {
        return Err(
            "Expected HEADER PIN SOURCE SOURCE_SHA FFMPEG FFMPEG_SHA FFPROBE FFPROBE_SHA".into(),
        );
    }
    let bundle = amp_structure::bundle::inspect(&PathBuf::from(&args[0]), &args[1])
        .map_err(|e| e.to_string())?;
    let decoder = Decoder {
        ffmpeg: Tool::selected(PathBuf::from(&args[4]), args[5].clone())?,
        ffprobe: Tool::selected(PathBuf::from(&args[6]), args[7].clone())?,
        native: None,
    };
    let job = Job {
        source: PathBuf::from(&args[2]),
        source_sha256: args[3].clone(),
        base_revision_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            .into(),
        job_id: amp_core::coordination::token().replace('-', ""),
    };
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (_control, mut stop) = process::cancellation();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let result = runtime.block_on(job::analyze(
        &bundle,
        decoder,
        &job,
        scratch.path(),
        &mut stop,
    ))?;
    println!(
        "{}",
        serde_json::json!({"status":"passed","grid":result.grid.proposal()?,"preprocessing":result.preprocessing,"preparation_written":false})
    );
    Ok(())
}
