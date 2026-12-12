use ort::{
    execution_providers::CPUExecutionProvider, session::Session, tensor::TensorElementType,
    value::Tensor,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_FRAMES: usize = 32768;

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read_checked(path: &Path, expected: &str, maximum: usize) -> Result<Vec<u8>> {
    if !path.is_absolute()
        || !fs::symlink_metadata(path)?.file_type().is_file()
        || expected.len() != 64
        || !expected.bytes().all(|v| v.is_ascii_hexdigit())
    {
        return Err("Explicit absolute regular file and SHA-256 required".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take((maximum + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > maximum || digest(&bytes) != expected {
        return Err("Developer component size or SHA-256 differs".into());
    }
    Ok(bytes)
}
fn decode(bytes: &[u8], frames: usize) -> Result<Vec<f32>> {
    if !(1..=MAX_FRAMES).contains(&frames) || bytes.len() != 4 * frames * 81 * 4 {
        return Err("Expected bounded [1,4,frames,81] raw float32 input".into());
    }
    let values: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    if !values.iter().all(|v| v.is_finite()) {
        return Err("Input features must be finite".into());
    }
    Ok(values)
}
fn run() -> Result<serde_json::Value> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 8 {
        return Err("Usage: amp-allinone-ort-check MODEL MODEL_SHA RUNTIME RUNTIME_SHA INPUT INPUT_SHA FRAMES NEW_OUTPUT".into());
    }
    let model = read_checked(Path::new(&args[0]), &args[1], 16 * 1024 * 1024)?;
    let runtime = Path::new(&args[2]);
    drop(read_checked(runtime, &args[3], 128 * 1024 * 1024)?);
    let frames: usize = args[6].parse()?;
    if !(1..=MAX_FRAMES).contains(&frames) {
        return Err("Frame count exceeds developer proof bounds".into());
    }
    let input = read_checked(Path::new(&args[4]), &args[5], 4 * MAX_FRAMES * 81 * 4)?;
    let values = decode(&input, frames)?;
    let output = Path::new(&args[7]);
    if !output.is_absolute() || output.exists() {
        return Err("Choose a new absolute output file".into());
    }
    ort::init_from(runtime.to_str().ok_or("Runtime path is not Unicode")?)
        .with_name("AMP isolated section model proof")
        .commit()?;
    let started = Instant::now();
    let mut session = Session::builder()?
        .with_intra_threads(2)?
        .with_inter_threads(1)?
        .with_parallel_execution(false)?
        .with_memory_pattern(false)?
        .with_execution_providers([CPUExecutionProvider::default()
            .with_arena_allocator(false)
            .build()
            .error_on_failure()])?
        .commit_from_memory(&model)?;
    drop(model);
    if session.inputs.len() != 1
        || session.inputs[0].name != "spec"
        || session.inputs[0].input_type.tensor_type() != Some(TensorElementType::Float32)
        || !session.inputs[0]
            .input_type
            .tensor_shape()
            .is_some_and(|s| **s == [1, 4, -1, 81])
        || session.outputs.len() != 1
        || session.outputs[0].name != "logits"
        || session.outputs[0].output_type.tensor_type() != Some(TensorElementType::Float32)
    {
        return Err("Unexpected dynamic section-model contract".into());
    }
    let tensor = Tensor::from_array(([1usize, 4, frames, 81], values.into_boxed_slice()))?;
    let result = session.run(ort::inputs!["spec"=>tensor])?;
    let (shape, values) = result["logits"].try_extract_tensor::<f32>()?;
    if **shape != [1, frames as i64, 13] || !values.iter().all(|v| v.is_finite()) {
        return Err("Unexpected or nonfinite section-model output".into());
    }
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    drop(read_checked(runtime, &args[3], 128 * 1024 * 1024)?);
    let mut file = File::create_new(output)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(
        json!({"frames":frames,"shape":[1,frames,13],"model_sha256":args[1],
        "runtime_sha256":args[3],"input_sha256":digest(&input),"output_sha256":digest(&bytes),
        "provider":"CPUExecutionProvider","seconds":started.elapsed().as_secs_f64(),
        "owner_media_touched":false,"application_model_enabled":false}),
    )
}
fn main() {
    match run() {
        Ok(report) => println!("{report}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_shape_and_finiteness_are_required() {
        let mut bytes = vec![0; 4 * 81 * 4];
        assert_eq!(decode(&bytes, 1).unwrap().len(), 4 * 81);
        for frames in [0, 2, MAX_FRAMES + 1] {
            assert!(decode(&bytes, frames).is_err());
        }
        assert!(decode(&bytes[..bytes.len() - 1], 1).is_err());
        bytes[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode(&bytes, 1).is_err());
    }
}
