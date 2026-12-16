//! Headless prepared two-track radio. One PCM timeline and one encoder feed every listener.
use super::*;
use amp_core::{
    Preparation,
    show::{self, SmartPlaylist, Style},
};
use tokio::io::{AsyncReadExt, AsyncWrite, AsyncWriteExt};
const RATE: u64 = 44100;
struct Decoded {
    file: tokio::fs::File,
    _temp: tempfile::TempPath,
    frames: u64,
    index: usize,
    preparation: Preparation,
    rate: f64,
    candidates: Vec<amp_core::transition_report::Candidate>,
    normalization: amp_core::loudness::probe::Decision,
}
/// Immutable source-time evidence retained across every decode retry.
#[derive(Clone)]
struct PlaybackExit {
    preparation: Preparation,
    position: f64,
    bpm: Option<f64>,
}
impl PlaybackExit {
    fn new(preparation: &Preparation, frames: u64, rate: f64) -> Self {
        let position = preparation.cue_in + frames as f64 / RATE as f64 * rate;
        let position = preparation
            .cue_out
            .filter(|end| end.is_finite())
            .map_or(position, |end| position.min(end));
        Self {
            position: preparation
                .analysis
                .as_ref()
                .map_or(position, |a| position.min(a.duration)),
            bpm: preparation
                .bpm
                .filter(|_| amp_core::mix_schedule::timing_reliable(preparation))
                .map(|b| b * rate),
            preparation: preparation.clone(),
        }
    }
}
/// Decoding may finish minutes before a handoff. Review once at that boundary,
/// off the streaming task, rather than trusting the preloaded catalog/PCM.
async fn admit_preloaded(
    cast: Arc<Cast>,
    index: usize,
    decoded_hash: &Option<String>,
    profile: Option<&SmartPlaylist>,
) -> Result<(), String> {
    let Some(rules) = profile.filter(|rules| rules.requires_advisory()) else {
        return Ok(());
    };
    // Timed-out filesystem work cannot be cancelled. Keep its permit inside
    // the worker so repeated station starts cannot queue unlimited NAS reads.
    static ADMISSION: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> = std::sync::OnceLock::new();
    let permit = ADMISSION
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(1)))
        .clone()
        .try_acquire_owned()
        .map_err(|_| "A previous content check is still waiting for storage".to_string())?;
    let worker = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let track = cast.tracks.get(index).ok_or("Track unavailable")?;
        let path = amp_core::resolve(&cast.root, &track.path).map_err(|e| e.to_string())?;
        Ok::<_, String>(amp_core::Track {
            path: track.path.clone(),
            title: track.title.clone(),
            preparation: amp_core::preparation::load(&path)?,
        })
    });
    let fresh = tokio::time::timeout(std::time::Duration::from_secs(1), worker)
        .await
        .map_err(|_| "Preloaded content check timed out; incoming audio was not aired".to_string())?
        .map_err(|_| "Content review worker stopped".to_string())??;
    if *decoded_hash != fresh.preparation.source_sha256 || !rules.allows_content(&fresh) {
        return Err("Preloaded song changed or no longer meets this mix's content settings".into());
    }
    Ok(())
}
struct AbortTask<T>(tokio::task::JoinHandle<T>);
impl<T> Drop for AbortTask<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}
fn fade_seconds() -> f64 {
    std::env::var("AMP_CAST_FADE_SECONDS")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(3.)
        .clamp(0.1, 30.)
}
fn entry(p: &Preparation, profile: Option<&SmartPlaylist>, target: Option<f64>) -> f64 {
    if profile.is_some_and(|r| r.style == Style::Hype && r.use_manual_cues)
        && let Some(seconds) = amp_core::hype_sections::marked_entry(p)
    {
        return seconds;
    }
    if profile.is_some_and(|r| r.style == Style::Hype) {
        return amp_core::hype_sections::entry(p).unwrap_or(p.cue_in);
    }
    if profile.is_some() {
        return amp_core::energy_profile::automatic_entry(
            p,
            target.map_or(0.5, |e| (e - 1.) / 9.),
            8.,
        )
        .map_or(p.cue_in, |choice| choice.seconds);
    }
    // Finite queues use profile=None. Keep their existing entry behavior;
    // this shared automatic policy applies to Smart station selection only.
    if amp_core::energy_profile::mixing_allowed(p)
        && let Some(activity) = amp_core::energy_profile::mixing_profile(p)
        && let Some(section) = activity.entry(
            target.map_or(0.5, |e| (e - 1.) / 9.),
            amp_core::energy_profile::entry_bound(p),
            p.cue_out.unwrap_or(activity.duration),
            8.,
        )
    {
        return section.start.max(p.cue_in);
    }
    p.cue_in
}
/// One session-only start plan for both decoder and handoff alignment.
/// Keep the scalar tempo/landing eligibility identical in both callers.
fn prepare_start(
    preparation: &mut Preparation,
    profile: Option<&SmartPlaylist>,
    target: Option<f64>,
    out_bpm: Option<f64>,
    fade: f64,
) -> f64 {
    preparation.cue_in = entry(preparation, profile, target);
    let rate = out_bpm
        .filter(|_| amp_core::mix_schedule::timing_reliable(preparation))
        .zip(preparation.bpm)
        .and_then(|(out, next)| {
            amp_core::transition_plan::tempo_match(out, 1., next, 0.08).map(|m| m.rate)
        })
        .unwrap_or(1.);
    if profile.is_some()
        && out_bpm.is_some()
        && let Some(plan) =
            amp_core::transition_plan::landing(preparation, preparation.cue_in, rate, fade)
    {
        preparation.cue_in = plan.entry;
    }
    rate
}
async fn decode(
    cast: Arc<Cast>,
    index: usize,
    profile: Option<SmartPlaylist>,
    target: Option<f64>,
    out_bpm: Option<f64>,
) -> Result<Decoded, String> {
    let track = cast.tracks.get(index).ok_or("Track unavailable")?;
    let path = amp_core::resolve(&cast.root, &track.path).map_err(|e| e.to_string())?;
    let fresh = amp_core::Track {
        path: track.path.clone(),
        title: track.title.clone(),
        preparation: amp_core::preparation::load(&path)?,
    };
    if profile
        .as_ref()
        .is_some_and(|rules| !rules.allows_content(&fresh))
    {
        return Err("Song no longer meets this mix's content settings".into());
    }
    let mut preparation = fresh.preparation;
    let rate = prepare_start(
        &mut preparation,
        profile.as_ref(),
        target,
        out_bpm,
        fade_seconds(),
    );
    if profile.as_ref().is_some_and(|r| r.style == Style::Hype)
        && let Some(lull) = amp_core::hype_sections::exit(&preparation, fade_seconds() * rate)
    {
        preparation.cue_out = Some(lull);
    }
    let normalization = amp_core::loudness::probe::prepare(
        &path,
        &preparation,
        amp_core::loudness::settings::load(&cast.root)?.target_lufs,
    )
    .await?;
    let temp = tempfile::NamedTempFile::new()
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let mut command = amp_core::command("ffmpeg");
    // A bounded temporary PCM cache keeps preparation off the streaming loop and memory bounded.
    let duration = preparation
        .cue_out
        .map(|out| out - preparation.cue_in)
        .unwrap_or(7200.)
        .clamp(0.02, 7200.);
    command
        .args(["-nostdin", "-v", "error", "-y", "-ss"])
        .arg(preparation.cue_in.to_string())
        .arg("-t")
        .arg(duration.to_string())
        .arg("-i")
        .arg(&path)
        .args(["-vn", "-ac", "2", "-ar", "44100", "-af"])
        .arg(format!("atempo={rate},volume={}dB", normalization.gain_db))
        .args(["-f", "f32le"])
        .arg(temp.as_os_str());
    let result = tokio::process::Command::from(command)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("Audio preparation unavailable: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "Cannot prepare {}: {}",
            track.title,
            String::from_utf8_lossy(&result.stderr)
                .chars()
                .take(300)
                .collect::<String>()
        ));
    }
    let file = tokio::fs::File::open(&temp)
        .await
        .map_err(|e| e.to_string())?;
    let frames = file.metadata().await.map_err(|e| e.to_string())?.len() / 8;
    if frames == 0 {
        return Err(format!("No audio in {}", track.title));
    }
    Ok(Decoded {
        normalization,
        file,
        _temp: temp,
        frames,
        index,
        preparation,
        rate,
        candidates: Vec::new(),
    })
}
struct Clock {
    limiter: amp_core::limiter::LookaheadLimiter,
    start: tokio::time::Instant,
    frames: u64,
}
fn limit_pcm(limiter: &mut amp_core::limiter::LookaheadLimiter, bytes: &mut [u8]) {
    let (frames, _) = bytes.as_chunks_mut::<8>();
    for frame in frames {
        let input = [
            f32::from_le_bytes(frame[..4].try_into().unwrap()),
            f32::from_le_bytes(frame[4..].try_into().unwrap()),
        ];
        let output = limiter.process(input);
        frame[..4].copy_from_slice(&output[0].to_le_bytes());
        frame[4..].copy_from_slice(&output[1].to_le_bytes());
    }
}
impl Clock {
    async fn write(
        &mut self,
        input: &mut (impl AsyncWrite + Unpin),
        bytes: &mut [u8],
    ) -> Result<(), String> {
        limit_pcm(&mut self.limiter, bytes);
        self.frames += bytes.len() as u64 / 8;
        tokio::time::timeout(std::time::Duration::from_secs(15), input.write_all(bytes))
            .await
            .map_err(|_| "Station encoder stopped accepting audio".to_string())?
            .map_err(|e| e.to_string())?;
        tokio::time::sleep_until(
            self.start + std::time::Duration::from_secs_f64(self.frames as f64 / RATE as f64),
        )
        .await;
        Ok(())
    }
}
async fn emit(
    decoded: &mut Decoded,
    frames: u64,
    input: &mut (impl AsyncWrite + Unpin),
    clock: &mut Clock,
) -> Result<(), String> {
    let mut remaining = frames;
    let mut buffer = [0u8; 8192];
    while remaining > 0 {
        let n = (remaining.min(1024) * 8) as usize;
        decoded
            .file
            .read_exact(&mut buffer[..n])
            .await
            .map_err(|e| e.to_string())?;
        clock.write(input, &mut buffer[..n]).await?;
        remaining -= n as u64 / 8;
    }
    Ok(())
}
struct Prefetched {
    decoded: Result<Decoded, String>,
    emitted: u64,
}
/// Decoder completion is an event, alongside one bounded outgoing PCM write.
/// Finish an in-flight write even when preparation wins: cancelling write_all
/// could lose or duplicate samples. No polling and no abandoned decoder task.
async fn prefetch_during_audio(
    prefetch: &mut AbortTask<Result<Decoded, String>>,
    current: &mut Decoded,
    before: u64,
    input: &mut (impl AsyncWrite + Unpin),
    clock: &mut Clock,
) -> Result<Prefetched, String> {
    let mut emitted = 0;
    let result = loop {
        if emitted == before {
            break (&mut prefetch.0).await;
        }
        let frames = (before - emitted).min(1024);
        let ready = {
            let emission = emit(current, frames, input, clock);
            tokio::pin!(emission);
            tokio::select! {
                biased;
                ready = &mut prefetch.0 => {
                    emission.await?;
                    Some(ready)
                }
                written = &mut emission => {
                    written?;
                    None
                }
            }
        };
        emitted += frames;
        if let Some(ready) = ready {
            break ready;
        }
    };
    Ok(Prefetched {
        decoded: result
            .map_err(|error| error.to_string())
            .and_then(|next| next),
        emitted,
    })
}
struct HandoffPlan {
    before: u64,
    overlap: u64,
    unquantized_reason: Option<String>,
}
/// Plan only from the PCM/preparation that actually completed decoding.
fn prepared_handoff(
    current: &Decoded,
    incoming: &Decoded,
    consumed: u64,
    max_overlap: u64,
) -> HandoffPlan {
    let remaining = current.frames.saturating_sub(consumed);
    let overlap = max_overlap.min(remaining).min(incoming.frames / 2);
    let mut plan = HandoffPlan {
        before: remaining - overlap,
        overlap,
        unquantized_reason: None,
    };
    match amp_core::mix_schedule::aligned_before(
        &current.preparation,
        &incoming.preparation,
        incoming.preparation.cue_in,
        current.preparation.cue_in + (consumed + plan.before) as f64 / RATE as f64 * current.rate,
        amp_core::mix_schedule::Timing::Beat,
        [current.rate, incoming.rate],
    ) {
        Ok(Some(aligned)) => {
            let frame = ((aligned - current.preparation.cue_in) / current.rate * RATE as f64)
                .max(0.) as u64;
            if frame > consumed + RATE {
                plan.before = frame - consumed;
            } else {
                plan.unquantized_reason =
                    Some("Observed boundary has insufficient remaining lead".into());
            }
        }
        Ok(None) => {}
        Err(reason) => plan.unquantized_reason = Some(reason),
    }
    plan
}
#[derive(Clone)]
struct SmartSession {
    cycle: std::sync::Arc<std::sync::Mutex<amp_core::smart_cycle::SmartCycle>>,
    library: String,
    /// Session clock for the playlist's learned energy curve.
    started: std::time::Instant,
}
impl SmartSession {
    fn new(cast: &Cast) -> Self {
        Self {
            cycle: Default::default(),
            library: cast
                .library_id
                .clone()
                .unwrap_or_else(|| cast.root.to_string_lossy().into_owned()),
            started: std::time::Instant::now(),
        }
    }
    /// Bind once before both ranking and decoder preparation; retries retain it.
    fn selection_target(&self, cast: &Cast, p: &SmartPlaylist, base: Option<f64>) -> Option<f64> {
        let learning = amp_core::playlist_learning::Learning::load(&cast.root, &p.id);
        learning
            .target(base, self.started.elapsed().as_secs_f64() / 60.)
            .or(base)
    }
    fn pick(
        &self,
        cast: &Cast,
        p: &SmartPlaylist,
        current: Option<usize>,
        target: Option<f64>,
    ) -> Result<usize, String> {
        self.pick_with_snapshot(cast, p, current, target, None, None, None)
    }
    #[allow(clippy::too_many_arguments)]
    fn pick_with_snapshot(
        &self,
        cast: &Cast,
        p: &SmartPlaylist,
        current: Option<usize>,
        target: Option<f64>,
        snapshot: Option<&Preparation>,
        outgoing_position: Option<f64>,
        out_bpm: Option<f64>,
    ) -> Result<usize, String> {
        // Same learning file the desktop writes (shared library folder):
        // learned energy for this point in the session, rested songs and
        // flagged jumps. Never changes which songs are eligible.
        let learning = amp_core::playlist_learning::Learning::load(&cast.root, &p.id);
        let entry_plan = |track: &amp_core::Track| {
            let mut planned = track.preparation.clone();
            prepare_start(&mut planned, Some(p), target, out_bpm, fade_seconds());
            let at = planned.cue_in;
            Ok((
                at,
                amp_core::energy_profile::mixing_profile(&track.preparation)
                    .and_then(|profile| profile.at(at)),
            ))
        };
        self.cycle
            .lock()
            .unwrap()
            .ranked_with_context(
                &self.library,
                p,
                &cast.tracks,
                current,
                target,
                amp_core::show::RankingContext {
                    preparation: snapshot,
                    outgoing_energy: None,
                    outgoing_position,
                    entry_plan: Some(&entry_plan),
                    learning: Some(&learning),
                },
            )
            .first()
            .copied()
            .ok_or_else(|| "No playable eligible songs remain in Smart Playlist".into())
    }
    fn played(&self, cast: &Cast, p: &SmartPlaylist, index: usize) {
        self.cycle
            .lock()
            .unwrap()
            .played(&self.library, &p.id, &cast.tracks[index]);
    }
    fn failed(&self, cast: &Cast, p: &SmartPlaylist, index: usize) {
        self.cycle
            .lock()
            .unwrap()
            .failed(&self.library, &p.id, &cast.tracks[index]);
    }
}
fn pick(
    cast: &Cast,
    profile: Option<&SmartPlaylist>,
    indices: &[usize],
    cursor: &mut usize,
    current: Option<usize>,
    recent: &[String],
    target: Option<f64>,
) -> Result<usize, String> {
    if let Some(p) = profile {
        show::choose(p, &cast.tracks, current, recent, target, 0)
            .ok_or_else(|| "No eligible songs remain in Smart Playlist".into())
    } else {
        for _ in 0..indices.len() {
            let index = indices[*cursor % indices.len()];
            *cursor += 1;
            if !current
                .and_then(|i| cast.tracks.get(i))
                .zip(cast.tracks.get(index))
                .is_some_and(|(out, next)| amp_core::song_identity::same_song(out, next))
            {
                return Ok(index);
            }
        }
        Err("No distinct next song remains in this playlist".into())
    }
}
/// A corrupt/missing candidate must not take an otherwise healthy station down.
/// Exclusions are local to this preparation attempt, never saved to library rules.
#[allow(clippy::too_many_arguments)]
async fn prepare_next(
    cast: Arc<Cast>,
    first: usize,
    mut profile: Option<SmartPlaylist>,
    indices: Vec<usize>,
    current: Option<usize>,
    recent: Vec<String>,
    target: Option<f64>,
    bpm: Option<f64>,
    cycle: Option<SmartSession>,
    outgoing: Option<PlaybackExit>,
) -> Result<Decoded, String> {
    let mut index = first;
    let mut failed = std::collections::HashSet::new();
    let mut cursor = indices.iter().position(|i| *i == first).unwrap_or(0) + 1;
    let mut errors = Vec::new();
    for _ in 0..cast.tracks.len().min(16) {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(120),
            decode(cast.clone(), index, profile.clone(), target, bpm),
        )
        .await;
        match result {
            Ok(Ok(mut decoded)) => {
                if let Some(cycle) = &cycle
                    && let Ok(history) = cycle.cycle.lock()
                    && history
                        .last_scored()
                        .iter()
                        .any(|(_, selected)| *selected == decoded.index)
                {
                    decoded.candidates = history
                        .last_scored()
                        .iter()
                        .take(8)
                        .filter_map(|(score, index)| {
                            cast.tracks
                                .get(*index)
                                .filter(|_| score.is_finite())
                                .map(|track| amp_core::transition_report::Candidate {
                                    song: super::transition_reports::song(&cast.root, track),
                                    score: Some(*score),
                                })
                        })
                        .collect();
                }
                return Ok(decoded);
            }
            Ok(Err(error)) => errors.push(error),
            Err(_) => errors.push(format!(
                "Audio preparation timed out: {}",
                cast.tracks[index].title
            )),
        }
        failed.insert(index);
        if let (Some(cycle), Some(rules)) = (&cycle, &profile) {
            cycle.failed(&cast, rules, index);
        }
        if let Some(rules) = &mut profile {
            rules.excluded.push(show::song_id(&cast.tracks[index]));
        }
        let start = indices.iter().position(|i| *i == index).unwrap_or(0) + 1;
        let candidates: Vec<_> = indices
            .iter()
            .cycle()
            .skip(start)
            .take(indices.len())
            .copied()
            .filter(|i| !failed.contains(i))
            .filter(|i| {
                !current
                    .and_then(|current| cast.tracks.get(current))
                    .zip(cast.tracks.get(*i))
                    .is_some_and(|(out, next)| amp_core::song_identity::same_song(out, next))
            })
            .collect();
        if candidates.is_empty() {
            break;
        }
        if profile.is_none() {
            cursor = 0;
        }
        let next = if let (Some(cycle), Some(rules)) = (&cycle, &profile) {
            cycle.pick_with_snapshot(
                &cast,
                rules,
                current,
                target,
                outgoing.as_ref().map(|exit| &exit.preparation),
                outgoing.as_ref().map(|exit| exit.position),
                bpm,
            )
        } else {
            pick(
                &cast,
                profile.as_ref(),
                &candidates,
                &mut cursor,
                current,
                &recent,
                target,
            )
        };
        match next {
            Ok(next) if !failed.contains(&next) => index = next,
            _ => break,
        }
    }
    Err(format!(
        "No playable next song after {} attempts: {}",
        errors.len(),
        errors.last().map_or("Playlist empty", String::as_str)
    ))
}
pub(super) async fn validate_selection(
    cast: Arc<Cast>,
    selection: &mut serde_json::Value,
) -> Result<(), String> {
    let indices: Vec<usize> = selection["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64().map(|v| v as usize))
        .collect();
    let mut profile: Option<SmartPlaylist> =
        serde_json::from_value(selection["rules"].clone()).ok();
    let finite = selection["finite"] == true;
    let mut cursor = 0;
    let unavailable = selection["unavailable"].as_u64().unwrap_or(0);
    for (occurrence, &ordered) in indices.iter().take(32).enumerate() {
        let index = if finite {
            ordered
        } else {
            pick(
                &cast,
                profile.as_ref(),
                &indices,
                &mut cursor,
                None,
                &[],
                profile.as_ref().and_then(|p| p.target_energy),
            )?
        };
        let result = probe_track(&cast, index).await;
        if result
            .as_ref()
            .is_err_and(|error| error == "Audio decoder unavailable")
        {
            return Err("Audio decoder unavailable".into());
        }
        if result.is_ok() {
            if finite {
                selection["start_occurrence"] = serde_json::json!(occurrence);
                selection["failed_occurrences"] =
                    serde_json::json!(unavailable + occurrence as u64);
            }
            return Ok(());
        }
        if let Some(profile) = &mut profile {
            profile.excluded.push(show::song_id(&cast.tracks[index]));
        }
    }
    Err("No playable songs found in the first 32 playlist occurrences".into())
}
async fn probe_track(cast: &Cast, index: usize) -> Result<(), String> {
    let track = cast.tracks.get(index).ok_or("Song unavailable")?;
    let path = amp_core::resolve(&cast.root, &track.path).map_err(|_| "Song unavailable")?;
    let mut command = amp_core::command("ffmpeg");
    command
        .args(["-nostdin", "-v", "fatal", "-i"])
        .arg(path)
        .args([
            "-t", "0.05", "-vn", "-ac", "2", "-ar", "44100", "-f", "f32le", "pipe:1",
        ]);
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        tokio::process::Command::from(command)
            .kill_on_drop(true)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| "Audio check timed out")?
    .map_err(|_| "Audio decoder unavailable")?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err("No playable audio".into());
    }
    Ok(())
}
fn finite_next(cast: &Cast, occurrence: usize) -> Option<usize> {
    cast.selection
        .lock()
        .unwrap()
        .as_ref()?
        .get("tracks")?
        .as_array()?
        .get(occurrence)?
        .as_u64()
        .map(|i| i as usize)
}
fn finish_or_next(cast: &Cast, occurrence: usize) -> Option<usize> {
    let mut selection = cast.selection.lock().unwrap();
    let selected = selection.as_mut()?;
    let next = selected["tracks"]
        .as_array()?
        .get(occurrence)
        .and_then(|v| v.as_u64())
        .map(|i| i as usize);
    if next.is_none() {
        selected["queue_closed"] = serde_json::json!(true);
    }
    next
}
async fn prepare_finite(
    cast: Arc<Cast>,
    mut occurrence: usize,
    owner: u64,
) -> Result<Option<(Decoded, usize)>, String> {
    for _ in 0..32 {
        let Some(index) = finish_or_next(&cast, occurrence) else {
            return Ok(None);
        };
        match tokio::time::timeout(
            std::time::Duration::from_secs(120),
            decode(cast.clone(), index, None, None, None),
        )
        .await
        {
            Ok(Ok(decoded)) => return Ok(Some((decoded, occurrence))),
            _ => {
                let mut station = cast.station.lock().await;
                if station.generation != owner {
                    return Err("Player owner changed".into());
                }
                station.player_failures += 1;
                station.player_last_issue=Some("Skipped a queued song with unavailable or invalid audio. Its saved playlist reference was kept.".into());
                occurrence += 1;
            }
        }
    }
    Err("Too many unavailable queued songs in a row. Playback stopped; repair the source and retry.".into())
}
pub(super) async fn broadcast(cast: Arc<Cast>, owner: u64) -> Result<(), String> {
    let selection = cast.selection.lock().unwrap().clone();
    let indices: Vec<usize> = selection
        .as_ref()
        .and_then(|v| v["tracks"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64().map(|v| v as usize))
                .collect()
        })
        .unwrap_or_else(|| (0..cast.tracks.len()).collect());
    let finite = selection.as_ref().is_some_and(|v| v["finite"] == true);
    let mut occurrence = selection
        .as_ref()
        .and_then(|v| v["start_occurrence"].as_u64())
        .unwrap_or(0) as usize;
    let mut profile: Option<SmartPlaylist> = selection
        .as_ref()
        .and_then(|v| serde_json::from_value(v["rules"].clone()).ok());
    let cycle = SmartSession::new(&cast);
    let mut cursor = 0;
    let mut recent = Vec::new();
    let mut target = profile.as_ref().and_then(|p| p.target_energy);
    let first_target = profile
        .as_ref()
        .map_or(target, |p| cycle.selection_target(&cast, p, target));
    let first = if let Some(p) = &profile {
        cycle.pick(&cast, p, None, first_target)?
    } else {
        pick(&cast, None, &indices, &mut cursor, None, &recent, target)?
    };
    let mut current = if finite {
        let (decoded, actual) = prepare_finite(cast.clone(), occurrence, owner)
            .await?
            .ok_or("No playable songs remain")?;
        occurrence = actual;
        decoded
    } else {
        prepare_next(
            cast.clone(),
            first,
            profile.clone(),
            indices.clone(),
            None,
            recent.clone(),
            first_target,
            None,
            Some(cycle.clone()),
            None,
        )
        .await?
    };
    if profile.is_none() {
        cursor = indices
            .iter()
            .position(|i| *i == current.index)
            .unwrap_or(0)
            + 1;
    }
    let mut progression = profile
        .as_ref()
        .and_then(|p| p.energy_progression.as_ref())
        .map(|plan| {
            show::Progression::new(
                show::energy(&current.preparation).unwrap_or(5.),
                plan.target,
                plan.transitions,
                plan.hold,
            )
            .and_then(|p| p.with_arc(plan.arc))
        })
        .transpose()?;
    let mut command = amp_core::command("ffmpeg");
    // The mixer supplies a known PCM format. Probing a live pipe holds its
    // first audio for several seconds before any Cast receiver can play it.
    command.args([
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
        "44100",
        "-ac",
        "2",
        "-i",
        "pipe:0",
        "-c:a",
        "libmp3lame",
        "-b:a",
        "192k",
        "-write_xing",
        "0",
        "-id3v2_version",
        "0",
        "-flush_packets",
        "1",
        "-f",
        "mp3",
        "pipe:1",
    ]);
    let mut encoder = tokio::process::Command::from(command)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = encoder.stdin.take().ok_or("Encoder input unavailable")?;
    let mut output = encoder.stdout.take().ok_or("Encoder output unavailable")?;
    let sender = cast.audio.clone();
    let stream_cast = cast.clone();
    let output_task = tokio::spawn(async move {
        let mut buffer = [0u8; 4096];
        while let Ok(n) = output.read(&mut buffer).await {
            if n == 0 {
                break;
            }
            let mut station = stream_cast.station.lock().await;
            if station.generation != owner || !station.running {
                break;
            }
            station.audio_ready = true;
            stream_cast.recovery.push(&buffer[..n]);
            let _ = sender.send(Bytes::copy_from_slice(&buffer[..n]));
        }
    });
    let mut output_guard = AbortTask(output_task);
    let mut clock = Clock {
        limiter: amp_core::limiter::LookaheadLimiter::new(RATE as u32),
        start: tokio::time::Instant::now(),
        frames: 0,
    };
    let mut consumed = 0;
    let mut mix_revision = 0;
    loop {
        {
            let mut station = cast.station.lock().await;
            if station.generation != owner {
                return Ok(());
            }
            station.now_playing = Some(cast.tracks[current.index].title.clone());
            station.current_index = Some(current.index);
        }
        if finite {
            // Occurrences retain normal order and duplicates; only invalid audio
            // is skipped, explicitly counted without changing saved references.
            let pending = finite_next(&cast, occurrence + 1).map(|_| {
                let source = cast.clone();
                AbortTask(tokio::spawn(async move {
                    prepare_finite(source, occurrence + 1, owner).await
                }))
            });
            let remaining = current.frames.saturating_sub(consumed);
            emit(&mut current, remaining, &mut input, &mut clock).await?;
            let next = if let Some(mut task) = pending {
                (&mut task.0)
                    .await
                    .map_err(|_| "Queued song preparation stopped")??
            } else {
                prepare_finite(cast.clone(), occurrence + 1, owner).await?
            };
            if let Some((next, actual)) = next {
                current = next;
                occurrence = actual;
                consumed = 0;
                continue;
            }
            input
                .shutdown()
                .await
                .map_err(|_| "Encoder could not finish")?;
            drop(input);
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), encoder.wait()).await;
            let _ =
                tokio::time::timeout(std::time::Duration::from_secs(2), &mut output_guard.0).await;
            return Ok(());
        }
        let requested = cast.mix.lock().unwrap().clone();
        if requested.revision != mix_revision {
            if profile.is_none() {
                let mut rules = show::Settings::default().playlists.remove(0);
                rules.allowed = indices
                    .iter()
                    .map(|i| show::song_id(&cast.tracks[*i]))
                    .collect();
                rules.restrict_allowed = true;
                rules.fallback = show::Fallback::RelaxRecent;
                profile = Some(rules);
            }
            if let Some(rules) = &mut profile {
                if let Some(style) = requested.style {
                    rules.style = style;
                }
                rules.target_energy = requested.target;
                target = requested.target;
            }
            progression = requested
                .transitions
                .map(|n| {
                    show::Progression::new(
                        show::energy(&current.preparation).unwrap_or(5.),
                        requested.target.unwrap_or(5.),
                        n,
                        requested.hold,
                    )
                })
                .transpose()?;
            mix_revision = requested.revision;
            cast.station.lock().await.mix_revision = mix_revision;
        }
        if let Some(p) = &profile {
            if consumed == 0 {
                let first_frames = current.frames.min(1024);
                emit(&mut current, first_frames, &mut input, &mut clock).await?;
                consumed = first_frames;
            }
            cycle.played(&cast, p, current.index);
        }
        recent.push(show::song_id(&cast.tracks[current.index]));
        if recent.len() > 100 {
            recent.remove(0);
        }
        if let Some(plan) = &progression {
            target = Some(plan.next());
        }
        let selection_target = profile.as_ref().and_then(|p| {
            let base = target.or_else(|| {
                let progress = (clock.frames as f64 / RATE as f64).rem_euclid(1800.) / 1800.;
                show::style_target(p.style, progress)
            });
            cycle.selection_target(&cast, p, base)
        });
        let requested_song = super::song_requests::take(&cast, owner)?;
        let outgoing = PlaybackExit::new(&current.preparation, current.frames, current.rate);
        let candidate = if let Some(index) = requested_song {
            Ok(index)
        } else if let Some(p) = &profile {
            // Continuous stations shape a thirty-minute audible-time cycle;
            // explicit user targets/progression always take precedence.
            cycle.pick_with_snapshot(
                &cast,
                p,
                Some(current.index),
                selection_target,
                Some(&outgoing.preparation),
                Some(outgoing.position),
                outgoing.bpm,
            )
        } else {
            pick(
                &cast,
                None,
                &indices,
                &mut cursor,
                Some(current.index),
                &recent,
                target,
            )
        };
        let next_index = match candidate {
            Ok(index) => index,
            Err(error) => {
                let remaining = current.frames.saturating_sub(consumed);
                emit(&mut current, remaining, &mut input, &mut clock).await?;
                return Err(error);
            }
        };
        let source = cast.clone();
        let rules = profile.clone();
        let bpm = outgoing.bpm;
        let pending_indices = indices.clone();
        let pending_recent = recent.clone();
        let pending_cycle = cycle.clone();
        let outgoing_index = current.index;
        let planned_target = if profile.is_some() {
            selection_target
        } else {
            target
        };
        let mut prefetch = AbortTask(tokio::spawn(async move {
            if requested_song.is_some() {
                // An explicit request may be outside the active playlist. Never
                // silently substitute another song and mark the request played.
                tokio::time::timeout(
                    std::time::Duration::from_secs(120),
                    decode(source, next_index, rules, planned_target, bpm),
                )
                .await
                .map_err(|_| "Requested song preparation timed out".to_string())?
            } else {
                prepare_next(
                    source,
                    next_index,
                    rules,
                    pending_indices,
                    Some(outgoing_index),
                    pending_recent,
                    planned_target,
                    bpm,
                    Some(pending_cycle),
                    Some(outgoing),
                )
                .await
            }
        }));
        let fade_seconds = fade_seconds();
        let fade = (fade_seconds * RATE as f64) as u64;
        let tail = fade.min(current.frames.saturating_sub(consumed) / 2);
        let decode_horizon = current.frames.saturating_sub(consumed + tail);
        let ready = prefetch_during_audio(
            &mut prefetch,
            &mut current,
            decode_horizon,
            &mut input,
            &mut clock,
        )
        .await?;
        consumed += ready.emitted;
        let prepared = match ready.decoded {
            Ok(next) => next,
            Err(error) => {
                let remaining = current.frames.saturating_sub(consumed);
                emit(&mut current, remaining, &mut input, &mut clock).await?;
                return Err(error);
            }
        };
        // A replacement candidate, refreshed preparation, or shorter decoded
        // source must determine the plan before any final handoff PCM is emitted.
        let plan = prepared_handoff(&current, &prepared, consumed, tail);
        let before = plan.before;
        let tail = plan.overlap;
        if let Some(reason) = plan.unquantized_reason {
            eprintln!("Quantized station handoff not scheduled: {reason}");
        }
        // Run the bounded check alongside the last two seconds of outgoing PCM.
        let review_lead = if profile
            .as_ref()
            .is_some_and(SmartPlaylist::requires_advisory)
        {
            before.min(2 * RATE)
        } else {
            0
        };
        emit(&mut current, before - review_lead, &mut input, &mut clock).await?;
        let source = cast.clone();
        let rules = profile.clone();
        let mut admission = AbortTask(tokio::spawn(async move {
            let next = prepared;
            admit_preloaded(
                source,
                next.index,
                &next.preparation.source_sha256,
                rules.as_ref(),
            )
            .await?;
            Ok::<_, String>(next)
        }));
        emit(&mut current, review_lead, &mut input, &mut clock).await?;
        let mut next = match (&mut admission.0).await.map_err(|e| e.to_string())? {
            Ok(next) => next,
            Err(error) => {
                // Never air a stale candidate or silently substitute a request.
                let remaining = current.frames.saturating_sub(consumed + before);
                emit(&mut current, remaining, &mut input, &mut clock).await?;
                return Err(error);
            }
        };
        if profile.is_none() {
            cursor = indices.iter().position(|i| *i == next.index).unwrap_or(0) + 1;
        }
        let overlap = tail;
        let exit_start =
            current.preparation.cue_in + (consumed + before) as f64 / RATE as f64 * current.rate;
        let report = amp_core::transition_report::Transition {
            id: amp_core::coordination::token(),
            timestamp_ms: 0,
            phase: amp_core::transition_report::Phase::Active,
            outgoing: super::transition_reports::song(&cast.root, &cast.tracks[current.index]),
            incoming: super::transition_reports::song(&cast.root, &cast.tracks[next.index]),
            style: format!("{:?}", profile.as_ref().map_or(Style::Steady, |p| p.style))
                .to_lowercase(),
            technique: Some("crossfade".into()),
            technique_reason: format!(
                "Server PCM crossfade; no deck effect was applied. Outgoing: {}; incoming: {}",
                current.normalization.basis, next.normalization.basis
            ),
            skipped_techniques: Vec::new(),
            target_energy: if next.index == next_index {
                selection_target.or(target)
            } else {
                target
            },
            outgoing_energy: super::transition_reports::energy(&current.preparation, exit_start),
            incoming_energy: super::transition_reports::energy(
                &next.preparation,
                next.preparation.cue_in,
            ),
            exit_seconds: Some(exit_start),
            entry_seconds: next.preparation.cue_in,
            outgoing_gain_db: Some(f64::from(current.normalization.gain_db)),
            incoming_gain_db: Some(f64::from(next.normalization.gain_db)),
            candidates: next.candidates.clone(),
            selection_reason: if requested_song.is_some() {
                "Explicit remote song request from the host library"
            } else if profile.is_none() {
                "Next playable song in the requested station order"
            } else if next.candidates.is_empty() {
                "Prepared Smart cycle selection; matching candidate trace unavailable"
            } else {
                "Smart cycle selected an eligible prepared entry using tempo, key and energy"
            }
            .into(),
            flag: None,
        };
        let mut rendered = super::transition_reports::Rendered::new(cast.reports.clone(), report);
        let rendered_energy = amp_core::energy_profile::mixing_profile(&current.preparation);
        let track_energy = show::energy(&current.preparation);
        let mut remaining = overlap;
        let mut offset = 0;
        let mut a = [0u8; 8192];
        let mut b = [0u8; 8192];
        while remaining > 0 {
            let frames = remaining.min(1024);
            let n = (frames * 8) as usize;
            current
                .file
                .read_exact(&mut a[..n])
                .await
                .map_err(|e| e.to_string())?;
            next.file
                .read_exact(&mut b[..n])
                .await
                .map_err(|e| e.to_string())?;
            for frame in 0..frames as usize {
                let weights =
                    show::crossfade_weights((offset + frame as u64) as f32 / overlap.max(1) as f32);
                for channel in 0..2 {
                    let i = frame * 8 + channel * 4;
                    let x = f32::from_le_bytes(a[i..i + 4].try_into().unwrap());
                    let y = f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                    let mixed = x * weights[0] + y * weights[1];
                    a[i..i + 4].copy_from_slice(&mixed.to_le_bytes());
                }
            }
            clock.write(&mut input, &mut a[..n]).await?;
            let exit = exit_start + (offset + frames) as f64 / RATE as f64 * current.rate;
            rendered.wrote(
                exit,
                rendered_energy
                    .as_ref()
                    .and_then(|profile| profile.at(exit))
                    .map(|value| 1. + 9. * value)
                    .or(track_energy),
            );
            offset += frames;
            remaining -= frames;
        }
        rendered.complete();
        if let Some(plan) = &mut progression {
            plan.completed += 1;
            if plan.remaining() == 0 && !plan.hold {
                progression = None;
                target = profile.as_ref().and_then(|p| p.target_energy);
            }
        }
        current = next;
        consumed = overlap;
        if encoder.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Station encoder stopped".into());
        }
        let _ = &output_guard;
    }
}

#[cfg(test)]
mod automatic_entry_tests {
    #[test]
    fn bound_target_is_not_shifted_again_during_selection() {
        use super::*;
        let root = tempfile::tempdir().unwrap();
        let mut library = amp_core::scan(root.path()).unwrap();
        for (i, energy) in [0.2, 0.7, 0.9].into_iter().enumerate() {
            let mut preparation = Preparation::default();
            preparation
                .extensions
                .insert("perceptual_energy".into(), serde_json::json!(energy));
            library.tracks.push(amp_core::Track {
                path: format!("fixture-{i}.wav").into(),
                title: format!("Fixture {i}"),
                preparation,
            });
        }
        let cast = Cast::new(root.path().into(), library, None);
        let rules = show::Settings::default().playlists.remove(0);
        let mut learning = amp_core::playlist_learning::Learning::new(&rules.id);
        learning.slots[0].offset = 2.;
        learning.slots[0].confidence = 1.;
        learning.save(root.path()).unwrap();
        let session = SmartSession::new(&cast);
        let bound = session.selection_target(&cast, &rules, Some(5.));
        assert_eq!(bound, Some(7.));
        assert_eq!(session.pick(&cast, &rules, None, bound).unwrap(), 1);
        assert_eq!(
            bound,
            Some(7.),
            "The same bound target is retained for decoder preparation"
        );
        let mut incoming = prepared();
        incoming.extensions.get_mut("energy_profile").unwrap()["sections"][0]["energy"] =
            serde_json::json!(0.4);
        incoming.extensions.get_mut("energy_profile").unwrap()["sections"][1]["energy"] =
            serde_json::json!(0.7);
        let mut base_plan = incoming.clone();
        prepare_start(&mut base_plan, Some(&rules), Some(5.), None, 3.);
        prepare_start(&mut incoming, Some(&rules), bound, None, 3.);
        assert_eq!(base_plan.cue_in, 0.);
        assert_eq!(
            incoming.cue_in, 30.,
            "decoder must retain the learned target that ranked this section"
        );
    }

    #[test]
    fn retry_exit_keeps_runtime_position_and_effective_tempo() {
        use super::*;
        let mut preparation: Preparation = serde_json::from_str(include_str!(
            "../../../crates/amp-core/tests/fixtures/key-timeline-v1.json"
        ))
        .unwrap();
        preparation.cue_in = 2.;
        preparation.beat_offset = Some(0.);
        preparation.extensions.insert(
            "rhythm_quality".into(),
            serde_json::json!({"stable":true,"windows":4,"confidence":1.}),
        );
        // Decoded playback stops before the catalog end; its end must survive retries.
        let exit = PlaybackExit::new(&preparation, RATE * 11, 2.);
        assert_eq!(exit.position, 24.);
        assert_eq!(exit.bpm, Some(256.));
        assert_eq!(exit.preparation, preparation);
        assert_eq!(
            amp_core::key_timeline::harmonic_at(&exit.preparation, exit.position)
                .unwrap()
                .0,
            15
        );
        preparation.cue_out = Some(16.);
        let cut = PlaybackExit::new(&preparation, RATE * 11, 2.);
        assert_eq!(cut.position, 16., "decoder padding cannot extend the cut");
        assert_eq!(
            amp_core::key_timeline::harmonic_before(&cut.preparation, cut.position)
                .unwrap()
                .0,
            20
        );
        preparation.cue_out = Some(12.);
        assert_eq!(
            exit.preparation.cue_out,
            Some(32.),
            "a retry retains its immutable audible snapshot"
        );
    }

    #[test]
    fn preloaded_handoff_rechecks_marking_without_adopting_new_cues_or_gain() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            use amp_core::content_advisory::{Classification, Policy, set_manual};
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("song.mp3");
            std::fs::write(&path, b"preloaded audio").unwrap();
            let mut decoded = Preparation {
                source_sha256: Some(amp_core::preparation::fingerprint(&path).unwrap()),
                cue_in: 4.,
                manual_override: true,
                ..Default::default()
            };
            set_manual(&mut decoded, Classification::Clean);
            let cast = Cast::new(
                root.path().into(),
                amp_core::scan(root.path()).unwrap(),
                None,
            );
            let mark = |value| {
                let (mut fresh, revision) =
                    amp_core::preparation::load_with_revision(&path).unwrap();
                fresh.source_sha256 = decoded.source_sha256.clone();
                fresh.cue_in = 12.;
                fresh.manual_override = true;
                set_manual(&mut fresh, value);
                amp_core::preparation::save_if_unchanged(
                    root.path(),
                    std::path::Path::new("song.mp3"),
                    &fresh,
                    revision.as_deref(),
                )
                .unwrap();
            };
            mark(Classification::Clean);
            for policy in [Policy::AvoidExplicit, Policy::CleanOnly] {
                let mut rules = show::Settings::default().playlists.remove(0);
                policy.apply(&mut rules.filters);
                assert!(
                    admit_preloaded(cast.clone(), 0, &decoded.source_sha256, Some(&rules))
                        .await
                        .is_ok()
                );
                mark(Classification::Explicit);
                let saved = amp_core::preparation::load(&path).unwrap();
                assert!(
                    admit_preloaded(cast.clone(), 0, &decoded.source_sha256, Some(&rules))
                        .await
                        .is_err()
                );
                assert_eq!(amp_core::preparation::load(&path).unwrap(), saved);
                mark(Classification::Clean);
            }
            assert_eq!(decoded.cue_in, 4.);
            assert_eq!(std::fs::read(path).unwrap(), b"preloaded audio");
            // An unrestricted station has no new metadata I/O or content refusal.
            assert!(
                admit_preloaded(cast.clone(), usize::MAX, &decoded.source_sha256, None)
                    .await
                    .is_ok()
            );
            // Hold the only blocking thread: the queued read must expire once, and
            // retain its permit until it really exits instead of queuing more reads.
            let (release, wait) = std::sync::mpsc::channel::<()>();
            let (started, ready) = tokio::sync::oneshot::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                let _ = started.send(());
                let _ = wait.recv();
            });
            ready.await.unwrap();
            let mut rules = show::Settings::default().playlists.remove(0);
            Policy::CleanOnly.apply(&mut rules.filters);
            let result =
                admit_preloaded(cast.clone(), 0, &decoded.source_sha256, Some(&rules)).await;
            assert!(result.unwrap_err().contains("timed out"));
            let result = admit_preloaded(cast, 0, &decoded.source_sha256, Some(&rules)).await;
            assert!(result.unwrap_err().contains("previous content check"));
            release.send(()).unwrap();
            blocker.await.unwrap();
            // A sentinel queued after the read proves cleanup completed, without polling.
            tokio::task::spawn_blocking(|| {}).await.unwrap();
        });
    }

    #[tokio::test]
    async fn fresh_explicit_mark_rejects_a_candidate_from_an_old_station_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("song.mp3");
        std::fs::write(&path, b"fixture audio").unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let mut fresh = Preparation {
            source_sha256: Some(amp_core::preparation::fingerprint(&path).unwrap()),
            ..Default::default()
        };
        amp_core::content_advisory::set_manual(
            &mut fresh,
            amp_core::content_advisory::Classification::Explicit,
        );
        amp_core::preparation::save(root.path(), std::path::Path::new("song.mp3"), &fresh).unwrap();
        let saved = amp_core::preparation::load(&path).unwrap();
        for field in [
            amp_core::smart_filters::Field::AvoidExplicit,
            amp_core::smart_filters::Field::Clean,
        ] {
            let mut rules = show::Settings::default().playlists.remove(0);
            rules
                .filters
                .push(amp_core::smart_filters::Filter::new(field));
            if field == amp_core::smart_filters::Field::AvoidExplicit {
                assert!(rules.allows_content(&cast.tracks[0]));
            }
            let result = decode(cast.clone(), 0, Some(rules), None, None).await;
            assert!(matches!(result, Err(ref error) if error.contains("content settings")));
        }
        assert_eq!(amp_core::preparation::load(&path).unwrap(), saved);
        assert_eq!(std::fs::read(&path).unwrap(), b"fixture audio");
    }

    use super::*;
    fn prepared() -> Preparation {
        let mut p = Preparation {
            cue_out: Some(150.),
            ..Default::default()
        };
        p.extensions.insert(
            amp_core::energy_profile::FIELD.into(),
            serde_json::json!({
                "version":2,"duration":150.,"step":1.,"curve":[],"sections":[
                    {"id":"intro","name":"Intro","start":0.,"end":30.,"energy":0.2},
                    {"id":"early","name":"Early","start":30.,"end":80.,"energy":0.6},
                    {"id":"late","name":"Late","start":132.,"end":150.,"energy":0.9}
                ]
            }),
        );
        p
    }
    #[test]
    fn variable_outgoing_without_scalar_timing_aligns_the_actual_decoder_entry() {
        let mut incoming = prepared();
        incoming.bpm = Some(120.);
        incoming.beat_offset = Some(0.);
        incoming.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "fixture".into(),
            duration: 150.,
            tempo_confidence: 1.,
            key_confidence: 0.,
            reviewed: false,
        });
        incoming.cues.push(amp_core::preparation::Cue {
            id: "auto-in".into(),
            seconds: 0.,
            ..Default::default()
        });
        incoming.extensions.insert(
            "rhythm_quality".into(),
            serde_json::json!({
                "stable":true,"windows":4,"confidence":1.
            }),
        );
        let profile = show::Settings::default().playlists.remove(0);
        let selected = entry(&incoming, Some(&profile), Some(9.1));
        // This would change phase by half a beat if incorrectly applied without out_bpm.
        let fade = 2.25;
        let mut decoded = incoming.clone();
        let rate = prepare_start(&mut decoded, Some(&profile), Some(9.1), None, fade);
        assert_eq!(decoded.cue_in, selected);
        assert_eq!(rate, 1.);
        let mut outgoing = Preparation {
            source_sha256: Some("a".repeat(64)),
            ..Default::default()
        };
        outgoing.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({
                "version":1,"reviewed":true,"source_sha256":"a".repeat(64),
                "grid":{"duration":20.,"beats":[0.,0.5,1.,1.5,2.,2.5,3.],"downbeats":[]}
            }),
        );
        assert!(!amp_core::mix_schedule::timing_reliable(&outgoing));
        let aligned = amp_core::mix_schedule::aligned_before(
            &outgoing,
            &decoded,
            decoded.cue_in,
            2.4,
            amp_core::mix_schedule::Timing::Beat,
            [1., rate],
        )
        .unwrap()
        .unwrap();
        assert!((aligned - 2.).abs() < 1e-9);
        // The same shared plan retains existing scalar pre-roll when eligible.
        let mut scalar_decode = incoming;
        prepare_start(
            &mut scalar_decode,
            Some(&profile),
            Some(9.1),
            Some(120.),
            fade,
        );
        assert!((scalar_decode.cue_in - (selected - fade)).abs() < 1e-9);
    }
    #[test]
    fn smart_entry_snaps_only_inside_the_selected_section() {
        let mut p = prepared();
        p.cues.push(amp_core::preparation::Cue {
            id: "good".into(),
            kind: "drop".into(),
            seconds: 42.,
            ..Default::default()
        });
        let profile = show::Settings::default().playlists.remove(0);
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 42.);
        p.extensions
            .get_mut(amp_core::energy_profile::FIELD)
            .unwrap()["sections"] = serde_json::json!([
            {"id":"intro","name":"Intro","start":0.,"end":16.,"energy":0.2},
            {"id":"strong","name":"Strong","start":16.,"end":32.,"energy":0.9},
            {"id":"quiet","name":"Quiet","start":32.,"end":150.,"energy":0.1}
        ]);
        p.cues[0].seconds = 40.;
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 16.);
    }
    #[test]
    fn smart_entry_preserves_manual_hype_priority_and_reviewed_cues() {
        let mut p = prepared();
        let mut profile = show::Settings::default().playlists.remove(0);
        p.manual_cues.push(amp_core::preparation::Cue {
            id: "manual".into(),
            label: "Drop".into(),
            kind: "drop".into(),
            seconds: 100.,
            ..Default::default()
        });
        let saved = p.clone();
        profile.style = Style::Hype;
        profile.use_manual_cues = true;
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 100.);
        profile.use_manual_cues = false;
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 0.);
        assert_eq!(p, saved);
        p.manual_cues.clear();
        p.manual_override = true;
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 0.);
        p.manual_override = false;
        p.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "fixture".into(),
            duration: 150.,
            tempo_confidence: 0.,
            key_confidence: 0.,
            reviewed: true,
        });
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 0.);
    }
    #[test]
    fn hype_without_a_sustained_drop_does_not_fall_back_to_a_mood_section() {
        let mut p = prepared();
        p.cue_in = 7.;
        let mut profile = show::Settings::default().playlists.remove(0);
        profile.style = Style::Hype;
        let saved = p.clone();
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 7.);
        assert_eq!(p, saved);
    }
    #[test]
    fn finite_queue_default_entry_keeps_its_existing_behavior() {
        let p = prepared();
        assert_eq!(entry(&p, None, None), 30.);
        assert_eq!(
            entry(
                &Preparation {
                    cue_in: 7.,
                    ..Default::default()
                },
                None,
                None
            ),
            7.
        );
    }
    #[test]
    fn smart_entry_uses_the_shared_early_section_instead_of_late_outro() {
        let p = prepared();
        let profile = show::Settings::default().playlists.remove(0);
        assert_eq!(entry(&p, Some(&profile), Some(9.1)), 30.);
    }
}

#[cfg(test)]
mod reliability_tests {
    use super::*;
    use tower::ServiceExt;
    #[tokio::test]
    #[ignore = "requires FFmpeg; generated Smart station cycle, no physical audio device"]
    async fn smart_cycle_station_uses_entire_playable_pool_before_repeat() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("bad.wav"), b"broken").unwrap();
        for i in 0..6 {
            assert!(
                amp_core::command("ffmpeg")
                    .args(["-v", "fatal", "-f", "lavfi", "-i"])
                    .arg(format!("sine=frequency={}:duration=0.6", 400 + i * 70))
                    .arg(root.path().join(format!("t{i}.wav")))
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let mut profile = show::Settings::default().playlists.remove(0);
        profile.recent_repeat = 1;
        // Exercise actual encoded handoffs through the content-admission branch.
        amp_core::content_advisory::Policy::AvoidExplicit.apply(&mut profile.filters);
        let ids: Vec<_> = (0..cast.tracks.len()).collect();
        *cast.selection.lock().unwrap() =
            Some(serde_json::json!({"kind":"smart","rules":profile,"tracks":ids}));
        let mut audio = cast.audio.subscribe();
        let mut emitted = 0;
        let response = router(cast.clone())
            .oneshot(
                axum::http::Request::post("/api/start")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let mut heard = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
        while heard.len() < 7 {
            while let Ok(chunk) = audio.try_recv() {
                emitted += chunk.len();
            }
            {
                let station = cast.station.lock().await;
                assert!(station.running, "{:?}", station.error);
                if let Some(index) = station.current_index {
                    assert_ne!(cast.tracks[index].path, std::path::PathBuf::from("bad.wav"));
                    if heard.last() != Some(&index) {
                        heard.push(index);
                    }
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "Not enough audible handoffs: {heard:?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        cast.shutdown().await;
        let unique: std::collections::HashSet<_> = heard[..6].iter().collect();
        assert_eq!(
            unique.len(),
            6,
            "repeat before the playable pool completed: {heard:?}"
        );
        assert_ne!(heard[5], heard[6]);
        assert!(
            emitted > 1000,
            "the cycle must emit real encoded audio, not only rotate metadata"
        );
    }
    #[tokio::test]
    #[ignore = "requires FFmpeg; real encoded short-session test, no receiver hardware"]
    async fn repeated_handoffs_survive_bad_files_and_shutdown_cleanly() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("broken.wav"), b"broken").unwrap();
        for (name, hz) in [("a.wav", 440), ("b.wav", 660)] {
            assert!(
                amp_core::command("ffmpeg")
                    .args(["-v", "error", "-f", "lavfi", "-i"])
                    .arg(format!("sine=frequency={hz}:duration=0.4"))
                    .arg(root.path().join(name))
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let history = tempfile::tempdir().unwrap();
        *cast.config_dir.lock().unwrap() = Some(history.path().into());
        let original = std::fs::read(root.path().join("a.wav")).unwrap();
        let mut receiver = cast.audio.subscribe();
        let response = router(cast.clone())
            .oneshot(
                axum::http::Request::post("/api/start")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let mut last = None;
        let mut changes = 0;
        let mut bytes = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while tokio::time::Instant::now() < deadline {
            if let Ok(Ok(chunk)) =
                tokio::time::timeout(std::time::Duration::from_millis(30), receiver.recv()).await
            {
                bytes.extend_from_slice(&chunk);
            }
            let station = cast.station.lock().await;
            assert!(station.running, "{:?}", station.error);
            if station.current_index.is_some() && station.current_index != last {
                changes += 1;
                last = station.current_index;
            }
        }
        cast.shutdown().await;
        assert!(!cast.station.lock().await.running);
        assert!(changes >= 4, "Only {changes} handoffs");
        let view = cast.reports.snapshot();
        assert!(
            view["count"].as_u64().unwrap_or(0) >= 3,
            "Missing rendered mix history: {view}"
        );
        let id = view["last_id"].as_str().unwrap();
        let app = router(cast.clone());
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::post("/api/mix-reports/flag")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({"id":id,"reason":"bad_timing"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response = app
            .oneshot(
                axum::http::Request::get("/api/mix-reports/export/json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let report_bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap();
        let flags: Vec<amp_core::transition_report::Transition> =
            serde_json::from_slice(&report_bytes).unwrap();
        assert_eq!(flags.len(), 1);
        assert_eq!(flags[0].id, id);
        assert_eq!(flags[0].technique.as_deref(), Some("crossfade"));
        assert!(flags[0].exit_seconds.is_some());
        assert_eq!(std::fs::read(root.path().join("a.wav")).unwrap(), original);

        let mp3 = root.path().join("captured.mp3");
        std::fs::write(&mp3, &bytes).unwrap();
        let decoded = amp_core::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(mp3)
            .args(["-f", "f32le", "-ac", "1", "pipe:1"])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert!(decoded.stdout.len() > 44100 * 4);
    }
    #[tokio::test]
    #[ignore = "requires FFmpeg; isolated generated audio, no hardware playback"]
    async fn skips_unreadable_candidates_without_rewriting_metadata() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("broken.wav"), b"not audio").unwrap();
        let generated = amp_core::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.25",
            ])
            .arg(root.path().join("good.wav"))
            .status()
            .unwrap();
        assert!(generated.success());
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let bad = cast
            .tracks
            .iter()
            .position(|t| t.path == std::path::Path::new("broken.wav"))
            .unwrap();
        let good = cast
            .tracks
            .iter()
            .position(|t| t.path == std::path::Path::new("good.wav"))
            .unwrap();
        let before = amp_core::preparation::load(&root.path().join("good.wav")).unwrap();
        let decoded = prepare_next(
            cast.clone(),
            bad,
            None,
            vec![bad, good],
            None,
            vec![],
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap();
        assert_eq!(decoded.index, good);
        assert!(decoded.frames > 0);
        assert_eq!(
            amp_core::preparation::load(&root.path().join("good.wav")).unwrap(),
            before
        );
        let failure = prepare_next(
            cast,
            bad,
            None,
            vec![bad],
            None,
            vec![],
            None,
            None,
            None,
            None,
        )
        .await
        .err()
        .unwrap();
        assert!(failure.contains("No playable next song"));
    }
}

#[cfg(test)]
mod sag65_audio_tests {
    use super::*;
    include!("../../../tests/sag65/audio_helpers.rs");
    #[test]
    #[ignore = "requires generated SAG65 fixtures and ffmpeg true-peak meter"]
    fn f10_radio_emit_path_true_peak() {
        let a = fixture("f10_hot_outgoing.wav");
        let b = fixture("f10_hot_incoming.wav");
        let n = a.len().min(b.len());
        let mut bytes = Vec::with_capacity((n + 221) * 8);
        for i in 0..n {
            let w = show::crossfade_weights(i as f32 / n as f32);
            for ch in 0..2 {
                bytes.extend_from_slice(&(a[i][ch] * w[0] + b[i][ch] * w[1]).to_le_bytes());
            }
        }
        bytes.resize(bytes.len() + 221 * 8, 0);
        let mut limiter = amp_core::limiter::LookaheadLimiter::new(44100);
        for chunk in bytes.chunks_mut(8192) {
            limit_pcm(&mut limiter, chunk);
        }
        let (frames, _) = bytes.as_chunks::<8>();
        let frames: Vec<_> = frames
            .iter()
            .map(|b| {
                [
                    f32::from_le_bytes(b[..4].try_into().unwrap()),
                    f32::from_le_bytes(b[4..].try_into().unwrap()),
                ]
            })
            .collect();
        verify_peak("radio F10", &frames);
    }
}

#[cfg(test)]
#[path = "radio_prefetch_tests.rs"]
mod prefetch_tests;
