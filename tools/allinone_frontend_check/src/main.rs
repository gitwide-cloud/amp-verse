use amp_allinone_frontend_check::{BANDS, HOP, MAX_SAMPLES, spectrogram};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: amp-allinone-frontend-check mono44100.f32le new-features.f32le".into());
    }
    let mut bytes = Vec::new();
    File::open(Path::new(&args[0]))
        .map_err(|e| e.to_string())?
        .take((MAX_SAMPLES * 4 + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_SAMPLES * 4 || !bytes.len().is_multiple_of(4) {
        return Err("Input is oversized or not raw little-endian float32 mono44100Hz".into());
    }
    let samples: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    let features = spectrogram(&samples)?;
    let mut output = File::create_new(Path::new(&args[1])).map_err(|e| e.to_string())?;
    // Buffer the small bounded feature file; avoid one network write per float.
    let encoded: Vec<u8> = features.iter().flat_map(|v| v.to_le_bytes()).collect();
    output.write_all(&encoded).map_err(|e| e.to_string())?;
    output.sync_all().map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::json!({"samples":samples.len(),"frames":samples.len().div_ceil(HOP),
        "bands":BANDS,"input_sha256":format!("{:x}",Sha256::digest(&bytes)),
        "output_sha256":format!("{:x}",Sha256::digest(&encoded))})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
