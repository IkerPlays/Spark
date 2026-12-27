//! The handles around the selected node of a 3D scene: arrows to move it along
//! one axis, a ring to turn it and a knob to scale it.

use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};

use crate::theme;

/// Points are x to the right, y down and z away from the viewer.
type Point = [f32; 3];

/// Length of an arrow on screen, in points.
const LENGTH: f32 = 70.0;
const RING: f32 = 52.0;
/// How close the pointer has to be, generous enough for a finger.
const REACH: f32 = 14.0;
/// The arrows: right, up and away.
const AXES: [(Point, Color32); 3] = [
    ([1.0, 0.0, 0.0], Color32::from_rgb(236, 84, 84)),
    ([0.0, -1.0, 0.0], Color32::from_rgb(110, 210, 100)),
    ([0.0, 0.0, 1.0], Color32::from_rgb(84, 140, 245)),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    Axis(usize),
    Turn,
    Scale,
}

/// Where the handles of a node are on screen.
pub struct Gizmo {
    center: Pos2,
    /// The tip of each arrow, and how many units it stands for.
    tips: [Option<Pos2>; 3],
    units: f32,
    ring: Vec<Pos2>,
    knob: Pos2,
}

impl Gizmo {
    /// `project` gives the screen position of a scene point, `units` is what
    /// one point of the screen measures at the distance of the node.
    pub fn new(center: Point, units: f32, project: impl Fn(Point) -> Option<Pos2>) -> Option<Self> {
        let at = project(center)?;
        let along = |direction: Point, by: f32| {
            std::array::from_fn(|i| center[i] + direction[i] * by * units)
        };
        // An arrow seen end on cannot be dragged, so it is not shown.
        let tips = AXES.map(|(direction, _)| {
            project(along(direction, LENGTH)).filter(|tip| tip.distance(at) > 12.0)
        });
        let ring = (0..=48)
            .filter_map(|step| {
                let (sin, cos) = (step as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                project(along([cos, 0.0, sin], RING))
            })
            .collect();
        Some(Self {
            center: at,
            tips,
            units: LENGTH * units,
            ring,
            knob: at + Vec2::new(34.0, -34.0),
        })
    }

    /// The handle under the pointer.
    pub fn pick(&self, pointer: Pos2) -> Option<Handle> {
        if pointer.distance(self.knob) <= REACH {
            return Some(Handle::Scale);
        }
        let near = |a: Pos2, b: Pos2| {
            let line = b - a;
            let part = ((pointer - a).dot(line) / line.length_sq().max(1e-3)).clamp(0.0, 1.0);
            pointer.distance(a + line * part)
        };
        let arrow = (0..3)
            .filter_map(|axis| {
                let tip = self.tips[axis]?;
                // The start of the arrows is left to drag the node itself.
                let from = self.center + (tip - self.center) * 0.3;
                Some((near(from, tip), axis))
            })
            .filter(|(distance, _)| *distance <= REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, axis)) = arrow {
            return Some(Handle::Axis(axis));
        }
        self.ring
            .windows(2)
            .any(|pair| near(pair[0], pair[1]) <= REACH * 0.7)
            .then_some(Handle::Turn)
    }

    /// How far along an axis, in scene units, a movement of the pointer goes.
    pub fn slide(&self, axis: usize, delta: Vec2) -> Point {
        let Some(tip) = self.tips[axis] else {
            return [0.0; 3];
        };
        let line = tip - self.center;
        let amount = delta.dot(line) / line.length_sq().max(1.0) * self.units;
        AXES[axis].0.map(|c| c * amount)
    }

    /// The new scale after dragging the knob from one point to another.
    pub fn stretch(&self, from: Pos2, to: Pos2) -> f32 {
        to.distance(self.center).max(4.0) / from.distance(self.center).max(4.0)
    }

    pub fn paint(&self, painter: &egui::Painter) {
        painter.add(egui::Shape::line(
            self.ring.clone(),
            Stroke::new(2.0, theme::ACCENT.gamma_multiply(0.8)),
        ));
        for (tip, (_, color)) in self.tips.iter().zip(AXES) {
            let Some(tip) = *tip else {
                continue;
            };
            painter.line_segment([self.center, tip], Stroke::new(3.0, color));
            painter.circle_filled(tip, 6.0, color);
        }
        let knob = egui::Rect::from_center_size(self.knob, Vec2::splat(11.0));
        painter.line_segment([self.center, self.knob], Stroke::new(1.0, Color32::WHITE));
        painter.rect_filled(knob, 2.0, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_move_along_their_axis() {
        // Seen from the front: depth goes diagonally.
        let project = |p: Point| Some(Pos2::new(p[0] + p[2] * 0.5, p[1] - p[2] * 0.5));
        let gizmo = Gizmo::new([0.0; 3], 1.0, project).unwrap();
        assert_eq!(gizmo.pick(Pos2::new(60.0, 2.0)), Some(Handle::Axis(0)));
        assert_eq!(gizmo.pick(Pos2::new(0.0, -60.0)), Some(Handle::Axis(1)));
        assert_eq!(gizmo.pick(gizmo.knob), Some(Handle::Scale));
        assert_eq!(gizmo.pick(Pos2::new(300.0, 300.0)), None);
        assert_eq!(gizmo.slide(0, Vec2::new(10.0, 25.0)), [10.0, 0.0, 0.0]);
        // Dragging up raises the node.
        assert_eq!(gizmo.slide(1, Vec2::new(0.0, -10.0)), [0.0, -10.0, 0.0]);
        assert_eq!(
            gizmo.stretch(Pos2::new(10.0, 0.0), Pos2::new(20.0, 0.0)),
            2.0
        );
    }
}
