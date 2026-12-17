//! Explicit playback requests from an add-on. Neither action imports the file.
use super::*;

fn selected_file(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if !path.is_absolute() || !amp_core::supported(path) {
        return Err("Choose a completed audio download.".into());
    }
    let file = path
        .canonicalize()
        .map_err(|_| "The downloaded file is missing.")?;
    if !amp_core::supported(&file) || !file.is_file() {
        return Err("Choose an audio file.".into());
    }
    Ok(file)
}

impl Player {
    pub(super) fn external_player_file(&self) -> bool {
        self.loaded[0].is_none()
            && self.loaded_snapshot[0].is_some()
            && self.loaded_origin[0].is_some()
    }
    pub(super) fn play_download(&mut self, path: &str, preview: bool) -> Result<(), String> {
        if self.library_preview_blocked() || self.audio.as_ref().is_some_and(|a| a.fading()) {
            return Err("Pause playback and finish mixing before playing a download.".into());
        }
        self.output_admission.local_allowed()?;
        let file = selected_file(path)?;
        if preview {
            let root = file.parent().ok_or("The download folder is missing.")?;
            let track = amp_core::Track {
                path: file.file_name().ok_or("Choose an audio file.")?.into(),
                title: file
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                preparation: Default::default(),
            };
            return self
                .smart_preview
                .start_download(root, track, self.volume as f32 / 100.);
        }
        if self.playback_owner != playback_owner::Owner::Player {
            return Err("Switch to Player before playing a download.".into());
        }
        self.smart_preview.stop_download();
        self.flush_podcast_progress();
        self.note_remote_intent(0);
        self.safe_load_original_path(0, file, None)?;
        self.podcasts.leave_playback();
        self.player_sequence = Default::default();
        self.claim_playback(playback_owner::Owner::Player, 0, false);
        let audio = self.audio.as_ref().ok_or("Player is unavailable.")?;
        audio.sync(0, false)?;
        audio.set_rate(0, 1.);
        self.pitch[0] = 0.;
        audio.play(0)?;
        self.playing[0] = true;
        self.status = "Playing download".into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downloads_must_be_existing_audio_files() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("clip.wav");
        assert!(selected_file("clip.wav").is_err());
        assert!(selected_file(file.to_str().unwrap()).is_err());
        std::fs::write(&file, b"sample").unwrap();
        assert_eq!(
            selected_file(file.to_str().unwrap()).unwrap(),
            file.canonicalize().unwrap()
        );
        let other = folder.path().join("notes.txt");
        std::fs::write(&other, b"notes").unwrap();
        assert!(selected_file(other.to_str().unwrap()).is_err());
        let dir = folder.path().join("album.mp3");
        std::fs::create_dir(&dir).unwrap();
        assert!(selected_file(dir.to_str().unwrap()).is_err());
    }

    #[test]
    fn selected_download_takes_priority_before_the_audio_callback() {
        let mut player = Player {
            selected: Some(0),
            queue: vec![1],
            ..Default::default()
        };
        assert!(!player.external_player_file());
        player.loaded_origin[0] = Some("Downloads".into());
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "clip.wav".into(),
            title: "Clip".into(),
            preparation: Default::default(),
        });
        assert!(player.external_player_file());
        player.loaded[0] = Some(0);
        assert!(!player.external_player_file());
    }

    #[test]
    fn playing_a_download_cannot_interrupt_auto_mix() {
        let mut player = Player::default();
        player.run.auto = true;
        for preview in [false, true] {
            assert!(
                player
                    .play_download("ignored.wav", preview)
                    .unwrap_err()
                    .contains("Pause")
            );
        }
        assert!(player.run.auto);
        assert!(player.audio.is_none());
    }
}
