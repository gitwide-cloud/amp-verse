//! Bounded master-output tap. No network or encoder work runs on the audio callback.
#[path = "live_direct.rs"]
mod live_direct;
use std::{
    io::{Read, Write},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
};
pub enum Destination {
    Broadcast { password: String },
    Receiver { server_id: String },
    Direct,
}

impl Destination {
    fn post(
        &self,
        agent: &ureq::Agent,
        address: &str,
        operation: &str,
    ) -> Result<ureq::RequestBuilder<ureq::typestate::WithBody>, String> {
        Ok(match self {
            Self::Broadcast { password } => agent
                .post(format!("http://{address}/api/live/{operation}"))
                .header("x-amp-password", password),
            Self::Receiver { server_id } => {
                let url = format!("http://{address}/api/receiver/{operation}");
                crate::device_pairing::sign(agent.post(&url), "POST", &url)
                    .header("x-amp-server", server_id)
            }
            Self::Direct => return Err("This live output has no relay server.".into()),
        })
    }
}

pub struct Broadcast {
    pub player_only: bool,
    direct_only: bool,
    source_player_only: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    confirmed_audio: Arc<Mutex<Option<std::time::Instant>>>,
    child: Arc<Mutex<Child>>,
    direct: Arc<Mutex<Option<live_direct::Output>>>,
    pub status: Arc<Mutex<String>>,
}
impl Drop for Broadcast {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}
impl Broadcast {
    pub fn open_join_output(&self, address: std::net::IpAddr) -> Result<(u16, String), String> {
        if !self.direct_only {
            return Err("Start the Listen together output first.".into());
        }
        if !self.running() {
            return Err("The Listen together audio stopped. Try again.".into());
        }
        let mut direct = self.direct.lock().unwrap();
        if direct.is_none() {
            *direct = Some(live_direct::Output::start(address).map_err(|error| error.to_string())?);
        }
        direct.as_ref().unwrap().open()
    }

    pub fn close_join_output(&self, token: &str) {
        if let Some(direct) = self.direct.lock().unwrap().as_ref() {
            direct.close(token);
        }
    }

    pub fn has_join_outputs(&self) -> bool {
        self.direct
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(live_direct::Output::active)
    }

    pub fn confirmed_on_air(&self) -> bool {
        !self.direct_only
            && !self.stop.load(Relaxed)
            && self
                .confirmed_audio
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|at| at.elapsed() <= std::time::Duration::from_secs(5))
    }
    pub fn levels(&self) -> (f32, bool) {
        (
            f32::from_bits(self.level.load(Relaxed)),
            self.muted.load(Relaxed),
        )
    }
    #[cfg(test)]
    pub fn start_source(
        audio: &crate::mixer::Engine,
        aux: &crate::mixer::Engine,
        address: String,
        password: String,
        player_only: bool,
    ) -> Result<Self, String> {
        Self::start_source_normalized(
            audio,
            aux,
            address,
            Destination::Broadcast { password },
            player_only,
            false,
        )
    }
    pub fn start_source_normalized(
        audio: &crate::mixer::Engine,
        aux: &crate::mixer::Engine,
        address: String,
        destination: Destination,
        player_only: bool,
        normalize: bool,
    ) -> Result<Self, String> {
        if audio.sample_rate != aux.sample_rate {
            return Err(
                "Sampler and DJ outputs need the same sample rate for live broadcast".into(),
            );
        }
        let direct_only = matches!(destination, Destination::Direct);
        let main = if direct_only {
            audio.join_broadcast_tap(player_only)?
        } else {
            audio.broadcast_source_tap(player_only)?
        };
        // Keep the sampler subscription warm even in Player mode. Its frames are
        // drained but excluded until the actual playback owner changes to DJ.
        let samples = Some(if direct_only {
            aux.join_broadcast_tap(false)?
        } else {
            aux.broadcast_tap()?
        });
        let source_player_only = Arc::new(AtomicBool::new(player_only));
        let child = Arc::new(Mutex::new(encoder(audio.sample_rate, normalize)?));
        let level = Arc::new(AtomicU32::new(1f32.to_bits()));
        let muted = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let confirmed_audio = Arc::new(Mutex::new(None));
        let status = Arc::new(Mutex::new("Connecting live output…".into()));
        let direct = Arc::new(Mutex::new(None));
        let sender = Sender {
            main: Some(main),
            samples,
            sample_rate: audio.sample_rate,
            normalize,
            address,
            destination,
            player_only: source_player_only.clone(),
            level: level.clone(),
            muted: muted.clone(),
            stop: stop.clone(),
            confirmed_audio: confirmed_audio.clone(),
            child: child.clone(),
            direct: direct.clone(),
            status: status.clone(),
            session: None,
        };
        std::thread::spawn(move || sender.run());
        Ok(Self {
            player_only,
            direct_only,
            source_player_only,
            level,
            muted,
            stop,
            confirmed_audio,
            child,
            direct,
            status,
        })
    }
    pub fn follow_source(&mut self, audio: &crate::mixer::Engine, player_only: bool) {
        if self.player_only == player_only {
            return;
        }
        set_source_mode(&audio.controls, &self.source_player_only, player_only);
        self.player_only = player_only;
        let mut status = self.status.lock().unwrap();
        if status.starts_with("Broadcasting ") {
            *status = source_label(player_only).into();
        }
    }
    pub fn set_level(&self, level: f32, muted: bool) -> Result<(), String> {
        if !level.is_finite() || !(0. ..=1.).contains(&level) {
            return Err("Broadcast level must be 0–1".into());
        }
        self.level.store(level.to_bits(), Relaxed);
        self.muted.store(muted, Relaxed);
        Ok(())
    }
    pub fn running(&self) -> bool {
        !self.stop.load(Relaxed)
    }
}
pub(super) fn set_source_mode(
    controls: &crate::mixer::Controls,
    source: &AtomicBool,
    player_only: bool,
) {
    controls.set_broadcast_source(player_only);
    source.store(player_only, std::sync::atomic::Ordering::Release);
}
fn source_label(player_only: bool) -> &'static str {
    if player_only {
        "Broadcasting AMP Player output"
    } else {
        "Broadcasting live DJ mix · decks, mixer, stems and sampler"
    }
}
fn broadcast_frame(main: [f32; 2], aux: [f32; 2], gain: f32, player_only: bool) -> [f32; 2] {
    std::array::from_fn(|channel| {
        ((main[channel] + if player_only { 0. } else { aux[channel] }) * gain).clamp(-0.98, 0.98)
    })
}
fn encoder(sample_rate: u32, normalize: bool) -> Result<Child, String> {
    let mut command = amp_core::command("ffmpeg");
    command
        .args([
            "-nostdin",
            "-v",
            "error",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "f32le",
            "-ar",
        ])
        .arg(sample_rate.to_string())
        .args(["-ac", "2", "-i", "pipe:0"]);
    if normalize {
        // The master is already normalized before this tap. Protect peaks
        // without applying a second loudness follower across transitions.
        command.args([
            "-af",
            "alimiter=limit=0.84139514:attack=5:release=60:level=false:latency=true",
        ]);
    }
    command
        .args([
            "-c:a",
            "libmp3lame",
            "-b:a",
            "256k",
            "-reservoir",
            "0",
            "-f",
            "mp3",
            "-flush_packets",
            "1",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())
}
struct Sender {
    main: Option<rtrb::Consumer<[f32; 2]>>,
    samples: Option<rtrb::Consumer<[f32; 2]>>,
    sample_rate: u32,
    normalize: bool,
    address: String,
    destination: Destination,
    player_only: Arc<AtomicBool>,
    level: Arc<AtomicU32>,
    muted: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    confirmed_audio: Arc<Mutex<Option<std::time::Instant>>>,
    child: Arc<Mutex<Child>>,
    direct: Arc<Mutex<Option<live_direct::Output>>>,
    status: Arc<Mutex<String>>,
    session: Option<String>,
}
impl Sender {
    fn run(mut self) {
        let result = self.run_loop();
        *self.confirmed_audio.lock().unwrap() = None;
        *self.status.lock().unwrap() = match result {
            Ok(()) => "Live broadcast stopped".into(),
            Err(error) => format!("Live broadcast stopped: {error}"),
        };
        self.stop.store(true, Relaxed);
        {
            let mut child = self.child.lock().unwrap();
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(session) = &self.session {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(2)))
                .proxy(None)
                .max_redirects(0)
                .build()
                .into();
            if let Ok(request) = self.destination.post(&agent, &self.address, "stop") {
                let _ = request.header("x-amp-live-session", session).send_empty();
            }
        }
    }
    fn connect(
        &self,
        agent: &ureq::Agent,
        deadline: std::time::Instant,
    ) -> Result<serde_json::Value, String> {
        loop {
            if self.stop.load(Relaxed) {
                return Err("Cancelled".into());
            }
            let mut request = self.destination.post(agent, &self.address, "start")?;
            if let Some(previous) = &self.session {
                request = request.header("x-amp-previous-session", previous);
            }
            let result = request.send_empty();
            match result {
                Ok(mut response) => {
                    return response.body_mut().read_json().map_err(|e| e.to_string());
                }
                Err(error) => {
                    let denied = matches!(&error,ureq::Error::StatusCode(code) if *code<500);
                    if self.session.is_none() || denied || std::time::Instant::now() >= deadline {
                        return Err(format!("Could not resume live owner: {error}"));
                    }
                    *self.status.lock().unwrap() =
                        "Network interrupted · reconnecting current output…".into();
                    if !wait_or_cancel(&self.stop, std::time::Duration::from_secs(4)) {
                        return Err("Cancelled".into());
                    }
                }
            }
        }
    }
    fn run_loop(&mut self) -> Result<(), String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(2)))
            .proxy(None)
            .max_redirects(0)
            .build()
            .into();
        if let Destination::Receiver { server_id } = &self.destination {
            use crate::device_pairing::{Pairing, ensure_receiver};
            match ensure_receiver(&agent, &format!("http://{}", self.address), server_id) {
                Pairing::Paired => {}
                Pairing::Pending => return Err("Approve this computer on the server first".into()),
                Pairing::Banned | Pairing::Blocked => {
                    return Err("This computer cannot cast to these speakers".into());
                }
                Pairing::Unavailable => return Err("Could not pair with the server".into()),
            }
        }
        let mut first = true;
        let mut last_audio = std::time::Instant::now();
        loop {
            if self.stop.load(Relaxed) {
                return Ok(());
            }
            if last_audio.elapsed() > std::time::Duration::from_secs(60) {
                return Err("Live audio could not reconnect within 60 seconds".into());
            }
            let direct_only = matches!(self.destination, Destination::Direct);
            let response = if direct_only {
                serde_json::Value::Null
            } else {
                self.connect(&agent, last_audio + std::time::Duration::from_secs(60))?
            };
            let token = if direct_only {
                None
            } else {
                Some(
                    response["session"]
                        .as_str()
                        .ok_or("Server does not support live broadcast")?
                        .to_owned(),
                )
            };
            self.session = token.clone();
            let sequenced = response["upload_sequence"].as_bool().unwrap_or(false);
            let guarded = response["guarded_resume"].as_bool().unwrap_or(false);
            let mut main = self.main.take().ok_or("Master output tap unavailable")?;
            let mut samples = self.samples.take();
            // A resumed stream starts at current PCM, never at a backlog from a Wi-Fi roam.
            while main.pop().is_ok() {}
            if let Some(samples) = &mut samples {
                while samples.pop().is_ok() {}
            }
            let (mut input, mut output) = {
                let mut child = self.child.lock().unwrap();
                if !first {
                    *child = encoder(self.sample_rate, self.normalize)?;
                }
                first = false;
                (
                    child.stdin.take().ok_or("Encoder input unavailable")?,
                    child.stdout.take().ok_or("Encoder output unavailable")?,
                )
            };
            let attempt_stop = Arc::new(AtomicBool::new(false));
            let writer_stop = attempt_stop.clone();
            let stopped = self.stop.clone();
            let level = self.level.clone();
            let muted = self.muted.clone();
            let player_only = self.player_only.clone();
            let writer = std::thread::spawn(move || {
                let mut bytes = Vec::with_capacity(8192);
                let mut source = player_only.load(std::sync::atomic::Ordering::Acquire);
                while !writer_stop.load(Relaxed) && !stopped.load(Relaxed) {
                    bytes.clear();
                    let current = player_only.load(std::sync::atomic::Ordering::Acquire);
                    if current != source {
                        while main.pop().is_ok() {}
                        if let Some(samples) = &mut samples {
                            while samples.pop().is_ok() {}
                        }
                        source = current;
                    }
                    for _ in 0..1024 {
                        let Ok(frame) = main.pop() else { break };
                        let aux = samples
                            .as_mut()
                            .and_then(|s| s.pop().ok())
                            .unwrap_or([0.; 2]);
                        let gain = if muted.load(Relaxed) {
                            0.
                        } else {
                            f32::from_bits(level.load(Relaxed))
                        };
                        for sample in broadcast_frame(frame, aux, gain, source) {
                            bytes.extend_from_slice(&sample.to_le_bytes());
                        }
                    }
                    if bytes.is_empty() {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    } else if input.write_all(&bytes).is_err() {
                        break;
                    }
                }
                (main, samples)
            });
            *self.status.lock().unwrap() =
                source_label(self.player_only.load(std::sync::atomic::Ordering::Acquire)).into();
            let outcome = (|| -> Result<(), String> {
                let mut bytes = [0; 8192];
                let mut sequence = response["next_sequence"].as_u64().unwrap_or(0);
                while !self.stop.load(Relaxed) {
                    let n = output.read(&mut bytes).map_err(|e| e.to_string())?;
                    if n == 0 {
                        return Err("Live encoder ended".into());
                    }
                    if let Some(direct) = self.direct.lock().unwrap().as_ref() {
                        direct.publish(&bytes[..n]);
                    }
                    if let Some(token) = &token {
                        upload(
                            &agent,
                            &self.address,
                            &self.destination,
                            token,
                            sequenced.then_some(sequence),
                            &bytes[..n],
                            &self.stop,
                        )?;
                    }
                    last_audio = std::time::Instant::now();
                    *self.confirmed_audio.lock().unwrap() = Some(last_audio);
                    sequence = sequence
                        .checked_add(1)
                        .ok_or("Live upload sequence exhausted")?;
                }
                Ok(())
            })();
            *self.confirmed_audio.lock().unwrap() = None;
            attempt_stop.store(true, Relaxed);
            {
                let mut child = self.child.lock().unwrap();
                let _ = child.kill();
                let _ = child.wait();
            }
            let (main, samples) = writer.join().map_err(|_| "Live audio writer stopped")?;
            self.main = Some(main);
            self.samples = samples;
            if self.stop.load(Relaxed) {
                return Ok(());
            }
            if !guarded {
                return outcome;
            }
            *self.status.lock().unwrap() =
                "Network interrupted · reconnecting current output…".into();
            if !wait_or_cancel(&self.stop, std::time::Duration::from_millis(250)) {
                return Ok(());
            }
        }
    }
}
fn wait_or_cancel(stop: &AtomicBool, duration: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        if stop.load(Relaxed) {
            return false;
        }
        std::thread::sleep(
            deadline
                .saturating_duration_since(std::time::Instant::now())
                .min(std::time::Duration::from_millis(25)),
        );
    }
    !stop.load(Relaxed)
}
fn upload(
    agent: &ureq::Agent,
    address: &str,
    destination: &Destination,
    token: &str,
    sequence: Option<u64>,
    bytes: &[u8],
    stopped: &AtomicBool,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut attempts = 0;
    loop {
        if stopped.load(Relaxed) {
            return Err("Live upload cancelled".into());
        }
        let mut request = destination
            .post(agent, address, "audio")?
            .header("x-amp-live-session", token);
        if let Some(sequence) = sequence {
            request = request.header("x-amp-live-sequence", sequence.to_string());
        }
        let result = request
            .config()
            .timeout_global(Some(
                deadline
                    .saturating_duration_since(std::time::Instant::now())
                    .max(std::time::Duration::from_millis(1)),
            ))
            .build()
            .send(bytes);
        match result {
            Ok(_) => return Ok(()),
            Err(error) => {
                let retryable = !matches!(&error, ureq::Error::StatusCode(code) if *code < 500);
                attempts += 1;
                if sequence.is_none()
                    || !retryable
                    || attempts >= 3
                    || std::time::Instant::now() >= deadline
                {
                    return Err(format!("Live upload interrupted: {error}"));
                }
                std::thread::sleep(std::time::Duration::from_millis(50 * attempts));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_owner_frame_keeps_sampler_private_for_player_and_includes_it_for_dj() {
        let mode = AtomicBool::new(true);
        let main = [0.03, 0.04];
        let sampler = [0.02, 0.01];
        let player = broadcast_frame(main, sampler, 0.5, mode.load(Relaxed));
        assert!((player[0] - 0.015).abs() < 1e-7 && (player[1] - 0.02).abs() < 1e-7);
        mode.store(false, Relaxed);
        let dj = broadcast_frame(main, sampler, 0.5, mode.load(Relaxed));
        assert!((dj[0] - 0.025).abs() < 1e-7 && (dj[1] - 0.025).abs() < 1e-7);
        mode.store(true, Relaxed);
        assert_eq!(
            broadcast_frame(main, sampler, 0.5, mode.load(Relaxed)),
            player
        );
    }
    #[test]
    fn cancelled_backoff_stops_promptly() {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            signal.store(true, Relaxed);
        });
        let started = std::time::Instant::now();
        assert!(!wait_or_cancel(&stop, std::time::Duration::from_secs(4)));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        worker.join().unwrap();
    }
    #[test]
    #[ignore = "requires FFmpeg; synthetic PCM and injected five-second transport outage, no audio hardware"]
    fn supervised_sender_recovers_current_pcm_after_five_second_transport_outage() {
        use axum::response::IntoResponse;
        let root = tempfile::tempdir().unwrap();
        let server = amp_cast::Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let offline = Arc::new(AtomicBool::new(false));
        let failed = offline.clone();
        let attempts = Arc::new(Mutex::new(Vec::<bool>::new()));
        let requests = attempts.clone();
        let app = amp_cast::router(server.clone()).layer(axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                let failed = failed.clone();
                let requests = requests.clone();
                async move {
                    if request.uri().path() == "/api/live/start" {
                        requests
                            .lock()
                            .unwrap()
                            .push(request.headers().contains_key("x-amp-previous-session"));
                    }
                    if failed.load(Relaxed) && request.uri().path().starts_with("/api/live/") {
                        return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response();
                    }
                    next.run(request).await
                }
            },
        ));
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let address = listener.local_addr().unwrap().to_string();
        runtime.spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let (mut producer, main) = rtrb::RingBuffer::new(44100);
        let stop = Arc::new(AtomicBool::new(false));
        let feed_stop = stop.clone();
        let frequency = Arc::new(AtomicU32::new(440));
        let tone = frequency.clone();
        let feed = std::thread::spawn(move || {
            let mut phase = 0f32;
            while !feed_stop.load(Relaxed) {
                for _ in 0..1024 {
                    phase = (phase + std::f32::consts::TAU * tone.load(Relaxed) as f32 / 44100.)
                        % std::f32::consts::TAU;
                    let frame = phase.sin() * 0.1;
                    let _ = producer.push([frame, frame]);
                }
                std::thread::sleep(std::time::Duration::from_millis(23));
            }
        });
        let child = Arc::new(Mutex::new(encoder(44100, false).unwrap()));
        let status = Arc::new(Mutex::new(String::new()));
        let direct = Arc::new(Mutex::new(None));
        let sender = Sender {
            main: Some(main),
            samples: None,
            sample_rate: 44100,
            normalize: false,
            address: address.clone(),
            destination: Destination::Broadcast {
                password: String::new(),
            },
            player_only: Arc::new(AtomicBool::new(true)),
            level: Arc::new(AtomicU32::new(1f32.to_bits())),
            muted: Arc::new(AtomicBool::new(false)),
            stop: stop.clone(),
            confirmed_audio: Arc::new(Mutex::new(None)),
            child: child.clone(),
            direct: direct.clone(),
            status: status.clone(),
            session: None,
        };
        let worker = std::thread::spawn(move || sender.run());
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(1)))
            .proxy(None)
            .build()
            .into();
        let manifest = |agent: &ureq::Agent| {
            agent
                .get(format!("http://{address}/api/audio/manifest"))
                .call()
                .ok()
                .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
        };
        let started = std::time::Instant::now();
        let first = loop {
            if let Some(value) = manifest(&agent) {
                break value;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(8),
                "{}",
                status.lock().unwrap()
            );
            std::thread::sleep(std::time::Duration::from_millis(30));
        };
        frequency.store(880, Relaxed);
        offline.store(true, Relaxed);
        std::thread::sleep(std::time::Duration::from_secs(5));
        offline.store(false, Relaxed);
        let resumed_at = std::time::Instant::now();
        let resumed = loop {
            if let Some(value) = manifest(&agent)
                && value["epoch"] != first["epoch"]
            {
                break value;
            }
            assert!(
                resumed_at.elapsed() < std::time::Duration::from_secs(10),
                "{}",
                status.lock().unwrap()
            );
            std::thread::sleep(std::time::Duration::from_millis(30));
        };
        let epoch = resumed["epoch"].as_str().unwrap();
        let sequence = resumed["start_sequence"].as_u64().unwrap();
        let encoded = agent
            .get(format!(
                "http://{address}/api/audio/chunks/{sequence}?epoch={epoch}"
            ))
            .call()
            .unwrap()
            .body_mut()
            .read_to_vec()
            .unwrap();
        let file = root.path().join("resumed.mp3");
        std::fs::write(&file, encoded).unwrap();
        let decoded = amp_core::command("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args(["-f", "s16le", "pipe:1"])
            .output()
            .unwrap();
        assert!(
            decoded.status.success(),
            "{}",
            String::from_utf8_lossy(&decoded.stderr)
        );
        let samples: Vec<_> = decoded
            .stdout
            .as_chunks::<4>()
            .0
            .iter()
            .map(|frame| i16::from_le_bytes([frame[0], frame[1]]))
            .collect();
        assert!(samples.len() > 4096);
        // Ignore codec priming and measure narrow-band energy rather than counting
        // zero crossings in low-level MP3 quantization noise.
        let window = &samples[2048..samples.len().min(10240)];
        let power = |hz: f64| {
            let (real, imag) = window
                .iter()
                .enumerate()
                .fold((0., 0.), |(r, i), (n, sample)| {
                    let phase = std::f64::consts::TAU * hz * n as f64 / 44100.;
                    (
                        r + *sample as f64 * phase.cos(),
                        i + *sample as f64 * phase.sin(),
                    )
                });
            real * real + imag * imag
        };
        assert!(
            power(880.) > power(440.) * 8.,
            "resumed stale440Hz PCM instead of current880Hz"
        );
        let requests = attempts.lock().unwrap().clone();
        assert!(!requests[0]);
        assert!(requests[1..].iter().all(|guarded| *guarded));
        // A deliberate new owner must win; automatic recovery must not steal it back.
        let next: serde_json::Value = agent
            .post(format!("http://{address}/api/live/start"))
            .send_empty()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap();
        let next_token = next["session"].as_str().unwrap();
        let stopped_at = std::time::Instant::now();
        while !stop.load(Relaxed) {
            assert!(
                stopped_at.elapsed() < std::time::Duration::from_secs(5),
                "producer tried to reclaim a new owner"
            );
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        worker.join().unwrap();
        feed.join().unwrap();
        assert_eq!(
            agent
                .post(format!("http://{address}/api/live/audio"))
                .header("x-amp-live-session", next_token)
                .send(b"new owner remains active")
                .unwrap()
                .status()
                .as_u16(),
            204
        );
        runtime.block_on(server.shutdown());
    }
    #[test]
    fn lost_ack_retries_identical_upload_only_when_server_supports_sequences() {
        use std::net::TcpListener;
        fn run(sequenced: bool) -> Vec<Vec<u8>> {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let worker = std::thread::spawn(move || {
                let mut requests = Vec::new();
                for attempt in 0..if sequenced { 2 } else { 1 } {
                    let (mut stream, _) = listener.accept().unwrap();
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                        .unwrap();
                    let mut data = Vec::new();
                    let mut byte = [0];
                    while !data.ends_with(b"\r\n\r\n") {
                        stream.read_exact(&mut byte).unwrap();
                        data.push(byte[0]);
                    }
                    let header = String::from_utf8_lossy(&data);
                    let length = header
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap();
                    let mut body = vec![0; length];
                    stream.read_exact(&mut body).unwrap();
                    if sequenced {
                        assert!(
                            header
                                .to_ascii_lowercase()
                                .contains("x-amp-live-sequence: 7")
                        );
                    } else {
                        assert!(!header.to_ascii_lowercase().contains("x-amp-live-sequence:"));
                    }
                    requests.push(body);
                    // First response is lost after the server receives the complete immutable body.
                    if attempt > 0 {
                        stream.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                    }
                }
                requests
            });
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .build()
                .into();
            let result = upload(
                &agent,
                &address,
                &Destination::Broadcast {
                    password: "password".into(),
                },
                "session",
                sequenced.then_some(7),
                b"immutable audio",
                &AtomicBool::new(false),
            );
            assert_eq!(result.is_ok(), sequenced);
            worker.join().unwrap()
        }
        let retried = run(true);
        assert_eq!(retried, vec![b"immutable audio".to_vec(); 2]);
        assert_eq!(run(false), vec![b"immutable audio".to_vec()]);
    }
    #[test]
    #[ignore = "requires native audio and FFmpeg; output muted"]
    fn master_tap_encodes_and_streams_through_real_cast_server() {
        check_stream(false);
    }
    #[test]
    #[ignore = "requires native audio and FFmpeg; output muted"]
    fn normalized_master_tap_encodes_and_streams_through_real_cast_server() {
        check_stream(true);
    }
    #[test]
    #[ignore = "requires FFmpeg; real MP3 level preservation, no audio hardware"]
    fn f11_live_encoder_preserves_manual_level_changes_without_a_loudness_follower() {
        use std::io::{Read, Write};
        let root = tempfile::tempdir().unwrap();
        let mut pcm = Vec::new();
        for i in 0..48000 * 12 {
            let level = if i < 48000 * 6 { 0.12 } else { 0.24 };
            let value = level * (std::f32::consts::TAU * 440. * i as f32 / 48000.).sin();
            for _ in 0..2 {
                pcm.extend_from_slice(&value.to_le_bytes());
            }
        }
        let raw = root.path().join("manual-levels.raw");
        std::fs::write(&raw, &pcm).unwrap();
        let original = root.path().join("manual-levels.wav");
        assert!(
            amp_core::command("ffmpeg")
                .args([
                    "-v", "error", "-y", "-f", "f32le", "-ar", "48000", "-ac", "2", "-i"
                ])
                .arg(&raw)
                .arg(&original)
                .status()
                .unwrap()
                .success()
        );
        for protect in [false, true] {
            let mut child = encoder(48000, protect).unwrap();
            let mut input = child.stdin.take().unwrap();
            let data = pcm.clone();
            let writer = std::thread::spawn(move || input.write_all(&data));
            let mut mp3 = Vec::new();
            child.stdout.take().unwrap().read_to_end(&mut mp3).unwrap();
            writer.join().unwrap().unwrap();
            assert!(child.wait().unwrap().success());
            let output = root.path().join(format!("protected-{protect}.mp3"));
            std::fs::write(&output, mp3).unwrap();
            for first in [true, false] {
                let profile = amp_core::energy_profile::Profile {
                    version: 2,
                    duration: 12.,
                    step: 1.,
                    curve: vec![0.5; 12],
                    sections: vec![
                        amp_core::energy_profile::Section {
                            id: "quiet".into(),
                            name: "Quiet".into(),
                            start: 0.,
                            end: 6.,
                            energy: if first { 0.9 } else { 0.1 },
                            ..Default::default()
                        },
                        amp_core::energy_profile::Section {
                            id: "loud".into(),
                            name: "Loud".into(),
                            start: 6.,
                            end: 12.,
                            energy: if first { 0.1 } else { 0.9 },
                            ..Default::default()
                        },
                    ],
                };
                let before = amp_core::loudness::measure_mix(&original, &profile)
                    .unwrap()
                    .loudness;
                let after = amp_core::loudness::measure_mix(&output, &profile)
                    .unwrap()
                    .loudness;
                assert!(
                    (after.integrated_lufs - before.integrated_lufs).abs() <= 0.5,
                    "protect={protect}, quiet={first}: {before:?} -> {after:?}"
                );
                assert!(after.true_peak_dbtp <= -1.);
            }
        }
    }
    fn check_stream(normalize: bool) {
        let root = tempfile::tempdir().unwrap();
        let library = amp_core::Library {
            tracks: vec![],
            tree: amp_core::Folder {
                name: String::new(),
                folders: vec![],
                tracks: vec![],
            },
        };
        let server = amp_cast::Cast::new(root.path().into(), library, None);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let listener = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let app = amp_cast::router(server.clone());
        runtime.spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let main = crate::mixer::Engine::new().unwrap();
        main.set_master(0.);
        let aux = crate::mixer::Engine::new().unwrap();
        aux.set_master(0.);
        let broadcast = if normalize {
            Broadcast::start_source_normalized(
                &main,
                &aux,
                address.clone(),
                Destination::Broadcast {
                    password: String::new(),
                },
                false,
                true,
            )
            .unwrap()
        } else {
            Broadcast::start_source(&main, &aux, address.clone(), String::new(), false).unwrap()
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(5)))
            .proxy(None)
            .build()
            .into();
        let start = std::time::Instant::now();
        loop {
            let s: serde_json::Value = agent
                .get(format!("http://{address}/api/status"))
                .call()
                .unwrap()
                .body_mut()
                .read_json()
                .unwrap();
            if s["running"] == true {
                break;
            }
            assert!(
                start.elapsed().as_secs() < 6,
                "{}",
                broadcast.status.lock().unwrap()
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut response = agent
            .get(format!("http://{address}/listen.mp3"))
            .call()
            .unwrap();
        let mut encoded = [0; 4096];
        response
            .body_mut()
            .as_reader()
            .read_exact(&mut encoded)
            .unwrap();
        let file = root.path().join("live.mp3");
        std::fs::write(&file, encoded).unwrap();
        let result = amp_core::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(file)
            .args(["-t", "0.05", "-f", "f32le", "pipe:1"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!result.stdout.is_empty());
        drop(broadcast);
        main.stop_broadcast_tap();
        aux.stop_broadcast_tap();
        runtime.block_on(server.shutdown());
    }
}
