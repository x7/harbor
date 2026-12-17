use std::net::IpAddr;
use std::sync::Arc;

use anyhow::Result;
use ironrdp_cfg::AudioMode;
use ironrdp_client::config::{ClipboardType, Config, ConfigBuilder, Destination, TransportKind};
use ironrdp_client::rdp::RdpClient;
use ironrdp_pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp_pdu::rdp::client_info::PerformanceFlags;
use ironrdp_tls::{CertificateValidation, CertificateValidationCallback};

use crate::{CertCheck, CertQuestion, Shared, Sound, Target};

const BUILD: u32 = 22621;

#[cfg(windows)]
pub type ClipboardOwner = Option<ironrdp_cliprdr_native::WinClipboard>;
#[cfg(target_os = "macos")]
pub type ClipboardOwner = Option<ironrdp_cliprdr_native::MacClipboard>;
#[cfg(not(any(windows, target_os = "macos")))]
pub type ClipboardOwner = ();

fn platform() -> MajorPlatformType {
    if cfg!(windows) {
        return MajorPlatformType::WINDOWS;
    }

    if cfg!(target_os = "macos") {
        return MajorPlatformType::MACINTOSH;
    }

    MajorPlatformType::UNIX
}

fn performance(target: &Target) -> PerformanceFlags {
    let table = [
        (!target.wallpaper, PerformanceFlags::DISABLE_WALLPAPER),
        (!target.animations, PerformanceFlags::DISABLE_MENUANIMATIONS | PerformanceFlags::DISABLE_FULLWINDOWDRAG),
        (!target.themes, PerformanceFlags::DISABLE_THEMING),
        (target.font_smoothing, PerformanceFlags::ENABLE_FONT_SMOOTHING),
        (target.themes, PerformanceFlags::ENABLE_DESKTOP_COMPOSITION),
    ];

    table.iter().filter(|(on, _)| *on).fold(PerformanceFlags::empty(), |acc, (_, flag)| acc | *flag)
}

fn ask(shared: &Shared) -> CertificateValidationCallback {
    let shared = shared.clone();

    Arc::new(move |cert, host, problem| {
        let (answer, wait) = std::sync::mpsc::channel();
        let question = CertQuestion { cert: cert.to_vec(), host: host.to_string(), problem: problem.to_string(), answer: Some(answer) };
        shared.update(|s| s.question = Some(question));

        wait.recv().unwrap_or(false)
    })
}

pub fn client_name() -> String {
    let vars = ["COMPUTERNAME", "HOSTNAME"];
    let name = vars.iter().find_map(|v| std::env::var(v).ok()).or_else(|| std::fs::read_to_string("/etc/hostname").ok()).unwrap_or_default();
    let short: String = name.trim().split('.').next().unwrap_or_default().chars().take(15).collect();

    match short.is_empty() {
        true => "harbor".into(),
        false => short,
    }
}

pub(crate) fn build(target: &Target, shared: &Shared) -> Result<Config> {
    let audio = match target.sound {
        Sound::Here => AudioMode::RedirectToClient,
        Sound::Server => AudioMode::PlayOnServer,
        Sound::Off => AudioMode::Disabled,
    };
    let clipboard = match target.clipboard {
        true => ClipboardType::Enable,
        false => ClipboardType::Disable,
    };
    let devices = !target.folders.is_empty() || target.printers || target.smart_cards || target.sound == Sound::Here;
    let mut builder = ConfigBuilder::new()
        .with_destination(Destination::from_parts(&target.host, target.port))
        .with_username(&target.username)
        .with_password(&target.password)
        .with_client_build(BUILD)
        .with_client_dir("C:\\Windows\\System32\\mstscax.dll")
        .with_client_name(client_name())
        .with_platform(platform())
        .with_color_depth(target.color_depth)
        .with_desktop_width(target.screen.width)
        .with_desktop_height(target.screen.height)
        .with_desktop_scale_factor(target.screen.scale)
        .with_device_scale_factor(100)
        .with_credssp(target.nla)
        .with_tls(true)
        .with_autologon(!target.password.is_empty())
        .with_administrative_session(target.console)
        .with_performance_flags(performance(target))
        .with_local_time_zone(true)
        .with_graphics_pipeline(true)
        .with_audio_mode(audio)
        .with_audio_capture(target.microphone)
        .with_clipboard(clipboard)
        .with_rdpdr(devices)
        .with_printers(target.printers)
        .with_smartcard(target.smart_cards && cfg!(windows))
        .with_tcp_connect_attempt_timeout(std::time::Duration::from_secs(12));
    if !target.domain.is_empty() {
        builder = builder.with_domain(&target.domain);
    }

    if target.keyboard != 0 {
        builder = builder.with_keyboard_layout(target.keyboard);
    }

    if !target.start_program.is_empty() {
        builder = builder.with_alternate_shell(&target.start_program).with_work_dir(&target.work_dir);
    }

    if !target.load_balance.is_empty() {
        builder = builder.with_load_balance_info(&target.load_balance);
    }

    if let Some(proxy) = &target.gateway {
        let endpoint = with_port(&proxy.address);
        builder = builder
            .with_transport(TransportKind::Gateway { endpoint, prefer_direct: proxy.direct_first })
            .with_gateway_username(&proxy.username)
            .with_gateway_password(&proxy.password);
    }

    builder = match target.cert {
        CertCheck::Ignore => builder.with_certificate_validation(CertificateValidation::DangerouslyAcceptInvalidCertificate),
        CertCheck::Strict => builder.with_certificate_validation(CertificateValidation::Strict),
        CertCheck::Ask => builder.with_certificate_validation(CertificateValidation::Strict).with_certificate_validation_callback(ask(shared)),
    };

    builder.build()
}

fn with_port(address: &str) -> String {
    let bare_v6 = address.parse::<IpAddr>().is_ok_and(|ip| ip.is_ipv6());
    if bare_v6 {
        return format!("[{address}]:443");
    }

    match address.rsplit_once(':').is_some_and(|(_, port)| port.parse::<u16>().is_ok()) {
        true => address.to_string(),
        false => format!("{address}:443"),
    }
}

#[cfg(any(windows, target_os = "macos"))]
#[derive(Clone, Debug)]
struct Relay(ironrdp_client::rdp::RdpInputSender);

#[cfg(any(windows, target_os = "macos"))]
impl ironrdp_cliprdr::backend::ClipboardMessageProxy for Relay {
    fn send_clipboard_message(&self, message: ironrdp_cliprdr::backend::ClipboardMessage) {
        let _ = self.0.send_clipboard(message);
    }
}

#[cfg(windows)]
fn open_clipboard(relay: Relay) -> Result<ironrdp_cliprdr_native::WinClipboard> {
    Ok(ironrdp_cliprdr_native::WinClipboard::with_file_transfer(relay, true)?)
}

#[cfg(target_os = "macos")]
fn open_clipboard(relay: Relay) -> Result<ironrdp_cliprdr_native::MacClipboard> {
    Ok(ironrdp_cliprdr_native::MacClipboard::new(relay)?)
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn attach_clipboard(client: RdpClient, wanted: bool, shared: &Shared) -> (RdpClient, ClipboardOwner) {
    if !wanted {
        return (client, None);
    }

    match open_clipboard(Relay(client.input_sender())) {
        Ok(clipboard) => (client.with_cliprdr_backend_factory(clipboard.backend_factory()), Some(clipboard)),
        Err(e) => {
            shared.lock().warning = Some(format!("The clipboard can't be shared: {e}"));

            (client, None)
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn attach_clipboard(client: RdpClient, _: bool, _: &Shared) -> (RdpClient, ClipboardOwner) {
    (client, ())
}

pub(crate) fn attach_devices(client: RdpClient, target: &Target, shared: &Shared) -> RdpClient {
    match devices(target) {
        Ok(Some(factory)) => client.with_rdpdr_backend_factory(factory),
        Ok(None) => client,
        Err(e) => {
            shared.lock().warning = Some(format!("Folders and devices can't be shared: {e}"));

            client
        }
    }
}

type Devices = Box<dyn ironrdp_rdpdr::backend::RdpdrBackendFactory + Send>;

fn drive_name(path: &std::path::Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());

    name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect()
}

#[cfg(windows)]
fn devices(target: &Target) -> Result<Option<Devices>> {
    use ironrdp_rdpdr_native::{RedirectedDrive, WindowsPrinterRedirection, WindowsPrinterSelection, WindowsRdpdrBackendFactory};

    if target.folders.is_empty() && !target.printers && !target.smart_cards {
        return Ok(None);
    }

    let drives = target.folders.iter().zip(1..).map(|(path, id)| RedirectedDrive::new(id, drive_name(path), path, false)).collect::<Result<Vec<_>, _>>()?;
    let printers = match target.printers {
        true => WindowsPrinterRedirection::new(WindowsPrinterSelection::All),
        false => WindowsPrinterRedirection::disabled(),
    };
    let factory = WindowsRdpdrBackendFactory::from_drives(drives)?.with_smartcard(target.smart_cards).with_printer_redirection(printers);

    Ok(Some(Box::new(factory)))
}

#[cfg(not(windows))]
fn devices(target: &Target) -> Result<Option<Devices>> {
    use ironrdp_rdpdr_native::{backend::NixRdpdrBackendFactory, printer::PrintTarget};

    let folder = target.folders.first();
    if let Some(path) = folder.filter(|p| !p.is_dir()) {
        anyhow::bail!("{} is not a folder", path.display());
    }

    if folder.is_none() && !target.printers {
        return Ok(None);
    }

    let base = folder.map(|p| p.display().to_string()).unwrap_or_default();
    let mut factory = NixRdpdrBackendFactory::new(base);
    if let Some(path) = folder {
        factory = factory.with_drive(1, drive_name(path));
    }

    if target.printers {
        factory = factory.with_printer("Local printer".into(), PrintTarget::DefaultPrinter);
    }

    Ok(Some(Box::new(factory)))
}
