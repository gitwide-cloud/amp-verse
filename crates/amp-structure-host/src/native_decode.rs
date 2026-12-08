//! Explicit, developer-only native HQ recipe. No decoder substitution on failure.
use crate::{
    Result,
    decoder::{Decoder, Snapshot},
    hash, native_hq,
    process::{self, Stop},
    read,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};

pub struct Selected {
    library: PathBuf,
    sha: String,
    evidence: Evidence,
    native: native_hq::Native,
}
enum Evidence {
    Probe(Value),
    Bundle(amp_structure::bundle::NativeSpec),
}
impl Selected {
    pub fn from_probe(library: PathBuf, sha: String, abi: Value) -> Result<Self> {
        let native = native_hq::Native::load(&library, &sha, &abi).map_err(|e| e.to_string())?;
        Ok(Self {
            library,
            sha,
            evidence: Evidence::Probe(abi),
            native,
        })
    }
    pub fn from_bundle(bundle: &amp_structure::bundle::Bundle) -> Result<Self> {
        let spec = bundle.native().clone();
        let native = native_hq::Native::load_attested(&spec).map_err(|e| e.to_string())?;
        Ok(Self {
            library: spec.path().to_owned(),
            sha: spec.sha256().to_owned(),
            evidence: Evidence::Bundle(spec),
            native,
        })
    }
    fn verify(&self) -> Result<native_hq::Native> {
        match &self.evidence {
            Evidence::Probe(abi) => native_hq::Native::load(&self.library, &self.sha, abi),
            Evidence::Bundle(spec) => native_hq::Native::load_attested(spec),
        }
        .map_err(|e| e.to_string())
    }
}
pub(crate) fn header(samples: usize) -> Vec<u8> {
    let bytes = (samples * 4) as u32;
    let mut h = b"RIFF".to_vec();
    h.extend_from_slice(&(36 + bytes).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&3u16.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&22050u32.to_le_bytes());
    h.extend_from_slice(&88200u32.to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes());
    h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&bytes.to_le_bytes());
    h
}
async fn convert(
    input: &mut impl Read,
    file: &mut impl Write,
    mut stream: native_hq::Stream<'_>,
    length: u64,
    stop: &Stop,
) -> Result<native_hq::Stats> {
    let mut block = vec![0u8; native_hq::BLOCK * 8];
    let mut consumed = 0u64;
    let mut sink = |values: &[f64]| -> std::result::Result<(), Box<dyn std::error::Error>> {
        if stop.flag.load(Ordering::Acquire) {
            return Err("Native decode cancelled".into());
        }
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            let value = *value as f32;
            if !value.is_finite() {
                return Err("Native f32 conversion is not finite".into());
            }
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        file.write_all(&bytes)?;
        Ok(())
    };
    while consumed < length {
        tokio::task::yield_now().await;
        let count = (length - consumed).min(block.len() as u64) as usize;
        input
            .read_exact(&mut block[..count])
            .map_err(|e| e.to_string())?;
        let values: Vec<f64> = block[..count]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| f64::from_le_bytes(*v))
            .collect();
        stream.push(&values, &mut sink).map_err(|e| e.to_string())?;
        consumed += count as u64;
    }
    tokio::task::yield_now().await;
    stream.finish(&mut sink).map_err(|e| e.to_string())
}
impl Selected {
    #[allow(clippy::too_many_arguments)] // Mirrors the existing explicit decoder fixture contract.
    pub async fn prepare(
        &self,
        decoder: &Decoder,
        source: &Path,
        source_sha: &str,
        rate: u32,
        channels: usize,
        scratch: &Path,
        stop: &mut Stop,
    ) -> Result<Snapshot> {
        // A fresh load verifies the selected library and ABI provenance before each job.
        let _verified = self.verify()?;
        let maximum =
            (native_hq::MAX_SAMPLES as u64 * rate as u64 / native_hq::RATE as u64 + 2) * 8;
        let raw = tempfile::Builder::new()
            .prefix("amp-beat-native-")
            .suffix(".f64")
            .tempfile_in(scratch)
            .map_err(|e| e.to_string())?;
        let graph = crate::decoder::graph(22050, channels)?;
        let mut command = decoder.ffmpeg.command();
        command
            .args(["-y", "-protocol_whitelist", "file,pipe", "-f", "mp3", "-i"])
            .arg(source)
            .args([
                "-map",
                "0:a:0",
                "-af",
                &graph,
                "-c:a",
                "pcm_f64le",
                "-f",
                "f64le",
                "-fs",
                &(maximum + 1).to_string(),
            ])
            .arg(raw.path());
        process::run_bounded(command, b"", stop, Duration::from_secs(60), 1024).await?;
        let length = raw.as_file().metadata().map_err(|e| e.to_string())?.len();
        if length == 0 || length > maximum || !length.is_multiple_of(8) {
            return Err("Native decode exceeded its complete finite audio bound".into());
        }
        let mut file = tempfile::Builder::new()
            .prefix("amp-beat-decoded-")
            .suffix(".wav")
            .tempfile_in(scratch)
            .map_err(|e| e.to_string())?;
        file.write_all(&header(0)).map_err(|e| e.to_string())?;
        let stream = self.native.stream(rate).map_err(|e| e.to_string())?;
        let mut input = std::fs::File::open(raw.path()).map_err(|e| e.to_string())?;
        let stats = convert(&mut input, &mut file, stream, length, stop).await?;
        let mut block = vec![0u8; native_hq::BLOCK * 8];
        if stats.samples < 513 {
            return Err("Native audio is too short".into());
        }
        file.seek(SeekFrom::Start(0))
            .and_then(|_| file.write_all(&header(stats.samples)))
            .and_then(|_| file.flush())
            .map_err(|e| e.to_string())?;
        if hash(&read(source, 64 * 1024 * 1024)?) != source_sha {
            return Err("Compressed source changed during decode".into());
        }
        decoder.ffmpeg.verify()?;
        decoder.ffprobe.verify()?;
        let _verified = self.verify()?;
        if stop.flag.load(Ordering::Acquire) {
            return Err("Native decode cancelled before snapshot publication".into());
        }
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        loop {
            tokio::task::yield_now().await;
            if stop.flag.load(Ordering::Acquire) {
                return Err("Native snapshot hashing cancelled".into());
            }
            let n = file.read(&mut block).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            digest.update(&block[..n]);
        }
        Ok(Snapshot {
            file,
            sha256: format!("{:x}", digest.finalize()),
            samples: stats.samples,
            native_rate: rate,
            native_channels: channels,
            provenance: json!({"recipe":"amp-native-f32-mean-f64-external-hq-1", "ffmpeg_sha256":decoder.ffmpeg.sha256,"ffprobe_sha256":decoder.ffprobe.sha256,"library_sha256":self.sha, "version":self.native.version(), "engine":stats.engine,"settings":stats.settings,"flushed":stats.flushed}),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(flavor = "current_thread")]
    async fn cancellation_on_this_runtime_interrupts_native_blocks() {
        let (control, stop) = process::cancellation();
        let cancel = tokio::spawn(async move {
            control.cancel();
        });
        let mut input = std::io::repeat(0).take(22050 * 60 * 8);
        let mut output = Vec::new();
        let error = convert(
            &mut input,
            &mut output,
            native_hq::tests::bypass(),
            22050 * 60 * 8,
            &stop,
        )
        .await
        .err()
        .expect("Cancellation must interrupt conversion");
        cancel.await.unwrap();
        assert!(error.contains("cancelled"), "{error}");
        assert!(output.len() < 22050 * 60 * 4);
    }
    #[test]
    fn snapshot_header_describes_exact_f32_mono_count() {
        for count in [513, 22050 * 60, native_hq::MAX_SAMPLES] {
            let h = header(count);
            assert_eq!(h.len(), 44);
            assert_eq!(&h[..4], b"RIFF");
            assert_eq!(&h[8..16], b"WAVEfmt ");
            assert_eq!(u16::from_le_bytes(h[20..22].try_into().unwrap()), 3);
            assert_eq!(u16::from_le_bytes(h[22..24].try_into().unwrap()), 1);
            assert_eq!(u32::from_le_bytes(h[24..28].try_into().unwrap()), 22050);
            assert_eq!(
                u32::from_le_bytes(h[40..44].try_into().unwrap()) as usize,
                count * 4
            );
        }
    }
}
