mod config;
mod failure;
mod frame;
mod pump;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Result;
use ironrdp_client::output_channel::output_channel;
use ironrdp_client::rdp::{RdpClient, RdpInputEvent, RdpInputSender};
use ironrdp_input::{Database, MousePosition, Operation, WheelRotations, synchronize_event};
use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};

pub use failure::{Cause, Failure};
pub use frame::{Area, Frame};
pub use ironrdp_input::{MouseButton, Scancode};

const PENDING_LIMIT: usize = 512;

#[derive(Clone, Debug)]
pub struct Proxy {
    pub address: String,
    pub username: String,
    pub password: String,
    pub direct_first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Here,
    Server,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertCheck {
    Ask,
    Strict,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u16,
    pub height: u16,
    pub scale: u32,
}

#[derive(Clone, Debug)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub domain: String,
    pub password: String,
    pub gateway: Option<Proxy>,
    pub screen: Screen,
    pub color_depth: u32,
    pub console: bool,
    pub start_program: String,
    pub work_dir: String,
    pub load_balance: String,
    pub sound: Sound,
    pub microphone: bool,
    pub clipboard: bool,
    pub folders: Vec<PathBuf>,
    pub printers: bool,
    pub smart_cards: bool,
    pub keyboard: u32,
    pub cert: CertCheck,
    pub nla: bool,
    pub wallpaper: bool,
    pub font_smoothing: bool,
    pub animations: bool,
    pub themes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Connecting,
    Connected,
    Reconnecting,
    Ended(Failure),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Hidden,
    Image { id: u64, width: u16, height: u16, hot: (u16, u16), rgba: Arc<[u8]> },
}

pub struct CertQuestion {
    pub cert: Vec<u8>,
    pub host: String,
    pub problem: String,
    answer: Option<std::sync::mpsc::Sender<bool>>,
}

pub struct State {
    pub phase: Phase,
    pub frame: Frame,
    pub cursor: Cursor,
    pub question: Option<CertQuestion>,
    pub latency: Option<u32>,
    pub reconnects: u32,
    pub warning: Option<String>,
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Shared {
    state: Arc<Mutex<State>>,
    wake: Wake,
}

impl Shared {
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn update(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        (self.wake)();
    }
}

pub struct Session {
    shared: Shared,
    input: RdpInputSender,
    keys: Database,
    pending: Vec<FastPathInputEvent>,
    screen: Screen,
    _clipboard: config::ClipboardOwner,
}

impl Session {
    pub fn start(target: Target, wake: Wake) -> Result<Self> {
        let state = State {
            phase: Phase::Connecting,
            frame: Frame::default(),
            cursor: Cursor::Default,
            question: None,
            latency: None,
            reconnects: 0,
            warning: None,
        };
        let shared = Shared { state: Arc::new(Mutex::new(state)), wake };
        let config = config::build(&target, &shared)?;
        let (sender, receiver) = output_channel(64);
        let client = RdpClient::new(config, sender).with_desktop_updates().with_auto_reconnect(3);
        let input = client.input_sender();
        let (client, clipboard) = config::attach_clipboard(client, target.clipboard, &shared);
        let client = config::attach_devices(client, &target, &shared);
        let reason = Arc::new(Mutex::new(None));
        let seen = reason.clone();
        let client = client.with_server_error_info_handler(Box::new(move |info| {
            *seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(info);
        }));
        let out = shared.clone();
        std::thread::Builder::new().name(format!("rdp {}", target.host)).spawn(move || pump::run(client, receiver, out, reason))?;

        Ok(Self { shared, input, keys: Database::new(), pending: Vec::new(), screen: target.screen, _clipboard: clipboard })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.shared.lock()
    }

    pub fn phase(&self) -> Phase {
        self.state().phase.clone()
    }

    pub fn answer_certificate(&self, accept: bool) {
        let question = self.state().question.take();
        if let Some(answer) = question.and_then(|q| q.answer) {
            let _ = answer.send(accept);
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn resize(&mut self, screen: Screen) {
        if screen == self.screen {
            return;
        }

        let event = RdpInputEvent::Resize { width: screen.width, height: screen.height, scale_factor: screen.scale, physical_size: None };
        if self.input.try_send(event).is_ok() {
            self.screen = screen;
        }
    }

    fn apply(&mut self, ops: impl IntoIterator<Item = Operation>) {
        let events = self.keys.apply(ops);
        self.queue(events);
    }

    fn queue(&mut self, events: impl IntoIterator<Item = FastPathInputEvent>) {
        self.pending.extend(events);
        self.flush();
    }

    pub fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }

        if self.phase() != Phase::Connected {
            self.pending.clear();

            return;
        }

        if let Ok(slot) = self.input.try_reserve() {
            slot.send(RdpInputEvent::FastPath(std::mem::take(&mut self.pending).into()));

            return;
        }

        if self.pending.len() > PENDING_LIMIT {
            self.drop_moves();
        }
    }

    fn drop_moves(&mut self) {
        use ironrdp_pdu::input::mouse::PointerFlags;
        self.pending.retain(|e| !matches!(e, FastPathInputEvent::MouseEvent(m) if m.flags == PointerFlags::MOVE));
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn key(&mut self, code: Scancode, down: bool) {
        self.apply([match down {
            true => Operation::KeyPressed(code),
            false => Operation::KeyReleased(code),
        }]);
    }

    pub fn chord(&mut self, codes: &[Scancode]) {
        let held = self.keys.release_all();
        self.queue(held);
        self.apply(codes.iter().map(|c| Operation::KeyPressed(*c)));
        self.apply(codes.iter().rev().map(|c| Operation::KeyReleased(*c)));
    }

    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            self.apply([Operation::UnicodeKeyPressed(ch), Operation::UnicodeKeyReleased(ch)]);
        }
    }

    pub fn mouse_move(&mut self, x: u16, y: u16) {
        self.apply([Operation::MouseMove(MousePosition { x, y })]);
    }

    pub fn mouse_button(&mut self, button: MouseButton, down: bool) {
        self.apply([match down {
            true => Operation::MouseButtonPressed(button),
            false => Operation::MouseButtonReleased(button),
        }]);
    }

    pub fn wheel(&mut self, vertical: bool, units: i16) {
        self.apply([Operation::WheelRotations(WheelRotations { is_vertical: vertical, rotation_units: units })]);
    }

    pub fn release_all(&mut self) {
        let events = self.keys.release_all();
        self.queue(events);
    }

    pub fn sync_locks(&mut self, caps: bool, num: bool, scroll: bool) {
        let tab_up = || FastPathInputEvent::KeyboardEvent(KeyboardFlags::RELEASE, 0x0F);
        self.queue([tab_up(), synchronize_event(scroll, num, caps, false), tab_up()]);
    }

    pub fn close(&self) {
        self.answer_certificate(false);
        self.input.request_close();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}
