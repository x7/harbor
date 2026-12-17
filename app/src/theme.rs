use std::sync::Arc;

use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals, vec2};

pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 13.0;
pub const TITLE: f32 = 17.0;
pub const HEADING: f32 = 21.0;
pub const CODE: f32 = 12.0;
pub const STRIP: f32 = 48.0;
pub const BAR: f32 = 44.0;
pub const RADIUS: f32 = 7.0;
pub const MOTION: f32 = 0.14;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Regular,
    Medium,
    Bold,
    Mono,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub side: Color32,
    pub paper: Color32,
    pub raised: Color32,
    pub control: Color32,
    pub rim: Color32,
    pub well: Color32,
    pub hover: Color32,
    pub press: Color32,
    pub chosen: Color32,
    pub line: Color32,
    pub edge: Color32,
    pub text: Color32,
    pub soft: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hot: Color32,
    pub on_accent: Color32,
    pub live: Color32,
    pub amber: Color32,
    pub red: Color32,
    pub stage: Color32,
}

pub const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const DARK: Theme = Theme {
    dark: true,
    side: rgb(0x12171B),
    paper: rgb(0x1C2328),
    raised: rgb(0x20282E),
    control: rgb(0x2A333A),
    rim: rgb(0x3D4952),
    well: rgb(0x141A1E),
    hover: rgb(0x242D33),
    press: rgb(0x323D45),
    chosen: rgb(0x1D3B3E),
    line: rgb(0x2B353C),
    edge: rgb(0x36424A),
    text: rgb(0xEDF2F4),
    soft: rgb(0xB4BFC6),
    dim: rgb(0x98A5AE),
    faint: rgb(0x82909A),
    accent: rgb(0x2A7F7D),
    accent_hot: rgb(0x318F8C),
    on_accent: rgb(0xF4FFFD),
    live: rgb(0x62B8B2),
    amber: rgb(0xD8A548),
    red: rgb(0xE27F72),
    stage: rgb(0x0D1114),
};

pub const LIGHT: Theme = Theme {
    dark: false,
    side: rgb(0xE8EDEF),
    paper: rgb(0xFBFCFD),
    raised: rgb(0xFFFFFF),
    control: rgb(0xFFFFFF),
    rim: rgb(0xC9D3D8),
    well: rgb(0xFFFFFF),
    hover: rgb(0xEEF2F4),
    press: rgb(0xDCE4E8),
    chosen: rgb(0xD3E8E6),
    line: rgb(0xDFE6E9),
    edge: rgb(0xC5D0D5),
    text: rgb(0x141C20),
    soft: rgb(0x36444C),
    dim: rgb(0x51606A),
    faint: rgb(0x667580),
    accent: rgb(0x23716F),
    accent_hot: rgb(0x2A807D),
    on_accent: rgb(0xFFFFFF),
    live: rgb(0x1B7F7A),
    amber: rgb(0x95620A),
    red: rgb(0xB5402F),
    stage: rgb(0x232B30),
};

fn family(face: Face) -> FontFamily {
    match face {
        Face::Regular => FontFamily::Proportional,
        Face::Medium => FontFamily::Name("medium".into()),
        Face::Bold => FontFamily::Name("bold".into()),
        Face::Mono => FontFamily::Monospace,
    }
}

pub fn font(size: f32, face: Face) -> FontId {
    FontId::new(size, family(face))
}

pub fn install_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let faces: [(&str, &'static [u8], Face); 4] = [
        ("hanken", include_bytes!("../assets/Hanken-400.ttf"), Face::Regular),
        ("hanken-medium", include_bytes!("../assets/Hanken-500.ttf"), Face::Medium),
        ("hanken-bold", include_bytes!("../assets/Hanken-600.ttf"), Face::Bold),
        ("geist-mono", include_bytes!("../assets/GeistMono-400.ttf"), Face::Mono),
    ];
    let fallback = defs.families[&FontFamily::Proportional].clone();
    for (name, bytes, face) in faces {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let mut list = vec![name.to_string()];
        list.extend(fallback.iter().cloned());
        defs.families.insert(family(face), list);
    }

    ctx.set_fonts(defs);
}

pub fn apply(ctx: &Context, th: &Theme) {
    let mut vis = match th.dark {
        true => Visuals::dark(),
        false => Visuals::light(),
    };
    let radius = CornerRadius::same(RADIUS as u8);
    vis.panel_fill = th.paper;
    vis.window_fill = th.raised;
    vis.window_stroke = Stroke::new(1.0, th.edge);
    vis.window_corner_radius = CornerRadius::same(8);
    vis.menu_corner_radius = CornerRadius::same(8);
    vis.disabled_alpha = 0.72;
    vis.extreme_bg_color = th.well;
    vis.text_edit_bg_color = Some(vis.extreme_bg_color);
    vis.override_text_color = Some(th.text);
    vis.weak_text_color = Some(th.dim);
    vis.hyperlink_color = th.live;
    vis.selection.bg_fill = th.accent.gamma_multiply(if th.dark { 0.6 } else { 0.28 });
    vis.selection.stroke = Stroke::new(1.0, th.live);
    let shade = if th.dark { 120 } else { 40 };
    vis.popup_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(shade) };
    vis.window_shadow = egui::Shadow { offset: [0, 20], blur: 56, spread: 0, color: Color32::from_black_alpha(shade) };
    let states = [
        (&mut vis.widgets.noninteractive, th.paper, th.line),
        (&mut vis.widgets.inactive, th.raised, th.edge),
        (&mut vis.widgets.hovered, th.hover, th.faint),
        (&mut vis.widgets.active, th.press, th.faint),
        (&mut vis.widgets.open, th.hover, th.faint),
    ];
    for (state, fill, line) in states {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.0, th.text);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }

    let spacing = |style: &mut egui::Style| {
        style.visuals = vis.clone();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 34.0;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_spacing = 8.0;
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.scroll = egui::style::ScrollStyle { bar_width: 7.0, floating_width: 4.0, foreground_color: false, ..egui::style::ScrollStyle::floating() };
        style.interaction.selectable_labels = false;
        style.animation_time = MOTION;
        style.interaction.tooltip_delay = 0.4;
        style.text_styles = [
            (TextStyle::Body, font(BODY, Face::Regular)),
            (TextStyle::Button, font(BODY, Face::Regular)),
            (TextStyle::Small, font(SMALL, Face::Regular)),
            (TextStyle::Heading, font(TITLE, Face::Bold)),
            (TextStyle::Monospace, font(CODE, Face::Mono)),
        ]
        .into();
    };
    ctx.all_styles_mut(spacing);
}

fn inside(x: f32, y: f32) -> Option<u32> {
    let within = |l: f32, t: f32, r: f32, b: f32| x >= l && x < r && y >= t && y < b;
    let table = [
        (within(0.37, 0.36, 0.63, 0.505), 0x1B5A59),
        (within(0.32, 0.25, 0.68, 0.555), 0xF3F6F5),
        (within(0.17, 0.36, 0.25, 0.77), 0xF3F6F5),
        (within(0.75, 0.36, 0.83, 0.77), 0xF3F6F5),
        (within(0.17, 0.69, 0.83, 0.77), 0xF3F6F5),
    ];

    table.iter().find(|(hit, _)| *hit).map(|(_, color)| *color)
}

pub fn app_icon(size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    let full = size as f32;
    let radius = 0.2;
    for idx in 0..size * size {
        let (x, y) = (((idx % size) as f32 + 0.5) / full, ((idx / size) as f32 + 0.5) / full);
        let dx = (radius - x).max(x - (1.0 - radius)).max(0.0);
        let dy = (radius - y).max(y - (1.0 - radius)).max(0.0);
        let edge = ((radius - dx.hypot(dy)) * full + 0.5).clamp(0.0, 1.0);
        let color = rgb(inside(x, y).unwrap_or(0x2A7F7D));
        out.extend([color.r(), color.g(), color.b(), (edge * 255.0) as u8]);
    }

    out
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "writes assets/harbor.rgba for packaging"]
    fn dump_icon() {
        std::fs::write("assets/harbor.rgba", super::app_icon(512)).unwrap();
    }
}
