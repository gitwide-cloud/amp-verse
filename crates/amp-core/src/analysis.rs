//! Independent offline preparation estimates. Not the proprietary Mixed In Key engine.
pub use crate::engine_api::{ENGINE_ID, JOB_TYPE};
use crate::{
    Preparation,
    preparation::{self, AnalysisInfo, Cue},
};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, process::Stdio};
const RATE: f64 = 11025.;
const BLOCK: usize = 110;
const FFT: usize = 4096;
#[path = "analysis_chroma.rs"]
mod chroma_engine;
#[path = "analysis_key_windows.rs"]
mod key_windows;
#[path = "analysis_keys.rs"]
mod keys;
use keys::estimate as key;
#[path = "energy_cues.rs"]
mod energy_cues;
#[path = "section_activity.rs"]
mod section_activity;
#[cfg(test)]
fn chroma(samples: &[f32], sum: &mut [f64; 12]) {
    chroma_engine::Analyzer::new().accumulate(samples, sum);
}

pub use crate::cue_policy::{automatic_entry_limit, repair_legacy_entry};

#[path = "rhythm.rs"]
mod rhythm;
fn tempo(energy: &[f64]) -> (Option<f64>, Option<f64>, f64) {
    rhythm::estimate(energy, RATE / BLOCK as f64)
}
fn windowed_tempo(energy: &[f64]) -> (Option<f64>, Option<f64>, f64) {
    let width = (RATE / BLOCK as f64 * 20.).round() as usize;
    let votes: Vec<_> = energy
        .chunks(width)
        .filter_map(|part| {
            let (bpm, _, confidence) = tempo(part);
            bpm.map(|b| (if b > 160. { b / 2. } else { b }, confidence))
        })
        .collect();
    if votes.len() < 2 {
        return (None, None, 0.);
    }
    let best = votes
        .iter()
        .max_by_key(|(b, _)| {
            votes
                .iter()
                .filter(|(other, _)| (other / b - 1.).abs() < 0.02)
                .count()
        })
        .unwrap()
        .0;
    let mut cluster: Vec<_> = votes
        .iter()
        .filter(|(b, _)| (b / best - 1.).abs() < 0.02)
        .copied()
        .collect();
    if cluster.len() < 2 || cluster.len() * 2 < votes.len() {
        return (None, None, 0.);
    }
    cluster.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Local tempo agreement does not establish a phase-stable full-song beatgrid.
    (
        Some(cluster[cluster.len() / 2].0),
        None,
        cluster.iter().map(|(_, c)| c).sum::<f64>() / votes.len() as f64,
    )
}
#[cfg(test)]
fn result(
    energy: &[f64],
    rhythmic: &[f64],
    chroma: &[f64; 12],
    duration: f64,
    existing: &Preparation,
) -> Result<Preparation, String> {
    result_with_activity(energy, rhythmic, chroma, duration, existing, None, None)
}
fn result_with_activity(
    energy: &[f64],
    rhythmic: &[f64],
    chroma: &[f64; 12],
    duration: f64,
    existing: &Preparation,
    activity: Option<(crate::energy_profile::Profile, section_activity::Features)>,
    bass: Option<&[f64]>,
) -> Result<Preparation, String> {
    let max = energy.iter().copied().fold(0., f64::max);
    let threshold = (max * 0.01).max(0.0001);
    let first = energy
        .iter()
        .position(|v| *v > threshold)
        .ok_or("No audible audio found")?;
    let last = energy.iter().rposition(|v| *v > threshold).unwrap();
    let mut high = tempo(rhythmic);
    let mut broad = tempo(energy);
    if high.0.is_none() {
        high = windowed_tempo(rhythmic);
    }
    if broad.0.is_none() {
        broad = windowed_tempo(energy);
    }
    // Bass/body onsets can be more stable than high-frequency hats on sparse tracks.
    let (mut bpm, offset, tempo_confidence) =
        if broad.0.is_some() && (high.0.is_none() || broad.2 > high.2 + 0.05) {
            broad
        } else {
            high
        };
    let mut alternatives = Vec::new();
    if let Some(value) = bpm
        && value > 160.
    {
        alternatives.push(value);
        alternatives.push(value / 2.);
        bpm = Some(value / 2.); // Display the slower pulse; the double-time candidate remains reviewable.
    }
    let mut rhythm_quality = bpm
        .zip(offset)
        .map(|(bpm, offset)| rhythm::stability(energy, RATE / BLOCK as f64, bpm, offset));
    let stable = rhythm_quality.as_ref().and_then(|q| q["stable"].as_bool()) != Some(false);
    let downbeat = if rhythm_quality.as_ref().and_then(|q| q["stable"].as_bool()) == Some(true) {
        bass.zip(bpm.zip(offset)).and_then(|(bass, (bpm, offset))| {
            rhythm::downbeat_hypothesis(bass, RATE / BLOCK as f64, bpm, offset)
        })
    } else {
        None
    };
    if let Some(quality) = rhythm_quality.as_mut().and_then(|v| v.as_object_mut()) {
        quality.insert(
            "downbeat_confidence".into(),
            serde_json::json!(downbeat.map(|(_, confidence)| confidence)),
        );
        quality.insert("downbeat_estimate".into(), serde_json::json!(downbeat.map(|(seconds, confidence)|
            serde_json::json!({"seconds":seconds,"confidence":confidence,"assumed_beats_per_bar":4,"source":"heuristic_low_band_accent","verified":false}))));
    }
    let (key, harmonic_key, key_confidence) = key(chroma);
    let audio_start = first as f64 * BLOCK as f64 / RATE;
    let mut energy_cues = energy_cues::candidates(energy, first, last);
    // Snap only within half a beat; never invent a bar/downbeat from tempo alone.
    if let (Some(bpm), Some(offset)) = (bpm, offset)
        && stable
    {
        for (seconds, _) in &mut energy_cues {
            let beat = rhythm::snap(*seconds, bpm, offset);
            let at = downbeat
                .map(|(downbeat, _)| rhythm::snap(*seconds, bpm / 4., downbeat))
                .filter(|at| (*at - *seconds).abs() <= 30. / bpm)
                .unwrap_or(beat);
            *seconds = at.clamp(audio_start, duration);
        }
    }
    let cue_out = ((last + 1) as f64 * BLOCK as f64 / RATE).min(duration);
    let ease_in = energy_cues::ease_in(energy, first, last).min(cue_out);
    let cue_in = energy_cues::default_entry(ease_in, cue_out, &energy_cues);
    let outro = energy_cues::outro(energy, first, last).clamp(audio_start, cue_out);
    let mut p = existing.clone();
    p.extensions.insert(
        "auto_cue_policy".into(),
        serde_json::json!("early-entry-v2"),
    );
    if !alternatives.is_empty() {
        p.extensions
            .insert("tempo_alternatives".into(), serde_json::json!(alternatives));
    }
    {
        p.extensions.remove("auto_mix_sections");
        let mut profile = if let Some((profile, features)) = activity {
            p.extensions.insert(
                "section_activity".into(),
                serde_json::to_value(features).map_err(|e| e.to_string())?,
            );
            p.extensions.insert(
                "energy_profile_method".into(),
                serde_json::json!(section_activity::METHOD),
            );
            profile
        } else {
            p.extensions.remove("section_activity");
            p.extensions.insert(
                "energy_profile_method".into(),
                serde_json::json!("amp-rms-1"),
            );
            crate::energy_profile::build(
                energy,
                RATE / BLOCK as f64,
                -14.,
                duration,
                bpm.filter(|_| stable),
                offset.filter(|_| stable),
            )?
        };
        if let Some((anchor, _)) = downbeat
            && let Some(bpm) = bpm
        {
            let phrase = 32. * 60. / bpm;
            for i in 1..profile.sections.len() {
                let at = profile.sections[i].start;
                let snapped = anchor + ((at - anchor) / phrase).round() * phrase;
                if (snapped - at).abs() <= 60. / bpm
                    && snapped > profile.sections[i - 1].start
                    && snapped < profile.sections[i].end
                {
                    profile.sections[i - 1].end = snapped;
                    profile.sections[i].start = snapped;
                }
            }
            for section in &mut profile.sections {
                section.energy = crate::energy_profile::mean_between(
                    &profile.curve,
                    profile.step,
                    section.start,
                    section.end,
                );
            }
            profile.validate()?;
        }
        p.extensions.insert(
            crate::energy_profile::FIELD.into(),
            serde_json::to_value(profile).map_err(|e| e.to_string())?,
        );
    }
    if let Some(quality) = rhythm_quality {
        p.extensions.insert("rhythm_quality".into(), quality);
    } else {
        p.extensions.remove("rhythm_quality");
    }
    p.schema_version = Some(1);
    // Legacy field is written only for a new value, on the same normalized
    // scale. Explicit existing user values remain protected.
    if !p.extensions.contains_key("energy")
        && p.extensions.get("energy_source").and_then(|v| v.as_str()) != Some("manual")
    {
        let energy_score = crate::energy_profile::read(&p)
            .and_then(|profile| profile.mean_energy())
            .ok_or("Normalized activity profile is unavailable")?;
        p.extensions
            .insert("energy".into(), serde_json::json!(energy_score));
    }

    // Legacy hand-authored preparation is treated as manual rather than silently replaced.
    let locked = !existing.manual_cues.is_empty()
        || existing.manual_override
        || existing
            .extensions
            .get("key_source")
            .and_then(|v| v.as_str())
            == Some("manual")
        || existing.analysis.as_ref().is_some_and(|a| a.reviewed)
        || (existing.analysis.is_none()
            && (existing.cue_in > 0.
                || existing.cue_out.is_some()
                || existing.bpm.is_some()
                || existing.key.is_some()
                || existing.harmonic_key.is_some()));
    p.manual_override = locked;
    if !locked {
        p.cue_in = cue_in;
        p.cue_out = Some(cue_out);
        p.bpm = bpm;
        p.beat_offset = offset;
        p.key = key.clone();
        p.harmonic_key = harmonic_key.clone();
    }
    p.cues = vec![
        Cue {
            id: "auto-in".into(),
            label: "Audio start".into(),
            seconds: audio_start,
            kind: "boundary".into(),
            ..Default::default()
        },
        Cue {
            id: "auto-out".into(),
            label: "Audio end".into(),
            seconds: cue_out,
            kind: "boundary".into(),
            ..Default::default()
        },
    ];
    p.cues.push(Cue {
        id: "auto-ease-in".into(),
        label: "Ease in · sustained audio".into(),
        seconds: ease_in,
        kind: "intro".into(),
        ..Default::default()
    });
    p.cues.push(Cue {
        id: "auto-outro".into(),
        label: "Outro candidate".into(),
        seconds: outro,
        kind: "outro".into(),
        ..Default::default()
    });
    if let Some(seconds) = energy_cues::high_energy(energy, first, last) {
        p.cues.push(Cue {
            id: "auto-high-energy".into(),
            label: "High-energy candidate · sustained level".into(),
            seconds,
            kind: "high-energy".into(),
            ..Default::default()
        });
    }
    for (index, (seconds, label)) in energy_cues.iter().enumerate() {
        p.cues.push(Cue {
            id: format!("auto-energy-{}", index + 1),
            label: (*label).into(),
            seconds: *seconds,
            kind: if *label == "Energy rise · drop candidate" {
                "drop"
            } else {
                "energy-start"
            }
            .into(),
            ..Default::default()
        });
    }
    for (index, seconds) in energy_cues::breakdowns(energy, first, last)
        .into_iter()
        .enumerate()
    {
        let seconds = match (bpm, offset) {
            (Some(bpm), Some(offset)) if stable => rhythm::snap(seconds, bpm, offset),
            _ => seconds,
        }
        .clamp(audio_start, cue_out);
        p.cues.push(Cue {
            id: format!("auto-breakdown-{}", index + 1),
            label: "Breakdown candidate".into(),
            seconds,
            kind: "breakdown".into(),
            ..Default::default()
        });
    }
    p.cues.push(Cue {
        id: "auto-mix-in".into(),
        label: if (cue_in - ease_in).abs() < 0.001 {
            "Mix in · ease in"
        } else {
            "Mix in · high energy"
        }
        .into(),
        seconds: cue_in,
        kind: "mix-in".into(),
        ..Default::default()
    });
    if let (Some(bpm), Some(offset)) = (bpm, offset)
        && stable
    {
        let phrase = 64. * 60. / bpm;
        let mut at = offset;
        let mut i = 1;
        while at < cue_out && i <= 512 {
            if at >= audio_start {
                p.cues.push(Cue {
                    id: format!("auto-grid-{i}"),
                    label: format!("64-beat marker {i}"),
                    seconds: at,
                    kind: "grid".into(),
                    ..Default::default()
                });
            }
            at += phrase;
            i += 1;
        }
    }
    p.analysis = Some(AnalysisInfo {
        engine: ENGINE_ID.into(),
        duration,
        tempo_confidence,
        key_confidence,
        reviewed: false,
    });
    if p.extensions
        .get("energy_profile_method")
        .and_then(|v| v.as_str())
        == Some(section_activity::METHOD)
        && let Some(entry) = crate::hype_sections::entry(&p)
    {
        let mut played = p.clone();
        played.cue_in = entry;
        let exit = crate::hype_sections::exit(&played, 0.);
        let exits = crate::hype_sections::automatic_exit_candidates(&played)
            .ok_or("Prepared passage has no compatible activity profile")?;
        p.extensions.insert("auto_mix_sections".into(),serde_json::json!({"version":1,"method":section_activity::METHOD,"entry":entry,"exit":exit,"exit_candidates":exits,"duration":duration,"minimum_passage":crate::hype_sections::minimum_passage(&p),"engine":ENGINE_ID}));
    }
    if locked {
        let mut suggested = p;
        suggested.cue_in = cue_in;
        suggested.cue_out = Some(cue_out);
        suggested.bpm = bpm;
        suggested.beat_offset = offset;
        suggested.key = key;
        suggested.harmonic_key = harmonic_key;
        suggested.manual_override = false;
        for key in ["analysis_recommendation", "analysis_proposals", "_amp_sync"] {
            suggested.extensions.remove(key);
        }
        p = existing.clone();
        p.extensions.remove("analysis_recommendation");
        p.extensions.insert(
            "analysis_recommendation".into(),
            serde_json::to_value(suggested).map_err(|e| e.to_string())?,
        );
    }
    p.validate()?;
    Ok(p)
}
fn attach_key_timeline(
    p: &mut Preparation,
    spectra: &[section_activity::Spectrum],
    source: &str,
) -> Result<(), String> {
    let duration = p
        .analysis
        .as_ref()
        .ok_or("Key timeline needs analysis duration")?
        .duration;
    let sections = crate::energy_profile::read(p).ok_or("Key timeline needs prepared sections")?;
    let starts: Vec<_> = sections.sections.iter().map(|s| s.start).collect();
    let convert = |segments: Vec<key_windows::Segment>| {
        segments
            .into_iter()
            .map(|s| {
                let spelling = s.state.map(keys::spelling);
                crate::key_timeline::Segment {
                    start: s.start,
                    end: s.end,
                    key: spelling.as_ref().map(|v| v.0.clone()),
                    harmonic_key: spelling.map(|v| v.1),
                    confidence: s.confidence,
                }
            })
            .collect()
    };
    p.source_sha256 = Some(source.into());
    let measured = crate::beat_timeline::Timeline::read(p)?
        .filter(|t| t.downbeats().len() >= 9)
        .map(|t| {
            let mut points: Vec<_> = t
                .downbeats()
                .iter()
                .step_by(8)
                .copied()
                .filter(|s| *s < duration)
                .collect();
            if let Some(&last) = t.downbeats().last().filter(|s| **s < duration) {
                points.push(last);
            }
            points.sort_by(f64::total_cmp);
            points.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            points
        });
    let segments = convert(if let Some(measured) = measured.as_deref() {
        key_windows::build_with_windows(
            spectra.iter().map(|s| (s.seconds, s.chroma)),
            duration,
            p.bpm,
            &starts,
            Some(measured),
        )?
    } else {
        key_windows::build(
            spectra.iter().map(|s| (s.seconds, s.chroma)),
            duration,
            p.bpm,
            &starts,
        )?
    });
    let section_keys = convert(key_windows::sections(
        spectra.iter().map(|s| (s.seconds, s.chroma)),
        duration,
        &starts,
    )?);
    let timeline = crate::key_timeline::Timeline {
        version: 1,
        method: crate::key_timeline::METHOD.into(),
        source_sha256: source.into(),
        duration,
        reviewed: false,
        segments,
        section_keys,
    };
    timeline.validate()?;
    let dominant = timeline.dominant();
    p.key = dominant.and_then(|s| s.key.clone());
    p.harmonic_key = dominant.and_then(|s| s.harmonic_key.clone());
    if let Some(a) = p.analysis.as_mut() {
        a.key_confidence = dominant.map_or(0., |s| s.confidence);
    }
    p.source_sha256 = Some(source.into());
    p.extensions.insert(
        crate::key_timeline::FIELD.into(),
        serde_json::to_value(timeline).map_err(|e| e.to_string())?,
    );
    Ok(())
}
pub fn analyze(path: &Path, existing: &Preparation) -> Result<Preparation, String> {
    crate::background::checkpoint()?;
    existing.validate()?;
    let before = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let staged = if let Some(directory) = std::env::var_os("AMP_PREPARATION_CACHE_DIR") {
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let file = tempfile::Builder::new()
            .prefix("analysis-")
            .suffix(".audio")
            .tempfile_in(directory)
            .map_err(|e| e.to_string())?;
        crate::background::copy_input(path, file.path())?;
        Some(file)
    } else {
        None
    };
    let input = staged.as_ref().map_or(path, |file| file.path());
    let fingerprint = preparation::fingerprint(input)?;
    if existing
        .source_sha256
        .as_ref()
        .is_some_and(|old| *old != fingerprint)
    {
        return Err("Audio differs from saved preparation. Review or remove the stale sidecar before analyzing.".into());
    }
    let loudness = Some(crate::loudness::measure(input)?);
    let mut perceptual_energy = None;
    let mut child = crate::command("ffmpeg")
        .args(["-v", "error", "-threads", "1", "-i"])
        .arg(input)
        .args(["-vn", "-ac", "1", "-ar", "11025", "-f", "f32le", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut audio_hash = Sha256::new();
    audio_hash.update(b"amp-decoded-mono-f32le-11025-v1\0");
    let decoded: Result<Preparation, String> = (|| {
        let mut stream =
            std::io::BufReader::new(child.stdout.take().ok_or("Decoder output unavailable")?);
        let mut buffer = [0u8; BLOCK * 4];
        let mut energy = Vec::new();
        let mut rhythmic = Vec::new();
        let mut bass = Vec::new();
        let mut high_envelope = Vec::new();
        let mut low = 0.;
        let mut sub = 0.;
        let mut high_lowpass = 0.;
        let low_alpha = 1. - (-std::f64::consts::TAU * 150. / RATE).exp();
        let sub_alpha = 1. - (-std::f64::consts::TAU * 30. / RATE).exp();
        let high_alpha = 1. - (-std::f64::consts::TAU * 2500. / RATE).exp();
        let mut spectra = Vec::new();
        let mut previous = 0.;
        let mut previous2 = 0.;
        let mut spectral = Vec::new();
        let mut chroma_sum = [0.; 12];
        let mut chroma = chroma_engine::Analyzer::new();
        let mut total = 0usize;
        loop {
            crate::background::checkpoint()?;
            let mut n = 0;
            while n < buffer.len() {
                let got = stream.read(&mut buffer[n..]).map_err(|e| e.to_string())?;
                if got == 0 {
                    break;
                }
                n += got;
            }
            if n == 0 {
                break;
            }
            if n % 4 != 0 {
                return Err("Incomplete decoded sample".into());
            }
            let samples: Vec<_> = buffer[..n]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            if samples.iter().any(|v| !v.is_finite()) {
                return Err("Non-finite decoded audio".into());
            }
            audio_hash.update(&buffer[..n]);
            total += samples.len();
            if total as f64 > RATE * 21600. {
                return Err("Preparation currently supports tracks up to six hours".into());
            }
            energy.push(
                (samples.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / samples.len() as f64)
                    .sqrt(),
            );
            let mut transient_energy = 0.;
            let mut bass_energy = 0.;
            let mut high_energy = 0.;
            for sample in &samples {
                let value = *sample as f64;
                low += low_alpha * (value - low);
                sub += sub_alpha * (value - sub);
                high_lowpass += high_alpha * (value - high_lowpass);
                bass_energy += (low - sub).powi(2);
                high_energy += (value - high_lowpass).powi(2);
                let high = value - 2. * previous + previous2;
                previous2 = previous;
                previous = value;
                transient_energy += high * high;
            }
            rhythmic.push((transient_energy / samples.len() as f64).sqrt());
            bass.push((bass_energy / samples.len() as f64).sqrt());
            high_envelope.push((high_energy / samples.len() as f64).sqrt());
            spectral.extend(samples);
            if spectral.len() >= FFT {
                let mut frame_chroma = [0.; 12];
                chroma.accumulate(&spectral[..FFT], &mut frame_chroma);
                for (sum, value) in chroma_sum.iter_mut().zip(frame_chroma) {
                    *sum += value;
                }
                spectra.push(section_activity::Spectrum {
                    seconds: (spectra.len() * FFT) as f64 / RATE,
                    brightness: chroma.brightness(),
                    low_weight: chroma.band_weight(30., 150.),
                    mid_weight: chroma.band_weight(150., 2500.),
                    high_weight: chroma.band_weight(2500., RATE / 2.),
                    flux: chroma.flux(),
                    chroma: frame_chroma,
                });
                spectral.drain(..FFT);
            }
            if n < buffer.len() {
                break;
            }
        }
        crate::background::checkpoint()?;
        let activity = loudness
            .and_then(|l| {
                section_activity::build_with_high(
                    &energy,
                    &bass,
                    &high_envelope,
                    &spectra,
                    RATE / BLOCK as f64,
                    total as f64 / RATE,
                    l.integrated_lufs,
                    None,
                    None,
                )
            })
            .ok_or("Section activity could not be measured; preparation was not changed")?;
        perceptual_energy = activity.0.mean_energy();
        let mut prepared = result_with_activity(
            &energy,
            &rhythmic,
            &chroma_sum,
            total as f64 / RATE,
            existing,
            Some(activity),
            Some(&bass),
        )?;
        if let Some(value) = prepared.extensions.get("analysis_recommendation") {
            let mut proposal: Preparation =
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            attach_key_timeline(&mut proposal, &spectra, &fingerprint)?;
            prepared.extensions.insert(
                "analysis_recommendation".into(),
                serde_json::to_value(proposal).map_err(|e| e.to_string())?,
            );
        } else {
            attach_key_timeline(&mut prepared, &spectra, &fingerprint)?;
        }
        Ok(prepared)
    })();
    if decoded.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Audio decoding failed; source and sidecar were not changed".into());
    }
    let after = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err("Audio changed while it was being analyzed".into());
    }
    let mut p = decoded?;
    let profile_value = if let Some(proposal) = p.extensions.get("analysis_recommendation") {
        proposal.get(crate::energy_profile::FIELD)
    } else {
        p.extensions.get(crate::energy_profile::FIELD)
    }
    .ok_or("Section profile unavailable for main-section loudness")?;
    let profile: crate::energy_profile::Profile = serde_json::from_value(profile_value.clone())
        .map_err(|e| format!("Invalid proposed section profile: {e}"))?;
    crate::background::checkpoint()?;
    let mix_loudness = crate::loudness::measure_mix(input, &profile)?;
    let after_loudness = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if before.len() != after_loudness.len()
        || before.modified().ok() != after_loudness.modified().ok()
    {
        return Err("Audio changed while main-section loudness was measured".into());
    }
    p.extensions.insert(
        "audio_sha256".into(),
        serde_json::json!(format!("{:x}", audio_hash.finalize())),
    );
    for (key, value) in [
        (
            crate::loudness::MIX_FIELD,
            Some(serde_json::to_value(mix_loudness).map_err(|e| e.to_string())?),
        ),
        (
            "loudness",
            loudness.and_then(|l| serde_json::to_value(l).ok()),
        ),
        (
            "perceptual_energy",
            perceptual_energy.map(|e| serde_json::json!(e)),
        ),
    ] {
        if let Some(value) = value {
            if let Some(proposal) = p.extensions.get_mut("analysis_recommendation") {
                if let Some(fields) = proposal.as_object_mut() {
                    // Preparation.extensions is flattened in serialized proposals.
                    fields.insert(key.into(), value);
                }
            } else {
                p.extensions.insert(key.into(), value);
            }
        }
    }
    p.source_sha256 = Some(fingerprint);
    Ok(p)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn analysis_proposal_preserves_field_specific_manual_energy_and_unknown() {
        let energy = vec![0.2; 6000];
        for manual in [None, Some(0.8)] {
            let mut existing = Preparation {
                manual_override: true,
                ..Default::default()
            };
            existing
                .extensions
                .insert("energy_source".into(), serde_json::json!("manual"));
            if let Some(value) = manual {
                existing
                    .extensions
                    .insert("energy".into(), serde_json::json!(value));
            }
            let saved = existing.clone();
            let proposed = result(&energy, &energy, &[0.; 12], 60., &existing).unwrap();
            assert_eq!(crate::smart::energy(&proposed), manual);
            assert_eq!(
                proposed.extensions.get("energy"),
                saved.extensions.get("energy")
            );
            assert_eq!(existing, saved);
        }
    }
    #[test]
    fn mix_in_uses_drop_without_losing_boundaries_or_manual_review() {
        let mut energy = vec![0.04; 6000];
        energy[2000..5000].fill(0.8);
        let p = result(&energy, &energy, &[0.; 12], 60., &Preparation::default()).unwrap();
        assert!((p.cue_in - 20.).abs() < 0.3);
        assert_eq!(
            p.cues.iter().find(|c| c.id == "auto-in").unwrap().seconds,
            0.
        );
        assert!(p.cues.iter().any(|c| c.kind == "drop"));
        assert!(
            p.cues
                .iter()
                .any(|c| c.kind == "mix-in" && c.seconds == p.cue_in)
        );
        assert!(p.cues.iter().any(|c| c.id == "auto-out"));
        let mut manual = Preparation::default();
        manual.manual_cues.push(Cue {
            id: "my-cue".into(),
            label: "Approved".into(),
            seconds: 3.,
            kind: "hotcue".into(),
            ..Default::default()
        });
        let kept = result(&energy, &energy, &[0.; 12], 60., &manual).unwrap();
        assert_eq!(kept.cue_in, 0.);
        assert_eq!(kept.manual_cues, manual.manual_cues);
        assert!(
            kept.extensions["analysis_recommendation"]["cue_in"]
                .as_f64()
                .unwrap()
                > 19.
        );
    }
    #[test]
    fn late_peak_does_not_replace_early_mix_in_and_landmarks_are_separate() {
        let mut energy = vec![0.04; 15000];
        energy[13200..14800].fill(0.8);
        let p = result(&energy, &energy, &[0.; 12], 150., &Preparation::default()).unwrap();
        assert!(p.cue_in < 1.);
        assert!(p.cue_out.unwrap() > 148.);
        assert_eq!(p.extensions["auto_cue_policy"], "early-entry-v2");
        for (id, kind) in [
            ("auto-ease-in", "intro"),
            ("auto-high-energy", "high-energy"),
            ("auto-outro", "outro"),
            ("auto-mix-in", "mix-in"),
        ] {
            assert!(p.cues.iter().any(|cue| cue.id == id && cue.kind == kind));
        }
        assert!(
            p.cues
                .iter()
                .any(|cue| cue.kind == "drop" && cue.seconds > 130.)
        );
        let mut manual = p.clone();
        manual.manual_override = true;
        manual.cue_in = 132.;
        let kept = result(&energy, &energy, &[0.; 12], 150., &manual).unwrap();
        assert_eq!(kept.cues, manual.cues);
        assert_eq!(kept.manual_cues, manual.manual_cues);
        assert_eq!(kept.cue_in, 132.);
        assert!(
            kept.extensions["analysis_recommendation"]["cue_in"]
                .as_f64()
                .unwrap()
                < 1.
        );
    }
    #[test]
    fn legacy_entry_repair_is_pure_idempotent_and_preserves_manual_review_and_revision() {
        let mut energy = vec![0.04; 15000];
        energy[13200..14800].fill(0.8);
        let mut legacy =
            result(&energy, &energy, &[0.; 12], 150., &Preparation::default()).unwrap();
        legacy.cue_in = 132.;
        legacy
            .cues
            .iter_mut()
            .find(|c| c.id == "auto-mix-in")
            .unwrap()
            .seconds = 132.;
        legacy
            .extensions
            .insert("_amp_sync".into(), serde_json::json!({"revision":123}));
        let original = legacy.clone();
        assert!(repair_legacy_entry(&mut legacy));
        assert_eq!(legacy.cue_in, 0.);
        assert_eq!(
            legacy.extensions["_amp_sync"],
            original.extensions["_amp_sync"]
        );
        assert_eq!(legacy.analysis, original.analysis);
        assert_eq!(legacy.source_sha256, original.source_sha256);
        assert!(
            legacy
                .cues
                .iter()
                .any(|c| c.kind == "drop" && c.seconds > 130.)
        );
        assert!(!repair_legacy_entry(&mut legacy));
        for mode in 0..3 {
            let mut locked = original.clone();
            match mode {
                0 => locked.manual_override = true,
                1 => locked.analysis.as_mut().unwrap().reviewed = true,
                _ => locked.manual_cues.push(Cue {
                    id: "mine".into(),
                    seconds: 132.,
                    ..Default::default()
                }),
            }
            let before = serde_json::to_value(&locked).unwrap();
            assert!(!repair_legacy_entry(&mut locked));
            assert_eq!(serde_json::to_value(&locked).unwrap(), before);
        }
    }
    #[test]
    fn click_tempo_and_manual_cues_survive() {
        let mut energy = vec![0.; 3000];
        for i in (100..2900).step_by(50) {
            energy[i] = 1.;
        }
        let (bpm, _, confidence) = tempo(&energy);
        assert!((bpm.unwrap() - 120.).abs() < 1.);
        assert!(confidence > 0.5);
        let mut existing = Preparation {
            cue_in: 2.,
            cue_out: Some(20.),
            manual_override: true,
            ..Default::default()
        };
        existing.manual_cues.push(Cue {
            id: "local-a".into(),
            label: "My drop".into(),
            seconds: 10.,
            kind: "hotcue".into(),
            ..Default::default()
        });
        let p = result(&energy, &energy, &[0.; 12], 30., &existing).unwrap();
        assert_eq!(p.cue_in, 2.);
        assert_eq!(p.manual_cues, existing.manual_cues);
        assert_eq!(p.key, None);
    }
    #[test]
    fn approved_cues_grid_and_analysis_survive_with_a_reviewable_proposal() {
        let mut existing = Preparation {
            cue_in: 2.,
            cue_out: Some(8.),
            bpm: Some(123.),
            beat_offset: Some(0.123),
            analysis: Some(AnalysisInfo {
                engine: "reviewed".into(),
                duration: 10.,
                tempo_confidence: 1.,
                key_confidence: 1.,
                reviewed: true,
            }),
            ..Default::default()
        };
        existing.cues.push(Cue {
            id: "approved-drop".into(),
            label: "Approved".into(),
            seconds: 3.,
            kind: "transition".into(),
            ..Default::default()
        });
        existing
            .extensions
            .insert("loops".into(), serde_json::json!([{"start":3.,"end":5.}]));
        let mut energy = vec![0.; 1000];
        energy[100..900].fill(0.5);
        let p = result(&energy, &energy, &[0.; 12], 10., &existing).unwrap();
        assert_eq!(p.cue_in, existing.cue_in);
        assert_eq!(p.bpm, existing.bpm);
        assert_eq!(p.beat_offset, existing.beat_offset);
        assert_eq!(p.cues, existing.cues);
        assert_eq!(p.analysis, existing.analysis);
        assert_eq!(p.extensions["loops"], existing.extensions["loops"]);
        assert!(crate::review::proposal(&p).is_some());
        assert!(!p.extensions.contains_key(crate::energy_profile::FIELD));
        assert!(crate::energy_profile::read(&crate::review::proposal(&p).unwrap()).is_some());
        assert!(!crate::review::changes(&p).is_empty());
    }
    #[test]
    fn all_transposed_major_and_minor_triads() {
        for tonic in 0..12 {
            for (minor, third) in [(false, 4.), (true, 3.)] {
                let mut bins = [0.; 12];
                for (interval, strength) in [(0., 1.), (third, 0.8), (7., 0.6)] {
                    let note = 48. + tonic as f64 + interval;
                    let samples: Vec<_> = (0..FFT)
                        .map(|i| {
                            (strength
                                * (std::f64::consts::TAU
                                    * 440.
                                    * 2f64.powf((note - 69.) / 12.)
                                    * i as f64
                                    / RATE)
                                    .sin()) as f32
                        })
                        .collect();
                    chroma(&samples, &mut bins);
                }
                let (name, wheel, _) = key(&bins);
                assert!(
                    name.as_ref().is_some_and(|n| n.ends_with(if minor {
                        "minor"
                    } else {
                        "major"
                    })),
                    "{tonic} {minor}: {name:?}"
                );
                let expected = if minor {
                    [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10]
                } else {
                    [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1]
                };
                assert_eq!(
                    wheel,
                    Some(format!(
                        "{}{}",
                        expected[tonic],
                        if minor { "A" } else { "B" }
                    ))
                );
            }
        }
    }
    #[test]
    fn tonal_fixture_and_silence() {
        let mut chroma = [0.; 12];
        for n in [60., 64., 67.] {
            let samples: Vec<_> = (0..FFT)
                .map(|i| {
                    (std::f64::consts::TAU * 440. * 2f64.powf((n - 69.) / 12.) * i as f64 / RATE)
                        .sin() as f32
                })
                .collect();
            super::chroma(&samples, &mut chroma);
        }
        let (name, wheel, _) = key(&chroma);
        assert_eq!(name.as_deref(), Some("C major"));
        assert_eq!(wheel.as_deref(), Some("8B"));
        assert!(
            result(
                &vec![0.; 1000],
                &vec![0.; 1000],
                &[0.; 12],
                10.,
                &Preparation::default()
            )
            .is_err()
        );
    }
    #[test]
    #[ignore = "requires ffmpeg"]
    fn real_decoder_to_portable_preparation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        assert!(
            crate::command("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=3"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let p = analyze(&path, &Preparation::default()).unwrap();
        assert!((p.analysis.as_ref().unwrap().duration - 3.).abs() < 0.02);
        assert_eq!(p.source_sha256.as_ref().unwrap().len(), 64);
        let tagged = dir.path().join("tagged.wav");
        assert!(
            crate::command("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&path)
                .args(["-c", "copy", "-metadata", "comment=different tags"])
                .arg(&tagged)
                .status()
                .unwrap()
                .success()
        );
        let copy = analyze(&tagged, &Preparation::default()).unwrap();
        assert_ne!(p.source_sha256, copy.source_sha256);
        assert_eq!(
            p.extensions.get("audio_sha256"),
            copy.extensions.get("audio_sha256")
        );
        assert!(p.extensions.contains_key("audio_sha256"));
        preparation::save(dir.path(), Path::new("tone.wav"), &p).unwrap();
        let mut loaded = preparation::load(&path).unwrap();
        loaded.extensions.remove("_amp_sync");
        assert_eq!(loaded, p);
    }
}
