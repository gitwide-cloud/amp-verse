//! Explicit generated-audio captures; normal player sessions never enter this path.
use super::Player;
use eframe::egui;
use std::path::PathBuf;
const MARKER: &str = "amp-verse-generated-ui-fixture-v1";
impl Player {
    fn prepare_capture_decks(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let root = self.root.canonicalize().map_err(|e| e.to_string())?;
        let temporary = std::env::temp_dir()
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !root.starts_with(temporary)
            || std::fs::read_to_string(root.join(".amp-ui-fixture")).map_err(|e| e.to_string())?
                != MARKER
        {
            return Err("Loaded UI captures require the generated temporary fixture".into());
        }
        let scale = std::env::var("AMP_SCREENSHOT_UI_SCALE")
            .unwrap_or_else(|_| "1".into())
            .parse::<f32>()
            .map_err(|e| e.to_string())?;
        if !matches!(scale, 1. | 1.5) {
            return Err("Capture scale must be 1 or 1.5".into());
        }
        ctx.set_zoom_factor(scale);
        let page = std::env::var("AMP_SCREENSHOT_DJ_PAGE").unwrap_or_else(|_| "deck".into());
        let pages: [u8; 2] = match page.as_str() {
            "deck" => [4, 4],
            "faders" => [0, 1],
            "pads" => [3, 2],
            _ => return Err("Capture page must be deck, faders or pads".into()),
        };
        let library = self
            .library
            .as_ref()
            .ok_or("Capture Library is not ready")?;
        let paths: Vec<_> = (0..6)
            .map(|deck| {
                let track = library
                    .tracks
                    .iter()
                    .find(|t| {
                        t.preparation
                            .extensions
                            .get("ui_fixture_deck")
                            .and_then(|v| v.as_u64())
                            == Some(deck)
                    })
                    .ok_or("Generated capture deck is missing")?;
                let path = root
                    .join(&track.path)
                    .canonicalize()
                    .map_err(|e| e.to_string())?;
                if !path.starts_with(&root) {
                    return Err("Capture audio left its temporary fixture".to_string());
                }
                Ok(path)
            })
            .collect::<Result<_, String>>()?;
        self.rack.six = match std::env::var("AMP_SCREENSHOT_DJ_SLOTS").as_deref() {
            Ok("2") => false,
            Ok("6") | Err(_) => true,
            _ => return Err("Capture slots must be 2 or 6".into()),
        };
        self.rack.live = [0, 1];
        self.run.auto = false;
        for (deck, path) in paths.into_iter().enumerate() {
            self.safe_load_original_path(deck, path, Some(1. + deck as f64))?;
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::unique(("card-inline-controls", deck)),
                    pages[deck % 2],
                );
                data.insert_temp(
                    egui::Id::unique(("card-knob-mode-stems", deck)),
                    pages[deck % 2] == 1,
                );
                data.insert_temp(
                    egui::Id::unique(("card-pad-bank-sampler", deck)),
                    pages[deck % 2] == 2,
                );
            });
        }
        self.status = "Generated UI fixture · six paused tracks · Auto Mix off".into();
        Ok(())
    }
    pub(super) fn capture_test_frame(&mut self, ctx: &egui::Context, path: PathBuf) {
        let loaded = std::env::var("AMP_SCREENSHOT_DJ_FIXTURE").as_deref() == Ok("1");
        if loaded && self.screenshot_frames == 0 {
            if let Err(error) = self.prepare_capture_decks(ctx) {
                eprintln!("Loaded UI capture failed: {error}");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.screenshot_frames = 1;
        }
        let ready = !loaded
            || self.audio.as_ref().is_some_and(|a| {
                (0..6).all(|d| {
                    a.loaded(d) && a.controls.ready[d].load(std::sync::atomic::Ordering::Relaxed)
                })
            });
        if ready {
            self.screenshot_frames = self.screenshot_frames.saturating_add(1);
            if self.screenshot_frames == if loaded { 90 } else { 20 } {
                super::capture(ctx, path);
            }
        }
        if loaded {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_requires_generated_marker_and_all_songs_before_loading_audio() {
        let fixture = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: fixture.path().to_owned(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        assert!(player.prepare_capture_decks(&ctx).is_err());
        assert!(player.audio.is_none());
        std::fs::write(fixture.path().join(".amp-ui-fixture"), MARKER).unwrap();
        assert!(player.prepare_capture_decks(&ctx).is_err());
        assert!(player.audio.is_none());
        assert!(player.loaded.iter().all(Option::is_none));
    }
}
