//! Background bootstrap planning. Reports progress and supports explicit cancellation;
//! no registry, audio, preparation or playlist is written by this stage.
use super::{Observation, Projection, Registry, Snapshot, load, project};
use std::path::{Path, PathBuf};

pub struct ScanProgress {
    pub completed: usize,
    pub total: usize,
    pub path: Option<PathBuf>,
}
pub struct ScanPlan {
    pub root: PathBuf,
    pub base: Snapshot,
    pub registry: Registry,
    pub projection: Projection,
    sources: Vec<SourceEvidence>,
}
struct SourceEvidence {
    relative: PathBuf,
    absolute: PathBuf,
    length: u64,
    modified: std::time::SystemTime,
}
impl ScanPlan {
    /// Worker-only preflight, also required immediately before eventual adoption.
    /// Reject a changed/replaced source; never silently rehash or substitute it.
    pub fn verify_sources(&self) -> Result<(), String> {
        for source in &self.sources {
            let current =
                crate::resolve(&self.root, &source.relative).map_err(|e| e.to_string())?;
            let stat = std::fs::symlink_metadata(&current).map_err(|e| e.to_string())?;
            if current != source.absolute
                || !stat.is_file()
                || stat.file_type().is_symlink()
                || stat.len() != source.length
                || stat.modified().map_err(|e| e.to_string())? != source.modified
            {
                return Err(format!(
                    "Song changed after identity planning: {}",
                    source.relative.display()
                ));
            }
        }
        Ok(())
    }
}

/// Worker-thread entry point. The callback may return an error to cancel. Initial
/// enrollment reads every audio file; no hashing or callbacks belong in UI paint.
/// This is a plan, not atomic adoption: consumers must still qualify publication,
/// preparation-location lookup and all reference readers before enabling it.
pub fn prepare_scan(
    root: &Path,
    mut progress: impl FnMut(ScanProgress) -> Result<(), String>,
) -> Result<ScanPlan, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let base = load(&root)?;
    let library = crate::scan(&root).map_err(|e| e.to_string())?;
    // Core enumeration may omit an offline additional source. Do not mistake that
    // partial result for a complete identity snapshot.
    let sources = crate::music_sources::list(&root)?;
    let group = library
        .tree
        .folders
        .iter()
        .find(|folder| folder.name == crate::music_sources::PREFIX);
    for source in sources {
        if !group.is_some_and(|group| group.folders.iter().any(|folder| folder.name == source.id)) {
            return Err(format!(
                "Cannot plan identities while source is offline: {}",
                source.root.display()
            ));
        }
    }
    let total = library.tracks.len();
    progress(ScanProgress {
        completed: 0,
        total,
        path: None,
    })?;
    let mut observed = Vec::with_capacity(total);
    let mut sources = Vec::with_capacity(total);
    for (i, track) in library.tracks.iter().enumerate() {
        let audio = crate::resolve(&root, &track.path).map_err(|e| e.to_string())?;
        let before = std::fs::metadata(&audio).map_err(|e| e.to_string())?;
        let modified = before.modified().map_err(|e| e.to_string())?;
        let sha256 = crate::preparation::fingerprint(&audio)?;
        let after = std::fs::metadata(&audio).map_err(|e| e.to_string())?;
        if before.len() != after.len() || modified != after.modified().map_err(|e| e.to_string())? {
            return Err(format!(
                "Song changed while identity was measured: {}",
                track.path.display()
            ));
        }
        observed.push(Observation {
            path: track
                .path
                .to_str()
                .ok_or("Non-UTF8 song path needs review")?
                .replace('\\', "/"),
            sha256,
        });
        sources.push(SourceEvidence {
            relative: track.path.clone(),
            absolute: audio,
            length: before.len(),
            modified,
        });
        progress(ScanProgress {
            completed: i + 1,
            total,
            path: Some(track.path.clone()),
        })?;
    }
    let registry = base.registry().reconcile(&observed)?;
    let projection = project(&root, &registry, &library)?;
    let plan = ScanPlan {
        root,
        base,
        registry,
        projection,
        sources,
    };
    plan.verify_sources()?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_scan_plans_hashes_and_ids_without_publishing_or_changing_audio() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("a.wav"), b"fixture audio").unwrap();
        let mut progress = Vec::new();
        let planned = prepare_scan(temp.path(), |event| {
            progress.push((event.completed, event.total));
            Ok(())
        })
        .unwrap();
        assert_eq!(progress, vec![(0, 1), (1, 1)]);
        assert_eq!(planned.registry.songs.len(), 1);
        assert_eq!(
            crate::show::song_id(&planned.projection.library.tracks[0]),
            super::super::legacy_id("a.wav")
        );
        assert!(planned.base.registry().songs.is_empty());
        assert!(!temp.path().join("ampdj/song-registry.json").exists());
        assert_eq!(
            std::fs::read(temp.path().join("a.wav")).unwrap(),
            b"fixture audio"
        );
    }

    #[test]
    fn cancellation_never_publishes_a_partial_ledger() {
        let temp = tempfile::tempdir().unwrap();
        for path in ["a.wav", "b.wav"] {
            std::fs::write(temp.path().join(path), path.as_bytes()).unwrap();
        }
        let result = prepare_scan(temp.path(), |event| {
            if event.completed == 1 {
                Err("Cancelled by owner".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(result.err().unwrap(), "Cancelled by owner");
        assert!(!temp.path().join("ampdj").exists());
        for path in ["a.wav", "b.wav"] {
            assert_eq!(
                std::fs::read(temp.path().join(path)).unwrap(),
                path.as_bytes()
            );
        }
    }

    #[test]
    fn changed_sources_are_rejected_instead_of_using_stale_identity_evidence() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.wav");
        std::fs::write(&file, b"original").unwrap();
        let planned = prepare_scan(temp.path(), |_| Ok(())).unwrap();
        std::fs::write(&file, b"replacement with a different length").unwrap();
        assert!(planned.verify_sources().is_err());
        assert!(!temp.path().join("ampdj").exists());
        let result = prepare_scan(temp.path(), |event| {
            if event.completed == 1 {
                std::fs::write(&file, b"changed during progress callback").unwrap();
            }
            Ok(())
        });
        assert!(
            result
                .err()
                .unwrap()
                .contains("changed after identity planning")
        );
        assert!(!temp.path().join("ampdj").exists());
    }
}
