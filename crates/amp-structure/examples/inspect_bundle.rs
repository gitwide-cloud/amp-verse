//! Inspect a staged optional model bundle without executing its components.
use std::path::PathBuf;
fn main() {
    if let Err(error) = run() {
        eprintln!("AMP structure bundle: {error}");
        std::process::exit(1);
    }
}
fn run() -> amp_structure::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("Expected HEADER SHA256")?);
    let sha = args
        .next()
        .ok_or("Expected header SHA256")?
        .into_string()
        .map_err(|_| "SHA256 is not Unicode")?;
    if args.next().is_some() {
        return Err("Unexpected bundle argument".into());
    }
    let bundle = amp_structure::bundle::inspect(&path, &sha)?;
    println!(
        "{}",
        serde_json::json!({"status":"passed","version":bundle.version(),"worker_sha256":bundle.worker().manifest().worker.sha256,"native_sha256":bundle.native().sha256(),"loaded":false})
    );
    Ok(())
}
