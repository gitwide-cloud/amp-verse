//! Songs waiting for the Downloader: versions picked in a playlist that the
//! Library doesn't have yet. Each row has the search to paste into the
//! Downloader. Requests from this PC's playlists and from the server's are
//! listed together; a request is marked done once that version is imported.
use crate::Player;
use amp_core::playlist_versions::Request;
use eframe::egui;
use egui::RichText;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

#[derive(Default)]
struct State {
    open: bool,
    server: Vec<Request>,
    checked: Option<Instant>,
    job: Option<mpsc::Receiver<Result<Vec<Request>, String>>>,
    error: String,
}

fn state(ctx: &egui::Context) -> Arc<Mutex<State>> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(egui::Id::unique("download-requests"), || {
            Arc::new(Mutex::new(State::default()))
        })
        .clone()
    })
}

pub(crate) fn open(ctx: &egui::Context) {
    if let Ok(mut s) = state(ctx).lock() {
        s.open = true;
        s.checked = None;
    }
}

pub(crate) fn parse(value: &serde_json::Value) -> Vec<Request> {
    value["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| serde_json::from_value(r.clone()).ok())
        .collect()
}

/// Local and server requests, waiting ones first, the same search once.
pub(crate) fn merged(local: Vec<Request>, server: &[Request]) -> Vec<Request> {
    let mut out: Vec<Request> = Vec::new();
    for r in local.into_iter().chain(server.iter().cloned()) {
        match out.iter_mut().find(|o| o.search == r.search) {
            Some(o) => o.done |= r.done,
            None => out.push(r),
        }
    }
    out.sort_by_key(|r| (r.done, std::cmp::Reverse(r.added)));
    out
}

pub(crate) fn waiting(mut local: Vec<Request>, server: &[Request]) -> Vec<Request> {
    local.retain(|r| !r.done);
    let active: Vec<_> = server.iter().filter(|r| !r.done).cloned().collect();
    merged(local, &active)
}

impl Player {
    pub(super) fn download_requests_window(&mut self, ctx: &egui::Context) {
        let shared = state(ctx);
        let Ok(mut s) = shared.lock() else {
            return;
        };
        if !s.open {
            return;
        }
        if let Some(rx) = &s.job
            && let Ok(result) = rx.try_recv()
        {
            s.job = None;
            match result {
                Ok(list) => {
                    s.server = list;
                    s.error.clear();
                }
                Err(e) => s.error = e,
            }
        }
        if let Some(authority) = self.server_library.online_authority()
            && s.job.is_none()
            && s.checked
                .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
        {
            s.checked = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(
                    crate::library_devices::get(&authority, "/api/library/download-requests")
                        .map(|v| parse(&v)),
                );
                repaint.request_repaint();
            });
            s.job = Some(rx);
        }
        let list = merged(amp_core::playlist_versions::requests(&self.root), &s.server);
        let mut open = s.open;
        let mut finish: Option<String> = None;
        egui::Window::new("Downloader · songs to find")
            .open(&mut open)
            .default_width(520.)
            .show(ctx, |ui| {
                ui.weak(
                    "Versions you picked in a playlist that aren't in the Library. Copy a search into the Downloader; once the MP3 is imported, switch the playlist to it with Switch version.",
                );
                if !s.error.is_empty() {
                    ui.weak(format!("Server list unavailable: {}", s.error));
                }
                if list.is_empty() {
                    ui.label("Nothing waiting.");
                }
                egui::ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                    for r in &list {
                        ui.horizontal(|ui| {
                            let text = RichText::new(&r.search);
                            ui.label(if r.done { text.weak().strikethrough() } else { text.strong() });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if r.done {
                                    ui.weak("Imported");
                                    return;
                                }
                                if ui.button("Done").on_hover_text("Hide it from this list").clicked() {
                                    finish = Some(r.id.clone());
                                }
                                if ui.button("Copy search").clicked() {
                                    ui.ctx().copy_text(r.search.clone());
                                }
                            });
                        });
                    }
                });
            });
        s.open = open;
        drop(s);
        if let Some(id) = finish {
            // Local requests are marked here; the server marks its own when
            // the song arrives.
            let _ = amp_core::playlist_versions::finish(&self.root, &id);
            if let Some(authority) = self.server_library.online_authority() {
                let id = id.clone();
                std::thread::spawn(move || {
                    let url = format!(
                        "{}/api/library/download-requests/{id}/done",
                        authority.base.trim_end_matches('/')
                    );
                    let _ = crate::device_pairing::sign(ureq::post(&url), "POST", &url)
                        .header("x-amp-password", &authority.password)
                        .header("x-amp-server", &authority.server)
                        .send_empty();
                });
            }
            if let Ok(mut s) = shared.lock() {
                s.server.retain(|r| r.id != id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, search: &str, added: u64, done: bool) -> Request {
        Request {
            id: id.into(),
            artist: String::new(),
            title: String::new(),
            version: String::new(),
            search: search.into(),
            added,
            done,
        }
    }

    #[test]
    fn downloader_includes_remote_requests_once_even_if_local_history_is_done() {
        let remote = vec![
            request("pixel", "Artist - Song", 2, false),
            request("old", "Other", 3, true),
        ];
        let pending = waiting(
            vec![request("old-local", "Artist - Song", 1, true)],
            &remote,
        );
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, "pixel");
        assert_eq!(
            waiting(vec![request("here", "Artist - Song", 1, false)], &remote).len(),
            1
        );
    }
    #[test]
    fn waiting_requests_lead_and_repeats_merge() {
        let list = merged(
            vec![request("a", "Band - Song (Live)", 1, true)],
            &[
                request("b", "Band - Song (Live)", 2, false),
                request("c", "Band - Other", 3, false),
            ],
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].search, "Band - Other");
        assert!(list[1].done, "done on this PC wins");
        let parsed = parse(
            &serde_json::json!({"requests":[{"id":"x","artist":"A","title":"T","version":"","search":"A - T","added":5}]}),
        );
        assert_eq!(parsed[0].search, "A - T");
    }
}
