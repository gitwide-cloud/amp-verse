//! First-party source setup is owned by the host; credentials never reach plugins.
use super::{
    playlist_oauth,
    playlist_service::{self, Access},
};
use eframe::egui;
use serde_json::Value;
use std::sync::mpsc;
enum ResultEvent {
    Loaded(Result<Access, String>),
    Read(Result<Value, String>, Access),
    Saved(Result<(), String>),
}
#[derive(Default)]
pub struct Manager {
    open: bool,
    url: String,
    access: Access,
    status: String,
    pending: Option<mpsc::Receiver<ResultEvent>>,
    oauth: Option<mpsc::Receiver<playlist_oauth::Event>>,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
    ready: Option<Value>,
    canceled: bool,
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}
impl Manager {
    pub fn open(&mut self, url: String, ctx: egui::Context) -> Result<(), String> {
        playlist_service::source(&url)?;
        if self.pending.is_some() || self.oauth.is_some() {
            return Err("Finish the current service connection or playlist read first.".into());
        }
        self.canceled = false;
        self.url = url;
        self.open = true;
        self.ready = None;
        self.status = "Reading saved service access…".into();
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(ResultEvent::Loaded(playlist_service::load_access()));
            ctx.request_repaint();
        });
        Ok(())
    }
    pub fn take(&mut self) -> Option<Value> {
        self.ready.take()
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        if let Some(receive) = &self.pending
            && let Ok(event) = receive.try_recv()
        {
            self.pending = None;
            match event {
                ResultEvent::Loaded(Ok(access)) => {
                    self.access = access;
                    self.status =
                        "Choose Read playlist. Service access stays on this device.".into();
                }
                ResultEvent::Read(Ok(value), access) => {
                    self.access = access;
                    if !self.canceled {
                        self.ready = Some(value);
                    }
                    self.open = false;
                    self.status = "Playlist read. Review its Library matches in Downloader.".into();
                }
                ResultEvent::Saved(Ok(())) => {
                    self.status = "Service access saved on this device.".into()
                }
                ResultEvent::Loaded(Err(e)) | ResultEvent::Saved(Err(e)) => self.status = e,
                ResultEvent::Read(Err(e), access) => {
                    self.access = access;
                    self.status = e;
                }
            }
        }
        if let Some(receive) = &self.oauth {
            while let Ok(event) = receive.try_recv() {
                match event {
                    playlist_oauth::Event::Browser(url) => {
                        ctx.open_url(egui::OpenUrl::new_tab(url));
                        self.status =
                            "Finish Spotify sign-in in your browser, then return here.".into();
                    }
                    playlist_oauth::Event::Connected(result) => {
                        self.oauth = None;
                        self.cancel = None;
                        match result {
                            Ok(access) => {
                                self.access = access;
                                self.status = "Spotify connected. Choose Read playlist.".into();
                            }
                            Err(e) => self.status = e,
                        };
                        break;
                    }
                }
            }
        }
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Playlist source access").open(&mut open).resizable(true).show(ctx,|ui|{
            ui.label("This reads song names and details only. It does not download service audio.");ui.label(&self.url);
            let busy=self.pending.is_some()||self.oauth.is_some();
            ui.add_enabled_ui(!busy,|ui|{
                match playlist_service::source(&self.url) {
                    Ok(playlist_service::Source::Youtube(_))=>{
                        ui.label("YouTube Data API key (public and unlisted playlists)");ui.add(egui::TextEdit::singleline(&mut self.access.youtube_key).password(true));
                        ui.hyperlink_to("How to create a YouTube API key","https://developers.google.com/youtube/v3/getting-started");
                        ui.weak("Enable YouTube Data API v3 for your key. Private playlists require a service export or an account-enabled provider.");
                    }
                    Ok(playlist_service::Source::Spotify(_))=>{
                        ui.label("Spotify application client ID");if ui.text_edit_singleline(&mut self.access.spotify_client).changed(){self.access.spotify_access.clear();self.access.spotify_refresh.clear();self.access.spotify_expires=0;}
                        ui.label("Register redirect URI: http://127.0.0.1:43871/callback");
                        ui.hyperlink_to("Spotify developer setup","https://developer.spotify.com/dashboard");
                        if ui.button(if self.access.spotify_access.is_empty(){"Connect Spotify…"}else{"Reconnect Spotify…"}).clicked(){
                            let(send,receive)=mpsc::channel();let(cancel,stop)=tokio::sync::oneshot::channel();self.cancel=Some(cancel);self.oauth=Some(receive);
                            playlist_oauth::connect(self.access.clone(),send,ctx.clone(),stop);
                        }
                    }
                    Err(error)=>{ui.label(error);}
                }
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Save access").clicked(){let access=self.access.clone();let(send,receive)=mpsc::channel();self.pending=Some(receive);let ctx=ctx.clone();std::thread::spawn(move||{let _=send.send(ResultEvent::Saved(playlist_service::save_access(&access)));ctx.request_repaint();});}
                    if ui.button("Read playlist").clicked(){let mut access=self.access.clone();let url=self.url.clone();let(send,receive)=mpsc::channel();self.pending=Some(receive);self.status="Reading playlist names…".into();let ctx=ctx.clone();std::thread::spawn(move||{let result=playlist_service::save_access(&access).and_then(|_|playlist_service::read(&url,&mut access));let _=send.send(ResultEvent::Read(result,access));ctx.request_repaint();});}
                    if ui.button("Remove all saved service access").clicked(){self.access=Access::default();let access=self.access.clone();let(send,receive)=mpsc::channel();self.pending=Some(receive);let ctx=ctx.clone();std::thread::spawn(move||{let _=send.send(ResultEvent::Saved(playlist_service::save_access(&access)));ctx.request_repaint();});}
                });
            });
            if busy{ui.spinner();}ui.label(&self.status);
        });
        self.open = open;
        if !open {
            self.canceled = true;
            if let Some(cancel) = self.cancel.take() {
                let _ = cancel.send(());
            }
        }
    }
}
