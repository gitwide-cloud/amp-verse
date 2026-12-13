//! Explicit prepared-stem conversion. Never separates, resamples or changes source files.
use crate::{Result, frontend, hash, hex, pack, process_peak_rss};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{Read, Write},
    path::PathBuf,
    time::Instant,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stem {
    file: PathBuf,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inputs {
    bass: Stem,
    drums: Stem,
    other: Stem,
    vocals: Stem,
}
impl Inputs {
    fn ordered(&self) -> [&Stem; 4] {
        [&self.bass, &self.drums, &self.other, &self.vocals]
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    protocol: u32,
    operation: String,
    job_id: String,
    source_sha256: String,
    base_revision_sha256: String,
    sample_rate: usize,
    samples: usize,
    stems: Inputs,
    output: PathBuf,
}
impl Request {
    fn validate(&self) -> Result<()> {
        if self.protocol != 1
            || self.operation != "section-features"
            || !hex(&self.job_id, 32)
            || !hex(&self.source_sha256, 64)
            || !hex(&self.base_revision_sha256, 64)
            || self.sample_rate != frontend::RATE
            || !(1..=frontend::MAX_SAMPLES).contains(&self.samples)
            || !self.output.is_absolute()
            || self.output.as_os_str().len() > 4096
            || self.output.file_name().and_then(|s| s.to_str())
                != Some(format!("section-features-{}.f32", self.job_id).as_str())
        {
            return Err("Expected a bounded mono44100Hz prepared-stem job".into());
        }
        let parent = self
            .output
            .parent()
            .ok_or("Missing feature job directory")?;
        pack::original_path(parent)?;
        let parent = parent.canonicalize()?;
        let mut files = std::collections::HashSet::new();
        for stem in self.stems.ordered() {
            if !stem.file.is_absolute()
                || stem.file.as_os_str().len() > 4096
                || !hex(&stem.sha256, 64)
            {
                return Err("Prepared stem path or fingerprint differs".into());
            }
            pack::original_path(&stem.file)?;
            let canonical = stem.file.canonicalize()?;
            if canonical.parent() != Some(parent.as_path()) || !files.insert(canonical) {
                return Err("Four distinct stems must stay in the feature job directory".into());
            }
        }
        if self.output.try_exists()? {
            return Err("Feature output already exists; it was kept".into());
        }
        Ok(())
    }
}
fn read_stem(stem: &Stem, samples: usize) -> Result<Vec<f32>> {
    let bytes = pack::bounded(&stem.file, samples * 4)?;
    if bytes.len() != samples * 4 || hash(&bytes) != stem.sha256 {
        return Err("Prepared stem length or fingerprint differs".into());
    }
    let values: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    if values.iter().any(|v| !v.is_finite()) {
        return Err("Prepared stem contains nonfinite samples".into());
    }
    Ok(values)
}
fn prepare(request: &Request) -> Result<serde_json::Value> {
    let started = Instant::now();
    request.validate()?;
    let frames = request.samples.div_ceil(frontend::HOP);
    let mut bytes = Vec::with_capacity(4 * frames * frontend::BANDS * 4);
    for stem in request.stems.ordered() {
        // Release one stem's PCM before reading the next. No four-stem PCM cache.
        let samples = read_stem(stem, request.samples)?;
        let features = frontend::spectrogram(&samples)?;
        drop(samples);
        bytes.extend(features.into_iter().flat_map(f32::to_le_bytes));
    }
    for stem in request.stems.ordered() {
        let parent = stem.file.parent().ok_or("Missing stem directory")?;
        let name = stem
            .file
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Stem filename is not Unicode")?;
        pack::asset(
            parent,
            &pack::Asset {
                file: name.into(),
                bytes: request.samples * 4,
                sha256: stem.sha256.clone(),
            },
            frontend::MAX_SAMPLES * 4,
        )?;
    }
    let mut output = std::fs::File::create_new(&request.output)?;
    output.write_all(&bytes)?;
    output.sync_all()?;
    Ok(
        json!({"protocol":1,"operation":"section-features","job_id":request.job_id,
        "source_sha256":request.source_sha256,"base_revision_sha256":request.base_revision_sha256,
        "recipe":"amp-stems-mono44100-logbands81-1","sample_rate":request.sample_rate,
        "samples":request.samples,"frames":frames,"shape":[1,4,frames,frontend::BANDS],
        "stem_order":["bass","drums","other","vocals"],
        "stem_sha256":request.stems.ordered().map(|s|s.sha256.as_str()),
        "output_sha256":hash(&bytes),"output_bytes":bytes.len(),
        "elapsed_seconds":started.elapsed().as_secs_f64(),"peak_rss_bytes":process_peak_rss()?,
        "memory_limit_mib":2048,"deadline_seconds":crate::DEADLINE,
        "reviewed":false,"preparation_written":false}),
    )
}
pub fn run(expected: &str) -> Result<serde_json::Value> {
    if !hex(expected, 64) {
        return Err("Feature request SHA256 is required".into());
    }
    let mut bytes = Vec::new();
    std::io::stdin().take(16385).read_to_end(&mut bytes)?;
    if bytes.len() > 16384 || hash(&bytes) != expected {
        return Err("Feature request byte limit or fingerprint differs".into());
    }
    prepare(&serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn request(root: &Path, samples: usize) -> Request {
        let stem = |name: &str| {
            let bytes = vec![0; samples * 4];
            let file = root.join(format!("{name}.f32"));
            std::fs::write(&file, &bytes).unwrap();
            Stem {
                file,
                sha256: hash(&bytes),
            }
        };
        Request {
            protocol: 1,
            operation: "section-features".into(),
            job_id: "a".repeat(32),
            source_sha256: "b".repeat(64),
            base_revision_sha256: "c".repeat(64),
            sample_rate: 44100,
            samples,
            stems: Inputs {
                bass: stem("bass"),
                drums: stem("drums"),
                other: stem("other"),
                vocals: stem("vocals"),
            },
            output: root.join(format!("section-features-{}.f32", "a".repeat(32))),
        }
    }
    #[test]
    fn partial_hops_keep_all_stems_and_existing_outputs() {
        let root = tempfile::tempdir().unwrap();
        let request = request(root.path(), frontend::HOP + 1);
        let before: Vec<_> = request
            .stems
            .ordered()
            .map(|s| std::fs::read(&s.file).unwrap())
            .into();
        let result = prepare(&request).unwrap();
        assert_eq!(result["shape"], json!([1, 4, 2, 81]));
        assert_eq!(
            std::fs::read(&request.output).unwrap(),
            vec![0; 4 * 2 * 81 * 4]
        );
        assert!(prepare(&request).is_err());
        assert_eq!(
            before,
            request
                .stems
                .ordered()
                .map(|s| std::fs::read(&s.file).unwrap())
                .to_vec()
        );
    }
    #[test]
    fn wrong_rate_shape_hash_alias_and_nonfinite_stems_leave_no_result() {
        let root = tempfile::tempdir().unwrap();
        let mut r = request(root.path(), 1);
        r.sample_rate = 48000;
        assert!(prepare(&r).is_err());
        r.sample_rate = 44100;
        r.stems.drums.file = r.stems.bass.file.clone();
        assert!(prepare(&r).is_err());
        r.stems.drums.file = root.path().join("drums.f32");
        std::fs::write(&r.stems.drums.file, [0; 3]).unwrap();
        r.stems.drums.sha256 = hash(&[0; 3]);
        assert!(prepare(&r).is_err());
        std::fs::write(&r.stems.drums.file, f32::NAN.to_le_bytes()).unwrap();
        r.stems.drums.sha256 = hash(&f32::NAN.to_le_bytes());
        assert!(prepare(&r).is_err());
        r.stems.drums.sha256 = "0".repeat(64);
        assert!(prepare(&r).is_err());
        assert!(!r.output.exists());
    }
}
