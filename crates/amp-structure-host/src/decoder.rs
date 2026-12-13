//! Explicit external MP3 -> native f32 -> f64 equal mean -> HQ -> f32 snapshot.
//! No tool discovery, download, alternate recipe or preparation publication.
use crate::process::{self, Stop};
use crate::{Result, digest, hash, read};
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;
const MAX_SAMPLES: usize = 30_000 * 441 - 1;
const MAX_SOURCE: usize = 64 * 1024 * 1024;
const MAX_TOOL: usize = 512 * 1024 * 1024;
pub const IDENTITY: &str = "amp-ffmpeg-native-f32-mean-f64-soxr-hq-1";
const HQ: &str = "aresample=22050:resampler=soxr:precision=20:cheby=0:cutoff=0:tsf=dblp:osf=dbl:async=0:dither_method=0";

pub struct Tool {
    path: PathBuf,
    pub(crate) sha256: String,
}
impl Tool {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
    pub fn selected(path: PathBuf, sha256: String) -> Result<Self> {
        if !path.is_absolute() || !digest(&sha256) {
            return Err("Decoder tool path or SHA256 differs".into());
        }
        let tool = Self { path, sha256 };
        tool.verify()?;
        Ok(tool)
    }
    pub(crate) fn verify(&self) -> Result<()> {
        if hash(&read(&self.path, MAX_TOOL)?) != self.sha256 {
            return Err("Selected analysis asset checksum changed".into());
        }
        Ok(())
    }
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        command.args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
        ]);
        command
    }
}
pub struct Decoder {
    pub ffmpeg: Tool,
    pub ffprobe: Tool,
    pub native: Option<crate::native_decode::Selected>,
}
pub struct Snapshot {
    pub file: tempfile::NamedTempFile,
    pub sha256: String,
    pub samples: usize,
    pub native_rate: u32,
    pub native_channels: usize,
    pub provenance: Value,
}
pub(crate) fn graph(rate: u32, channels: usize) -> Result<String> {
    if ![22050, 44100, 48000].contains(&rate) || !(1..=2).contains(&channels) {
        return Err("Only explicit mono/stereo MP3 at 22050/44100/48000 Hz is qualified".into());
    }
    let mean = if channels == 2 {
        "pan=mono|c0=0.5*c0+0.5*c1"
    } else {
        "pan=mono|c0=c0"
    };
    let mut graph = format!("aformat=sample_fmts=flt,aformat=sample_fmts=dblp,{mean}");
    if rate != 22050 {
        graph.push(',');
        graph.push_str(HQ);
    }
    Ok(graph)
}
fn samples(bytes: &[u8]) -> Result<usize> {
    if !bytes.len().is_multiple_of(4)
        || !(513..=MAX_SAMPLES).contains(&(bytes.len() / 4))
        || bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|value| !f32::from_le_bytes(*value).is_finite())
    {
        return Err("Decoded float audio shape, finite samples or ten-minute bound differs".into());
    }
    Ok(bytes.len() / 4)
}
impl Decoder {
    /// Only the qualified MP3 mono/stereo source rates are admitted.
    pub async fn probe(&self, source: &Path, stop: &mut Stop) -> Result<(u32, usize)> {
        let (rate, channels, _) = self.probe_stream(source, stop).await?;
        Ok((rate, channels))
    }
    /// The MPEG audio demuxer also accepts other layers; section input is MP3 only.
    pub async fn probe_mp3(&self, source: &Path, stop: &mut Stop) -> Result<(u32, usize)> {
        let (rate, channels, codec) = self.probe_stream(source, stop).await?;
        if codec.as_deref() != Some("mp3") {
            return Err("Detailed sections require an MP3 audio stream".into());
        }
        Ok((rate, channels))
    }
    async fn probe_stream(
        &self,
        source: &Path,
        stop: &mut Stop,
    ) -> Result<(u32, usize, Option<String>)> {
        self.ffprobe.verify()?;
        let mut probe = Command::new(&self.ffprobe.path);
        probe
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-f",
                "mp3",
                "-select_streams",
                "a",
                "-show_entries",
                "stream=index,sample_rate,channels,codec_name",
                "-of",
                "json",
            ])
            .arg(source);
        let metadata: Value = serde_json::from_slice(
            &process::run_bounded(probe, b"", stop, Duration::from_secs(20), 16384).await?,
        )
        .map_err(|e| e.to_string())?;
        let streams = metadata["streams"]
            .as_array()
            .ok_or("Decoder streams missing")?;
        if streams.len() != 1 {
            return Err("Expected one MP3 audio stream".into());
        }
        let rate = streams[0]["sample_rate"]
            .as_str()
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or("MP3 sample rate is missing")?;
        let channels = streams[0]["channels"]
            .as_u64()
            .ok_or("MP3 channels are missing")? as usize;
        graph(rate, channels)?;
        Ok((
            rate,
            channels,
            streams[0]["codec_name"].as_str().map(str::to_owned),
        ))
    }
    pub async fn prepare(
        &self,
        source: &Path,
        source_sha: &str,
        expected_rate: u32,
        expected_channels: usize,
        scratch: &Path,
        stop: &mut Stop,
    ) -> Result<Snapshot> {
        let graph = graph(expected_rate, expected_channels)?;
        if !source.is_absolute()
            || !digest(source_sha)
            || hash(&read(source, MAX_SOURCE)?) != source_sha
        {
            return Err("Selected compressed source identity differs".into());
        }
        self.ffmpeg.verify()?;
        self.ffprobe.verify()?;
        if self.probe(source, stop).await? != (expected_rate, expected_channels) {
            return Err("Compressed source rate/channels differ from the selected job".into());
        }
        if let Some(native) = &self.native {
            return native
                .prepare(
                    self,
                    source,
                    source_sha,
                    expected_rate,
                    expected_channels,
                    scratch,
                    stop,
                )
                .await;
        }
        let mut command = self.ffmpeg.command();
        command
            .args(["-protocol_whitelist", "file,pipe", "-f", "mp3", "-i"])
            .arg(source)
            .args([
                "-map",
                "0:a:0",
                "-af",
                &graph,
                "-c:a",
                "pcm_f32le",
                "-f",
                "f32le",
                "pipe:1",
            ]);
        let bytes =
            process::run_bounded(command, b"", stop, Duration::from_secs(60), MAX_SAMPLES * 4)
                .await?;
        let count = samples(&bytes)?;
        if hash(&read(source, MAX_SOURCE)?) != source_sha {
            return Err("Compressed source changed during decode".into());
        }
        self.ffmpeg.verify()?;
        self.ffprobe.verify()?;
        if stop.flag.load(std::sync::atomic::Ordering::Acquire) {
            return Err("Decode cancelled before snapshot publication".into());
        }
        let header = crate::native_decode::header(count);
        let mut file = tempfile::Builder::new()
            .prefix("amp-beat-decoded-")
            .suffix(".wav")
            .tempfile_in(scratch)
            .map_err(|e| e.to_string())?;
        file.write_all(&header)
            .and_then(|_| file.write_all(&bytes))
            .and_then(|_| file.flush())
            .map_err(|e| e.to_string())?;
        let mut digest = sha2::Sha256::new();
        use sha2::Digest;
        digest.update(&header);
        digest.update(&bytes);
        Ok(Snapshot {
            file,
            sha256: format!("{:x}", digest.finalize()),
            samples: count,
            native_rate: expected_rate,
            native_channels: expected_channels,
            provenance: serde_json::json!({"recipe":IDENTITY,"ffmpeg_sha256":self.ffmpeg.sha256,"ffprobe_sha256":self.ffprobe.sha256}),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_rate_keeps_double_mean_without_resampling() {
        let native = graph(22050, 2).unwrap();
        assert!(native.contains("aformat=sample_fmts=dblp,pan=mono|c0=0.5*c0+0.5*c1"));
        assert!(!native.contains("aresample"));
        assert!(graph(48000, 1).unwrap().ends_with(HQ));
        for rate in [0, 16000, 96000] {
            assert!(graph(rate, 2).is_err());
        }
        assert!(graph(44100, 3).is_err());
    }
    #[test]
    fn malformed_or_nonfinite_pcm_never_becomes_a_snapshot() {
        assert!(samples(&[]).is_err());
        assert!(samples(&[0; 513 * 4 - 1]).is_err());
        let mut valid = vec![0; 513 * 4];
        assert_eq!(samples(&valid).unwrap(), 513);
        valid[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(samples(&valid).is_err());
    }
    #[test]
    fn tool_selection_never_searches_for_an_alternative() {
        assert!(Tool::selected("relative.exe".into(), "a".repeat(64)).is_err());
        assert!(
            Tool::selected(
                std::env::temp_dir().join("missing-tool.exe"),
                "a".repeat(64)
            )
            .is_err()
        );
    }
}
