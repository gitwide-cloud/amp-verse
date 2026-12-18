//! Standalone client. Keep the DJ mixer and live models outside this target.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "basic/audio.rs"]
mod audio;

use amp_core::{
    Track, discovery,
    engine_api::{PROTOCOL, Request, Response},
};
use eframe::egui;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc,
    time::Duration,
};

enum ResultPage {
    Songs(PathBuf, Vec<Track>),
    Servers(Vec<discovery::Found>),
    Analysis(usize, Box<amp_core::Preparation>),
}
type Job = Result<ResultPage, String>;
#[derive(Default)]
struct Basic {
    root: PathBuf,
    tracks: Vec<Track>,
    servers: Vec<discovery::Found>,
    job: Option<mpsc::Receiver<Job>>,
    now: Option<usize>,
    player: Option<audio::Audio>,
    volume: f32,
    search: String,
    status: String,
    remote: bool,
}

fn analyze(root: &Path, index: usize, path: &Path) -> Job {
    let (root, relative) = amp_core::music_sources::owner(root, path).map_err(|e| e.to_string())?;
    let request = Request {
        protocol: PROTOCOL,
        root,
        relative,
        draft: None,
        force: false,
    };
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(if cfg!(windows) {
            "amp-engine.exe"
        } else {
            "amp-engine"
        });
    if !exe.is_file() {
        return Err("Install the analysis engine beside Basic.".into());
    }
    let mut child = amp_core::command(exe.to_str().ok_or("Cannot open the engine.")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = child
        .stdin
        .take()
        .ok_or("Cannot start analysis.")?
        .write_all(&serde_json::to_vec(&request).map_err(|e| e.to_string())?);
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    written.map_err(|e| e.to_string())?;
    match serde_json::from_slice::<Response>(&output.stdout)
        .map_err(|_| "Could not analyse this song.")?
    {
        Response::Prepared {
            protocol: PROTOCOL,
            preparation,
        } => {
            preparation.validate()?;
            Ok(ResultPage::Analysis(index, preparation))
        }
        Response::Skipped { .. } => Err("Another device is working on this song.".into()),
        Response::Error { message, .. } => Err(message),
        _ => Err("Please update the analysis engine.".into()),
    }
}

impl Basic {
    fn run(&mut self, ctx: &egui::Context, action: impl FnOnce() -> Job + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.status = "Working…".into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(action());
            ctx.request_repaint();
        });
    }
    fn load(&mut self, ctx: &egui::Context, root: PathBuf) {
        self.run(ctx, move || {
            amp_core::scan(&root)
                .map(|lib| ResultPage::Songs(root, lib.tracks))
                .map_err(|e| e.to_string())
        });
    }
    fn play(&mut self, i: usize, seconds: f64) {
        let Some(track) = self.tracks.get(i) else {
            return;
        };
        let path = amp_core::music_sources::audio_path(&self.root, &track.path);
        match audio::Audio::play(&path, seconds, self.volume) {
            Ok(player) => {
                self.player = Some(player);
                self.now = Some(i);
                self.status.clear();
            }
            Err(error) => self.status = error,
        }
    }
    fn stop(&mut self) {
        self.now = None;
        self.player = None;
    }
}

impl eframe::App for Basic {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(result) => {
                    self.job = None;
                    match result {
                        Ok(ResultPage::Songs(root, tracks)) => {
                            self.stop();
                            self.root = root;
                            self.tracks = tracks;
                            self.status = format!("{} songs", self.tracks.len());
                        }
                        Ok(ResultPage::Servers(servers)) => {
                            self.servers = servers;
                            self.status = format!("{} servers", self.servers.len());
                        }
                        Ok(ResultPage::Analysis(i, p)) => {
                            self.tracks[i].preparation = *p;
                            self.status = "Analysis complete".into();
                        }
                        Err(error) => self.status = error,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Work interrupted.".into();
                    self.job = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(dest)=std::env::var_os("BASIC_QA_ONLY").map(PathBuf::from) {
            if self.job.is_none() && !dest.exists() && self.player.is_none() {
                if self.tracks.len()!=1 || self.tracks[0].path!=Path::new("Generated.mp3"){panic!("Fixture only: {}",self.status);}
                self.play(0,0.);
                assert!(self.player.is_some(),"{}",self.status);
            }
            if let Some(p)=&mut self.player && p.position()>0.6 && !dest.exists(){
                p.toggle().unwrap();
                assert!(p.paused);
                p.toggle().unwrap();
                self.play(0,2.0);
                assert!(self.player.as_ref().unwrap().position()>=2.);
                std::fs::write(&dest,"decoded, paused, resumed, seeked").unwrap();
                ctx.request_screenshot(move |image|{
                    use eframe::icon_data::IconDataExt;
                    let icon=egui::IconData{width:image.size[0] as u32,height:image.size[1] as u32,
                        rgba:image.pixels.iter().flat_map(|c|c.to_array()).collect()};
                    std::fs::write(dest.with_extension("png"),icon.to_png_bytes().unwrap()).unwrap();
                });
            } else if dest.with_extension("png").exists() && self.player.as_ref().is_some_and(|p|p.position()>3.){
                self.stop();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
        if let Some(ok) = self.player.as_mut().and_then(audio::Audio::end) {
            let next = self.now.unwrap_or(0) + 1;
            self.stop();
            if !ok {
                self.status = "Could not play this file. Check FFmpeg and the audio file.".into();
            } else if next < self.tracks.len() {
                self.play(next, 0.);
            }
        }
        if self.player.as_ref().is_some_and(|p| !p.paused) || self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("AMP Verse   /   Basic");
            ui.selectable_value(&mut self.remote, false, "Library");
            ui.selectable_value(&mut self.remote, true, "Remote");
            ui.weak(env!("CARGO_PKG_VERSION"));
        });
        ui.separator();
        if let Some(i) = self.now {
            ui.strong(&self.tracks[i].title);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new("Previous"))
                    .clicked()
                {
                    self.play(i - 1, 0.);
                }
                if let Some(p) = &mut self.player {
                    if ui.button(if p.paused { "Play" } else { "Pause" }).clicked()
                        && let Err(e) = p.toggle()
                    {
                        self.status = e;
                    }
                    let mut pos = p.position();
                    ui.label(format!("{}:{:02}", pos as u64 / 60, pos as u64 % 60));
                    if let Some(info) = &self.tracks[i].preparation.analysis {
                        let r = ui.add(
                            egui::Slider::new(&mut pos, 0.0..=info.duration.max(0.))
                                .show_value(false),
                        );
                        if r.drag_stopped() || r.clicked() {
                            self.play(i, pos);
                        }
                    }
                }
                if ui
                    .add_enabled(i + 1 < self.tracks.len(), egui::Button::new("Next"))
                    .clicked()
                {
                    self.play(i + 1, 0.);
                }
                if ui.button("Stop").clicked() {
                    self.stop();
                }
                if ui
                    .add(egui::Slider::new(&mut self.volume, 0.0..=1.0).text("Volume"))
                    .changed()
                    && let Some(p) = &self.player
                {
                    p.volume(self.volume);
                }
            });
        }
        ui.label(&self.status);
        if self.remote {
            if ui
                .add_enabled(self.job.is_none(), egui::Button::new("Find servers"))
                .clicked()
            {
                self.run(ui.ctx(), || discovery::discover().map(ResultPage::Servers));
            }
            for server in &self.servers {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&server.info.name);
                    ui.hyperlink_to(
                        format!("Open remote · {}", server.address),
                        format!("http://{}/", server.address),
                    );
                });
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.job.is_none(), egui::Button::new("Choose music folder"))
                .clicked()
                && let Some(root) = rfd::FileDialog::new().pick_folder()
            {
                self.load(ui.ctx(), root);
            }
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search songs"));
        });
        let query = self.search.to_lowercase();
        let rows: Vec<_> = self
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                (query.is_empty() || t.title.to_lowercase().contains(&query)).then_some(i)
            })
            .collect();
        egui::ScrollArea::vertical().show_rows(ui, 32., rows.len(), |ui, range| {
            for &i in &rows[range] {
                ui.horizontal(|ui| {
                    if ui.button("Play").clicked() {
                        self.play(i, 0.);
                    }
                    if ui
                        .add_enabled(self.job.is_none(), egui::Button::new("Analyse"))
                        .clicked()
                    {
                        let root = self.root.clone();
                        let path = self.tracks[i].path.clone();
                        self.run(ui.ctx(), move || analyze(&root, i, &path));
                    }
                    if let Some(bpm) = self.tracks[i].preparation.bpm {
                        ui.weak(format!("{bpm:.1} BPM"));
                    }
                    ui.add(egui::Label::new(&self.tracks[i].title).truncate())
                        .on_hover_text(&self.tracks[i].title);
                });
            }
        });
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "AMP Verse Client · Basic",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            let mut app = Basic {
                volume: 0.75,
                ..Default::default()
            };
            if let Some(root) = std::env::args_os()
                .nth(1)
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
            {
                app.load(&cc.egui_ctx, root);
            }
            Ok(Box::new(app))
        }),
    )
}

