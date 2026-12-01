use std::{io::Read, path::PathBuf};
fn main() {
    let result = (|| -> Result<(), String> {
        let path = PathBuf::from(
            std::env::args_os()
                .nth(1)
                .ok_or("Usage: amp-plugin-conformance plugin.json")?,
        );
        let mut bytes = Vec::new();
        std::fs::File::open(&path)
            .map_err(|e| e.to_string())?
            .take(amp_plugin::MAX_MANIFEST as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let manifest = amp_plugin::validate(&bytes)?;
        println!(
            "{} {}: compatible with host API {}",
            manifest.id,
            manifest.version,
            amp_plugin::HOST_API
        );
        Ok(())
    })();
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
