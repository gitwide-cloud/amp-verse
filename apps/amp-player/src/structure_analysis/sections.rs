//! Explicit section suggestions use the same guarded proposal writer as beat suggestions.
use super::{Result, fingerprint, finish_attempt, store, tool};
use amp_core::{
    Preparation,
    coordination::{Claimed, Lease},
    energy_profile, preparation,
};
use amp_structure_host::{
    decoder::{Decoder, Tool},
    job::Job,
    process, section_job,
    separator::Separator,
};
use eframe::egui;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

fn separator() -> Result<Separator> {
    let directory = crate::addon_root::winner("stems-live")
        .ok_or("Install the Live stems add-on before requesting section suggestions")?;
    let manifest: Value = serde_json::from_slice(&crate::addon_root::bounded_read(
        &directory.join("module.json"),
        65536,
    )?)
    .map_err(|e| e.to_string())?;
    let target = if cfg!(windows) {
        "windows-x64"
    } else {
        "linux-x64"
    };
    if manifest["schema"] != 1
        || manifest["module"] != "amp-live-stems"
        || manifest["target"] != target
    {
        return Err("The installed Live stems module has an incompatible identity".into());
    }
    let assets = manifest["payload_files"]
        .as_array()
        .ok_or("Live stems file inventory is missing")?;
    let selected = |name: &str| -> Result<Tool> {
        let mut matches = assets.iter().filter(|asset| asset["path"] == name);
        let asset = matches
            .next()
            .ok_or("Required Live stems file is missing")?;
        if matches.next().is_some() {
            return Err("Live stems file inventory contains duplicates".into());
        }
        let path = directory.join(name);
        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len()
            != asset["bytes"]
                .as_u64()
                .ok_or("Live stems size is invalid")?
        {
            return Err("Installed Live stems file size differs".into());
        }
        Tool::selected(
            path,
            asset["sha256"]
                .as_str()
                .ok_or("Live stems checksum is missing")?
                .to_owned(),
        )
    };
    Separator::selected(
        selected(if cfg!(windows) {
            "amp-stem-worker.exe"
        } else {
            "amp-stem-worker"
        })?,
        selected("scnet.int8.onnx")?,
    )
}

fn candidate(base: &Preparation, proposal: &Value, source: &str) -> Result<Preparation> {
    if proposal["schema"] != 1
        || proposal["engine"] != "amp-prep-structure-1"
        || proposal["source_sha256"] != source
        || proposal["reviewed"] != false
        || proposal["preparation_written"] != false
    {
        return Err("Section suggestion identity differs".into());
    }
    let profile = energy_profile::read(base)
        .ok_or("Analyze this song before requesting detailed sections")?;
    let duration = proposal["duration"]
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or("Section decoder duration is invalid")?;
    // Ordinary energy analysis counts mono samples at 11025 Hz; this model
    // counts samples at 44100 Hz. Only their final sample-rounding quantum may
    // differ. Keep every internal boundary and the original provenance unchanged.
    if (duration - profile.duration).abs() > 1. / 11025. + f64::EPSILON * profile.duration {
        return Err("The section decoder duration differs from the existing energy analysis; no suggestion was saved".into());
    }
    let mut sections: Vec<amp_core::functional_sections::Section> =
        serde_json::from_value(proposal["sections"].clone()).map_err(|e| e.to_string())?;
    let last = sections.last_mut().ok_or("Section suggestion is empty")?;
    if (last.end - duration).abs() >= 1e-6 {
        return Err("Section suggestion does not cover its decoded source".into());
    }
    last.end = profile.duration;
    let profile = energy_profile::with_sections(&profile, &sections)?;
    let profile =
        amp_core::edm_sections::annotate(&profile, base.extensions.get("section_activity"))?;
    let mut candidate = base.clone();
    candidate.extensions.remove("analysis_recommendation");
    candidate.extensions.remove("analysis_proposals");
    candidate.source_sha256 = Some(source.into());
    candidate.extensions.insert(
        "energy_profile".into(),
        serde_json::to_value(&profile).map_err(|e| e.to_string())?,
    );
    candidate.extensions.insert(
        "perceptual_energy".into(),
        json!(
            profile
                .mean_energy()
                .ok_or("Missing normalized section energy")?
        ),
    );
    // These generated maps reference the old section IDs; they must not accompany the new map.
    candidate.extensions.remove("section_activity");
    candidate.extensions.remove("auto_mix_sections");
    candidate
        .extensions
        .insert("structure_sections".into(), proposal.clone());
    // Only sections were recomputed. Keep the primary tempo/key analysis identity
    // and its reviewed status; the optional engine identity lives in the proposal.
    candidate.validate()?;
    Ok(candidate)
}

fn already_analyzed(base: &Preparation, source: &str) -> bool {
    // Pack hashes also cover platform binaries and notices. The selected bundle
    // has already been validated against these ordered fold identities.
    let models = json!(amp_structure::section_pack::MODELS);
    let matches = |item: &Value| {
        item["engine"] == "amp-prep-structure-1"
            && item["source_sha256"] == source
            && item["provenance"]["inference"]["model_sha256"] == models
            && item["provenance"]["inference"]["protocol"] == 1
            && item["provenance"]["inference"]["operation"] == "section-logits"
            && item["sections"]
                .as_array()
                .is_some_and(|list| !list.is_empty())
    };
    base.extensions
        .get("structure_sections")
        .is_some_and(matches)
        || base
            .extensions
            .get("analysis_proposals")
            .and_then(Value::as_object)
            .is_some_and(|records| {
                records.values().any(|r| {
                    r["analysis_type"] == "section-proposal-1"
                        && matches(&r["proposal"]["structure_sections"])
                })
            })
}

pub fn run(
    root: &Path,
    relative: &Path,
    expected: Option<&[u8]>,
    stop: &mut process::Stop,
) -> Result<(Preparation, Option<Vec<u8>>)> {
    if stop.flag.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Section suggestion cancelled".into());
    }
    let bundle = store()?
        .selected_sections()
        .map_err(|e| e.to_string())?
        .ok_or("Install an optional section-model pack first")?;
    let audio = amp_core::resolve(root, relative).map_err(|e| e.to_string())?;
    let (base, revision) = preparation::load_with_revision(&audio)?;
    if revision.as_deref() != expected {
        return Err("Song preparation changed; reopen it before requesting sections".into());
    }
    if !amp_core::review::changes(&base).is_empty() {
        return Err(
            "Finish or dismiss the pending analysis changes before requesting detailed sections"
                .into(),
        );
    }
    let source = fingerprint(&audio, 64 * 1024 * 1024)?;
    if base.source_sha256.as_deref() != Some(&source) {
        return Err("Analyze this current audio file before requesting detailed sections".into());
    }
    if already_analyzed(&base, &source) {
        return Ok((base, revision));
    }
    if !energy_profile::read(&base).is_some_and(|profile| profile.normalized()) {
        return Err("Analyze this song with the current energy engine first".into());
    }
    let downbeats = amp_core::beat_timeline::Timeline::read(&base)?
        .map_or(Vec::new(), |timeline| timeline.downbeats().to_vec());
    let decoder = Decoder {
        ffmpeg: tool("ffmpeg")?,
        ffprobe: tool("ffprobe")?,
        native: None,
    };
    let separator = separator()?;
    let device = amp_core::coordination::device_id()?;
    // Covers the bounded worker stages; the writer still rejects an expired lease.
    // No periodic renewal or extra polling loop. Network file IO has no total deadline.
    let lease = match Lease::claim(
        root,
        relative,
        "section-proposal-1",
        &device,
        Duration::from_secs(3600),
    )? {
        Claimed::Owned(lease) => lease,
        _ => return Err("Another device is already suggesting sections for this song".into()),
    };
    let attempt = (|| -> Result<()> {
        let scratch = tempfile::Builder::new()
            .prefix("amp-section-job-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let job = Job {
            source: audio.clone(),
            source_sha256: source.clone(),
            base_revision_sha256: format!("{:x}", Sha256::digest(expected.unwrap_or_default())),
            job_id: amp_core::coordination::token().replace('-', ""),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let result = runtime.block_on(section_job::analyze(
            &bundle,
            &decoder,
            &separator,
            &job,
            scratch.path(),
            &downbeats,
            stop,
        ))?;
        let candidate = candidate(&base, result.proposal(), &source)?;
        preparation::publish_proposal_claimed_cancellable(
            root, relative, &candidate, expected, &lease, &stop.flag,
        )
    })();
    finish_attempt(&lease, attempt)?;
    preparation::load_with_revision(&audio)
}

pub fn show(ui: &mut egui::Ui, preparation: &mut Preparation, status: &mut String) {
    let Some(records) = preparation
        .extensions
        .get("analysis_proposals")
        .and_then(Value::as_object)
    else {
        return;
    };
    let mut selected = None;
    for (key, record) in records
        .iter()
        .filter(|(_, record)| record["analysis_type"] == "section-proposal-1")
    {
        let Some(profile) = record["proposal"].get("energy_profile").and_then(|value| {
            serde_json::from_value::<energy_profile::Profile>(value.clone()).ok()
        }) else {
            continue;
        };
        egui::CollapsingHeader::new(format!("Section suggestion · {} sections", profile.sections.len())).id_salt(key).show(ui, |ui| {
            ui.label("Your active sections and cues stay unchanged until you accept the analysis changes below.");
            ui.weak("Bar positions are relative to the first reviewed downbeat; unknown counts stay unknown.");
            for section in &profile.sections {
                let bars = section.bars.map_or("bar count unknown".into(), |bars| format!("{bars} bars"));
                let confidence = section.confidence.unwrap_or(0.);
                let review = if confidence < 0.5 { " · Check by ear" } else { "" };
                ui.label(format!("{} · {:.1}–{:.1} s · {bars} · {:.0}% model confidence{review}", section.display_name(), section.start, section.end, confidence * 100.));
                if let Some(hint) = &section.annotation {
                    ui.weak(format!("Heuristic hint · {:.0}% evidence strength", hint.confidence * 100.)).on_hover_text(&hint.reason);
                }
            }
            if ui.button("Review this section suggestion").on_hover_text("Stage these sections for review using your current energy and cues; nothing is saved or applied yet").clicked() {
                selected = Some(record["proposal"]["structure_sections"].clone());
            }
        });
    }
    if let Some(proposal) = selected {
        let result = preparation.source_sha256.as_deref().ok_or("Source identity unavailable")
            .and_then(|source| candidate(preparation, &proposal, source).map_err(|_| "This section suggestion no longer matches the current preparation; request it again"));
        match result {
            Ok(candidate) => {
                preparation
                    .extensions
                    .insert("analysis_recommendation".into(), json!(candidate));
                *status = "Section suggestion staged for review. Accept its energy profile, then save preparation to apply it.".into();
            }
            Err(error) => {
                *status = error.into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_section_results_only_for_the_same_song_and_model() {
        let (mut base, mut proposal, source) = fixture();
        proposal["provenance"] = json!({"inference":{
            "protocol":1, "operation":"section-logits", "pack_sha256":"previous-windows-build",
            "model_sha256":amp_structure::section_pack::MODELS
        }});
        assert!(!already_analyzed(&base, &source));
        base.extensions.insert("analysis_proposals".into(),json!({"a":{"analysis_type":"section-proposal-1","proposal":{"structure_sections":proposal}}}));
        assert!(already_analyzed(&base, &source));
        base.extensions.remove("analysis_proposals");
        proposal["provenance"]["inference"]["pack_sha256"] = json!("linux-build");
        base.extensions
            .insert("structure_sections".into(), proposal);
        assert!(already_analyzed(&base, &source));
        assert!(!already_analyzed(&base, "other"));
        let mut changed = base.clone();
        changed.extensions.get_mut("structure_sections").unwrap()["provenance"]["inference"]["model_sha256"]
            [7] = json!("new-fold");
        assert!(!already_analyzed(&changed, &source));
        base.extensions.get_mut("structure_sections").unwrap()["engine"] = json!("new-engine");
        assert!(!already_analyzed(&base, &source));
    }

    fn fixture() -> (Preparation, Value, String) {
        let source = "a".repeat(64);
        let mut base: Preparation = serde_json::from_str(include_str!(
            "../../../../crates/amp-core/tests/fixtures/mix-sections-v1.json"
        ))
        .unwrap();
        base.source_sha256 = Some(source.clone());
        base.manual_override = true;
        base.manual_cues.push(preparation::Cue {
            id: "saved".into(),
            label: "My cue".into(),
            seconds: 5.,
            kind: "hotcue".into(),
            ..Default::default()
        });
        base.analysis.as_mut().unwrap().reviewed = true;
        let proposal = json!({"schema":1,"engine":"amp-prep-structure-1","source_sha256":source,"duration":120.,"reviewed":false,"preparation_written":false,
            "sections":[{"start":0.,"end":24.,"label":"intro","bars":9,"start_bar":1,"confidence":0.8,"source":"model"},
            {"start":24.,"end":120.,"label":"verse","bars":null,"start_bar":null,"confidence":0.7,"source":"model"}]});
        (base, proposal, source)
    }
    #[test]
    fn section_candidate_and_explicit_review_preserve_manual_work() {
        let (base, proposal, source) = fixture();
        let original = base.clone();
        let suggestion = candidate(&base, &proposal, &source).unwrap();
        assert_eq!(base, original);
        assert_eq!(suggestion.manual_cues, original.manual_cues);
        assert_eq!(suggestion.analysis, original.analysis);
        assert_eq!(suggestion.cue_in, original.cue_in);
        assert_eq!(suggestion.cue_out, original.cue_out);
        assert!(!suggestion.extensions.contains_key("auto_mix_sections"));
        let mut staged = base.clone();
        staged.extensions.insert(
            "analysis_recommendation".into(),
            serde_json::to_value(suggestion).unwrap(),
        );
        assert_eq!(energy_profile::read(&staged).unwrap().version, 2);
        let accepted = amp_core::review::decide(&staged, &["energy_profile".into()], true).unwrap();
        let profile = energy_profile::read(&accepted).unwrap();
        assert_eq!(profile.version, 3);
        assert_eq!(accepted.extensions["structure_sections"], proposal);
        assert_eq!(profile.sections[0].bars, Some(9));
        assert_eq!(profile.sections[1].bars, None);
        assert_eq!(accepted.manual_cues, original.manual_cues);
        assert_eq!(accepted.cue_in, original.cue_in);
        assert_eq!(accepted.cue_out, original.cue_out);
        assert!(amp_core::review::changes(&accepted).is_empty());
        assert!(
            (energy_profile::read(&original)
                .unwrap()
                .mean_energy()
                .unwrap()
                - profile.mean_energy().unwrap())
            .abs()
                < 1e-12
        );
    }
    #[test]
    fn mismatched_source_or_duration_never_produces_a_candidate() {
        let (base, mut proposal, source) = fixture();
        assert!(candidate(&base, &proposal, &"b".repeat(64)).is_err());
        proposal["duration"] = json!(119.9);
        assert!(candidate(&base, &proposal, &source).is_err());
        assert_eq!(energy_profile::read(&base).unwrap().version, 2);
        assert!(base.analysis.as_ref().unwrap().reviewed);
    }
    #[test]
    fn known_resampling_tail_quantum_does_not_reject_the_same_audio() {
        let (base, mut proposal, source) = fixture();
        let raw_duration = 120. + 1. / 44100.;
        proposal["duration"] = json!(raw_duration);
        proposal["sections"][1]["end"] = json!(raw_duration);
        let suggestion = candidate(&base, &proposal, &source).unwrap();
        let profile = energy_profile::read(&suggestion).unwrap();
        assert_eq!(profile.duration, 120.);
        assert_eq!(profile.sections[0].end, 24.);
        assert_eq!(profile.sections[1].start, 24.);
        assert_eq!(profile.sections[1].end, 120.);
        assert_eq!(
            suggestion.extensions["structure_sections"]["duration"],
            raw_duration
        );
        assert_eq!(suggestion.manual_cues, base.manual_cues);
        proposal["duration"] = json!(120. + 2. / 11025.);
        proposal["sections"][1]["end"] = proposal["duration"].clone();
        assert!(candidate(&base, &proposal, &source).is_err());
    }
    #[test]
    fn hint_features_are_checked_only_on_the_separate_candidate() {
        let (mut base, proposal, source) = fixture();
        let profile = energy_profile::read(&base).unwrap();
        base.extensions.insert(
            "section_activity".into(),
            json!({
                "method":energy_profile::ACTIVITY_METHOD,"step":profile.step,
                "onset_activity":vec![0.5;profile.curve.len()],
                "high_onset_activity":vec![0.5;profile.curve.len()],
                "low_weight":vec![0.4;profile.curve.len()]
            }),
        );
        let original = base.clone();
        let suggestion = candidate(&base, &proposal, &source).unwrap();
        assert_eq!(suggestion.manual_cues, original.manual_cues);
        assert_eq!(suggestion.analysis, original.analysis);
        assert_eq!(suggestion.extensions["structure_sections"], proposal);
        assert!(!suggestion.extensions.contains_key("section_activity"));
        assert_eq!(base, original);
        base.extensions.get_mut("section_activity").unwrap()["method"] =
            json!("old-unqualified-features");
        assert!(candidate(&base, &proposal, &source).is_err());
    }
}
