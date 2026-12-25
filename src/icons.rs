//! Small line icons drawn with the painter, so they stay sharp at any scale.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Folder,
    Gear,
    Plus,
    Rectangle,
    Circle,
    Text,
    Group,
    Sprite,
}

pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    // Points are given on a 16 by 16 grid.
    let at = |x: f32, y: f32| {
        Pos2::new(
            rect.left() + rect.width() * x / 16.0,
            rect.top() + rect.height() * y / 16.0,
        )
    };
    let unit = rect.width() / 16.0;
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
        painter.add(Shape::line(points, stroke));
    };
    let outline = |a: (f32, f32), b: (f32, f32), radius: f32| {
        let rect = Rect::from_min_max(at(a.0, a.1), at(b.0, b.1));
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Middle);
    };
    match icon {
        Icon::Folder => line(&[
            (2.0, 13.0),
            (2.0, 3.0),
            (6.0, 3.0),
            (8.0, 5.0),
            (14.0, 5.0),
            (14.0, 13.0),
            (2.0, 13.0),
        ]),
        Icon::Gear => {
            // Three sliders read better than a tiny cog.
            for (y, knob) in [(4.0, 10.0), (8.0, 5.0), (12.0, 11.0)] {
                line(&[(2.0, y), (14.0, y)]);
                painter.circle_filled(at(knob, y), 2.0 * unit, color);
            }
        }
        Icon::Plus => {
            line(&[(8.0, 3.0), (8.0, 13.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Rectangle => outline((2.0, 4.0), (14.0, 12.0), 2.0),
        Icon::Circle => {
            painter.circle_stroke(at(8.0, 8.0), 5.5 * unit, stroke);
        }
        Icon::Text => {
            line(&[(3.0, 4.0), (13.0, 4.0)]);
            line(&[(8.0, 4.0), (8.0, 13.0)]);
        }
        Icon::Group => {
            outline((2.0, 2.0), (9.0, 9.0), 1.0);
            outline((7.0, 7.0), (14.0, 14.0), 1.0);
        }
        Icon::Sprite => {
            outline((2.0, 3.0), (14.0, 13.0), 2.0);
            line(&[
                (3.0, 12.0),
                (7.0, 8.0),
                (10.0, 11.0),
                (12.0, 9.0),
                (14.0, 11.0),
            ]);
        }
    }
}
