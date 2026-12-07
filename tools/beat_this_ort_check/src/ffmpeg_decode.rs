//! Bounded external codec proof. Explicit tools, no shell, network or resampling.
use super::*;
use std::{
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

fn run(mut command: Command, max_bytes: usize, timeout: Duration) -> Result<Vec<u8>> {
    if max_bytes > 32 * 1024 * 1024 {
        return Err("Native output bound exceeded".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().ok_or("Native stdout unavailable")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => Ok(status),
        result => {
            let _ = child.kill();
            let _ = child.wait();
            match result {
                Ok(None) => Err("Native decoder exceeded its deadline".into()),
                Err(error) => Err(Box::<dyn std::error::Error>::from(error)),
                _ => unreachable!(),
            }
        }
    };
    let bytes = reader.join().map_err(|_| "Native pipe reader failed")??;
    let status = status?;
    if bytes.len() > max_bytes {
        return Err("Native output exceeded its byte bound".into());
    }
    if !status.success() {
        return Err(format!("Native decoder failed: {status}").into());
    }
    Ok(bytes)
}

pub(super) fn decode(
    ffmpeg: &Path,
    input: &Path,
    samples: usize,
    channels: usize,
    sample_rate: u32,
) -> Result<wav_decode::Decoded> {
    if ![22050, 44100, 48000].contains(&sample_rate)
        || samples > sample_rate as usize * 30
        || !(1..=2).contains(&channels)
    {
        return Err("Compressed fixture exceeds decode proof bounds".into());
    }
    let probe = ffmpeg.with_file_name(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    });
    let mut command = Command::new(probe);
    command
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
            "stream=index,sample_rate,channels",
            "-of",
            "json",
        ])
        .arg(input);
    let metadata: serde_json::Value =
        serde_json::from_slice(&run(command, 16384, Duration::from_secs(10))?)?;
    let streams = metadata["streams"]
        .as_array()
        .ok_or("Probe streams missing")?;
    if streams.len() != 1
        || streams[0]["sample_rate"]
            .as_str()
            .and_then(|v| v.parse::<u32>().ok())
            != Some(sample_rate)
        || streams[0]["channels"] != channels
    {
        return Err("Compressed source rate/channels differ from reference".into());
    }
    let expected = samples
        .checked_mul(channels)
        .and_then(|n| n.checked_mul(4))
        .ok_or("PCM byte count overflow")?;
    let mut command = Command::new(ffmpeg);
    command
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            "mp3",
            "-i",
        ])
        .arg(input)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-sn",
            "-dn",
            "-c:a",
            "pcm_f32le",
            "-f",
            "f32le",
            "pipe:1",
        ]);
    let bytes = run(command, expected, Duration::from_secs(20))?;
    if bytes.len() != expected {
        return Err("Compressed decode sample count differs".into());
    }
    let interleaved: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect();
    if interleaved.iter().any(|v| !v.is_finite()) {
        return Err("Decoded PCM must be finite".into());
    }
    let mean = interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().map(|&v| f64::from(v)).sum::<f64>() / channels as f64)
        .collect();
    Ok(wav_decode::Decoded {
        channels,
        interleaved,
        mean,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn child(mode: &str) -> Command {
        let mut c = Command::new(std::env::current_exe().expect("test executable"));
        c.args([
            "--exact",
            "ffmpeg_decode::tests::native_child_probe",
            "--nocapture",
        ])
        .env("AMP_PROOF_CHILD", mode);
        c
    }
    #[test]
    fn native_child_probe() {
        match std::env::var("AMP_PROOF_CHILD").as_deref() {
            Ok("sleep") => {
                std::thread::sleep(Duration::from_secs(5));
                std::process::exit(0);
            }
            Ok("large") => {
                use std::io::Write;
                let _ = std::io::stdout().write_all(&[b'x'; 65536]);
                std::process::exit(0);
            }
            _ => {}
        }
    }
    #[test]
    fn unsupported_or_oversized_source_is_rejected_before_launch() {
        for (samples, channels, rate) in [(1, 2, 96000), (48000 * 30 + 1, 2, 48000), (1, 3, 44100)]
        {
            assert!(
                decode(
                    Path::new("missing-tool"),
                    Path::new("missing-input"),
                    samples,
                    channels,
                    rate
                )
                .is_err()
            );
        }
    }
    #[test]
    fn deadline_terminates_the_child() {
        let start = Instant::now();
        assert!(run(child("sleep"), 1024, Duration::from_millis(80)).is_err());
        assert!(start.elapsed() < Duration::from_secs(4));
    }
    #[test]
    fn excessive_output_is_rejected() {
        assert!(run(child("large"), 16, Duration::from_secs(2)).is_err());
    }
}
