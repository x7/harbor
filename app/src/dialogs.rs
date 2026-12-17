use egui::{Sense, Ui, pos2, vec2};
use harbor_core::hosts::Hosts;
use harbor_core::secrets::Place;
use harbor_core::store::{Backup, Store};

use crate::app::Cmd;
use crate::icons::Icon;
use crate::kit::{self, Look};
use crate::prefs::{self, Prefs};
use crate::shell::{self, Item};
use crate::theme::{BODY, Face, RADIUS, TITLE, Theme};

pub struct Saved<'a> {
    pub store: &'a Store,
    pub hosts: &'a Hosts,
    pub place: Place,
}

pub struct Settings {
    backups: Vec<Backup>,
    page: usize,
}

const PAGES: [(Icon, &str, &str); 5] = [
    (Icon::Tune, "General", "How Harbor looks and behaves."),
    (Icon::Rack, "Server list", "Where your list is kept, and how to move it."),
    (Icon::History, "Backups", "The last 30 changes, plus one copy a day for 60 days."),
    (Icon::Shield, "Security", "Saved passwords and trusted certificates."),
    (Icon::Keyboard, "Shortcuts", "Everything you can do without the mouse."),
];

fn shortcuts() -> Vec<(&'static str, Vec<(String, &'static str)>)> {
    let chord = kit::chord;

    vec![
        ("Getting around", vec![
            (chord("K"), "Find a server, or connect to an address"),
            (chord("1"), "All servers"),
            (chord("2"), "Favorites"),
            (chord("3"), "Recent"),
            (chord("B"), "Show or hide the sidebar"),
            (chord(","), "Settings"),
        ]),
        ("Server list", vec![
            ("Enter".into(), "Connect to the selected server"),
            (chord("N"), "New server"),
            (chord("G"), "New group"),
            (chord("O"), "Import .rdg or .rdp files"),
            (chord("E"), "Edit"),
            (chord("D"), "Add to or remove from favorites"),
            (chord("C"), "Copy address"),
            ("Delete".into(), "Delete"),
        ]),
        ("Sessions", vec![
            ("Ctrl+Alt+Enter".into(), "Full screen on or off"),
            ("Ctrl+Alt+Right".into(), "Next session"),
            ("Ctrl+Alt+Left".into(), "Previous session"),
            ("Ctrl+Alt+Home".into(), "Give the keyboard back to this computer"),
            (chord("W"), "Close the session, when it isn't taking your keys"),
        ]),
    ]
}

impl Settings {
    pub fn new(store: &Store) -> Self {
        Self { backups: store.backups(), page: 0 }
    }

    pub fn show(&mut self, ui: &mut Ui, th: &Theme, prefs: &mut Prefs, saved: Saved, cmds: &mut Vec<Cmd>) {
        let areas = shell::areas(ui, th, false);
        let items = PAGES.map(|(icon, label, _)| Item { icon, label, own: false });
        if let Some(page) = shell::nav(ui, th, areas.nav, "Settings", &items, self.page) {
            self.page = page;
        }

        let (_, label, about) = PAGES[self.page];
        if shell::heading(ui, th, areas.head, label, about) {
            cmds.push(Cmd::CloseDialog);
        }

        shell::body(ui, areas.body, self.page, |ui| match self.page {
            0 => general(ui, th, prefs, cmds),
            1 => storage(ui, th, saved.store, cmds),
            2 => self.history(ui, th, cmds),
            3 => security(ui, th, &saved, cmds),
            _ => keys(ui, th),
        });
    }

    fn history(&self, ui: &mut Ui, th: &Theme, cmds: &mut Vec<Cmd>) {
        if self.backups.is_empty() {
            kit::para(ui, "No backups yet. The first one is made when you add a server.", BODY, th.dim);

            return;
        }

        for backup in &self.backups {
            self.backup(ui, th, backup, cmds);
        }
    }

    fn backup(&self, ui: &mut Ui, th: &Theme, backup: &Backup, cmds: &mut Vec<Cmd>) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let wide = rect.expand2(vec2(10.0, 0.0));
        ui.painter().rect_filled(wide, RADIUS, kit::fill(th, &resp));
        kit::focus(ui, th, wide, &resp);
        let y = rect.center().y;
        let when = backup.taken.format("%a %-d %b %Y, %H:%M:%S").to_string();
        let count = match backup.servers {
            1 => "1 server".into(),
            n => format!("{n} servers"),
        };
        kit::line(ui, pos2(rect.left(), y), &when, BODY, Face::Regular, th.text, 240.0);
        kit::line(ui, pos2(rect.left() + 260.0, y), &count, BODY, Face::Regular, th.dim, 120.0);
        if resp.hovered() || resp.has_focus() {
            kit::line_right(ui, pos2(rect.right(), y), "Restore", BODY, Face::Medium, th.live, 80.0);
        }

        if kit::hand(resp).clicked() {
            cmds.push(Cmd::Restore(backup.clone()));
        }
    }
}

fn general(ui: &mut Ui, th: &Theme, prefs: &mut Prefs, cmds: &mut Vec<Cmd>) {
    let looks = [(prefs::Look::System, "Same as the system"), (prefs::Look::Light, "Light"), (prefs::Look::Dark, "Dark")];
    kit::labeled(ui, th, "Appearance", |ui| kit::choice(ui, th, "look", &mut prefs.look, &looks, 260.0));
    kit::divide(ui, th);
    kit::toggle(ui, th, &mut prefs.thumbnails, "Live previews in the server list", "Shows what's on screen in the sessions you have open.");
    kit::toggle(ui, th, &mut prefs.compact, "Compact rows", "Fits more servers on screen.");
    kit::toggle(ui, th, &mut prefs.confirm_quit, "Ask before closing while sessions are connected", "");
    if cfg!(target_os = "macos") {
        kit::toggle(ui, th, &mut prefs.command_is_ctrl, "Use ⌘ as Ctrl inside sessions", "");
    }

    kit::divide(ui, th);
    shell::caption(ui, th, "Default settings");
    kit::para(ui, "Servers and groups start from these until you set something of their own.", BODY, th.dim);
    ui.add_space(12.0);
    if kit::button(ui, th, "Edit default settings", Look::Plain).clicked() {
        cmds.push(Cmd::EditDefaults);
    }
}

fn storage(ui: &mut Ui, th: &Theme, store: &Store, cmds: &mut Vec<Cmd>) {
    shell::caption(ui, th, "Kept in");
    kit::para(ui, &store.path().display().to_string(), BODY, th.text);
    kit::divide(ui, th);
    shell::caption(ui, th, "Bring servers in");
    kit::para(ui, "Opens RDCMan lists (.rdg) and single connections (.rdp). You can also drop files on the window.", BODY, th.dim);
    ui.add_space(12.0);
    if kit::button_with(ui, th, "Import", Some(Icon::Download), Look::Plain, true).clicked() {
        cmds.push(Cmd::PickImport(None));
    }

    kit::divide(ui, th);
    shell::caption(ui, th, "Take a copy");
    kit::para(ui, "Passwords are left out, so it's safe to hand to someone else.", BODY, th.dim);
    ui.add_space(12.0);
    if kit::button_with(ui, th, "Save a copy", Some(Icon::Upload), Look::Plain, true).clicked() {
        cmds.push(Cmd::PickExport);
    }
}

fn security(ui: &mut Ui, th: &Theme, saved: &Saved, cmds: &mut Vec<Cmd>) {
    let kept = match saved.place {
        Place::Keychain => "Encrypted. The key is in this computer's keychain.",
        Place::File => "Encrypted. No keychain was found, so the key is in a file only your account can read.",
    };
    shell::caption(ui, th, "Saved passwords");
    kit::para(ui, kept, BODY, th.dim);
    kit::divide(ui, th);
    let count = match saved.hosts.len() {
        0 => "You haven't trusted any certificates yet.".to_string(),
        1 => "Harbor remembers 1 certificate and warns you if it changes.".to_string(),
        n => format!("Harbor remembers {n} certificates and warns you if one changes."),
    };
    shell::caption(ui, th, "Trusted certificates");
    kit::para(ui, &count, BODY, th.dim);
    ui.add_space(12.0);
    if kit::button_with(ui, th, "Forget them all", None, Look::Danger, !saved.hosts.is_empty()).clicked() {
        cmds.push(Cmd::ForgetCertificates);
    }
}

fn keys(ui: &mut Ui, th: &Theme) {
    for (idx, (title, list)) in shortcuts().into_iter().enumerate() {
        if idx > 0 {
            kit::divide(ui, th);
        }

        shell::caption(ui, th, title);
        for (keys, label) in list {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
            kit::line(ui, rect.left_center(), label, BODY, Face::Regular, th.text, rect.width() - 140.0);
            kit::cap(ui, th, rect.right_center(), &keys);
        }
    }
}

pub fn quit(ui: &mut Ui, th: &Theme, live: usize, cmds: &mut Vec<Cmd>) {
    egui::Frame::new().inner_margin(24.0).show(ui, |ui| ask(ui, th, live, cmds));
}

fn ask(ui: &mut Ui, th: &Theme, live: usize, cmds: &mut Vec<Cmd>) {
    ui.set_width(400.0);
    let title = match live {
        1 => "Close Harbor and disconnect 1 session?".to_string(),
        n => format!("Close Harbor and disconnect {n} sessions?"),
    };
    kit::text(ui, &title, TITLE, Face::Bold, th.text);
    kit::para(ui, "Programs on the servers keep running. You can connect again and pick up where you left off.", BODY, th.dim);
    ui.add_space(14.0);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), kit::CONTROL), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if kit::button(ui, th, "Close Harbor", Look::Primary).clicked() {
            cmds.push(Cmd::Quit);
        }

        if kit::button_keys(ui, th, "Cancel", "Esc", Look::Quiet).clicked() {
            cmds.push(Cmd::CloseDialog);
        }
    });
}
