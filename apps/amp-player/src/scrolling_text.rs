//! Clipped, pause-and-scroll titles. Presentation state only; never touches playback.
use eframe::egui;
fn offset(elapsed: f64, overflow: f32) -> f32 {
    if !elapsed.is_finite() || !overflow.is_finite() || overflow <= 0. {
        return 0.;
    }
    let hold = 1.5;
    let travel = f64::from(overflow) / 26.;
    let phase = elapsed.max(0.).rem_euclid(hold * 2. + travel);
    ((phase - hold).max(0.) * 26.).min(f64::from(overflow)) as f32
}
pub fn show(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    width: f32,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let width = width.max(0.).min(ui.available_width().max(0.));
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, galley.size().y), egui::Sense::hover());
    let overflow = (galley.size().x - width).max(0.);
    let now = ui.input(|input| input.time);
    let key = ui.scope_id().with(id_salt);
    let identity = egui::Id::unique((text, width.to_bits(), galley.size().x.to_bits()));
    let started = ui.ctx().data_mut(|data| {
        let (previous, started) = data
            .get_temp::<(egui::Id, f64)>(key)
            .unwrap_or((identity, now));
        let started = if previous == identity { started } else { now };
        data.insert_temp(key, (identity, started));
        started
    });
    let shift = offset(now - started, overflow);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(rect.left_top() - egui::vec2(shift, 0.), galley, color);
    if overflow > 0. && rect.intersects(ui.clip_rect()) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), text));
    response.on_hover_text(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_title_is_clipped_to_its_slot_and_new_title_restarts_the_pause() {
        let ctx = egui::Context::default();
        let mut started = Vec::new();
        for (time, title, width) in [
            (0., "A long song title that must scroll", 100.),
            (4., "A long song title that must scroll", 100.),
            (4.1, "A different long song title", 100.),
            (5., "A different long song title", 80.),
        ] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320., 120.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let response = show(
                        ui,
                        "title-test",
                        title,
                        width,
                        egui::FontId::proportional(16.),
                        egui::Color32::WHITE,
                    );
                    assert!((response.rect.width() - width).abs() < 0.01);
                    let state = ui
                        .ctx()
                        .data(|data| {
                            data.get_temp::<(egui::Id, f64)>(ui.scope_id().with("title-test"))
                        })
                        .unwrap();
                    started.push((state.1, ui.input(|input| input.time)));
                },
            );
            assert!(
                output
                    .shapes
                    .iter()
                    .any(|shape| matches!(shape.shape, egui::Shape::Text(_))
                        && shape.clip_rect.width() <= 100.01),
                "Text must be clipped rather than painting over nearby controls"
            );
            output.textures_delta.clear();
        }
        assert_eq!(started[0].0, started[1].0);
        assert_eq!(started[2].0, started[2].1);
        assert_eq!(
            started[3].0, started[3].1,
            "A resized slot starts with a readable pause rather than a mid-title jump"
        );
    }
    #[test]
    fn long_titles_pause_then_scroll_and_loop_while_fitting_titles_stay_still() {
        assert_eq!(offset(0., 100.), 0.);
        assert_eq!(offset(1.49, 100.), 0.);
        assert!((offset(2.5, 100.) - 26.).abs() < 1e-5);
        assert_eq!(offset(5.5, 100.), 100.);
        assert_eq!(offset(3. + 100. / 26., 100.), 0.);
        assert_eq!(offset(10., 0.), 0.);
        assert_eq!(offset(f64::NAN, 100.), 0.);
    }
}
