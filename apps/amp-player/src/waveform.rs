//! Track-relative peak envelopes, decoded away from the audio callback and UI.
use eframe::egui::{self, Color32, Stroke};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
type Peaks = Arc<[[f32; 5]]>;
const BIN: usize = 160; // 20 ms, independent of device sample rate.
mod timing;
#[derive(Default)]
pub struct Lane {
    /// Read-only proposal overlay. Never changes the active preparation or audio.
    pub comparison_grid: Option<Arc<amp_core::beat_worker_protocol::Preview>>,
    /// Explicit editor-only view. Does not replace the saved event timeline.
    pub constant_grid_preview: bool,
    pub height: Option<f32>,
    pub loop_region: Option<(f64, f64)>,
    pub frequency_colors: bool,
    pub overview: bool,
    pub overlay: bool,
    pub ignore_seek: bool,
    pub tint: Option<Color32>,
    pub hide_caption: bool,
    pub seek: Option<f64>,
    pub scrub: Option<f64>,
    pub drag: Option<f64>,
    path: Option<(PathBuf, PathBuf)>,
    retry_after: Option<std::time::Instant>,
    cancel: Option<Arc<AtomicBool>>,
    rx: Option<mpsc::Receiver<Result<Peaks, String>>>,
    peaks: Arc<[[f32; 5]]>,
    error: Option<String>,
    timing: timing::Cache,
}
/// Wheel down advances, wheel up rewinds. Shift gives fine adjustment.
pub(super) fn wheel_seek(ui: &egui::Ui, response: &egui::Response) -> Option<f64> {
    if !response.hovered() {
        return None;
    }
    ui.input_mut(|input| {
        let mut delta = 0.;
        input.raw.events.retain(|event| {
            if let egui::Event::MouseWheel {
                unit, delta: wheel, ..
            } = event
            {
                let scale = match unit {
                    egui::MouseWheelUnit::Point => 1.,
                    egui::MouseWheelUnit::Line => 20.,
                    egui::MouseWheelUnit::Page => 200.,
                };
                delta += (wheel.y + wheel.x) * scale;
                false
            } else {
                true
            }
        });
        if delta.abs() < 0.01 {
            return None;
        }
        input.smooth_scroll_delta = egui::Vec2::ZERO;
        Some(
            f64::from(-delta.clamp(-120., 120.)) * if input.modifiers.shift { 0.005 } else { 0.05 },
        )
    })
}
/// Drag the waveform as a record: moving it right moves the audio backwards.
pub(super) fn pointer_drag(ui: &egui::Ui, response: &egui::Response, span: f64) -> Option<f64> {
    if !response.dragged_by(egui::PointerButton::Primary) || !span.is_finite() || span <= 0. {
        return None;
    }
    Some(
        -f64::from(ui.input(|i| i.pointer.delta().x)) / f64::from(response.rect.width().max(1.))
            * span,
    )
}
#[derive(Default)]
struct CacheEntry {
    peaks: Option<std::sync::Weak<[[f32; 5]]>>,
    building: bool,
}
fn shared_decode(path: &Path, cancel: &AtomicBool) -> Result<Arc<[[f32; 5]]>, String> {
    use std::sync::{Condvar, Mutex, OnceLock};
    type Entry = Arc<(Mutex<CacheEntry>, Condvar)>;
    static CACHE: OnceLock<Mutex<std::collections::HashMap<PathBuf, Entry>>> = OnceLock::new();
    let entry = CACHE
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "Waveform cache unavailable")?
        .entry(path.to_path_buf())
        .or_insert_with(|| Arc::new((Mutex::new(CacheEntry::default()), Condvar::new())))
        .clone();
    let mut state = entry.0.lock().map_err(|_| "Waveform cache unavailable")?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Waveform replaced".into());
        }
        if let Some(peaks) = state.peaks.as_ref().and_then(std::sync::Weak::upgrade) {
            return Ok(peaks);
        }
        if !state.building {
            state.building = true;
            break;
        }
        state = entry
            .1
            .wait_timeout(state, std::time::Duration::from_millis(100))
            .map_err(|_| "Waveform cache unavailable")?
            .0;
    }
    drop(state);
    let result = decode(path, cancel).map(Arc::<[[f32; 5]]>::from);
    let mut state = entry.0.lock().map_err(|_| "Waveform cache unavailable")?;
    state.building = false;
    if let Ok(peaks) = &result {
        state.peaks = Some(Arc::downgrade(peaks));
    }
    entry.1.notify_all();
    result
}
fn decode(path: &Path, cancel: &AtomicBool) -> Result<Vec<[f32; 5]>, String> {
    let mut child = amp_core::command("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vn", "-ac", "1", "-ar", "8000", "-t", "21600", "-f", "f32le", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = (|| {
        let mut stdout = child.stdout.take().ok_or("No waveform decoder output")?;
        let mut peaks = Vec::new();
        let (mut low, mut mid) = (0f32, 0f32);
        let mut bytes = [0u8; BIN * 4];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Waveform replaced".into());
            }
            let mut n = 0;
            while n < bytes.len() {
                let read = stdout.read(&mut bytes[n..]).map_err(|e| e.to_string())?;
                if read == 0 {
                    break;
                }
                n += read;
            }
            if n == 0 {
                break;
            }
            let mut peak = [0f32; 5];
            for b in bytes[..n].as_chunks::<4>().0 {
                let v = f32::from_le_bytes(*b);
                if v.is_finite() {
                    peak[0] = peak[0].min(v);
                    peak[1] = peak[1].max(v);
                    low += 0.1111 * (v - low); // 150 Hz at 8 kHz
                    mid += 0.7921 * (v - mid); // 2 kHz at 8 kHz
                    peak[2] += low * low;
                    peak[3] += (mid - low).powi(2);
                    peak[4] += (v - mid).powi(2);
                }
            }
            for band in &mut peak[2..] {
                *band = (*band / (n / 4).max(1) as f32).sqrt();
            }
            peaks.push(peak);
            if n < bytes.len() {
                break;
            }
        }
        Ok(peaks)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Waveform decoding failed; check audio tools / source file".into());
    }
    result
}
pub(super) const PLAYHEAD_FRACTION: f64 = 0.5;
fn time_x(time: f64, position: f64, span: f64, rect: egui::Rect) -> f32 {
    rect.left() + ((time - position) / span + PLAYHEAD_FRACTION) as f32 * rect.width()
}
fn paint_loop(painter: &egui::Painter, rect: egui::Rect, start: f32, end: f32) {
    if !start.is_finite()
        || !end.is_finite()
        || end <= start
        || end < rect.left()
        || start > rect.right()
    {
        return;
    }
    let region = egui::Rect::from_min_max(
        egui::pos2(start.max(rect.left()), rect.top()),
        egui::pos2(end.min(rect.right()), rect.bottom()),
    );
    painter.rect_filled(region, 0., Color32::GOLD.gamma_multiply(0.15));
    painter.line_segment(
        [region.left_top(), region.right_top()],
        Stroke::new(2., Color32::GOLD),
    );
    for x in [start, end] {
        if rect.x_range().contains(x) {
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                Stroke::new(2., Color32::GOLD),
            );
        }
    }
    if region.width() >= 34. {
        painter.text(
            region.center_top(),
            egui::Align2::CENTER_TOP,
            "Loop",
            egui::FontId::proportional(10.),
            Color32::GOLD,
        );
    }
}
// Keep a real graph area even in compact lanes; headers must not invert it.
fn graph_rect(rect: egui::Rect) -> egui::Rect {
    let top = rect.top() + 16_f32.min(rect.height() * 0.3);
    egui::Rect::from_min_max(
        egui::pos2(rect.left(), top),
        egui::pos2(rect.right(), rect.bottom() - 3.),
    )
}
impl Lane {
    fn prepare(&mut self, ui: &egui::Ui, root: &Path, track: Option<&amp_core::Track>) {
        self.prepare_with(ui, root, track, |root, path| {
            amp_core::resolve(root, path).map_err(|e| e.to_string())
        });
    }
    fn prepare_with(
        &mut self,
        ui: &egui::Ui,
        root: &Path,
        track: Option<&amp_core::Track>,
        resolve: impl FnOnce(&Path, &Path) -> Result<PathBuf, String> + Send + 'static,
    ) {
        // Identity is cheap: resolving/canonicalizing a NAS path belongs to the worker.
        self.timing.update(if self.constant_grid_preview {
            None
        } else {
            track.map(|track| &track.preparation)
        });
        let path = track.map(|t| (root.to_path_buf(), t.path.clone()));
        if path != self.path
            || self
                .retry_after
                .is_some_and(|at| std::time::Instant::now() >= at)
        {
            if let Some(cancel) = self.cancel.take() {
                cancel.store(true, Ordering::Relaxed);
            }
            self.path = path.clone();
            self.peaks = Arc::default();
            self.error = None;
            self.retry_after = None;
            self.rx = None;
            if let Some((root, relative)) = path {
                let cancel = Arc::new(AtomicBool::new(false));
                self.cancel = Some(cancel.clone());
                let (tx, rx) = mpsc::channel();
                self.rx = Some(rx);
                std::thread::spawn(move || {
                    let result =
                        resolve(&root, &relative).and_then(|path| shared_decode(&path, &cancel));
                    let _ = tx.send(result);
                });
            }
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(p) => self.peaks = p,
                        Err(e) => {
                            self.error = Some(e);
                            self.retry_after = Some(
                                std::time::Instant::now() + std::time::Duration::from_secs(10),
                            );
                        }
                    };
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Waveform worker stopped".into());
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    pub fn thumbnail(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        track: Option<&amp_core::Track>,
        position: f64,
        accent: egui::Color32,
        height: f32,
    ) -> Option<f64> {
        self.prepare(ui, root, track);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(1.), height.max(1.)),
            egui::Sense::click(),
        );
        let painter = ui.painter_at(rect);
        if let Some(delta) = wheel_seek(ui, &response) {
            self.scrub = Some(delta);
        }
        let profile = track
            .and_then(|t| amp_core::energy_profile::read(&t.preparation))
            .filter(|p| p.duration > 0. && !p.sections.is_empty());
        let mut choice = None;
        if let (Some(profile), Some(track)) = (&profile, track) {
            let (start, out) = crate::manual_load::bounds(&track.preparation);
            for (index, section) in profile.sections.iter().enumerate() {
                let section_rect = egui::Rect::from_min_max(
                    egui::pos2(
                        rect.left() + (section.start / profile.duration) as f32 * rect.width(),
                        rect.top(),
                    ),
                    egui::pos2(
                        rect.left() + (section.end / profile.duration) as f32 * rect.width(),
                        rect.bottom(),
                    ),
                )
                .intersect(rect);
                let allowed = section.end > start && out.is_none_or(|out| section.start < out);
                let current = position >= section.start && position < section.end;
                let hovered = response
                    .hover_pos()
                    .is_some_and(|p| section_rect.contains(p));
                let color = if allowed {
                    crate::section_colors::color(ui.ctx(), section, accent)
                } else {
                    egui::Color32::GRAY
                };
                painter.rect_filled(
                    section_rect,
                    1.,
                    color.gamma_multiply(if current {
                        0.28
                    } else if hovered {
                        0.2
                    } else {
                        0.08
                    }),
                );
                painter.line_segment(
                    [section_rect.left_top(), section_rect.left_bottom()],
                    Stroke::new(1., color),
                );
                let band = egui::Rect::from_min_max(
                    egui::pos2(section_rect.left(), (rect.bottom() - 14.).max(rect.top())),
                    section_rect.right_bottom(),
                );
                painter.rect_filled(band, 0., color);
                if section_rect.width() >= 16. {
                    painter.with_clip_rect(band).text(
                        band.center(),
                        egui::Align2::CENTER_CENTER,
                        if section_rect.width() >= 100. {
                            crate::section_colors::caption(section)
                        } else {
                            format!("{}", index + 1)
                        },
                        egui::FontId::monospace(10.),
                        crate::section_colors::text(color),
                    );
                }
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        ui.scope_id().with(("thumbnail-section", index)),
                        section_rect,
                    )
                });
                if hovered {
                    response.clone().on_hover_text(format!(
                        "{} · {:.1}–{:.1}s · energy {:.0}/10\n{}",
                        crate::section_colors::caption(section),
                        section.start,
                        section.end,
                        1. + section.energy * 9.,
                        if allowed {
                            "Click: prepare here when paused; queue a timed jump when playing. Wheel: seek; Shift-wheel: fine seek."
                        } else {
                            "Outside protected cue bounds. Edit cues in Library to enable."
                        }
                    ));
                    if allowed && response.clicked() {
                        choice = Some(section.start.max(start));
                    }
                }
            }
        }
        let n = self.peaks.len();
        if n > 0 {
            let graph = if profile.is_some() {
                egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.right(), (rect.bottom() - 14.).max(rect.top() + 1.)),
                )
            } else {
                rect
            };
            let count = (rect.width().max(1.) as usize).min(n);
            for x in 0..count {
                let index = x * n / count;
                let peak = self.peaks[index];
                let px = rect.left() + x as f32 * rect.width() / count as f32;
                painter.line_segment(
                    [
                        egui::pos2(px, graph.center().y + -peak[0] * graph.height() * 0.45),
                        egui::pos2(px, graph.center().y - peak[1] * graph.height() * 0.45),
                    ],
                    egui::Stroke::new(1., accent),
                );
            }
            let duration = n as f64 / 50.;
            if let Some((start, end)) = self.loop_region {
                paint_loop(
                    &painter,
                    rect,
                    rect.left() + (start / duration) as f32 * rect.width(),
                    rect.left() + (end / duration) as f32 * rect.width(),
                );
            }
            let x = rect.left() + (position / duration).clamp(0., 1.) as f32 * rect.width();
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1., egui::Color32::WHITE),
            );
        }
        // A bounded activity curve uses the already-read normalized profile;
        // no new analysis, decoding, or profile copy runs in the paint path.
        if let Some(profile) = profile
            .as_ref()
            .filter(|profile| profile.normalized() && profile.curve.len() > 1)
        {
            let budget = rect.width().clamp(2., 1024.) as usize;
            let stride = profile.curve.len().div_ceil(budget);
            let height = (rect.height() * 0.3).clamp(3., 14.);
            let points = profile
                .curve
                .iter()
                .enumerate()
                .step_by(stride)
                .map(|(index, value)| {
                    egui::pos2(
                        rect.left()
                            + (index as f64 * profile.step / profile.duration).clamp(0., 1.) as f32
                                * rect.width(),
                        rect.top() + 2. + (1. - *value as f32) * height,
                    )
                })
                .collect::<Vec<_>>();
            painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, accent)));
        }
        if profile.is_none() && track.is_some() {
            painter.text(
                rect.left_bottom(),
                egui::Align2::LEFT_BOTTOM,
                "Analyze for sections",
                egui::FontId::proportional(10.),
                egui::Color32::GRAY,
            );
            response
                .on_hover_text("Analyze this song in Library to enable clickable energy sections.");
        }
        choice
    }
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        track: Option<&amp_core::Track>,
        position: f64,
        span: f64,
        deck: usize,
    ) {
        self.drag = None;
        self.prepare(ui, root, track);
        let color = self.tint.unwrap_or(if deck.is_multiple_of(2) {
            super::skin::ORANGE
        } else {
            super::skin::CYAN
        });
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), self.height.unwrap_or(80.)),
            if self.ignore_seek {
                egui::Sense::hover()
            } else {
                egui::Sense::click_and_drag()
            },
        );
        #[cfg(test)]
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::unique(("waveform-lane", deck)), rect));
        let painter = ui.painter_at(rect);
        if !self.ignore_seek
            && let Some(delta) = wheel_seek(ui, &response)
        {
            self.scrub = Some(delta);
        }
        if !self.ignore_seek {
            self.drag = pointer_drag(ui, &response, span);
            response.clone().on_hover_cursor(if self.drag.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab })
                .on_hover_text("Click: seek here. Drag: scrub audio. Alt-click: timed section jump. Wheel: seek; Shift-wheel: fine seek.");
        }
        if !self.overlay {
            painter.rect_filled(rect, 3., Color32::from_rgb(5, 7, 10));
        }
        let graph = graph_rect(rect);
        let camera = if self.overview {
            span * PLAYHEAD_FRACTION
        } else {
            position
        };
        let start = camera - span * PLAYHEAD_FRACTION;
        if !self.ignore_seek
            && response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            self.seek =
                Some((start + (at.x - rect.left()) as f64 / rect.width() as f64 * span).max(0.));
        }
        if let Some(t) = track {
            let activity = amp_core::energy_profile::read(&t.preparation);
            if let Some(profile) = &activity {
                for (index, section) in profile.sections.iter().enumerate() {
                    let section_color = crate::section_colors::color(ui.ctx(), section, color);
                    let left = time_x(section.start, camera, span, rect).max(rect.left());
                    let right = time_x(section.end, camera, span, rect).min(rect.right());
                    if right > left {
                        let band = egui::Rect::from_min_max(
                            egui::pos2(left, rect.top()),
                            egui::pos2(right, rect.bottom()),
                        );
                        if response
                            .hover_pos()
                            .is_some_and(|point| band.contains(point))
                        {
                            response
                                .clone()
                                .on_hover_text(crate::section_colors::details(section));
                        }
                        painter.rect_filled(
                            band,
                            0.,
                            section_color.gamma_multiply(
                                if position >= section.start && position < section.end {
                                    0.18
                                } else {
                                    0.07
                                },
                            ),
                        );
                        painter.vline(
                            left,
                            rect.y_range(),
                            Stroke::new(1., section_color.gamma_multiply(0.5)),
                        );
                        let label_rect = egui::Rect::from_min_max(
                            egui::pos2(left, rect.top()),
                            egui::pos2(right, graph.top()),
                        );
                        if label_rect.height() >= 10. && label_rect.width() >= 50. {
                            painter.rect_filled(label_rect, 0., section_color);
                            painter.with_clip_rect(label_rect.shrink(1.)).text(
                                label_rect.left_center() + egui::vec2(3., 0.),
                                egui::Align2::LEFT_CENTER,
                                crate::section_colors::caption(section),
                                egui::FontId::proportional(11.),
                                crate::section_colors::text(section_color),
                            );
                        }
                        if right - left >= 28. {
                            painter.text(
                                egui::pos2(left + 3., rect.bottom()),
                                egui::Align2::LEFT_BOTTOM,
                                format!("{}", index + 1),
                                egui::FontId::monospace(9.),
                                color,
                            );
                        }
                    }
                }
            }
            if !self.timing.present()
                && let (Some(bpm), Some(offset)) = (
                    t.preparation.bpm.filter(|b| *b > 0.),
                    t.preparation.beat_offset,
                )
            {
                let beat = 60. / bpm;
                let first = ((start - offset) / beat).ceil().max(0.) as usize;
                for n in first..first + ((span / beat).ceil() as usize).min(1024) {
                    let x = time_x(offset + n as f64 * beat, camera, span, rect);
                    painter.line_segment(
                        [egui::pos2(x, graph.top()), egui::pos2(x, graph.bottom())],
                        Stroke::new(1., Color32::from_gray(35)),
                    );
                }
            }
            let lo = (start.max(0.) * 50.) as usize;
            let hi = (((start + span).max(0.) * 50.).ceil() as usize).min(self.peaks.len());
            let stride = ((span * 50. / rect.width().max(1.) as f64).ceil() as usize).max(1);
            for i in (lo..hi).step_by(stride) {
                let x = time_x(i as f64 / 50., camera, span, rect);
                let p = self.peaks[i..(i + stride).min(hi)]
                    .iter()
                    .fold([0f32; 2], |a, b| [a[0].min(b[0]), a[1].max(b[1])]);
                painter.line_segment(
                    [
                        egui::pos2(
                            x,
                            graph.center().y - p[1].clamp(0., 1.) * graph.height() / 2.,
                        ),
                        egui::pos2(
                            x,
                            graph.center().y - p[0].clamp(-1., 0.) * graph.height() / 2.,
                        ),
                    ],
                    Stroke::new(
                        (rect.width() / (span as f32 * 50.)).max(1.),
                        if self.frequency_colors {
                            let bands = self.peaks[i..(i + stride).min(hi)]
                                .iter()
                                .fold([0f32; 3], |a, b| {
                                    std::array::from_fn(|j| a[j].max(b[j + 2]))
                                });
                            let scale = bands.iter().sum::<f32>().max(1e-8);
                            Color32::from_rgb(
                                (40. + 215. * bands[0] / scale) as u8,
                                (40. + 215. * bands[1] / scale) as u8,
                                (40. + 215. * bands[2] / scale) as u8,
                            )
                        } else {
                            color
                        },
                    ),
                );
            }
            let bar_anchor = t
                .preparation
                .extensions
                .get("mix_bar_anchor")
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v >= 0.);
            if !self.timing.present()
                && (self.frequency_colors || bar_anchor.is_some())
                && amp_core::grid_review::valid(&t.preparation)
            {
                let beat = 60. / t.preparation.bpm.unwrap_or(120.);
                let anchor = bar_anchor.unwrap_or(t.preparation.beat_offset.unwrap_or(0.));
                let first = ((start - anchor) / beat).ceil() as i64;
                for n in first..first + ((span / beat).ceil() as i64).min(2048) {
                    let time = anchor + n as f64 * beat;
                    if time < 0. {
                        continue;
                    }
                    let x = time_x(time, camera, span, rect);
                    let bar = n.rem_euclid(4) == 0;
                    painter.vline(
                        x,
                        graph.y_range(),
                        Stroke::new(
                            if bar { 2. } else { 1. },
                            if bar {
                                Color32::GOLD
                            } else {
                                Color32::WHITE.gamma_multiply(0.35)
                            },
                        ),
                    );
                    if self.frequency_colors && bar && span <= 64. {
                        painter.text(
                            egui::pos2(x + 3., rect.top()),
                            egui::Align2::LEFT_TOP,
                            format!(
                                "{} {}",
                                if bar_anchor.is_some() {
                                    "Bar"
                                } else {
                                    "Est. bar"
                                },
                                n.div_euclid(4) + 1
                            ),
                            egui::FontId::monospace(12.),
                            Color32::GOLD,
                        );
                    }
                }
            }
            if self.constant_grid_preview && amp_core::beat_timeline::present(&t.preparation) {
                painter.text(
                    graph.right_top(),
                    egui::Align2::RIGHT_TOP,
                    "constant grid preview",
                    egui::FontId::proportional(10.),
                    Color32::GOLD,
                );
                response.clone().on_hover_text("Preview only. Saved timing is unchanged until you explicitly save a constant-grid correction. Cue-only saves keep the saved event record.");
            }
            if self.timing.present() {
                for (times, strong) in [
                    (self.timing.beats(start, start + span), false),
                    (self.timing.downbeats(start, start + span), true),
                ] {
                    let mut previous = f32::NEG_INFINITY;
                    for &time in times {
                        let x = time_x(time, camera, span, rect);
                        if x - previous < 1. {
                            continue;
                        }
                        previous = x;
                        painter.vline(
                            x,
                            graph.y_range(),
                            Stroke::new(
                                if strong { 2. } else { 1. },
                                if strong {
                                    Color32::GOLD
                                } else {
                                    Color32::WHITE.gamma_multiply(0.35)
                                },
                            ),
                        );
                    }
                }
                if let Some(error) = &self.timing.error {
                    painter.text(
                        graph.right_top(),
                        egui::Align2::RIGHT_TOP,
                        "grid unavailable",
                        egui::FontId::proportional(10.),
                        Color32::LIGHT_RED,
                    );
                    response.clone().on_hover_text(error);
                }
            }
            if self.overview
                && let Some(profile) = &activity
            {
                let budget = rect.width().clamp(2., 1024.) as usize;
                let stride = profile.curve.len().div_ceil(budget).max(1);
                let points: Vec<_> = profile
                    .curve
                    .iter()
                    .enumerate()
                    .step_by(stride)
                    .map(|(i, e)| {
                        egui::pos2(
                            time_x((i as f64 + 0.5) * profile.step, camera, span, rect),
                            graph.bottom() - *e as f32 * graph.height(),
                        )
                    })
                    .collect();
                painter.add(egui::Shape::line(points, Stroke::new(1.5, color)));
            }
            if let Some(grid) = &self.comparison_grid {
                for (times, strong) in [
                    (grid.visible_beats(start, start + span), false),
                    (grid.visible_downbeats(start, start + span), true),
                ] {
                    let mut previous = f32::NEG_INFINITY;
                    for &time in times {
                        let x = time_x(time, camera, span, rect);
                        // Preserve detail on zoom without painting many coincident
                        // strokes when the whole song is visible.
                        if x - previous < 1. {
                            continue;
                        }
                        previous = x;
                        painter.vline(
                            x,
                            graph.top()
                                ..=graph.top() + graph.height() * if strong { 0.6 } else { 0.25 },
                            Stroke::new(if strong { 2. } else { 1. }, super::skin::CYAN),
                        );
                    }
                }
            }
            let mut markers: Vec<(f64, &str, Color32)> = t
                .preparation
                .cues
                .iter()
                .map(|c| {
                    (
                        c.seconds,
                        c.label.as_str(),
                        match c.kind.as_str() {
                            "drop" => super::skin::accent(ui),
                            "energy-start" | "mix-in" => super::skin::signal(ui),
                            _ => crate::theme::current(ui.ctx()).palette().muted,
                        },
                    )
                })
                .collect();
            markers.extend(
                t.preparation
                    .manual_cues
                    .iter()
                    .map(|c| (c.seconds, c.label.as_str(), super::skin::GOLD)),
            );
            markers.push((t.preparation.cue_in, "IN", Color32::GREEN));
            if let Some(out) = t.preparation.cue_out {
                markers.push((out, "OUT", Color32::LIGHT_RED));
            }
            markers.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut label_edge = [f32::NEG_INFINITY; 2];
            for (i, (seconds, label, c)) in markers.iter().enumerate() {
                let x = time_x(*seconds, camera, span, rect);
                if rect.x_range().contains(x) {
                    painter.line_segment(
                        [
                            egui::pos2(x, rect.top() + 16.),
                            egui::pos2(x, rect.bottom()),
                        ],
                        Stroke::new(1., *c),
                    );
                    let row = i % 2;
                    let short: String = label.chars().take(22).collect();
                    if x >= label_edge[row] {
                        painter.text(
                            egui::pos2(
                                x + 3.,
                                if row == 0 {
                                    rect.top() + 17.
                                } else {
                                    rect.bottom() - 13.
                                },
                            ),
                            egui::Align2::LEFT_TOP,
                            &short,
                            egui::FontId::monospace(10.),
                            *c,
                        );
                        label_edge[row] = x + short.len() as f32 * 6. + 12.;
                    }
                    if response.hover_pos().is_some_and(|p| (p.x - x).abs() < 5.) {
                        if response.clicked() {
                            self.seek = Some(*seconds);
                        }
                        response
                            .clone()
                            .on_hover_text(format!("{label} · {seconds:.3} s (source)"));
                    }
                }
            }
        }
        if let Some((start, end)) = self.loop_region {
            paint_loop(
                &painter,
                rect,
                time_x(start, camera, span, rect),
                time_x(end, camera, span, rect),
            );
        }
        let playhead = time_x(position, camera, span, rect);
        painter.line_segment(
            [
                egui::pos2(playhead, rect.top() + 16.),
                egui::pos2(playhead, rect.bottom()),
            ],
            Stroke::new(2., Color32::WHITE),
        );
        if !self.hide_caption {
            let name = track.map_or("Load a track", |t| t.title.as_str());
            painter.text(
                rect.left_top() + egui::vec2(5., 2.),
                egui::Align2::LEFT_TOP,
                format!(
                    "{} · {position:.2}s · {name}",
                    if deck.is_multiple_of(2) { "A" } else { "B" }
                ),
                egui::FontId::monospace(12.),
                color,
            );
        }
        if self.peaks.is_empty() && track.is_some() {
            painter.text(
                graph.center(),
                egui::Align2::CENTER_CENTER,
                self.error.as_deref().unwrap_or("Building track waveform…"),
                egui::FontId::proportional(12.),
                Color32::WHITE,
            );
        }
    }
}
impl Drop for Lane {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod active_timing_render_tests {
    use super::*;
    fn render(width: f32, invalid: bool) -> (egui::FullOutput, egui::Rect, amp_core::Track, Lane) {
        let root = Path::new("private-render-fixture");
        let source = "a".repeat(64);
        let mut track = amp_core::Track {
            path: "not-decoded.wav".into(),
            title: "Irregular grid".into(),
            preparation: amp_core::Preparation {
                source_sha256: Some(source.clone()),
                bpm: Some(120.),
                beat_offset: Some(0.),
                ..Default::default()
            },
        };
        track.preparation.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({
                "version":if invalid {99} else {1},"reviewed":true,"source_sha256":source,
                "grid":{"duration":8.,"beats":[0.5,1.03,1.61,2.25,2.96,4.5],"downbeats":[2.25]}
            }),
        );
        let mut lane = Lane::default();
        lane.frequency_colors = true;
        lane.path = Some((root.into(), track.path.clone()));
        let (output, rect) = redraw(&mut lane, &track, 2., 4., width);
        (output, rect, track, lane)
    }
    fn redraw(
        lane: &mut Lane,
        track: &amp_core::Track,
        position: f64,
        span: f64,
        width: f32,
    ) -> (egui::FullOutput, egui::Rect) {
        let context = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 180.),
                )),
                ..Default::default()
            },
            |ui| {
                lane.show(
                    ui,
                    Path::new("private-render-fixture"),
                    Some(track),
                    position,
                    span,
                    0,
                );
                rect = context.data(|data| {
                    data.get_temp(egui::Id::unique(("waveform-lane", 0)))
                        .unwrap()
                });
            },
        );
        (output, rect)
    }
    #[test]
    fn active_events_paint_drift_and_only_the_supplied_downbeat_at_both_sizes() {
        for width in [300., 800.] {
            let (mut output, rect, track, lane) = render(width, false);
            let ticks: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == Color32::GOLD
                            || stroke.color == Color32::WHITE.gamma_multiply(0.35) =>
                    {
                        Some((points[0].x, stroke.width))
                    }
                    _ => None,
                })
                .collect();
            for (time, strength) in [
                (0.5, 1.),
                (1.03, 1.),
                (1.61, 1.),
                (2.25, 1.),
                (2.96, 1.),
                (2.25, 2.),
            ] {
                let expected = time_x(time, 2., 4., rect);
                assert!(
                    ticks
                        .iter()
                        .any(|(x, w)| (x - expected).abs() < 0.01 && *w == strength)
                );
            }
            assert_eq!(
                ticks.len(),
                6,
                "No extra median-BPM or estimated four-beat bar lines"
            );
            assert!(lane.rx.is_none(), "UI render must not start a decoder");
            assert!(amp_core::beat_timeline::present(&track.preparation));
            output.textures_delta.clear();
        }
    }
    #[test]
    fn invalid_event_record_hides_scalar_lines_and_explains_the_missing_grid() {
        let (mut output, _, _, lane) = render(500., true);
        assert!(lane.timing.error.is_some());
        assert!(!output.shapes.iter().any(|shape|matches!(&shape.shape,
            egui::Shape::LineSegment {stroke,..} if stroke.color==Color32::from_gray(35)
                || stroke.color==Color32::GOLD || stroke.color==Color32::WHITE.gamma_multiply(0.35))));
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.job.text=="grid unavailable")));
        output.textures_delta.clear();
    }
    #[test]
    fn explicit_constant_editor_preview_keeps_saved_events_and_restores_the_active_view() {
        for invalid in [false, true] {
            for (width, overview) in [(300., false), (800., false), (300., true), (800., true)] {
                let (mut output, _, mut track, mut lane) = render(width, invalid);
                output.textures_delta.clear();
                let bpm = 90.;
                let anchor = 1.2;
                let beat = 60. / bpm;
                track.preparation.bpm = Some(bpm);
                amp_core::grid_review::set_bar_one(&mut track.preparation, anchor).unwrap();
                track.preparation.cue_in = 0.1;
                track.preparation.cue_out = Some(3.9);
                track
                    .preparation
                    .manual_cues
                    .push(amp_core::preparation::Cue {
                        id: "keep-manual-cue".into(),
                        label: "Keep this cue".into(),
                        seconds: 1.7,
                        kind: "manual".into(),
                        number: Some(3),
                        ..Default::default()
                    });
                let saved = serde_json::to_value(&track.preparation).unwrap();
                lane.overview = overview;
                lane.constant_grid_preview = true;
                let (mut output, rect) = redraw(&mut lane, &track, 2., 4., width);
                let ticks: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::LineSegment { points, stroke }
                            if (stroke.color == Color32::GOLD && stroke.width == 2.)
                                || (stroke.color == Color32::WHITE.gamma_multiply(0.35)
                                    && stroke.width == 1.) =>
                        {
                            Some((points[0].x, stroke.color))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    ticks.len(),
                    6,
                    "Only the six draft beats in the visible window"
                );
                let epsilon = 0.0003;
                let accented = amp_core::grid_review::click(anchor + epsilon, bpm, anchor);
                let ordinary = amp_core::grid_review::click(anchor + beat + epsilon, bpm, anchor);
                assert!((accented - ordinary).abs() > 0.01);
                for (number, bar) in [
                    (-1, false),
                    (0, true),
                    (1, false),
                    (2, false),
                    (3, false),
                    (4, true),
                ] {
                    let time = anchor + number as f64 * beat;
                    let x = time_x(time, 2., 4., rect);
                    let color = if bar {
                        Color32::GOLD
                    } else {
                        Color32::WHITE.gamma_multiply(0.35)
                    };
                    assert!(
                        ticks
                            .iter()
                            .any(|(tick, actual)| (tick - x).abs() < 0.01 && *actual == color)
                    );
                    let click = amp_core::grid_review::click(time + epsilon, bpm, anchor);
                    assert!((click - if bar { accented } else { ordinary }).abs() < 0.0001);
                    assert_eq!(amp_core::grid_review::click(time + 0.1, bpm, anchor), 0.);
                }
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.job.text == "constant grid preview")));
                assert!(!lane.timing.present());
                output.textures_delta.clear();
                lane.constant_grid_preview = false;
                let (mut output, rect) = redraw(&mut lane, &track, 2., 4., width);
                if invalid {
                    assert!(lane.timing.error.is_some());
                    assert!(lane.timing.beats(0., 4.).is_empty());
                } else {
                    let actual = time_x(1.03, 2., 4., rect);
                    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::LineSegment { points, stroke }
                            if stroke.color == Color32::WHITE.gamma_multiply(0.35)
                                && (points[0].x - actual).abs() < 0.01)));
                }
                assert_eq!(serde_json::to_value(&track.preparation).unwrap(), saved);
                assert!(lane.rx.is_none());
                output.textures_delta.clear();
            }
        }
    }
    #[test]
    fn missing_bars_unknown_windows_and_repaired_metadata_never_invent_grid_lines() {
        let (mut output, _, mut track, mut lane) = render(500., false);
        output.textures_delta.clear();
        track
            .preparation
            .extensions
            .get_mut(amp_core::beat_timeline::FIELD)
            .unwrap()["grid"]["downbeats"] = serde_json::json!([]);
        let (mut output, _) = redraw(&mut lane, &track, 2., 4., 500.);
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment {stroke,..} if stroke.color==Color32::GOLD)));
        output.textures_delta.clear();
        for position in [0.1, 6.5] {
            let (mut output, _) = redraw(&mut lane, &track, position, 0.2, 500.);
            assert!(!output.shapes.iter().any(|shape|matches!(&shape.shape,
                egui::Shape::LineSegment {stroke,..} if stroke.color==Color32::from_gray(35)
                    ||stroke.color==Color32::WHITE.gamma_multiply(0.35)||stroke.color==Color32::GOLD)));
            output.textures_delta.clear();
        }
        track
            .preparation
            .extensions
            .get_mut(amp_core::beat_timeline::FIELD)
            .unwrap()["grid"]["beats"] = serde_json::json!([1., 0.5]);
        let (mut output, _) = redraw(&mut lane, &track, 2., 4., 500.);
        assert!(lane.timing.error.is_some());
        assert!(lane.timing.beats(0., 8.).is_empty());
        output.textures_delta.clear();
        track
            .preparation
            .extensions
            .get_mut(amp_core::beat_timeline::FIELD)
            .unwrap()["grid"]["beats"] = serde_json::json!([0.6, 1.3, 2.1, 3.]);
        let (mut output, _) = redraw(&mut lane, &track, 2., 4., 500.);
        assert!(lane.timing.error.is_none());
        assert_eq!(lane.timing.beats(0., 4.), &[0.6, 1.3, 2.1, 3.]);
        assert_eq!(output.shapes.iter().filter(|shape|matches!(&shape.shape,
            egui::Shape::LineSegment {stroke,..} if stroke.color==Color32::WHITE.gamma_multiply(0.35))).count(),4);
        assert!(lane.rx.is_none());
        output.textures_delta.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strip_sections_click_their_start_and_protect_manual_cue_bounds() {
        for (manual, section_index, expected) in [
            (true, 0usize, Some(5.)),
            (true, 1, Some(10.)),
            (true, 2, None),
            (false, 0, Some(0.)),
            (false, 1, Some(10.)),
            (false, 2, Some(20.)),
        ] {
            let ctx = egui::Context::default();
            let mut lane = Lane::default();
            let mut track = amp_core::Track {
                path: "missing.wav".into(),
                title: "Sections".into(),
                preparation: Default::default(),
            };
            track.preparation.cue_in = if manual { 5. } else { 15. };
            track.preparation.cue_out = Some(if manual { 15. } else { 16. });
            track.preparation.manual_override = manual;
            track.preparation.cues.push(amp_core::preparation::Cue {
                id: "auto-in".into(),
                kind: "boundary".into(),
                seconds: 12.,
                ..Default::default()
            });
            track.preparation.extensions.insert("energy_profile".into(),serde_json::json!({"version":1,"duration":30.,"step":1.,"curve":[],"sections":[{"id":"intro","name":"Beginning","start":0.,"end":10.,"energy":0.3},{"id":"drop","name":"High energy","start":10.,"end":20.,"energy":0.9},{"id":"end","name":"Ending","start":20.,"end":30.,"energy":0.5}]}));
            let saved = track.preparation.clone();
            let mut point = egui::Pos2::ZERO;
            let mut chosen = None;
            for frame in 0..4 {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300., 100.),
                    )),
                    ..Default::default()
                };
                raw.events.push(egui::Event::PointerMoved(point));
                if frame >= 2 {
                    raw.events.push(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: Default::default(),
                    });
                }
                let mut output = ctx.run_ui(raw, |ui| {
                    if let Some(at) =
                        lane.thumbnail(ui, Path::new(""), Some(&track), 6., Color32::YELLOW, 60.)
                    {
                        chosen = Some(at);
                    }
                    point = ui
                        .ctx()
                        .data(|data| {
                            data.get_temp::<egui::Rect>(
                                ui.scope_id().with(("thumbnail-section", section_index)),
                            )
                        })
                        .unwrap()
                        .center();
                });
                output.textures_delta.clear();
            }
            assert_eq!(chosen, expected);
            assert_eq!(
                track.preparation, saved,
                "thumbnail must retain cue guidance and metadata"
            );
        }
    }
    #[test]
    #[ignore = "requires ffmpeg and AMP_WAVEFORM_FIXTURE"]
    fn real_audio_has_silence_then_signal() {
        let path = std::env::var_os("AMP_WAVEFORM_FIXTURE").expect("fixture path");
        let peaks = decode(Path::new(&path), &AtomicBool::new(false)).unwrap();
        assert!((490..=510).contains(&peaks.len()));
        assert!(
            peaks[..40]
                .iter()
                .all(|p| p[0].abs().max(p[1].abs()) < 0.001)
        );
        assert!(peaks[60..400].iter().any(|p| p[1] > 0.01 && p[0] < -0.01));
        assert!(decode(Path::new(&path), &AtomicBool::new(true)).is_err());
    }
    #[test]
    #[ignore = "requires ffmpeg and AMP_WAVEFORM_FIXTURE"]
    fn concurrent_views_share_the_same_decoded_peak_buffer() {
        let path = PathBuf::from(std::env::var_os("AMP_WAVEFORM_FIXTURE").unwrap());
        let barrier = Arc::new(std::sync::Barrier::new(6));
        let workers: Vec<_> = (0..6)
            .map(|_| {
                let path = path.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    shared_decode(&path, &AtomicBool::new(false)).unwrap()
                })
            })
            .collect();
        let buffers: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
        assert!(!buffers[0].is_empty());
        assert!(buffers.iter().all(|peaks| Arc::ptr_eq(&buffers[0], peaks)));
    }
    #[test]
    fn compact_waveforms_have_positive_visible_signal_area() {
        for height in [26., 56., 72., 140.] {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., height));
            let graph = graph_rect(rect);
            assert!(graph.height() >= height * 0.5);
            assert!(rect.contains_rect(graph));
        }
    }
    #[test]
    fn cues_scroll_past_fixed_playhead() {
        let r = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 80.));
        assert_eq!(time_x(10., 10., 20., r), r.center().x);
        assert_eq!(time_x(12., 10., 20., r), r.center().x + 100.);
        assert_eq!(time_x(12., 12., 20., r), r.center().x);
        assert_eq!(time_x(10., 12., 20., r), r.center().x - 100.);
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;
    #[test]
    fn wheel_seeks_only_hovered_waveform_and_consumes_parent_scroll() {
        for fine in [false, true] {
            let ctx = egui::Context::default();
            let mut result = None;
            for frame in 0..3 {
                let mut raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400., 200.),
                    )),
                    ..Default::default()
                };
                let modifiers = egui::Modifiers {
                    shift: fine,
                    ..Default::default()
                };
                raw.events.push(egui::Event::ModifiersChanged(modifiers));
                raw.events
                    .push(egui::Event::PointerMoved(egui::pos2(40., 40.)));
                if frame == 2 {
                    raw.events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -40.),
                        source: egui::MouseWheelSource::Unknown,
                        phase: egui::TouchPhase::Move,
                        modifiers,
                    });
                }
                let mut output = ctx.run_ui(raw, |ui| {
                    let (_, response) =
                        ui.allocate_exact_size(egui::vec2(300., 100.), egui::Sense::click());
                    if let Some(delta) = wheel_seek(ui, &response) {
                        result = Some(delta);
                        assert_eq!(ui.input(|i| i.smooth_scroll_delta), egui::Vec2::ZERO);
                    }
                    assert!(wheel_seek(ui, &response).is_none());
                });
                output.textures_delta.clear();
            }
            assert_eq!(result, Some(if fine { 0.2 } else { 2. }));
        }
    }
}

#[cfg(test)]
mod pointer_scrub_tests {
    use super::*;
    #[test]
    fn dragging_waveform_emits_hand_motion_without_a_section_jump() {
        let ctx = egui::Context::default();
        let mut lane = Lane::default();
        let mut rect = egui::Rect::NOTHING;
        let mut dragged = false;
        for frame in 0..5 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600., 200.),
                )),
                ..Default::default()
            };
            let pos = if frame < 3 {
                rect.center()
            } else {
                rect.center() + egui::vec2(30., 0.)
            };
            if frame > 0 {
                raw.events.push(egui::Event::PointerMoved(pos));
            }
            if frame == 2 || frame == 4 {
                raw.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 2,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut out = ctx.run_ui(raw, |ui| {
                lane.show(ui, Path::new("."), None, 60., 20., 0);
                rect = ctx.data(|d| d.get_temp(egui::Id::unique(("waveform-lane", 0))).unwrap());
                if frame == 3 {
                    dragged = lane.drag.is_some_and(|delta| delta < 0.);
                    assert!(
                        lane.seek.is_none(),
                        "Dragging must not queue a section jump"
                    );
                }
                lane.drag = None;
            });
            out.textures_delta.clear();
        }
        assert!(
            dragged,
            "Waveform drag was visual-only: no audio hand motion emitted"
        );
    }
}

#[cfg(test)]
mod storage_thread_tests {
    use super::*;
    #[test]
    fn redraw_does_not_resolve_storage_on_the_ui_thread_or_repeat_failed_work() {
        let ctx = egui::Context::default();
        let ui_thread = std::thread::current().id();
        let (tx, rx) = mpsc::channel();
        let mut lane = Lane::default();
        let track = amp_core::Track {
            path: "song.mp3".into(),
            title: "Song".into(),
            preparation: Default::default(),
        };
        for _ in 0..3 {
            let tx = tx.clone();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let tx = tx.clone();
                lane.prepare_with(
                    ui,
                    Path::new("unavailable-storage"),
                    Some(&track),
                    move |_, _| {
                        tx.send(std::thread::current().id() == ui_thread).unwrap();
                        Err("Storage temporarily unavailable".into())
                    },
                );
            });
            output.textures_delta.clear();
        }
        assert!(
            !rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(),
            "Storage resolution blocked the UI thread"
        );
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(50))
                .is_err(),
            "Unchanged frames repeated storage resolution"
        );
    }
}

#[cfg(test)]
mod comparison_tests {
    use super::*;
    #[test]
    fn comparison_ticks_keep_exact_times_at_narrow_and_wide_sizes() {
        for width in [320., 1280., 1920.] {
            let context = egui::Context::default();
            let root = Path::new("generated-overlay");
            let track = amp_core::Track {
                path: "generated.wav".into(),
                title: "Variable beat comparison".into(),
                preparation: Default::default(),
            };
            let saved = track.preparation.clone();
            let grid = amp_core::beat_worker_protocol::Preview::from_proposal(
                &serde_json::json!({"duration":8.,"beats":[0.5,1.03,1.61,2.25,2.96,4.5],"downbeats":[2.25]}),
            ).unwrap();
            let mut lane = Lane::default();
            let _ = lane.path.insert((root.into(), track.path.clone()));
            lane.comparison_grid.replace(Arc::new(grid));
            let mut rect = egui::Rect::NOTHING;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 180.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    lane.show(ui, root, Some(&track), 2., 4., 0);
                    rect = context.data(|data| {
                        data.get_temp(egui::Id::unique(("waveform-lane", 0)))
                            .unwrap()
                    });
                },
            );
            let ticks: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == super::super::skin::CYAN =>
                    {
                        Some((points[0].x, stroke.width))
                    }
                    _ => None,
                })
                .collect();
            for (time, strength) in [
                (0.5, 1.),
                (1.03, 1.),
                (1.61, 1.),
                (2.25, 1.),
                (2.96, 1.),
                (2.25, 2.),
            ] {
                let expected = time_x(time, 2., 4., rect);
                assert!(
                    ticks
                        .iter()
                        .any(|(x, weight)| (x - expected).abs() < 0.01 && *weight == strength),
                    "missing precise tick at {time}s, width {width}"
                );
            }
            assert_eq!(ticks.len(), 6, "off-screen events must not be painted");
            assert_eq!(track.preparation, saved);
            assert!(lane.rx.is_none(), "render proof must not start decoding");
            output.textures_delta.clear();
        }
    }
}
