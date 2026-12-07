//! Local, explainable seed-song recommendations. No network or library mutations.
use crate::{
    Track,
    content_advisory::{self, Classification, Policy},
};

#[derive(Clone, Debug)]
pub struct Match {
    pub index: usize,
    pub cost: f64,
    pub reasons: Vec<String>,
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Feedback {
    pub preferred: std::collections::BTreeSet<String>,
    pub rejected: std::collections::BTreeSet<String>,
}
pub fn identity(track: &Track) -> String {
    track
        .preparation
        .source_sha256
        .as_ref()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|s| format!("sha256:{}", s.to_ascii_lowercase()))
        .unwrap_or_else(|| format!("path:{}", track.path.display()))
}
/// Small ranking input: never clone waveform, stem, cue or section arrays for a worker.
pub fn snapshot(track: &Track) -> Track {
    let p = &track.preparation;
    let mut preparation = crate::Preparation {
        bpm: p.bpm,
        key: p.key.clone(),
        harmonic_key: p.harmonic_key.clone(),
        analysis: p.analysis.clone(),
        manual_override: p.manual_override,
        source_sha256: p.source_sha256.clone(),
        ..Default::default()
    };
    for key in ["artist", "title", "audio_sha256", "rating"] {
        if let Some(value) = p.extensions.get(key) {
            preparation.extensions.insert(key.into(), value.clone());
        }
    }
    if let Some(tags) = p.extensions.get("embedded_tags") {
        let mut values = serde_json::Map::new();
        for key in ["TrackArtist", "TrackTitle"] {
            if let Some(value) = tags.get(key) {
                values.insert(key.into(), value.clone());
            }
        }
        preparation
            .extensions
            .insert("embedded_tags".into(), values.into());
    }
    preparation
        .extensions
        .insert("genre".into(), serde_json::json!(crate::genres::values(p)));
    preparation.extensions.insert(
        "media_kind".into(),
        crate::media_kind::kind(&track.path, p).id().into(),
    );
    if let Some(energy) = crate::smart::energy(p) {
        preparation
            .extensions
            .insert("perceptual_energy".into(), energy.into());
    }
    content_advisory::set_manual(&mut preparation, content_advisory::classification(p));
    Track {
        path: track.path.clone(),
        title: track.title.clone(),
        preparation,
    }
}
pub fn permitted(track: &Track, policy: Policy) -> bool {
    matches!(
        (policy, content_advisory::classification(&track.preparation)),
        (Policy::Any, _)
            | (
                Policy::AvoidExplicit,
                Classification::Clean | Classification::Unknown
            )
            | (Policy::CleanOnly, Classification::Clean)
    )
}
/// Rank against the seed, exclude alternate copies/edits, then deduplicate results.
pub fn recommend(seed: &Track, library: &[Track], policy: Policy, count: usize) -> Vec<Match> {
    recommend_with_feedback(seed, library, policy, count, &Feedback::default())
}
pub fn recommend_with_feedback(
    seed: &Track,
    library: &[Track],
    policy: Policy,
    count: usize,
    feedback: &Feedback,
) -> Vec<Match> {
    let genres = crate::genres::values(&seed.preparation);
    let target = crate::smart::energy(&seed.preparation);
    let mut ranked: Vec<_> = library
        .iter()
        .enumerate()
        .filter_map(|(index, track)| {
            if feedback.rejected.contains(&identity(track))
                || crate::song_identity::same_song(seed, track)
                || !permitted(track, policy)
                || crate::media_kind::kind(&track.path, &track.preparation)
                    != crate::media_kind::Kind::Music
            {
                return None;
            }
            let mut cost = crate::smart::cost(&seed.preparation, &track.preparation, target);
            let mut reasons = Vec::new();
            if feedback.preferred.contains(&identity(track)) {
                cost -= 3.;
                reasons.push("You preferred or saved this song".into());
            }
            if track
                .preparation
                .extensions
                .get("rating")
                .and_then(|v| v.as_u64())
                .is_some_and(|r| r >= 4)
            {
                cost -= 1.;
                reasons.push("Your library rating".into());
            }
            let other = crate::genres::values(&track.preparation);
            if !genres.is_empty() && other.iter().any(|g| genres.contains(g)) {
                cost -= 2.;
                reasons.push("Matching genre".into());
            }
            if let (Some(a), Some(b)) = (seed.preparation.bpm, track.preparation.bpm) {
                reasons.push(format!("Tempo {a:.0} → {b:.0} BPM"));
            }
            if let (Some(a), Some(b)) = (target, crate::smart::energy(&track.preparation)) {
                reasons.push(format!("Energy {:.1} → {:.1}", 1. + a * 9., 1. + b * 9.));
            }
            if reasons.is_empty() {
                reasons.push("Limited metadata: analyze this song for a better match".into());
            }
            cost.is_finite().then_some(Match {
                index,
                cost,
                reasons,
            })
        })
        .collect();
    ranked.sort_by(|a, b| {
        a.cost
            .total_cmp(&b.cost)
            .then_with(|| library[a.index].path.cmp(&library[b.index].path))
    });
    let mut result: Vec<Match> = Vec::new();
    for candidate in ranked {
        if result.len() >= count.min(50) {
            break;
        }
        if !result.iter().any(|prior| {
            crate::song_identity::same_song(&library[prior.index], &library[candidate.index])
        }) {
            result.push(candidate);
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    fn track(n: usize, explicit: Classification) -> Track {
        let mut p = crate::Preparation {
            bpm: Some(120.),
            ..Default::default()
        };
        content_advisory::set_manual(&mut p, explicit);
        p.source_sha256 = Some(format!("{n:064x}"));
        Track {
            path: format!("{n}.mp3").into(),
            title: format!("Song {n}"),
            preparation: p,
        }
    }
    #[test]
    fn clean_only_returns_twenty_five_without_changing_any_preparation() {
        let library: Vec<_> = (0..40)
            .map(|n| {
                track(
                    n,
                    if n % 3 == 0 {
                        Classification::Explicit
                    } else {
                        Classification::Clean
                    },
                )
            })
            .collect();
        let before = serde_json::to_vec(&library).unwrap();
        let result = recommend(&library[0], &library, Policy::CleanOnly, 25);
        assert_eq!(result.len(), 25);
        assert!(result.iter().all(|m| content_advisory::classification(
            &library[m.index].preparation
        ) == Classification::Clean));
        assert_eq!(before, serde_json::to_vec(&library).unwrap());
        let compact: Vec<_> = library.iter().map(snapshot).collect();
        let compact_result = recommend(&compact[0], &compact, Policy::CleanOnly, 25);
        assert_eq!(
            result.iter().map(|m| m.index).collect::<Vec<_>>(),
            compact_result.iter().map(|m| m.index).collect::<Vec<_>>()
        );
        let mut large = library[1].clone();
        large
            .preparation
            .extensions
            .insert("waveform".into(), serde_json::json!([0, 1, 2, 3]));
        assert!(
            !snapshot(&large)
                .preparation
                .extensions
                .contains_key("waveform")
        );
    }
    #[test]
    fn preferences_never_override_clean_policy_or_reintroduce_rejects() {
        let pool = vec![
            track(0, Classification::Clean),
            track(1, Classification::Clean),
            track(2, Classification::Explicit),
            track(3, Classification::Clean),
        ];
        let mut feedback = Feedback::default();
        feedback.preferred.insert(identity(&pool[2]));
        feedback.preferred.insert(identity(&pool[3]));
        feedback.rejected.insert(identity(&pool[1]));
        let got = recommend_with_feedback(&pool[0], &pool, Policy::CleanOnly, 25, &feedback);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].index, 3);
    }
    #[test]
    fn seed_copies_and_duplicate_results_are_excluded() {
        let seed = track(0, Classification::Clean);
        let a = track(1, Classification::Unknown);
        let mut duplicate = a.clone();
        duplicate.path = "copy.mp3".into();
        let result = recommend(
            &seed,
            &[seed.clone(), seed.clone(), a, duplicate],
            Policy::AvoidExplicit,
            50,
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].index, 2);
        assert!(
            recommend(
                &seed,
                &[track(2, Classification::Unknown)],
                Policy::CleanOnly,
                25
            )
            .is_empty()
        );
    }
}
