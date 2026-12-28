use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use harbor_core::hosts::{Hosts, Trust, fingerprint};
use harbor_core::model::*;
use harbor_core::secrets::Vault;
use harbor_engine::{CertCheck, Failure, Phase, Proxy, Screen, Session, Sound, Target, Wake};

use crate::keys::SharedSession;

pub type TabId = u64;

const RETRY_WAITS: [u64; 6] = [1, 3, 5, 10, 15, 30];
const RETRY_LIMIT: u32 = 40;
const THUMB_EVERY: Duration = Duration::from_millis(900);

#[derive(Clone, Default)]
pub struct Credentials {
    pub username: String,
    pub domain: String,
    pub password: String,
}

#[derive(Clone, Default)]
pub struct LoginForm {
    pub creds: Credentials,
    pub save: bool,
    pub error: Option<String>,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Connecting,
    Connected,
    Closed,
    Ended,
}

impl Status {
    pub fn over(self) -> bool {
        matches!(self, Status::Closed | Status::Ended)
    }
}

struct Thumb {
    texture: TextureHandle,
    changes: u64,
    size: [usize; 2],
    at: Instant,
}

pub struct Tab {
    pub id: TabId,
    pub node: Option<NodeId>,
    pub title: String,
    pub host: String,
    pub port: u16,
    pub profile: Profile,
    pub creds: Option<Credentials>,
    pub login: Option<LoginForm>,
    pub session: Option<SharedSession>,
    pub problem: Option<String>,
    pub undocked: bool,
    pub fullscreen: bool,
    pub wanted: Option<(Screen, Instant)>,
    pub bar_until: Option<Instant>,
    pub retry_at: Option<Instant>,
    pub outdated: bool,
    pub tries: u32,
    pub worked: bool,
    pub typing: bool,
    pub smooth: bool,
    texture: Option<TextureHandle>,
    thumb: Option<Thumb>,
    visible: Arc<AtomicBool>,
}

pub fn split_user(text: &str) -> (String, String) {
    match text.split_once('\\') {
        Some((domain, user)) => (user.to_string(), domain.to_string()),
        None => (text.to_string(), String::new()),
    }
}

fn opened(vault: &Vault, sealed: &Option<harbor_core::secrets::Sealed>) -> (String, Option<String>) {
    match sealed.as_ref().map(|s| vault.open_secret(s)) {
        Some(Ok(plain)) => (plain, None),
        Some(Err(e)) => (String::new(), Some(e.to_string())),
        None => (String::new(), None),
    }
}

fn gateway(gw: &Gateway, creds: &Credentials, vault: &Vault) -> Option<Proxy> {
    if gw.mode == GatewayMode::Off || gw.host.is_empty() {
        return None;
    }

    let (username, domain, password) = match gw.same_logon {
        true => (creds.username.clone(), creds.domain.clone(), creds.password.clone()),
        false => (gw.username.clone(), gw.domain.clone(), opened(vault, &gw.password).0),
    };
    let username = match domain.is_empty() || username.contains(['\\', '@']) {
        true => username,
        false => format!("{domain}\\{username}"),
    };

    Some(Proxy { address: gw.host.clone(), username, password, direct_first: gw.mode == GatewayMode::WhenNeeded })
}

impl Tab {
    pub fn new(id: TabId, node: Option<NodeId>, title: &str, host: &str, port: u16, profile: Profile) -> Self {
        Self {
            id,
            node,
            title: title.to_string(),
            host: host.to_string(),
            port,
            profile,
            creds: None,
            login: None,
            session: None,
            problem: None,
            undocked: false,
            fullscreen: false,
            wanted: None,
            bar_until: None,
            retry_at: None,
            outdated: false,
            tries: 0,
            worked: false,
            typing: false,
            smooth: false,
            texture: None,
            thumb: None,
            visible: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_profile(&mut self, profile: Profile) {
        let way_in = |p: &Profile| (p.logon.clone(), p.gateway.clone(), p.security.clone());
        self.outdated |= way_in(&profile) != way_in(&self.profile);
        if profile.logon != self.profile.logon {
            self.creds = None;
        }

        self.profile = profile;
    }

    pub fn set_address(&mut self, host: &str, port: u16) {
        if self.host == host && self.port == port {
            return;
        }

        self.outdated = true;
        let live = self.session.as_ref().is_some_and(|s| !matches!(s.borrow().phase(), Phase::Ended(_)));
        if !live {
            (self.host, self.port) = (host.to_string(), port);
        }
    }

    pub fn startable(&self) -> bool {
        let status = self.status();

        status.over() || (self.outdated && status != Status::Connected)
    }

    pub fn status(&self) -> Status {
        if self.login.is_some() {
            return Status::Waiting;
        }

        let phase = self.session.as_ref().map(|s| s.borrow().phase());
        match phase {
            Some(Phase::Connected) => Status::Connected,
            Some(Phase::Connecting | Phase::Reconnecting) => Status::Connecting,
            _ if self.retry_at.is_some() => Status::Connecting,
            Some(Phase::Ended(failure)) if failure.calm() => Status::Closed,
            _ => Status::Ended,
        }
    }

    pub fn failure(&self) -> Option<Failure> {
        match self.session.as_ref()?.borrow().phase() {
            Phase::Ended(failure) => Some(failure),
            _ => None,
        }
    }

    fn question(&self) -> Option<(String, Vec<u8>)> {
        self.session.as_ref()?.borrow().state().question.as_ref().map(|q| (q.host.clone(), q.cert.clone()))
    }

    pub fn answer_known(&self, hosts: &Hosts) {
        let known = self.question().is_some_and(|(host, cert)| hosts.check(&host, &fingerprint(&cert)) == Trust::Known);
        if let Some(session) = self.session.as_ref().filter(|_| known) {
            session.borrow().answer_certificate(true);
        }
    }

    pub fn word(&self) -> String {
        match self.status() {
            Status::Connected => "Connected".into(),
            Status::Waiting => "Needs sign-in".into(),
            Status::Connecting if self.question().is_some() => "Check certificate".into(),
            Status::Connecting if self.retry_at.is_some() => "Reconnecting".into(),
            Status::Connecting => "Connecting".into(),
            Status::Closed | Status::Ended => self.failure().map_or("Could not connect".into(), |f| f.message),
        }
    }

    pub fn pictured(&self) -> bool {
        match self.status() {
            Status::Connected => true,
            Status::Connecting => self.thumb.is_some(),
            _ => false,
        }
    }

    pub fn address(&self) -> String {
        Server { host: self.host.clone(), port: self.port, ..Default::default() }.address()
    }

    pub fn mode(&self) -> ResizeMode {
        self.profile.display.mode(self.undocked)
    }

    pub fn screen_for(&self, area: Screen) -> Screen {
        let display = &self.profile.display;
        if self.mode() != ResizeMode::Match {
            return Screen { width: display.width.clamp(200, 8192) & !1, height: display.height.clamp(200, 8192), scale: 100 };
        }

        let scale = if display.match_scaling { area.scale } else { 100 };

        Screen { scale, ..area }
    }

    fn resolve(&self, vault: &Vault) -> (Credentials, Option<String>) {
        if let Some(creds) = &self.creds {
            return (creds.clone(), None);
        }

        let logon = &self.profile.logon;
        let (password, problem) = opened(vault, &logon.password);
        let (username, inline) = split_user(&logon.username);
        let domain = if inline.is_empty() { logon.domain.clone() } else { inline };

        (Credentials { username, domain, password }, problem)
    }

    pub fn ask_login(&mut self, vault: &Vault, error: Option<String>) {
        let (creds, _) = self.resolve(vault);
        self.retry_at = None;
        self.login = Some(LoginForm { creds: Credentials { password: String::new(), ..creds }, save: false, error, focused: false });
    }

    pub fn connect(&mut self, ctx: &Context, vault: &Vault, area: Screen) {
        self.login = None;
        self.problem = None;
        self.retry_at = None;
        self.outdated = false;
        let (creds, trouble) = self.resolve(vault);
        let incomplete = creds.username.is_empty() || creds.password.is_empty();
        if self.profile.security.nla && incomplete {
            self.ask_login(vault, trouble);

            return;
        }

        let target = self.target(&creds, vault, self.screen_for(area));
        match Session::start(target, self.wake(ctx)) {
            Ok(session) => self.session = Some(Rc::new(RefCell::new(session))),
            Err(e) => {
                self.session = None;
                self.problem = Some(format!("{e:#}"));
            }
        }
    }

    fn wake(&self, ctx: &Context) -> Wake {
        let ctx = ctx.clone();
        let visible = self.visible.clone();

        Arc::new(move || match visible.load(Ordering::Relaxed) {
            true => ctx.request_repaint(),
            false => ctx.request_repaint_after(Duration::from_millis(250)),
        })
    }

    fn target(&self, creds: &Credentials, vault: &Vault, screen: Screen) -> Target {
        let p = self.profile.clone();

        Target {
            host: self.host.clone(),
            port: self.port,
            username: creds.username.clone(),
            domain: creds.domain.clone(),
            password: creds.password.clone(),
            gateway: gateway(&p.gateway, creds, vault),
            screen,
            color_depth: p.display.color_depth,
            console: p.connection.console,
            start_program: p.connection.start_program,
            work_dir: p.connection.work_dir,
            load_balance: p.connection.load_balance,
            sound: match p.local.audio {
                Audio::Here => Sound::Here,
                Audio::Server => Sound::Server,
                Audio::Off => Sound::Off,
            },
            microphone: p.local.microphone,
            clipboard: p.local.clipboard,
            folders: p.local.folders,
            printers: p.local.printers,
            smart_cards: p.local.smart_cards,
            keyboard: p.local.keyboard,
            cert: match p.security.certificate {
                CertPolicy::Ask => CertCheck::Ask,
                CertPolicy::Strict => CertCheck::Strict,
                CertPolicy::Ignore => CertCheck::Ignore,
            },
            nla: p.security.nla,
            wallpaper: p.display.wallpaper,
            font_smoothing: p.display.font_smoothing,
            animations: p.display.animations,
            themes: p.display.themes,
        }
    }

    pub fn disconnect(&mut self) {
        self.retry_at = None;
        self.worked = false;
        if let Some(session) = &self.session {
            session.borrow().close();
        }
    }

    pub fn tick(&mut self, ctx: &Context, vault: &Vault, area: Screen) -> bool {
        if self.status() == Status::Connected {
            let first = !self.worked;
            self.worked = true;
            self.tries = 0;

            return first;
        }

        if let Some(at) = self.retry_at {
            let now = Instant::now();
            if now >= at {
                self.connect(ctx, vault, area);

                return false;
            }

            ctx.request_repaint_after((at - now).min(Duration::from_millis(500)));

            return false;
        }

        self.after_end(vault);

        false
    }

    fn after_end(&mut self, vault: &Vault) {
        if self.login.is_some() {
            return;
        }

        let Some(failure) = self.failure() else {
            return;
        };
        if failure.cause == harbor_engine::Cause::Login {
            self.session = None;
            self.ask_login(vault, Some(failure.message));

            return;
        }

        let again = failure.can_retry() && self.worked && self.profile.connection.reconnect && self.tries < RETRY_LIMIT;
        if again {
            let wait = RETRY_WAITS[(self.tries as usize).min(RETRY_WAITS.len() - 1)];
            self.tries += 1;
            self.retry_at = Some(Instant::now() + Duration::from_secs(wait));
        }
    }

    pub fn set_visible(&self, on: bool) {
        self.visible.store(on, Ordering::Relaxed);
    }

    pub fn texture(&mut self, ctx: &Context, smooth: bool) -> Option<TextureHandle> {
        let Some(session) = self.session.clone() else {
            return self.texture.clone();
        };
        let session = session.borrow();
        let frame = &mut session.state().frame;
        if frame.is_empty() {
            return self.texture.clone();
        }

        let size = [frame.width, frame.height];
        let opts = if smooth { TextureOptions::LINEAR } else { TextureOptions::NEAREST };
        let same = self.texture.as_ref().is_some_and(|t| t.resolution() == size) && self.smooth == smooth;
        let dirty = frame.take_dirty();
        self.smooth = smooth;
        match (&mut self.texture, dirty) {
            (Some(_), None) if same => {}
            (Some(texture), Some(area)) if same => {
                let part = ColorImage::from_rgba_premultiplied([area.w, area.h], &frame.cut(area));
                texture.set_partial([area.x, area.y], part, opts);
            }
            (slot, _) => *slot = Some(ctx.load_texture(format!("screen{}", self.id), ColorImage::from_rgba_premultiplied(size, &frame.rgba), opts)),
        }

        self.texture.clone()
    }

    pub fn thumbnail(&mut self, ctx: &Context, room: [usize; 2]) -> Option<TextureHandle> {
        let Some(session) = self.session.clone() else {
            return self.thumb.as_ref().map(|t| t.texture.clone());
        };
        let session = session.borrow();
        let state = session.state();
        let frame = &state.frame;
        if frame.is_empty() {
            return self.thumb.as_ref().map(|t| t.texture.clone());
        }

        let ratio = (room[0] as f32 / frame.width as f32).min(room[1] as f32 / frame.height as f32).min(1.0);
        let size = [((frame.width as f32 * ratio) as usize).max(1), ((frame.height as f32 * ratio) as usize).max(1)];
        if let Some(thumb) = &self.thumb {
            let due = thumb.at.elapsed() >= THUMB_EVERY;
            let same = thumb.changes == frame.changes && thumb.size == size;
            if same || !due || ctx.input(|i| i.pointer.primary_down()) {
                ctx.request_repaint_after(THUMB_EVERY);

                return Some(thumb.texture.clone());
            }
        }

        let image = ColorImage::from_rgba_premultiplied(size, &frame.shrink(size[0], size[1]));
        let texture = ctx.load_texture(format!("thumb{}", self.id), image, TextureOptions::LINEAR);
        self.thumb = Some(Thumb { texture: texture.clone(), changes: frame.changes, size, at: Instant::now() });
        ctx.request_repaint_after(THUMB_EVERY);

        Some(texture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_login_lasts_until_the_saved_one_changes() {
        let mut tab = Tab::new(1, None, "box", "box", RDP_PORT, Profile::default());
        tab.creds = Some(Credentials { username: "typed".into(), ..Default::default() });

        let mut profile = tab.profile.clone();
        profile.display.wallpaper = !profile.display.wallpaper;
        tab.set_profile(profile.clone());
        assert!(tab.creds.is_some());

        profile.logon.username = "saved".into();
        tab.set_profile(profile);
        assert!(tab.creds.is_none());
        assert_eq!(tab.profile.logon.username, "saved");
    }

    #[test]
    fn an_edited_server_can_be_started_while_its_tab_waits() {
        let mut tab = Tab::new(1, None, "box", "box", RDP_PORT, Profile::default());
        tab.login = Some(LoginForm::default());
        let mut profile = tab.profile.clone();
        profile.display.wallpaper = !profile.display.wallpaper;
        tab.set_profile(profile.clone());
        tab.set_address("box", RDP_PORT);
        assert!(!tab.startable());

        profile.logon.username = "saved".into();
        tab.set_profile(profile);
        assert!(tab.startable());

        let mut tab = Tab::new(1, None, "box", "box", RDP_PORT, Profile::default());
        tab.retry_at = Some(Instant::now());
        assert!(!tab.startable());

        tab.set_address("moved", 3390);
        assert!(tab.startable());
        assert_eq!((tab.host.as_str(), tab.port), ("moved", 3390));
    }
}
