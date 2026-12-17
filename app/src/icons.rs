use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Plus,
    X,
    UnfoldAll,
    Tune,
    Monitor,
    Rack,
    UserRound,
    Key,
    Display,
    HardDrive,
    Link,
    Network,
    Shield,
    Play,
    Ellipsis,
    Star,
    Folder,
    Download,
    History,
    List,
    PanelLeft,
    Pencil,
    Unplug,
    Copy,
    Check,
    Maximize,
    PictureInPicture,
    Keyboard,
    Trash,
    Upload,
    TriangleAlert,
    CircleAlert,
    RefreshCw,
    FolderPlus,
    FoldAll,
    ArrowUp,
    ArrowDown,
    Minimize,
}

enum Op {
    L(&'static [(f32, f32)]),
    P(&'static [(f32, f32)]),
    C(f32, f32, f32),
    R(f32, f32, f32, f32, f32),
    A(f32, f32, f32, f32, f32),
    D(f32, f32, f32),
}

const FOLDER: &[(f32, f32)] = &[(2.0, 12.0), (2.0, 4.0), (2.8, 3.2), (6.0, 3.2), (7.6, 5.2), (13.2, 5.2), (14.0, 6.0), (14.0, 12.0), (13.2, 12.8), (2.8, 12.8), (2.0, 12.0)];

const WEIGHT: f32 = 1.4;

fn path(painter: &Painter, points: Vec<Pos2>, stroke: Stroke) {
    for end in [points[0], points[points.len() - 1]] {
        painter.circle_filled(end, stroke.width * 0.42, stroke.color);
    }

    painter.add(Shape::line(points, stroke));
}

fn stamp(painter: &Painter, op: Op, to: &dyn Fn(f32, f32) -> Pos2, scale: f32, stroke: Stroke) {
    let tone = stroke.color.gamma_multiply(0.2);
    let spots = |list: &[(f32, f32)]| list.iter().map(|(x, y)| to(*x, *y)).collect::<Vec<Pos2>>();
    match op {
        Op::L(points) => path(painter, spots(points), stroke),
        Op::P(points) => {
            painter.add(Shape::convex_polygon(spots(points), tone, stroke));
        }
        Op::C(x, y, r) => {
            painter.circle(to(x, y), r * scale, tone, stroke);
        }
        Op::R(x, y, w, h, r) => {
            painter.rect(Rect::from_min_max(to(x, y), to(x + w, y + h)), r * scale, tone, stroke, StrokeKind::Middle);
        }
        Op::A(x, y, r, from, until) => {
            let turn = (0..=18).map(|i| (from + (until - from) * i as f32 / 18.0).to_radians());
            path(painter, turn.map(|a| to(x + r * a.cos(), y + r * a.sin())).collect(), stroke);
        }
        Op::D(x, y, r) => {
            painter.circle_filled(to(x, y), r * scale, stroke.color);
        }
    }
}

pub fn draw(painter: &Painter, center: Pos2, icon: Icon, size: f32, color: Color32) {
    let scale = size / 16.0;
    let origin = center - Vec2::splat(size / 2.0);
    let to = |x: f32, y: f32| origin + vec2(x, y) * scale;
    for op in ops(icon) {
        stamp(painter, op, &to, scale, Stroke::new(WEIGHT, color));
    }
}

fn ops(ic: Icon) -> Vec<Op> {
    use Op::*;
    match ic {
        Icon::Search => vec![C(7.0, 7.0, 4.4), L(&[(10.3, 10.3), (13.6, 13.6)])],
        Icon::Plus => vec![L(&[(8.0, 3.0), (8.0, 13.0)]), L(&[(3.0, 8.0), (13.0, 8.0)])],
        Icon::X => vec![L(&[(4.0, 4.0), (12.0, 12.0)]), L(&[(12.0, 4.0), (4.0, 12.0)])],
        Icon::UnfoldAll => vec![L(&[(5.0, 6.0), (8.0, 3.2), (11.0, 6.0)]), L(&[(5.0, 10.0), (8.0, 12.8), (11.0, 10.0)])],
        Icon::Tune => vec![L(&[(2.0, 4.75), (8.3, 4.75)]), C(10.3, 4.75, 1.9), L(&[(12.3, 4.75), (14.0, 4.75)]), L(&[(2.0, 11.25), (3.7, 11.25)]), C(5.7, 11.25, 1.9), L(&[(7.7, 11.25), (14.0, 11.25)])],
        Icon::Monitor => vec![R(1.75, 2.5, 12.5, 8.5, 1.6), L(&[(8.0, 11.0), (8.0, 13.6)]), L(&[(5.2, 13.6), (10.8, 13.6)])],
        Icon::Rack => vec![R(2.0, 2.25, 12.0, 4.9, 1.3), R(2.0, 8.85, 12.0, 4.9, 1.3), D(4.8, 4.7, 0.85), D(4.8, 11.3, 0.85), L(&[(8.5, 4.7), (11.4, 4.7)]), L(&[(8.5, 11.3), (11.4, 11.3)])],
        Icon::UserRound => vec![C(8.0, 5.2, 2.75), A(8.0, 14.6, 5.4, 202.0, 338.0)],
        Icon::Key => vec![C(5.2, 10.8, 2.9), L(&[(7.4, 8.6), (13.2, 2.8)]), L(&[(10.8, 5.2), (13.1, 7.5)])],
        Icon::Display => vec![L(&[(2.2, 6.0), (2.2, 2.9), (5.6, 2.9)]), L(&[(10.4, 2.9), (13.8, 2.9), (13.8, 6.0)]), L(&[(13.8, 10.0), (13.8, 13.1), (10.4, 13.1)]), L(&[(5.6, 13.1), (2.2, 13.1), (2.2, 10.0)]), R(5.4, 5.9, 5.2, 4.2, 0.8)],
        Icon::HardDrive => vec![L(&[(2.2, 9.0), (4.2, 3.0), (11.8, 3.0), (13.8, 9.0)]), R(2.0, 9.0, 12.0, 4.4, 1.2), D(11.3, 11.2, 0.85)],
        Icon::Link => vec![R(1.6, 5.6, 4.6, 4.8, 1.3), R(9.8, 5.6, 4.6, 4.8, 1.3), L(&[(6.4, 8.0), (9.6, 8.0)])],
        Icon::Network => vec![L(&[(2.4, 13.6), (2.4, 5.6), (8.0, 2.4), (13.6, 5.6), (13.6, 13.6)]), L(&[(5.6, 13.6), (5.6, 8.0), (10.4, 8.0), (10.4, 13.6)])],
        Icon::Shield => vec![P(&[(8.0, 1.8), (13.2, 3.7), (13.2, 8.0), (11.5, 11.4), (8.0, 14.2), (4.5, 11.4), (2.8, 8.0), (2.8, 3.7)])],
        Icon::Play => vec![P(&[(4.8, 3.0), (12.8, 8.0), (4.8, 13.0)])],
        Icon::Ellipsis => vec![D(3.4, 8.0, 1.15), D(8.0, 8.0, 1.15), D(12.6, 8.0, 1.15)],
        Icon::Star => vec![L(&[(8.0, 2.0), (9.8, 6.0), (14.1, 6.4), (10.9, 9.3), (11.8, 13.6), (8.0, 11.4), (4.2, 13.6), (5.1, 9.3), (1.9, 6.4), (6.2, 6.0), (8.0, 2.0)])],
        Icon::Folder => vec![L(FOLDER)],
        Icon::Download => vec![L(&[(8.0, 2.2), (8.0, 9.6)]), L(&[(4.8, 6.6), (8.0, 9.8), (11.2, 6.6)]), L(&[(2.4, 10.6), (2.4, 13.4), (13.6, 13.4), (13.6, 10.6)])],
        Icon::History => vec![C(8.0, 8.0, 5.8), L(&[(8.0, 4.7), (8.0, 8.0), (10.4, 9.5)])],
        Icon::List => vec![D(3.0, 4.0, 0.95), D(3.0, 8.0, 0.95), D(3.0, 12.0, 0.95), L(&[(6.2, 4.0), (13.6, 4.0)]), L(&[(6.2, 8.0), (13.6, 8.0)]), L(&[(6.2, 12.0), (13.6, 12.0)])],
        Icon::PanelLeft => vec![R(1.9, 2.9, 12.2, 10.2, 1.7), L(&[(6.2, 3.0), (6.2, 13.0)])],
        Icon::Pencil => vec![L(&[(2.8, 13.2), (3.5, 10.2), (10.9, 2.8), (13.2, 5.1), (5.8, 12.5), (2.8, 13.2)])],
        Icon::Unplug => vec![A(8.0, 8.8, 5.2, -55.0, 235.0), L(&[(8.0, 2.2), (8.0, 7.8)])],
        Icon::Copy => vec![R(5.4, 5.4, 8.2, 8.2, 1.4), L(&[(3.4, 10.6), (2.4, 9.8), (2.4, 3.2), (3.2, 2.4), (9.8, 2.4), (10.6, 3.4)])],
        Icon::Check => vec![L(&[(3.2, 8.4), (6.5, 11.7), (12.8, 4.6)])],
        Icon::Maximize => vec![L(&[(9.4, 2.6), (13.4, 2.6), (13.4, 6.6)]), L(&[(6.6, 13.4), (2.6, 13.4), (2.6, 9.4)]), L(&[(13.2, 2.8), (9.2, 6.8)]), L(&[(2.8, 13.2), (6.8, 9.2)])],
        Icon::PictureInPicture => vec![L(&[(7.0, 3.0), (2.4, 3.0), (2.4, 13.4), (12.8, 13.4), (12.8, 9.2)]), L(&[(9.4, 2.4), (13.6, 2.4), (13.6, 6.6)]), L(&[(13.4, 2.6), (7.8, 8.2)])],
        Icon::Keyboard => vec![R(1.6, 4.0, 12.8, 8.2, 1.4), L(&[(5.0, 9.7), (11.0, 9.7)]), D(4.6, 6.8, 0.75), D(7.0, 6.8, 0.75), D(9.2, 6.8, 0.75), D(11.4, 6.8, 0.75)],
        Icon::Trash => vec![L(&[(2.8, 4.2), (13.2, 4.2)]), L(&[(6.0, 4.2), (6.5, 2.3), (9.5, 2.3), (10.0, 4.2)]), P(&[(4.0, 4.2), (12.0, 4.2), (11.2, 13.7), (4.8, 13.7)])],
        Icon::Upload => vec![L(&[(8.0, 9.8), (8.0, 2.4)]), L(&[(4.8, 5.4), (8.0, 2.2), (11.2, 5.4)]), L(&[(2.4, 10.6), (2.4, 13.4), (13.6, 13.4), (13.6, 10.6)])],
        Icon::TriangleAlert => vec![P(&[(8.0, 2.2), (14.4, 13.4), (1.6, 13.4)]), L(&[(8.0, 6.4), (8.0, 9.4)]), D(8.0, 11.4, 0.8)],
        Icon::CircleAlert => vec![C(8.0, 8.0, 5.9), L(&[(8.0, 4.9), (8.0, 8.5)]), D(8.0, 10.9, 0.8)],
        Icon::RefreshCw => vec![A(8.0, 8.0, 5.2, -50.0, 230.0), L(&[(11.6, 1.3), (11.4, 4.2), (8.5, 4.3)])],
        Icon::FolderPlus => vec![L(FOLDER), L(&[(8.0, 7.0), (8.0, 11.0)]), L(&[(6.0, 9.0), (10.0, 9.0)])],
        Icon::FoldAll => vec![L(&[(5.0, 3.0), (8.0, 5.8), (11.0, 3.0)]), L(&[(5.0, 13.0), (8.0, 10.2), (11.0, 13.0)])],
        Icon::ArrowUp => vec![L(&[(8.0, 13.0), (8.0, 3.2)]), L(&[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)])],
        Icon::ArrowDown => vec![L(&[(8.0, 3.0), (8.0, 12.8)]), L(&[(4.0, 9.0), (8.0, 13.0), (12.0, 9.0)])],
        Icon::Minimize => vec![L(&[(9.2, 2.8), (9.2, 6.8), (13.2, 6.8)]), L(&[(6.8, 13.2), (6.8, 9.2), (2.8, 9.2)]), L(&[(9.4, 6.6), (13.4, 2.6)]), L(&[(6.6, 9.4), (2.6, 13.4)])],
    }
}
