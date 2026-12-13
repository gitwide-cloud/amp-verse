//! Explicit local install/rollback diagnostic. Never runs a model or opens music.
#[cfg(feature = "installation")]
use std::path::PathBuf;
fn main() {
    if let Err(error) = run() {
        eprintln!("AMP model store: {error}");
        std::process::exit(1);
    }
}
#[cfg(feature = "installation")]
fn run() -> amp_structure::Result<()> {
    let values: Vec<_> = std::env::args_os().skip(1).collect();
    let action = values
        .get(1)
        .and_then(|s| s.to_str())
        .ok_or("Expected action")?;
    if !["install", "inspect", "rollback"].contains(&action)
        || values.len() != if action == "install" { 4 } else { 2 }
    {
        return Err("Expected STORE install ARCHIVE SHA256, or STORE inspect/rollback".into());
    }
    let mut args = values.into_iter();
    let root = PathBuf::from(
        args.next()
            .ok_or("Expected STORE ACTION [ARCHIVE SHA256]")?,
    );
    let action = args
        .next()
        .ok_or("Expected action")?
        .into_string()
        .map_err(|_| "Invalid action")?;
    let store = amp_structure::store::Store::open(&root)?;
    let bundle = match action.as_str() {
        "install" => {
            let archive = PathBuf::from(args.next().ok_or("Expected archive")?);
            let sha = args
                .next()
                .ok_or("Expected SHA256")?
                .into_string()
                .map_err(|_| "Invalid SHA256")?;
            store.install_sections(&archive, &sha)?
        }
        "rollback" => store.rollback_sections()?,
        "inspect" => store.selected_sections()?.ok_or("No model installed")?,
        _ => return Err("Unknown action".into()),
    };
    if args.next().is_some() {
        return Err("Unexpected model-store argument".into());
    }
    println!(
        "{}",
        serde_json::json!({"status":"passed","version":bundle.version(),"worker_sha256":bundle.worker().manifest().worker.sha256,"runtime_sha256":bundle.worker().manifest().runtime.sha256,"qualified_frames":bundle.qualified_frames(),"loaded":false})
    );
    Ok(())
}
#[cfg(not(feature = "installation"))]
fn run() -> amp_structure::Result<()> {
    Err("Enable the installation feature".into())
}
