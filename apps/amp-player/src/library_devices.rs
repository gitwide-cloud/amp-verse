//! Songs on other devices (phones, TVs, other PCs), from the connected
//! server's device song lists. Shown as chips on the Music page; picking one
//! lists that device's songs with where each one is.
use super::*;
use egui::{Color32, RichText};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Remote {
    pub id: String,
    pub name: String,
    /// Songs from this device stored on the server.
    pub songs: u64,
    /// Songs still only on the device.
    pub waiting: u64,
    pub playlists: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct RemoteSong {
    /// Where the server keeps its copy.
    pub server_path: String,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub status: String,
}

type SongsReply = mpsc::Receiver<Result<(Vec<RemoteSong>, u64, Vec<(String, u64)>), String>>;

#[derive(Default)]
struct State {
    devices: Vec<Remote>,
    checked: Option<Instant>,
    devices_job: Option<mpsc::Receiver<Result<Vec<Remote>, String>>>,
    songs: Option<(String, String, Vec<RemoteSong>, u64)>,
    playlists: Vec<(String, u64)>,
    songs_job: Option<(String, String, SongsReply)>,
    error: String,
}

fn state(ctx: &egui::Context) -> Arc<Mutex<State>> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(egui::Id::unique("library-remote-devices"), || {
            Arc::new(Mutex::new(State::default()))
        })
        .clone()
    })
}

pub(crate) fn get(
    authority: &crate::library_assets::Authority,
    path: &str,
) -> Result<serde_json::Value, String> {
    let url = format!("{}{}", authority.base.trim_end_matches('/'), path);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut response = crate::device_pairing::sign(agent.get(&url), "GET", &url)
        .header("x-amp-password", &authority.password)
        .header("x-amp-server", &authority.server)
        .call()
        .map_err(|e| e.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_json()
        .map_err(|e| e.to_string())
}

pub(crate) fn parse_devices(value: &serde_json::Value) -> Vec<Remote> {
    value["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some(Remote {
                id: d["device_id"].as_str()?.to_string(),
                name: d["name"].as_str().unwrap_or("Device").to_string(),
                songs: d["backed_up"].as_u64().unwrap_or(0),
                waiting: d["waiting"].as_u64().unwrap_or(0),
                playlists: d["playlists"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

pub(crate) fn parse_playlists(value: &serde_json::Value) -> Vec<(String, u64)> {
    value["playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            (
                p["name"].as_str().unwrap_or("Playlist").to_string(),
                p["songs"].as_u64().unwrap_or(0),
            )
        })
        .collect()
}

pub(crate) fn parse_songs(value: &serde_json::Value) -> (Vec<RemoteSong>, u64) {
    let songs = value["songs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| RemoteSong {
            server_path: s["server_path"].as_str().unwrap_or("").to_string(),
            title: s["title"].as_str().unwrap_or("").to_string(),
            artist: s["artist"].as_str().unwrap_or("").to_string(),
            bpm: s["bpm"].as_f64(),
            key: s["key"].as_str().unwrap_or("").to_string(),
            status: s["status"].as_str().unwrap_or("").to_string(),
        })
        .collect();
    (songs, value["total"].as_u64().unwrap_or(0))
}

/// Device chips' data: refreshed in the background every minute.
pub(crate) fn devices(
    ctx: &egui::Context,
    authority: Option<crate::library_assets::Authority>,
) -> Vec<Remote> {
    let shared = state(ctx);
    let Ok(mut s) = shared.lock() else {
        return Vec::new();
    };
    if let Some(rx) = &s.devices_job
        && let Ok(result) = rx.try_recv()
    {
        s.devices_job = None;
        match result {
            Ok(list) => {
                s.devices = list;
                s.error.clear();
            }
            Err(e) => s.error = e,
        }
    }
    let due = s
        .checked
        .is_none_or(|t| t.elapsed() > Duration::from_secs(60));
    if let Some(authority) = authority
        && due
        && s.devices_job.is_none()
    {
        s.checked = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(get(&authority, "/api/library/devices").map(|v| parse_devices(&v)));
            repaint.request_repaint();
        });
        s.devices_job = Some(rx);
    }
    s.devices.clone()
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn status_label(status: &str, device: &str) -> (String, Color32) {
    match status {
        "on_server" => ("On the server".into(), Color32::from_rgb(0x86, 0xef, 0xac)),
        "offline_copy" => ("Saved offline".into(), Color32::from_rgb(0x93, 0xc5, 0xfd)),
        _ => (
            format!("Only on {device}"),
            Color32::from_rgb(0xfc, 0xd3, 0x4d),
        ),
    }
}

impl Player {
    /// One device's songs, searched with the Music page's search box.
    pub(super) fn remote_device_songs(&mut self, ui: &mut egui::Ui, device: &Remote) {
        let shared = state(ui.ctx());
        let query = self.search.trim().to_string();
        let authority = self.server_library.online_authority();
        let (songs, total, loading, error, playlists) = {
            let Ok(mut s) = shared.lock() else { return };
            if let Some((id, q, rx)) = &s.songs_job
                && let Ok(result) = rx.try_recv()
            {
                let (id, q) = (id.clone(), q.clone());
                s.songs_job = None;
                match result {
                    Ok((list, total, playlists)) => {
                        s.songs = Some((id, q, list, total));
                        s.playlists = playlists;
                    }
                    Err(e) => s.error = e,
                }
            }
            let have = s
                .songs
                .as_ref()
                .is_some_and(|(id, q, _, _)| id == &device.id && q == &query);
            let asking = s
                .songs_job
                .as_ref()
                .is_some_and(|(id, q, _)| id == &device.id && q == &query);
            if !have
                && !asking
                && let Some(authority) = authority
            {
                let (tx, rx) = mpsc::channel();
                let path = format!(
                    "/api/library/devices/{}/songs?view=backup&limit=500&q={}",
                    encode(&device.id),
                    encode(&query)
                );
                let repaint = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(get(&authority, &path).map(|v| {
                        let (songs, total) = parse_songs(&v);
                        (songs, total, parse_playlists(&v))
                    }));
                    repaint.request_repaint();
                });
                s.songs_job = Some((device.id.clone(), query.clone(), rx));
            }
            match &s.songs {
                Some((id, q, list, total)) if id == &device.id && q == &query => (
                    list.clone(),
                    *total,
                    false,
                    s.error.clone(),
                    s.playlists.clone(),
                ),
                _ => (Vec::new(), 0, true, s.error.clone(), Vec::new()),
            }
        };
        ui.horizontal(|ui| {
            ui.strong(&device.name);
            ui.weak(format!(
                "{} backed up on the server · {} playlist{} · {} waiting to back up",
                device.songs,
                device.playlists,
                if device.playlists == 1 { "" } else { "s" },
                device.waiting
            ));
        });
        if !playlists.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Playlists:");
                for (name, count) in &playlists {
                    ui.label(RichText::new(format!("{name} · {count}")).size(12.));
                }
            });
        }
        ui.weak(if loading {
            "Loading the backup…".to_string()
        } else if total as usize > songs.len() {
            format!("Showing {} of {total} · search to narrow", songs.len())
        } else {
            format!("{total} songs backed up")
        });
        if !error.is_empty() && loading {
            ui.weak(format!("Couldn't reach the server: {error}"));
        }
        ui.weak("These are the server's copies. Songs waiting to back up copy over with Music backup on that device.");
        egui::ScrollArea::vertical()
            .id_salt("remote-device-songs")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for song in &songs {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [(ui.available_width() - 330.).max(160.), 24.],
                            egui::Label::new(RichText::new(&song.title).strong()).truncate(),
                        )
                        .on_hover_text(if song.server_path.is_empty() {
                            "Not on the server yet".to_string()
                        } else {
                            format!("Server copy: {}", song.server_path)
                        });
                        ui.add_sized(
                            [150., 24.],
                            egui::Label::new(RichText::new(&song.artist).weak()).truncate(),
                        );
                        ui.add_sized(
                            [70., 24.],
                            egui::Label::new(format!(
                                "{} {}",
                                song.bpm.map_or(String::new(), |b| format!("{b:.0}")),
                                song.key
                            )),
                        );
                        let (text, color) = status_label(&song.status, &device.name);
                        ui.label(RichText::new(text).size(11.).color(color));
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_lists_and_songs() {
        let devices = parse_devices(&serde_json::json!({"devices":[
            {"device_id":"abc","name":"Pedro's phone","songs":900,"own_songs":812,"backed_up":800,"waiting":12,"playlists":3},
            {"name":"no id"}
        ]}));
        assert_eq!(
            devices,
            vec![Remote {
                id: "abc".into(),
                name: "Pedro's phone".into(),
                songs: 800,
                waiting: 12,
                playlists: 3
            }]
        );
        let (songs, total) = parse_songs(&serde_json::json!({"total":2,"songs":[
            {"title":"Run","artist":"Band","bpm":124.0,"key":"8A","status":"on_server"},
            {"title":"Walk","status":"only_on_device"}
        ]}));
        assert_eq!(total, 2);
        assert_eq!(songs[1].status, "only_on_device");
        assert_eq!(
            status_label("only_on_device", "Pedro's phone").0,
            "Only on Pedro's phone"
        );
    }
}
