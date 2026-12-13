//! One explicit native SCNet CPU window. No inference, files or preparation writes.
use crate::Result;
use serde_json::{Value, json};
pub const MAX_FRAMES: usize = 485100;
pub const MEMORY_MIB: u64 = 3072;
pub(crate) const MAX_INPUT: usize = MAX_FRAMES * 8 + 1024;
pub(crate) const MAX_OUTPUT: usize = MAX_FRAMES * 32 + 1024;

/// The caller verifies the selected executable, model and runtime before launch.
/// Request identity/shape are retained here so response acceptance cannot mix jobs.
pub struct Request {
    id: String,
    frames: usize,
    bytes: Vec<u8>,
}
pub struct Separated {
    parts: [Vec<f32>; 4],
    pub peak_rss_bytes: u64,
    pub inference_seconds: f64,
}
impl Separated {
    /// Mono feature order: bass, drums, other, vocals. No cache-derived replacement parts.
    pub fn into_feature_order(self) -> [Vec<f32>; 4] {
        self.parts
    }
}
impl Request {
    pub fn new(id: &str, stereo: &[f32]) -> Result<Self> {
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || stereo.is_empty()
            || !stereo.len().is_multiple_of(2)
            || stereo.len() > MAX_FRAMES * 2
            || stereo.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid native stem window identity or stereo44100Hz samples".into());
        }
        let frames = stereo.len() / 2;
        let mut bytes = serde_json::to_vec(
            &json!({"version":1,"request_id":id,"frames":frames,"sample_rate":44100,"channels":2}),
        )
        .map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        bytes.extend(stereo.iter().flat_map(|v| v.to_le_bytes()));
        Ok(Self {
            id: id.into(),
            frames,
            bytes,
        })
    }
    pub fn encoded(&self) -> &[u8] {
        &self.bytes
    }
    pub fn frames(&self) -> usize {
        self.frames
    }
    pub fn decode(&self, bytes: &[u8]) -> Result<Separated> {
        let line = bytes
            .iter()
            .take(1024)
            .position(|b| *b == b'\n')
            .ok_or("Stem response header exceeds its bound")?;
        if bytes.len() != line + 1 + self.frames * 32 {
            return Err("Stem response PCM length differs".into());
        }
        let header: Value = serde_json::from_slice(&bytes[..line]).map_err(|e| e.to_string())?;
        let kind = if cfg!(windows) {
            "windows-job-commit-bytes"
        } else {
            "linux-address-space-bytes"
        };
        if header["version"] != 1
            || header["request_id"] != self.id
            || header["frames"] != self.frames
            || header["sample_rate"] != 44100
            || header["channels"] != 2
            || header["parts"] != json!(["vocals", "drums", "bass", "other"])
            || header["model_kind"] != "scnet"
            || header["provider"] != "CPUExecutionProvider"
            || header["configured_providers"] != json!(["CPUExecutionProvider"])
            || header["hard_model_memory_limit_enforced"] != true
            || header["memory_limit_mib"] != MEMORY_MIB
            || header["memory_limit_kind"] != kind
            || header["persistent_audio_bytes"] != 0
        {
            return Err(
                "Native stem response identity, CPU provider or memory policy differs".into(),
            );
        }
        let peak_rss_bytes = header["peak_worker_rss_bytes"]
            .as_u64()
            .filter(|v| *v > 0)
            .ok_or("Stem memory telemetry missing")?;
        let inference_seconds = header["inference_seconds"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or("Stem timing telemetry missing")?;
        let mut parts: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::with_capacity(self.frames));
        for (wire, part) in bytes[line + 1..].chunks_exact(self.frames * 8).enumerate() {
            let target = [3, 1, 0, 2][wire];
            for frame in part.as_chunks::<8>().0 {
                let left = f32::from_le_bytes(
                    frame[..4]
                        .try_into()
                        .map_err(|_| "Stem left sample shape differs")?,
                );
                let right = f32::from_le_bytes(
                    frame[4..]
                        .try_into()
                        .map_err(|_| "Stem right sample shape differs")?,
                );
                if !left.is_finite() || !right.is_finite() {
                    return Err("Nonfinite separated stem sample".into());
                }
                parts[target].push(((f64::from(left) + f64::from(right)) * 0.5) as f32);
            }
        }
        Ok(Separated {
            parts,
            peak_rss_bytes,
            inference_seconds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header() -> Value {
        json!({"version":1,"request_id":"job-1","frames":2,"sample_rate":44100,"channels":2,"parts":["vocals","drums","bass","other"],"model_kind":"scnet","provider":"CPUExecutionProvider","configured_providers":["CPUExecutionProvider"],"hard_model_memory_limit_enforced":true,"memory_limit_mib":MEMORY_MIB,"memory_limit_kind":if cfg!(windows){"windows-job-commit-bytes"}else{"linux-address-space-bytes"},"persistent_audio_bytes":0,"peak_worker_rss_bytes":1024,"inference_seconds":0.1})
    }
    fn response(header: &Value) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(header).unwrap();
        bytes.push(b'\n');
        for samples in [
            [1f32, 3., 5., 7.],
            [10., 20., 30., 40.],
            [-2., 2., 0., 8.],
            [100., 100., 200., 200.],
        ] {
            bytes.extend(samples.into_iter().flat_map(f32::to_le_bytes));
        }
        bytes
    }
    #[test]
    fn four_wire_parts_keep_channel_mean_and_model_feature_order() {
        let request = Request::new("job-1", &[0.; 4]).unwrap();
        let result = request.decode(&response(&header())).unwrap();
        assert_eq!(
            result.into_feature_order(),
            [vec![0., 4.], vec![15., 35.], vec![100., 200.], vec![2., 6.]]
        );
        let newline = request.encoded().iter().position(|b| *b == b'\n').unwrap();
        let value: Value = serde_json::from_slice(&request.encoded()[..newline]).unwrap();
        assert_eq!(value["frames"], 2);
        assert_eq!(request.frames(), 2);
        assert_eq!(request.encoded().len() - newline - 1, 16);
    }
    #[test]
    fn stale_wrong_provider_unbounded_and_wrong_order_responses_are_rejected() {
        let request = Request::new("job-1", &[0.; 4]).unwrap();
        for (key, value) in [
            ("request_id", json!("old")),
            ("frames", json!(3)),
            ("provider", json!("CUDAExecutionProvider")),
            ("hard_model_memory_limit_enforced", json!(false)),
            ("parts", json!(["vocals", "drums", "other", "bass"])),
            ("memory_limit_mib", json!(6144)),
        ] {
            let mut h = header();
            h[key] = value;
            assert!(request.decode(&response(&h)).is_err());
        }
        let bytes = response(&header());
        assert!(request.decode(&bytes[..bytes.len() - 1]).is_err());
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(request.decode(&extra).is_err());
        let mut invalid = bytes;
        let end = invalid.len();
        invalid[end - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(request.decode(&invalid).is_err());
    }
    #[test]
    fn invalid_pcm_and_identity_cannot_be_encoded() {
        assert!(Request::new("", &[0.; 2]).is_err());
        assert!(Request::new("a/b", &[0.; 2]).is_err());
        assert!(Request::new("job", &[0.]).is_err());
        assert!(Request::new("job", &[0., f32::INFINITY]).is_err());
        assert!(Request::new("job", &vec![0.; MAX_FRAMES * 2 + 2]).is_err());
    }
}
