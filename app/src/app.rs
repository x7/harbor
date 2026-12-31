use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::{Context, Frame, Key, Modifiers, Panel, Rect, Sense, Stroke, Ui, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};
use harbor_core::hosts::Hosts;
use harbor_core::model::*;
use harbor_core::rdg::{self, Report};
use harbor_core::secrets::Vault;
use harbor_core::store::{Backup, Recovery, Store, write_atomic};
use harbor_engine::{Scancode, Screen};

use crate::dialogs::{self, Saved, Settings};
use crate::editor::{Editor, Outcome, Subject};
use crate::icons::Icon;
use crate::keys::{Router, Shortcut};
use crate::kit::{self, Look};
use crate::overview::Overview;
use crate::places::Place;
use crate::prefs::{self, Prefs};
use crate::tabs::{Status, Tab, TabId};
use crate::marks;
use crate::theme::{self, BAR, BODY, CODE, DARK, Face, LIGHT, RADIUS, STRIP, Theme};
use crate::tree::{self, Tree};
use crate::view::{self, Scene};

const FRAME: Duration = Duration::from_millis(6);
const SIDE: std::ops::RangeInclusive<f32> = 210.0..=440.0;
const HOME: f32 = 112.0;
const TOAST_TIME: Duration = Duration::from_secs(8);

pub enum Cmd {
    Go(Place),
    Select(Option<NodeId>),
    Mark(NodeId),
    Toggle(NodeId),
    Unfold(bool),
    Sidebar,
    Connect(NodeId),
    ConnectAs(NodeId),
    ConnectAll(NodeId),
    DisconnectNode(NodeId),
    QuickConnect(String),
    NewServer(Option<NodeId>),
    NewGroup(Option<NodeId>),
    Edit(NodeId),
    EditDefaults,
    Duplicate(NodeId),
    Delete(NodeId),
    Favorite(NodeId),
    CopyAddress(NodeId),
    Sort(NodeId),
    Move { id: NodeId, parent: Option<NodeId>, before: Option<NodeId> },
    PickImport(Option<NodeId>),
    PickExport,
    Show(Option<TabId>),
    CloseTab(TabId),
    CloseOthers(TabId),
    Shift(TabId, TabId),
    Disconnect(TabId),
    Reconnect(TabId),
    SignIn(TabId),
    TrustCertificate(TabId, String, String),
    Send(TabId, Vec<Scancode>),
    Undock(TabId, bool),
    FullScreen(TabId),
    Thumbnails(bool),
    Compact(bool),
    OpenSettings,
    CloseDialog,
    Restore(Backup),
    ForgetCertificates,
    Undo,
    Quit,
}

enum Picked {
    Import(Option<NodeId>, Vec<PathBuf>),
    Export(PathBuf),
    Folder(PathBuf),
}

enum Dialog {
    Edit(Box<Editor>),
    Settings(Settings),
    Quit,
}

struct Undo {
    before: Library,
    after: Library,
}

struct Toast {
    message: String,
    bad: bool,
    undo: Option<Box<Undo>>,
    until: Instant,
}

pub struct App {
    ctx: Context,
    th: Theme,
    router: Router,
    store: Store,
    lib: Library,
    vault: Vault,
    hosts: Hosts,
    prefs: Prefs,
    saved_prefs: Prefs,
    tabs: Vec<Tab>,
    active: Option<TabId>,
    next_tab: TabId,
    selected: Option<NodeId>,
    place: Place,
    in_list: bool,
    seen: Option<TabId>,
    drawn: Instant,
    joint: egui::Rangef,
    query: String,
    sidebar: bool,
    stage: Screen,
    dialog: Option<Dialog>,
    toast: Option<Toast>,
    banner: Option<String>,
    unsaved: Option<String>,
    picked: (Sender<Picked>, Receiver<Picked>),
    grab: Option<TabId>,
    quitting: bool,
    full: bool,
}

fn unfold(nodes: &mut [Node], open: bool) {
    for node in nodes {
        if let Some(group) = node.as_group_mut() {
            group.expanded = open;
            unfold(&mut group.children, open);
        }
    }
}

fn plural(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

fn describe(report: &Report) -> String {
    let mut out = format!("Imported {}", plural(report.servers, "server"));
    if report.groups > 0 {
        out += &format!(" in {}", plural(report.groups, "group"));
    }

    if report.lost_passwords > 0 {
        let why = if cfg!(windows) { "because another Windows account encrypted them" } else { "because only the Windows account that saved them can read them" };
        out += &format!(". {} couldn't be imported {why}", plural(report.lost_passwords, "password"));
    }

    if !report.skipped.is_empty() {
        out += &format!(". Skipped {} without an address", plural(report.skipped.len(), "entry").replace("entrys", "entries"));
    }

    out
}

fn recovery_text(note: &Recovery) -> String {
    match note {
        Recovery::Restored { from, servers, damaged } => {
            let what = if damaged.is_some() { "damaged" } else { "missing" };

            format!("Your server list file was {what}, so Harbor restored the backup from {} with {}.", from.format("%-d %b %Y, %H:%M"), plural(*servers, "server"))
        }
        Recovery::Damaged { kept } => format!("Your server list file was damaged and there was no backup to restore. The damaged file was kept at {}.", kept.display()),
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, home: &Path, router: Router, files: Vec<PathBuf>) -> anyhow::Result<Self> {
        let (store, lib, note) = Store::open(home)?;
        let vault = Vault::open(home)?;
        let prefs = Prefs::load(home);
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, &DARK);
        router.set_command_is_ctrl(prefs.command_is_ctrl);
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            th: DARK,
            router,
            store,
            lib,
            vault,
            hosts: Hosts::load(home),
            saved_prefs: prefs.clone(),
            prefs,
            tabs: Vec::new(),
            active: None,
            next_tab: 1,
            selected: None,
            place: Place::All,
            in_list: true,
            seen: None,
            drawn: Instant::now(),
            joint: egui::Rangef::NOTHING,
            query: String::new(),
            sidebar: true,
            stage: Screen { width: 1280, height: 800, scale: 100 },
            dialog: None,
            toast: None,
            banner: note.as_ref().map(recovery_text),
            unsaved: None,
            picked: channel(),
            grab: None,
            quitting: false,
            full: false,
        };
        if !files.is_empty() {
            app.import(None, &files);
        }

        Ok(app)
    }

    fn save(&mut self) {
        self.unsaved = self.store.save(&self.lib).err().map(|e| format!("Your changes could not be saved: {e:#}"));
    }

    fn say(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast { message: message.into(), bad: false, undo: None, until: Instant::now() + TOAST_TIME });
    }

    fn say_undoable(&mut self, message: String, before: Library) {
        self.say(message);
        self.toast.as_mut().expect("just set").undo = Some(Box::new(Undo { before, after: self.lib.clone() }));
    }

    fn complain(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast { message: message.into(), bad: true, undo: None, until: Instant::now() + TOAST_TIME * 2 });
    }

    fn tab(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn tab_of(&self, node: NodeId) -> Option<TabId> {
        self.tabs.iter().find(|t| t.node == Some(node)).map(|t| t.id)
    }

    fn open(&mut self, node: NodeId) -> Option<TabId> {
        let found = self.lib.get(node)?;
        let server = found.as_server()?;
        let tab = Tab::new(self.next_tab, Some(node), found.label(), &server.host, server.port(), self.lib.profile(node));
        self.next_tab += 1;
        let id = tab.id;
        self.tabs.push(tab);

        Some(id)
    }

    fn start(&mut self, id: TabId) {
        let (ctx, stage) = (self.ctx.clone(), self.stage);
        let fresh = self.tabs.iter().find(|t| t.id == id).and_then(|t| t.node).and_then(|n| {
            let node = self.lib.get(n)?;
            let server = node.as_server()?;

            Some((node.label().to_string(), server.host.clone(), server.port(), self.lib.profile(n)))
        });
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = &mut self.tabs[idx];
        if let Some((title, host, port, profile)) = fresh {
            (tab.title, tab.host, tab.port) = (title, host, port);
            tab.set_profile(profile);
        }

        tab.tries = 0;
        tab.connect(&ctx, &self.vault, stage);
    }

    fn connect(&mut self, node: NodeId, show: bool) {
        self.refresh_profiles();
        let known = self.tab_of(node);
        let Some(id) = known.or_else(|| self.open(node)) else {
            return;
        };
        let startable = self.tab(id).is_some_and(|t| t.startable());
        if startable {
            self.start(id);
        }

        if show {
            self.show_tab(id);
        }
    }

    fn show_tab(&mut self, id: TabId) {
        let undocked = self.tab(id).is_some_and(|t| t.undocked);
        self.grab = Some(id);
        if undocked {
            self.ctx.send_viewport_cmd_to(viewport(id), ViewportCommand::Focus);

            return;
        }

        self.active = Some(id);
    }

    fn close_tab(&mut self, id: TabId) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let was_full = self.tabs[idx].fullscreen && !self.tabs[idx].undocked;
        let spot = self.tabs[..idx].iter().filter(|t| !t.undocked).count();
        self.tabs.remove(idx);
        if was_full {
            self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
        }

        if self.active != Some(id) {
            return;
        }

        self.router.aim(None);
        let docked: Vec<TabId> = self.tabs.iter().filter(|t| !t.undocked).map(|t| t.id).collect();
        self.active = docked.get(spot.min(docked.len().saturating_sub(1))).copied();
    }

    fn cycle(&mut self, step: isize) {
        let docked: Vec<TabId> = self.tabs.iter().filter(|t| !t.undocked).map(|t| t.id).collect();
        let Some(at) = docked.iter().position(|id| Some(*id) == self.active) else {
            return;
        };
        let next = (at as isize + step).rem_euclid(docked.len() as isize) as usize;
        self.leave_fullscreen();
        self.show_tab(docked[next]);
    }

    fn leave_fullscreen(&mut self) {
        let active = self.active;
        for tab in self.tabs.iter_mut().filter(|t| Some(t.id) == active && t.fullscreen) {
            tab.fullscreen = false;
            self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Fullscreen(false));
        }
    }

    fn fullscreen(&mut self, id: TabId) {
        let Some(tab) = self.tab(id) else {
            return;
        };
        tab.fullscreen = !tab.fullscreen;
        tab.bar_until = Some(Instant::now() + Duration::from_secs(2));
        let (on, target) = (tab.fullscreen, if tab.undocked { viewport(id) } else { ViewportId::ROOT });
        self.grab = Some(id);
        self.ctx.send_viewport_cmd_to(target, ViewportCommand::Fullscreen(on));
    }

    fn undock(&mut self, id: TabId, out: bool) {
        self.router.aim(None);
        self.leave_fullscreen();
        let Some(tab) = self.tab(id) else {
            return;
        };
        tab.undocked = out;
        tab.fullscreen = false;
        self.grab = Some(id);
        if !out {
            self.active = Some(id);

            return;
        }

        if self.active == Some(id) {
            self.active = self.tabs.iter().find(|t| !t.undocked).map(|t| t.id);
        }
    }

    fn sign_in(&mut self, id: TabId) {
        self.refresh_profiles();
        let Some(tab) = self.tab(id) else {
            return;
        };
        let Some(form) = tab.login.take() else {
            return;
        };
        let mut creds = form.creds;
        let (user, inline) = crate::tabs::split_user(creds.username.trim());
        if !inline.is_empty() {
            (creds.username, creds.domain) = (user, inline);
        }

        tab.creds = Some(creds.clone());
        let node = tab.node.filter(|_| form.save);
        if let Some(node) = node {
            self.remember(node, &creds);
            if let Some(tab) = self.tab(id) {
                tab.creds = None;
            }
        }

        self.start(id);
        self.grab = Some(id);
    }

    fn remember(&mut self, node: NodeId, creds: &crate::tabs::Credentials) {
        let password = match self.vault.seal(&creds.password) {
            Ok(sealed) => Some(sealed),
            Err(e) => return self.complain(format!("The password could not be saved: {e}")),
        };
        if let Some(node) = self.lib.get_mut(node) {
            node.settings.logon = Some(Logon { username: creds.username.clone(), domain: creds.domain.clone(), password });
        }

        self.save();
    }

    fn pick(&self, dialog: impl std::future::Future<Output = Option<Picked>> + Send + 'static) {
        let (tx, ctx) = (self.picked.0.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Some(picked) = pollster::block_on(dialog) {
                let _ = tx.send(picked);
                ctx.request_repaint();
            }
        });
    }

    fn pick_import(&self, parent: Option<NodeId>) {
        let dialog = rfd::AsyncFileDialog::new().set_title("Import servers").add_filter("Remote desktop files", &["rdg", "rdp"]).pick_files();
        self.pick(async move { Some(Picked::Import(parent, dialog.await?.iter().map(|f| f.path().to_path_buf()).collect())) });
    }

    fn pick_export(&self) {
        let dialog = rfd::AsyncFileDialog::new().set_title("Save a copy of the server list").set_file_name("harbor-servers.json").save_file();
        self.pick(async move { Some(Picked::Export(dialog.await?.path().to_path_buf())) });
    }

    fn pick_folder(&self) {
        let dialog = rfd::AsyncFileDialog::new().set_title("Choose a folder to share").pick_folder();
        self.pick(async move { Some(Picked::Folder(dialog.await?.path().to_path_buf())) });
    }

    fn import(&mut self, parent: Option<NodeId>, files: &[PathBuf]) {
        let before = self.lib.clone();
        let mut total = Report::default();
        let mut failed = Vec::new();
        for path in files {
            match rdg::import(path, &self.vault) {
                Ok((node, report)) => {
                    let id = self.lib.add(parent, node);
                    self.select(Some(id));
                    total.servers += report.servers;
                    total.groups += report.groups;
                    total.passwords += report.passwords;
                    total.lost_passwords += report.lost_passwords;
                    total.skipped.extend(report.skipped);
                }
                Err(e) => failed.push(format!("{}: {e:#}", path.file_name().unwrap_or_default().to_string_lossy())),
            }
        }

        if self.lib != before {
            self.save();
            self.active = None;
            self.say_undoable(describe(&total), before);
        }

        if !failed.is_empty() {
            self.complain(failed.join("\n"));
        }
    }

    fn receive(&mut self) {
        while let Ok(picked) = self.picked.1.try_recv() {
            match picked {
                Picked::Import(parent, files) => self.import(parent, &files),
                Picked::Folder(path) => {
                    if let Some(Dialog::Edit(editor)) = &mut self.dialog {
                        editor.add_folder(path);
                    }
                }
                Picked::Export(path) => self.export(&path),
            }
        }

        let dropped: Vec<PathBuf> = self.ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.import(None, &dropped);
        }
    }

    fn export(&mut self, path: &Path) {
        let body = serde_json::to_vec_pretty(&self.lib.without_secrets()).map_err(anyhow::Error::from);
        match body.and_then(|b| write_atomic(path, &b)) {
            Ok(()) => self.say(format!("Saved to {}", path.display())),
            Err(e) => self.complain(format!("{e:#}")),
        }
    }

    fn finish_edit(&mut self, connect: bool) {
        let Some(Dialog::Edit(mut editor)) = self.dialog.take() else {
            return;
        };
        if let Err(e) = editor.seal(&self.vault) {
            self.complain(format!("The password could not be saved: {e}"));
            self.dialog = Some(Dialog::Edit(editor));

            return;
        }

        let (subject, place) = (editor.subject, editor.place());
        let node = editor.node;
        let id = match subject {
            Subject::Defaults => {
                self.lib.defaults.apply(&node.settings);

                None
            }
            Subject::New(_) => {
                if let Some(group) = place.and_then(|id| self.lib.get_mut(id)).and_then(Node::as_group_mut) {
                    group.expanded = true;
                }

                let id = self.lib.add(place, node);
                self.select(Some(id));

                Some(id)
            }
            Subject::Existing(id) => {
                if let Some(old) = self.lib.get_mut(id) {
                    (old.name, old.notes, old.settings) = (node.name, node.notes, node.settings);
                    self.copy_address(id, &node.kind);
                }

                if self.lib.parent(id) != place {
                    self.lib.move_to(id, place, None);
                }

                Some(id)
            }
        };
        self.save();
        self.selected = id.or(self.selected);
        self.refresh_profiles();
        if let Some(id) = id.filter(|_| connect) {
            self.connect(id, true);
        }
    }

    fn copy_address(&mut self, id: NodeId, from: &Kind) {
        let Kind::Server(new) = from else {
            return;
        };
        if let Some(server) = self.lib.get_mut(id).and_then(Node::as_server_mut) {
            (server.host, server.port) = (new.host.clone(), new.port);
        }
    }

    fn refresh_profiles(&mut self) {
        for tab in &mut self.tabs {
            let Some(node) = tab.node.and_then(|id| self.lib.get(id)) else {
                continue;
            };
            tab.set_profile(self.lib.profile(node.id));
            tab.title = node.label().to_string();
            if let Some(server) = node.as_server() {
                tab.set_address(&server.host, server.port());
            }
        }
    }

    fn delete(&mut self, id: NodeId) {
        let before = self.lib.clone();
        let Some(node) = self.lib.remove(id) else {
            return;
        };
        let mut gone = Vec::new();
        node.servers(&mut gone);
        let ids: Vec<TabId> = gone.iter().filter_map(|n| self.tab_of(n.id)).collect();
        for tab in ids {
            self.close_tab(tab);
        }

        self.selected = self.selected.filter(|s| self.lib.get(*s).is_some());
        self.save();
        let what = match node.is_group() {
            true => format!("Deleted {} and {}", node.label(), plural(gone.len(), "server")),
            false => format!("Deleted {}", node.label()),
        };
        self.say_undoable(what, before);
    }

    fn edit_library(&mut self, change: impl FnOnce(&mut Library)) {
        change(&mut self.lib);
        self.save();
    }

    fn new_node(&mut self, parent: Option<NodeId>, node: Node) {
        let parent = parent.or_else(|| {
            let id = self.selected?;

            match self.lib.get(id)?.is_group() {
                true => Some(id),
                false => self.lib.parent(id),
            }
        });
        self.dialog = Some(Dialog::Edit(Box::new(Editor::new(&self.lib, Subject::New(parent), node))));
    }

    fn restore(&mut self, backup: &Backup) {
        let before = self.lib.clone();
        match self.store.read_backup(backup) {
            Ok(lib) => {
                self.lib.bring_back(lib);
                self.save();
                self.select(None);
                self.dialog = None;
                self.say_undoable(format!("Restored the list from {}", backup.taken.format("%-d %b, %H:%M")), before);
            }
            Err(e) => self.complain(format!("That backup can't be read: {e:#}")),
        }
    }

    fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Mark(id) => {
                self.selected = Some(id);
                self.in_list = true;
            }
            Cmd::Go(place) => {
                (self.place, self.selected, self.in_list, self.active) = (place, None, true, None);
                self.query.clear();
            }
            Cmd::Select(id) => {
                self.select(id);
                let has_tab = id.is_some_and(|id| self.tab_of(id).is_some());
                if !has_tab {
                    self.active = None;
                }
            }
            Cmd::Toggle(id) => self.edit_library(|lib| {
                if let Some(group) = lib.get_mut(id).and_then(Node::as_group_mut) {
                    group.expanded = !group.expanded;
                }
            }),
            Cmd::Connect(id) => self.connect(id, true),
            Cmd::ConnectAs(id) => self.connect_as(id),
            Cmd::ConnectAll(id) => {
                let ids: Vec<NodeId> = self.lib.servers_in(id).iter().map(|n| n.id).collect();
                for id in ids {
                    self.connect(id, false);
                }

                self.select(Some(id));
                self.active = None;
                self.prefs.thumbnails = true;
            }
            Cmd::DisconnectNode(id) => {
                let ids: Vec<TabId> = self.lib.servers_in(id).iter().filter_map(|n| self.tab_of(n.id)).collect();
                for tab in ids {
                    self.close_tab(tab);
                }
            }
            Cmd::QuickConnect(text) => self.quick_connect(&text),
            Cmd::NewServer(parent) => self.new_node(parent, Node::server("", "", RDP_PORT)),
            Cmd::NewGroup(parent) => self.new_node(parent, Node::group("", Vec::new())),
            Cmd::Edit(id) => {
                if let Some(node) = self.lib.get(id) {
                    let mut copy = node.clone();
                    if let Some(group) = copy.as_group_mut() {
                        group.children.clear();
                    }

                    self.dialog = Some(Dialog::Edit(Box::new(Editor::new(&self.lib, Subject::Existing(id), copy))));
                }
            }
            Cmd::EditDefaults => self.dialog = Some(Dialog::Edit(Box::new(Editor::defaults(&self.lib)))),
            Cmd::Duplicate(id) => {
                self.selected = self.lib.duplicate(id);
                self.save();
            }
            Cmd::Delete(id) => self.delete(id),
            Cmd::Favorite(id) => self.edit_library(|lib| {
                if let Some(server) = lib.get_mut(id).and_then(Node::as_server_mut) {
                    server.favorite = !server.favorite;
                }
            }),
            Cmd::CopyAddress(id) => {
                let address = self.lib.get(id).and_then(Node::as_server).map(Server::address).unwrap_or_default();
                self.ctx.copy_text(address);
            }
            Cmd::Unfold(open) => self.edit_library(|lib| unfold(&mut lib.nodes, open)),
            Cmd::Sidebar => self.sidebar = !self.sidebar,
            Cmd::Sort(id) => self.edit_library(|lib| lib.sort(Some(id))),
            Cmd::Move { id, parent, before } => {
                if self.lib.move_to(id, parent, before) {
                    self.save();
                    self.refresh_profiles();
                }
            }
            Cmd::PickImport(parent) => self.pick_import(parent),
            Cmd::PickExport => self.pick_export(),
            Cmd::Show(Some(id)) => self.show_tab(id),
            Cmd::Show(None) => self.active = None,
            other => self.run_session(other),
        }
    }

    fn run_session(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::CloseTab(id) => self.close_tab(id),
            Cmd::CloseOthers(id) => {
                let rest: Vec<TabId> = self.tabs.iter().filter(|t| t.id != id && !t.undocked).map(|t| t.id).collect();
                self.show_tab(id);
                for other in rest {
                    self.close_tab(other);
                }
            }
            Cmd::Shift(id, over) => {
                let spot = |id: TabId| self.tabs.iter().position(|t| t.id == id);
                if let (Some(from), Some(to)) = (spot(id), spot(over)) {
                    let tab = self.tabs.remove(from);
                    self.tabs.insert(to, tab);
                }
            }
            Cmd::Disconnect(id) => {
                if let Some(tab) = self.tab(id) {
                    tab.disconnect();
                }
            }
            Cmd::Reconnect(id) => {
                self.start(id);
                self.grab = Some(id);
            }
            Cmd::SignIn(id) => self.sign_in(id),
            Cmd::TrustCertificate(id, host, print) => {
                if let Err(e) = self.hosts.trust(&host, &print) {
                    self.complain(format!("The certificate could not be remembered: {e:#}"));
                }

                if let Some(session) = self.tab(id).and_then(|t| t.session.clone()) {
                    session.borrow().answer_certificate(true);
                }
            }
            Cmd::Send(id, codes) => {
                if let Some(session) = self.tab(id).and_then(|t| t.session.clone()) {
                    session.borrow_mut().chord(&codes);
                }

                self.grab = Some(id);
            }
            Cmd::Undock(id, out) => self.undock(id, out),
            Cmd::FullScreen(id) => self.fullscreen(id),
            Cmd::Thumbnails(on) => self.prefs.thumbnails = on,
            Cmd::Compact(on) => self.prefs.compact = on,
            Cmd::OpenSettings => self.dialog = Some(Dialog::Settings(Settings::new(&self.store))),
            Cmd::CloseDialog => self.dialog = None,
            Cmd::Restore(backup) => self.restore(&backup),
            Cmd::ForgetCertificates => {
                if let Err(e) = self.hosts.clear() {
                    self.complain(format!("{e:#}"));
                }
            }
            Cmd::Undo => {
                if let Some(undo) = self.toast.take().and_then(|t| t.undo) {
                    self.lib.undo(undo.before, &undo.after);
                    self.save();
                }
            }
            Cmd::Quit => {
                self.quitting = true;
                self.ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn select(&mut self, id: Option<NodeId>) {
        self.selected = id;
        self.in_list = false;
        let group = id.and_then(|id| self.lib.get(id)).and_then(|node| match node.is_group() {
            true => Some(node.id),
            false => self.lib.parent(node.id),
        });
        self.place = group.map_or(Place::All, Place::Group);
    }

    fn connect_as(&mut self, node: NodeId) {
        if let Some(id) = self.tab_of(node) {
            self.close_tab(id);
        }

        let Some(id) = self.open(node) else {
            return;
        };
        let idx = self.tabs.len() - 1;
        self.tabs[idx].ask_login(&self.vault, None);
        self.show_tab(id);
    }

    fn quick_connect(&mut self, text: &str) {
        let (host, port) = split_address(text);
        if host.is_empty() {
            return;
        }

        let tab = Tab::new(self.next_tab, None, text.trim(), &host, port, self.lib.defaults.clone());
        self.next_tab += 1;
        let id = tab.id;
        self.tabs.push(tab);
        self.query.clear();
        self.start(id);
        self.show_tab(id);
    }

    fn tick(&mut self) {
        let mut reached = Vec::new();
        for tab in &mut self.tabs {
            tab.set_visible(false);
            tab.answer_known(&self.hosts);
            let area = tab.session.as_ref().map_or(self.stage, |s| s.borrow().screen());
            let area = if tab.mode() == ResizeMode::Match && Some(tab.id) == self.active { self.stage } else { area };
            if tab.tick(&self.ctx, &self.vault, area) {
                reached.extend(tab.node);
            }
        }

        if reached.is_empty() {
            return;
        }

        for id in reached {
            if let Some(server) = self.lib.get_mut(id).and_then(Node::as_server_mut) {
                server.last_connected = Some(chrono::Utc::now());
            }
        }

        self.save();
    }

    fn pace(&mut self) {
        if cfg!(target_os = "linux") {
            std::thread::sleep(FRAME.saturating_sub(self.drawn.elapsed()));
        }

        self.drawn = Instant::now();
    }

    fn shortcuts(&mut self) {
        let current = self.ctx.viewport_for(ViewportId::ROOT, |v| v.input.focused);
        let focused = match current {
            true => self.active,
            false => self.tabs.iter().find(|t| t.undocked && self.ctx.viewport_for(viewport(t.id), |v| v.input.focused)).map(|t| t.id),
        };
        match self.router.take_shortcut().filter(|_| self.dialog.is_none()) {
            Some(Shortcut::FullScreen) => {
                if let Some(id) = focused {
                    self.fullscreen(id);
                }
            }
            Some(Shortcut::Release) => {
                self.router.aim(None);
                if let Some(tab) = focused.and_then(|id| self.tab(id)) {
                    tab.typing = false;
                    tab.bar_until = Some(Instant::now() + Duration::from_secs(4));
                }
            }
            Some(Shortcut::NextTab) => self.cycle(1),
            Some(Shortcut::PreviousTab) => self.cycle(-1),
            None => {}
        }

        if self.dialog.is_some() {
            return;
        }

        let ctx = self.ctx.clone();
        let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        let simple = [
            (Key::N, Cmd::NewServer(None)),
            (Key::G, Cmd::NewGroup(None)),
            (Key::O, Cmd::PickImport(None)),
            (Key::B, Cmd::Sidebar),
            (Key::Comma, Cmd::OpenSettings),
            (Key::Num1, Cmd::Go(Place::All)),
            (Key::Num2, Cmd::Go(Place::Favorites)),
            (Key::Num3, Cmd::Go(Place::Recent)),
        ];
        for (key, cmd) in simple {
            if pressed(key) {
                self.run(cmd);
            }
        }

        if pressed(Key::F) || pressed(Key::K) {
            self.sidebar = true;
            self.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("search")));
        }

        self.selected_keys();
        if let Some(id) = self.active.filter(|_| pressed(Key::W)) {
            self.close_tab(id);
        }
    }

    fn selected_keys(&mut self) {
        let Some(id) = self.selected.filter(|_| self.keys_free()) else {
            return;
        };
        let server = self.lib.get(id).is_some_and(|n| !n.is_group());
        let ctx = self.ctx.clone();
        let pressed = |mods: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(mods, key));
        if pressed(Modifiers::COMMAND, Key::E) {
            return self.run(Cmd::Edit(id));
        }

        if pressed(Modifiers::NONE, Key::Delete) {
            return self.run(Cmd::Delete(id));
        }

        if !server {
            return;
        }

        if pressed(Modifiers::COMMAND, Key::D) {
            self.run(Cmd::Favorite(id));
        }

        let copied = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if copied {
            self.run(Cmd::CopyAddress(id));
        }
    }

    fn keys_free(&self) -> bool {
        let typing = self.ctx.memory(|m| m.focused()).is_some();

        self.dialog.is_none() && !typing && self.active.is_none() && !egui::Popup::is_any_open(&self.ctx)
    }

    fn pick_theme(&mut self) {
        let dark = match self.prefs.look {
            prefs::Look::System => self.ctx.system_theme() != Some(egui::Theme::Light),
            prefs::Look::Light => false,
            prefs::Look::Dark => true,
        };
        if dark == self.th.dark {
            return;
        }

        self.th = if dark { DARK } else { LIGHT };
        theme::apply(&self.ctx, &self.th);
    }

    fn keep_prefs(&mut self) {
        if self.prefs == self.saved_prefs {
            return;
        }

        self.router.set_command_is_ctrl(self.prefs.command_is_ctrl);
        if let Err(e) = self.prefs.save(self.store.home()) {
            log::warn!("could not save the preferences: {e:#}");
        }

        self.saved_prefs = self.prefs.clone();
    }

    fn side(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let enter = self.search(ui, cmds);
        if enter {
            self.search_enter(cmds);
        }

        let foot = 50.0;
        let area = ui.available_rect_before_wrap();
        let body = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - foot));
        let keyboard = self.keys_free() && !self.in_list;
        let active = self.active.and_then(|id| self.tabs.iter().find(|t| t.id == id)).and_then(|t| t.node);
        let tabs = &self.tabs;
        let status = |id: NodeId| tabs.iter().find(|t| t.node == Some(id)).map(Tab::status);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            let home = self.active.is_none();
            let (selected, place) = (self.selected.filter(|_| home), Some(self.place).filter(|p| home && (p.group().is_none() && (self.in_list || self.selected.is_none()))));
            Tree { th: &th, lib: &self.lib, selected, active, place, focused: !self.in_list, query: self.query.trim(), status: &status, cmds }.show(ui, keyboard);
        });
        let foot_rect = Rect::from_min_max(pos2(area.left(), area.bottom() - foot), area.max);
        ui.painter().hline(foot_rect.x_range().shrink(12.0), foot_rect.top(), Stroke::new(1.0, th.line));
        let rect = foot_rect.shrink2(vec2(10.0, 8.0));
        let resp = ui.interact(rect, egui::Id::unique("settings"), Sense::click());
        ui.painter().rect_filled(rect, RADIUS, kit::fill(&th, &resp));
        kit::focus(ui, &th, rect, &resp);
        let y = rect.center().y;
        kit::icon(ui.painter(), pos2(rect.left() + 18.0, y), Icon::Tune, 16.0, th.dim);
        kit::line(ui, pos2(rect.left() + 36.0, y), "Settings", BODY, Face::Regular, th.soft, 120.0);
        kit::line_right(ui, pos2(rect.right() - 10.0, y), &kit::chord(","), 11.0, Face::Mono, th.faint, 70.0);
        if kit::hand(resp).clicked() {
            cmds.push(Cmd::OpenSettings);
        }
    }

    fn search(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) -> bool {
        let th = self.th;
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
        let inner = Rect::from_min_size(bar.min + vec2(10.0, 10.0), vec2(bar.width() - 20.0, kit::CONTROL));
        let add_rect = Rect::from_min_max(pos2(inner.right() - kit::CONTROL, inner.top()), inner.max);
        let field = Rect::from_min_max(inner.min, pos2(add_rect.left() - 6.0, inner.bottom()));
        let id = egui::Id::unique("search");
        let focused = self.ctx.memory(|m| m.has_focus(id));
        let lit = self.ctx.animate_bool_with_time(id.with("ring"), focused, theme::MOTION);
        ui.painter().rect_filled(field, RADIUS, th.rim);
        let warm = self.ctx.animate_bool_with_time(id.with("warm"), ui.rect_contains_pointer(field), theme::MOTION);
        ui.painter().rect_filled(field.shrink(1.0), RADIUS - 1.0, th.raised.lerp_to_gamma(th.well, lit));
        ui.painter().rect_filled(field.shrink(1.0), RADIUS - 1.0, kit::veil(&th, warm * (1.0 - lit), false));
        ui.painter().rect_stroke(field, RADIUS, Stroke::new(1.0, th.live.gamma_multiply(lit)), egui::StrokeKind::Inside);
        ui.painter().rect_stroke(field, RADIUS, Stroke::new(2.0 * lit, th.accent.gamma_multiply(0.55 * lit)), egui::StrokeKind::Outside);
        let y = field.center().y;
        kit::icon(ui.painter(), pos2(field.left() + 18.0, y), Icon::Search, 16.0, th.dim);
        let hinted = self.query.is_empty() && !focused && field.width() > 180.0;
        let mut tail = if self.query.is_empty() { 10.0 } else { 34.0 };
        if hinted {
            tail = kit::cap(ui, &th, pos2(field.right() - 8.0, y), &kit::chord("K")) + 12.0;
        }

        let text = Rect::from_min_max(pos2(field.left() + 36.0, field.top()), pos2(field.right() - tail, field.bottom()));
        let hint = egui::RichText::new("Find a server").color(th.dim);
        let edit = egui::TextEdit::singleline(&mut self.query).id(id).hint_text(hint).frame(Frame::NONE).margin(egui::Margin::ZERO).align(egui::Align2::LEFT_CENTER);
        let resp = ui.put(text, edit);
        let enter = resp.lost_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.query.clear();
        }

        if !self.query.is_empty() {
            let spot = Rect::from_center_size(pos2(field.right() - 17.0, y), vec2(22.0, 22.0));
            let clear = kit::at(ui, spot, |ui| kit::small_button(ui, &th, Icon::X, "Clear"));
            if clear.clicked() {
                self.query.clear();
            }
        }

        let add = kit::hand(ui.interact(add_rect, egui::Id::unique("add"), Sense::click())).on_hover_text("Add");
        kit::solid(ui.painter(), &th, add_rect, th.accent, if th.dark { th.live } else { th.accent }, kit::warmth(&add), add.is_pointer_button_down_on());
        kit::focus(ui, &th, add_rect, &add);
        kit::icon(ui.painter(), add_rect.center(), Icon::Plus, 16.0, th.on_accent);
        add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Add"));
        egui::Popup::menu(&add).show(|ui| tree::add_items(ui, &th, None, cmds));

        enter
    }

    fn search_enter(&mut self, cmds: &mut Vec<Cmd>) {
        let query = self.query.trim().to_string();
        if query.is_empty() {
            return;
        }

        match tree::matches(&self.lib, &query).first() {
            Some(id) => cmds.push(Cmd::Connect(*id)),
            None => cmds.push(Cmd::QuickConnect(query)),
        }

        self.query.clear();
    }

    fn strip(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let area = ui.max_rect();
        self.joint = egui::Rangef::NOTHING;
        let left = Rect::from_center_size(pos2(area.left() + 19.0, area.center().y + 3.0), vec2(kit::SQUARE, kit::SQUARE));
        let tip = if self.sidebar { "Hide the sidebar" } else { "Show the sidebar" };
        if kit::at(ui, left, |ui| kit::icon_button(ui, &th, Icon::PanelLeft, &format!("{tip}  {}", kit::chord("B")))).clicked() {
            cmds.push(Cmd::Sidebar);
        }

        let docked: Vec<usize> = (0..self.tabs.len()).filter(|i| !self.tabs[*i].undocked).collect();
        let tools = match self.active.and_then(|id| self.tab(id)).map(|t| t.status()) {
            Some(Status::Connected) => 262.0,
            Some(_) => 84.0,
            None => 8.0,
        };
        let home = Rect::from_min_size(pos2(left.right() + 8.0, area.top()), vec2(HOME, STRIP));
        kit::at(ui, home, |ui| self.home_button(ui, cmds));
        let room = Rect::from_min_max(home.right_top(), pos2(area.right() - tools, area.bottom()));
        let width = (room.width() / docked.len().max(1) as f32).clamp(146.0, 168.0).floor();
        ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            let scroll = egui::ScrollArea::horizontal().id_salt("tabs").scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            let out = scroll.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let mut last = None;
                    let order: Vec<TabId> = docked.iter().map(|i| self.tabs[*i].id).collect();
                    for idx in docked {
                        let id = Some(self.tabs[idx].id);
                        if self.active != id && self.active != last {
                            let top = ui.cursor().min;
                            ui.painter().vline(top.x, top.y + 19.0..=top.y + 35.0, Stroke::new(1.0, th.line));
                        }

                        last = id;
                        self.tab_button(ui, idx, width, &order, cmds);
                    }
                });
            });
            let rows = (room.top() + 4.0..=room.bottom() - 1.0).into();
            if out.state.clamped_offset().x > 1.0 {
                kit::fade(ui.painter(), room.left(), room.left() + 24.0, rows, th.side);
            }

            if out.content_size.x - out.state.clamped_offset().x > room.width() + 1.0 {
                kit::fade(ui.painter(), room.right(), room.right() - 24.0, rows, th.side);
            }
        });
        self.seen = self.active;
        let Some(tab) = self.active.and_then(|id| self.tabs.iter().find(|t| t.id == id)) else {
            return;
        };
        let right = Rect::from_min_max(pos2(room.right(), area.top() + 6.0), pos2(area.right() - 10.0, area.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| session_tools(ui, tab, &th, cmds));
    }

    fn tab_frame(&mut self, ui: &mut Ui, id: Option<TabId>, width: f32, on: bool) -> (Rect, egui::Response) {
        let th = &self.th;
        let (full, _) = ui.allocate_exact_size(vec2(width, STRIP), Sense::hover());
        let sense = if id.is_some() { Sense::click_and_drag() } else { Sense::click() };
        let resp = ui.interact(full, egui::Id::unique(("tab", id)), sense);
        let rect = Rect::from_min_max(pos2(full.left(), full.top() + 6.0), full.max);
        let round = egui::CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
        if on {
            let edge = if th.dark { th.line } else { th.rim };
            let inner = egui::CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 };
            ui.painter().rect_filled(rect, round, th.rim);
            ui.painter().rect_filled(Rect::from_min_max(rect.min + vec2(0.0, 1.0), rect.max), round, edge);
            ui.painter().rect_filled(Rect::from_min_max(rect.min + vec2(1.0, 1.0), pos2(rect.right() - 1.0, rect.bottom())), inner, th.paper);
            self.joint = rect.x_range();

            return (rect, resp);
        }

        let body = Rect::from_min_max(rect.min + vec2(3.0, 3.0), rect.max - vec2(3.0, 3.0));
        ui.painter().rect_filled(body, RADIUS, kit::fill(th, &resp));
        kit::focus(ui, th, body, &resp);

        (rect, resp)
    }

    fn home_button(&mut self, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let on = self.active.is_none();
        let (rect, resp) = self.tab_frame(ui, None, HOME, on);
        let ink = if on { th.text } else { th.soft };
        let y = rect.center().y;
        kit::icon(ui.painter(), pos2(rect.left() + 22.0, y), Icon::Rack, 16.0, if on { th.live } else { th.dim });
        kit::line(ui, pos2(rect.left() + 39.0, y), "Servers", BODY, if on { Face::Medium } else { Face::Regular }, ink, 66.0);
        if kit::hand(resp).clicked() {
            cmds.push(Cmd::Show(None));
        }
    }

    fn tab_button(&mut self, ui: &mut Ui, idx: usize, width: f32, order: &[TabId], cmds: &mut Vec<Cmd>) {
        let th = &self.th.clone();
        let on = self.active == Some(self.tabs[idx].id);
        let (rect, resp) = self.tab_frame(ui, Some(self.tabs[idx].id), width, on);
        let tab = &self.tabs[idx];
        if on && self.seen != self.active {
            ui.scroll_to_rect(rect.expand2(vec2(28.0, 0.0)), None);
        }

        let status = tab.status();
        let y = rect.center().y;
        marks::status(ui, th, pos2(rect.left() + 20.0, y), Some(status));
        let close = Rect::from_center_size(pos2(rect.right() - 19.0, y), vec2(22.0, 22.0));
        let close_resp = ui.interact(close, egui::Id::unique(("close", tab.id)), Sense::click());
        let over = resp.contains_pointer() || close_resp.hovered();
        let room = width - 34.0 - if on || over { 34.0 } else { 10.0 };
        let ink = if on || over { th.text } else { th.soft };
        kit::line(ui, pos2(rect.left() + 34.0, y), &tab.title, BODY, if on { Face::Medium } else { Face::Regular }, ink, room);
        if on || over {
            ui.painter().rect_filled(close, 5.0, kit::fill(th, &close_resp));
            kit::icon(ui.painter(), close.center(), Icon::X, 12.0, if close_resp.hovered() { th.text } else { th.faint });
        }

        if resp.middle_clicked() || kit::hand(close_resp).on_hover_text("Close").clicked() {
            cmds.push(Cmd::CloseTab(tab.id));

            return;
        }

        resp.context_menu(|ui| view::menu(ui, th, tab, order.len() > 1, cmds));
        let pointer = resp.interact_pointer_pos().filter(|_| resp.dragged());
        if let Some(pos) = pointer {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            cmds.extend(passed(order, tab.id, pos.x, rect).map(|over| Cmd::Shift(tab.id, over)));

            return;
        }

        let resp = kit::hand(resp).on_hover_ui(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::text(ui, &tab.title, BODY, Face::Medium, th.text);
            kit::text(ui, &tab.address(), theme::SMALL, Face::Regular, th.dim);
            kit::text(ui, &tab.word(), theme::SMALL, Face::Regular, if status == Status::Closed { th.dim } else { marks::status_color(th, status) });
        });
        if resp.clicked() {
            cmds.push(Cmd::Show(Some(tab.id)));
        }
    }

    fn messages(&mut self, ui: &mut Ui) {
        let th = self.th;
        let warning = self.warning();
        let mut dismissed = false;
        for (text, ic, color, can_close) in [(&self.unsaved, Icon::CircleAlert, th.red, false), (&self.banner, Icon::History, th.amber, true), (&warning, Icon::TriangleAlert, th.amber, true)] {
            let Some(text) = text else {
                continue;
            };
            Frame::new().fill(th.side).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    kit::icon(ui.painter(), rect.center(), ic, 16.0, color);
                    ui.scope(|ui| {
                        ui.set_max_width(ui.available_width() - 90.0);
                        kit::para(ui, text, BODY, th.text);
                    });
                    if can_close && kit::button(ui, &th, "OK", Look::Plain).clicked() {
                        dismissed = true;
                    }
                });
            });
        }

        if dismissed {
            self.banner = None;
            if let Some(session) = self.active.and_then(|id| self.tab(id)).and_then(|t| t.session.clone()) {
                session.borrow().state().warning = None;
            }
        }
    }

    fn toast(&mut self, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let expired = self.toast.as_ref().is_some_and(|t| t.until <= Instant::now());
        if expired {
            self.toast = None;
        }

        let Some(toast) = &self.toast else {
            return;
        };
        self.ctx.request_repaint_after(toast.until - Instant::now());
        let mut closed = false;
        egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_BOTTOM, vec2(-22.0, -54.0)).show(&self.ctx, |ui| {
            let frame = Frame::new().fill(th.raised).stroke(Stroke::new(1.0, th.edge)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(16, 12)).shadow(ui.visuals().popup_shadow);
            frame.show(ui, |ui| {
                ui.set_max_width(380.0);
                ui.horizontal(|ui| {
                    let (ic, color) = if toast.bad { (Icon::CircleAlert, th.red) } else { (Icon::Check, th.live) };
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    kit::icon(ui.painter(), rect.center(), ic, 16.0, color);
                    let g = ui.painter().layout(toast.message.clone(), theme::font(BODY, Face::Regular), th.text, 250.0);
                    let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                    ui.painter().galley(rect.min, g, th.text);
                    if toast.undo.is_some() && kit::button(ui, &th, "Undo", Look::Plain).clicked() {
                        cmds.push(Cmd::Undo);
                    }

                    closed = kit::icon_button(ui, &th, Icon::X, "Dismiss").clicked();
                });
            });
        });
        if closed {
            self.toast = None;
        }
    }

    fn dialog(&mut self, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let live = self.live();
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let shade = egui::Color32::from_black_alpha(if th.dark { 130 } else { 60 });
        let frame = Frame::popup(&self.ctx.global_style()).corner_radius(8.0).inner_margin(0.0).shadow(self.ctx.global_style().visuals.window_shadow);
        let modal = egui::Modal::new(egui::Id::unique("dialog")).backdrop_color(shade).frame(frame);
        let mut outcome = Outcome::Open;
        let resp = modal.show(&self.ctx, |ui| match dialog {
            Dialog::Edit(editor) => outcome = editor.show(ui, &th),
            Dialog::Settings(settings) => {
                let saved = Saved { store: &self.store, hosts: &self.hosts, place: self.vault.place };
                settings.show(ui, &th, &mut self.prefs, saved, cmds);
            }
            Dialog::Quit => dialogs::quit(ui, &th, live, cmds),
        });
        let editing = matches!(dialog, Dialog::Edit(_));
        let escape = self.ctx.input(|i| i.key_pressed(Key::Escape));
        match outcome {
            Outcome::Cancel => self.dialog = None,
            Outcome::Save { connect } => self.finish_edit(connect),
            Outcome::PickFolder => self.pick_folder(),
            Outcome::Open if resp.should_close() && (!editing || escape) => self.dialog = None,
            Outcome::Open => {}
        }
    }

    fn live(&self) -> usize {
        self.tabs.iter().filter(|t| t.status() == Status::Connected).count()
    }

    fn stage(&mut self, ui: &mut Ui, id: TabId, cmds: &mut Vec<Cmd>) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let keyboard = self.grab == Some(id) && self.dialog.is_none();
        let hosts = &self.hosts;
        let trust = |host: &str, print: &str| hosts.check(host, print);
        let tab = &mut self.tabs[idx];
        let mut scene = Scene { th: &self.th, router: &self.router, trust: &trust, cmds, keyboard };
        view::show(ui, tab, &mut scene);
        if tab.typing && keyboard {
            self.grab = None;
        }

        if tab.fullscreen {
            view::hover_bar(ui, tab, &self.th, cmds);
        }
    }

    fn windows(&mut self, cmds: &mut Vec<Cmd>) {
        let loose: Vec<TabId> = self.tabs.iter().filter(|t| t.undocked).map(|t| t.id).collect();
        let ctx = self.ctx.clone();
        for id in loose {
            let Some((title, full)) = self.tab(id).map(|t| (t.title.clone(), t.fullscreen)) else {
                continue;
            };
            let builder = ViewportBuilder::default().with_title(title).with_app_id("harbor").with_inner_size([1100.0, 720.0]).with_min_inner_size([320.0, 240.0]);
            ctx.show_viewport_immediate(viewport(id), builder, |ui, _| {
                if ui.input(|i| i.viewport().close_requested()) {
                    cmds.push(Cmd::Undock(id, false));
                }

                let th = self.th;
                if !full {
                    Panel::top("bar").exact_size(BAR).frame(Frame::NONE.fill(th.side)).show_separator_line(false).show(ui, |ui| self.window_bar(ui, id, cmds));
                }

                egui::CentralPanel::no_frame().show(ui, |ui| self.stage(ui, id, cmds));
            });
        }
    }

    fn window_bar(&mut self, ui: &mut Ui, id: TabId, cmds: &mut Vec<Cmd>) {
        let th = self.th;
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        let rect = ui.max_rect();
        marks::status(ui, &th, pos2(rect.left() + 16.0, rect.center().y), Some(tab.status()));
        kit::line(ui, pos2(rect.left() + 28.0, rect.center().y), &tab.address(), CODE, Face::Mono, th.soft, rect.width() - 260.0);
        let right = Rect::from_min_max(pos2(rect.right() - 230.0, rect.top()), pos2(rect.right() - 6.0, rect.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| session_tools(ui, tab, &th, cmds));
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, th.line));
    }

    fn closing(&mut self) {
        let asked = self.ctx.input(|i| i.viewport().close_requested());
        if !asked || self.quitting || !self.prefs.confirm_quit || self.live() == 0 {
            return;
        }

        self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        self.leave_fullscreen();
        self.dialog = Some(Dialog::Quit);
    }
}

fn passed(order: &[TabId], id: TabId, x: f32, rect: Rect) -> Option<TabId> {
    let at = order.iter().position(|t| *t == id)?;
    if x < rect.left() {
        return order.get(at.checked_sub(1)?).copied();
    }

    order.get(at + 1).copied().filter(|_| x > rect.right())
}

fn session_tools(ui: &mut Ui, tab: &Tab, th: &Theme, cmds: &mut Vec<Cmd>) {
    ui.spacing_mut().item_spacing.x = 2.0;
    view::actions(ui, tab, th, cmds);
    let Some(session) = tab.session.as_ref().filter(|_| tab.status() == Status::Connected) else {
        return;
    };
    let screen = session.borrow().screen();
    ui.add_space(6.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(76.0, kit::CONTROL), Sense::hover());
    kit::line_right(ui, rect.right_center(), &format!("{}×{}", screen.width, screen.height), CODE, Face::Mono, th.faint, 76.0);
    resp.on_hover_text("Remote desktop size");
}

fn viewport(id: TabId) -> ViewportId {
    ViewportId::from_hash_of(("session", id))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.pace();
        let mut cmds = Vec::new();
        self.ctx.set_cursor_image(None);
        self.pick_theme();
        self.receive();
        self.closing();
        self.shortcuts();
        self.tick();
        let lost = self.place.group().is_some_and(|id| self.lib.get(id).is_none());
        if lost {
            self.place = Place::All;
        }

        let th = self.th;
        self.full = self.active.and_then(|id| self.tab(id)).is_some_and(|t| t.fullscreen);
        if self.sidebar && !self.full {
            let panel = Panel::left("side").resizable(true).default_size(self.prefs.sidebar).size_range(SIDE).show_separator_line(false).frame(Frame::NONE.fill(th.side));
            let shown = panel.show(ui, |ui| self.side(ui, &mut cmds));
            self.side_edge(ui, shown.response.rect);
        }

        let tabbed = self.tabs.iter().any(|t| !t.undocked);
        if !self.full && tabbed {
            Panel::top("tabs").exact_size(STRIP).frame(Frame::NONE.fill(th.side)).show_separator_line(false).show(ui, |ui| self.strip(ui, &mut cmds));
        }

        if !self.full {
            self.messages_panel(ui);
        }

        egui::CentralPanel::no_frame().frame(Frame::NONE.fill(th.side)).show(ui, |ui| {
            self.stage = view::measure(ui.ctx(), ui.available_size());
            if let Some(id) = self.active {
                self.stage(ui, id, &mut cmds);

                return;
            }

            let keyboard = self.keys_free() && self.in_list;
            let work = self.workspace(ui, tabbed);
            let mut view = Overview {
                th: &th,
                lib: &self.lib,
                place: self.place,
                selected: self.selected,
                tabs: &mut self.tabs,
                previews: self.prefs.thumbnails,
                compact: self.prefs.compact,
                keyboard,
                toggle: (!tabbed).then_some(self.sidebar),
                cmds: &mut cmds,
            };
            kit::at(ui, work, |ui| view.show(ui));
        });
        self.windows(&mut cmds);
        self.dialog(&mut cmds);
        self.toast(&mut cmds);
        self.release_keys();
        for cmd in cmds {
            self.run(cmd);
            self.ctx.request_repaint();
        }

        self.keep_prefs();
    }
}

impl App {
    fn warning(&self) -> Option<String> {
        let tab = self.tabs.iter().find(|t| Some(t.id) == self.active)?;

        tab.session.as_ref()?.borrow().state().warning.clone()
    }

    fn join(&self, ui: &Ui, top: f32) {
        let th = &self.th;
        let edge = if th.dark { th.line } else { th.rim };
        let size = 6.0;
        let painter = ui.ctx().layer_painter(ui.layer_id());
        painter.rect_filled(Rect::from_x_y_ranges(self.joint.shrink(1.0), top - 1.0..=top + 1.0), 0.0, th.paper);
        for (x, side) in [(self.joint.min + 1.0, -1.0), (self.joint.max - 1.0, 1.0)] {
            let corner = Rect::from_two_pos(pos2(x, top + 1.0), pos2(x + side * size, top + 1.0 - size));
            let clipped = painter.with_clip_rect(corner);
            clipped.rect_filled(corner, 0.0, th.paper);
            clipped.circle(pos2(x + side * size, top + 1.0 - size), size - 0.5, th.side, Stroke::new(1.0, edge));
        }
    }

    fn side_edge(&mut self, ui: &Ui, side: Rect) {
        let (pos, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let near = pos.is_some_and(|p| (p.x - side.right()).abs() < 5.0 && side.y_range().contains(p.y));
        let moving = ui.ctx().is_being_dragged(egui::Id::unique("side").with("__resize")) || (down && self.prefs.sidebar != side.width().round());
        let lit = ui.ctx().animate_bool_with_time(egui::Id::unique("side edge"), (near && !down) || moving, theme::MOTION);
        let line = Stroke::new(2.0, self.th.live.gamma_multiply(lit * 0.7));
        ui.painter().vline(side.right() - 1.0, side.y_range().shrink(10.0), line);
        if !down {
            self.prefs.sidebar = side.width().round();
        }
    }

    fn workspace(&self, ui: &Ui, tabbed: bool) -> Rect {
        let (area, th) = (ui.max_rect(), &self.th);
        let left = if self.sidebar { 0.0 } else { 8.0 };
        let top = if tabbed { 0.0 } else { 8.0 };
        let rect = Rect::from_min_max(area.min + vec2(left, top), area.max - vec2(8.0, 8.0));
        kit::panel(ui.painter(), th, rect);
        if tabbed && self.joint.span() > 0.0 {
            self.join(ui, rect.top());
        }

        rect
    }

    fn messages_panel(&mut self, ui: &mut Ui) {
        if self.unsaved.is_none() && self.banner.is_none() && self.warning().is_none() {
            return;
        }

        let th = self.th;
        Panel::top("messages").frame(Frame::NONE.fill(th.side)).show_separator_line(false).show(ui, |ui| self.messages(ui));
    }

    fn release_keys(&mut self) {
        let focused = |port: ViewportId| self.ctx.viewport_for(port, |v| v.input.focused);
        let typing = self.tabs.iter().filter(|t| t.status() == Status::Connected).any(|t| match t.undocked {
            true => t.typing && focused(viewport(t.id)),
            false => t.typing && Some(t.id) == self.active && focused(ViewportId::ROOT),
        });
        if self.dialog.is_some() || !typing {
            self.router.aim(None);
        }
    }
}
