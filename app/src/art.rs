use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use harbor_core::model::ResizeMode;

use crate::kit;
use crate::theme::{BODY, Face, RADIUS, Theme, rgb};

fn poly(p: &Painter, points: &[Pos2], color: Color32) {
    p.add(Shape::convex_polygon(points.to_vec(), color, Stroke::new(0.6, color)));
}

fn seg(p: &Painter, a: Pos2, b: Pos2, w: f32, color: Color32) {
    p.line_segment([a, b], Stroke::new(w, color));
}

#[derive(Clone, Copy)]
struct Tone {
    top: Color32,
    left: Color32,
    right: Color32,
    rim: Color32,
    cut: Color32,
}

#[derive(Clone, Copy)]
struct Palette {
    steel: Tone,
    slate: Tone,
    teal: Tone,
    deck: Tone,
    wave: Color32,
    plank: Color32,
    rope: Color32,
    cable: Color32,
    shade: u8,
}

const TEAL: Tone = Tone { top: rgb(0x4FA9A4), left: rgb(0x2B7F7C), right: rgb(0x1E6160), rim: rgb(0x86CFC9), cut: rgb(0x174D4D) };

const NIGHT: Palette = Palette {
    steel: Tone { top: rgb(0x46535C), left: rgb(0x2F3A42), right: rgb(0x232C33), rim: rgb(0x61717B), cut: rgb(0x1B2329) },
    slate: Tone { top: rgb(0x3A454D), left: rgb(0x273138), right: rgb(0x1D252B), rim: rgb(0x52616A), cut: rgb(0x161D22) },
    teal: TEAL,
    deck: Tone { top: rgb(0x262F36), left: rgb(0x1B2329), right: rgb(0x151B20), rim: rgb(0x3A4750), cut: rgb(0x101519) },
    wave: rgb(0x2A353D),
    plank: rgb(0x212930),
    rope: rgb(0x7C8C95),
    cable: rgb(0x4A5862),
    shade: 70,
};

const DAY: Palette = Palette {
    steel: Tone { top: rgb(0xC3CED4), left: rgb(0x93A2AB), right: rgb(0x7B8B95), rim: rgb(0xDDE5E9), cut: rgb(0x52626C) },
    slate: Tone { top: rgb(0xAEBBC3), left: rgb(0x84949E), right: rgb(0x6D7E89), rim: rgb(0xCBD6DC), cut: rgb(0x4A5963) },
    teal: TEAL,
    deck: Tone { top: rgb(0xDCE4E8), left: rgb(0xB9C6CD), right: rgb(0xA6B5BD), rim: rgb(0xF0F4F6), cut: rgb(0x8A9AA4) },
    wave: rgb(0xCFD9DE),
    plank: rgb(0xC9D4DA),
    rope: rgb(0x5E6F7A),
    cable: rgb(0x7D8E99),
    shade: 26,
};

struct Iso<'a> {
    p: &'a Painter,
    k: Palette,
    o: Pos2,
    s: f32,
}

type P3 = (f32, f32, f32);

impl Iso<'_> {
    fn at(&self, (x, y, z): P3) -> Pos2 {
        self.o + vec2((x - y) * 0.866, (x + y) * 0.5 - z) * self.s
    }

    fn quad(&self, q: [P3; 4], color: Color32) {
        poly(self.p, &q.map(|c| self.at(c)), color);
    }

    fn line(&self, a: P3, b: P3, w: f32, color: Color32) {
        seg(self.p, self.at(a), self.at(b), w, color);
    }

    fn block(&self, (x, y, z): P3, (w, d, h): P3, t: &Tone) {
        self.quad([(x, y, z + h), (x + w, y, z + h), (x + w, y + d, z + h), (x, y + d, z + h)], t.top);
        self.quad([(x, y + d, z), (x + w, y + d, z), (x + w, y + d, z + h), (x, y + d, z + h)], t.left);
        self.quad([(x + w, y, z), (x + w, y + d, z), (x + w, y + d, z + h), (x + w, y, z + h)], t.right);
        self.line((x, y + d, z + h), (x + w, y + d, z + h), 1.0, t.rim);
        self.line((x + w, y, z + h), (x + w, y + d, z + h), 1.0, t.rim.gamma_multiply(0.7));
    }

    fn shade(&self, (x, y, z): P3, (w, d): (f32, f32)) {
        self.quad([(x, y, z), (x + w, y, z), (x + w, y + d, z), (x, y + d, z)], Color32::from_black_alpha(self.k.shade));
    }

    fn unit(&self, (x, y, z): P3, (w, d, h): P3, t: &Tone, led: Color32) {
        self.block((x, y, z), (w, d, h), t);
        let f = y + d;
        for i in 0..7 {
            let a = x + 0.28 + i as f32 * 0.2;
            self.line((a, f, z + 0.3), (a, f, z + h - 0.3), 1.6, t.cut);
        }

        let bay = x + w - 1.35;
        for row in 0..2 {
            let low = z + 0.24 + row as f32 * 0.38;
            self.quad([(bay, f, low), (bay + 0.85, f, low), (bay + 0.85, f, low + 0.26), (bay, f, low + 0.26)], t.cut);
            self.line((bay + 0.1, f, low + 0.13), (bay + 0.45, f, low + 0.13), 1.0, t.rim.gamma_multiply(0.75));
        }

        self.p.circle_filled(self.at((x + w - 0.25, f, z + h * 0.5)), 1.7, led);
        for i in 0..4 {
            let b = y + 0.3 + i as f32 * 0.3;
            self.line((x + w, b, z + 0.28), (x + w, b, z + h - 0.28), 1.2, t.cut.gamma_multiply(0.8));
        }
    }

    fn screen(&self, (x, y, z): P3, (w, h): (f32, f32), lit: bool) {
        let mid = x + w / 2.0;
        self.shade((x + 0.1, y - 0.05, 0.36), (w, 0.9));
        self.block((mid - 0.55, y - 0.1, 0.35), (1.1, 0.75, 0.1), &self.k.steel);
        self.block((mid - 0.14, y + 0.1, 0.45), (0.28, 0.14, z - 0.4), &self.k.slate);
        self.block((x, y, z), (w, 0.24, h), &self.k.steel);
        let f = y + 0.24;
        let face = |a: f32, b: f32, c: f32, d: f32, color| self.quad([(x + a, f, z + b), (x + c, f, z + b), (x + c, f, z + d), (x + a, f, z + d)], color);
        face(0.12, 0.14, w - 0.12, h - 0.12, rgb(0x0F1519));
        if !lit {
            face(0.3, h - 0.5, w * 0.55, h - 0.38, rgb(0x2A353C));
            face(0.3, h - 0.78, w * 0.72, h - 0.66, rgb(0x222C32));
            face(0.3, h - 1.06, w * 0.46, h - 0.94, rgb(0x222C32));

            return;
        }

        face(0.12, 0.14, w - 0.12, 0.3, rgb(0x25323A));
        face(0.34, 0.6, w * 0.52, h - 0.36, rgb(0x27363E));
        face(0.34, h - 0.5, w * 0.52, h - 0.36, rgb(0x3B4E58));
        face(w * 0.42, 0.45, w - 0.34, h - 0.66, self.k.teal.left);
        face(w * 0.42, h - 0.82, w - 0.34, h - 0.66, self.k.teal.top);
        for i in 0..3 {
            let top = h - 1.04 - i as f32 * 0.22;
            face(w * 0.42 + 0.16, top, w - 0.6 - i as f32 * 0.22, top + 0.08, rgb(0x6BB9B4));
        }
    }

    fn cable(&self, points: &[P3], color: Color32) {
        let drop: Vec<Pos2> = points.iter().map(|c| self.at(*c) + vec2(0.0, 1.8)).collect();
        self.p.add(Shape::line(drop, Stroke::new(2.4, Color32::from_black_alpha(self.k.shade))));
        self.p.add(Shape::line(points.iter().map(|c| self.at(*c)).collect(), Stroke::new(2.0, color)));
    }
}

pub fn harbour(p: &Painter, dark: bool, mid: Pos2) {
    let k = if dark { NIGHT } else { DAY };
    let iso = Iso { p, k, o: mid + vec2(-50.5, -57.5), s: 17.9 };
    for (x, y) in [(0.4, 5.4), (6.0, 5.4), (11.6, 5.4), (12.0, 0.6), (12.0, 3.0)] {
        iso.block((x, y, -0.95), (0.42, 0.42, 1.0), &k.deck);
    }

    for (x, y, len) in [(-1.2, 7.6, 1.8), (1.6, 8.2, 1.2), (4.4, 7.5, 2.4), (9.0, 7.9, 1.5), (13.5, 4.4, 1.4), (14.0, 1.6, 1.0), (13.2, 6.4, 1.0)] {
        iso.line((x, y, -0.9), (x + len, y, -0.9), 1.2, k.wave);
    }

    iso.block((0.0, 0.0, 0.0), (12.6, 6.0, 0.35), &k.deck);
    for i in 1..13 {
        iso.line((i as f32, 0.08, 0.35), (i as f32, 5.92, 0.35), 1.0, k.plank);
    }

    iso.shade((0.95, 1.0, 0.36), (3.5, 1.95));
    iso.unit((0.7, 0.75, 0.35), (3.3, 1.7, 1.15), &k.steel, k.teal.rim);
    iso.unit((0.7, 0.75, 1.55), (3.3, 1.7, 1.15), &k.slate, k.teal.rim);
    iso.unit((0.95, 0.75, 2.75), (3.3, 1.7, 1.15), &k.steel, k.slate.rim);
    iso.block((5.6, 1.45, 0.35), (0.26, 0.26, 5.6), &k.slate);
    let slot = [(6.85, 0.8, 0.36), (10.15, 0.8, 0.36), (10.15, 2.5, 0.36), (6.85, 2.5, 0.36), (6.85, 0.8, 0.36)].map(|c| iso.at(c));
    iso.shade((7.05, 0.95, 0.36), (2.9, 1.4));
    p.extend(Shape::dashed_line(&slot, Stroke::new(1.3, k.teal.left), 5.0, 4.0));
    iso.unit((6.85, 0.75, 2.0), (3.3, 1.7, 1.15), &k.teal, rgb(0xE9FAF7));
    for (x, y) in [(6.95, 0.85), (10.05, 0.85), (6.95, 2.35), (10.05, 2.35)] {
        iso.line((x, y, 3.15), (8.5, 1.6, 4.55), 1.0, k.rope);
    }

    iso.block((8.25, 1.4, 4.5), (0.5, 0.4, 0.28), &k.steel);
    iso.line((8.5, 1.6, 4.78), (8.5, 1.6, 5.9), 1.4, k.rope);
    iso.block((11.2, 1.45, 0.35), (0.26, 0.26, 5.6), &k.slate);
    iso.block((5.1, 1.4, 5.95), (6.9, 0.36, 0.34), &k.steel);
    iso.block((8.1, 1.34, 5.8), (0.8, 0.48, 0.22), &k.slate);
    iso.cable(&[(2.2, 2.45, 0.38), (2.2, 3.3, 0.38), (2.9, 3.3, 0.38), (2.9, 4.2, 0.38)], k.teal.left);
    iso.cable(&[(3.3, 2.45, 0.38), (3.3, 2.95, 0.38), (7.3, 2.95, 0.38), (7.3, 4.3, 0.38)], k.cable);
    iso.screen((1.1, 4.3, 0.95), (3.6, 2.25), true);
    iso.screen((6.1, 4.4, 0.85), (2.5, 1.6), false);
}

pub fn fit(ui: &mut Ui, th: &Theme, mode: ResizeMode, on: bool, label: &str, width: f32) -> bool {
    let (full, resp) = ui.allocate_exact_size(vec2(width, 122.0), Sense::click());
    let rect = Rect::from_min_size(full.min, vec2(width, 94.0));
    let p = ui.painter();
    let edge = match on {
        true => Stroke::new(2.0, th.live),
        false => Stroke::new(1.0, th.edge.lerp_to_gamma(th.faint, kit::warmth(&resp))),
    };
    p.rect(rect, RADIUS, th.well, edge, StrokeKind::Inside);
    kit::focus(ui, th, rect.expand(1.0), &resp);
    let win = Rect::from_center_size(rect.center(), vec2(104.0, 62.0));
    p.rect_filled(win, 4.0, th.rim);
    let room = Rect::from_min_max(win.min + vec2(3.0, 10.0), win.max - vec2(3.0, 3.0));
    p.rect_filled(room, 1.0, th.stage);
    let shown = match mode {
        ResizeMode::Match => room,
        ResizeMode::Scale => Rect::from_center_size(room.center(), vec2(72.0, room.height())),
        ResizeMode::Fixed => Rect::from_min_max(room.min, room.max - vec2(6.0, 6.0)),
    };
    p.rect_filled(shown, 1.0, if on { th.accent } else { rgb(0x4E606B) });
    p.rect_filled(Rect::from_min_size(shown.min + vec2(8.0, 8.0), vec2(34.0, 20.0)), 1.0, Color32::from_white_alpha(70));
    if mode == ResizeMode::Fixed {
        p.rect_filled(Rect::from_min_size(pos2(room.right() - 4.0, room.top() + 2.0), vec2(3.0, 20.0)), 1.5, rgb(0xAAB6BD));
        p.rect_filled(Rect::from_min_size(pos2(room.left() + 2.0, room.bottom() - 4.0), vec2(46.0, 3.0)), 1.5, rgb(0xAAB6BD));
    }

    let (face, ink) = if on { (Face::Medium, th.text) } else { (Face::Regular, th.soft) };
    let g = kit::elided(ui, label, BODY, face, ink, width);
    ui.painter().galley(pos2(full.center().x - g.size().x / 2.0, rect.bottom() + 8.0), g, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));

    kit::hand(resp).clicked()
}
