//! Source positions and explicit Library matching. File I/O stays off the UI thread.
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};
type Loaded = Result<Option<amp_core::playlist_source::Source>, String>;
#[derive(Default)]
pub struct Manager {
    pending: Option<mpsc::Receiver<Loaded>>,
    data: Option<Loaded>,
    open: bool,
    path: PathBuf,
    root: PathBuf,
    choosing: Option<String>,
    search: String,
    changed: bool,
    pending_write: bool,
}
impl Manager {
    pub fn open(&mut self, root: &Path, path: PathBuf, ctx: egui::Context) {
        self.root = root.into();
        self.path = path;
        self.open = true;
        self.choosing = None;
        self.reload(ctx);
    }
    fn reload(&mut self, ctx: egui::Context) {
        self.data = None;
        let path = self.path.clone();
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(amp_core::playlist_source::read(&path));
            ctx.request_repaint();
        });
    }
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
    pub fn show(&mut self, ctx: &egui::Context, root: &Path, library: Option<&amp_core::Library>) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(value) => {
                    if self.pending_write && value.is_ok() {
                        self.changed = true;
                    }
                    self.pending_write = false;
                    self.data = Some(value);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.data = Some(Err(
                        "Playlist worker stopped. Close and reopen to retry.".into()
                    ));
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.open {
            return;
        }
        if root != self.root {
            self.open = false;
            self.choosing = None;
            return;
        }
        let mut open = self.open;
        let mut fill = None;
        egui::Window::new("Imported playlist positions").open(&mut open).resizable(true).show(ctx,|ui|{
   let Some(data)=&self.data else{ui.label("Reading imported playlist…");return;};let source=match data{Ok(Some(s))=>s,Ok(None)=>{ui.label("This playlist was not created from a source import.");return;},Err(e)=>{ui.label(e);return;}};
   ui.label(format!("{} positions · {} missing",source.entries.len(),source.missing()));if !source.url.is_empty(){ui.hyperlink_to("Open source playlist",&source.url);}
   if !source.auto_fill{ui.colored_label(egui::Color32::YELLOW,"You edited this playlist. Automatic filling is paused to preserve your changes.");}
   let missing=source.entries.iter().filter(|e|e.path.is_none()).map(|e|format!("{} - {}",e.artist,amp_core::playlist_text_import::recording_title(&e.title,&e.version))).collect::<Vec<_>>().join("\n");if ui.add_enabled(!missing.is_empty(),egui::Button::new("Copy missing songs")).clicked(){ui.ctx().copy_text(missing);}
   egui::ScrollArea::vertical().show(ui,|ui|{for(i,e)in source.entries.iter().enumerate(){ui.push_id(&e.id,|ui|{ui.horizontal_wrapped(|ui|{ui.colored_label(if e.path.is_some(){egui::Color32::from_rgb(61,220,132)}else{egui::Color32::from_rgb(255,82,82)},format!("{}. {} - {} · {}",i+1,e.artist,amp_core::playlist_text_import::recording_title(&e.title,&e.version),if e.path.is_some(){"In Library"}else{"Missing / confirm a match"}));if e.path.is_none()&&source.auto_fill&&ui.button("Choose Library song…").clicked(){self.choosing=Some(e.id.clone());self.search=e.title.clone();}});});}
    if let Some(row)=&self.choosing{ui.separator();ui.label("Choose the recording for this position. Nothing plays or changes until you choose Use.");ui.text_edit_singleline(&mut self.search);if let Some(library)=library{let query=self.search.to_lowercase();let terms:Vec<_>=query.split_whitespace().collect();for track in library.tracks.iter().filter(|t|{let names=format!("{} {}",t.title,t.preparation.extensions.get("artist").and_then(|v|v.as_str()).unwrap_or("")).to_lowercase();terms.iter().all(|s|names.contains(s))}).take(50){ui.horizontal_wrapped(|ui|{ui.label(format!("{} — {}",track.title,track.preparation.extensions.get("artist").and_then(|v|v.as_str()).unwrap_or("Unknown artist")));if ui.button("Use this recording").clicked(){fill=Some((source.id.clone(),row.clone(),track.path.clone()));}});}}else{ui.label("Open Library to choose a song.");}}
   });
  });
        self.open = open;
        if let Some((import, row, audio)) = fill {
            let root = self.root.clone();
            let path = self.path.clone();
            let ctx = ctx.clone();
            let (send, receive) = mpsc::channel();
            self.pending = Some(receive);
            self.data = None;
            self.choosing = None;
            self.pending_write = true;
            std::thread::spawn(move || {
                let result = amp_core::playlist_source::fill_exact(&root, &import, &row, &audio)
                    .and_then(|_| amp_core::playlist_source::read(&path));
                let _ = send.send(result);
                ctx.request_repaint();
            });
        }
    }
}
