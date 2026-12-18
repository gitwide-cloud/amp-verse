//! Explicit refresh selection. This view never edits preparation or source files.
use amp_core::{Library, Playlist, show::SmartPlaylist};
use eframe::egui;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub sections: bool,
    scope: usize,
    folder: String,
    playlist: String,
}
impl Panel {
    pub fn show(
        &mut self,
        ui: &egui::Ui,
        library: Option<&Library>,
        regular: &[(PathBuf, Playlist)],
        smart: &[SmartPlaylist],
        busy: bool,
    ) -> Option<Vec<PathBuf>> {
        if !self.open {
            return None;
        }
        let mut open = true;
        let mut chosen = None;
        let mut cancel = false;
        egui::Window::new("Re-analyse library").open(&mut open).resizable(true).show(ui.ctx(),|ui|{
            ui.label("Refresh generated analysis. Manual cues, reviewed beat grids, tags, playlists and dislikes stay protected.");
            egui::ComboBox::from_id_salt("reanalysis-scope").selected_text(["All music","Folder","Playlist"][self.scope]).show_ui(ui,|ui|{for (scope,name) in ["All music","Folder","Playlist"].iter().enumerate(){ui.selectable_value(&mut self.scope,scope,*name);}});
            if self.scope==1{ui.label("Folder relative to the music library");ui.text_edit_singleline(&mut self.folder);}
            if self.scope==2{let selected_name=regular.iter().find(|(path,_)|self.playlist==format!("normal:{}",path.display())).map(|(_,list)|list.name.as_str()).or_else(||smart.iter().find(|list|self.playlist==format!("smart:{}",list.id)).map(|list|list.name.as_str())).unwrap_or("Choose playlist");egui::ComboBox::from_id_salt("reanalysis-playlist").selected_text(selected_name).show_ui(ui,|ui|{
                for (path,list) in regular{ui.selectable_value(&mut self.playlist,format!("normal:{}",path.display()),&list.name);}
                for list in smart{ui.selectable_value(&mut self.playlist,format!("smart:{}",list.id),&list.name);}
            });}
            let tracks=library.map_or(&[][..],|library|library.tracks.as_slice());
            let normal=regular.iter().find(|(path,_)|self.playlist==format!("normal:{}",path.display())).map(|(_,list)|list.tracks.iter().collect::<HashSet<_>>());
            let rules=smart.iter().find(|list|self.playlist==format!("smart:{}",list.id));
            let folder=Path::new(self.folder.trim());let valid_folder=!folder.as_os_str().is_empty()&&!folder.is_absolute()&&!self.folder.contains(':')&&folder.components().all(|part|matches!(part,std::path::Component::Normal(_)));
            let mut seen=HashSet::new();let paths:Vec<_>=tracks.iter().filter(|track|amp_core::media_kind::is_music(&track.path,&track.preparation)).filter(|track|match self.scope{0=>true,1=>valid_folder&&track.path.starts_with(folder),_=>normal.as_ref().is_some_and(|paths|paths.contains(&track.path))||rules.is_some_and(|rules|amp_core::show::eligible(rules,track))}).filter(|track|seen.insert(&track.path)).map(|track|track.path.clone()).collect();
            ui.checkbox(&mut self.sections,"Use installed section engine");
            if self.sections {
                ui.label("Add missing sections to analysed MP3s, one song at a time. Songs with results from this model keep them. Review suggestions before applying them. Install the section pack and Live stems first.");
                ui.weak("Allow several minutes per song. Songs over 5 minutes 27 seconds or with edits waiting for review are skipped.");
            }
            ui.strong(format!("{} songs will be queued",paths.len()));
            ui.weak("Time estimate: not measured yet. Processing speed depends on the installed engine and this computer; progress appears in the analysis queue.");
            ui.weak("Songs already being analysed on another device keep their active claim. Stop analysis queue can pause remaining work after starting.");
            ui.horizontal_wrapped(|ui|{if ui.add_enabled(!busy&&!paths.is_empty(),egui::Button::new(if self.sections {"Suggest song sections"} else {"Re-analyse these songs"})).clicked(){chosen=Some(paths);}
            if ui.button("Cancel").clicked(){cancel=true;}});
        });
        self.open = open && !cancel && chosen.is_none();
        chosen
    }
}
