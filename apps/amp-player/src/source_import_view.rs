//! Cached source-slot details; NAS reads occur only on explicit open, off UI.
use eframe::egui;
use std::{path::PathBuf, sync::mpsc};
#[derive(Default)]
pub struct Manager {
    pending: Option<mpsc::Receiver<Result<Option<amp_core::playlist_source::Source>, String>>>,
    data: Option<Result<Option<amp_core::playlist_source::Source>, String>>,
    open: bool,
}
impl Manager {
    pub fn open(&mut self, path: PathBuf, ctx: egui::Context) {
        self.open = true;
        self.data = None;
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(amp_core::playlist_source::read(&path));
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.pending {
            if let Ok(value) = rx.try_recv() {
                self.data = Some(value);
                self.pending = None;
            }
        }
        if !self.open {
            return;
        }
        egui::Window::new("Imported playlist positions").open(&mut self.open).resizable(true).show(ctx,|ui|{
            let Some(data)=&self.data else {ui.label("Reading imported playlist…");return;};
            let source=match data {Ok(Some(source))=>source,Ok(None)=>{ui.label("This playlist was not created from a source import.");return;},Err(error)=>{ui.label(error);return;}};
            ui.label(format!("{} positions · {} missing",source.entries.len(),source.missing()));
            if !source.url.is_empty(){ui.hyperlink_to("Open source playlist",&source.url);}
            if !source.auto_fill {ui.colored_label(egui::Color32::YELLOW,"You edited this playlist. Automatic filling is paused so your changes stay in place.");}
            let missing=source.entries.iter().filter(|e|e.path.is_none()).map(|e|format!("{} - {}",e.artist,amp_core::playlist_text_import::recording_title(&e.title,&e.version))).collect::<Vec<_>>().join("\n");
            if ui.add_enabled(!missing.is_empty(),egui::Button::new("Copy missing songs")).clicked(){ui.ctx().copy_text(missing);}
            egui::ScrollArea::vertical().show(ui,|ui|{
                for (i,e) in source.entries.iter().enumerate(){let color=if e.path.is_some(){egui::Color32::from_rgb(61,220,132)}else{egui::Color32::from_rgb(255,82,82)};
                    ui.colored_label(color,format!("{}. {} - {} · {}",i+1,e.artist,amp_core::playlist_text_import::recording_title(&e.title,&e.version),if e.path.is_some(){"In Library"}else{"Missing — position kept"}));
                }
            });
        });
    }
}
