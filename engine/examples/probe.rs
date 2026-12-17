use std::sync::Arc;
use std::time::{Duration, Instant};

use harbor_engine::{CertCheck, Phase, Scancode, Screen, Session, Sound, Target};

fn target(password: &str) -> Target {
    let var = |name: &str, fallback: &str| std::env::var(name).unwrap_or_else(|_| fallback.into());

    Target {
        host: var("RDP_HOST", "127.0.0.1"),
        port: var("RDP_PORT", "13389").parse().unwrap(),
        username: var("RDP_USER", "alice"),
        domain: String::new(),
        password: password.into(),
        gateway: None,
        screen: Screen { width: 1280, height: 800, scale: 100 },
        color_depth: 32,
        console: false,
        start_program: String::new(),
        work_dir: String::new(),
        load_balance: String::new(),
        sound: Sound::Off,
        microphone: false,
        clipboard: false,
        folders: std::env::var("RDP_FOLDER").map(|f| vec![f.into()]).unwrap_or_default(),
        printers: false,
        smart_cards: false,
        keyboard: 0x409,
        cert: CertCheck::Ask,
        nla: true,
        wallpaper: true,
        font_smoothing: true,
        animations: true,
        themes: true,
    }
}

fn wait(session: &Session, limit: u64, done: impl Fn(&Session) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(limit) {
        let asked = session.state().question.is_some();
        if asked {
            session.answer_certificate(true);
        }

        if done(session) {
            return true;
        }

        std::thread::sleep(Duration::from_millis(20));
    }

    false
}

fn ended(session: &Session) -> bool {
    matches!(session.phase(), Phase::Ended(_))
}

fn save(session: &Session, name: &str) {
    let state = session.state();
    let frame = &state.frame;
    println!("{name}: {}x{} changes={} reconnects={} latency={:?}", frame.width, frame.height, frame.changes, state.reconnects, state.latency);
    if frame.is_empty() {
        return;
    }

    image::save_buffer(format!("{}/{name}.png", std::env::var("OUT").unwrap()), &frame.rgba, frame.width as u32, frame.height as u32, image::ColorType::Rgba8).unwrap();
}

fn main() {
    env_logger::init();
    let password = std::env::var("RDP_PASS").unwrap();
    let mut session = Session::start(target("wrong"), Arc::new(|| {})).unwrap();
    wait(&session, 20, ended);
    println!("wrong password -> {:?}", session.phase());

    let start = Instant::now();
    session = Session::start(target(&password), Arc::new(|| {})).unwrap();
    let ok = wait(&session, 40, |s| s.phase() == Phase::Connected || ended(s));
    println!("connect {ok} in {:?} -> {:?}", start.elapsed(), session.phase());
    let settle = std::env::var("SETTLE").map_or(25, |s| s.parse().unwrap());
    wait(&session, settle, ended);
    save(&session, "first");

    let win = Scancode::from_u8(true, 0x5B);
    session.chord(&[win, Scancode::from_u8(false, 0x13)]);
    wait(&session, 3, ended);
    session.type_text("notepad");
    session.chord(&[Scancode::from_u8(false, 0x1C)]);
    wait(&session, 4, ended);
    session.type_text("Harbor types äöü €");
    wait(&session, 2, ended);
    save(&session, "typed");

    for (w, h) in [(1600, 900), (1000, 700), (1502, 1001)] {
        let start = Instant::now();
        session.resize(Screen { width: w, height: h, scale: 100 });
        let done = wait(&session, 20, |s| s.state().frame.width == w as usize && s.phase() == Phase::Connected);
        println!("resize {w}x{h}: {done} in {:?}", start.elapsed());
        wait(&session, 2, ended);
        save(&session, &format!("size{w}"));
    }

    session.close();
    wait(&session, 5, ended);
    println!("end -> {:?}", session.phase());
}
