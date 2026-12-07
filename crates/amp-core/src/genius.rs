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
pub fn permitted(track: &Track, policy: Policy) -> bool {
    match (policy, content_advisory::classification(&track.preparation)) {
        (Policy::Any, _) => true,
        (Policy::AvoidExplicit, Classification::Explicit) => false,
        (Policy::AvoidExplicit, _) => true,
        (Policy::CleanOnly, Classification::Clean) => true,
        _ => false,
    }
}
/// Rank against the seed, exclude alternate copies/edits, then deduplicate results.
pub fn recommend(seed: &Track, library: &[Track], policy: Policy, count: usize) -> Vec<Match> {
    let genres = crate::genres::values(&seed.preparation);
    let target = crate::smart::energy(&seed.preparation);
    let mut ranked: Vec<_> = library
        .iter()
        .enumerate()
        .filter_map(|(index, track)| {
            if crate::song_identity::same_song(seed, track)
                || !permitted(track, policy)
                || crate::media_kind::kind(&track.path, &track.preparation)
                    != crate::media_kind::Kind::Music
            {
                return None;
            }
            let mut cost = crate::smart::cost(&seed.preparation, &track.preparation, target);
            let mut reasons = Vec::new();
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
