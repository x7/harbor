use chrono::{DateTime, Local, Utc};
use egui::{Key, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use harbor_core::model::*;

use crate::app::Cmd;
use crate::icons::Icon;
use crate::kit::{self, Look};
use crate::art;
use crate::marks;
use crate::places::Place;
use crate::tabs::{Status, Tab};
use crate::theme::{BODY, CODE, Face, HEADING, MOTION, RADIUS, SMALL, Theme, font};
use crate::tree;

const TALL: f32 = 52.0;
const SHORT: f32 = 34.0;
const HEAD: f32 = 32.0;
const EDGE: f32 = 28.0;
const TOP: f32 = 68.0;
const LABEL: f32 = 32.0;
const SECTION: f32 = 42.0;
const STATUS: f32 = 34.0;
const INSET: f32 = 32.0;

pub struct Overview<'a> {
    pub th: &'a Theme,
    pub lib: &'a Library,
    pub place: Place,
    pub selected: Option<NodeId>,
    pub tabs: &'a mut [Tab],
    pub previews: bool,
    pub compact: bool,
    pub keyboard: bool,
    pub toggle: Option<bool>,
    pub cmds: &'a mut Vec<Cmd>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Name,
    Address,
    User,
    Group,
    Last,
}

struct Cell {
    column: Column,
    x: f32,
    width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sorting {
    by: Column,
    down: bool,
}

impl Column {
    fn title(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Address => "Address",
            Column::User => "User",
            Column::Group => "Group",
            Column::Last => "Last session",
        }
    }
}

pub fn ago(at: DateTime<Utc>) -> String {
    let mins = (Utc::now() - at).num_minutes();
    match mins {
        ..1 => "Just now".into(),
        1..60 => format!("{mins} min ago"),
        60..1440 => format!("{} h ago", mins / 60),
        1440..10080 => format!("{} d ago", mins / 1440),
        _ => at.with_timezone(&Local).format("%-d %b %Y").to_string(),
    }
}

impl Overview<'_> {
    fn status(&self, id: NodeId) -> Option<Status> {
        self.tabs.iter().find(|t| t.node == Some(id)).map(Tab::status)
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let lib = self.lib;
        let servers = self.place.servers(lib);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        self.header(ui, &servers);
        if servers.is_empty() {
            self.empty(ui);

            return;
        }

        let area = ui.available_rect_before_wrap();
        let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - STATUS), area.max);
        self.footer(ui, foot, &servers);
        kit::at(ui, Rect::from_min_max(area.min, foot.right_top()), |ui| self.list(ui, servers));
    }

    fn header(&mut self, ui: &mut Ui, servers: &[&Node]) {
        let th = self.th;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TOP), Sense::hover());
        let mut x = bar.left() + EDGE;
        let y = bar.center().y + 2.0;
        if let Some(open) = self.toggle {
            let spot = Rect::from_center_size(pos2(bar.left() + 27.0, y), vec2(kit::SQUARE, kit::SQUARE));
            let tip = if open { "Hide the sidebar" } else { "Show the sidebar" };
            if kit::at(ui, spot, |ui| kit::icon_button(ui, th, Icon::PanelLeft, &format!("{tip}  {}", kit::chord("B")))).clicked() {
                self.cmds.push(Cmd::Sidebar);
            }

            x = spot.right() + 10.0;
        }

        let room = (bar.right() - x - if self.place.group().is_some() { 220.0 } else { 70.0 }).max(80.0);
        self.path(ui, pos2(x, y), room);
        let tools = Rect::from_min_max(pos2(bar.right() - 260.0, bar.top() + 4.0), pos2(bar.right() - EDGE + 6.0, bar.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(tools).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| self.tools(ui, servers));
    }

    fn footer(&mut self, ui: &mut Ui, bar: Rect, servers: &[&Node]) {
        let th = self.th;
        ui.painter().hline(bar.x_range().shrink(1.0), bar.top() + 0.5, Stroke::new(1.0, th.line));
        let y = bar.center().y;
        let total = if servers.len() == 1 { "1 server".to_string() } else { format!("{} servers", servers.len()) };
        let x = bar.left() + EDGE;
        let used = kit::line(ui, pos2(x, y), &total, SMALL, Face::Regular, th.dim, 120.0);
        let live = servers.iter().filter(|n| self.status(n.id) == Some(Status::Connected)).count();
        if live > 0 {
            marks::status(ui, th, pos2(x + used + 20.0, y), Some(Status::Connected));
            kit::line(ui, pos2(x + used + 31.0, y), &format!("{live} connected"), SMALL, Face::Regular, th.dim, 120.0);
        }

        if bar.width() < 620.0 {
            return;
        }

        let hints = match self.selected.is_some() {
            true => [("Enter".to_string(), "Connect"), (kit::chord("E"), "Edit"), (kit::chord("D"), "Favorite")],
            false => [(kit::chord("K"), "Find"), (kit::chord("N"), "New server"), (kit::chord("O"), "Import")],
        };
        let mut x = bar.right() - EDGE;
        for (keys, label) in hints.iter().rev() {
            x -= kit::line_right(ui, pos2(x, y), label, SMALL, Face::Regular, th.dim, 120.0) + 8.0;
            x -= kit::line_right(ui, pos2(x, y), keys, 11.0, Face::Mono, th.soft, 120.0) + 20.0;
        }
    }

    fn path(&mut self, ui: &mut Ui, left: egui::Pos2, room: f32) {
        let th = self.th;
        let Some(group) = self.place.group() else {
            kit::line(ui, left, self.place.title(), HEADING, Face::Bold, th.text, room);

            return;
        };
        let mut chain = vec![group];
        while let Some(up) = chain.last().and_then(|id| self.lib.parent(*id)) {
            chain.push(up);
        }

        let mut x = left.x;
        for id in chain.iter().rev().filter(|id| **id != group) {
            let label = self.lib.get(*id).map_or("", |n| n.label());
            let g = kit::elided(ui, label, HEADING, Face::Regular, th.dim, 180.0);
            let rect = Rect::from_min_size(pos2(x, left.y - g.size().y / 2.0), g.size());
            let resp = kit::hand(ui.interact(rect, egui::Id::unique(("path", *id)), Sense::click()));
            let ink = th.dim.lerp_to_gamma(th.text, kit::warmth(&resp));
            x += kit::line(ui, pos2(x, left.y), label, HEADING, Face::Regular, ink, 180.0) + 8.0;
            x += kit::line(ui, pos2(x, left.y), "/", HEADING, Face::Regular, th.faint, 10.0) + 8.0;
            if resp.clicked() {
                self.cmds.push(Cmd::Select(Some(*id)));
            }
        }

        let name = self.lib.get(group).map_or("", |n| n.label());
        kit::line(ui, pos2(x, left.y), name, HEADING, Face::Bold, th.text, (room - (x - left.x)).max(60.0));
    }

    fn tools(&mut self, ui: &mut Ui, servers: &[&Node]) {
        let th = self.th;
        ui.spacing_mut().item_spacing.x = 6.0;
        if !servers.is_empty() {
            let view = kit::icon_button(ui, th, Icon::Tune, "List options");
            egui::Popup::menu(&view).show(|ui| {
                let tick = |on: bool| on.then_some(Icon::Check);
                if kit::menu_item(ui, th, tick(self.previews), "Live previews", "", Look::Plain) {
                    self.cmds.push(Cmd::Thumbnails(!self.previews));
                }

                if kit::menu_item(ui, th, tick(self.compact), "Compact rows", "", Look::Plain) {
                    self.cmds.push(Cmd::Compact(!self.compact));
                }
            });
        }

        let Some(id) = self.place.group() else {
            return;
        };
        if kit::icon_button(ui, th, Icon::Pencil, "Edit this group").clicked() {
            self.cmds.push(Cmd::Edit(id));
        }

        ui.add_space(4.0);
        if !servers.is_empty() && kit::button_with(ui, th, "Connect all", Some(Icon::Play), Look::Plain, true).clicked() {
            self.cmds.push(Cmd::ConnectAll(id));
        }
    }

    fn empty(&mut self, ui: &mut Ui) {
        let th = self.th;
        let area = ui.available_rect_before_wrap();
        let first = self.lib.servers().is_empty() && matches!(self.place, Place::All);
        let (title, words) = match self.place {
            Place::All => ("Add your first server", "Connect to a remote desktop or import your existing connections."),
            Place::Favorites => ("No favorites yet", "Star the servers you use most from their right-click menu and they'll wait for you here."),
            Place::Recent => ("Nothing recent yet", "Servers you connect to show up here, newest first."),
            Place::Group(_) => ("This group is empty", "Add a server here, or drag one in from the sidebar."),
        };
        let mid = area.center().x.round();
        let drawn = first && area.height() > 440.0;
        let height = if drawn { 410.0 } else { 140.0 };
        let mut y = (area.center().y - height / 2.0 - 30.0).max(area.top() + 8.0).round();
        if drawn {
            art::harbour(ui.painter(), th.dark, pos2(mid, y + 116.0));
            y += 280.0;
        }

        let size = if first { 26.0 } else { HEADING };
        let g = kit::elided(ui, title, size, Face::Bold, th.text, area.width() - 40.0);
        let next = y + g.size().y + 6.0;
        ui.painter().galley(pos2((mid - g.size().x / 2.0).round(), y), g, th.text);
        let mut job = egui::text::LayoutJob::simple(words.into(), font(15.0, Face::Regular), th.dim, (area.width() - 40.0).min(480.0));
        job.halign = egui::Align::Center;
        job.sections[0].format.line_height = Some(23.0);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let below = next + g.size().y + 20.0;
        ui.painter().galley(pos2(mid, next), g, th.dim);
        if matches!(self.place, Place::Favorites | Place::Recent) {
            return;
        }

        self.begin(ui, pos2(mid, below));
    }

    fn begin(&mut self, ui: &mut Ui, top: egui::Pos2) {
        let th = self.th;
        let group = self.place.group();
        let id = ui.scope_id().with("empty actions");
        let wide = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(320.0);
        let spot = Rect::from_min_size(pos2((top.x - wide / 2.0).round(), top.y), vec2(wide + 60.0, 38.0));
        let row = kit::at(ui, spot, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if kit::button_sized(ui, th, "New server", Some(Icon::Plus), Look::Primary, 38.0).clicked() {
                    self.cmds.push(Cmd::NewServer(group));
                }

                if kit::button_sized(ui, th, "Import .rdg or .rdp", Some(Icon::Download), Look::Plain, 38.0).clicked() {
                    self.cmds.push(Cmd::PickImport(group));
                }
            })
        });
        let used = row.response.rect.width();
        ui.data_mut(|d| d.insert_temp(id, used));
        if (used - wide).abs() > 0.5 {
            ui.ctx().request_repaint();
        }
    }

    fn cells(&self, grouped: bool, rect: Rect) -> Vec<Cell> {
        let full = rect.width() - EDGE * 2.0;
        let parts: &[(Column, f32)] = match (self.compact, full > 560.0, grouped) {
            (false, false, _) => &[(Column::Name, 0.68), (Column::Last, 0.32)],
            (true, false, _) => &[(Column::Name, 0.42), (Column::Address, 0.34), (Column::Last, 0.24)],
            (false, true, true) => &[(Column::Name, 0.38), (Column::Group, 0.24), (Column::User, 0.18), (Column::Last, 0.2)],
            (false, true, false) => &[(Column::Name, 0.5), (Column::User, 0.25), (Column::Last, 0.25)],
            (true, true, true) => &[(Column::Name, 0.26), (Column::Address, 0.22), (Column::Group, 0.2), (Column::User, 0.15), (Column::Last, 0.17)],
            (true, true, false) => &[(Column::Name, 0.34), (Column::Address, 0.28), (Column::User, 0.2), (Column::Last, 0.18)],
        };
        let mut x = rect.left() + EDGE;

        parts
            .iter()
            .map(|(column, part)| {
                let cell = Cell { column: *column, x, width: part * full };
                x += cell.width;

                cell
            })
            .collect()
    }

    fn arrows(&mut self, ui: &Ui, order: &[NodeId]) -> Option<NodeId> {
        if !self.keyboard {
            return None;
        }

        let (up, down, enter) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter)));
        let at = order.iter().position(|id| Some(*id) == self.selected);
        if let Some(idx) = at.filter(|_| enter) {
            self.cmds.push(Cmd::Connect(order[idx]));
        }

        let next = match (at, up, down) {
            (Some(idx), true, _) => idx.checked_sub(1),
            (Some(idx), _, true) => Some(idx + 1),
            (None, _, true) => Some(0),
            _ => None,
        };
        let moved = next.and_then(|idx| order.get(idx)).copied();
        self.cmds.extend(moved.map(Cmd::Mark));

        moved
    }

    fn list(&mut self, ui: &mut Ui, mut servers: Vec<&Node>) {
        let live: Vec<&Node> = match self.previews {
            true => servers.iter().copied().filter(|n| self.tabs.iter().any(|t| t.node == Some(n.id) && t.pictured())).collect(),
            false => Vec::new(),
        };
        let key = egui::Id::unique("sorting");
        let sorting = ui.data(|d| d.get_temp::<Option<Sorting>>(key)).flatten();
        self.sort(&mut servers, sorting);
        let group = self.place.group();
        let flat = sorting.is_some() || matches!(self.place, Place::Favorites | Place::Recent);
        let spread = servers.iter().any(|n| self.lib.parent(n.id) != group);
        let cells = self.cells(spread && flat, ui.available_rect_before_wrap());
        let order: Vec<NodeId> = servers.iter().map(|n| n.id).collect();
        let moved = self.arrows(ui, &order);
        let row = if self.compact { SHORT } else { TALL };
        if live.is_empty() {
            self.titles(ui, &cells, sorting, key);
        }

        egui::ScrollArea::vertical().id_salt(("list", self.place.title(), group)).auto_shrink(false).show(ui, |ui| {
            if !live.is_empty() {
                self.previews(ui, &live);
            }

            if !live.is_empty() {
                self.titles(ui, &cells, sorting, key);
            }

            let mut above = group;
            for node in &servers {
                let parent = self.lib.parent(node.id);
                if !flat && parent != above {
                    self.section(ui, parent, group);
                    above = parent;
                }

                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row), Sense::hover());
                if moved == Some(node.id) {
                    ui.scroll_to_rect(rect.expand2(vec2(0.0, row)), None);
                }

                if ui.is_rect_visible(rect) {
                    self.row(ui, node, rect, &cells);
                }
            }

            ui.add_space(12.0);
        });
    }

    fn section(&mut self, ui: &mut Ui, parent: Option<NodeId>, within: Option<NodeId>) {
        let th = self.th;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), SECTION), Sense::hover());
        let Some(node) = parent.and_then(|id| self.lib.get(id)) else {
            return;
        };
        let above = match within.is_some() && self.lib.parent(node.id) == within {
            true => String::new(),
            false => self.lib.location(node.id),
        };
        let mut x = rect.left() + EDGE;
        let y = rect.bottom() - 15.0;
        if !above.is_empty() {
            x += kit::line(ui, pos2(x, y), &format!("{above} / "), SMALL, Face::Regular, th.faint, 300.0);
        }

        let g = kit::elided(ui, node.label(), SMALL, Face::Medium, th.soft, 300.0);
        let spot = Rect::from_min_size(pos2(x, y - g.size().y / 2.0), g.size());
        let resp = kit::hand(ui.interact(spot, egui::Id::unique(("section", node.id)), Sense::click()));
        kit::line(ui, pos2(x, y), node.label(), SMALL, Face::Medium, th.soft.lerp_to_gamma(th.text, kit::warmth(&resp)), 300.0);
        if resp.clicked() {
            self.cmds.push(Cmd::Select(Some(node.id)));
        }
    }

    fn sort(&self, servers: &mut [&Node], sorting: Option<Sorting>) {
        let Some(sorting) = sorting else {
            return;
        };
        match sorting.by {
            Column::Last => servers.sort_by_key(|n| std::cmp::Reverse(n.as_server().and_then(|s| s.last_connected))),
            by => servers.sort_by_cached_key(|n| self.value(n, by).to_lowercase()),
        }

        if sorting.down {
            servers.reverse();
        }
    }

    fn value(&self, node: &Node, column: Column) -> String {
        match column {
            Column::Name => node.label().to_string(),
            Column::Address => node.as_server().map(Server::address).unwrap_or_default(),
            Column::User => self.lib.profile(node.id).logon.username,
            Column::Group => self.lib.location(node.id),
            Column::Last => node.as_server().and_then(|s| s.last_connected).map(ago).unwrap_or_default(),
        }
    }

    fn titles(&self, ui: &mut Ui, cells: &[Cell], sorting: Option<Sorting>, key: egui::Id) {
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD), Sense::hover());
        for cell in cells {
            let x = cell.x + if cell.column == Column::Name { INSET } else { 0.0 };
            let used = self.title(ui, cell.column, pos2(x, head.center().y), cell.width, sorting, key);
            if cell.column == Column::Name && !self.compact {
                self.title(ui, Column::Address, pos2(x + used + 16.0, head.center().y), 120.0, sorting, key);
            }
        }

        ui.painter().hline(head.x_range().shrink(EDGE), head.bottom() - 0.5, Stroke::new(1.0, self.th.line));
    }

    fn title(&self, ui: &mut Ui, column: Column, left: egui::Pos2, room: f32, sorting: Option<Sorting>, key: egui::Id) -> f32 {
        let th = self.th;
        let g = kit::elided(ui, column.title(), SMALL, Face::Medium, th.dim, room);
        let on = sorting.filter(|s| s.by == column);
        let wide = g.size().x + if on.is_some() { 16.0 } else { 0.0 };
        let x = if column == Column::Last { left.x + room - wide } else { left.x };
        let spot = Rect::from_min_size(pos2(x, left.y - HEAD / 2.0), vec2(wide, HEAD));
        let resp = kit::hand(ui.interact(spot.expand2(vec2(6.0, 0.0)), egui::Id::unique(("column", column.title())), Sense::click()));
        let ink = if on.is_some() { th.text } else { th.dim.lerp_to_gamma(th.text, kit::warmth(&resp)) };
        ui.painter().galley_with_override_text_color(pos2(x, left.y - g.size().y / 2.0), g, ink);
        if let Some(on) = on {
            let arrow = if on.down { Icon::ArrowDown } else { Icon::ArrowUp };
            kit::icon(ui.painter(), pos2(spot.right() - 5.0, left.y), arrow, 12.0, th.live);
        }

        if resp.clicked() {
            let next = match on {
                None => Some(Sorting { by: column, down: false }),
                Some(s) if !s.down => Some(Sorting { down: true, ..s }),
                _ => None,
            };
            ui.data_mut(|d| d.insert_temp(key, next));
        }

        wide
    }

    fn state(&self, node: &Node) -> Option<(String, egui::Color32)> {
        let tab = self.tabs.iter().find(|t| t.node == Some(node.id))?;
        let status = tab.status();

        (status != Status::Closed).then(|| (tab.word(), marks::status_color(self.th, status)))
    }

    fn row(&mut self, ui: &mut Ui, node: &Node, rect: Rect, cells: &[Cell]) {
        let th = self.th;
        let resp = ui.interact(rect, egui::Id::unique(("line", node.id)), Sense::click());
        let status = self.status(node.id);
        let chosen = self.selected == Some(node.id);
        let over = kit::under(ui, rect, &resp);
        let warm = ui.ctx().animate_bool_with_time(resp.id.with("over"), over, MOTION);
        let body = rect.shrink2(vec2(EDGE - 12.0, 0.0));
        if chosen {
            ui.painter().rect_filled(body, RADIUS, th.chosen);
        }

        ui.painter().rect_filled(body, RADIUS, kit::veil(th, warm, over && resp.is_pointer_button_down_on()));
        let menu_open = egui::Popup::is_id_open(ui.ctx(), resp.id.with("more"));
        let tools = over || menu_open;
        self.badge(ui, node, pos2(rect.left() + EDGE + 9.0, rect.center().y), status);
        for cell in cells.iter().filter(|c| c.column != Column::Last || !tools) {
            self.cell(ui, node, cell, rect);
        }

        self.clicks(node, &resp, status);
        if tools {
            self.row_tools(ui, node, rect, status, resp.id);
        }
    }

    fn badge(&self, ui: &Ui, node: &Node, center: egui::Pos2, status: Option<Status>) {
        if status.is_some_and(|s| s != Status::Closed) {
            marks::status(ui, self.th, center, status);

            return;
        }

        let starred = node.as_server().is_some_and(|s| s.favorite) && self.place != Place::Favorites;
        kit::icon(ui.painter(), center, if starred { Icon::Star } else { Icon::Monitor }, 16.0, self.th.faint);
    }

    fn cell(&self, ui: &Ui, node: &Node, cell: &Cell, rect: Rect) {
        let th = self.th;
        let y = rect.center().y;
        let room = cell.width - 14.0;
        match cell.column {
            Column::Name if self.compact => {
                kit::line(ui, pos2(cell.x + INSET, y), node.label(), BODY, Face::Medium, th.text, room - INSET);
            }
            Column::Name => {
                let address = self.value(node, Column::Address);
                let lift = if address == node.label() { 0.0 } else { 9.0 };
                kit::line(ui, pos2(cell.x + INSET, y - lift), node.label(), BODY, Face::Medium, th.text, room - INSET);
                if lift > 0.0 {
                    kit::line(ui, pos2(cell.x + INSET, y + 10.0), &address, SMALL, Face::Regular, th.dim, room - INSET);
                }
            }
            Column::Last => {
                let (words, ink) = self.state(node).unwrap_or_else(|| (self.value(node, Column::Last), th.dim));
                kit::line_right(ui, pos2(cell.x + cell.width, y), &words, BODY, Face::Regular, ink, cell.width);
            }
            Column::Address => {
                kit::line(ui, pos2(cell.x, y), &self.value(node, Column::Address), CODE, Face::Mono, th.soft, room);
            }
            column => {
                kit::line(ui, pos2(cell.x, y), &self.value(node, column), BODY, Face::Regular, th.soft, room);
            }
        }
    }

    fn row_tools(&mut self, ui: &mut Ui, node: &Node, rect: Rect, status: Option<Status>, id: egui::Id) {
        let th = self.th;
        let spot = Rect::from_min_max(pos2(rect.right() - 190.0, rect.top()), pos2(rect.right() - EDGE + 4.0, rect.bottom()));
        ui.scope_builder(egui::UiBuilder::new().id_salt(("tools", node.id)).max_rect(spot).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let more = match self.compact {
                true => kit::small_button(ui, th, Icon::Ellipsis, "More"),
                false => kit::icon_button(ui, th, Icon::Ellipsis, "More"),
            };
            egui::Popup::menu(&more).id(id.with("more")).show(|ui| tree::menu(ui, th, node, status, self.cmds));
            let label = if status.is_some_and(|s| !s.over()) { "Show" } else { "Connect" };
            if kit::button_sized(ui, th, label, None, Look::Primary, if self.compact { 26.0 } else { 34.0 }).clicked() {
                self.cmds.push(Cmd::Connect(node.id));
            }
        });
    }

    fn clicks(&mut self, node: &Node, resp: &egui::Response, status: Option<Status>) {
        if resp.clicked() || resp.secondary_clicked() {
            self.cmds.push(Cmd::Mark(node.id));
        }

        if resp.double_clicked() {
            self.cmds.push(Cmd::Connect(node.id));
        }

        resp.context_menu(|ui| tree::menu(ui, self.th, node, status, self.cmds));
    }

    fn previews(&mut self, ui: &mut Ui, servers: &[&Node]) {
        let scale = match self.place.group() {
            Some(id) => self.lib.profile(id).display.thumbnail_scale,
            None => self.lib.defaults.display.thumbnail_scale,
        };
        let full = ui.available_width() - EDGE * 2.0;
        let wish = 220.0 + 70.0 * f32::from(scale.clamp(1, 5) - 1);
        let gap = 16.0;
        let cols = ((full + gap) / (wish + gap)).floor().max(1.0);
        let width = ((full + gap) / cols - gap).min(wish * 1.35).floor();
        let height = (width * self.shape(servers)).round() + LABEL;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD), Sense::hover());
        kit::line(ui, pos2(head.left() + EDGE, head.center().y - 2.0), "Open now", SMALL, Face::Medium, self.th.dim, 120.0);
        let fit = cols as usize;
        let all = servers.len() <= fit || self.unfold(ui, head, servers.len());
        let shown = if all { servers } else { &servers[..fit] };
        for line in shown.chunks(fit) {
            let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), height + 8.0), Sense::hover());
            for (idx, node) in line.iter().enumerate() {
                let corner = pos2(strip.left() + EDGE + idx as f32 * (width + gap), strip.top());
                let rect = Rect::from_min_size(corner, vec2(width, height));
                if ui.is_rect_visible(rect) {
                    self.preview(ui, node, rect);
                }
            }
        }

        ui.add_space(4.0);
    }

    fn unfold(&self, ui: &mut Ui, head: Rect, count: usize) -> bool {
        let key = egui::Id::unique("every preview");
        let open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
        let label = if open { "Show one row".to_string() } else { format!("Show all {count}") };
        let spot = Rect::from_min_max(pos2(head.right() - EDGE - 92.0, head.top() - 2.0), pos2(head.right() - EDGE, head.bottom() - 2.0));
        let resp = kit::hand(ui.interact(spot, key, Sense::click()));
        let ink = self.th.dim.lerp_to_gamma(self.th.text, kit::warmth(&resp));
        kit::line_right(ui, spot.right_center(), &label, SMALL, Face::Medium, ink, spot.width());
        if resp.clicked() {
            ui.data_mut(|d| d.insert_temp(key, !open));
        }

        open
    }

    fn shape(&self, servers: &[&Node]) -> f32 {
        let live = servers.iter().filter_map(|n| self.tabs.iter().find(|t| t.node == Some(n.id))?.session.clone());
        let tallest = live.map(|s| s.borrow().screen()).map(|s| f32::from(s.height) / f32::from(s.width)).reduce(f32::max);

        tallest.unwrap_or(0.5625).clamp(0.5, 0.8)
    }

    fn preview(&mut self, ui: &mut Ui, node: &Node, rect: Rect) {
        let th = self.th;
        let resp = ui.interact(rect, egui::Id::unique(("preview", node.id)), Sense::click());
        let pic = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - LABEL));
        ui.painter().rect_filled(pic, 4.0, th.stage);
        let ppp = ui.ctx().pixels_per_point();
        let room = [(pic.width() * ppp) as usize, (pic.height() * ppp) as usize];
        let Some(tab) = self.tabs.iter_mut().find(|t| t.node == Some(node.id)) else {
            return;
        };
        let status = tab.status();
        let hint = (status != Status::Connected).then(|| tab.word());
        let shot = tab.thumbnail(ui.ctx(), room);
        if let Some(texture) = &shot {
            let size = texture.resolution_vec2();
            let place = Rect::from_center_size(pic.center(), size * (pic.width() / size.x).min(pic.height() / size.y));
            let tint = if status == Status::Connected { egui::Color32::WHITE } else { egui::Color32::from_gray(90) };
            ui.painter().image(texture.id(), place, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }

        if let Some(hint) = hint {
            let ink = egui::Color32::from_gray(205);
            let mut job = egui::text::LayoutJob::simple(hint, font(SMALL, Face::Regular), ink, pic.width() - 32.0);
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 3;
            let g = ui.fonts_mut(|f| f.layout_job(job));
            ui.painter().galley(pos2(pic.center().x, pic.center().y - g.size().y / 2.0), g, ink);
        }

        let edge = match self.selected == Some(node.id) {
            true => Stroke::new(2.0, th.live),
            false => Stroke::new(1.0, th.rim.lerp_to_gamma(th.faint, kit::warmth(&resp))),
        };
        ui.painter().rect_stroke(pic, 4.0, edge, StrokeKind::Outside);
        let y = rect.bottom() - LABEL / 2.0 + 2.0;
        marks::status(ui, th, pos2(rect.left() + 6.0, y), Some(status));
        let used = kit::line(ui, pos2(rect.left() + 18.0, y), node.label(), BODY, Face::Medium, th.text, rect.width() - 20.0);
        let address = node.as_server().map(Server::address).unwrap_or_default();
        let space = rect.width() - used - 34.0;
        if space > 60.0 && address != node.label() {
            kit::line_right(ui, pos2(rect.right() - 2.0, y), &address, SMALL, Face::Regular, th.dim, space);
        }

        self.clicks(node, &resp, Some(status));
    }
}
