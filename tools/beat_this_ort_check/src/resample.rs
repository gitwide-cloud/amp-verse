//! Independent resampling fixtures for the shared native HQ binding.
use super::*;
pub(super) use crate::native_hq::Native;

#[derive(Deserialize)]
pub(super) struct Case {
    name: String,
    source_rate: u32,
    source_samples: usize,
    output_samples: usize,
    input: FixtureFile,
    output: FixtureFile,
}
pub(super) fn verify(
    root: &Path,
    native: &Native,
    cases: &[Case],
) -> Result<Vec<serde_json::Value>> {
    let mut required = BTreeMap::new();
    for rate in [16000, 44100, 48000] {
        for count in [1, 513, 1001, rate as usize * 8 + 17] {
            required.insert(format!("hq-{rate}-{count}"), (rate, count));
        }
    }
    required.insert("matching-rate-bypass".into(), (22050, 513));
    if cases.len() != required.len() {
        return Err("All thirteen resample oracles are required".into());
    }
    let mut results = Vec::new();
    for case in cases {
        if required.remove(&case.name) != Some((case.source_rate, case.source_samples))
            || case.source_samples > 48000 * 30
            || case.output_samples > frontend::MAX_SAMPLES + 1
        {
            return Err("Resample oracle identity or bounds differ".into());
        }
        let input = doubles(root, &case.input, case.source_samples)?;
        let expected = doubles(root, &case.output, case.output_samples)?;
        let converted = native.convert(&input, case.source_rate)?;
        if converted.samples.len() != expected.len() {
            return Err("Native/Python resample lengths differ".into());
        }
        let mut maximum = 0f64;
        let mut square = 0f64;
        let mut f32_maximum = 0f32;
        for (&a, &b) in converted.samples.iter().zip(&expected) {
            let error = (a - b).abs();
            maximum = maximum.max(error);
            square += error * error;
            f32_maximum = f32_maximum.max((a as f32 - b as f32).abs());
        }
        if maximum > 1e-7 || f32_maximum > 1e-6 {
            return Err(
                format!("Native/wheel HQ parity differs for{}: {maximum}", case.name).into(),
            );
        }
        results.push(json!({"name":case.name,"source_rate":case.source_rate,"source_samples":input.len(),
            "output_samples":expected.len(),"max_f64_error":maximum,"rms_error":if expected.is_empty(){0.}else{(square/expected.len() as f64).sqrt()},
            "max_f32_error":f32_maximum,"first_error":converted.samples.first().zip(expected.first()).map(|(a,b)|(a-b).abs()),
            "last_error":converted.samples.last().zip(expected.last()).map(|(a,b)|(a-b).abs()),"engine":converted.engine,
            "flushed_samples":converted.flushed,"settings":converted.settings,"native_version":native.version()}));
    }
    Ok(results)
}
