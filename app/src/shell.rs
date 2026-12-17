use egui::{CornerRadius, Key, Margin, Modifiers, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::Icon;
use crate::kit;
use crate::theme::{BODY, Face, HEADING, RADIUS, SMALL, TITLE, Theme};

const WIDE: f32 = 828.0;
const TALL: f32 = 600.0;
const HEAD: f32 = 92.0;
const FOOT: f32 = 64.0;
const EDGE: f32 = 28.0;
const KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];

pub struct Item {
    pub icon: Icon,
    pub label: &'static str,
    pub own: bool,
}

pub struct Areas {
    pub nav: Rect,
    pub head: Rect,
    pub body: Rect,
    pub foot: Rect,
}

pub fn digit(ui: &Ui, count: usize) -> Option<usize> {
    ui.input_mut(|i| (0..count.min(KEYS.len())).find(|idx| i.consume_key(Modifiers::COMMAND, KEYS[*idx])))
}

pub fn areas(ui: &mut Ui, th: &Theme, footer: bool) -> Areas {
    let screen = ui.ctx().content_rect().size();
    let size = vec2(WIDE.min(screen.x - 32.0), TALL.min(screen.y - 32.0));
    ui.spacing_mut().item_spacing.y = 0.0;
    let (full, _) = ui.allocate_exact_size(size, Sense::hover());
    let nav = Rect::from_min_size(full.min, vec2(if size.x < 720.0 { 194.0 } else { 212.0 }, size.y));
    ui.painter().rect_filled(nav, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, th.side);
    ui.painter().rect_filled(Rect::from_min_max(nav.right_top(), full.max), CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 }, th.paper);
    ui.painter().vline(nav.right() - 0.5, nav.y_range(), Stroke::new(1.0, th.line));
    let head = Rect::from_min_size(nav.right_top(), vec2(full.right() - nav.right(), HEAD));
    let foot = Rect::from_min_max(pos2(nav.right(), full.bottom() - if footer { FOOT } else { 0.0 }), full.max);
    if footer {
        ui.painter().hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, th.line));
    }

    Areas { nav, head, body: Rect::from_min_max(head.left_bottom(), foot.right_top()), foot: foot.shrink2(vec2(EDGE - 4.0, 0.0)) }
}

pub fn nav(ui: &mut Ui, th: &Theme, rect: Rect, title: &str, items: &[Item], page: usize) -> Option<usize> {
    let mut picked = digit(ui, items.len());
    kit::line(ui, rect.min + vec2(22.0, 34.0), title, TITLE, Face::Bold, th.text, rect.width() - 36.0);
    kit::at(ui, Rect::from_min_max(rect.min + vec2(10.0, 62.0), rect.max - vec2(10.0, 8.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (idx, item) in items.iter().enumerate() {
            if entry(ui, th, item, idx, idx == page) {
                picked = Some(idx);
            }
        }
    });

    picked
}

fn entry(ui: &mut Ui, th: &Theme, item: &Item, idx: usize, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    ui.painter().rect_filled(rect, RADIUS, if on { th.chosen } else { kit::fill(th, &resp) });
    kit::focus(ui, th, rect, &resp);
    let y = rect.center().y;
    let (face, ink) = if on { (Face::Medium, th.text) } else { (Face::Regular, th.soft) };
    kit::icon(ui.painter(), pos2(rect.left() + 20.0, y), item.icon, 16.0, if on { th.live } else { th.dim });
    let used = kit::line(ui, pos2(rect.left() + 39.0, y), item.label, BODY, face, ink, rect.width() - 66.0);
    if item.own {
        ui.painter().circle_filled(pos2(rect.left() + 39.0 + used + 9.0, y + 1.0), 2.0, th.live);
    }

    kit::line_right(ui, pos2(rect.right() - 11.0, y), &(idx + 1).to_string(), 11.0, Face::Mono, th.faint, 12.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, item.label));
    let tip = if item.own { "Has settings of its own" } else { "" };
    let resp = kit::hand(resp);
    if tip.is_empty() {
        return resp.clicked();
    }

    resp.on_hover_text(tip).clicked()
}

pub fn heading(ui: &mut Ui, th: &Theme, rect: Rect, title: &str, about: &str) -> bool {
    let room = rect.width() - EDGE * 2.0;
    kit::line(ui, rect.min + vec2(EDGE, 34.0), title, HEADING, Face::Bold, th.text, room - 40.0);
    kit::line(ui, rect.min + vec2(EDGE, 64.0), about, BODY, Face::Regular, th.dim, room);
    let close = Rect::from_center_size(pos2(rect.right() - 30.0, rect.top() + 32.0), vec2(kit::SQUARE, kit::SQUARE));

    kit::at(ui, close, |ui| kit::icon_button(ui, th, Icon::X, "Close  Esc")).clicked()
}

pub fn body(ui: &mut Ui, rect: Rect, page: usize, add: impl FnOnce(&mut Ui)) {
    kit::at(ui, rect, |ui| {
        ScrollArea::vertical().id_salt(("page", page)).auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(Margin { left: EDGE as i8, right: EDGE as i8, top: 6, bottom: 22 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                add(ui);
            });
        });
    });
}

pub fn caption(ui: &mut Ui, th: &Theme, label: &str) {
    kit::text(ui, label, SMALL, Face::Medium, th.soft);
    ui.add_space(4.0);
}
