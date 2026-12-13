//! Explicit MP3 -> finite stereo44100 float snapshot. No recipe substitution or truncation.
use crate::{
    Result, decoder::Decoder, digest, hash, process, read, section_audio, section_stems::Pcm,
    separator::Admission,
};
use serde_json::{Value, json};
use std::{io::Write, path::Path, sync::atomic::Ordering};
const MAX_SOURCE: usize = 64 * 1024 * 1024;
pub const RECIPE: &str = "amp-ffmpeg-native-f32-stereo44100-soxr-hq-1";
pub struct Snapshot {
    pub file: tempfile::NamedTempFile,
    pub pcm: Pcm,
    pub frames: usize,
    pub provenance: Value,
}
fn graph(rate: u32, channels: usize) -> Result<String> {
    if ![22050, 44100, 48000].contains(&rate) || !(1..=2).contains(&channels) {
        return Err(
            "Section decode requires explicit mono/stereo MP3 at22050/44100/48000Hz".into(),
        );
    }
    let mut graph = if channels == 1 {
        "aformat=sample_fmts=flt,pan=stereo|c0=c0|c1=c0".to_string()
    } else {
        "aformat=sample_fmts=flt,pan=stereo|c0=c0|c1=c1".to_string()
    };
    if rate != 44100 {
        graph.push_str(",aresample=44100:resampler=soxr:precision=20:cheby=0:cutoff=0:tsf=fltp:osf=flt:async=0:dither_method=0");
    }
    Ok(graph)
}
fn samples(bytes: &[u8]) -> Result<usize> {
    if bytes.is_empty()
        || !bytes.len().is_multiple_of(8)
        || bytes.len() > section_audio::MAX_SAMPLES * 8
        || bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|v| !f32::from_le_bytes(*v).is_finite())
    {
        return Err(
            "Section decode is empty, nonfinite or exceeds its complete stereo bound".into(),
        );
    }
    Ok(bytes.len() / 8)
}
fn check(stop: &process::Stop) -> Result<()> {
    if stop.flag.load(Ordering::Acquire) {
        return Err("Section decode cancelled".into());
    }
    Ok(())
}
pub async fn prepare(
    decoder: &Decoder,
    source: &Path,
    source_sha: &str,
    scratch: &Path,
    _admission: &mut Admission,
    stop: &mut process::Stop,
) -> Result<Snapshot> {
    check(stop)?;
    if !source.is_absolute() || !scratch.is_absolute() || !digest(source_sha) {
        return Err("Explicit section source identity and scratch directory required".into());
    }
    amp_structure::pack::original_path(source).map_err(|e| e.to_string())?;
    amp_structure::pack::original_path(scratch).map_err(|e| e.to_string())?;
    if hash(&read(source, MAX_SOURCE)?) != source_sha {
        return Err("Music changed before section decode".into());
    }
    let (rate, channels) = decoder.probe_mp3(source, stop).await?;
    let filter = graph(rate, channels)?;
    decoder.ffmpeg.verify()?;
    let mut command = decoder.ffmpeg.command();
    command
        .args([
            "-xerror",
            "-err_detect",
            "explode",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            "mp3",
            "-i",
        ])
        .arg(source)
        .args([
            "-map",
            "0:a:0",
            "-af",
            &filter,
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
            "pipe:1",
        ]);
    let bytes = process::run_section_decode(command, stop).await?;
    let frames = samples(&bytes)?;
    decoder.ffmpeg.verify()?;
    decoder.ffprobe.verify()?;
    if hash(&read(source, MAX_SOURCE)?) != source_sha {
        return Err("Music changed during section decode".into());
    }
    check(stop)?;
    let mut file = tempfile::Builder::new()
        .prefix("section-decoded-")
        .suffix(".f32")
        .tempfile_in(scratch)
        .map_err(|e| e.to_string())?;
    for block in bytes.chunks(65536) {
        check(stop)?;
        tokio::task::yield_now().await;
        file.write_all(block).map_err(|e| e.to_string())?;
    }
    file.flush().map_err(|e| e.to_string())?;
    check(stop)?;
    let pcm = Pcm::selected(file.path().to_owned(), hash(&bytes), frames)?;
    Ok(Snapshot {
        file,
        pcm,
        frames,
        provenance: json!({"recipe":RECIPE,"source_sha256":source_sha,
        "ffmpeg_sha256":decoder.ffmpeg.sha256,"ffprobe_sha256":decoder.ffprobe.sha256,
        "source_rate":rate,"source_channels":channels,"sample_rate":44100,"channels":2,"frames":frames}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_stereo_does_not_resample_and_mono_duplicates_without_attenuation() {
        let native = graph(44100, 2).unwrap();
        assert!(!native.contains("aresample"));
        assert!(native.contains("c0=c0|c1=c1"));
        assert!(graph(44100, 1).unwrap().contains("c0=c0|c1=c0"));
        assert!(
            graph(48000, 2)
                .unwrap()
                .contains("resampler=soxr:precision=20")
        );
        for (rate, channels) in [(16000, 2), (44100, 3), (44100, 0)] {
            assert!(graph(rate, channels).is_err());
        }
    }
    #[test]
    fn incomplete_and_nonfinite_stereo_cannot_become_a_snapshot() {
        assert_eq!(samples(&[0; 8]).unwrap(), 1);
        assert!(samples(&[]).is_err());
        assert!(samples(&[0; 7]).is_err());
        let mut bytes = vec![0; 8];
        bytes[..4].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(samples(&bytes).is_err());
    }
}
