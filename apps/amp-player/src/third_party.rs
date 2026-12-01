//! Trusted process modules: explicit install, bounded protocol, event-driven rendering.
mod package;
use amp_plugin::{Action, Capability, HostMessage, Manifest, Node, Reply, Request, Viewport};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize)]
struct Installed {
    manifest: Manifest,
    grants: Vec<Capability>,
    trusted: bool,
    digest: String,
    files: std::collections::BTreeMap<String, String>,
}
#[derive(Default)]
pub struct Manager {
    installed: Vec<Installed>,
    loaded: bool,
    pending: Option<package::Pending>,
    active: Option<String>,
    process: Option<Process>,
    tree: Option<Node>,
    state: Value,
    busy: bool,
    failed: bool,
    sequence: u64,
    pub status: String,
    pub calls: Vec<amp_plugin::Call>,
    context: Value,
    context_generation: Option<u64>,
}
struct Process {
    child: Arc<Mutex<crate::receiver_process::Decoder>>,
    send: mpsc::SyncSender<Request>,
    receive: mpsc::Receiver<Result<Reply, String>>,
    ended: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Process {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }
}
fn read_line(reader: &mut impl BufRead) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    reader
        .take((amp_plugin::MAX_MESSAGE + 1) as u64)
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?;
    if line.is_empty() {
        return Err("Module exited without a reply".into());
    }
    if line.len() > amp_plugin::MAX_MESSAGE || line.last() != Some(&b'\n') {
        return Err("Module reply exceeds the message limit or is incomplete".into());
    }
    Ok(line)
}
impl Process {
    fn spawn(installed: &Installed, ctx: egui::Context) -> Result<Self, String> {
        let directory = package::directory(installed)?;
        let amp_plugin::Runtime::Process { exec, args } = &installed.manifest.runtime else {
            return Err("Unsupported runtime".into());
        };
        let executable = directory
            .join(exec)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !executable.starts_with(directory.canonicalize().map_err(|e| e.to_string())?) {
            return Err("Executable escapes the installed package".into());
        }
        let mut command = Command::new(executable);
        command.args(args).current_dir(&directory);
        Self::spawn_command(command, installed.grants.clone(), ctx)
    }
    fn spawn_command(
        mut command: Command,
        grants: Vec<Capability>,
        ctx: egui::Context,
    ) -> Result<Self, String> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = crate::receiver_process::spawn(&mut command).map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("Missing module input")?;
        let stdout = child.stdout.take().ok_or("Missing module output")?;
        let child = Arc::new(Mutex::new(child));
        let (input_tx, input_rx) = mpsc::sync_channel::<Vec<u8>>(1);
        std::thread::spawn(move || {
            for line in input_rx {
                if stdin.write_all(&line).and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        let (line_tx, line_rx) = mpsc::sync_channel(1);
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reader_ended = ended.clone();
        let reader_ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let line = read_line(&mut reader);
                let done = line.is_err();
                if done {
                    reader_ended.store(true, std::sync::atomic::Ordering::Release);
                    reader_ctx.request_repaint();
                }
                if line_tx.send(line).is_err() || done {
                    break;
                }
            }
        });
        let (send, requests) = mpsc::sync_channel::<Request>(1);
        let (results, receive) = mpsc::sync_channel(1);
        let owner = child.clone();
        std::thread::spawn(move || {
            for request in requests {
                let result = (|| -> Result<Reply, String> {
                    let mut data = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
                    if data.len() >= amp_plugin::MAX_MESSAGE {
                        return Err("Module request exceeds size limit".into());
                    }
                    data.push(b'\n');
                    input_tx
                        .try_send(data)
                        .map_err(|_| "Module input is blocked")?;
                    let bytes = line_rx
                        .recv_timeout(Duration::from_millis(request.deadline_ms))
                        .map_err(|_| "Module did not reply before its deadline")??;
                    let reply: Reply = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    amp_plugin::validate_reply(&reply, request.request_id, &grants)?;
                    if matches!(request.message, HostMessage::Render { .. })
                        && !reply.calls.is_empty()
                    {
                        return Err("Rendering must not change playback".into());
                    }
                    Ok(reply)
                })();
                let failed = result.is_err();
                if failed && let Ok(mut child) = owner.lock() {
                    let _ = child.kill();
                }
                if results.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
                if failed {
                    break;
                }
            }
            if let Ok(mut child) = owner.lock() {
                let _ = child.kill();
            }
        });
        Ok(Self {
            child,
            send,
            receive,
            ended,
        })
    }
}
impl Manager {
    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        match package::load_registry() {
            Ok(records) => self.installed = records,
            Err(e) => self.status = e,
        }
    }
    pub fn entries(&mut self) -> Vec<(String, String)> {
        self.load();
        self.installed
            .iter()
            .map(|p| (p.manifest.id.clone(), p.manifest.entry.title.clone()))
            .collect()
    }
    pub fn open(&mut self, id: &str) {
        self.load();
        self.close();
        // Re-read grants on an explicit open; another window may have updated or
        // removed this module since navigation was built. Never use stale grants.
        match package::load_registry() {
            Ok(records) => self.installed = records,
            Err(error) => {
                self.status = error;
                return;
            }
        }
        if self.installed.iter().any(|p| p.manifest.id == id) {
            self.active = Some(id.into());
        } else {
            self.status = "This plug-in is no longer installed.".into();
        }
    }
    pub fn close(&mut self) {
        if let Some(id) = &self.active
            && !self.failed
            && self.tree.is_some()
            && let Some(p) = self.installed.iter().find(|p| &p.manifest.id == id)
            && let Err(e) = package::save_state(id, p.manifest.state_schema, &self.state)
        {
            self.status = e;
        }
        self.process = None;
        self.active = None;
        self.tree = None;
        self.busy = false;
        self.failed = false;
    }
    pub fn active(&self) -> bool {
        self.active.is_some()
    }
    pub fn needs_context(&self, generation: u64) -> bool {
        self.context_generation != Some(generation)
    }
    pub fn set_context(&mut self, generation: u64, context: Value) {
        self.context = context;
        self.context_generation = Some(generation);
    }
    pub fn install_ui(&mut self, ui: &mut egui::Ui) {
        self.load();
        ui.heading("Third-party plug-ins");
        ui.weak("Install a plug-in package from its developer. Opening a plug-in runs its program on this computer.");
        if ui.button("Install plug-in package…").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("AMP plug-in", &["ampplugin"])
                .pick_file()
        {
            match package::inspect(&path) {
                Ok(p) => self.pending = Some(p),
                Err(e) => self.status = e,
            }
        }
        if let Some(pending) = &mut self.pending {
            ui.group(|ui|{
                ui.strong(format!("{} · {}",pending.manifest.name,pending.manifest.version));
                ui.label(format!("By {}",pending.manifest.publisher.name));
                ui.colored_label(egui::Color32::YELLOW,"Trusted program: this plug-in has your computer account's access. It is not sandboxed.");
                ui.weak("Permissions below restrict requests to AMP Verse. They do not restrict the program's own access to files or the network.");
                for c in &pending.manifest.capabilities {let mut granted=pending.grants.contains(c);if ui.checkbox(&mut granted,c.label()).changed(){if granted{pending.grants.push(*c)}else{pending.grants.retain(|g|g!=c)}}}
                ui.checkbox(&mut pending.trusted,"I trust this developer and want to install this program");
            });
            let install = ui
                .add_enabled(
                    pending.trusted,
                    egui::Button::new("Install reviewed plug-in"),
                )
                .clicked();
            let cancel = ui.button("Cancel installation").clicked();
            if install {
                self.close();
                let pending = self.pending.take().unwrap();
                match package::install(pending, &self.installed) {
                    Ok(records) => {
                        self.installed = records;
                        self.status = "Plug-in installed. Open its tab to start it.".into()
                    }
                    Err(e) => self.status = e,
                }
            } else if cancel {
                self.pending = None;
            }
        }
        let mut open = None;
        let mut remove = None;
        for p in &self.installed {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} · v{}", p.manifest.name, p.manifest.version));
                ui.colored_label(egui::Color32::GREEN, "● Installed");
                if ui.button("Open").clicked() {
                    open = Some(p.manifest.id.clone())
                }
                if ui.button("Remove").clicked() {
                    remove = Some(p.manifest.id.clone())
                }
            });
        }
        if let Some(id) = remove {
            self.close();
            match package::remove(&id, &self.installed) {
                Ok(records) => {
                    self.installed = records;
                    self.status = "Plug-in removed; its settings were kept.".into()
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(id) = open {
            self.open(&id);
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.active.clone() else {
            return;
        };
        let Some(installed) = self.installed.iter().find(|p| p.manifest.id == id).cloned() else {
            return;
        };
        ui.heading(&installed.manifest.entry.title);
        if ui.button("Close plug-in").clicked() {
            self.close();
            return;
        }
        if self.process.is_none() && !self.failed {
            match package::verified(&installed)
                .and_then(|_| Process::spawn(&installed, ui.ctx().clone()))
            {
                Ok(p) => {
                    self.process = Some(p);
                    match package::load_state(&id, installed.manifest.state_schema) {
                        Ok(s) => self.state = s,
                        Err(e) => {
                            self.status = e;
                            self.failed = true;
                            self.process = None;
                            return;
                        }
                    }
                    self.submit(HostMessage::Render {
                        state: self.state.clone(),
                        viewport: Viewport {
                            w: ui.available_width(),
                            h: ui.available_height(),
                        },
                        grants: installed.grants.clone(),
                        context: self.context_for(&installed),
                    });
                }
                Err(e) => {
                    self.status = e;
                    self.failed = true;
                }
            }
        }
        if let Some(process) = &self.process {
            match process.receive.try_recv() {
                Ok(Ok(reply)) => {
                    self.tree = Some(reply.tree);
                    self.state = reply.state;
                    self.calls.extend(reply.calls);
                    self.busy = false;
                    if let Err(e) =
                        package::save_state(&id, installed.manifest.state_schema, &self.state)
                    {
                        self.status = e;
                    }
                }
                Ok(Err(e)) => {
                    self.status = e;
                    self.failed = true;
                    self.busy = false;
                    self.process = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Plug-in stopped".into();
                    self.failed = true;
                    self.busy = false;
                    self.process = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if process.ended.load(std::sync::atomic::Ordering::Acquire) {
                        self.status = "Plug-in closed its connection".into();
                        self.failed = true;
                        self.busy = false;
                        self.process = None;
                    }
                }
            }
        }
        if self.failed {
            ui.label(format!("Plug-in unavailable: {}", self.status));
            if ui.button("Retry opening plug-in").clicked() {
                self.failed = false;
                self.process = None;
            }
            return;
        }
        if self.busy {
            ui.spinner();
        }
        if let Some(tree) = &self.tree {
            let mut action = None;
            ui.add_enabled_ui(!self.busy, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| render(ui, tree, &mut action));
            });
            if let Some(action) = action {
                self.submit(HostMessage::Action {
                    action,
                    state: self.state.clone(),
                    context: self.context_for(&installed),
                });
            }
        }
    }
    fn context_for(&self, p: &Installed) -> Value {
        if p.grants.contains(&Capability::LibraryRead) {
            self.context.clone()
        } else {
            json!({})
        }
    }
    fn submit(&mut self, message: HostMessage) {
        self.sequence += 1;
        if let Some(p) = &self.process {
            match p.send.try_send(Request {
                request_id: self.sequence,
                deadline_ms: 5000,
                host_api: amp_plugin::HOST_API,
                message,
            }) {
                Ok(()) => self.busy = true,
                Err(_) => {
                    self.status = "Plug-in is busy or stopped".into();
                    self.failed = true;
                    self.process = None;
                }
            }
        }
    }
}
fn render(ui: &mut egui::Ui, n: &Node, action: &mut Option<Action>) {
    ui.push_id(&n.id, |ui| match n.kind.as_str() {
        "column" | "list" => {
            ui.vertical(|ui| {
                for c in &n.children {
                    render(ui, c, action)
                }
            });
        }
        "row" => {
            ui.horizontal_wrapped(|ui| {
                for c in &n.children {
                    render(ui, c, action)
                }
            });
        }
        "grid" => {
            egui::Grid::new(&n.id).show(ui, |ui| {
                for c in &n.children {
                    render(ui, c, action);
                    ui.end_row();
                }
            });
        }
        "heading" => {
            ui.heading(&n.text);
        }
        "label" => {
            ui.label(&n.text);
        }
        "separator" => {
            ui.separator();
        }
        "spacer" => ui.add_space(n.value.as_f64().unwrap_or(8.).clamp(0., 200.) as f32),
        "button" => {
            if ui.button(&n.text).clicked() {
                *action = n.action.clone()
            }
        }
        "toggle" => {
            let mut v = n.value.as_bool().unwrap_or(false);
            if ui.checkbox(&mut v, &n.text).changed() {
                *action = changed(n, json!(v))
            }
        }
        "slider" => {
            let mut v = n.value.as_f64().unwrap_or(n.min).clamp(n.min, n.max);
            if ui
                .add(egui::Slider::new(&mut v, n.min..=n.max).text(&n.text))
                .drag_stopped()
            {
                *action = changed(n, json!(v))
            }
        }
        "text_input" => {
            let mut v = n.value.as_str().unwrap_or("").to_owned();
            if ui.text_edit_singleline(&mut v).lost_focus() {
                *action = changed(n, json!(v))
            }
        }
        "select" => {
            let mut selected = n.value.as_str().unwrap_or("").to_owned();
            egui::ComboBox::from_id_salt(&n.id)
                .selected_text(&selected)
                .show_ui(ui, |ui| {
                    for option in &n.options {
                        if ui
                            .selectable_value(&mut selected, option.clone(), option)
                            .changed()
                        {
                            *action = changed(n, json!(selected))
                        }
                    }
                });
        }
        "progress" => {
            ui.add(
                egui::ProgressBar::new(n.value.as_f64().unwrap_or(0.).clamp(0., 1.) as f32)
                    .text(&n.text),
            );
        }
        "table" => {
            egui::Grid::new(&n.id).striped(true).show(ui, |ui| {
                for c in &n.columns {
                    ui.strong(c);
                }
                ui.end_row();
                for (i, row) in n.rows.iter().enumerate() {
                    for cell in row {
                        if ui.selectable_label(false, cell).clicked() {
                            *action = changed(n, json!(i));
                        }
                    }
                    ui.end_row();
                }
            });
        }
        _ => {
            ui.weak(format!("Unsupported widget: {} ({})", n.kind, n.id));
        }
    });
}
fn changed(n: &Node, value: Value) -> Option<Action> {
    n.action.clone().map(|mut a| {
        a.args = json!({"args":a.args,"value":value});
        a
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> &'static std::path::Path {
        static FIXTURE: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        FIXTURE
            .get_or_init(|| {
                let directory = tempfile::tempdir().unwrap();
                let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tools/plugin_fixture.rs");
                let mut compiler =
                    Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
                compiler
                    .arg(source)
                    .arg("-o")
                    .arg(directory.path().join(if cfg!(windows) {
                        "fixture.exe"
                    } else {
                        "fixture"
                    }));
                if let Ok(flags) = std::env::var("RUSTFLAGS") {
                    compiler.args(flags.split_whitespace());
                }
                assert!(compiler.status().unwrap().success());
                directory
            })
            .path()
    }
    fn process(mode: &str) -> Process {
        let mut command = Command::new(fixture().join(if cfg!(windows) {
            "fixture.exe"
        } else {
            "fixture"
        }));
        command.arg(mode);
        Process::spawn_command(command, Vec::new(), egui::Context::default()).unwrap()
    }
    fn request(deadline_ms: u64) -> Request {
        Request {
            request_id: 1,
            deadline_ms,
            host_api: amp_plugin::HOST_API,
            message: HostMessage::Render {
                state: json!({}),
                viewport: Viewport { w: 640., h: 480. },
                grants: Vec::new(),
                context: json!({}),
            },
        }
    }
    #[test]
    fn process_protocol_handles_ui_and_fails_closed_without_replay() {
        let p = process("valid");
        p.send.send(request(2000)).unwrap();
        let reply = p
            .receive
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
        assert_eq!(reply.tree.text, "ok");
        assert_eq!(reply.state["retained"], true);
        let owner = p.child.clone();
        drop(p);
        assert!(owner.lock().unwrap().wait().unwrap().code() != Some(0));
        for mode in ["die", "malformed", "oversized", "timeout", "unauthorized"] {
            let p = process(mode);
            p.send
                .send(request(if mode == "timeout" { 100 } else { 2000 }))
                .unwrap();
            assert!(
                p.receive
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap()
                    .is_err(),
                "{mode}"
            );
            assert!(
                p.receive.recv_timeout(Duration::from_secs(1)).is_err(),
                "must not automatically restart or replay {mode}"
            );
        }
    }
    #[test]
    fn protocol_reads_are_bounded_and_require_a_complete_line() {
        assert!(read_line(&mut &b"no newline"[..]).is_err());
        assert!(read_line(&mut &vec![b'x'; amp_plugin::MAX_MESSAGE + 1][..]).is_err());
        assert_eq!(read_line(&mut &b"{}\n"[..]).unwrap(), b"{}\n");
    }
}
