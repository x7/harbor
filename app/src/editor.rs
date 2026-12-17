use std::path::PathBuf;

use egui::{Sense, Ui, pos2, vec2};
use harbor_core::model::*;
use harbor_core::secrets::{Sealed, Vault};

use crate::art;
use crate::icons::Icon;
use crate::kit::{self, Look};
use crate::shell::{self, Item};
use crate::theme::{BODY, Face, SMALL, TITLE, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Logon,
    Display,
    Local,
    Connection,
    Gateway,
    Security,
}

const PAGES: [(Page, Icon, &str, &str); 7] = [
    (Page::General, Icon::Monitor, "General", "Where the server is and what you call it."),
    (Page::Logon, Icon::Key, "Sign-in", "Who you are when the connection opens."),
    (Page::Display, Icon::Display, "Display", "How the remote desktop fits your window and how it looks."),
    (Page::Local, Icon::HardDrive, "Local resources", "What this computer shares with the server."),
    (Page::Connection, Icon::Link, "Connection", "What happens when a session starts or drops."),
    (Page::Gateway, Icon::Network, "Gateway", "For servers you can only reach through an RD Gateway."),
    (Page::Security, Icon::Shield, "Security", "How Harbor checks it's talking to the right server."),
];

const KEYBOARDS: &[(u32, &str)] = &[
    (0, "Decided by the server"),
    (0x0409, "English (US)"),
    (0x0809, "English (UK)"),
    (0x0407, "German"),
    (0x0807, "German (Switzerland)"),
    (0x040C, "French"),
    (0x080C, "French (Belgium)"),
    (0x1009, "French (Canada)"),
    (0x040A, "Spanish"),
    (0x080A, "Spanish (Latin America)"),
    (0x0410, "Italian"),
    (0x0816, "Portuguese"),
    (0x0416, "Portuguese (Brazil)"),
    (0x0413, "Dutch"),
    (0x0406, "Danish"),
    (0x0414, "Norwegian"),
    (0x041D, "Swedish"),
    (0x040B, "Finnish"),
    (0x0415, "Polish"),
    (0x0405, "Czech"),
    (0x040E, "Hungarian"),
    (0x0418, "Romanian"),
    (0x041F, "Turkish"),
    (0x0408, "Greek"),
    (0x0419, "Russian"),
    (0x0422, "Ukrainian"),
    (0x040D, "Hebrew"),
    (0x0411, "Japanese"),
    (0x0412, "Korean"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Defaults,
    New(Option<NodeId>),
    Existing(NodeId),
}

#[derive(Default)]
struct Secret {
    text: String,
    touched: bool,
}

struct Spot {
    id: Option<NodeId>,
    label: String,
    profile: Profile,
}

pub struct Editor {
    pub subject: Subject,
    pub node: Node,
    page: Page,
    address: String,
    base: Profile,
    parent: String,
    place: Option<NodeId>,
    groups: Vec<Spot>,
    logon_secret: Secret,
    gateway_secret: Secret,
    error: Option<String>,
    fresh: bool,
}

pub enum Outcome {
    Open,
    Cancel,
    Save { connect: bool },
    PickFolder,
}

fn password(ui: &mut Ui, th: &Theme, sealed: &mut Option<Sealed>, typed: &mut Secret) {
    let hint = if sealed.is_some() && !typed.touched { "Saved" } else { "Ask when connecting" };
    kit::labeled(ui, th, "Password", |ui| {
        ui.horizontal(|ui| {
            let tail = if sealed.is_some() { 38.0 } else { 0.0 };
            let width = ui.available_width() - tail;
            if kit::secret(ui, th, &mut typed.text, hint, width).changed() {
                typed.touched = true;
            }

            if sealed.is_some() && kit::icon_button(ui, th, Icon::X, "Forget the saved password").clicked() {
                *sealed = None;
                *typed = Secret::default();
            }
        });
    });
}

fn labeled_field(ui: &mut Ui, th: &Theme, label: &str, value: &mut String, hint: &str) -> egui::Response {
    kit::labeled(ui, th, label, |ui| {
        let width = ui.available_width();

        kit::field(ui, th, value, hint, width)
    })
}

fn labeled_choice<T: PartialEq + Copy, S: AsRef<str>>(ui: &mut Ui, th: &Theme, label: &str, value: &mut T, options: &[(T, S)]) {
    kit::labeled(ui, th, label, |ui| {
        let width = ui.available_width();
        kit::choice(ui, th, label, value, options, width);
    });
}

fn identity(ui: &mut Ui, th: &Theme, username: &mut String, domain: &mut String) {
    kit::pair(
        ui,
        |ui| {
            labeled_field(ui, th, "User name", username, "");
        },
        |ui| {
            labeled_field(ui, th, "Domain", domain, "Optional");
        },
    );
    ui.add_space(18.0);
}

fn logon_page(ui: &mut Ui, th: &Theme, l: &mut Logon, typed: &mut Secret) {
    identity(ui, th, &mut l.username, &mut l.domain);
    password(ui, th, &mut l.password, typed);
    ui.add_space(10.0);
    kit::para(ui, "Saved passwords are encrypted on this computer. Leave it empty to be asked each time.", SMALL, th.dim);
}

const FITS: [(ResizeMode, &str); 3] = [(ResizeMode::Match, "Match the window"), (ResizeMode::Scale, "Scale to fit"), (ResizeMode::Fixed, "Scroll")];

fn display_page(ui: &mut Ui, th: &Theme, d: &mut Display) {
    kit::labeled(ui, th, "When the window changes size", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let width = ((ui.available_width() - 24.0) / 3.0).floor();
            for (mode, label) in FITS {
                if art::fit(ui, th, mode, d.docked == mode, label, width) {
                    d.docked = mode;
                }
            }
        });
    });
    ui.add_space(14.0);
    let depths = [(32, "32 bit"), (24, "24 bit"), (16, "16 bit"), (15, "15 bit")];
    kit::pair(
        ui,
        |ui| labeled_choice(ui, th, "In its own window", &mut d.undocked, &FITS),
        |ui| labeled_choice(ui, th, "Colors", &mut d.color_depth, &depths),
    );
    ui.add_space(18.0);
    let sizes = [(1, "Small"), (2, "Medium"), (3, "Large"), (4, "Larger"), (5, "Largest")];
    let own_size = d.docked != ResizeMode::Match || d.undocked != ResizeMode::Match;
    kit::pair(
        ui,
        |ui| labeled_choice(ui, th, "Preview size in the list", &mut d.thumbnail_scale, &sizes),
        |ui| {
            if own_size {
                fixed_size(ui, th, &mut d.width, &mut d.height);
            }
        },
    );
    kit::divide(ui, th);
    kit::toggle(ui, th, &mut d.match_scaling, "Scale text to suit this screen", "");
    kit::toggle(ui, th, &mut d.font_smoothing, "Smooth fonts", "");
    kit::toggle(ui, th, &mut d.wallpaper, "Desktop background", "");
    kit::toggle(ui, th, &mut d.themes, "Visual styles", "");
    kit::toggle(ui, th, &mut d.animations, "Animations and window contents while dragging", "");
}

fn fixed_size<T: egui::emath::Numeric>(ui: &mut Ui, th: &Theme, width: &mut T, height: &mut T) {
    kit::labeled(ui, th, "Remote desktop size", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(76.0, 36.0);
            ui.add(egui::DragValue::new(width).range(200..=8192));
            kit::text(ui, "by", BODY, Face::Regular, th.dim);
            ui.add(egui::DragValue::new(height).range(200..=8192));
        });
    });
}

fn local_page(ui: &mut Ui, th: &Theme, l: &mut Local, pick: &mut bool) {
    let audio = [(Audio::Here, "Play on this computer"), (Audio::Server, "Play on the server"), (Audio::Off, "Don't play")];
    kit::pair(
        ui,
        |ui| labeled_choice(ui, th, "Sound", &mut l.audio, &audio),
        |ui| labeled_choice(ui, th, "Keyboard layout", &mut l.keyboard, KEYBOARDS),
    );
    if cfg!(windows) {
        ui.add_space(18.0);
        let keys = [(SystemKeys::FullScreen, "The server, in full screen"), (SystemKeys::Always, "The server, always"), (SystemKeys::Here, "This computer")];
        labeled_choice(ui, th, "Windows key and Alt+Tab go to", &mut l.system_keys, &keys);
    }

    kit::divide(ui, th);
    shell::caption(ui, th, "Let the server use");
    kit::toggle(ui, th, &mut l.clipboard, "Clipboard", "Copy and paste in both directions.");
    kit::toggle(ui, th, &mut l.microphone, "Microphone", "");
    kit::toggle(ui, th, &mut l.printers, "Printers", "");
    if cfg!(windows) {
        kit::toggle(ui, th, &mut l.smart_cards, "Smart cards", "");
    }

    kit::divide(ui, th);
    folders(ui, th, l, pick);
}

fn folders(ui: &mut Ui, th: &Theme, l: &mut Local, pick: &mut bool) {
    let single = !cfg!(windows);
    shell::caption(ui, th, if single { "Shared folder" } else { "Shared folders and drives" });
    let mut gone = None;
    for (idx, path) in l.folders.iter().enumerate() {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 38.0, 34.0), Sense::hover());
            kit::icon(ui.painter(), pos2(rect.left() + 9.0, rect.center().y), Icon::Folder, 16.0, th.dim);
            kit::line(ui, pos2(rect.left() + 28.0, rect.center().y), &path.display().to_string(), BODY, Face::Regular, th.text, rect.width() - 34.0);
            if kit::icon_button(ui, th, Icon::X, "Stop sharing").clicked() {
                gone = Some(idx);
            }
        });
    }

    if let Some(idx) = gone {
        l.folders.remove(idx);
    }

    if single && !l.folders.is_empty() {
        return;
    }

    ui.add_space(6.0);
    if kit::button_with(ui, th, "Choose a folder", Some(Icon::Plus), Look::Plain, ui.is_enabled()).clicked() {
        *pick = true;
    }
}

fn connection_page(ui: &mut Ui, th: &Theme, c: &mut Connection) {
    kit::toggle(ui, th, &mut c.reconnect, "Reconnect by itself", "Keeps trying when the network drops, and picks up where you left off.");
    kit::toggle(ui, th, &mut c.console, "Connect to the administrative session", "Works even when the server has no free sessions left.");
    kit::divide(ui, th);
    labeled_field(ui, th, "Start this program instead of the desktop", &mut c.start_program, "Show the desktop");
    ui.add_space(18.0);
    labeled_field(ui, th, "In this folder", &mut c.work_dir, "Optional");
    ui.add_space(18.0);
    labeled_field(ui, th, "Load balancing info", &mut c.load_balance, "Only if your administrator gave you one");
}

fn gateway_page(ui: &mut Ui, th: &Theme, g: &mut Gateway, typed: &mut Secret) {
    kit::radio(ui, th, &mut g.mode, &[
        (GatewayMode::Off, "Don't use a gateway", "Connect to the server directly."),
        (GatewayMode::WhenNeeded, "Only when it's needed", "Try directly first, then go through the gateway."),
        (GatewayMode::Always, "Always", "Every connection goes through the gateway."),
    ]);
    if g.mode == GatewayMode::Off {
        return;
    }

    kit::divide(ui, th);
    labeled_field(ui, th, "Gateway address", &mut g.host, "gateway.example.com");
    ui.add_space(10.0);
    kit::toggle(ui, th, &mut g.same_logon, "Sign in with the same user as the server", "");
    if g.same_logon {
        return;
    }

    ui.add_space(10.0);
    identity(ui, th, &mut g.username, &mut g.domain);
    password(ui, th, &mut g.password, typed);
}

fn security_page(ui: &mut Ui, th: &Theme, s: &mut Security) {
    shell::caption(ui, th, "When a certificate isn't recognized");
    kit::radio(ui, th, &mut s.certificate, &[
        (CertPolicy::Ask, "Ask once, then remember", "You see the fingerprint and decide. Harbor warns you if it ever changes."),
        (CertPolicy::Strict, "Refuse to connect", "Only servers with a certificate this computer already trusts."),
        (CertPolicy::Ignore, "Connect anyway", "Not safe. Nothing stops another machine from posing as this server."),
    ]);
    kit::divide(ui, th);
    kit::toggle(ui, th, &mut s.nla, "Sign in before the session opens (NLA)", "Almost every server needs this. Turn it off for old ones that only show the Windows sign-in screen.");
}

fn section<T: Clone>(ui: &mut Ui, slot: &mut Option<T>, base: &T, body: impl FnOnce(&mut Ui, &mut T)) {
    let mut shown = slot.clone().unwrap_or_else(|| base.clone());
    ui.add_enabled_ui(slot.is_some(), |ui| body(ui, &mut shown));
    if slot.is_some() {
        *slot = Some(shown);
    }
}

fn own<T: Clone>(slot: &mut Option<T>, base: &T, on: bool) {
    *slot = on.then(|| slot.clone().unwrap_or_else(|| base.clone()));
}

fn spots(lib: &Library, nodes: &[Node], moving: Option<NodeId>, above: &str, out: &mut Vec<Spot>) {
    for node in nodes.iter().filter(|n| n.is_group() && Some(n.id) != moving) {
        let label = format!("{above}{}", node.label());
        let below = format!("{label} / ");
        out.push(Spot { id: Some(node.id), label, profile: lib.inherited(Some(node.id)) });
        spots(lib, node.children(), moving, &below, out);
    }
}

impl Editor {
    pub fn new(lib: &Library, subject: Subject, node: Node) -> Self {
        let parent = match subject {
            Subject::Defaults => None,
            Subject::New(parent) => parent,
            Subject::Existing(id) => lib.parent(id),
        };
        let base = match subject {
            Subject::Defaults => lib.defaults.clone(),
            _ => lib.inherited(parent),
        };
        let mut groups = vec![Spot { id: None, label: "No group".into(), profile: lib.inherited(None) }];
        let moving = match subject {
            Subject::Existing(id) => Some(id),
            _ => None,
        };
        spots(lib, &lib.nodes, moving, "", &mut groups);
        let address = node.as_server().map(Server::address).unwrap_or_default();
        let page = if subject == Subject::Defaults { Page::Logon } else { Page::General };

        let mut editor = Self { subject, node, page, address, base, parent: String::new(), place: parent, groups, logon_secret: Secret::default(), gateway_secret: Secret::default(), error: None, fresh: true };
        editor.parent = editor.parent_name();

        editor
    }

    pub fn defaults(lib: &Library) -> Self {
        let d = lib.defaults.clone();
        let mut node = Node::group("Default settings", Vec::new());
        node.settings = Overrides {
            logon: Some(d.logon),
            gateway: Some(d.gateway),
            connection: Some(d.connection),
            display: Some(d.display),
            local: Some(d.local),
            security: Some(d.security),
        };

        Self::new(lib, Subject::Defaults, node)
    }

    pub fn add_folder(&mut self, path: PathBuf) {
        let local = self.node.settings.local.get_or_insert_with(|| self.base.local.clone());
        if !local.folders.contains(&path) {
            local.folders.push(path);
        }
    }

    pub fn place(&self) -> Option<NodeId> {
        self.place
    }

    fn parent_name(&self) -> String {
        let spot = self.groups.iter().find(|g| g.id == self.place && g.id.is_some());

        spot.map_or("the defaults", |g| g.label.rsplit(" / ").next().unwrap_or_default()).to_string()
    }

    fn rehome(&mut self) {
        if let Some(spot) = self.groups.iter().find(|g| g.id == self.place) {
            self.base = spot.profile.clone();
        }

        self.parent = self.parent_name();
    }

    fn title(&self) -> String {
        match (self.subject, self.node.is_group()) {
            (Subject::Defaults, _) => "Default settings".to_string(),
            (Subject::New(_), true) => "New group".to_string(),
            (Subject::New(_), false) => "New server".to_string(),
            _ => self.node.label().to_string(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, th: &Theme) -> Outcome {
        let areas = shell::areas(ui, th, true);
        let pages: Vec<_> = PAGES.iter().filter(|(page, ..)| self.subject != Subject::Defaults || *page != Page::General).collect();
        let items: Vec<Item> = pages.iter().map(|(page, icon, label, _)| Item { icon: self.face(*page, *icon), label, own: self.owns(*page) }).collect();
        let at = pages.iter().position(|(page, ..)| *page == self.page).unwrap_or(0);
        if let Some(idx) = shell::nav(ui, th, areas.nav, &self.title(), &items, at) {
            self.page = pages[idx].0;
        }

        let (page, _, label, about) = PAGES.iter().find(|(page, ..)| *page == self.page).expect("every page is listed");
        let about = if *page == Page::General && self.node.is_group() { "Servers inside a group can use its settings." } else { about };
        let mut out = Outcome::Open;
        if shell::heading(ui, th, areas.head, label, about) {
            out = Outcome::Cancel;
        }

        self.source(ui, th, areas.head);
        let mut pick = false;
        shell::body(ui, areas.body, *page as usize, |ui| self.page(ui, th, &mut pick));
        if pick {
            out = Outcome::PickFolder;
        }

        match kit::at(ui, areas.foot, |ui| self.footer(ui, th)) {
            Outcome::Open => out,
            done => done,
        }
    }

    fn face(&self, page: Page, icon: Icon) -> Icon {
        match page == Page::General && self.node.is_group() {
            true => Icon::Folder,
            false => icon,
        }
    }

    fn owns(&self, page: Page) -> bool {
        self.subject != Subject::Defaults && self.has(page)
    }

    fn has(&self, page: Page) -> bool {
        let set = &self.node.settings;
        match page {
            Page::General => false,
            Page::Logon => set.logon.is_some(),
            Page::Display => set.display.is_some(),
            Page::Local => set.local.is_some(),
            Page::Connection => set.connection.is_some(),
            Page::Gateway => set.gateway.is_some(),
            Page::Security => set.security.is_some(),
        }
    }

    fn source(&mut self, ui: &mut Ui, th: &Theme, head: egui::Rect) {
        if self.subject == Subject::Defaults || self.page == Page::General {
            return;
        }

        let mut mine = self.has(self.page);
        let here = if self.node.is_group() { "Set for this group" } else { "Set for this server" };
        let options = [(false, format!("Same as {}", self.parent)), (true, here.to_string())];
        let width = 196.0;
        let rect = egui::Rect::from_min_size(pos2(head.right() - 54.0 - width, head.top() + 14.0), vec2(width, 36.0));
        if !kit::at(ui, rect, |ui| kit::choice(ui, th, "source", &mut mine, &options, width)) {
            return;
        }

        let (set, base) = (&mut self.node.settings, &self.base);
        match self.page {
            Page::General => {}
            Page::Logon => own(&mut set.logon, &base.logon, mine),
            Page::Display => own(&mut set.display, &base.display, mine),
            Page::Local => own(&mut set.local, &base.local, mine),
            Page::Connection => own(&mut set.connection, &base.connection, mine),
            Page::Gateway => own(&mut set.gateway, &base.gateway, mine),
            Page::Security => own(&mut set.security, &base.security, mine),
        }
    }

    fn page(&mut self, ui: &mut Ui, th: &Theme, pick: &mut bool) {
        let (set, base) = (&mut self.node.settings, &self.base);
        match self.page {
            Page::General => self.general(ui, th),
            Page::Logon => section(ui, &mut set.logon, &base.logon, |ui, l| logon_page(ui, th, l, &mut self.logon_secret)),
            Page::Display => section(ui, &mut set.display, &base.display, |ui, d| display_page(ui, th, d)),
            Page::Local => section(ui, &mut set.local, &base.local, |ui, l| local_page(ui, th, l, pick)),
            Page::Connection => section(ui, &mut set.connection, &base.connection, |ui, c| connection_page(ui, th, c)),
            Page::Gateway => section(ui, &mut set.gateway, &base.gateway, |ui, g| gateway_page(ui, th, g, &mut self.gateway_secret)),
            Page::Security => section(ui, &mut set.security, &base.security, |ui, s| security_page(ui, th, s)),
        }
    }

    fn hint(&self, ui: &mut Ui, th: &Theme, words: &str) {
        ui.add_space(6.0);
        match &self.error {
            Some(error) => kit::text(ui, error, SMALL, Face::Medium, th.red),
            None => kit::text(ui, words, SMALL, Face::Regular, th.dim),
        };
        ui.add_space(16.0);
    }

    fn general(&mut self, ui: &mut Ui, th: &Theme) {
        let server = !self.node.is_group();
        let before = self.place;
        if server {
            let address = labeled_field(ui, th, "Address", &mut self.address, "");
            if self.fresh {
                address.request_focus();
            }

            self.hint(ui, th, "A name or an IP address. Add :port if it isn't 3389.");
        }

        let hint = if server { self.address.clone() } else { String::new() };
        let options: Vec<(Option<NodeId>, &str)> = self.groups.iter().map(|g| (g.id, g.label.as_str())).collect();
        let mut named = None;
        kit::pair(
            ui,
            |ui| named = Some(labeled_field(ui, th, "Name", &mut self.node.name, &hint)),
            |ui| labeled_choice(ui, th, if server { "Group" } else { "Inside" }, &mut self.place, &options),
        );
        if let Some(name) = named.filter(|_| self.fresh && !server) {
            name.request_focus();
        }

        self.fresh = false;
        if before != self.place {
            self.rehome();
        }

        match server {
            true => ui.add_space(18.0),
            false => self.hint(ui, th, ""),
        }
        kit::labeled(ui, th, "Notes", |ui| {
            let width = ui.available_width();
            let edit = egui::TextEdit::multiline(&mut self.node.notes).hint_text("Anything worth remembering").desired_rows(if server { 3 } else { 6 });
            kit::boxed(ui, th, edit, width, 9.0);
        });
        if server {
            kit::divide(ui, th);
            self.signs_in(ui, th);
        }
    }

    fn signs_in(&mut self, ui: &mut Ui, th: &Theme) {
        let own = self.node.settings.logon.is_some();
        let logon = self.node.settings.logon.as_ref().unwrap_or(&self.base.logon);
        let (who, how) = match (logon.username.is_empty(), own) {
            (true, _) => ("No user set".to_string(), "You'll be asked when connecting.".to_string()),
            (false, true) => (logon.username.clone(), "Set for this server.".to_string()),
            (false, false) => (logon.username.clone(), format!("Same as {}.", self.parent)),
        };
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        kit::line(ui, rect.min + vec2(0.0, 9.0), "Signs in as", SMALL, Face::Medium, th.soft, 200.0);
        let used = kit::line(ui, rect.min + vec2(0.0, 34.0), &who, TITLE, Face::Bold, th.text, rect.width() * 0.45);
        kit::line(ui, rect.min + vec2(used + 9.0, 35.0), &how, BODY, Face::Regular, th.dim, rect.width() - used - 170.0);
        let label = if own { "Edit sign-in" } else { "Use another user" };
        let place = egui::Rect::from_min_max(pos2(rect.right() - 170.0, rect.top() + 8.0), rect.max);
        let layout = egui::UiBuilder::new().max_rect(place).layout(egui::Layout::right_to_left(egui::Align::Center));
        if ui.scope_builder(layout, |ui| kit::button(ui, th, label, Look::Plain)).inner.clicked() {
            self.node.settings.logon.get_or_insert_with(|| self.base.logon.clone());
            self.page = Page::Logon;
        }
    }

    fn footer(&mut self, ui: &mut Ui, th: &Theme) -> Outcome {
        let mut out = Outcome::Open;
        let fresh_server = matches!(self.subject, Subject::New(_)) && !self.node.is_group();
        let typing = ui.memory(|m| m.focused()).is_some();
        let chord = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.page == Page::General && !typing;
        let keys = kit::chord("Enter");
        ui.horizontal_centered(|ui| {
            if kit::button_keys(ui, th, "Cancel", "Esc", Look::Quiet).clicked() {
                out = Outcome::Cancel;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(4.0);
                let go = fresh_server && kit::button_keys(ui, th, "Save and connect", &keys, Look::Primary).clicked();
                let save = match fresh_server {
                    true => kit::button(ui, th, "Save", Look::Plain).clicked(),
                    false => kit::button_keys(ui, th, "Save", &keys, Look::Primary).clicked(),
                };
                if (go || save || enter || chord) && self.check() {
                    out = Outcome::Save { connect: go || (chord && fresh_server) };
                }
            });
        });

        out
    }

    fn check(&mut self) -> bool {
        self.error = None;
        self.node.name = self.node.name.trim().to_string();
        if self.node.is_group() && self.node.name.is_empty() {
            self.error = Some("Give the group a name.".into());
        }

        let (host, port) = split_address(&self.address);
        if let Some(server) = self.node.as_server_mut() {
            (server.host, server.port) = (host.clone(), port);
            if host.is_empty() || host.contains(char::is_whitespace) {
                self.error = Some("Enter the server's name or IP address.".into());
            }
        }

        if self.error.is_some() {
            self.page = Page::General;
        }

        self.error.is_none()
    }

    pub fn seal(&mut self, vault: &Vault) -> anyhow::Result<()> {
        let set = &mut self.node.settings;
        let slots = [(set.logon.as_mut().map(|l| &mut l.password), &self.logon_secret), (set.gateway.as_mut().map(|g| &mut g.password), &self.gateway_secret)];
        for (slot, typed) in slots {
            let Some(slot) = slot.filter(|_| typed.touched) else {
                continue;
            };
            *slot = match typed.text.is_empty() {
                true => None,
                false => Some(vault.seal(&typed.text)?),
            };
        }

        Ok(())
    }
}
