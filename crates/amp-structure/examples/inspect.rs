//! Read-only pack inspection for builders and diagnostics. Never runs inference.
use std::path::PathBuf;
fn main() {
    if let Err(error) = run() {
        eprintln!("AMP structure pack: {error}");
        std::process::exit(1);
    }
}
fn run() -> amp_structure::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("Expected MANIFEST SHA256")?);
    let sha = args
        .next()
        .ok_or("Expected manifest SHA256")?
        .into_string()
        .map_err(|_| "SHA256 is not Unicode")?;
    if args.next().is_some() {
        return Err("Unexpected inspection argument".into());
    }
    let index = amp_structure::pack::inspect(&path, &sha)?;
    let manifest = index.manifest();
    let assets: Vec<_> = [&manifest.worker, &manifest.model, &manifest.runtime]
        .into_iter()
        .chain(&manifest.notices)
        .map(|a| serde_json::json!({"file":a.file,"bytes":a.bytes,"sha256":a.sha256}))
        .collect();
    let notices: Vec<_> = manifest.notices.iter().map(|a| a.sha256.as_str()).collect();
    println!(
        "{}",
        serde_json::json!({"schema":1,"os":manifest.os,"arch":manifest.arch,"checkpoint_sha256":manifest.checkpoint_sha256,
        "runtime_version":manifest.runtime_version,"runtime_sha256":manifest.runtime.sha256,"notice_sha256":notices,"worker_file":manifest.worker.file,"worker_sha256":manifest.worker.sha256,"model_sha256":manifest.model.sha256,"assets":assets})
    );
    Ok(())
}
