use std::sync::Arc;

use egui::{Color32, CornerRadius, CursorIcon, Frame, Galley, Margin, Painter, Rangef, Pos2, Rect, Response, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

use crate::icons::{self, Icon};
use crate::theme::{BODY, Face, MOTION, RADIUS, SMALL, Theme, font};

pub const CONTROL: f32 = 34.0;
pub const PANEL: f32 = 8.0;
pub const SQUARE: f32 = 30.0;
const ITEM: f32 = 30.0;

pub fn elided(ui: &Ui, s: &str, size: f32, face: Face, color: Color32, width: f32) -> Arc<Galley> {
    let cut: String = s.chars().take(300).map(|c| if c == '\n' { ' ' } else { c }).collect();
    let mut job = egui::text::LayoutJob::simple_singleline(cut, font(size, face), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));

    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn line(ui: &Ui, left: Pos2, s: &str, size: f32, face: Face, color: Color32, width: f32) -> f32 {
    let g = elided(ui, s, size, face, color, width);
    let w = g.size().x;
    ui.painter().galley(pos2(left.x.round(), (left.y - g.size().y / 2.0).round()), g, color);

    w
}

pub fn line_right(ui: &Ui, right: Pos2, s: &str, size: f32, face: Face, color: Color32, width: f32) -> f32 {
    let g = elided(ui, s, size, face, color, width);
    let w = g.size().x;
    ui.painter().galley(pos2((right.x - w).round(), (right.y - g.size().y / 2.0).round()), g, color);

    w
}

pub fn text(ui: &mut Ui, s: &str, size: f32, face: Face, color: Color32) -> Response {
    let g = elided(ui, s, size, face, color, ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, color);

    resp
}

pub fn para(ui: &mut Ui, s: &str, size: f32, color: Color32) -> Response {
    let g = ui.painter().layout(s.to_string(), font(size, Face::Regular), color, ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, color);

    resp
}

pub fn icon(painter: &Painter, center: Pos2, ic: Icon, size: f32, color: Color32) {
    icons::draw(painter, center.round(), ic, size, color);
}

pub fn chord(key: &str) -> String {
    match cfg!(target_os = "macos") {
        true => format!("⌘{key}"),
        false => format!("Ctrl+{key}"),
    }
}

pub fn cap(ui: &Ui, th: &Theme, right: Pos2, keys: &str) -> f32 {
    let g = elided(ui, keys, 11.0, Face::Mono, th.dim, 120.0);
    let size = vec2((g.size().x + 11.0).ceil(), 19.0);
    let rect = Rect::from_min_size(pos2(right.x - size.x, (right.y - size.y / 2.0).round()), size);
    ui.painter().rect(rect, 4.0, th.control, Stroke::new(1.0, th.rim), StrokeKind::Inside);
    ui.painter().galley((rect.center() - g.size() / 2.0).round(), g, th.dim);

    size.x
}

pub fn raised(painter: &Painter, th: &Theme, rect: Rect, fill: Color32, rim: Color32) {
    let shade = if th.dark { 70 } else { 22 };
    let shadow = Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(shade) };
    painter.add(shadow.as_shape(rect, RADIUS));
    painter.rect_filled(rect, RADIUS, rim);
    let inner = match th.dark {
        true => Rect::from_min_max(rect.min + vec2(0.0, 1.0), rect.max),
        false => rect.shrink(1.0),
    };
    painter.rect_filled(inner, RADIUS, fill);
}

pub fn hand(resp: Response) -> Response {
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn warmth(resp: &Response) -> f32 {
    resp.ctx.animate_bool_with_time(resp.id.with("warm"), resp.hovered(), MOTION)
}

pub fn veil(th: &Theme, warm: f32, down: bool) -> Color32 {
    let full = if down { 2.0 } else { warm };
    let shade = match th.dark {
        true => Color32::from_rgba_premultiplied(6, 10, 13, 11),
        false => Color32::from_rgba_premultiplied(0, 2, 3, 12),
    };
    let alpha = |part: u8| (f32::from(part) * full).round() as u8;

    Color32::from_rgba_premultiplied(alpha(shade.r()), alpha(shade.g()), alpha(shade.b()), alpha(shade.a()))
}

pub fn fill(th: &Theme, resp: &Response) -> Color32 {
    veil(th, warmth(resp), resp.is_pointer_button_down_on())
}

pub fn focus(ui: &Ui, th: &Theme, rect: Rect, resp: &Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, RADIUS, Stroke::new(1.5, th.live), StrokeKind::Outside);
    }
}

pub fn at<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(rect)))
}

pub fn under(ui: &Ui, rect: Rect, resp: &Response) -> bool {
    let pos = ui.input(|i| i.pointer.latest_pos());

    resp.contains_pointer() && pos.is_some_and(|p| p.y >= rect.top() && p.y < rect.bottom())
}

pub fn rule(ui: &mut Ui, th: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, th.line));
}

pub fn solid(painter: &Painter, th: &Theme, rect: Rect, rest: Color32, rim: Color32, warm: f32, down: bool) {
    let toward = if down { th.well } else { th.text };
    let body = rest.lerp_to_gamma(toward, if down { 0.18 } else { warm * 0.07 });
    raised(painter, th, rect, body, if down { body } else { rim });
}

pub fn panel(painter: &Painter, th: &Theme, rect: Rect) {
    let shade = if th.dark { 80 } else { 26 };
    let shadow = Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(shade) };
    painter.add(shadow.as_shape(rect, PANEL));
    painter.rect_filled(rect, PANEL, th.rim);
    painter.rect_filled(Rect::from_min_max(rect.min + vec2(0.0, 1.0), rect.max), PANEL, if th.dark { th.line } else { th.rim });
    painter.rect_filled(rect.shrink(1.0), PANEL - 1.0, th.paper);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Primary,
    Plain,
    Quiet,
    Danger,
}

fn face(ui: &Ui, th: &Theme, rect: Rect, resp: &Response, look: Look, enabled: bool) -> Color32 {
    let warm = warmth(resp);
    let down = resp.is_pointer_button_down_on();
    if look == Look::Quiet {
        ui.painter().rect_filled(rect, RADIUS, if enabled { fill(th, resp) } else { Color32::TRANSPARENT });

        return if enabled { th.soft.lerp_to_gamma(th.text, warm) } else { th.faint };
    }

    if !enabled {
        ui.painter().rect_stroke(rect, RADIUS, Stroke::new(1.0, th.line), StrokeKind::Inside);

        return th.faint;
    }

    let (rest, rim, ink) = match look {
        Look::Primary => (th.accent, if th.dark { th.live } else { th.accent }, th.on_accent),
        Look::Danger => (th.control, th.rim, th.red),
        _ => (th.control, th.rim, th.text),
    };
    solid(ui.painter(), th, rect, rest, rim, warm, down);

    ink
}

fn press(ui: &mut Ui, th: &Theme, label: &str, ic: Option<Icon>, keys: &str, look: Look, height: f32) -> Response {
    let enabled = ui.is_enabled();
    let lead = if ic.is_some() { 23.0 } else { 0.0 };
    let pad = if look == Look::Quiet { 10.0 } else { 15.0 };
    let g = elided(ui, label, BODY, Face::Medium, Color32::PLACEHOLDER, 400.0);
    let hint = elided(ui, keys, 11.0, Face::Mono, Color32::PLACEHOLDER, 120.0);
    let extra = if keys.is_empty() { 0.0 } else { hint.size().x + 12.0 };
    let wide = (g.size().x + lead + extra + pad * 2.0).ceil();
    let (rect, resp) = ui.allocate_exact_size(vec2(wide, height), Sense::click());
    let ink = face(ui, th, rect, &resp, look, enabled);
    focus(ui, th, rect, &resp);
    let y = rect.center().y;
    if let Some(ic) = ic {
        icon(ui.painter(), pos2(rect.left() + pad + 7.0, y), ic, 16.0, ink);
    }

    ui.painter().galley(pos2(rect.left() + pad + lead, (y - g.size().y / 2.0).round()), g, ink);
    let faded = if look == Look::Primary { ink.gamma_multiply(0.85) } else { th.faint };
    ui.painter().galley(pos2(rect.right() - pad - hint.size().x, (y - hint.size().y / 2.0).round()), hint, faded);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));

    hand(resp)
}

pub fn button(ui: &mut Ui, th: &Theme, label: &str, look: Look) -> Response {
    press(ui, th, label, None, "", look, CONTROL)
}

pub fn button_with(ui: &mut Ui, th: &Theme, label: &str, ic: Option<Icon>, look: Look, enabled: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| press(ui, th, label, ic, "", look, CONTROL)).inner
}

pub fn button_keys(ui: &mut Ui, th: &Theme, label: &str, keys: &str, look: Look) -> Response {
    press(ui, th, label, None, keys, look, CONTROL)
}

pub fn button_sized(ui: &mut Ui, th: &Theme, label: &str, ic: Option<Icon>, look: Look, height: f32) -> Response {
    press(ui, th, label, ic, "", look, height)
}

pub fn icon_button(ui: &mut Ui, th: &Theme, ic: Icon, tip: &str) -> Response {
    square(ui, th, ic, tip, SQUARE)
}

pub fn small_button(ui: &mut Ui, th: &Theme, ic: Icon, tip: &str) -> Response {
    square(ui, th, ic, tip, 22.0)
}

fn square(ui: &mut Ui, th: &Theme, ic: Icon, tip: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let warm = if open { 1.0 } else { warmth(&resp) };
    let bg = veil(th, warm, resp.is_pointer_button_down_on());
    ui.painter().rect_filled(rect, 6.0, bg);
    focus(ui, th, rect, &resp);
    icon(ui.painter(), rect.center(), ic, if size < SQUARE { 14.0 } else { 16.0 }, th.dim.lerp_to_gamma(th.text, warm));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));

    hand(resp).on_hover_text(tip)
}

const MENU: f32 = 244.0;

pub fn menu_item(ui: &mut Ui, th: &Theme, ic: Option<Icon>, label: &str, keys: &str, look: Look) -> bool {
    ui.spacing_mut().item_spacing.y = 0.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(MENU, ITEM), Sense::click());
    let (fg, tint) = if look == Look::Danger { (th.red, th.red) } else { (th.text, th.dim) };
    ui.painter().rect_filled(rect, 5.0, fill(th, &resp));
    let y = rect.center().y;
    if let Some(ic) = ic {
        icon(ui.painter(), pos2(rect.left() + 17.0, y), ic, 16.0, tint);
    }

    let used = match keys.is_empty() {
        true => 0.0,
        false => line_right(ui, pos2(rect.right() - 10.0, y), keys, 11.0, Face::Mono, th.faint, 130.0) + 10.0,
    };
    line(ui, pos2(rect.left() + 34.0, y), label, BODY, Face::Regular, fg, MENU - 44.0 - used);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, label));
    let hit = hand(resp).clicked();
    if hit {
        ui.close();
    }

    hit
}

pub fn menu_rule(ui: &mut Ui, th: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(MENU, 11.0), Sense::hover());
    ui.painter().hline(rect.x_range().shrink(6.0), rect.center().y, Stroke::new(1.0, th.edge));
}

pub fn boxed(ui: &mut Ui, th: &Theme, edit: egui::TextEdit, width: f32, pad: f32) -> Response {
    let slot = ui.painter().add(Shape::Noop);
    let resp = ui.add(edit.frame(Frame::NONE.inner_margin(Margin::symmetric(11, pad as i8))).desired_width(width));
    let lit = resp.ctx.animate_bool_with_time(resp.id.with("lit"), resp.has_focus(), MOTION);
    let edge = th.edge.lerp_to_gamma(th.faint, warmth(&resp)).lerp_to_gamma(th.live, lit);
    ui.painter().rect_stroke(resp.rect, RADIUS, Stroke::new(2.0 * lit, th.accent.gamma_multiply(0.55 * lit)), StrokeKind::Outside);
    ui.painter().set(slot, egui::epaint::RectShape::new(resp.rect, RADIUS, th.well, Stroke::new(1.0, edge), StrokeKind::Inside));

    resp
}

fn single(ui: &mut Ui, th: &Theme, edit: egui::TextEdit, width: f32) -> Response {
    let tall = ui.fonts_mut(|f| f.row_height(&font(BODY, Face::Regular)));

    boxed(ui, th, edit.min_size(vec2(0.0, 36.0)).align(egui::Align2::LEFT_CENTER), width, ((36.0 - tall) / 2.0).floor())
}

pub fn field(ui: &mut Ui, th: &Theme, value: &mut String, hint: &str, width: f32) -> Response {
    single(ui, th, egui::TextEdit::singleline(value).hint_text(hint), width)
}

pub fn secret(ui: &mut Ui, th: &Theme, value: &mut String, hint: &str, width: f32) -> Response {
    single(ui, th, egui::TextEdit::singleline(value).password(true).hint_text(hint), width)
}

pub fn labeled<R>(ui: &mut Ui, th: &Theme, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        text(ui, label, SMALL, Face::Medium, th.soft);

        add(ui)
    })
    .inner
}

pub fn pair(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 400.0 {
        left(ui);
        ui.add_space(14.0);
        right(ui);

        return;
    }

    ui.spacing_mut().item_spacing.x = 16.0;
    ui.columns(2, |cols| {
        left(&mut cols[0]);
        right(&mut cols[1]);
    });
}

pub fn divide(ui: &mut Ui, th: &Theme) {
    ui.add_space(18.0);
    rule(ui, th);
    ui.add_space(16.0);
}

pub fn choice<T: PartialEq + Copy, S: AsRef<str>>(ui: &mut Ui, th: &Theme, id: &str, value: &mut T, options: &[(T, S)], width: f32) -> bool {
    let current = options.iter().find(|(v, _)| v == value).map_or("", |(_, name)| name.as_ref());
    let before = *value;
    let (rect, resp) = ui.push_id(id, |ui| ui.allocate_exact_size(vec2(width, 36.0), Sense::click())).inner;
    let enabled = ui.is_enabled();
    face(ui, th, rect, &resp, Look::Plain, enabled);
    focus(ui, th, rect, &resp);
    line(ui, pos2(rect.left() + 12.0, rect.center().y), current, BODY, Face::Regular, th.text, width - 42.0);
    icon(ui.painter(), pos2(rect.right() - 16.0, rect.center().y), Icon::UnfoldAll, 14.0, th.dim);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, current));
    egui::Popup::menu(&resp).width(width - 14.0).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for (option, name) in options {
                if option_row(ui, th, name.as_ref(), *option == before, width - 14.0) {
                    *value = *option;
                    ui.close();
                }
            }
        });
    });
    hand(resp);

    before != *value
}

fn option_row(ui: &mut Ui, th: &Theme, name: &str, on: bool, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, ITEM), Sense::click());
    ui.painter().rect_filled(rect, 5.0, fill(th, &resp));
    if on {
        icon(ui.painter(), pos2(rect.left() + 15.0, rect.center().y), Icon::Check, 14.0, th.live);
    }

    line(ui, pos2(rect.left() + 30.0, rect.center().y), name, BODY, Face::Regular, th.text, width - 36.0);

    hand(resp).clicked()
}

pub fn check(ui: &mut Ui, th: &Theme, on: &mut bool, label: &str) -> Response {
    let g = elided(ui, label, BODY, Face::Regular, th.text, ui.available_width() - 26.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }

    let tick = resp.ctx.animate_bool_with_time(resp.id.with("tick"), *on, MOTION);
    let edge = th.faint.lerp_to_gamma(th.soft, warmth(&resp));
    let square = Rect::from_center_size(pos2(rect.left() + 8.0, rect.center().y), vec2(16.0, 16.0));
    ui.painter().rect(square, 4.0, th.well.lerp_to_gamma(th.accent, tick), Stroke::new(1.0, edge.lerp_to_gamma(th.live, tick)), StrokeKind::Inside);
    focus(ui, th, square, &resp);
    icon(ui.painter(), square.center(), Icon::Check, 12.0, th.on_accent.gamma_multiply(tick));
    ui.painter().galley(pos2(rect.left() + 25.0, rect.center().y - g.size().y / 2.0), g, th.text);
    let state = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, label));

    hand(resp)
}

fn worded(ui: &mut Ui, th: &Theme, label: &str, about: &str, inset: f32, tail: f32) -> (Rect, Response) {
    let room = ui.available_width() - inset - tail;
    let body = ui.painter().layout(about.to_string(), font(SMALL, Face::Regular), th.dim, room);
    let extra = if about.is_empty() { 0.0 } else { body.size().y + 3.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0 + extra), Sense::click());
    ui.painter().rect_filled(rect.expand2(vec2(10.0, 0.0)), RADIUS, fill(th, &resp));
    focus(ui, th, rect.expand2(vec2(10.0, 0.0)), &resp);
    line(ui, pos2(rect.left() + inset, rect.top() + 18.0), label, BODY, Face::Regular, th.text, room);
    if !about.is_empty() {
        ui.painter().galley(pos2(rect.left() + inset, rect.top() + 30.0), body, th.dim);
    }

    (rect, hand(resp))
}

pub fn toggle(ui: &mut Ui, th: &Theme, on: &mut bool, label: &str, about: &str) {
    let (rect, resp) = worded(ui, th, label, about, 0.0, 56.0);
    if resp.clicked() {
        *on = !*on;
    }

    let slide = resp.ctx.animate_bool_with_time(resp.id.with("slide"), *on, MOTION);
    let track = Rect::from_min_size(pos2(rect.right() - 34.0, rect.center().y - 10.0), vec2(34.0, 20.0));
    let off = if th.dark { th.control } else { th.rim };
    ui.painter().rect(track, 10.0, off.lerp_to_gamma(th.accent, slide), Stroke::new(1.0, th.rim.lerp_to_gamma(th.accent_hot, slide)), StrokeKind::Inside);
    let knob = pos2(track.left() + 10.0 + slide * 14.0, track.center().y);
    let white = if th.dark { th.soft.lerp_to_gamma(th.on_accent, slide) } else { Color32::WHITE };
    ui.painter().circle_filled(knob, 7.0, white);
    let state = *on;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, label));
}

pub fn radio<T: PartialEq + Copy>(ui: &mut Ui, th: &Theme, value: &mut T, options: &[(T, &str, &str)]) {
    for (option, label, about) in options {
        let (rect, resp) = worded(ui, th, label, about, 28.0, 0.0);
        if resp.clicked() {
            *value = *option;
        }

        let on = *value == *option;
        let center = pos2(rect.left() + 8.0, rect.top() + 18.0);
        let edge = if on { th.live } else { th.faint };
        ui.painter().circle(center, 7.5, if on { th.accent } else { th.well }, Stroke::new(1.0, edge));
        if on {
            ui.painter().circle_filled(center, 3.0, th.on_accent);
        }

        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    }
}

pub fn note(ui: &mut Ui, th: &Theme, ic: Icon, color: Color32, message: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 17.0), Sense::hover());
        icon(ui.painter(), rect.center(), ic, 14.0, color);
        para(ui, message, SMALL, th.text);
    });
}

pub fn fade(painter: &Painter, solid: f32, clear: f32, rows: Rangef, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for (x, ink) in [(solid, color), (clear, Color32::TRANSPARENT)] {
        mesh.colored_vertex(pos2(x, rows.min), ink);
        mesh.colored_vertex(pos2(x, rows.max), ink);
    }

    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

pub fn lower(radius: u8) -> CornerRadius {
    CornerRadius { nw: 0, ne: 0, sw: radius, se: radius }
}
