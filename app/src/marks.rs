use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use egui::{Color32, Pos2, Shape, Stroke, Ui, Vec2, vec2};

use crate::tabs::Status;
use crate::theme::{MOTION, Theme};

pub fn status_color(th: &Theme, status: Status) -> Color32 {
    match status {
        Status::Connected => th.live,
        Status::Connecting | Status::Waiting => th.amber,
        Status::Closed => th.faint,
        Status::Ended => th.red,
    }
}

pub fn status(ui: &Ui, th: &Theme, center: Pos2, status: Option<Status>) {
    let painter = ui.painter();
    let Some(status) = status.filter(|s| *s != Status::Closed) else {
        painter.circle_stroke(center, 3.25, Stroke::new(1.2, th.faint));

        return;
    };
    let color = status_color(th, status);
    match status {
        Status::Connected => {
            painter.circle_filled(center, 4.0, color);
        }
        Status::Waiting => {
            painter.circle_stroke(center, 3.5, Stroke::new(1.3, color));
            painter.circle_filled(center, 1.5, color);
        }
        Status::Connecting => turning(ui, center, 3.75, color),
        Status::Closed => {}
        Status::Ended => {
            let arm = Vec2::splat(2.75);
            let cross = vec2(arm.x, -arm.y);
            painter.line_segment([center - arm, center + arm], Stroke::new(1.5, color));
            painter.line_segment([center - cross, center + cross], Stroke::new(1.5, color));
        }
    }
}

pub fn turning(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let turn = (ui.input(|i| i.time) * 0.9).fract() as f32 * TAU;
    let points = (0..=20).map(|i| center + radius * Vec2::angled(turn + i as f32 / 20.0 * TAU * 0.7)).collect();
    ui.painter().add(Shape::line(points, Stroke::new(1.4, color)));
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

pub fn chevron(ui: &Ui, center: Pos2, id: egui::Id, open: bool, color: Color32) {
    let angle = ui.ctx().animate_bool_with_time(id.with("chevron"), open, MOTION) * FRAC_PI_2;
    let turn = egui::emath::Rot2::from_angle(angle);
    let points = [vec2(-1.75, -3.5), vec2(1.75, 0.0), vec2(-1.75, 3.5)].map(|p| center + turn * p).to_vec();
    ui.painter().add(Shape::line(points, Stroke::new(1.3, color)));
}
