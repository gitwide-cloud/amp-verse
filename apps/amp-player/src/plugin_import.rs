//! Explicit original-file Library handoff; disk work never runs in the UI frame.
use std::{path::PathBuf, sync::mpsc};
pub struct Prepared {
    pub root: PathBuf,
    pub count: usize,
    pub sources: Vec<amp_core::music_sources::Source>,
    pub tracks: Vec<amp_core::Track>,
    pub unreadable: usize,
}
#[derive(Default)]
pub struct Manager {
    pending: Option<mpsc::Receiver<Result<Prepared, String>>>,
}
impl Manager {
    pub fn start(
        &mut self,
        root: PathBuf,
        paths: Vec<PathBuf>,
        ctx: eframe::egui::Context,
    ) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("A Library handoff is already in progress.".into());
        }
        if paths.is_empty() || paths.len() > 1000 {
            return Err("Choose 1–1000 audio files.".into());
        }
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let result = (|| {
                let paths = paths
                    .into_iter()
                    .map(|p| p.canonicalize().map_err(|e| e.to_string()))
                    .collect::<Result<std::collections::BTreeSet<_>, String>>()?
                    .into_iter()
                    .collect::<Vec<_>>();
                let sources = amp_core::music_sources::add_files(&root, &paths)?;
                let canonical_root = root.canonicalize().map_err(|e| e.to_string())?;
                let mut tracks = Vec::new();
                let mut unreadable = 0;
                for audio in &paths {
                    let Some(path) = amp_core::relative_folder(audio, &canonical_root) else {
                        unreadable += 1;
                        continue;
                    };
                    let mut preparation = match amp_core::preparation::load(audio) {
                        Ok(value) => value,
                        Err(_) => {
                            unreadable += 1;
                            continue;
                        }
                    };
                    amp_core::genres::read_embedded(audio, &mut preparation);
                    let title = preparation
                        .extensions
                        .get("title")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            audio
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        });
                    tracks.push(amp_core::Track {
                        path,
                        title,
                        preparation,
                    });
                }
                Ok(Prepared {
                    root,
                    count: paths.len(),
                    sources,
                    tracks,
                    unreadable,
                })
            })();
            let _ = send.send(result);
            ctx.request_repaint();
        });
        Ok(())
    }
    pub fn take(&mut self) -> Option<Result<Prepared, String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("Library handoff worker stopped.".into()),
        };
        self.pending = None;
        Some(result)
    }
}
