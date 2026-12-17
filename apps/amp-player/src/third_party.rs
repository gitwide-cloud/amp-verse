//! Trusted process modules: explicit install, bounded protocol, event-driven rendering.
mod catalog;
mod catalog_ui;
mod package;
mod updates;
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
    pending_owner: Option<Installed>,
    active: Option<String>,
    view_open: bool,
    refresh_view: bool,
    render_pending: bool,
    process: Option<Process>,
    tree: Option<Node>,
    state: Value,
    busy: bool,
    failed: bool,
    sequence: u64,
    pub status: String,
    pub calls: Vec<amp_plugin::Call>,
    pub imports: crate::plugin_import::Manager,
    pub source_reader: crate::playlist_service_ui::Manager,
    source_metadata: Value,
    context: Value,
    context_generation: Option<u64>,
    receipt_ids: std::collections::BTreeSet<String>,
    names_job: Option<mpsc::Receiver<Result<Value, String>>>,
    drafts: std::collections::BTreeMap<String, Value>,
    queued: std::collections::VecDeque<Action>,
    updates: std::collections::BTreeMap<String, updates::Update>,
    update_job: Option<mpsc::Receiver<Result<UpdateEvent, String>>>,
    update_confirmation: Option<String>,
    expanded_addon: Option<String>,
    queued_updates: std::collections::BTreeSet<String>,
    update_failed: bool,
    update_progress: Option<f32>,
    online: Vec<catalog::Entry>,
    catalog_checked: bool,
    catalog_job: Option<mpsc::Receiver<Result<Vec<catalog::Entry>, String>>>,
    download_job: Option<mpsc::Receiver<Result<package::Pending, String>>>,
}
enum UpdateEvent {
    Progress(u64, u64),
    Downloaded(Box<(package::Pending, Installed)>),
}
struct Process {
    child: Arc<Mutex<crate::receiver_process::Decoder>>,
    send: mpsc::SyncSender<Request>,
    receive: mpsc::Receiver<Result<Reply, String>>,
    ended: Arc<std::sync::atomic::AtomicBool>,
    invalidated: Arc<std::sync::atomic::AtomicBool>,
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
        let invalidated = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let reader_invalidated = invalidated.clone();
        let reader_ended = ended.clone();
        let reader_ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let line = read_line(&mut reader);
                if line.as_ref().is_ok_and(|bytes| {
                    serde_json::from_slice::<Value>(bytes)
                        .ok()
                        .is_some_and(|v| v == json!({"event":"invalidate"}))
                }) {
                    if !reader_invalidated.swap(true, std::sync::atomic::Ordering::AcqRel) {
                        reader_ctx.request_repaint();
                    }
                    continue;
                }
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
                    if matches!(&request.message,HostMessage::Action{action,..} if action.name=="_amp_background_refresh")
                        && reply
                            .calls
                            .iter()
                            .any(|c| !matches!(c, amp_plugin::Call::LibraryPlaylistFill { .. }))
                    {
                        return Err("Background refresh may only finish a previously requested playlist download".into());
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
            invalidated,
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
        // Re-read grants on an explicit open; another window may have updated or
        // removed this module since navigation was built. Never use stale grants.
        match package::load_registry() {
            Ok(records) => {
                let unchanged = self.active.as_deref() == Some(id)
                    && self
                        .installed
                        .iter()
                        .find(|p| p.manifest.id == id)
                        .zip(records.iter().find(|p| p.manifest.id == id))
                        .is_some_and(|(a, b)| {
                            serde_json::to_value(a)
                                .ok()
                                .zip(serde_json::to_value(b).ok())
                                .is_some_and(|(a, b)| a == b)
                        });
                if !unchanged {
                    self.close();
                }
                self.refresh_view = unchanged;
                self.installed = records;
            }
            Err(error) => {
                self.close();
                self.status = error;
                return;
            }
        }
        if self.installed.iter().any(|p| p.manifest.id == id) {
            self.active = Some(id.into());
            self.view_open = true;
        } else {
            self.status = "This plug-in is no longer installed.".into();
        }
    }
    pub fn hide(&mut self) {
        self.view_open = false;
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
        self.view_open = false;
        self.refresh_view = false;
        self.tree = None;
        self.drafts.clear();
        self.queued.clear();
        self.busy = false;
        self.failed = false;
    }
    pub fn active(&self) -> bool {
        self.view_open && self.active.is_some()
    }
    pub fn is_active(&self, id: &str) -> bool {
        self.view_open && self.active.as_deref() == Some(id)
    }
    pub fn needs_context(&self, generation: u64) -> bool {
        self.context_generation != Some(generation)
    }
    pub fn set_context(&mut self, generation: u64, context: Value, ctx: &egui::Context) {
        self.context_generation = Some(generation);
        let previous = self.context["library_names"]["path"]
            .as_str()
            .map(str::to_owned);
        self.context = json!({});
        self.refresh_view = true;
        let requested = self.receipt_ids.clone();
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        self.names_job = Some(receive);
        std::thread::spawn(move || {
            let result = (|| {
                let settings = crate::theme::settings_path().ok_or("Settings unavailable")?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_nanos();
                let path = settings.with_file_name(format!("module-library-names-{stamp}.json"));
                let mut context = context;
                if let Some(root) = context["_library_root"]
                    .as_str()
                    .map(std::path::PathBuf::from)
                {
                    context["playlist_imports"] =
                        amp_core::playlist_source::receipts(&root, &requested)?;
                }
                if let Some(object) = context.as_object_mut() {
                    object.remove("_library_root");
                }
                let bytes = serde_json::to_vec(&context).map_err(|e| e.to_string())?;
                crate::addon_root::atomic_write(&path, &bytes)?;
                if let Some(previous) = previous {
                    let _ = std::fs::remove_file(previous);
                }
                Ok(json!({"library_names":{"schema":1,"revision":context["revision"],"path":path}}))
            })();
            if let Err(unsent) = send.send(result)
                && let Ok(context) = unsent.0
                && let Some(path) = context["library_names"]["path"].as_str()
            {
                let _ = std::fs::remove_file(path);
            }
            ctx.request_repaint();
        });
    }
    pub fn poll_updates(&mut self, ctx: &egui::Context) {
        self.poll_catalog(ctx);
        if self.update_job.is_none()
            && self.pending.is_none()
            && let Some(id) = self.queued_updates.pop_first()
        {
            self.start_plugin_update(&id, ctx);
        }
        if let Some(rx) = &self.update_job {
            match rx.try_recv() {
                Ok(Ok(UpdateEvent::Progress(done, total))) => {
                    self.update_progress = Some(done as f32 / total.max(1) as f32);
                    ctx.request_repaint();
                }
                Ok(Ok(UpdateEvent::Downloaded(downloaded))) => {
                    let (pending, owner) = *downloaded;
                    self.update_job = None;
                    if pending.trusted {
                        let id = pending.manifest.id.clone();
                        self.close();
                        match package::install_update(pending.clone(), &owner) {
                            Ok(records) => {
                                self.installed = records;
                                self.updates.remove(&id);
                                self.status = "Add-on updated; settings kept.".into();
                            }
                            Err(error) => {
                                self.status = error;
                                self.pending = Some(pending);
                                self.pending_owner = Some(owner);
                            }
                        }
                    } else {
                        self.pending = Some(pending);
                        self.pending_owner = Some(owner);
                        self.status =
                            "This update changes permissions. Review them before installing."
                                .into();
                    }
                }
                Ok(Err(error)) => {
                    self.update_job = None;
                    self.status = error;
                    self.update_failed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_job = None;
                    self.update_failed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    pub fn install_ui(&mut self, ui: &mut egui::Ui, filter: &str, search: &str) -> usize {
        self.load();
        let mut visible = self.online_ui(ui, filter, search);
        ui.heading("Third-party plug-ins");
        let check_updates = ui
            .add_enabled(
                self.update_job.is_none(),
                egui::Button::new("Check plug-in updates"),
            )
            .clicked();
        if check_updates {
            self.catalog_checked = false;
            ui.ctx().request_repaint();
        }
        if self.update_job.is_some() {
            ui.spinner();
            ui.label("Checking or downloading add-on update…");
            if let Some(progress) = self.update_progress {
                ui.add(egui::ProgressBar::new(progress).show_percentage());
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        ui.weak("Install a plug-in package from its developer. Opening a plug-in runs its program on this computer.");
        if ui
            .add_enabled(
                self.update_job.is_none() && self.pending.is_none(),
                egui::Button::new("Install plug-in package…"),
            )
            .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("AMP plug-in", &["ampplugin"])
                .pick_file()
        {
            match package::inspect(&path) {
                Ok(p) => {
                    self.pending = Some(p);
                    self.pending_owner = None;
                }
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
                let id = pending.manifest.id.clone();
                let result = if let Some(owner) = &self.pending_owner {
                    package::install_update(pending.clone(), owner)
                } else {
                    package::install(&pending, &self.installed)
                };
                match result {
                    Ok(records) => {
                        self.installed = records;
                        self.updates.remove(&id);
                        self.pending_owner = None;
                        self.update_failed = false;
                        self.status = "Plug-in installed. Open its tab to start it.".into()
                    }
                    Err(e) => {
                        self.status = e;
                        self.pending = Some(pending);
                    }
                }
            } else if cancel {
                self.pending = None;
            }
        }
        let mut open = None;
        let mut remove = None;
        let mut update_now = None;
        for p in &self.installed {
            if !Self::package_visible(
                &p.manifest.name,
                true,
                self.updates.contains_key(&p.manifest.id),
                filter,
                search,
            ) {
                continue;
            }
            visible += 1;
            let card = ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt((&p.manifest.id, "addon"))
                    .sense(egui::Sense::click()),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} · v{}", p.manifest.name, p.manifest.version));
                        if let Some(update) = self.updates.get(&p.manifest.id) {
                            if ui
                                .button(
                                    egui::RichText::new("↑ Update").color(egui::Color32::YELLOW),
                                )
                                .clicked()
                            {
                                self.update_confirmation = Some(p.manifest.id.clone());
                            }
                            ui.label(format!("{} → {}", p.manifest.version, update.version));
                        } else if ui
                            .button(egui::RichText::new("✓ Installed").color(egui::Color32::GREEN))
                            .clicked()
                        {
                            self.expanded_addon = Some(p.manifest.id.clone());
                        }
                        if ui.button("Open").clicked() {
                            open = Some(p.manifest.id.clone())
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some(p.manifest.id.clone())
                        }
                    });
                },
            );
            if card.response.clicked() {
                if self.updates.contains_key(&p.manifest.id) {
                    update_now = Some(p.manifest.id.clone());
                } else {
                    self.expanded_addon = Some(p.manifest.id.clone());
                }
            }
            if self.expanded_addon.as_deref() == Some(&p.manifest.id) {
                ui.label(format!("Publisher: {}", p.manifest.publisher.name));
                ui.label(format!("Permissions: {:?}", p.grants));
                if let Ok(path) = package::directory(p) {
                    ui.label(format!("Install location: {}", path.display()));
                }
            }
        }
        if let Some(id) = self.update_confirmation.clone()
            && let Some(update) = self.updates.get(&id)
        {
            let mut close = false;
            egui::Window::new("Update add-on")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label(format!(
                        "New version: {} · {}",
                        update.version,
                        if update.size == 0 {
                            "Size verified during download".into()
                        } else {
                            format!("{} bytes", update.size)
                        }
                    ));
                    ui.label(&update.notes);
                    ui.hyperlink_to("Release notes", &update.page);
                    if ui.button("Update now").clicked() {
                        update_now = Some(id.clone());
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            if close {
                self.update_confirmation = None;
            }
        }
        if let Some(id) = update_now {
            self.start_plugin_update(&id, ui.ctx());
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
        visible
    }
    pub fn show(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.names_job {
            match rx.try_recv() {
                Ok(Ok(context)) => {
                    if let Some(path) = self.context["library_names"]["path"].as_str() {
                        let _ = std::fs::remove_file(path);
                    }
                    self.context = context;
                    self.names_job = None;
                    self.refresh_view = true;
                }
                Ok(Err(error)) => {
                    self.context = json!({});
                    self.status = format!("Library check unavailable: {error}");
                    self.names_job = None;
                    self.refresh_view = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.names_job = None;
                    self.context = json!({});
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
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
                        Ok(s) => {
                            self.state = s;
                            self.track_receipts();
                        }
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
        if self.process.as_ref().is_some_and(|p| {
            p.invalidated
                .swap(false, std::sync::atomic::Ordering::AcqRel)
        }) {
            self.refresh_view = true;
        }
        if let Some(process) = &self.process {
            match process.receive.try_recv() {
                Ok(Ok(reply)) => {
                    if !self.render_pending {
                        self.drafts.clear();
                    }
                    if let Some(old) = &self.tree {
                        fn changed_draft(node: &Node, id: &str, value: &Value) -> bool {
                            if node.id == id {
                                return &node.value != value;
                            }
                            node.children
                                .iter()
                                .any(|child| changed_draft(child, id, value))
                        }
                        self.drafts
                            .retain(|id, value| changed_draft(old, id, value));
                    }
                    self.tree = Some(reply.tree);
                    self.state = reply.state;
                    self.track_receipts();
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
            self.queued.clear();
            ui.label(format!("Plug-in unavailable: {}", self.status));
            if ui.button("Retry opening plug-in").clicked() {
                self.failed = false;
                self.process = None;
            }
            return;
        }
        if self.refresh_view && !self.busy && self.queued.is_empty() {
            self.refresh_view = false;
            if self.context_for(&installed)["playlist_source_slots"] == true {
                self.submit(HostMessage::Action {
                    action: Action {
                        name: "_amp_background_refresh".into(),
                        args: json!({}),
                    },
                    state: self.state.clone(),
                    context: self.context_for(&installed),
                });
            } else {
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
        }
        self.send_next(&installed);
        if let Some(tree) = &self.tree {
            let mut actions = Vec::new();
            render_activity(ui, self.busy, self.render_pending);
            ui.add_enabled_ui(!self.busy || self.render_pending, |ui| {
                ui.push_id(&installed.manifest.id, |ui| {
                    if tree.kind == "workspace" {
                        render(ui, tree, &mut self.drafts, &mut actions);
                    } else {
                        egui::ScrollArea::vertical()
                            .show(ui, |ui| render(ui, tree, &mut self.drafts, &mut actions));
                    }
                });
            });
            // Commit edits before a button pressed in the same frame. Each queued
            // user action receives the state returned by the previous action.
            order_actions(tree, &self.drafts, &mut actions);
            if self.queued.len() + actions.len() > 32 {
                self.status = "Too many pending plug-in actions".into();
                self.failed = true;
                self.process = None;
                self.queued.clear();
            } else {
                self.queued.extend(actions.into_iter().map(|(_, a)| a));
                self.send_next(&installed);
            }
        }
    }
    fn send_next(&mut self, installed: &Installed) {
        if !self.busy
            && !self.failed
            && let Some(action) = self.queued.pop_front()
        {
            self.submit(HostMessage::Action {
                action,
                state: self.state.clone(),
                context: self.context_for(installed),
            });
        }
    }

    fn track_receipts(&mut self) {
        let mut ids = std::collections::BTreeSet::new();
        for list in self.state["wanted_playlists"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(id) = list["id"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 128)
            {
                ids.insert(id.to_owned());
            }
        }
        for job in self.state["transfers"].as_array().into_iter().flatten() {
            for completion in job["completions"].as_array().into_iter().flatten() {
                if let Some(id) = completion["binding"]["import_id"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                {
                    ids.insert(id.to_owned());
                }
            }
        }
        ids = ids.into_iter().take(128).collect();
        if ids != self.receipt_ids {
            self.receipt_ids = ids;
            self.context_generation = None;
        }
    }
    fn context_for(&self, p: &Installed) -> Value {
        let mut context = if p.grants.contains(&Capability::LibraryRead) {
            self.context.clone()
        } else {
            json!({})
        };
        if p.grants.contains(&Capability::LibraryAddReference) {
            context["playlist_import"] = json!(true);
            context["playlist_names_import"] = json!(true);
            context["playlist_source_slots"] = json!(p.grants.contains(&Capability::LibraryRead));
            context["playlist_service_reader"] = json!(true);
            context["playlist_source_result"] = self.source_metadata.clone();
        }
        context
    }
    pub fn source_result(&mut self, mut metadata: Value) {
        metadata["import_id"] = json!(amp_core::playlist_source::new_id());
        self.source_metadata = metadata;
        self.refresh_view = true;
    }
    fn submit(&mut self, message: HostMessage) {
        self.render_pending = matches!(&message, HostMessage::Render { .. })
            || matches!(&message,HostMessage::Action{action,..} if action.name=="_amp_background_refresh");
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
fn emit(actions: &mut Vec<(bool, Action)>, action: Option<Action>, command: bool) {
    if let Some(a) = action {
        actions.push((command, a));
    }
}
// Background progress replies must neither shift nor dim the live workspace.
fn render_activity(ui: &mut egui::Ui, busy: bool, background: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(20., 20.), egui::Sense::hover());
    if busy && !background {
        ui.put(rect, egui::Spinner::new());
    }
}

fn order_actions(
    tree: &Node,
    drafts: &std::collections::BTreeMap<String, Value>,
    actions: &mut Vec<(bool, Action)>,
) {
    fn commit(
        n: &Node,
        drafts: &std::collections::BTreeMap<String, Value>,
        actions: &mut Vec<(bool, Action)>,
    ) {
        if n.kind == "text_input"
            && let Some(value) = drafts.get(&n.id)
            && value.as_str().unwrap_or("") != n.value.as_str().unwrap_or("")
            && let Some(action) = changed(n, value.clone())
            && !actions
                .iter()
                .any(|(_, a)| a.name == action.name && a.args == action.args)
        {
            actions.push((false, action));
        }
        for child in &n.children {
            commit(child, drafts, actions);
        }
    }
    if actions.iter().any(|(command, _)| *command) {
        commit(tree, drafts, actions);
    }
    actions.sort_by_key(|(command, _)| *command);
}
fn render(
    ui: &mut egui::Ui,
    n: &Node,
    drafts: &mut std::collections::BTreeMap<String, Value>,
    actions: &mut Vec<(bool, Action)>,
) {
    ui.push_id(&n.id, |ui| match n.kind.as_str() {
        "workspace" if n.children.len() == 3 => {
            let height = ui.available_height().max(240.);
            let width = ui.available_width();
            if width >= 760. {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2((width * 0.32).clamp(250., 360.), height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("features-scroll")
                                .max_height(height)
                                .show(ui, |ui| render(ui, &n.children[0], drafts, actions));
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| {
                        let footer_height =
                            n.children[2].value.as_f64().unwrap_or(165.).clamp(0., 250.) as f32;
                        let body_height = (height - footer_height).max(100.);
                        egui::ScrollArea::vertical()
                            .id_salt("results-scroll")
                            .auto_shrink([false, false])
                            .max_height(body_height)
                            .min_scrolled_height(body_height)
                            .show(ui, |ui| render(ui, &n.children[1], drafts, actions));
                        ui.separator();
                        render(ui, &n.children[2], drafts, actions);
                    });
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("compact-workspace")
                    .max_height(height)
                    .show(ui, |ui| {
                        for child in &n.children {
                            render(ui, child, drafts, actions);
                        }
                    });
            }
        }
        "card" => {
            egui::Frame::group(ui.style())
                .inner_margin(12.)
                .show(ui, |ui| {
                    ui.set_min_width((ui.available_width() - 24.).max(0.));
                    for child in &n.children {
                        render(ui, child, drafts, actions);
                    }
                });
            ui.add_space(8.);
        }
        "details" => {
            egui::CollapsingHeader::new(&n.text).show(ui, |ui| {
                for child in &n.children {
                    render(ui, child, drafts, actions);
                }
            });
        }
        "column" | "list" => {
            ui.vertical(|ui| {
                for c in &n.children {
                    render(ui, c, drafts, actions);
                }
            });
        }
        "input_actions" => {
            ui.horizontal(|ui| {
                if let Some(input) = n.children.first() {
                    let width = (ui.available_width() - 92.).max(40.);
                    ui.scope(|ui| {
                        ui.set_width(width);
                        render(ui, input, drafts, actions);
                    });
                }
                for child in n.children.iter().skip(1) {
                    render(ui, child, drafts, actions);
                }
            });
        }
        "icon_button" => {
            let icon = n.value["icon"].as_str().unwrap_or("");
            let named = n.value["label"].as_bool().unwrap_or(false);
            let text = if named {
                format!("     {}", n.text)
            } else {
                String::new()
            };
            let response = ui.add_enabled(
                n.action.is_some(),
                egui::Button::new(text).min_size(egui::vec2(32., 30.)),
            );
            let rect = egui::Rect::from_min_size(
                response.rect.min + egui::vec2(4., 4.),
                egui::vec2(24., 22.),
            );
            let color = ui.visuals().text_color();
            match icon {
                "close" => {
                    let r = rect.shrink(5.);
                    let stroke = egui::Stroke::new(2., color);
                    ui.painter()
                        .line_segment([r.left_top(), r.right_bottom()], stroke);
                    ui.painter()
                        .line_segment([r.right_top(), r.left_bottom()], stroke);
                }
                "check" => {
                    let r = rect.shrink(3.);
                    ui.painter().add(egui::Shape::line(
                        vec![
                            r.left_center(),
                            egui::pos2(r.center().x - 1., r.bottom() - 2.),
                            r.right_top(),
                        ],
                        egui::Stroke::new(2., color),
                    ));
                }
                _ => crate::icons::draw(
                    ui,
                    rect,
                    match icon {
                        "folder" => crate::icons::Icon::Folder,
                        "lab" => crate::icons::Icon::Flask,
                        _ => crate::icons::Icon::Layers,
                    },
                    color,
                ),
            }
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique(("plugin-widget", &n.id)),
                    (response.id, response.rect),
                )
            });
            if response.clicked() {
                emit(actions, n.action.clone(), true);
            }
            response.on_hover_text(&n.text);
        }
        "image" => {
            use std::hash::{Hash, Hasher};
            let bytes = n.value["bytes"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .map(|v| v.as_u64().and_then(|v| u8::try_from(v).ok()))
                        .collect::<Option<Vec<_>>>()
                })
                .filter(|a| a.len() <= 49_152);
            let mut texture = None;
            if let Some(bytes) = bytes {
                let mut hash = std::hash::DefaultHasher::new();
                bytes.hash(&mut hash);
                let key = egui::Id::unique(("plugin-artwork", hash.finish()));
                texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(key));
                if texture.is_none() {
                    let dimensions = image::ImageReader::new(std::io::Cursor::new(&bytes))
                        .with_guessed_format()
                        .ok()
                        .and_then(|r| r.into_dimensions().ok());
                    if dimensions.is_some_and(|(w, h)| w > 0 && h > 0 && w <= 512 && h <= 512)
                        && let Ok(image) = image::load_from_memory(&bytes)
                    {
                        let image = image.to_rgba8();
                        let color = egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize],
                            image.as_raw(),
                        );
                        let loaded = ui.ctx().load_texture(
                            format!("plugin-art-{}", hash.finish()),
                            color,
                            Default::default(),
                        );
                        ui.ctx().data_mut(|d| d.insert_temp(key, loaded.clone()));
                        texture = Some(loaded);
                    }
                }
            }
            if let Some(texture) = texture {
                ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(80., 80.)));
            } else {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(80., 80.), egui::Sense::hover());
                crate::icons::draw(
                    ui,
                    rect,
                    crate::icons::Icon::Layers,
                    ui.visuals().text_color(),
                );
            }
        }
        "row" => {
            ui.horizontal_wrapped(|ui| {
                for c in &n.children {
                    render(ui, c, drafts, actions);
                }
            });
        }
        "grid" => {
            egui::Grid::new(&n.id).show(ui, |ui| {
                for c in &n.children {
                    render(ui, c, drafts, actions);
                    ui.end_row();
                }
            });
        }
        "heading" => {
            ui.heading(&n.text);
        }
        "copy_text" => {
            if ui.button(&n.text).clicked()
                && let Some(text) = n.value.as_str()
                && text.len() <= 128_000
            {
                ui.ctx().copy_text(text.to_owned());
            }
        }
        "ownership_toggle" => {
            let color = match n.value["status"].as_str() {
                Some("have") => egui::Color32::GREEN,
                Some("maybe") => egui::Color32::YELLOW,
                _ => egui::Color32::RED,
            };
            let draft = drafts
                .entry(n.id.clone())
                .or_insert_with(|| n.value["selected"].clone());
            let mut selected = draft.as_bool().unwrap_or(false);
            if ui
                .add_enabled(
                    n.action.is_some(),
                    egui::Checkbox::new(&mut selected, egui::RichText::new(&n.text).color(color)),
                )
                .changed()
            {
                *draft = json!(selected);
                emit(actions, changed(n, json!(selected)), false);
            }
        }
        "label" => {
            ui.label(&n.text);
        }
        "separator" => {
            ui.separator();
        }
        "spacer" => ui.add_space(n.value.as_f64().unwrap_or(8.).clamp(0., 200.) as f32),
        "button" => {
            let r = ui.add_enabled(
                n.action.is_some(),
                egui::Button::new(&n.text).selected(n.value.as_bool().unwrap_or(false)),
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(("plugin-widget", &n.id)), (r.id, r.rect))
            });
            if r.clicked() {
                emit(actions, n.action.clone(), true);
            }
        }
        "toggle" => {
            let value = drafts
                .entry(n.id.clone())
                .or_insert_with(|| n.value.clone());
            let mut v = value.as_bool().unwrap_or(false);
            if ui.checkbox(&mut v, &n.text).changed() {
                *value = json!(v);
                emit(actions, changed(n, json!(v)), false);
            }
        }
        "slider" => {
            let value = drafts
                .entry(n.id.clone())
                .or_insert_with(|| n.value.clone());
            let mut v = value.as_f64().unwrap_or(n.min).clamp(n.min, n.max);
            let r = ui.add(egui::Slider::new(&mut v, n.min..=n.max).text(&n.text));
            if r.changed() {
                *value = json!(v);
            }
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                emit(actions, changed(n, json!(v)), false);
            }
        }
        "text_input" => {
            let value = drafts
                .entry(n.id.clone())
                .or_insert_with(|| n.value.clone());
            let mut v = value.as_str().unwrap_or("").to_owned();
            let r = ui.add(
                egui::TextEdit::singleline(&mut v)
                    .desired_width(ui.available_width().min(520.))
                    .char_limit(16384),
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique(("plugin-widget", &n.id)), (r.id, r.rect))
            });
            if r.changed() {
                *value = json!(v);
            }
            if r.lost_focus() && v != n.value.as_str().unwrap_or("") {
                emit(actions, changed(n, json!(v)), false);
            }
        }
        "select" => {
            let value = drafts
                .entry(n.id.clone())
                .or_insert_with(|| n.value.clone());
            let mut selected = value.as_str().unwrap_or("").to_owned();
            egui::ComboBox::from_id_salt(&n.id)
                .selected_text(&selected)
                .show_ui(ui, |ui| {
                    for option in &n.options {
                        if ui
                            .selectable_value(&mut selected, option.clone(), option)
                            .changed()
                        {
                            *value = json!(selected);
                            emit(actions, changed(n, json!(selected)), false);
                        }
                    }
                });
        }
        "progress" => {
            ui.add(
                egui::ProgressBar::new(n.value.as_f64().unwrap_or(0.).clamp(0., 1.) as f32)
                    .text(&n.text)
                    .animate(n.value.is_null()),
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
                            emit(actions, changed(n, json!(i)), false);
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
    #[test]
    fn ownership_toggle_keeps_row_index_in_the_host_action_envelope() {
        let node:Node=serde_json::from_value(json!({"kind":"ownership_toggle","id":"song-7","text":"Have it","value":{"selected":false,"status":"have"},"action":{"name":"select_track","args":{"index":7}}})).unwrap();
        let action = changed(&node, json!(true)).unwrap();
        assert_eq!(action.args["args"]["index"], 7);
        assert_eq!(action.args["value"], true);
    }
    #[test]
    fn name_snapshot_is_only_exposed_with_the_read_only_library_grant() {
        let manager = Manager {
            context: json!({"library_names":{"schema":1,"revision":"one","path":"names.json"}}),
            ..Default::default()
        };
        let manifest:Manifest=serde_json::from_value(json!({"id":"amp-fixture","name":"Test","version":"1","publisher":{"name":"Test","key":null},"host_api":{"min":2,"max":2},"kind":"optional","entry":{"title":"Test","icon":"tools","order":1},"capabilities":["library.read"],"runtime":{"type":"process","exec":"bin/app","args":[]},"state_schema":1})).unwrap();
        let mut installed = Installed {
            manifest,
            grants: vec![],
            trusted: true,
            digest: String::new(),
            files: Default::default(),
        };
        assert_eq!(manager.context_for(&installed), json!({}));
        installed.grants.push(Capability::LibraryRead);
        assert_eq!(
            manager.context_for(&installed)["library_names"]["revision"],
            "one"
        );
        assert!(!installed.grants.contains(&Capability::LibraryAddReference));
    }
    #[test]
    fn installed_and_published_package_share_one_filtered_catalog_row() {
        let mut manager = Manager::default();
        manager.online.push(catalog::Entry {
            size: 0,
            release_notes: String::new(),
            id: "amp-downloader".into(),
            name: "AMP Downloader".into(),
            version: "0.1.1".into(),
            platform: "windows-x86_64".into(),
            host_api: 2,
            url: String::new(),
            sha256: "a".repeat(64),
        });
        let manifest:Manifest=serde_json::from_value(json!({"id":"amp-downloader","name":"AMP Downloader","version":"0.1.0","publisher":{"name":"Test","key":null},"host_api":{"min":2,"max":2},"kind":"optional","entry":{"title":"Downloader","icon":"tools","order":70},"capabilities":[],"runtime":{"type":"process","exec":"bin/app.exe","args":[]},"state_schema":1})).unwrap();
        manager.installed.push(Installed {
            manifest,
            grants: Vec::new(),
            trusted: true,
            digest: "b".repeat(64),
            files: Default::default(),
        });
        assert_eq!(manager.package_rows().len(), 1);
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            assert_eq!(manager.counts(), [1, 1, 1, 0, 1, 0]);
        }
        assert!(Manager::package_visible(
            "AMP Downloader",
            true,
            true,
            "Updates",
            "downloader"
        ));
        assert!(!Manager::package_visible(
            "AMP Downloader",
            true,
            true,
            "Available",
            ""
        ));
        manager.installed[0].manifest.version = "0.2.0".into();
        assert_eq!(
            manager.counts(),
            [1, 1, 0, 0, 1, 0],
            "never offer an older published package as an update"
        );
    }
    #[test]
    fn progress_refresh_does_not_shift_or_disable_controls() {
        let ctx = egui::Context::default();
        let mut positions = Vec::new();
        for (busy, background) in [(false, false), (true, true), (false, false), (true, false)] {
            let mut rect = egui::Rect::NOTHING;
            let mut enabled = false;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_activity(ui, busy, background);
                ui.add_enabled_ui(!busy || background, |ui| {
                    let response = ui.button("Start download");
                    rect = response.rect;
                    enabled = ui.is_enabled();
                });
            });
            output.textures_delta.clear();
            assert_eq!(enabled, !busy || background);
            positions.push(rect);
        }
        assert!(
            positions.windows(2).all(|r| r[0] == r[1]),
            "busy replies moved controls: {positions:?}"
        );
    }

    #[test]
    #[ignore = "Disposable Windows install using generated audio"]
    fn installed_downloader_buttons() {
        let package_path = std::path::PathBuf::from(std::env::var_os("AMP_QA_PACKAGE").unwrap());
        let audio = std::path::PathBuf::from(std::env::var_os("AMP_LAB_LOADED_MP3").unwrap());
        let original = std::fs::read(&audio).unwrap();
        let mut offer = package::inspect(&package_path).unwrap();
        assert_eq!(offer.manifest.id, "amp-downloader");
        assert_eq!(offer.manifest.version, "0.1.6");
        offer.trusted = true;
        offer.grants = offer.manifest.capabilities.clone();
        let records = package::install(&offer, &[]).unwrap();
        let installed = records.iter().find(|p|p.manifest.id == "amp-downloader").unwrap();
        assert!(package::directory(installed).unwrap().starts_with(std::env::temp_dir()));
        package::verified(installed).unwrap();
        let process = Process::spawn(installed, egui::Context::default()).unwrap();
        let mut id = 0;
        let mut send = |message| {
            id+=1;
            process.send.send(Request{ request_id:id, deadline_ms:5000,host_api:amp_plugin::HOST_API,message }).unwrap();
            process.receive.recv_timeout(Duration::from_secs(7)).unwrap().unwrap()
        };
        let initial = json!({"view":"history","completed_file":audio,"history":[audio],"completed_checks":[audio]});
        let reply = send(HostMessage::Render {state:initial, viewport:Viewport{w:1000.,h:600.},grants:installed.grants.clone(),context:json!({})});
        assert!(reply.calls.is_empty());
        for (width,height) in [(800.,500.),(1100.,570.),(1720.,860.)] {
            for (view,prefix) in [("downloader","result"),("history","history")] {
                let mut state=reply.state.clone();
                state["view"]=json!(view);
                let response=send(HostMessage::Render{state,viewport:Viewport{w:width,h:height},grants:installed.grants.clone(),context:json!({})});
                let ctx=egui::Context::default();
                let tree=&response.tree;
                let mut drafts=Default::default();
                let mut draw=|events| {
                    let mut actions=vec![];
                    let mut frame=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width,height))),events,..Default::default()},|ui|render(ui,tree,&mut drafts,&mut actions));
                    frame.textures_delta.clear();
                    actions
                };
                assert!(draw(vec![]).is_empty());
                assert!(draw(vec![]).is_empty());
                for (suffix,name) in [("preview","preview_file"),("stop","stop_preview"),("player","send_player"),("library","send_library"),("lab","send_lab")] {
                    let key=format!("{prefix}-{suffix}");
                    let rect=ctx.data(|d|d.get_temp::<(egui::Id,egui::Rect)>(egui::Id::unique(("plugin-widget",&key)))).unwrap_or_else(||panic!("missing {key}")).1;
                    println!("{width} {height} {key} {rect:?}");
                    assert!(rect.bottom()<=height && rect.right()<=width,"clipped {key}");
                    if view!="history" { continue; }
                    let pos=rect.center();
                    let mut actions=vec![];
                    for pressed in [true,false] {
                        actions.extend(draw(vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE}]));
                    }
                    assert_eq!(actions.len(),1,"{key} click");
                    let action=actions.pop().unwrap().1;
                    assert_eq!(action.name,name);
                    let output=send(HostMessage::Action{action,state:response.state.clone(),context:json!({})});
                    assert_eq!(output.calls.len(),1,"{key} reply");
                    let call=serde_json::to_value(&output.calls[0]).unwrap();
                    match suffix {
                        "stop"=>assert_eq!(call["method"],"preview_stop"),
                        "library"=>assert_eq!(call["paths"][0],json!(audio)),
                        _=>assert_eq!(call["path"],json!(audio)),
                    }
                }
            }
        }
        assert_eq!(std::fs::read(audio).unwrap(),original);
    }

    #[test]
    fn workspace_keeps_handoff_visible_beside_a_long_playlist() {
        let ctx = egui::Context::default();
        let tracks: Vec<_> = (0..50).map(|i| json!({"kind":"label","id":format!("track-{i}"),"text":format!("A long song title {i}")})).collect();
        let tree: Node = serde_json::from_value(json!({"kind":"workspace","id":"workspace","children":[{"kind":"card","id":"feature","children":[{"kind":"text_input","id":"url","value":"a saved draft"}]},{"kind":"column","id":"results","children":tracks},{"kind":"card","id":"footer","children":[{"kind":"button","id":"handoff","text":"Send to Library","action":{"name":"send_library"}}]}]})).unwrap();
        amp_plugin::validate_tree(&tree).unwrap();
        for width in [900., 1280.] {
            let mut drafts = Default::default();
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 650.),
                    )),
                    ..Default::default()
                },
                |ui| render(ui, &tree, &mut drafts, &mut actions),
            );
            output.textures_delta.clear();
            let rect = ctx
                .data(|d| {
                    d.get_temp::<(egui::Id, egui::Rect)>(egui::Id::unique((
                        "plugin-widget",
                        "handoff",
                    )))
                })
                .unwrap()
                .1;
            assert!(
                rect.bottom() <= 650. && rect.right() <= width,
                "handoff clipped at {width}: {rect:?}"
            );
            assert!(actions.is_empty(), "rendering must not trigger a handoff");
            let mut short = tree.clone();
            short.children[1].children.clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 650.),
                    )),
                    ..Default::default()
                },
                |ui| render(ui, &short, &mut drafts, &mut actions),
            );
            output.textures_delta.clear();
            let short_rect = ctx
                .data(|d| {
                    d.get_temp::<(egui::Id, egui::Rect)>(egui::Id::unique((
                        "plugin-widget",
                        "handoff",
                    )))
                })
                .unwrap()
                .1;
            assert!(
                (rect.top() - short_rect.top()).abs() < 1.,
                "handoff moved when results became short at {width}: {rect:?} -> {short_rect:?}"
            );
        }
    }
    #[test]
    fn typed_text_survives_redraw_and_is_committed_before_a_button() {
        let ctx = egui::Context::default();
        let tree:Node=serde_json::from_value(json!({"kind":"column","id":"root","children":[{"kind":"text_input","id":"query","value":"","action":{"name":"query_changed","args":{}}},{"kind":"button","id":"submit","text":"Submit","action":{"name":"submit","args":{}}}]})).unwrap();
        let mut drafts = std::collections::BTreeMap::new();
        let mut frame = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(640., 480.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| render(ui, &tree, &mut drafts, &mut actions),
            );
            output.textures_delta.clear();
            order_actions(&tree, &drafts, &mut actions);
            actions
        };
        frame(Vec::new());
        let (input_id, _) = ctx
            .data(|d| {
                d.get_temp::<(egui::Id, egui::Rect)>(egui::Id::unique(("plugin-widget", "query")))
            })
            .unwrap();
        ctx.memory_mut(|m| m.request_focus(input_id));
        assert!(frame(vec![egui::Event::Text("a real query".into())]).is_empty());
        assert!(frame(Vec::new()).is_empty());
        let (_, button) = ctx
            .data(|d| {
                d.get_temp::<(egui::Id, egui::Rect)>(egui::Id::unique(("plugin-widget", "submit")))
            })
            .unwrap();
        let at = button.center();
        let actions = frame(vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ]);
        assert_eq!(drafts["query"], "a real query");
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].1.name, "query_changed");
        assert_eq!(actions[0].1.args["value"], "a real query");
        assert_eq!(actions[1].1.name, "submit");
    }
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
    fn hiding_navigation_retains_process_and_its_reply_until_explicit_close() {
        let mut manager = Manager {
            active: Some("fixture".into()),
            view_open: true,
            process: Some(process("valid")),
            ..Default::default()
        };
        let owner = manager.process.as_ref().unwrap().child.clone();
        manager.hide();
        assert!(!manager.active());
        assert!(!manager.is_active("fixture"));
        let retained = manager.process.as_ref().unwrap();
        retained.send.send(request(2000)).unwrap();
        let reply = retained
            .receive
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
        assert_eq!(reply.state["retained"], true);
        manager.close();
        assert!(manager.process.is_none());
        assert!(owner.lock().unwrap().wait().unwrap().code() != Some(0));
    }
    #[test]
    fn module_invalidation_pushes_repaint_without_a_command_or_reply() {
        let ctx = egui::Context::default();
        let (send, repaints) = mpsc::channel();
        ctx.set_request_repaint_callback(move |_| {
            let _ = send.send(());
        });
        let mut command = Command::new(fixture().join(if cfg!(windows) {
            "fixture.exe"
        } else {
            "fixture"
        }));
        command.arg("notify");
        let process = Process::spawn_command(command, Vec::new(), ctx.clone()).unwrap();
        process.send.send(request(2000)).unwrap();
        assert!(
            process
                .receive
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .is_ok()
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !process
            .invalidated
            .load(std::sync::atomic::Ordering::Acquire)
        {
            let mut output = ctx.run_ui(Default::default(), |_| {});
            output.textures_delta.clear();
            if process
                .invalidated
                .load(std::sync::atomic::Ordering::Acquire)
            {
                break;
            }
            repaints
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .unwrap();
        }
        assert!(
            process.receive.try_recv().is_err(),
            "a notification cannot masquerade as an action reply"
        );
    }
    #[test]
    fn url_actions_fit_beside_the_input_in_a_narrow_feature_card() {
        let ctx = egui::Context::default();
        let tree:Node=serde_json::from_value(json!({"kind":"card","id":"feature","children":[{"kind":"input_actions","id":"entry","children":[{"kind":"text_input","id":"url","value":"https://example.invalid/a-long-title"},{"kind":"icon_button","id":"clear","text":"Clear URL","value":{"icon":"close"},"action":{"name":"clear"}},{"kind":"icon_button","id":"confirm","text":"Inspect URL","value":{"icon":"check"},"action":{"name":"inspect"}}]}]})).unwrap();
        let mut drafts = Default::default();
        let mut actions = Vec::new();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300., 300.),
                )),
                ..Default::default()
            },
            |ui| render(ui, &tree, &mut drafts, &mut actions),
        );
        output.textures_delta.clear();
        let rect = |id: &str| {
            ctx.data(|d| {
                d.get_temp::<(egui::Id, egui::Rect)>(egui::Id::unique(("plugin-widget", id)))
            })
            .unwrap()
            .1
        };
        assert!(rect("url").right() <= rect("clear").left());
        assert!(rect("clear").right() <= rect("confirm").left());
        assert!(
            rect("confirm").right() <= 300.,
            "confirm must not overflow the feature card"
        );
        assert!(rect("clear").width() <= 34. && rect("confirm").width() <= 34.);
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
        for mode in [
            "die",
            "malformed",
            "oversized",
            "timeout",
            "unauthorized",
            "notify-calls",
        ] {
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
