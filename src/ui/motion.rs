//! Small animations shared by every view.

use eframe::egui;

const ENTRANCE: f64 = 0.32;
/// How far a view slides up while it fades in.
const RISE: f32 = 14.0;

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn memory() -> egui::Id {
    egui::Id::unique("entrance")
}

/// Restarts the entrance animation whenever `view` changes. Call it before
/// drawing the view, from one place per frame.
pub(crate) fn enter(ui: &mut egui::Ui, view: impl std::hash::Hash + std::fmt::Debug) {
    let key = egui::Id::unique(view);
    let now = ui.input(|i| i.time);
    ui.data_mut(|data| {
        let state = data.get_temp_mut_or(memory(), (key, now));
        if state.0 != key {
            *state = (key, now);
        }
    });
    let t = progress(ui, 0.0);
    if t < 1.0 {
        ui.multiply_opacity(t);
        ui.add_space(RISE * (1.0 - t));
    }
}

/// Eased progress from 0 to 1 of the current entrance, starting `delay` seconds
/// late, so that items of a list arrive one after another.
pub(crate) fn progress(ui: &egui::Ui, delay: f32) -> f32 {
    let now = ui.input(|i| i.time);
    let start = ui
        .data(|data| data.get_temp::<(egui::Id, f64)>(memory()))
        .map_or(now, |state| state.1);
    let t = ((now - start - f64::from(delay)) / ENTRANCE).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    ease_out(t)
}

/// Lights the border of a card up while the pointer is over it.
pub(crate) fn hover_glow(ui: &egui::Ui, rect: egui::Rect, id: egui::Id) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(id, ui.rect_contains_pointer(rect), 0.2);
    if hover > 0.0 {
        ui.painter().rect_stroke(
            rect,
            12,
            egui::Stroke::new(1.0, crate::theme::ACCENT.gamma_multiply(0.6 * hover)),
            egui::StrokeKind::Inside,
        );
    }
}
