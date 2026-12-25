use std::cell::RefCell;
use std::rc::Rc;

use eframe::{EframeWinitApplication, UserEvent};
use harbor_engine::Session;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, StartCause, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::WindowId;

use crate::keymap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    FullScreen,
    Release,
    NextTab,
    PreviousTab,
}

pub type SharedSession = Rc<RefCell<Session>>;

#[derive(Default)]
struct Route {
    session: Option<SharedSession>,
    mods: ModifiersState,
    shortcut: Option<Shortcut>,
    command_is_ctrl: bool,
    swallowed: Option<KeyCode>,
    system_keys: bool,
    taken: Vec<u32>,
}

#[derive(Clone, Default)]
pub struct Router(Rc<RefCell<Route>>);

fn local_locks() -> (bool, bool, bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL};
        let on = |key: u16| unsafe { GetKeyState(key.into()) } & 1 != 0;

        (on(VK_CAPITAL), on(VK_NUMLOCK), on(VK_SCROLL))
    }
    #[cfg(target_os = "linux")]
    {
        let on = |suffix: &str| {
            let leds = std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten();

            leds.filter(|e| e.file_name().to_string_lossy().ends_with(suffix)).any(|e| std::fs::read_to_string(e.path().join("brightness")).is_ok_and(|v| v.trim() != "0"))
        };

        (on("::capslock"), on("::numlock"), on("::scrolllock"))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    (false, true, false)
}

impl Router {
    pub fn aim(&self, session: Option<&SharedSession>) {
        let current = self.0.borrow().session.clone();
        let same = match (&current, session) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }

        if let Some(old) = current {
            old.borrow_mut().release_all();
        }

        if let Some(new) = session {
            let (caps, num, scroll) = local_locks();
            new.borrow_mut().sync_locks(caps, num, scroll);
        }

        let mut route = self.0.borrow_mut();
        route.session = session.cloned();
        route.taken.clear();
    }

    pub fn grab_system_keys(&self, on: bool) {
        self.0.borrow_mut().system_keys = on;
    }

    pub fn set_command_is_ctrl(&self, on: bool) {
        self.0.borrow_mut().command_is_ctrl = on;
    }

    pub fn take_shortcut(&self) -> Option<Shortcut> {
        self.0.borrow_mut().shortcut.take()
    }

    fn shortcut(&self, key: KeyCode) -> Option<Shortcut> {
        let mods = self.0.borrow().mods;
        if !mods.control_key() || !mods.alt_key() {
            return None;
        }

        match key {
            KeyCode::Pause | KeyCode::Enter => Some(Shortcut::FullScreen),
            KeyCode::Home => Some(Shortcut::Release),
            KeyCode::ArrowRight | KeyCode::PageDown => Some(Shortcut::NextTab),
            KeyCode::ArrowLeft | KeyCode::PageUp => Some(Shortcut::PreviousTab),
            _ => None,
        }
    }

    fn translate(&self, key: KeyCode) -> KeyCode {
        match (self.0.borrow().command_is_ctrl, key) {
            (true, KeyCode::SuperLeft) => KeyCode::ControlLeft,
            (true, KeyCode::SuperRight) => KeyCode::ControlRight,
            _ => key,
        }
    }

    fn key(&self, event: &KeyEvent) -> bool {
        let PhysicalKey::Code(key) = event.physical_key else {
            return false;
        };

        self.press(key, event.state == ElementState::Pressed)
    }

    fn press(&self, key: KeyCode, down: bool) -> bool {
        if !down && self.0.borrow().swallowed == Some(key) {
            self.0.borrow_mut().swallowed = None;

            return false;
        }

        let session = self.0.borrow().session.clone();
        let shortcut = self.shortcut(key).filter(|_| down);
        if shortcut.is_some() {
            let mut route = self.0.borrow_mut();
            route.shortcut = shortcut;
            route.swallowed = Some(key);
            if let Some(session) = session {
                session.borrow_mut().release_all();
            }

            return false;
        }

        let Some(session) = session else {
            return false;
        };
        if let Some(code) = keymap::scancode(self.translate(key)) {
            session.borrow_mut().key(code, down);
        }

        true
    }

    fn consumes(&self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::ModifiersChanged(mods) => {
                self.0.borrow_mut().mods = mods.state();

                false
            }
            WindowEvent::Focused(false) => {
                self.aim(None);

                false
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                if *is_synthetic {
                    return self.0.borrow().session.is_some();
                }

                self.key(event)
            }
            WindowEvent::Ime(_) => self.0.borrow().session.is_some(),
            _ => false,
        }
    }
}

#[cfg(windows)]
pub mod system {
    use std::cell::RefCell;

    use harbor_engine::{Scancode, Session};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_RWIN, VK_TAB};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_EXTENDED, LLKHF_UP, SetWindowsHookExW, WH_KEYBOARD_LL};

    use super::Router;
    use crate::keymap;

    thread_local! {
        static ROUTER: RefCell<Option<Router>> = const { RefCell::new(None) };
    }

    pub fn install(router: &Router) {
        ROUTER.with(|slot| *slot.borrow_mut() = Some(router.clone()));
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0) };
        if hook.is_null() {
            log::warn!("Windows key combinations will stay on this computer");
        }
    }

    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let taken = code >= 0 && take(unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) });
        if taken {
            return 1;
        }

        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    fn scancode(key: &KBDLLHOOKSTRUCT) -> Scancode {
        Scancode::from_u8(key.flags & LLKHF_EXTENDED != 0, key.scanCode as u8)
    }

    fn wanted(key: &KBDLLHOOKSTRUCT, taken: &[u32]) -> bool {
        let is_win = |code: u32| matches!(code as u16, VK_LWIN | VK_RWIN);
        if key.flags & LLKHF_UP != 0 {
            return taken.contains(&key.vkCode);
        }

        let alt = key.flags & LLKHF_ALTDOWN != 0;
        match key.vkCode as u16 {
            VK_TAB => alt,
            VK_ESCAPE => alt || control_down(),
            _ => is_win(key.vkCode) || taken.iter().any(|code| is_win(*code)),
        }
    }

    fn control_down() -> bool {
        unsafe { GetAsyncKeyState(VK_CONTROL.into()) < 0 }
    }

    fn take(key: &KBDLLHOOKSTRUCT) -> bool {
        ROUTER.with(|slot| {
            let slot = slot.try_borrow().ok()?;
            let mut route = slot.as_ref()?.0.try_borrow_mut().ok()?;
            let session = route.session.clone().filter(|_| route.system_keys && wanted(key, &route.taken))?;
            let mut session = session.try_borrow_mut().ok()?;
            let down = key.flags & LLKHF_UP == 0;
            route.taken.retain(|code| *code != key.vkCode);
            if down {
                route.taken.push(key.vkCode);
                hold_modifiers(key, &mut session);
            }

            session.key(scancode(key), down);

            Some(())
        })
        .is_some()
    }

    fn hold_modifiers(key: &KBDLLHOOKSTRUCT, session: &mut Session) {
        if key.flags & LLKHF_ALTDOWN != 0 {
            session.key(keymap::ALT, true);
        }

        if key.vkCode as u16 == VK_ESCAPE && control_down() {
            session.key(keymap::CTRL, true);
        }
    }
}

pub struct Shell<'a> {
    inner: EframeWinitApplication<'a>,
    router: Router,
}

impl<'a> Shell<'a> {
    pub fn new(inner: EframeWinitApplication<'a>, router: Router) -> Self {
        Self { inner, router }
    }
}

impl ApplicationHandler<UserEvent> for Shell<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.inner.resumed(el);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.router.consumes(&event) {
            return;
        }

        self.inner.window_event(el, id, event);
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        self.inner.new_events(el, cause);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        self.inner.user_event(el, event);
    }

    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.inner.device_event(el, id, event);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.inner.about_to_wait(el);
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.inner.suspended(el);
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.inner.exiting(el);
    }

    fn memory_warning(&mut self, el: &ActiveEventLoop) {
        self.inner.memory_warning(el);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_work_without_a_session() {
        let router = Router::default();
        router.0.borrow_mut().mods = ModifiersState::CONTROL | ModifiersState::ALT;
        let table = [
            (KeyCode::ArrowRight, Shortcut::NextTab),
            (KeyCode::ArrowLeft, Shortcut::PreviousTab),
            (KeyCode::Enter, Shortcut::FullScreen),
            (KeyCode::Home, Shortcut::Release),
        ];
        for (key, shortcut) in table {
            assert!(!router.press(key, true));
            assert_eq!(router.take_shortcut(), Some(shortcut));
            assert!(!router.press(key, false));
            assert_eq!(router.0.borrow().swallowed, None);
        }

        router.0.borrow_mut().mods = ModifiersState::empty();
        assert!(!router.press(KeyCode::ArrowRight, true));
        assert_eq!(router.take_shortcut(), None);
    }
}
