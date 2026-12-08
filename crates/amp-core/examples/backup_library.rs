//! Explicit metadata-only backup utility; source audio is never written.
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: backup_library <music-root> <backup-parent>".into());
    }
    let root = std::path::Path::new(&args[0])
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let parent = std::path::Path::new(&args[1]);
    let mut roots = std::collections::BTreeSet::from([root.clone()]);
    for source in amp_core::music_sources::list(&root)? {
        roots.insert(
            source
                .root
                .canonicalize()
                .map_err(|e| format!("Source unavailable; full backup not complete: {e}"))?,
        );
    }
    let mut receipts = Vec::new();
    for source in roots {
        let saved = amp_core::song_registry::backup_library(&source, parent, |done, total| {
            if done % 100 == 0 || done == total {
                eprintln!("Library metadata backup {done}/{total}");
            }
            Ok(())
        })?;
        println!(
            "Verified library metadata backup: {}\n{} files · {} bytes",
            saved.path.display(),
            saved.files,
            saved.bytes
        );
        receipts.push(serde_json::json!({"root":source,"backup":saved.path,"files":saved.files,"bytes":saved.bytes}));
    }
    let receipt = parent.join(format!(
        "full-library-{}.json",
        amp_core::coordination::token()
    ));
    std::fs::write(
        &receipt,
        serde_json::to_vec_pretty(&receipts).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!("Full backup receipt: {}", receipt.display());
    Ok(())
}
