use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    io::Read,
    path::Path,
    process::{Child, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

pub struct Audio {
    child: Child,
    stream: cpal::Stream,
    volume: Arc<AtomicU32>,
    frames: Arc<AtomicU64>,
    finished: Arc<AtomicBool>,
    start: f64,
    rate: u32,
    pub paused: bool,
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Audio {
    pub fn play(path: &Path, start: f64, volume: f32) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("Connect an audio output.")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate();
        let (mut tx, rx) = rtrb::RingBuffer::<[f32; 2]>::new(rate as usize);
        let gain = Arc::new(AtomicU32::new(volume.to_bits()));
        let frames = Arc::new(AtomicU64::new(0));
        let finished = Arc::new(AtomicBool::new(false));
        let source = Source {
            rx,
            gain: gain.clone(),
            frames: frames.clone(),
            finished: finished.clone(),
        };
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => source.output::<f32>(&device, config.config()),
            cpal::SampleFormat::I16 => source.output::<i16>(&device, config.config()),
            cpal::SampleFormat::U16 => source.output::<u16>(&device, config.config()),
            _ => return Err("Select a different audio output.".into()),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        let child = amp_core::command("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-ss",
                &start.to_string(),
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(path)
            .args([
                "-vn",
                "-ac",
                "2",
                "-ar",
                &rate.to_string(),
                "-f",
                "f32le",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Install FFmpeg or put it beside AMP Basic.")?;
        let mut audio = Self {
            child,
            stream,
            volume: gain,
            frames,
            finished,
            start,
            rate,
            paused: false,
        };
        let mut pipe =
            std::io::BufReader::new(audio.child.stdout.take().ok_or("Cannot start audio.")?);
        std::thread::spawn(move || {
            let mut data = [0u8; 8];
            while pipe.read_exact(&mut data).is_ok() {
                let frame = [
                    f32::from_le_bytes(data[..4].try_into().unwrap()),
                    f32::from_le_bytes(data[4..].try_into().unwrap()),
                ];
                while tx.push(frame).is_err() {
                    if tx.is_abandoned() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        });
        Ok(audio)
    }
    pub fn position(&self) -> f64 {
        self.start + self.frames.load(Relaxed) as f64 / self.rate as f64
    }
    pub fn volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Relaxed)
    }
    pub fn toggle(&mut self) -> Result<(), String> {
        (if self.paused {
            self.stream.play().map_err(|e| e.to_string())
        } else {
            self.stream.pause().map_err(|e| e.to_string())
        })?;
        self.paused = !self.paused;
        Ok(())
    }
    pub fn end(&mut self) -> Option<bool> {
        if !self.finished.load(Relaxed) {
            return None;
        }
        self.child
            .try_wait()
            .ok()
            .flatten()
            .map(|status| status.success() && self.frames.load(Relaxed) > 0)
    }
}
struct Source {
    rx: rtrb::Consumer<[f32; 2]>,
    gain: Arc<AtomicU32>,
    frames: Arc<AtomicU64>,
    finished: Arc<AtomicBool>,
}
impl Source {
    fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(
        mut self,
        device: &cpal::Device,
        config: cpal::StreamConfig,
    ) -> Result<cpal::Stream, String> {
        let channels = config.channels as usize;
        device
            .build_output_stream(
                config,
                move |data: &mut [T], _| {
                    let mut count = 0;
                    let gain = f32::from_bits(self.gain.load(Relaxed));
                    for row in data.chunks_exact_mut(channels) {
                        let pair = match self.rx.pop() {
                            Ok(value) => {
                                count += 1;
                                value
                            }
                            Err(_) => {
                                if self.rx.is_abandoned() && self.rx.slots() == 0 {
                                    self.finished.store(true, Relaxed);
                                }
                                [0.; 2]
                            }
                        };
                        for (i, slot) in row.iter_mut().enumerate() {
                            let sample = if channels == 1 {
                                (pair[0] + pair[1]) * 0.5
                            } else {
                                pair.get(i).copied().unwrap_or(0.)
                            };
                            *slot = T::from_sample(sample * gain);
                        }
                    }
                    self.frames.fetch_add(count, Relaxed);
                },
                |_| {},
                None,
            )
            .map_err(|e| e.to_string())
    }
}
