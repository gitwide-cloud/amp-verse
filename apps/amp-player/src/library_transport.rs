//! The Library and Player share one queue. Completed songs are session-only
//! and stored by path so a rescan cannot silently retarget them.
use super::*;

#[derive(Default)]
pub(super) struct Session {
    root: PathBuf,
    history: Vec<PathBuf>,
    indexed_generation: Option<u64>,
    indices: std::collections::HashMap<PathBuf, usize>,
    current: Option<PathBuf>,
    open: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Command {
    Now(usize, Option<usize>),
    Next(usize, Option<usize>),
    Append(usize),
    Remove(usize),
    Move(usize, usize),
}
#[derive(Clone)]
struct Drag(usize, usize);

pub(super) fn menu(ui: &mut egui::Ui, index: usize, slot: Option<usize>) -> Option<Command> {
    let result = if ui.button("Play now").clicked() {
        Command::Now(index, slot)
    } else if ui.button("Play next").clicked() {
        Command::Next(index, slot)
    } else if ui.button("Add to queue").clicked() {
        Command::Append(index)
    } else if let Some(at) = slot
        && ui.button("Remove from queue").clicked()
    {
        Command::Remove(at)
    } else {
        return None;
    };
    ui.close();
    Some(result)
}

fn reorder(queue: &mut Vec<usize>, from: usize, to: usize) {
    if from != to && from < queue.len() && to < queue.len() {
        let song = queue.remove(from);
        queue.insert(to, song);
    }
}

impl Player {
    pub(super) fn note_library_start(&mut self) {
        let Some(path) = self.loaded_track(0).map(|t| t.path.clone()) else {
            return;
        };
        let session = &mut self.library_session;
        if session.root != self.root {
            session.history.clear();
            session.current = None;
            session.root = self.root.clone();
            session.indexed_generation = None;
        }
        if let Some(previous) = session.current.replace(path) {
            session.history.push(previous);
        }
    }

    pub(super) fn library_command(&mut self, cmd: Command) {
        match cmd {
            Command::Now(index, slot) | Command::Next(index, slot) => {
                if let Some(at) = slot
                    && self.queue.get(at) == Some(&index)
                {
                    self.queue.remove(at);
                }
                self.player_sequence.smart = None;
                self.shuffle = false;
                self.repeat_one = false;
                if matches!(cmd, Command::Now(..)) {
                    self.player_sequence.explicit_regular = true;
                    self.play(0, index);
                    if let Some(audio) = &self.audio {
                        audio.set_fader(0.);
                    }
                } else {
                    self.queue.insert(0, index);
                }
            }
            Command::Append(index) => self.queue.push(index),
            Command::Remove(at) => {
                if at < self.queue.len() {
                    self.queue.remove(at);
                }
            }
            Command::Move(from, to) => reorder(&mut self.queue, from, to),
        }
        self.queue_selected = None;
        if self.playback_owner == playback_owner::Owner::Player && !self.queue.is_empty() {
            self.auto = true;
        }
    }

    pub(super) fn library_transport(&mut self, ui: &mut egui::Ui) {
        let player = self.playback_owner == playback_owner::Owner::Player;
        let mut command = None;
        let mut previous = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.library_session.history.is_empty(),
                    egui::Button::new("Previous"),
                )
                .clicked()
            {
                previous = true;
            }
            let playing = player && self.playing[0];
            if ui.button(if playing { "Pause" } else { "Play" }).clicked() {
                if player && self.loaded_track(0).is_some() {
                    self.toggle_player();
                } else if let Some(&song) = self.queue.first() {
                    command = Some(Command::Now(song, Some(0)));
                } else if let Some(song) = self.selected {
                    command = Some(Command::Now(song, None));
                }
            }
            if ui
                .add_enabled(!self.queue.is_empty(), egui::Button::new("Next"))
                .clicked()
            {
                command = Some(Command::Now(self.queue[0], Some(0)));
            }
            let title = if player {
                self.title(0)
            } else {
                "Choose a song"
            };
            ui.add_sized(
                [ui.available_width().clamp(88., 220.), 22.],
                egui::Label::new(title).truncate(),
            )
            .on_hover_text(title);
            let position = self.audio.as_ref().map_or(0., |a| a.source_position(0));
            let length = self
                .loaded_track(0)
                .and_then(|t| {
                    t.preparation
                        .analysis
                        .as_ref()
                        .map(|a| a.duration)
                        .or_else(|| t.preparation.extensions.get("duration_seconds")?.as_f64())
                })
                .or_else(|| {
                    self.audio
                        .as_ref()?
                        .remaining(0)
                        .map(|s| position + s as f64)
                })
                .filter(|v| v.is_finite() && *v > 0.)
                .unwrap_or_default();
            let mut seek = position;
            let response = ui
                .add_enabled(
                    player && length > 0.,
                    egui::Slider::new(&mut seek, 0.0..=length).show_value(false),
                )
                .on_hover_text("Move through this song");
            if response.changed() {
                self.seek_deck_relative(0, seek - position);
            }
            ui.add(egui::Slider::new(&mut self.volume, 0..=100).text("Volume"));
            if ui.button(format!("Queue ({})", self.queue.len())).clicked() {
                self.library_session.open = !self.library_session.open;
            }
        });
        if previous
            && self.library_session.root == self.root
            && let Some(lib) = &self.library
        {
            while let Some(path) = self.library_session.history.pop() {
                if let Some(i) = lib.tracks.iter().position(|t| t.path == path) {
                    if player && let Some(current) = self.loaded[0] {
                        self.queue.insert(0, current);
                    }
                    self.library_session.current = None;
                    command = Some(Command::Now(i, None));
                    break;
                }
            }
        }
        if let Some(cmd) = command {
            self.library_command(cmd);
        }
        if self.library_session.open {
            self.session_queue(ui.ctx());
        }
    }

    fn session_queue(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut action = None;
        egui::Window::new("Queue")
            .id(egui::Id::unique("session-queue"))
            .open(&mut open)
            .resizable(true)
            .default_size([460., 350.])
            .show(ctx, |ui| {
                if ui.button("Clear queue").clicked() {
                    self.queue.clear();
                    self.queue_selected = None;
                    self.library_session.indices = Default::default();
                    self.library_session.indexed_generation = None;
                    self.library_session.history.clear();
                }
                ui.weak("Drag songs to change the order. Right-click for more choices.");
                let Some(lib) = &self.library else { return };
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.playback_owner == playback_owner::Owner::Player
                        && let Some(index) = self.loaded[0]
                    {
                        ui.colored_label(
                            egui::Color32::LIGHT_GREEN,
                            format!(
                                "{} · {}",
                                if self.playing[0] {
                                    "Playing now"
                                } else {
                                    "Paused"
                                },
                                self.title(0)
                            ),
                        )
                        .context_menu(|ui| {
                            if let Some(cmd) = menu(ui, index, None) {
                                action = Some(cmd);
                            }
                        });
                    }
                    for (slot, &index) in self.queue.iter().enumerate() {
                        let Some(track) = lib.tracks.get(index) else {
                            continue;
                        };
                        let (state, color) = if slot == 0 {
                            ("Up next", egui::Color32::YELLOW)
                        } else {
                            ("Queued", egui::Color32::from_rgb(255, 164, 66))
                        };
                        let row = ui.add(
                            egui::Label::new(
                                RichText::new(format!("{state} · {}", track.title)).color(color),
                            )
                            .sense(egui::Sense::click_and_drag()),
                        );
                        row.dnd_set_drag_payload(Drag(slot, index));
                        if let Some(drag) = row.dnd_release_payload::<Drag>()
                            && self.queue.get(drag.0) == Some(&drag.1)
                        {
                            action = Some(Command::Move(drag.0, slot));
                        }
                        row.context_menu(|ui| {
                            if let Some(cmd) = menu(ui, index, Some(slot)) {
                                action = Some(cmd);
                            }
                        });
                    }
                    if self.library_session.root == self.root
                        && !self.library_session.history.is_empty()
                    {
                        ui.separator();
                        if self.library_session.indexed_generation != Some(self.library_generation)
                        {
                            self.library_session.indices = lib
                                .tracks
                                .iter()
                                .enumerate()
                                .map(|(i, t)| (t.path.clone(), i))
                                .collect();
                            self.library_session.indexed_generation = Some(self.library_generation);
                        }
                        let lookup = &self.library_session.indices;
                        for path in self.library_session.history.iter().rev() {
                            if let Some(&index) = lookup.get(path) {
                                ui.colored_label(
                                    egui::Color32::LIGHT_RED,
                                    format!("Played · {}", lib.tracks[index].title),
                                )
                                .context_menu(|ui| {
                                    if let Some(cmd) = menu(ui, index, None) {
                                        action = Some(cmd);
                                    }
                                });
                            }
                        }
                    }
                });
            });
        self.library_session.open = open;
        if let Some(cmd) = action {
            self.library_command(cmd);
        }
    }
}

#[test]
fn manual_queue_choices_leave_saved_playlists_alone() {
    let mut app = Player::default();
    app.library_command(Command::Append(5));
    app.library_command(Command::Append(3));
    app.library_command(Command::Next(3, Some(1)));
    assert_eq!(app.queue, [3, 5]);
    app.library_command(Command::Remove(0));
    assert_eq!(app.queue, [5]);
    assert!(app.playlist_snapshot.is_none());
}

#[test]
fn moving_keeps_deliberate_repeats_and_ignores_stale_drags() {
    let mut queue = vec![7, 2, 7, 3];
    reorder(&mut queue, 0, 3);
    reorder(&mut queue, 9, 1);
    assert_eq!(queue, [2, 7, 3, 7]);
}
