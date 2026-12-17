use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Key, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use harbor_core::model::*;

use crate::app::Cmd;
use crate::icons::Icon;
use crate::kit::{self, Look};
use crate::marks;
use crate::places::{LIBRARY, Place};
use crate::tabs::Status;
use crate::theme::{BODY, CODE, Face, MOTION, RADIUS, SMALL, Theme, font};

const ROW: f32 = 30.0;
const INDENT: f32 = 16.0;
const EDGE: f32 = 10.0;
const PINNED: usize = 3;

pub struct Tree<'a> {
    pub th: &'a Theme,
    pub lib: &'a Library,
    pub selected: Option<NodeId>,
    pub active: Option<NodeId>,
    pub place: Option<Place>,
    pub focused: bool,
    pub query: &'a str,
    pub status: &'a dyn Fn(NodeId) -> Option<Status>,
    pub cmds: &'a mut Vec<Cmd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Branch,
    Flat,
    Pinned,
}

#[derive(Clone, Copy)]
struct Entry {
    id: NodeId,
    depth: usize,
    kind: Kind,
    group: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Drop {
    Before,
    Into,
    After,
}

fn walk(nodes: &[Node], depth: usize, out: &mut Vec<Entry>) {
    for node in nodes {
        out.push(Entry { id: node.id, depth, kind: Kind::Branch, group: node.is_group() });
        let open = node.as_group().is_some_and(|g| g.expanded);
        if open {
            walk(node.children(), depth + 1, out);
        }
    }
}

fn flat(id: NodeId) -> Entry {
    Entry { id, depth: 0, kind: Kind::Flat, group: false }
}

pub fn matches(lib: &Library, query: &str) -> Vec<NodeId> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let hit = |node: &&Node| {
        let host = node.as_server().map(Server::address).unwrap_or_default();
        let hay = format!("{} {host} {} {}", node.label(), node.notes, lib.location(node.id)).to_lowercase();

        words.iter().all(|w| hay.contains(w))
    };

    lib.servers().into_iter().filter(hit).map(|n| n.id).collect()
}

fn over_action(ui: &Ui, rect: Rect) -> bool {
    ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| p.x > rect.right() - 28.0)
}

impl Tree<'_> {
    pub fn show(&mut self, ui: &mut Ui, keyboard: bool) {
        let query = self.query;
        ui.spacing_mut().item_spacing.y = 0.0;
        if !query.is_empty() {
            self.results(ui, query);

            return;
        }

        self.library(ui);
        if self.lib.nodes.is_empty() {
            self.empty_space(ui);

            return;
        }

        self.divider(ui);
        self.servers_caption(ui);
        let mut rows = Vec::new();
        walk(&self.lib.nodes, 0, &mut rows);
        let moved = if keyboard { self.arrows(ui, &rows) } else { None };
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut tops = Vec::with_capacity(rows.len());
            for entry in &rows {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                tops.push(rect.top());
                if moved == Some(entry.id) {
                    ui.scroll_to_rect(rect.expand2(vec2(0.0, ROW * 2.0)), None);
                }

                if ui.is_rect_visible(rect) {
                    self.row(ui, *entry, rect);
                }
            }

            self.empty_space(ui);
            self.pinned(ui, &rows, &tops);
        });
    }

    fn pinned(&mut self, ui: &mut Ui, rows: &[Entry], tops: &[f32]) {
        let clip = ui.clip_rect();
        let mut chain: Vec<Entry> = Vec::new();
        while chain.len() < PINNED {
            let depth = chain.len();
            let line = clip.top() + depth as f32 * ROW;
            let Some(first) = tops.iter().position(|top| top + ROW > line + 0.5) else {
                break;
            };
            let parent = (0..=first).rev().take_while(|i| *i == first || rows[*i].depth >= depth).find(|i| rows[*i].depth == depth && rows[*i].group);
            let Some(idx) = parent.filter(|i| tops[*i] < line - 0.5 && (*i < first || rows[first].group)) else {
                break;
            };
            chain.push(Entry { kind: Kind::Pinned, ..rows[idx] });
        }

        if chain.is_empty() {
            return;
        }

        let bottom = clip.top() + chain.len() as f32 * ROW;
        let shelf = Rect::from_min_max(clip.min, pos2(clip.right(), bottom + 1.0));
        ui.interact(shelf, ui.scope_id().with("shelf"), Sense::click());
        ui.painter().rect_filled(shelf, 0.0, self.th.side);
        ui.painter().hline(shelf.x_range(), bottom + 0.5, Stroke::new(1.0, self.th.line));
        for (idx, entry) in chain.into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(clip.left(), clip.top() + idx as f32 * ROW), vec2(ui.max_rect().width(), ROW));
            self.row(ui, entry, rect);
        }
    }

    fn results(&mut self, ui: &mut Ui, query: &str) {
        let found = matches(self.lib, query);
        egui::ScrollArea::vertical().id_salt("results").auto_shrink(false).show(ui, |ui| {
            let count = match found.len() {
                0 => "No saved server matches".to_string(),
                1 => "1 match".to_string(),
                n => format!("{n} matches"),
            };
            self.caption(ui, &count);
            for id in &found {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                if ui.is_rect_visible(rect) {
                    self.row(ui, flat(*id), rect);
                }
            }

            ui.add_space(if found.is_empty() { 0.0 } else { 6.0 });
            self.direct(ui, query);
        });
    }

    fn direct(&mut self, ui: &mut Ui, query: &str) {
        let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW + 4.0), Sense::hover());
        let rect = full.shrink2(vec2(EDGE, 1.0));
        let resp = ui.interact(rect, egui::Id::unique("direct"), Sense::click());
        ui.painter().rect_filled(rect, RADIUS, kit::fill(self.th, &resp));
        let y = rect.center().y;
        kit::icon(ui.painter(), pos2(rect.left() + 16.0, y), Icon::Play, 16.0, self.th.live);
        let used = kit::line(ui, pos2(rect.left() + 30.0, y), "Connect to ", BODY, Face::Regular, self.th.soft, 90.0);
        kit::line(ui, pos2(rect.left() + 30.0 + used + 3.0, y), query, CODE, Face::Mono, self.th.text, rect.width() - used - 40.0);
        if kit::hand(resp).clicked() {
            self.cmds.push(Cmd::QuickConnect(query.to_string()));
        }
    }

    fn divider(&self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
        ui.painter().hline(rect.x_range().shrink(EDGE + 2.0), rect.top() + 10.5, Stroke::new(1.0, self.th.line));
    }

    fn library(&mut self, ui: &mut Ui) {
        let th = self.th;
        for (place, icon, label, key) in LIBRARY {
            let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let rect = full.shrink2(vec2(EDGE, 1.0));
            let resp = ui.interact(rect, egui::Id::unique(("library", label)), Sense::click());
            let chosen = self.place == Some(place);
            ui.painter().rect_filled(rect, RADIUS, if chosen { th.chosen } else { kit::fill(th, &resp) });
            kit::focus(ui, th, rect, &resp);
            let y = rect.center().y;
            let (face, ink) = if chosen { (Face::Medium, th.text) } else { (Face::Regular, th.soft) };
            kit::icon(ui.painter(), pos2(rect.left() + 18.0, y), icon, 16.0, if chosen { th.live } else { th.dim });
            kit::line(ui, pos2(rect.left() + 36.0, y), label, BODY, face, ink, rect.width() - 110.0);
            if resp.hovered() {
                kit::line_right(ui, pos2(rect.right() - 10.0, y), &kit::chord(key), 11.0, Face::Mono, th.dim, 70.0);
            }

            if !resp.hovered() && place != Place::Recent {
                self.count(ui, rect, &place.servers(self.lib));
            }

            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, chosen, label));
            if kit::hand(resp).clicked() {
                self.cmds.push(Cmd::Go(place));
            }
        }
    }

    fn count(&self, ui: &Ui, rect: Rect, servers: &[&Node]) {
        let live = servers.iter().filter(|n| (self.status)(n.id) == Some(Status::Connected)).count();
        let right = pos2(rect.right() - 10.0, rect.center().y);
        let total = if live > 0 { format!(" of {}", servers.len()) } else { servers.len().to_string() };
        let used = kit::line_right(ui, right, &total, SMALL, Face::Regular, self.th.faint, 60.0);
        if live > 0 {
            kit::line_right(ui, right - vec2(used, 0.0), &live.to_string(), SMALL, Face::Medium, self.th.live, 40.0);
        }
    }

    fn caption(&self, ui: &mut Ui, label: &str) -> Rect {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        kit::line(ui, pos2(rect.left() + EDGE + 10.0, rect.bottom() - 14.0), label, SMALL, Face::Medium, self.th.dim, rect.width() - 70.0);

        rect
    }

    fn servers_caption(&mut self, ui: &mut Ui) {
        let rect = self.caption(ui, "Servers");
        let some_open = self.lib.nodes.iter().any(|n| n.as_group().is_some_and(|g| g.expanded));
        let has_groups = self.lib.nodes.iter().any(Node::is_group);
        if !has_groups || !ui.rect_contains_pointer(ui.max_rect()) {
            return;
        }

        let place = Rect::from_center_size(pos2(rect.right() - EDGE - 14.0, rect.bottom() - 14.0), vec2(22.0, 22.0));
        let (ic, tip) = if some_open { (Icon::FoldAll, "Collapse all groups") } else { (Icon::UnfoldAll, "Expand all groups") };
        if kit::at(ui, place, |ui| kit::small_button(ui, self.th, ic, tip)).clicked() {
            self.cmds.push(Cmd::Unfold(!some_open));
        }
    }

    fn arrows(&mut self, ui: &Ui, rows: &[Entry]) -> Option<NodeId> {
        let (up, down, enter, left, right) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
        let at = rows.iter().position(|r| Some(r.id) == self.selected);
        let next = match (at, up, down) {
            (Some(idx), true, _) => idx.checked_sub(1),
            (Some(idx), _, true) => Some(idx + 1),
            (None, _, true) => Some(0),
            _ => None,
        };
        let moved = next.and_then(|idx| rows.get(idx)).map(|r| r.id);
        if moved.is_some() {
            self.cmds.push(Cmd::Select(moved));
        }

        let node = at.or((rows.len() == 1).then_some(0)).and_then(|idx| self.lib.get(rows[idx].id));
        let Some(node) = node else {
            return moved;
        };
        match node.as_group() {
            Some(group) if enter || (left && group.expanded) || (right && !group.expanded) => self.cmds.push(Cmd::Toggle(node.id)),
            None if enter => self.cmds.push(Cmd::Connect(node.id)),
            _ => {}
        }

        moved
    }

    fn row(&mut self, ui: &mut Ui, entry: Entry, full: Rect) {
        let Some(node) = self.lib.get(entry.id) else {
            return;
        };
        let rect = full.shrink2(vec2(EDGE, 0.0));
        let id = egui::Id::unique(("node", entry.id, entry.kind));
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let status = (self.status)(entry.id);
        let showing = self.active == Some(entry.id);
        let chosen = self.selected == Some(entry.id) || showing;
        let over = kit::under(ui, rect, &resp) && ui.ctx().dragged_id().is_none();
        let warm = ui.ctx().animate_bool_with_time(id.with("over"), over, MOTION);
        let bg = match (chosen, resp.is_pointer_button_down_on()) {
            (true, _) if self.focused || showing => self.th.chosen,
            (true, _) => kit::veil(self.th, 1.0, false),
            (_, down) => kit::veil(self.th, warm, down),
        };
        ui.painter().rect_filled(rect, RADIUS, bg);
        kit::focus(ui, self.th, rect, &resp);
        self.gestures(ui, node, rect, entry, &resp, status);
        let busy = self.action(ui, node, rect, id, status, over);
        self.paint(ui, node, rect, entry, status, busy);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, node.label()));
        resp.context_menu(|ui| menu(ui, self.th, node, status, self.cmds));
        let address = node.as_server().map(Server::address).unwrap_or_default();
        let about = [address, node.notes.clone()].into_iter().filter(|s| !s.is_empty() && s != node.label()).collect::<Vec<_>>().join("\n");
        if !about.is_empty() && !over_action(ui, rect) {
            resp.on_hover_text(about);
        }
    }

    fn action(&mut self, ui: &mut Ui, node: &Node, rect: Rect, id: egui::Id, status: Option<Status>, over: bool) -> bool {
        let place = Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(22.0, 22.0));
        let resp = ui.interact(place, id.with("action"), Sense::CLICK);
        let open = node.is_group() && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        if !over && !open {
            return false;
        }

        let (glyph, tip, cmd) = match (node.is_group(), status) {
            (true, _) => (Icon::Plus, "Add to this group", None),
            (_, None) => (Icon::Play, "Connect", Some(Cmd::Connect(node.id))),
            (_, Some(status)) if status.over() => (Icon::RefreshCw, "Connect again", Some(Cmd::Connect(node.id))),
            _ => (Icon::Unplug, "Disconnect", Some(Cmd::DisconnectNode(node.id))),
        };
        ui.painter().rect_filled(place, RADIUS, if open { kit::veil(self.th, 1.0, false) } else { kit::fill(self.th, &resp) });
        let tint = match (resp.hovered(), glyph) {
            (true, Icon::Play) => self.th.live,
            (true, _) => self.th.text,
            _ => self.th.dim,
        };
        kit::icon(ui.painter(), place.center(), glyph, 14.0, tint);
        if node.is_group() {
            egui::Popup::menu(&resp).show(|ui| add_items(ui, self.th, Some(node.id), self.cmds));
        }

        let hit = kit::hand(resp).on_hover_text(tip).clicked();
        self.cmds.extend(cmd.filter(|_| hit));

        true
    }

    fn paint(&self, ui: &Ui, node: &Node, rect: Rect, entry: Entry, status: Option<Status>, busy: bool) {
        let th = self.th;
        let y = rect.center().y;
        for level in 0..entry.depth {
            let x = (rect.left() + 16.0 + level as f32 * INDENT).floor() + 0.5;
            ui.painter().vline(x, rect.y_range(), Stroke::new(1.0, th.line));
        }

        let x = rect.left() + 16.0 + entry.depth as f32 * INDENT;
        let left = pos2(x + 14.0, y);
        let room = rect.right() - left.x - 32.0;
        if let Some(group) = node.as_group() {
            marks::chevron(ui, pos2(x, y), egui::Id::unique(("fold", node.id)), group.expanded, th.dim);
            kit::line(ui, left, node.label(), BODY, Face::Medium, th.text, room);
            if !busy {
                self.count(ui, rect, &self.lib.servers_in(node.id));
            }

            return;
        }

        marks::status(ui, th, pos2(x, y), status);
        let live = status == Some(Status::Connected);
        let chosen = self.selected == Some(node.id) || self.active == Some(node.id);
        let used = self.name(ui, left, node.label(), live, chosen || live, room);
        let space = rect.right() - 10.0 - left.x - used - 16.0;
        if busy || entry.kind != Kind::Flat || space < 40.0 {
            return;
        }

        kit::line_right(ui, pos2(rect.right() - 10.0, y), &self.lib.location(node.id), SMALL, Face::Regular, th.faint, space);
    }

    fn name(&self, ui: &Ui, left: Pos2, label: &str, live: bool, bright: bool, room: f32) -> f32 {
        let th = self.th;
        let face = if live { Face::Medium } else { Face::Regular };
        let color = if bright { th.text } else { th.soft };
        let word = self.query.split_whitespace().next().unwrap_or_default().to_lowercase();
        let hit = label.to_lowercase().find(&word).filter(|_| !word.is_empty() && label.is_ascii());
        let Some(start) = hit else {
            return kit::line(ui, left, label, BODY, face, color, room);
        };
        let plain = TextFormat::simple(font(BODY, face), color);
        let found = TextFormat { underline: Stroke::new(1.0, th.dim), ..TextFormat::simple(font(BODY, Face::Medium), th.text) };
        let end = start + word.len();
        let mut job = LayoutJob { wrap: TextWrapping::truncate_at_width(room.max(1.0)), ..Default::default() };
        job.append(&label[..start], 0.0, plain.clone());
        job.append(&label[start..end], 0.0, found);
        job.append(&label[end..], 0.0, plain);
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let width = g.size().x;
        ui.painter().galley(pos2(left.x, left.y - g.size().y / 2.0), g, color);

        width
    }

    fn gestures(&mut self, ui: &mut Ui, node: &Node, rect: Rect, entry: Entry, resp: &Response, status: Option<Status>) {
        let pos = resp.interact_pointer_pos().unwrap_or(Pos2::ZERO);
        let on_arrow = node.is_group() && pos.x < rect.left() + 26.0 + entry.depth as f32 * INDENT;
        if resp.clicked() {
            self.cmds.push(Cmd::Select(Some(node.id)));
        }

        if resp.secondary_clicked() {
            self.cmds.push(Cmd::Mark(node.id));
        }

        let toggle = node.is_group() && (resp.double_clicked() || (resp.clicked() && on_arrow));
        if toggle && !(resp.double_clicked() && on_arrow) {
            self.cmds.push(Cmd::Toggle(node.id));
        }

        if !node.is_group() && (resp.double_clicked() || (resp.clicked() && status.is_some())) {
            self.cmds.push(Cmd::Connect(node.id));
        }

        if entry.kind != Kind::Branch {
            return;
        }

        resp.dnd_set_drag_payload(node.id);
        if resp.dragged() {
            self.ghost(ui, node);
        }

        let Some(dragged) = resp.dnd_hover_payload::<NodeId>() else {
            return;
        };
        let spot = self.spot(ui, node, rect);
        if *dragged == node.id {
            return;
        }

        self.mark(ui, rect, spot);
        if resp.dnd_release_payload::<NodeId>().is_some() {
            self.drop(*dragged, node, spot);
        }
    }

    fn ghost(&self, ui: &Ui, node: &Node) {
        let Some(pos) = ui.ctx().pointer_interact_pos() else {
            return;
        };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("ghost")));
        let g = painter.layout_no_wrap(node.label().to_string(), font(BODY, Face::Medium), self.th.text);
        let rect = Rect::from_min_size(pos + vec2(12.0, 4.0), g.size() + vec2(18.0, 8.0));
        painter.rect(rect, RADIUS, self.th.raised, Stroke::new(1.0, self.th.edge), egui::StrokeKind::Inside);
        painter.galley(rect.min + vec2(9.0, 4.0), g, self.th.text);
    }

    fn spot(&self, ui: &Ui, node: &Node, rect: Rect) -> Drop {
        let y = ui.ctx().pointer_interact_pos().map_or(0.5, |p| (p.y - rect.top()) / rect.height());
        match (node.is_group(), y) {
            (true, 0.25..=1.0) => Drop::Into,
            (_, ..0.5) => Drop::Before,
            _ => Drop::After,
        }
    }

    fn mark(&self, ui: &Ui, rect: Rect, spot: Drop) {
        let stroke = Stroke::new(2.0, self.th.live);
        match spot {
            Drop::Into => ui.painter().rect_stroke(rect, RADIUS, stroke, egui::StrokeKind::Inside),
            Drop::Before => ui.painter().hline(rect.x_range(), rect.top(), stroke),
            Drop::After => ui.painter().hline(rect.x_range(), rect.bottom(), stroke),
        };
    }

    fn drop(&mut self, id: NodeId, onto: &Node, spot: Drop) {
        let parent = self.lib.parent(onto.id);
        let after = || {
            let list = self.lib.children(parent);
            let idx = list.iter().position(|n| n.id == onto.id)?;

            list.get(idx + 1).map(|n| n.id)
        };
        self.cmds.push(match spot {
            Drop::Into => Cmd::Move { id, parent: Some(onto.id), before: None },
            Drop::Before => Cmd::Move { id, parent, before: Some(onto.id) },
            Drop::After => Cmd::Move { id, parent, before: after() },
        });
    }

    fn empty_space(&mut self, ui: &mut Ui) {
        let size = vec2(ui.available_width(), ui.available_height().max(40.0));
        let (_, resp) = ui.allocate_exact_size(size, Sense::click());
        if resp.clicked() {
            self.cmds.push(Cmd::Select(None));
        }

        if let Some(id) = resp.dnd_release_payload::<NodeId>() {
            self.cmds.push(Cmd::Move { id: *id, parent: None, before: None });
        }

        resp.context_menu(|ui| add_items(ui, self.th, None, self.cmds));
    }
}

pub fn add_items(ui: &mut Ui, th: &Theme, parent: Option<NodeId>, cmds: &mut Vec<Cmd>) {
    if kit::menu_item(ui, th, Some(Icon::Monitor), "New server", &kit::chord("N"), Look::Plain) {
        cmds.push(Cmd::NewServer(parent));
    }

    if kit::menu_item(ui, th, Some(Icon::FolderPlus), "New group", &kit::chord("G"), Look::Plain) {
        cmds.push(Cmd::NewGroup(parent));
    }

    if kit::menu_item(ui, th, Some(Icon::Download), "Import .rdg or .rdp files", &kit::chord("O"), Look::Plain) {
        cmds.push(Cmd::PickImport(parent));
    }
}

pub fn menu(ui: &mut Ui, th: &Theme, node: &Node, status: Option<Status>, cmds: &mut Vec<Cmd>) {
    let id = node.id;
    let mut item = |ui: &mut Ui, ic: Icon, label: &str, keys: &str, look: Look, cmd: Cmd| {
        if kit::menu_item(ui, th, Some(ic), label, keys, look) {
            cmds.push(cmd);
        }
    };
    if let Some(server) = node.as_server() {
        let open = status.is_some_and(|s| !s.over());
        item(ui, Icon::Play, if open { "Show session" } else { "Connect" }, "Enter", Look::Plain, Cmd::Connect(id));
        item(ui, Icon::UserRound, "Connect as another user", "", Look::Plain, Cmd::ConnectAs(id));
        match status {
            Some(status) if status.over() => item(ui, Icon::X, "Close tab", "", Look::Plain, Cmd::DisconnectNode(id)),
            Some(_) => item(ui, Icon::Unplug, "Disconnect", "", Look::Plain, Cmd::DisconnectNode(id)),
            None => {}
        }

        kit::menu_rule(ui, th);
        item(ui, Icon::Star, if server.favorite { "Remove from favorites" } else { "Add to favorites" }, &kit::chord("D"), Look::Plain, Cmd::Favorite(id));
        item(ui, Icon::Copy, "Copy address", &kit::chord("C"), Look::Plain, Cmd::CopyAddress(id));
    }

    if node.is_group() {
        item(ui, Icon::Play, "Connect all", "", Look::Plain, Cmd::ConnectAll(id));
        item(ui, Icon::Unplug, "Disconnect all", "", Look::Plain, Cmd::DisconnectNode(id));
        kit::menu_rule(ui, th);
        item(ui, Icon::Monitor, "New server here", "", Look::Plain, Cmd::NewServer(Some(id)));
        item(ui, Icon::FolderPlus, "New group here", "", Look::Plain, Cmd::NewGroup(Some(id)));
        item(ui, Icon::Download, "Import into this group", "", Look::Plain, Cmd::PickImport(Some(id)));
        item(ui, Icon::List, "Sort by name", "", Look::Plain, Cmd::Sort(id));
    }

    kit::menu_rule(ui, th);
    item(ui, Icon::Pencil, "Edit", &kit::chord("E"), Look::Plain, Cmd::Edit(id));
    item(ui, Icon::Copy, "Duplicate", "", Look::Plain, Cmd::Duplicate(id));
    item(ui, Icon::Trash, "Delete", "Delete", Look::Danger, Cmd::Delete(id));
}
