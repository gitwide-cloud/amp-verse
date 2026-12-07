use super::*;
impl Manager {
    pub(super) fn start_plugin_update(&mut self, id: &str, ctx: &egui::Context) {
        if self.update_job.is_some() || self.pending.is_some() {
            return;
        }
        let Some(installed) = self.installed.iter().find(|p| p.manifest.id == id).cloned() else {
            return;
        };
        let Some(update) = self.updates.get(id).cloned() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.update_job = Some(rx);
        self.update_progress = Some(0.);
        self.update_failed = false;
        self.status = format!("Downloading {}…", installed.manifest.name);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = 0;
            let result = updates::download(&update, &installed, |done, total| {
                if done / 1048576 > last || done == total {
                    last = done / 1048576;
                    let _ = tx.send(Ok(UpdateEvent::Progress(done, total)));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(
                result.map(|pending| UpdateEvent::Downloaded(Box::new((pending, installed)))),
            );
            ctx.request_repaint();
        });
    }
    pub fn queue_all_updates(&mut self, ctx: &egui::Context) {
        self.queued_updates.extend(self.updates.keys().cloned());
        self.update_failed = false;
        ctx.request_repaint();
    }
    pub fn updates_working(&self) -> bool {
        self.update_job.is_some() || self.download_job.is_some() || !self.queued_updates.is_empty()
    }
    pub fn updates_attention(&self) -> bool {
        self.update_failed || self.pending.is_some()
    }
    pub(super) fn poll_catalog(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.catalog_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.catalog_job = None;
                    match result {
                        Ok(entries) => {
                            self.updates.clear();
                            for entry in &entries {
                                if let Some(installed) =
                                    self.installed.iter().find(|p| p.manifest.id == entry.id)
                                    && amp_updater::release::version(&entry.version).ok()
                                        > amp_updater::release::version(&installed.manifest.version)
                                            .ok()
                                {
                                    match updates::Update::from_catalog(entry) {
                                        Ok(update) => {
                                            self.updates.insert(entry.id.clone(), update);
                                        }
                                        Err(error) => self.status = error,
                                    }
                                }
                            }
                            self.online = entries;
                        }
                        Err(error) => self.status = error,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.catalog_job = None;
                    self.status = "Add-on catalog check stopped".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.download_job {
            match rx.try_recv() {
                Ok(result) => {
                    self.download_job = None;
                    match result {
                        Ok(pending) => {
                            self.pending = Some(pending);
                            self.pending_owner = None;
                            self.status =
                                "Download verified. Review the add-on before installing.".into();
                        }
                        Err(error) => self.status = error,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.download_job = None;
                    self.status = "Add-on download stopped".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.catalog_job.is_some() || self.download_job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    pub(super) fn online_ui(&mut self, ui: &mut egui::Ui, filter: &str, search: &str) -> usize {
        if (!self.catalog_checked || ui.button("Check available plug-ins").clicked())
            && self.catalog_job.is_none()
        {
            self.catalog_checked = true;
            let (tx, rx) = mpsc::channel();
            self.catalog_job = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(catalog::fetch());
                ctx.request_repaint();
            });
        }
        let mut visible = 0;
        let mut download = None;
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            for entry in &self.online {
                if self.installed.iter().any(|p| p.manifest.id == entry.id)
                    || !Self::package_visible(&entry.name, false, false, filter, search)
                {
                    continue;
                }
                visible += 1;
                ui.group(|ui| {
                    ui.strong(format!("{} · {}", entry.name, entry.version));
                    ui.colored_label(egui::Color32::YELLOW, "Available");
                    if ui
                        .add_enabled(
                            self.download_job.is_none()
                                && self.update_job.is_none()
                                && self.pending.is_none(),
                            egui::Button::new("Download & review"),
                        )
                        .clicked()
                    {
                        download = Some(entry.clone());
                    }
                });
            }
        }
        if let Some(entry) = download {
            let (tx, rx) = mpsc::channel();
            self.download_job = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(catalog::download(&entry));
                ctx.request_repaint();
            });
        }
        if self.download_job.is_some() {
            ui.spinner();
            ui.label("Downloading and verifying plug-in…");
        }
        visible
    }
    pub(super) fn package_rows(&self) -> Vec<(&str, &str, bool, bool)> {
        let mut rows = Vec::new();
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            for entry in &self.online {
                let installed = self.installed.iter().find(|p| p.manifest.id == entry.id);
                let update = installed.is_some_and(|p| {
                    amp_updater::release::version(&p.manifest.version)
                        .ok()
                        .zip(amp_updater::release::version(&entry.version).ok())
                        .is_some_and(|(local, available)| local < available)
                });
                rows.push((
                    entry.id.as_str(),
                    entry.name.as_str(),
                    installed.is_some(),
                    update,
                ));
            }
        }
        for p in &self.installed {
            if !rows.iter().any(|row| row.0 == p.manifest.id) {
                rows.push((&p.manifest.id, &p.manifest.name, true, false));
            }
        }
        rows
    }
    pub fn counts(&self) -> [usize; 6] {
        let mut counts = [0; 6];
        for (_, _, installed, update) in self.package_rows() {
            for (index, matches) in [true, installed, update, !installed, true, !installed]
                .into_iter()
                .enumerate()
            {
                if matches {
                    counts[index] += 1;
                }
            }
        }
        counts
    }
    pub(super) fn package_visible(
        name: &str,
        installed: bool,
        update: bool,
        filter: &str,
        search: &str,
    ) -> bool {
        name.to_lowercase().contains(search)
            && match filter {
                "Installed" => installed,
                "Updates" => update,
                "New" | "Available" => !installed,
                _ => true,
            }
    }
}
