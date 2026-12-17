use std::time::{Duration, Instant};

use egui::{Align2, Color32, CursorIcon, CustomCursorImage, Event, Frame, Key, MouseWheelUnit, PointerButton, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use harbor_core::hosts::{self, Trust};
use harbor_core::model::{ResizeMode, SystemKeys};
use harbor_engine::{Cursor, MouseButton, Phase, Scancode, Screen, Session};

use crate::app::Cmd;
use crate::icons::Icon;
use crate::keymap::{ALT, CTRL, DELETE, ESC, PRINT, SHIFT, TAB, WIN};
use crate::keys::Router;
use crate::kit::{self, Look};
use crate::marks;
use crate::tabs::{Status, Tab};
use crate::theme::{BODY, CODE, Face, SMALL, TITLE, Theme, font};

const SETTLE: Duration = Duration::from_millis(150);
const SETTLE_SLOW: Duration = Duration::from_millis(700);
const BAR_LINGER: Duration = Duration::from_millis(900);

pub struct Scene<'a> {
    pub th: &'a Theme,
    pub router: &'a Router,
    pub trust: &'a dyn Fn(&str, &str) -> Trust,
    pub cmds: &'a mut Vec<Cmd>,
    pub keyboard: bool,
}

pub fn measure(ctx: &egui::Context, size: Vec2) -> Screen {
    let ppp = ctx.pixels_per_point();
    let px = |points: f32| ((points * ppp).round() as u32).clamp(200, 8192) as u16;

    Screen { width: px(size.x) & !1, height: px(size.y), scale: ((ppp * 100.0).round() as u32).clamp(100, 500) }
}

pub fn combos() -> [(&'static str, Vec<Scancode>); 6] {
    [
        ("Ctrl + Alt + Del", vec![CTRL, ALT, DELETE]),
        ("Ctrl + Shift + Esc", vec![CTRL, SHIFT, ESC]),
        ("Alt + Tab", vec![ALT, TAB]),
        ("Windows key", vec![WIN]),
        ("Windows + R", vec![WIN, Scancode::from_u8(false, 0x13)]),
        ("Print Screen", vec![PRINT]),
    ]
}

pub fn show(ui: &mut Ui, tab: &mut Tab, scene: &mut Scene) {
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, 0.0, scene.th.stage);
    tab.set_visible(true);
    follow_size(ui, tab, area);
    if tab.mode() == ResizeMode::Fixed {
        egui::ScrollArea::both().id_salt(("fixed", tab.id)).scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR).auto_shrink(false).show(ui, |ui| screen(ui, tab, scene, true));
    }

    if tab.mode() != ResizeMode::Fixed {
        screen(ui, tab, scene, false);
    }

    overlay(ui, tab, scene, area);
}

fn follow_size(ui: &Ui, tab: &mut Tab, area: Rect) {
    let wanted = tab.screen_for(measure(ui.ctx(), area.size()));
    let Some(session) = tab.session.clone() else {
        return;
    };
    let mut session = session.borrow_mut();
    if session.screen() == wanted || session.phase() != Phase::Connected {
        tab.wanted = None;

        return;
    }

    if ui.input(|i| i.pointer.primary_down()) {
        tab.wanted = None;

        return;
    }

    let since = match tab.wanted {
        Some((screen, at)) if screen == wanted => at,
        _ => Instant::now(),
    };
    tab.wanted = Some((wanted, since));
    let slow = session.state().reconnects > 0;
    let settle = if slow { SETTLE_SLOW } else { SETTLE };
    if since.elapsed() >= settle {
        session.resize(wanted);
        tab.wanted = None;

        return;
    }

    ui.ctx().request_repaint_after(settle - since.elapsed());
}

fn place(ui: &Ui, size: [usize; 2], fixed: bool) -> (Rect, bool) {
    let area = ui.available_rect_before_wrap();
    let ppp = ui.ctx().pixels_per_point();
    let natural = vec2(size[0] as f32, size[1] as f32) / ppp;
    let exact = fixed || ((natural.x - area.width()).abs() * ppp < 2.5 && (natural.y - area.height()).abs() * ppp < 2.5);
    let scale = match exact {
        true => 1.0,
        false => (area.width() / natural.x).min(area.height() / natural.y),
    };
    let shown = natural * scale;
    let room = (area.size() - shown).max(Vec2::ZERO) * 0.5;
    let corner = if exact && !fixed { area.min } else { area.min + room };
    let snapped = pos2((corner.x * ppp).round() / ppp, (corner.y * ppp).round() / ppp);

    (Rect::from_min_size(snapped, shown), exact)
}

fn screen(ui: &mut Ui, tab: &mut Tab, scene: &mut Scene, fixed: bool) {
    let smooth = tab.smooth;
    let Some(mut texture) = tab.texture(ui.ctx(), smooth) else {
        return;
    };
    let (rect, exact) = place(ui, texture.resolution(), fixed);
    if smooth == exact {
        texture = tab.texture(ui.ctx(), !exact).unwrap_or(texture);
    }

    if fixed {
        ui.allocate_rect(rect, Sense::hover());
    }

    let live = tab.status() == Status::Connected;
    let tint = if live { Color32::WHITE } else { Color32::from_gray(110) };
    ui.painter().image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
    if !live {
        return;
    }

    let resp = ui.interact(rect, egui::Id::unique(("screen", tab.id)), Sense::click_and_drag());
    let Some(session) = tab.session.clone() else {
        return;
    };
    take_keyboard(ui, tab, &resp, scene.keyboard);
    if tab.typing && ui.input(|i| i.focused) {
        scene.router.aim(Some(&session));
        scene.router.grab_system_keys(match tab.profile.local.system_keys {
            SystemKeys::Here => false,
            SystemKeys::FullScreen => tab.fullscreen,
            SystemKeys::Always => true,
        });
    }

    let size = texture.resolution();
    let mut session = session.borrow_mut();
    pointer(ui, &resp, rect, size, &mut session);
    if resp.hovered() {
        cursor(ui, &session);
    }

    session.flush();
    if session.has_pending() {
        ui.ctx().request_repaint_after(Duration::from_millis(5));
    }
}

fn take_keyboard(ui: &Ui, tab: &mut Tab, resp: &Response, wanted: bool) {
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let other = ui.ctx().memory(|m| m.focused());
    if wanted || (pressed && resp.contains_pointer()) {
        tab.typing = true;
        if let Some(id) = other {
            ui.ctx().memory_mut(|m| m.surrender_focus(id));
        }

        return;
    }

    if pressed || other.is_some_and(|id| id != resp.id) {
        tab.typing = false;
    }
}

fn remote_button(button: PointerButton) -> MouseButton {
    match button {
        PointerButton::Primary => MouseButton::Left,
        PointerButton::Secondary => MouseButton::Right,
        PointerButton::Middle => MouseButton::Middle,
        PointerButton::Extra1 => MouseButton::X1,
        PointerButton::Extra2 => MouseButton::X2,
    }
}

fn remote_pos(pos: Pos2, rect: Rect, size: [usize; 2]) -> (u16, u16) {
    let at = (pos - rect.min) / rect.size();
    let fit = |part: f32, full: usize| ((part * full as f32).floor().max(0.0) as usize).min(full.saturating_sub(1)) as u16;

    (fit(at.x, size[0]), fit(at.y, size[1]))
}

fn wheel_units(unit: MouseWheelUnit, amount: f32) -> i16 {
    let step = match unit {
        MouseWheelUnit::Line => 120.0,
        MouseWheelUnit::Point => 2.4,
        MouseWheelUnit::Page => 255.0,
    };

    (amount * step).clamp(-255.0, 255.0) as i16
}

fn pointer(ui: &Ui, resp: &Response, rect: Rect, size: [usize; 2], session: &mut Session) {
    let over = resp.hovered() || resp.is_pointer_button_down_on();
    for event in ui.input(|i| i.events.clone()) {
        match event {
            Event::PointerMoved(pos) if over => {
                let (x, y) = remote_pos(pos, rect, size);
                session.mouse_move(x, y);
            }
            Event::PointerButton { pos, button, pressed, .. } if over || !pressed => {
                if over {
                    let (x, y) = remote_pos(pos, rect, size);
                    session.mouse_move(x, y);
                }

                session.mouse_button(remote_button(button), pressed);
            }
            Event::MouseWheel { unit, delta, .. } if over => scroll(session, unit, delta),
            _ => {}
        }
    }
}

fn scroll(session: &mut Session, unit: MouseWheelUnit, delta: Vec2) {
    for (vertical, amount) in [(true, delta.y), (false, -delta.x)] {
        let units = wheel_units(unit, amount);
        if units != 0 {
            session.wheel(vertical, units);
        }
    }
}

fn cursor(ui: &Ui, session: &Session) {
    let shape = session.state().cursor.clone();
    match shape {
        Cursor::Image { width, height, hot, rgba, .. } if width > 0 && height > 0 => {
            ui.ctx().set_cursor_image(Some(CustomCursorImage { rgba, size: [width, height], hotspot: [hot.0, hot.1] }));
        }
        Cursor::Default => ui.ctx().set_cursor_icon(CursorIcon::Default),
        _ => ui.ctx().set_cursor_icon(CursorIcon::None),
    }
}

fn card(ui: &mut Ui, th: &Theme, area: Rect, width: f32, id: egui::Id, add: impl FnOnce(&mut Ui)) {
    let known = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(180.0);
    let width = width.min(area.width() - 24.0);
    let rect = Align2::CENTER_CENTER.align_size_within_rect(vec2(width, known.min(area.height() - 16.0)), area);
    let frame = Frame::new().fill(th.raised).stroke(egui::Stroke::new(1.0, th.edge)).corner_radius(8.0).inner_margin(24.0).shadow(ui.visuals().popup_shadow);
    let body = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| frame.show(ui, |ui| {
        ui.set_width(width - 50.0);
        add(ui);
    }));
    let height = body.inner.response.rect.height();
    if (height - known).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, height));
        ui.ctx().request_repaint();
    }
}

fn overlay(ui: &mut Ui, tab: &mut Tab, scene: &mut Scene, area: Rect) {
    let id = egui::Id::unique(("card", tab.id));
    if tab.login.is_some() {
        card(ui, scene.th, area, 420.0, id.with("login"), |ui| login(ui, tab, scene));

        return;
    }

    let asked = tab.session.as_ref().is_some_and(|s| s.borrow().state().question.is_some());
    if asked {
        card(ui, scene.th, area, 560.0, id.with("cert"), |ui| certificate(ui, tab, scene));

        return;
    }

    match tab.status() {
        Status::Connected | Status::Waiting => {}
        Status::Connecting => card(ui, scene.th, area, 380.0, id.with("busy"), |ui| busy(ui, tab, scene)),
        Status::Closed | Status::Ended => card(ui, scene.th, area, 480.0, id.with("end"), |ui| ended(ui, tab, scene)),
    }
}

fn headline(ui: &mut Ui, th: &Theme, status: Status, title: &str, tab: &Tab) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 24.0), Sense::hover());
        marks::status(ui, th, rect.center(), Some(status));
        kit::text(ui, title, TITLE, Face::Bold, th.text);
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kit::text(ui, &tab.title, BODY, Face::Medium, th.soft);
        let address = tab.address();
        if address != tab.title {
            kit::text(ui, &address, BODY, Face::Regular, th.dim);
        }
    });
    ui.add_space(6.0);
}

fn busy(ui: &mut Ui, tab: &Tab, scene: &mut Scene) {
    let th = scene.th;
    let retry = tab.retry_at.map(|at| at.saturating_duration_since(Instant::now()).as_secs() + 1);
    let resumed = tab.session.as_ref().is_some_and(|s| s.borrow().phase() == Phase::Reconnecting);
    let title = match (retry, resumed) {
        (Some(_), _) => "Connection lost".to_string(),
        (_, true) => "Reconnecting".to_string(),
        _ => "Connecting".to_string(),
    };
    headline(ui, th, Status::Connecting, &title, tab);
    if let Some(secs) = retry {
        kit::para(ui, &format!("Trying again in {secs} s, attempt {}. Your programs keep running on the server.", tab.tries), BODY, th.soft);
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if retry.is_some() && kit::button(ui, th, "Try now", Look::Primary).clicked() {
            scene.cmds.push(Cmd::Reconnect(tab.id));
        }

        if kit::button(ui, th, "Cancel", Look::Plain).clicked() {
            scene.cmds.push(Cmd::Disconnect(tab.id));
        }
    });
}

fn details(ui: &mut Ui, th: &Theme, id: u64, words: &str) {
    let key = egui::Id::unique(("details", id));
    let open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let (rect, resp) = ui.allocate_exact_size(vec2(70.0, 28.0), Sense::click());
    let ink = th.dim.lerp_to_gamma(th.text, kit::warmth(&resp));
    marks::chevron(ui, pos2(rect.left() + 5.0, rect.center().y), key, open, ink);
    kit::line(ui, pos2(rect.left() + 16.0, rect.center().y), "Details", BODY, Face::Regular, ink, 60.0);
    kit::focus(ui, th, rect, &resp);
    if kit::hand(resp).clicked() {
        ui.data_mut(|d| d.insert_temp(key, !open));
    }

    if !open {
        return;
    }

    let room = ui.available_width();
    let g = ui.painter().layout(words.to_string(), font(CODE, Face::Mono), th.soft, room - 62.0);
    let (rect, _) = ui.allocate_exact_size(vec2(room, (g.size().y + 20.0).max(42.0)), Sense::hover());
    kit::raised(ui.painter(), th, rect, th.well, th.line);
    ui.painter().galley(rect.min + vec2(12.0, 10.0), g, th.soft);
    let spot = Rect::from_center_size(pos2(rect.right() - 21.0, rect.top() + 21.0), vec2(kit::SQUARE, kit::SQUARE));
    if kit::at(ui, spot, |ui| kit::icon_button(ui, th, Icon::Copy, "Copy")).clicked() {
        ui.copy_text(words.to_string());
    }
}

fn ended(ui: &mut Ui, tab: &Tab, scene: &mut Scene) {
    let th = scene.th;
    let failure = tab.failure();
    let calm = tab.status() == Status::Closed;
    headline(ui, th, tab.status(), &tab.word(), tab);
    let advice = failure.as_ref().map_or("", |f| f.advice);
    if !advice.is_empty() {
        kit::para(ui, advice, BODY, th.soft);
    }

    let detail = tab.problem.clone().or(failure.map(|f| f.detail)).filter(|d| !d.is_empty() && !calm);
    if let Some(detail) = detail {
        details(ui, th, tab.id, &detail);
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if kit::button_with(ui, th, "Connect again", Some(Icon::RefreshCw), Look::Primary, true).clicked() {
            scene.cmds.push(Cmd::Reconnect(tab.id));
        }

        if let Some(node) = tab.node.filter(|_| !calm)
            && kit::button(ui, th, "Edit server", Look::Plain).clicked()
        {
            scene.cmds.push(Cmd::Edit(node));
        }

        if kit::button(ui, th, "Close tab", Look::Plain).clicked() {
            scene.cmds.push(Cmd::CloseTab(tab.id));
        }
    });
}

fn login(ui: &mut Ui, tab: &mut Tab, scene: &mut Scene) {
    let th = scene.th;
    let (id, stored) = (tab.id, tab.node.is_some());
    let title = format!("Sign in to {}", tab.title);
    let address = tab.address();
    let Some(form) = &mut tab.login else {
        return;
    };
    kit::text(ui, &title, TITLE, Face::Bold, th.text);
    if !title.ends_with(&address) {
        kit::text(ui, &address, SMALL, Face::Regular, th.dim);
    }

    ui.add_space(6.0);
    if let Some(error) = &form.error {
        kit::note(ui, th, Icon::CircleAlert, th.red, error);
        ui.add_space(4.0);
    }

    let mut entry = |label: &str, value: &mut String, hint: &str, hidden: bool| {
        let resp = kit::labeled(ui, th, label, |ui| {
            let width = ui.available_width();
            match hidden {
                true => kit::secret(ui, th, value, hint, width),
                false => kit::field(ui, th, value, hint, width),
            }
        });
        ui.add_space(6.0);

        resp
    };
    let user = entry("User name", &mut form.creds.username, "", false);
    let pass = entry("Password", &mut form.creds.password, "", true);
    let domain = entry("Domain", &mut form.creds.domain, "Optional", false);
    if !form.focused {
        form.focused = true;
        let first = if form.creds.username.is_empty() { &user } else { &pass };
        first.request_focus();
    }

    if stored {
        ui.add_space(2.0);
        kit::check(ui, th, &mut form.save, "Remember for this server");
    }

    ui.add_space(8.0);
    let enter = [&user, &domain, &pass].iter().any(|r| r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
    let ready = !form.creds.username.is_empty();
    ui.horizontal(|ui| {
        let go = ui.add_enabled_ui(ready, |ui| kit::button_keys(ui, th, "Sign in", "Enter", Look::Primary)).inner.clicked();
        if ready && (go || enter) {
            scene.cmds.push(Cmd::SignIn(id));
        }

        if kit::button(ui, th, "Cancel", Look::Plain).clicked() {
            scene.cmds.push(Cmd::CloseTab(id));
        }
    });
}

fn certificate(ui: &mut Ui, tab: &Tab, scene: &mut Scene) {
    let th = scene.th;
    let Some(session) = &tab.session else {
        return;
    };
    let asked = session.borrow().state().question.as_ref().map(|q| (q.host.clone(), hosts::fingerprint(&q.cert), q.problem.clone()));
    let Some((host, print, problem)) = asked else {
        return;
    };
    let trust = (scene.trust)(&host, &print);
    if trust == Trust::Known {
        session.borrow().answer_certificate(true);

        return;
    }

    let changed = trust == Trust::Changed;
    let (title, body) = match changed {
        true => ("This server's certificate has changed", "It is not the one you trusted before. That is normal if the server was reinstalled or renewed its certificate. If neither happened, something may be pretending to be this server, so don't sign in."),
        false => ("Check this server before signing in", "Its certificate isn't signed by anyone this computer knows, which is normal for most Windows servers. Harbor will remember it and warn you if it ever changes."),
    };
    kit::text(ui, title, TITLE, Face::Bold, if changed { th.red } else { th.text });
    kit::para(ui, body, BODY, th.dim);
    ui.add_space(6.0);
    kit::text(ui, &format!("{}  ({})", tab.title, tab.address()), BODY, Face::Medium, th.text);
    let g = ui.painter().layout(print.clone(), font(CODE, Face::Mono), th.dim, ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, th.dim);
    resp.on_hover_text(format!("SHA-256 fingerprint\n{problem}"));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let look = if changed { Look::Danger } else { Look::Primary };
        if kit::button(ui, th, "Trust and connect", look).clicked() {
            scene.cmds.push(Cmd::TrustCertificate(tab.id, host.clone(), print.clone()));
        }

        if kit::button(ui, th, "Just this once", Look::Plain).clicked() {
            session.borrow().answer_certificate(true);
        }

        if kit::button(ui, th, "Cancel", Look::Plain).clicked() {
            scene.cmds.push(Cmd::CloseTab(tab.id));
        }
    });
}

pub fn menu(ui: &mut Ui, th: &Theme, tab: &Tab, others: bool, cmds: &mut Vec<Cmd>) {
    let id = tab.id;
    let mut item = |ui: &mut Ui, ic: Icon, label: &str, keys: &str, cmd: Cmd| {
        if kit::menu_item(ui, th, Some(ic), label, keys, Look::Plain) {
            cmds.push(cmd);
        }
    };
    match tab.status() {
        status if status.over() => item(ui, Icon::RefreshCw, "Connect again", "", Cmd::Reconnect(id)),
        Status::Waiting => {}
        _ => item(ui, Icon::Unplug, "Disconnect", "", Cmd::Disconnect(id)),
    }
    item(ui, Icon::Maximize, "Full screen", "Ctrl+Alt+Enter", Cmd::FullScreen(id));
    item(ui, Icon::PictureInPicture, "Open in its own window", "", Cmd::Undock(id, true));
    kit::menu_rule(ui, th);
    if let Some(node) = tab.node {
        item(ui, Icon::Pencil, "Edit server", "", Cmd::Edit(node));
        item(ui, Icon::Copy, "Copy address", "", Cmd::CopyAddress(node));
        kit::menu_rule(ui, th);
    }

    item(ui, Icon::X, "Close", &kit::chord("W"), Cmd::CloseTab(id));
    if others {
        item(ui, Icon::X, "Close other tabs", "", Cmd::CloseOthers(id));
    }
}

pub fn actions(ui: &mut Ui, tab: &Tab, th: &Theme, cmds: &mut Vec<Cmd>) {
    if tab.status() == Status::Connected {
        let keys = kit::icon_button(ui, th, Icon::Keyboard, "Send keys");
        egui::Popup::menu(&keys).show(|ui| {
            for (name, codes) in combos() {
                if kit::menu_item(ui, th, None, name, "", Look::Plain) {
                    cmds.push(Cmd::Send(tab.id, codes));
                }
            }
        });
    }

    let (tip, ic) = match tab.fullscreen {
        true => ("Leave full screen  Ctrl+Alt+Enter", Icon::Minimize),
        false => ("Full screen  Ctrl+Alt+Enter", Icon::Maximize),
    };
    if kit::icon_button(ui, th, ic, tip).clicked() {
        cmds.push(Cmd::FullScreen(tab.id));
    }

    let tip = if tab.undocked { "Put back in the main window" } else { "Open in its own window" };
    if kit::icon_button(ui, th, Icon::PictureInPicture, tip).clicked() {
        cmds.push(Cmd::Undock(tab.id, !tab.undocked));
    }

    if tab.status() == Status::Connected && kit::icon_button(ui, th, Icon::Unplug, "Disconnect").clicked() {
        cmds.push(Cmd::Disconnect(tab.id));
    }
}

pub fn hover_bar(ui: &mut Ui, tab: &mut Tab, th: &Theme, cmds: &mut Vec<Cmd>) {
    let area = ui.max_rect();
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let rect = Rect::from_min_size(pos2(area.center().x - 220.0, area.top()), vec2(440.0, 40.0));
    let shown = tab.bar_until.is_some_and(|until| until > Instant::now());
    let near = pointer.is_some_and(|p| p.y <= area.top() + 1.5 && (p.x - area.center().x).abs() < 260.0);
    let over = shown && pointer.is_some_and(|p| rect.expand(6.0).contains(p));
    if near || over {
        tab.bar_until = Some(Instant::now() + BAR_LINGER);
    }

    if !shown && !near {
        return;
    }

    ui.ctx().request_repaint_after(BAR_LINGER);
    let ctx = ui.ctx().clone();
    egui::Area::new(egui::Id::unique(("bar", tab.id))).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        let frame = Frame::new().fill(th.side).stroke(egui::Stroke::new(1.0, th.line)).corner_radius(kit::lower(8)).inner_margin(egui::Margin::symmetric(10, 5));
        frame.show(ui, |ui| {
            ui.set_width(rect.width() - 20.0);
            ui.horizontal(|ui| {
                ui.painter().text(ui.max_rect().left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, &tab.title, font(BODY, Face::Medium), th.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| actions(ui, tab, th, cmds));
            });
        });
    });
}
