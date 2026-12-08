//! Content-based location refresh for an already adopted single-root library.
//! Runs before metadata lookup so external moves do not lose ID preparation.
use super::{Observation, load, prepared_song};
use crate::{coordination, preparation};
use std::path::Path;

pub(crate) fn refresh(root: &Path) -> Result<(), String> {
    if !super::uses_registered_preparation(root)? {
        return Ok(());
    }
    if !crate::music_sources::list(root)?.is_empty() {
        return Err("Registered additional sources require ownership migration".into());
    }
    let base = load(root)?;
    let inputs = crate::scan_single(root, false).map_err(|e| e.to_string())?;
    let mut observations = Vec::with_capacity(inputs.tracks.len());
    for track in &inputs.tracks {
        let audio = crate::resolve(root, &track.path).map_err(|e| e.to_string())?;
        observations.push(Observation {
            path: track
                .path
                .to_str()
                .ok_or("Non-UTF8 song path needs review")?
                .replace('\\', "/"),
            sha256: preparation::fingerprint(&audio)?,
        });
    }
    let next = base.registry().reconcile(&observations)?;
    // Location-only publication must never expose an uninitialized new ID.
    if next
        .songs
        .keys()
        .any(|id| !base.registry().songs.contains_key(id))
    {
        return Err("New audio needs registered preparation enrollment before rescan".into());
    }
    let _migration = coordination::Lock::acquire(&root.join("ampdj/catalog-migration"))?;
    let binding = prepared_song::library_binding(root)?;
    if !binding.by_id {
        return Err("Library authority changed during rescan".into());
    }
    prepared_song::validate_directories(root)?;
    // Offline identities retain preparation too; absence is never a fresh default.
    for (id, song) in &next.songs {
        let target = prepared_song::document(root, id)?;
        let bytes = prepared_song::read_record(root, &target, binding.catalog)?;
        prepared_song::decode(&bytes, id, &binding.library_id, &song.sha256)?;
    }
    for observation in &observations {
        let audio =
            crate::resolve(root, Path::new(&observation.path)).map_err(|e| e.to_string())?;
        if preparation::fingerprint(&audio)? != observation.sha256 {
            return Err("Audio changed during registered rescan".into());
        }
    }
    let current = crate::scan_single(root, false).map_err(|e| e.to_string())?;
    if current
        .tracks
        .iter()
        .map(|track| &track.path)
        .collect::<std::collections::BTreeSet<_>>()
        != inputs.tracks.iter().map(|track| &track.path).collect()
    {
        return Err("Library contents changed during registered rescan".into());
    }
    let file = super::document(root);
    let _registry = coordination::Lock::acquire(&file)?;
    if super::bytes(&file)? != base.revision {
        return Err("Registry changed during rescan".into());
    }
    base.registry().validate_successor(&next)?;
    if next != *base.registry() {
        coordination::atomic_write_under_migration_lock(&file, &next)?;
    }
    Ok(())
}
