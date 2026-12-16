use super::*;

impl Dashboard {
    pub fn receiver_tick(&mut self, root: &std::path::Path, ctx: &egui::Context) {
        if !self.receiver_attempted {
            self.receiver_attempted = true;
            if self.receiver_preferences.as_ref().is_ok_and(|p| p.enabled) {
                self.start_receiver(root, ctx);
            }
        }
        if let Some(events) = &self.receiver_events {
            while let Ok(status) = events.try_recv() {
                self.receiver_status = status;
            }
        }
        if let Some(child) = &mut self.receiver {
            match child.try_wait() {
                Ok(Some(code)) => {
                    self.receiver = None;
                    self.receiver_status = format!(
                        "Receiver stopped ({code}). Check cast-host/server.log, then retry."
                    );
                }
                Err(error) => self.receiver_status = format!("Cannot check receiver: {error}"),
                Ok(None) => {}
            }
        }
    }
    fn start_receiver(&mut self, root: &std::path::Path, ctx: &egui::Context) {
        let Ok(preferences) = &self.receiver_preferences else {
            return;
        };
        self.receiver_events = None;
        let result =
            Self::host_command(root, false, &preferences.password).and_then(|mut command| {
                command.stdout(std::process::Stdio::piped());
                crate::receiver_process::spawn(&mut command).map_err(failure)
            });
        match result {
            Ok(mut child) => {
                let stdout = child.stdout.take().expect("Receiver stdout was piped");
                let (tx, rx) = mpsc::channel();
                self.receiver_events = Some(rx);
                let repaint = ctx.clone();
                std::thread::spawn(move || {
                    use std::io::BufRead;
                    for line in std::io::BufReader::new(stdout).lines() {
                        match line {
                            Ok(line)
                                if line.starts_with("AMP Cast ")
                                    && line.contains(" listening on http://") =>
                            {
                                let _ = tx
                                    .send("Receiver listening · this computer · port 8787".into());
                                repaint.request_repaint();
                            }
                            Err(error) => {
                                let _ = tx.send(format!("Receiver status unavailable: {error}"));
                                break;
                            }
                            _ => {}
                        }
                    }
                });
                self.receiver = Some(child);
                self.receiver_status = "Receiver starting · this computer · port 8787".into();
            }
            Err(error) => self.receiver_status = error,
        }
    }
    pub fn receiver_controls(&mut self, ui: &mut egui::Ui, root: &std::path::Path) {
        ui.heading("Receive audio on this computer");
        ui.label(format!(
            "Receiver name: {}",
            std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_else(|_| "This computer".into())
        ));
        ui.weak("Send a phone or another AMP Verse device’s live Player or DJ mix to this computer’s speakers. Keep AMP Verse open.");
        let Ok(preferences) = &mut self.receiver_preferences else {
            ui.label(self.receiver_preferences.as_ref().err().unwrap());
            return;
        };
        let mut enabled = preferences.enabled;
        let mut start = false;
        if ui
            .checkbox(&mut enabled, "Receive casts on this computer")
            .changed()
        {
            let old = preferences.enabled;
            preferences.enabled = enabled;
            if let Err(error) = crate::receiver_settings::save(preferences) {
                preferences.enabled = old;
                self.receiver_status = error;
            } else if enabled {
                start = true;
            } else {
                self.receiver_events = None;
                if let Some(mut child) = self.receiver.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                self.receiver_status = "Receiver off".into();
            }
        }
        ui.label(&self.receiver_status);
        ui.label("Receiver password (optional)");
        ui.add(egui::TextEdit::singleline(&mut preferences.password).password(true));
        if ui.button("Save receiver password").clicked() {
            self.receiver_status = match crate::receiver_settings::save(preferences) {
                Ok(()) => "Password saved. Turn the receiver off and on to apply it.".into(),
                Err(error) => error,
            };
        }
        if self.receiver.is_some() {
            ui.label(
                "On your phone, open Cast this phone, then AMP Verse receivers and Find receivers.",
            );
            ui.weak("If missing, allow AMP Cast on the Windows private network. Connecting alone does not start audio.");
        } else if enabled && ui.button("Retry receiver").clicked() {
            start = true;
        }
        if start {
            self.receiver_attempted = true;
            self.start_receiver(root, ui.ctx());
        }
    }
}
