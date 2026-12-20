//! Ephemeral Library tracks retain stable session indices; local roots and saved sources stay unchanged.
use super::*;
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(super) struct RemoteIntent {
    app: u64,
    engine: Option<(u64, u64)>,
    owner: playback_owner::Owner,
}
#[derive(Clone)]
pub(super) struct RemoteDjLoad {
    paths: Vec<PathBuf>,
    intent: [RemoteIntent; 6],
}
#[derive(Clone)]
pub(super) struct RemoteLoad {
    path: PathBuf,
    play: bool,
    owner: playback_owner::Owner,
    previous: Option<PathBuf>,
    was_playing: bool,
    intent: RemoteIntent,
}
impl Player {
    pub(super) fn note_remote_intent(&mut self, deck: usize) {
        if deck < 6 {
            self.remote_intent[deck] = self.remote_intent[deck]
                .checked_add(1)
                .expect("audio intent generation exhausted");
        }
    }
    pub(super) fn note_remote_intent_all(&mut self) {
        for deck in 0..6 {
            self.note_remote_intent(deck);
        }
    }
    pub(super) fn remote_intent_token(&self, deck: usize) -> RemoteIntent {
        RemoteIntent {
            app: self.remote_intent[deck],
            engine: self
                .audio
                .as_ref()
                .map(|audio| (audio.intent_identity(), audio.intent_generation(deck))),
            owner: self.playback_owner,
        }
    }
    pub(super) fn admit_remote_track(
        &self,
        index: usize,
        deck: usize,
    ) -> Result<Option<crate::library_assets::Admission>, String> {
        let path = &self
            .library
            .as_ref()
            .and_then(|lib| lib.tracks.get(index))
            .ok_or("Song unavailable")?
            .path;
        if self.server_library.owns(path) {
            self.server_library.admit(path, deck).map(Some)
        } else {
            Ok(None)
        }
    }
    pub(super) fn commit_remote_track(
        &self,
        deck: usize,
        admission: Option<crate::library_assets::Admission>,
    ) -> Result<(), String> {
        if let Some(admission) = admission {
            admission.commit()
        } else {
            self.server_library.local_replacement(deck);
            Ok(())
        }
    }
    pub(super) fn remote_library_ui(&mut self, ui: &mut egui::Ui) {
        self.library_commit_publisher.show(ui);
        let action = self.server_library.show(ui);
        if let Some(destination) = action {
            let Some(preview) = self.server_library.preview() else {
                return;
            };
            let name = preview.name.clone();
            let paths = preview.paths.clone();
            if self.library_preview_blocked() {
                self.status="Pause the current session before loading a different Library playlist; existing mix kept".into();
                return;
            }
            self.install_server_preview(library_remote::Preview {
                name: name.clone(),
                paths: paths.clone(),
            });
            let indices: Vec<_> = paths
                .iter()
                .filter_map(|path| {
                    self.library
                        .as_ref()?
                        .tracks
                        .iter()
                        .position(|track| &track.path == path)
                })
                .collect();
            if indices.len() != paths.len() || indices.is_empty() {
                self.status = "Wait for the Library preview to become available".into();
                return;
            }
            // Songs this PC has play from here; only the rest stream.
            let (indices, local) = self.prefer_local_copies(&paths, indices);
            let paths: Vec<PathBuf> = indices
                .iter()
                .filter_map(|&i| self.library.as_ref()?.tracks.get(i))
                .map(|t| t.path.clone())
                .filter(|p| self.server_library.owns(p))
                .collect();
            self.remote_loads = Default::default();
            self.remote_dj_load = None;
            self.auto = false;
            self.server_library.mark_loaded();
            self.queue = indices;
            self.queue_selected = None;
            self.player_sequence.smart = None;
            self.player_sequence.explicit_regular = true;
            match destination {
                library_remote::Destination::Player => {
                    if let Some(index) = self.queue.first().copied() {
                        self.selected = Some(index);
                        self.queue.remove(0);
                        self.load_deck_owned(0, index, false, playback_owner::Owner::Player);
                        self.status = format!(
                            "{name} loading into Player · {local} song{} from this PC, the rest stream · press Play when ready",
                            if local == 1 { "" } else { "s" }
                        );
                    }
                }
                library_remote::Destination::Dj => {
                    self.run.load_regular_playlist(name);
                    self.remote_dj_load = Some(RemoteDjLoad {
                        paths: paths.clone(),
                        intent: std::array::from_fn(|deck| self.remote_intent_token(deck)),
                    });
                    self.status = match self.execute_control(control::Action::PreloadNext) {
                        Ok(()) => {
                            self.remote_dj_load = None;
                            "Library playlist loaded to DJ · press Play when ready".into()
                        }
                        Err(error) => error,
                    };
                }
            }
        }
    }
    /// Swaps each streamed song for this PC's own copy when it has one: the
    /// same content first, else the same artist, title and version. Returns
    /// the queue and how many songs play locally.
    pub(super) fn prefer_local_copies(
        &self,
        paths: &[PathBuf],
        indices: Vec<usize>,
    ) -> (Vec<usize>, usize) {
        let Some(lib) = self.library.as_ref() else {
            return (indices, 0);
        };
        let mut by_hash = std::collections::HashMap::new();
        let mut by_name = std::collections::HashMap::new();
        for (i, track) in lib.tracks.iter().enumerate() {
            if self.server_library.owns(&track.path) {
                continue;
            }
            if let Some(hash) = &track.preparation.source_sha256 {
                by_hash.entry(hash.clone()).or_insert(i);
            }
            let song = amp_core::playlist_versions::of(track);
            if !song.title.is_empty() {
                by_name.entry(song.identity()).or_insert(i);
            }
        }
        let mut local = 0;
        let out = paths
            .iter()
            .zip(indices)
            .map(|(path, remote)| {
                let Some(item) = self.server_library.item(path) else {
                    return remote;
                };
                let found = item
                    .sha256
                    .as_ref()
                    .and_then(|h| by_hash.get(h))
                    .or_else(|| item.song.as_ref().and_then(|s| by_name.get(&s.identity())))
                    .copied();
                match found {
                    Some(i) => {
                        local += 1;
                        i
                    }
                    None => remote,
                }
            })
            .collect();
        (out, local)
    }
    fn remote_pins(&self) -> Vec<PathBuf> {
        let Some(root) = self.server_library.cache_root() else {
            return Vec::new();
        };
        self.loaded_origin
            .iter()
            .zip(&self.loaded_snapshot)
            .filter_map(|(origin, track)| {
                if origin.as_deref() == Some(root) {
                    track.as_ref().map(|track| track.path.clone())
                } else {
                    None
                }
            })
            .collect()
    }
    pub(super) fn remote_asset_ready(&mut self, index: usize) -> Result<bool, String> {
        let path = self
            .library
            .as_ref()
            .and_then(|lib| lib.tracks.get(index))
            .ok_or("Song unavailable")?
            .path
            .clone();
        if !self.server_library.owns(&path) {
            return Ok(true);
        }
        if let Some(error) = self.server_library.failure(&path) {
            return Err(error.into());
        }
        let pins = self.remote_pins();
        Ok(self.server_library.prepare(&path, pins))
    }
    pub(super) fn queue_has_remote_assets(&self) -> bool {
        self.queue.iter().any(|index| {
            self.library
                .as_ref()
                .and_then(|library| library.tracks.get(*index))
                .is_some_and(|track| self.server_library.owns(&track.path))
        })
    }
    pub(super) fn play_pending_remote(
        &mut self,
        deck: usize,
        owner: playback_owner::Owner,
    ) -> bool {
        if deck >= 6 {
            return false;
        }
        if self.audio.as_ref().is_some_and(|audio| audio.playing(deck)) {
            self.remote_loads[deck] = None;
            return false;
        }
        if self.remote_loads[deck].is_some() {
            self.note_remote_intent(deck);
        }
        let token = self.remote_intent_token(deck);
        if let Some(pending) = &mut self.remote_loads[deck] {
            pending.play = true;
            pending.owner = owner;
            pending.intent = token;
            self.status = library_remote::BUFFERING.into();
            return true;
        }
        false
    }
    pub(super) fn root_for_track(&self, index: usize) -> PathBuf {
        self.library
            .as_ref()
            .and_then(|lib| lib.tracks.get(index))
            .and_then(|track| self.server_library.cached_descriptor(&track.path))
            .map_or_else(|| self.root.clone(), |prepared| prepared.root)
    }
    pub(super) fn install_server_preview(&mut self, preview: library_remote::Preview) {
        let lib = self.library.get_or_insert_with(|| Library {
            tracks: Vec::new(),
            tree: Folder {
                name: "Library".into(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        });
        for path in preview.paths {
            if !lib.tracks.iter().any(|track| track.path == path)
                && let Some(track) = self.server_library.placeholder(&path)
            {
                lib.tracks.push(track);
            }
        }
        self.library_generation = self.library_generation.wrapping_add(1);
    }
    pub(super) fn poll_server_library(&mut self) {
        for deck in 0..6 {
            if self.loaded[deck].is_none()
                && !self.audio.as_ref().is_some_and(|audio| audio.playing(deck))
            {
                self.server_library.cleared(deck);
            } else if self
                .audio
                .as_ref()
                .is_some_and(|audio| audio.load_current(deck))
            {
                if self.loaded_origin[deck].as_deref() != self.server_library.cache_root() {
                    self.server_library.local_replacement(deck);
                }
                self.server_library.confirmed(deck);
            }
        }
        let pins = self.remote_pins();
        self.server_library.pin(pins);
        if self.server_library.poll().is_some() {
            self.status =
                "Server Library preview ready · current queue and playback unchanged".into();
        }
        for (path, fresh) in self.server_library.updates() {
            if let Some(track) = self
                .library
                .as_mut()
                .and_then(|lib| lib.tracks.iter_mut().find(|track| track.path == path))
            {
                track.preparation = fresh.preparation;
                track.title = fresh.title;
            }
        }
        let preview_paths = self.server_library.preview_prefetch();
        let next = self
            .queue
            .iter()
            .filter_map(|index| {
                self.library
                    .as_ref()?
                    .tracks
                    .get(*index)
                    .map(|track| track.path.clone())
            })
            .take(2)
            .collect::<Vec<_>>();
        let mut desired = next
            .iter()
            .chain(&preview_paths)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        desired.extend(
            self.remote_loads
                .iter()
                .flatten()
                .map(|pending| pending.path.clone()),
        );
        self.server_library.retain_candidates(&desired);
        for path in next.into_iter().chain(preview_paths) {
            if self.server_library.owns(&path) {
                let pins = self.remote_pins();
                self.server_library.prepare(&path, pins);
            }
        }
        if let Some(expected) = self.remote_dj_load.clone() {
            let current = self
                .queue
                .iter()
                .filter_map(|index| {
                    self.library
                        .as_ref()?
                        .tracks
                        .get(*index)
                        .map(|track| track.path.clone())
                })
                .collect::<Vec<_>>();
            if current != expected.paths
                || expected.intent != std::array::from_fn(|deck| self.remote_intent_token(deck))
                || self.library_preview_blocked()
            {
                self.remote_dj_load = None;
                self.status =
                    "Library DJ load cancelled because the session changed; current mix kept"
                        .into();
            } else {
                match self.execute_control(control::Action::PreloadNext) {
                    Ok(()) => {
                        self.remote_dj_load = None;
                        self.status =
                            "Library playlist loaded to DJ · press Play when ready".into();
                    }
                    Err(error) if error == library_remote::BUFFERING => {}
                    Err(error) => {
                        self.remote_dj_load = None;
                        self.status = error;
                    }
                }
            }
        }
        for deck in 0..6 {
            let Some(pending) = self.remote_loads[deck].clone() else {
                continue;
            };
            if self.server_library.prepared(&pending.path).is_none() {
                continue;
            }
            self.remote_loads[deck] = None;
            let previous = self.loaded_snapshot[deck]
                .as_ref()
                .map(|track| track.path.clone());
            let playing = self.audio.as_ref().is_some_and(|audio| audio.playing(deck));
            if pending.intent != self.remote_intent_token(deck)
                || previous != pending.previous
                || playing != pending.was_playing
            {
                if deck == 0 && pending.owner == playback_owner::Owner::Player {
                    self.auto = false;
                }
                self.status =
                    "Library load cancelled because audio intent changed; current audio kept"
                        .into();
                continue;
            }
            if let Some(index) = self.library.as_ref().and_then(|lib| {
                lib.tracks
                    .iter()
                    .position(|track| track.path == pending.path)
            }) {
                self.load_deck_owned(deck, index, pending.play, pending.owner);
            }
        }
    }
    pub(super) fn defer_remote_load(
        &mut self,
        deck: usize,
        index: usize,
        play: bool,
        owner: playback_owner::Owner,
    ) -> bool {
        self.remote_loads[deck] = None;
        let Some(path) = self
            .library
            .as_ref()
            .and_then(|lib| lib.tracks.get(index))
            .map(|track| track.path.clone())
        else {
            return false;
        };
        if !self.server_library.owns(&path) {
            return false;
        }
        match self.remote_asset_ready(index) {
            Ok(true) => false,
            Ok(false) => {
                self.remote_loads[deck] = Some(RemoteLoad {
                    path,
                    play,
                    owner,
                    previous: self.loaded_snapshot[deck]
                        .as_ref()
                        .map(|track| track.path.clone()),
                    was_playing: self.audio.as_ref().is_some_and(|audio| audio.playing(deck)),
                    intent: self.remote_intent_token(deck),
                });
                self.status = library_remote::BUFFERING.into();
                true
            }
            Err(error) => {
                self.status = error;
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_assets::{Item, Prepared};
    #[test]
    fn songs_this_pc_has_play_locally_and_only_the_rest_stream() {
        let mut by_hash = amp_core::Track {
            path: "Mine/a.mp3".into(),
            title: "Anything".into(),
            preparation: Default::default(),
        };
        by_hash.preparation.source_sha256 = Some("a".repeat(64));
        let mut by_name = amp_core::Track {
            path: "Mine/Band - Song (Live).mp3".into(),
            title: "Song (Live)".into(),
            preparation: Default::default(),
        };
        by_name
            .preparation
            .extensions
            .insert("artist".into(), serde_json::json!("Band"));
        let mut player = Player {
            library: Some(Library {
                tracks: vec![by_hash, by_name],
                tree: Folder {
                    name: "Local".into(),
                    folders: vec![],
                    tracks: vec![0, 1],
                },
            }),
            ..Default::default()
        };
        let song = |version: &str| amp_core::playlist_versions::Song {
            artist: "Band".into(),
            title: "Song".into(),
            version: version.into(),
        };
        let preview = player.server_library.fixture_preview(vec![
            Item {
                path: "server/a.mp3".into(),
                title: "A".into(),
                song: None,
                sha256: Some("a".repeat(64)),
            },
            Item {
                path: "server/live.mp3".into(),
                title: "Song (Live)".into(),
                song: Some(song("Live")),
                sha256: None,
            },
            Item {
                path: "server/video.mp3".into(),
                title: "Song (Music video)".into(),
                song: Some(song("Music video")),
                sha256: None,
            },
        ]);
        let paths = preview.paths.clone();
        player.install_server_preview(preview);
        let remote: Vec<usize> = paths
            .iter()
            .map(|p| {
                player
                    .library
                    .as_ref()
                    .unwrap()
                    .tracks
                    .iter()
                    .position(|t| &t.path == p)
                    .unwrap()
            })
            .collect();
        let (queue, local) = player.prefer_local_copies(&paths, remote.clone());
        assert_eq!(local, 2);
        assert_eq!(queue, vec![0, 1, remote[2]], "only the music video streams");
    }

    #[test]
    fn remote_preview_keeps_local_root_active_indices_and_duplicate_order() {
        let local = amp_core::Track {
            path: "local.mp3".into(),
            title: "Local".into(),
            preparation: Default::default(),
        };
        let mut player = Player {
            root: PathBuf::from("/original-library"),
            library: Some(Library {
                tracks: vec![local.clone()],
                tree: Folder {
                    name: "Local".into(),
                    folders: vec![],
                    tracks: vec![0],
                },
            }),
            loaded: [Some(0), None, None, None, None, None],
            loaded_snapshot: [Some(local), None, None, None, None, None],
            queue: vec![0],
            ..Default::default()
        };
        let item = Item {
            path: "server/song.mp3".into(),
            title: "Server song".into(),
            song: None,
            sha256: None,
        };
        let preview = player
            .server_library
            .fixture_preview(vec![item.clone(), item]);
        assert_eq!(preview.paths[0], preview.paths[1]);
        let remote = preview.paths[0].clone();
        player.install_server_preview(preview);
        assert_eq!(player.root, PathBuf::from("/original-library"));
        assert_eq!(player.loaded[0], Some(0));
        assert_eq!(player.queue, vec![0]);
        assert_eq!(player.library.as_ref().unwrap().tracks.len(), 2);
        assert_eq!(player.library.as_ref().unwrap().tracks[1].path, remote);
        player.accept_library_scan(Library {
            tracks: vec![player.library.as_ref().unwrap().tracks[0].clone()],
            tree: Folder {
                name: "Local".into(),
                folders: vec![],
                tracks: vec![0],
            },
        });
        assert_eq!(player.library.as_ref().unwrap().tracks.len(), 2);
        assert_eq!(player.loaded[0], Some(0));
    }
    #[test]
    fn remote_track_uses_its_own_cache_root_and_keeps_original_cues() {
        let local = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        amp_core::coordination::library_id(cache.path()).unwrap();
        std::fs::write(cache.path().join("cached.mp3"), b"audio").unwrap();
        let mut prep = amp_core::Preparation {
            bpm: Some(128.),
            ..Default::default()
        };
        prep.manual_cues.push(amp_core::preparation::Cue {
            id: "drop".into(),
            label: "Drop".into(),
            seconds: 2.5,
            ..Default::default()
        });
        amp_core::preparation::save(cache.path(), Path::new("cached.mp3"), &prep).unwrap();
        let mut player = Player {
            root: local.path().into(),
            ..Default::default()
        };
        let preview = player.server_library.fixture_preview(vec![Item {
            path: "original.mp3".into(),
            title: "Server song".into(),
            song: None,
            sha256: None,
        }]);
        let path = preview.paths[0].clone();
        player.install_server_preview(preview);
        player.server_library.fixture_prepared(
            path.clone(),
            Prepared {
                root: cache.path().into(),
                track: amp_core::Track {
                    path: "cached.mp3".into(),
                    title: "Server song".into(),
                    preparation: prep,
                },
            },
        );
        assert_eq!(player.root_for_track(0), cache.path());
        assert_eq!(player.root, local.path());
        let track = player.fresh_track(0).unwrap();
        assert_eq!(track.path, PathBuf::from("cached.mp3"));
        assert_eq!(track.preparation.manual_cues[0].seconds, 2.5);
        player.server_library.fixture_disconnected();
        assert!(player.server_library.prepared(&path).is_none());
        assert!(!player.server_library.prepare(&path, Vec::new()));
        assert!(player.server_library.admit(&path, 0).is_err());
        // Retain metadata ownership for the already loaded track without admitting cached playback.
        assert_eq!(player.root_for_track(0), cache.path());
        assert!(player.fresh_track(0).is_err());
        assert!(player.audio.is_none());
    }
    #[test]
    fn stopping_or_pausing_cancels_deferred_remote_audio() {
        let mut player = Player::default();
        let request = RemoteLoad {
            path: "__amp_remote/pending".into(),
            play: true,
            owner: playback_owner::Owner::Player,
            previous: None,
            was_playing: false,
            intent: player.remote_intent_token(0),
        };
        player.remote_loads[0] = Some(request.clone());
        player.pause_playback();
        assert!(player.remote_loads[0].is_none());
        player.remote_loads[0] = Some(request);
        player.stop(0);
        assert!(player.remote_loads[0].is_none());
        assert!(player.audio.is_none());
    }
    #[test]
    fn monotonically_changed_intent_rejects_path_and_playing_aba() {
        let mut player = Player::default();
        let original = player.remote_intent_token(0);
        player.note_remote_intent(0);
        player.note_remote_intent(0);
        assert_ne!(original, player.remote_intent_token(0));
        let owner = player.remote_intent_token(0);
        player.playback_owner = playback_owner::Owner::Dj;
        player.note_remote_intent_all();
        player.playback_owner = playback_owner::Owner::Player;
        player.note_remote_intent_all();
        assert_ne!(owner, player.remote_intent_token(0));
    }
    #[test]
    fn reopening_preview_keeps_admitted_cached_track_available() {
        let cache = tempfile::tempdir().unwrap();
        std::fs::write(cache.path().join("cached.mp3"), b"audio").unwrap();
        let mut remote = library_remote::Remote::default();
        let item = Item {
            path: "song.mp3".into(),
            title: "Song".into(),
            song: None,
            sha256: None,
        };
        let preview = remote.fixture_preview(vec![item.clone()]);
        let path = preview.paths[0].clone();
        remote.fixture_prepared(
            path.clone(),
            Prepared {
                root: cache.path().into(),
                track: amp_core::Track {
                    path: "cached.mp3".into(),
                    title: "Song".into(),
                    preparation: Default::default(),
                },
            },
        );
        remote.admit(&path, 0).unwrap().commit().unwrap();
        remote.fixture_preview(vec![item]);
        assert!(remote.prepared(&path).is_some());
        assert!(cache.path().join("cached.mp3").is_file());
    }
}
