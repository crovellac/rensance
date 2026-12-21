//! Small toolbox glyphs drawn in a 20-point square.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tool {
    Select,
    OvalSelect,
    Eraser,
    Fill,
    Dropper,
    Zoom,
    #[default]
    Pencil,
    Brush,
    Spray,
    Text,
    Line,
    Rectangle,
    Ellipse,
    Hand,
}

use Tool::*;

pub const TOOLS: [(Tool, &str); 14] = [
    (Select, "Rectangular selection"),
    (OvalSelect, "Elliptical selection"),
    (Eraser, "Eraser"),
    (Fill, "Fill bucket"),
    (Dropper, "Pick color"),
    (Zoom, "Magnifier"),
    (Pencil, "Pencil"),
    (Brush, "Brush"),
    (Spray, "Spray paint"),
    (Text, "Text"),
    (Line, "Line"),
    (Rectangle, "Rectangle"),
    (Ellipse, "Ellipse"),
    (Hand, "Pan"),
];

pub fn draw(painter: &Painter, center: Pos2, tool: Tool, ink: Color32) {
    let p = |x: i32, y: i32| center + vec2(x as f32 - 10., y as f32 - 10.);
    let edge = Stroke::new(1.5_f32, ink);
    let blue = Color32::from_rgb(52, 128, 220);
    let gold = Color32::from_rgb(255, 192, 54);
    let pink = Color32::from_rgb(251, 139, 153);
    let poly = |coords: &[(i32, i32)], color| {
        painter.add(Shape::convex_polygon(
            coords.iter().map(|&(x, y)| p(x, y)).collect(),
            color,
            edge,
        ));
    };
    let line = |a, b, width: f32, color| {
        painter.line_segment([a, b], Stroke::new(width, color));
    };
    match tool {
        Select => {
            for i in 0..4 {
                for j in [3, 17] {
                    line(p(2 + i * 4, j), p(4 + i * 4, j), 1.5, ink);
                    line(p(j, 2 + i * 4), p(j, 4 + i * 4), 1.5, ink);
                }
            }
        }
        OvalSelect => {
            for i in 0..14 {
                let pt = |t: f32| center + vec2(9. * t.cos(), 7. * t.sin());
                let t = i as f32 * std::f32::consts::TAU / 14.;
                line(pt(t), pt(t + 0.25), 1.5, ink);
            }
        }
        Pencil => {
            poly(&[(2, 18), (4, 12), (14, 2), (18, 6), (8, 16)], gold);
            line(p(12, 4), p(16, 8), 2., pink);
            line(p(4, 12), p(8, 16), 1., ink);
            line(p(2, 18), p(4, 16), 2., ink);
        }
        Eraser => {
            poly(&[(1, 12), (11, 2), (19, 10), (11, 18), (7, 18)], pink);
            poly(
                &[(1, 12), (6, 7), (14, 15), (11, 18), (7, 18)],
                Color32::WHITE,
            );
        }
        Fill => {
            poly(&[(1, 10), (10, 1), (18, 9), (9, 18)], Color32::LIGHT_GRAY);
            line(p(2, 10), p(17, 10), 3., blue);
            line(p(6, 9), p(6, 1), 1.5, ink);
            line(p(6, 1), p(11, 5), 1.5, ink);
            painter.circle_filled(p(18, 15), 2., blue);
        }
        Dropper | Brush => {
            line(p(6, 14), p(16, 4), 6., ink);
            line(
                p(6, 14),
                p(16, 4),
                3.,
                if tool == Brush { gold } else { blue },
            );
            if tool == Brush {
                poly(&[(1, 18), (5, 11), (9, 15), (7, 18)], blue);
            } else {
                line(p(2, 18), p(6, 14), 2., ink);
                line(p(8, 5), p(15, 12), 2., ink);
            }
        }
        Zoom => {
            line(p(12, 12), p(19, 19), 4., ink);
            painter.circle(p(8, 8), 6.5, Color32::from_rgb(173, 222, 255), edge);
            line(p(5, 8), p(11, 8), 1.5, Color32::BLACK);
            line(p(8, 5), p(8, 11), 1.5, Color32::BLACK);
        }
        Spray => {
            poly(&[(2, 9), (10, 9), (10, 19), (2, 19)], blue);
            line(p(6, 9), p(6, 5), 4., ink);
            for (x, y) in [(10, 5), (13, 3), (13, 7), (17, 1), (17, 5), (17, 9)] {
                painter.circle_filled(p(x, y), 1., ink);
            }
        }
        Text => {
            line(p(2, 18), p(10, 2), 2.5, ink);
            line(p(10, 2), p(18, 18), 2.5, ink);
            line(p(5, 12), p(15, 12), 2., ink);
        }
        Line => line(p(2, 18), p(18, 2), 2., ink),
        Rectangle => {
            painter.rect_stroke(
                Rect::from_two_pos(p(1, 3), p(19, 17)),
                0.,
                edge,
                StrokeKind::Inside,
            );
        }
        Ellipse => {
            painter.add(Shape::ellipse_stroke(center, vec2(9., 7.), edge));
        }
        Hand => {
            for x in [5, 9, 13, 17] {
                line(p(x, 10), p(x, 2 + (x - 9_i32).abs() / 2), 2., ink);
            }
            poly(
                &[(1, 9), (5, 11), (5, 9), (18, 9), (15, 18), (7, 18)],
                Color32::from_rgb(237, 183, 122),
            );
        }
    }
}

impl Tool {
    pub fn key(self) -> eframe::egui::Key {
        use eframe::egui::Key;
        match self {
            Select => Key::M,
            OvalSelect => Key::U,
            Eraser => Key::E,
            Fill => Key::F,
            Dropper => Key::I,
            Zoom => Key::Z,
            Pencil => Key::P,
            Brush => Key::B,
            Spray => Key::S,
            Text => Key::T,
            Line => Key::L,
            Rectangle => Key::R,
            Ellipse => Key::O,
            Hand => Key::H,
        }
    }
}
