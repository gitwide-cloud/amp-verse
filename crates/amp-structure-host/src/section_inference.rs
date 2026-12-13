//! Selected section worker stages over owned raw stems. No label or preparation writes.
use crate::{Result, digest, hash, process, section_audio, section_stems, separator};
use amp_structure::{pack, section_bundle, section_pack};
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::Ordering};
use tokio::process::Command;

pub struct Identity {
    pub job_id: String,
    pub source_sha256: String,
    pub base_revision_sha256: String,
}
impl Identity {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.job_id.len() != 32
            || !self
                .job_id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !digest(&self.source_sha256)
            || !digest(&self.base_revision_sha256)
        {
            return Err("Section job source/revision identity differs".into());
        }
        Ok(())
    }
    fn check(&self, receipt: &Value, operation: &str, shape: Value, bytes: usize) -> Result<()> {
        if receipt["protocol"] != 1
            || receipt["operation"] != operation
            || receipt["job_id"] != self.job_id
            || receipt["source_sha256"] != self.source_sha256
            || receipt["base_revision_sha256"] != self.base_revision_sha256
            || receipt["shape"] != shape
            || receipt["output_bytes"] != bytes
            || receipt["reviewed"] != false
            || receipt["preparation_written"] != false
            || receipt["memory_limit_mib"] != 2048
            || receipt["deadline_seconds"] != 240
            || !receipt["elapsed_seconds"]
                .as_f64()
                .is_some_and(|v| v.is_finite() && (0. ..=240.).contains(&v))
            || !receipt["peak_rss_bytes"]
                .as_u64()
                .is_some_and(|v| v > 0 && v <= 2048 * 1024 * 1024)
            || !receipt["output_sha256"].as_str().is_some_and(digest)
        {
            return Err(
                "Section worker response identity, shape or resource policy differs".into(),
            );
        }
        Ok(())
    }
}
pub struct Logits {
    pub frames: usize,
    pub samples: usize,
    /// Row-major [T,13]: beat, downbeat, boundary, then ten functional labels.
    pub values: Vec<f32>,
    pub features_receipt: Value,
    pub inference_receipt: Value,
}
impl Logits {
    /// Optional explicit downbeats provide observed bar counts, never a fixed phrase length.
    pub fn sections(
        &self,
        downbeats: &[f64],
    ) -> Result<Vec<amp_core::functional_sections::Section>> {
        amp_core::functional_sections::decode(&self.values, self.samples, downbeats)
    }
}
fn check_stop(stop: &process::Stop) -> Result<()> {
    if stop.flag.load(Ordering::Acquire) {
        return Err("Section classification cancelled".into());
    }
    Ok(())
}
async fn stage(
    bundle: &section_bundle::Bundle,
    request: &Value,
    frontend: bool,
    stop: &mut process::Stop,
) -> Result<Value> {
    check_stop(stop)?;
    let index = section_pack::inspect(
        &bundle.worker_manifest_path(),
        bundle.worker_manifest_sha256(),
    )
    .map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    if bytes.len() > 16384 {
        return Err("Section stage request exceeds its bound".into());
    }
    let mut command = Command::new(index.worker());
    if frontend {
        command.arg("--prepare-stems").arg(hash(&bytes));
    } else {
        command
            .arg(bundle.worker_manifest_path())
            .arg(bundle.worker_manifest_sha256());
    }
    let response = process::run_section(command, &bytes, stop).await?;
    section_pack::inspect(
        &bundle.worker_manifest_path(),
        bundle.worker_manifest_sha256(),
    )
    .map_err(|e| e.to_string())?;
    check_stop(stop)?;
    serde_json::from_slice(&response).map_err(|e| e.to_string())
}
fn output(
    root: &Path,
    name: String,
    receipt: &Value,
    bytes: usize,
) -> Result<(pack::Asset, Vec<u8>)> {
    let asset = pack::Asset {
        file: name,
        bytes,
        sha256: receipt["output_sha256"]
            .as_str()
            .ok_or("Section output hash missing")?
            .into(),
    };
    let path = pack::asset(root, &asset, bytes).map_err(|e| e.to_string())?;
    let data = pack::bounded(&path, bytes).map_err(|e| e.to_string())?;
    if data.len() != bytes || hash(&data) != asset.sha256 {
        return Err("Section stage output changed".into());
    }
    Ok((asset, data))
}
pub async fn classify(
    bundle: &section_bundle::Bundle,
    prepared: &section_stems::Prepared,
    identity: &Identity,
    _admission: &mut separator::Admission,
    stop: &mut process::Stop,
) -> Result<Logits> {
    identity.validate()?;
    section_audio::Assembly::new(prepared.frames)?;
    let root = prepared.directory();
    let frames = prepared.frames.div_ceil(441);
    let mut stems = serde_json::Map::new();
    for (name, asset) in section_stems::NAMES.iter().zip(&prepared.assets) {
        if asset.file != format!("{name}.f32") || asset.bytes != prepared.frames * 4 {
            return Err("Owned section stem identity differs".into());
        }
        let file = pack::asset(root, asset, prepared.frames * 4).map_err(|e| e.to_string())?;
        stems.insert((*name).into(), json!({"file":file,"sha256":asset.sha256}));
    }
    let feature_name = format!("section-features-{}.f32", identity.job_id);
    let feature_request = json!({"protocol":1,"operation":"section-features",
        "job_id":identity.job_id,"source_sha256":identity.source_sha256,
        "base_revision_sha256":identity.base_revision_sha256,"sample_rate":44100,
        "samples":prepared.frames,"stems":stems,"output":root.join(&feature_name)});
    let features = stage(bundle, &feature_request, true, stop).await?;
    let feature_bytes = 4 * frames * 81 * 4;
    identity.check(
        &features,
        "section-features",
        json!([1, 4, frames, 81]),
        feature_bytes,
    )?;
    if features["recipe"] != section_bundle::RECIPE
        || features["sample_rate"] != 44100
        || features["samples"] != prepared.frames
        || features["frames"] != frames
        || features["stem_order"] != json!(section_stems::NAMES)
        || features["stem_sha256"]
            != json!(
                prepared
                    .assets
                    .iter()
                    .map(|a| &a.sha256)
                    .collect::<Vec<_>>()
            )
    {
        return Err("Section feature recipe or stem identities differ".into());
    }
    let (feature, data) = output(root, feature_name, &features, feature_bytes)?;
    if data
        .as_chunks::<4>()
        .0
        .iter()
        .any(|v| !f32::from_le_bytes(*v).is_finite())
    {
        return Err("Section features are nonfinite".into());
    }
    drop(data);
    let logits_name = format!("section-logits-{}.f32", identity.job_id);
    let request = json!({"protocol":1,"operation":"section-logits","job_id":identity.job_id,
        "source_sha256":identity.source_sha256,"base_revision_sha256":identity.base_revision_sha256,
        "pack_sha256":bundle.worker_manifest_sha256(),"input":root.join(&feature.file),
        "input_sha256":feature.sha256,"frames":frames,"output":root.join(&logits_name)});
    let receipt = stage(bundle, &request, false, stop).await?;
    identity.check(
        &receipt,
        "section-logits",
        json!([1, frames, 13]),
        frames * 13 * 4,
    )?;
    let kind = if cfg!(windows) {
        "windows-job-commit-bytes"
    } else {
        "linux-address-space-bytes"
    };
    if receipt["engine"] != "amp-prep-structure-1"
        || receipt["frames"] != frames
        || receipt["pack_sha256"] != bundle.worker_manifest_sha256()
        || receipt["input_sha256"] != feature.sha256
        || receipt["model_sha256"] != json!(section_pack::MODELS)
        || receipt["runtime_sha256"] != bundle.worker().manifest().runtime.sha256
        || receipt["provider"] != "CPUExecutionProvider"
        || receipt["threads"] != json!({"intra":2,"inter":1})
        || receipt["memory_limit_kind"] != kind
    {
        return Err("Section inference model, input or runtime identity differs".into());
    }
    pack::asset(root, &feature, feature_bytes).map_err(|e| e.to_string())?;
    let (_, data) = output(root, logits_name, &receipt, frames * 13 * 4)?;
    let values: Vec<_> = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    if values.iter().any(|v| !v.is_finite()) {
        return Err("Section logits are nonfinite".into());
    }
    check_stop(stop)?;
    Ok(Logits {
        frames,
        samples: prepared.frames,
        values,
        features_receipt: features,
        inference_receipt: receipt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn receipts_cannot_change_job_identity_shape_or_resource_policy() {
        let identity = Identity {
            job_id: "a".repeat(32),
            source_sha256: "b".repeat(64),
            base_revision_sha256: "c".repeat(64),
        };
        identity.validate().unwrap();
        let good = json!({"protocol":1,"operation":"section-features","job_id":identity.job_id,
            "source_sha256":identity.source_sha256,"base_revision_sha256":identity.base_revision_sha256,
            "shape":[1,4,2,81],"output_bytes":2592,"reviewed":false,"preparation_written":false,
            "memory_limit_mib":2048,"deadline_seconds":240,"elapsed_seconds":0.5,
            "peak_rss_bytes":1024,"output_sha256":"d".repeat(64)});
        identity
            .check(&good, "section-features", json!([1, 4, 2, 81]), 2592)
            .unwrap();
        for (key, value) in [
            ("job_id", json!("e".repeat(32))),
            ("source_sha256", json!("f".repeat(64))),
            ("base_revision_sha256", json!("0".repeat(64))),
            ("shape", json!([1, 4, 3, 81])),
            ("reviewed", json!(true)),
            ("preparation_written", json!(true)),
            ("memory_limit_mib", json!(4096)),
            ("peak_rss_bytes", json!(2147483649u64)),
            ("elapsed_seconds", json!(-1)),
            ("output_sha256", json!("bad")),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(
                identity
                    .check(&bad, "section-features", json!([1, 4, 2, 81]), 2592)
                    .is_err(),
                "{key}"
            );
        }
    }
}
