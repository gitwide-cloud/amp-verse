//! The local Genius list is a preview until the owner explicitly saves a new playlist.
use super::*;
pub(super) struct Panel {
    pub open: bool,
    seed: Option<PathBuf>,
    policy: amp_core::content_advisory::Policy,
    length: u8,
    generation: u64,
    results: Vec<amp_core::genius::Match>,
    job: Option<Job>,
    lookup: crate::song_lookup_ui::Panel,
    feedback: amp_core::genius::Feedback,
    status: String,
}
struct Job {
    generation: u64,
    seed: PathBuf,
    policy: amp_core::content_advisory::Policy,
    length: u8,
    receive: mpsc::Receiver<Result<Vec<amp_core::genius::Match>, String>>,
}
fn feedback_path(seed: &amp_core::Track) -> Option<PathBuf> {
    let id = amp_core::genius::identity(seed);
    let hash = id.strip_prefix("sha256:")?;
    Some(
        theme::settings_path()?
            .parent()?
            .join("genius-feedback")
            .join(format!("{hash}.json")),
    )
}
fn load_feedback(seed: &amp_core::Track) -> Result<amp_core::genius::Feedback, String> {
    let Some(path) = feedback_path(seed) else {
        return Ok(Default::default());
    };
    if !path.exists() {
        return Ok(Default::default());
    }
    serde_json::from_slice(&crate::addon_root::bounded_read(&path, 128 * 1024)?)
        .map_err(|_| "Genius preferences could not be read; existing file kept.".into())
}
fn save_feedback(seed: &amp_core::Track, actions: &[(String, bool)]) -> Result<bool, String> {
    if !actions.iter().any(|(id, _)| id.starts_with("sha256:")) {
        return Ok(false);
    }
    let Some(path) = feedback_path(seed) else {
        return Ok(false);
    };
    let mut feedback = load_feedback(seed)?;
    for (id, prefer) in actions {
        if !id.starts_with("sha256:") {
            continue;
        }
        if *prefer {
            feedback.rejected.remove(id);
            feedback.preferred.insert(id.clone());
        } else {
            feedback.preferred.remove(id);
            feedback.rejected.insert(id.clone());
        }
    }
    let bytes = serde_json::to_vec(&feedback).map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 {
        return Err("Genius preference limit reached; existing preferences kept.".into());
    }
    crate::addon_root::atomic_write(&path, &bytes)?;
    Ok(true)
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            seed: None,
            policy: amp_core::content_advisory::Policy::AvoidExplicit,
            length: 0,
            generation: 0,
            results: Vec::new(),
            job: None,
            lookup: Default::default(),
            feedback: Default::default(),
            status: String::new(),
        }
    }
}
impl Panel {
    pub(super) fn open_for(&mut self, path: &Path) {
        if self.seed.as_deref() != Some(path) {
            self.feedback = Default::default();
        }
        self.seed = Some(path.to_owned());
        self.results.clear();
        self.open = true;
    }
}
impl Player {
    pub(super) fn genius_api_settings(&mut self, ui: &mut egui::Ui) {
        self.genius.lookup.settings(ui);
    }
    pub(super) fn open_genius(&mut self) {
        if let Some(track) = self
            .selected
            .and_then(|i| self.library.as_ref()?.tracks.get(i))
        {
            self.genius.open_for(&track.path);
        } else {
            self.status = "Select a library song, then choose Genius.".into();
        }
    }
    pub(super) fn genius_ui(&mut self, ctx: &egui::Context) {
        if !self.genius.open {
            return;
        }
        let Some(library) = &self.library else {
            self.genius.open = false;
            return;
        };
        let position = self
            .genius
            .seed
            .as_ref()
            .and_then(|path| {
                (0..6).find(|d| self.loaded_track(*d).is_some_and(|t| &t.path == path))
            })
            .and_then(|d| self.audio.as_ref().map(|a| a.source_position(d)));
        let panel = &mut self.genius;
        if let Some(job) = &panel.job {
            match job.receive.try_recv() {
                Ok(results) => {
                    if job.generation == self.library_generation
                        && Some(&job.seed) == panel.seed.as_ref()
                        && job.policy == panel.policy
                        && job.length == panel.length
                    {
                        match results {
                            Ok(results) => panel.results = results,
                            Err(error) => panel.status = error,
                        }
                    }
                    panel.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    panel.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // Window bodies do not run while collapsed. Invalidate before rendering.
        if panel.generation != self.library_generation {
            panel.results.clear();
            panel.feedback = Default::default();
            panel.generation = self.library_generation;
        }
        let mut open = panel.open;
        let mut preview = None;
        let mut save = false;
        let mut start_mix = false;
        let mut stop_preview = false;
        let mut feedback_action = None;
        egui::Window::new("Genius · songs that fit together").id(egui::Id::unique("genius-window")).open(&mut open).default_size([620.,520.]).vscroll(true).show(ctx,|ui|{
            ui.weak("Matches from your library using tempo, key, energy and genre. No API token needed.");
            let seed=panel.seed.as_ref().and_then(|p|library.tracks.iter().find(|t|&t.path==p));
            let Some(seed)=seed else {ui.label("The selected song is no longer in this library. Select another song.");panel.results.clear();return;};
            ui.strong(format!("Based on: {}",seed.title));
            let query=crate::song_lookup::Query{identity:seed.preparation.source_sha256.clone().filter(|hash|hash.len()==64&&hash.bytes().all(|b|b.is_ascii_hexdigit())).unwrap_or_default(),artist:track_columns::cell(seed,"artist"),title:track_columns::cell(seed,"title"),album:track_columns::cell(seed,"album"),duration:seed.preparation.analysis.as_ref().map(|a|a.duration)};
            egui::CollapsingHeader::new("Song details & synced lyrics").show(ui,|ui|{let old=[("title",query.title.clone()),("primary_artist",query.artist.clone()),("album",query.album.clone()),("release_date",track_columns::cell(seed,"year"))].into_iter().map(|(k,v)|(k.into(),v)).collect();panel.lookup.show(ui,&query,position,&old);});
            let mut changed=false;
            ui.horizontal_wrapped(|ui|{for (i,label) in [(0,"25 songs"),(1,"50 songs"),(2,"1 hour")]{changed|=ui.selectable_value(&mut panel.length,i,label).changed();}});
            ui.horizontal_wrapped(|ui|{for policy in amp_core::content_advisory::Policy::ALL{changed|=ui.selectable_value(&mut panel.policy,policy,policy.label()).changed();}});
            if changed||panel.generation!=self.library_generation{panel.results.clear();}
            if ui.add_enabled(panel.job.is_none(),egui::Button::new("Generate Genius list")).clicked(){
                let tracks:Vec<_>=library.tracks.iter().map(amp_core::genius::snapshot).collect();let seed=amp_core::genius::snapshot(seed);let policy=panel.policy;let length=panel.length;let mut session=panel.feedback.clone();
                let saved:std::collections::HashSet<_>=self.dj_browser.playlists.iter().flat_map(|(_,p)|p.tracks.iter()).collect();for track in &tracks{if saved.contains(&track.path){session.preferred.insert(amp_core::genius::identity(track));}}
                let(tx,rx)=mpsc::channel();panel.job=Some(Job{generation:self.library_generation,seed:seed.path.clone(),policy,length,receive:rx});let ctx=ctx.clone();
                std::thread::spawn(move||{let result=(||->Result<_,String>{let mut feedback=load_feedback(&seed)?;feedback.preferred.extend(session.preferred);feedback.rejected.extend(session.rejected);let mut results=amp_core::genius::recommend_with_feedback(&seed,&tracks,policy,if length==0{25}else{50},&feedback);if length==2{let mut seconds=0.;results.retain(|m|{if let Some(duration)=tracks[m.index].preparation.analysis.as_ref().map(|a|a.duration).filter(|d|d.is_finite()&&*d>0.)&&seconds+duration<=3600.{seconds+=duration;true}else{false}});}Ok(results)})();let _=tx.send(result);ctx.request_repaint();});
                panel.generation=self.library_generation;
            }
            if panel.job.is_some(){ui.spinner();ui.label("Finding songs that fit…");ctx.request_repaint_after(Duration::from_millis(100));}
            ui.label(format!("{} matching songs · nothing added to your playlists",panel.results.len()));
            if panel.length==2{ui.weak("Up to one hour; songs without a measured duration are omitted.");}
            egui::ScrollArea::vertical().max_height(320.).show(ui,|ui|{
                for found in &panel.results{let track=&library.tracks[found.index];ui.horizontal_wrapped(|ui|{ui.label(&track.title).on_hover_text(format!("{} · fit cost {:.2}",found.reasons.join("; "),found.cost));if ui.button("Preview").clicked(){preview=Some(found.index);}
if ui.button("+ Prefer").clicked(){feedback_action=Some((amp_core::genius::identity(track),true));}
if ui.button("− Reject").clicked(){feedback_action=Some((amp_core::genius::identity(track),false));}});}
            });
            save=ui.add_enabled(!panel.results.is_empty(),egui::Button::new("Save as new playlist…")).clicked();
            start_mix=ui.add_enabled(!panel.results.is_empty(),egui::Button::new("Start Auto DJ")).clicked();
            stop_preview=ui.add_enabled(self.smart_preview.active(),egui::Button::new("Stop preview")).clicked();
            ui.label(&panel.status);
        });
        panel.open = open;
        if let Some((id, prefer)) = feedback_action {
            if prefer {
                panel.feedback.rejected.remove(&id);
                panel.feedback.preferred.insert(id.clone());
            } else {
                panel.feedback.preferred.remove(&id);
                panel.feedback.rejected.insert(id.clone());
                panel
                    .results
                    .retain(|m| amp_core::genius::identity(&library.tracks[m.index]) != id);
            }
            if let Some(seed) = panel
                .seed
                .as_ref()
                .and_then(|p| library.tracks.iter().find(|t| &t.path == p))
            {
                panel.status=save_feedback(seed,&[(id,prefer)]).map_or_else(|e|e,|durable|if durable{"Genius preference saved; no playlists changed."}else{"Preference kept for this session. Analyze the recording to remember it."}.into());
            }
        }
        let paths: Vec<_> = if save || start_mix {
            panel
                .results
                .iter()
                .filter_map(|m| library.tracks.get(m.index).map(|track| track.path.clone()))
                .collect()
        } else {
            Vec::new()
        };
        if let Some(index) = preview {
            self.preview_library_song(index);
        }
        if stop_preview {
            self.smart_preview.stop();
        }
        if start_mix {
            let result = (|| -> Result<(), String> {
                let directory = theme::settings_path()
                    .and_then(|p| p.parent().map(|p| p.join("genius-playlists")))
                    .ok_or("Settings folder unavailable")?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_nanos();
                let path = directory.join(format!("genius-{}-{stamp}.json", std::process::id()));
                let list = Playlist {
                    song_references: Vec::new(),
                    version: 1,
                    name: "Genius".into(),
                    tracks: paths.clone(),
                    companion_available: false,
                    sync: None,
                };
                list.save_in_library(&path, &self.root)
                    .map_err(|e| e.to_string())?;
                let id = performance::regular_playlist_id(&path);
                self.dj_browser.upsert_playlist(path, list);
                self.execute_control(control::Action::LoadPlaylist { playlist: id })?;
                self.execute_control(control::Action::AutoDj { enabled: true })?;
                self.smart_preview.stop();
                self.workspace.pane = 2;
                Ok(())
            })();
            self.status = result.map_or_else(
                |e| e,
                |_| "Genius list sent to DJ · Auto Mix enabled".into(),
            );
        }
        if save
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("AMP playlist", &["json"])
                .set_file_name("Genius.json")
                .save_file()
        {
            if path.exists() {
                self.status =
                    "Choose a new playlist filename; the existing playlist was kept.".into();
                return;
            }
            let list = Playlist {
                song_references: Vec::new(),
                version: 1,
                name: "Genius".into(),
                tracks: paths,
                companion_available: false,
                sync: None,
            };
            match list.save_in_library(&path, &self.root) {
                Ok(()) => {
                    let remembered = self.library.as_ref().and_then(|library| {
                        self.genius
                            .seed
                            .as_ref()
                            .and_then(|seed| library.tracks.iter().find(|t| &t.path == seed))
                            .map(|seed| {
                                let actions = list
                                    .tracks
                                    .iter()
                                    .filter_map(|path| {
                                        library.tracks.iter().find(|t| &t.path == path)
                                    })
                                    .map(|track| (amp_core::genius::identity(track), true))
                                    .collect::<Vec<_>>();
                                save_feedback(seed, &actions)
                            })
                    });
                    self.dj_browser.upsert_playlist(path, list);
                    self.status = if let Some(Err(error)) = remembered {
                        format!("Genius playlist saved; preference saving failed: {error}")
                    } else {
                        "Genius playlist saved. Audio, cues and preparation were unchanged.".into()
                    };
                }
                Err(error) => self.status = error.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_genius_preserves_playback_queue_and_preparation() {
        let track = amp_core::Track {
            path: "seed.mp3".into(),
            title: "Seed".into(),
            preparation: Default::default(),
        };
        let library = Library {
            tracks: vec![track],
            tree: amp_core::Folder {
                name: "Fixture".into(),
                folders: vec![],
                tracks: vec![0],
            },
        };
        let before = serde_json::to_vec(&library).unwrap();
        let mut player = Player {
            library: Some(library),
            selected: Some(0),
            queue: vec![0],
            ..Default::default()
        };
        player.open_genius();
        assert!(player.genius.open);
        assert_eq!(player.genius.seed, Some(PathBuf::from("seed.mp3")));
        assert_eq!(player.queue, vec![0]);
        assert!(player.audio.is_none());
        assert_eq!(
            before,
            serde_json::to_vec(player.library.as_ref().unwrap()).unwrap()
        );
        let ctx = egui::Context::default();
        let mut collapse = egui::collapsing_header::CollapsingState::load_with_default_open(
            &ctx,
            egui::Id::unique("genius-window").with("collapsing"),
            false,
        );
        collapse.set_open(false);
        collapse.store(&ctx);
        player.genius.results = vec![amp_core::genius::Match {
            index: 99,
            cost: 0.,
            reasons: vec![],
        }];
        player.genius.generation = 1;
        player.library_generation = 2;
        let mut output = ctx.run_ui(Default::default(), |_| player.genius_ui(&ctx));
        output.textures_delta.clear();
        assert!(
            player.genius.results.is_empty(),
            "A collapsed window must invalidate indices after library replacement"
        );
        let (tx, rx) = mpsc::channel();
        player.genius.job = Some(Job {
            generation: 2,
            seed: "seed.mp3".into(),
            policy: amp_core::content_advisory::Policy::Any,
            length: 0,
            receive: rx,
        });
        player.genius.policy = amp_core::content_advisory::Policy::CleanOnly;
        tx.send(Ok(vec![amp_core::genius::Match {
            index: 0,
            cost: 0.,
            reasons: vec![],
        }]))
        .unwrap();
        let mut output = ctx.run_ui(Default::default(), |_| player.genius_ui(&ctx));
        output.textures_delta.clear();
        assert!(
            player.genius.results.is_empty(),
            "A completed Any job must not populate a changed Clean-only view"
        );
    }
}
