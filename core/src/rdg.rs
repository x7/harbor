use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use roxmltree::{Document, Node as Xml};

use crate::model::*;
use crate::secrets::Vault;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub servers: usize,
    pub groups: usize,
    pub passwords: usize,
    pub lost_passwords: usize,
    pub skipped: Vec<String>,
}

struct Reader<'a> {
    vault: &'a Vault,
    profiles: HashMap<String, Logon>,
    port: Option<u16>,
    display: Display,
    report: Report,
}

fn child<'a, 'i>(node: Xml<'a, 'i>, name: &str) -> Option<Xml<'a, 'i>> {
    node.children().find(|c| c.has_tag_name(name))
}

fn text(node: Xml, name: &str) -> String {
    child(node, name).and_then(|c| c.text()).unwrap_or_default().trim().to_string()
}

fn flag(node: Xml, name: &str, fallback: bool) -> bool {
    match text(node, name).to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => fallback,
    }
}

fn own<'a, 'i>(node: Xml<'a, 'i>, name: &str) -> Option<Xml<'a, 'i>> {
    child(node, name).filter(|c| c.attribute("inherit") != Some("FromParent"))
}

fn field(node: Xml, name: &str) -> String {
    let inner = child(node, "properties").map(|p| text(p, name)).unwrap_or_default();
    match inner.is_empty() {
        true => text(node, name),
        false => inner,
    }
}

fn utf16(raw: &[u8]) -> String {
    let wide: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();

    String::from_utf16_lossy(&wide).trim_end_matches('\0').to_string()
}

#[cfg(windows)]
fn unprotect(text: &str) -> Option<String> {
    use base64::Engine;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};

    let mut raw = base64::engine::general_purpose::STANDARD.decode(text).ok()?;
    let input = CRYPT_INTEGER_BLOB { cbData: raw.len() as u32, pbData: raw.as_mut_ptr() };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe { CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
    if ok == 0 {
        return None;
    }

    let plain = utf16(unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) });
    unsafe { LocalFree(out.pbData.cast()) };

    Some(plain)
}

#[cfg(not(windows))]
fn unprotect(_: &str) -> Option<String> {
    None
}

fn port(node: Xml) -> Option<u16> {
    own(node, "connectionSettings").and_then(|n| text(n, "port").parse().ok())
}

fn size(text: &str) -> Option<(u16, u16)> {
    let (w, h) = text.split_once('x')?;

    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

impl Reader<'_> {
    fn password(&mut self, node: Xml) -> Option<crate::secrets::Sealed> {
        let el = child(node, "password")?;
        let raw = el.text().unwrap_or_default().trim();
        if raw.is_empty() {
            return None;
        }

        let clear = el.attribute("storeAsClearText").is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let plain = match clear {
            true => Some(raw.to_string()),
            false => unprotect(raw),
        };
        let sealed = plain.and_then(|p| self.vault.seal(&p).ok());
        match sealed {
            Some(_) => self.report.passwords += 1,
            None => self.report.lost_passwords += 1,
        }

        sealed
    }

    fn logon(&mut self, node: Xml) -> Logon {
        let profile = self.profiles.get(&text(node, "profileName"));
        if let Some(known) = profile {
            return known.clone();
        }

        Logon { username: text(node, "userName"), domain: text(node, "domain"), password: self.password(node) }
    }

    fn gateway(&mut self, node: Xml) -> Gateway {
        let mode = match (flag(node, "enabled", false), flag(node, "localBypass", true)) {
            (false, _) => GatewayMode::Off,
            (true, true) => GatewayMode::WhenNeeded,
            (true, false) => GatewayMode::Always,
        };

        Gateway {
            mode,
            host: text(node, "hostName"),
            same_logon: flag(node, "credSharing", true),
            username: text(node, "userName"),
            domain: text(node, "domain"),
            password: self.password(node),
        }
    }

    fn settings(&mut self, node: Xml) -> Overrides {
        Overrides {
            logon: own(node, "logonCredentials").map(|n| self.logon(n)),
            gateway: own(node, "gatewaySettings").map(|n| self.gateway(n)),
            connection: own(node, "connectionSettings").map(connection),
            display: display(node, &self.display),
            local: own(node, "localResources").map(local),
            security: own(node, "securitySettings").map(security),
        }
    }

    fn server(&mut self, node: Xml) -> Option<Node> {
        let host = field(node, "name");
        let title = field(node, "displayName");
        let vm = field(node, "connectionType").starts_with("VirtualMachine");
        if vm || host.is_empty() {
            self.report.skipped.push(if title.is_empty() { host } else { title });

            return None;
        }

        let (host, inline_port) = split_address(&host);
        let inherited = self.port.filter(|_| inline_port == RDP_PORT);
        let port = port(node).or(inherited).unwrap_or(inline_port);
        let mut out = Node::server(if title.is_empty() { &host } else { &title }, &host, port);
        out.notes = field(node, "comment");
        out.settings = self.settings(node);
        self.report.servers += 1;

        Some(out)
    }

    fn group(&mut self, node: Xml, fallback: &str) -> Node {
        let outer = (self.port, self.display.clone(), self.profiles.clone());
        self.read_profiles(node);
        let name = field(node, "name");
        let mut out = Node::group(if name.is_empty() { fallback } else { &name }, Vec::new());
        out.notes = field(node, "comment");
        out.settings = self.settings(node);
        self.port = port(node).or(outer.0);
        if let Some(display) = &out.settings.display {
            self.display = display.clone();
        }

        let mut children = Vec::new();
        for el in node.children().filter(Xml::is_element) {
            match el.tag_name().name() {
                "group" => children.push(self.group(el, "Group")),
                "server" => children.extend(self.server(el)),
                _ => {}
            }
        }

        (self.port, self.display, self.profiles) = outer;
        if let Some(group) = out.as_group_mut() {
            group.children = children;
        }

        self.report.groups += 1;

        out
    }

    fn read_profiles(&mut self, node: Xml) {
        let Some(list) = child(node, "credentialsProfiles") else {
            return;
        };
        for el in list.children().filter(|c| c.has_tag_name("credentialsProfile")) {
            let name = text(el, "profileName");
            let logon = Logon { username: text(el, "userName"), domain: text(el, "domain"), password: self.password(el) };
            self.profiles.insert(name, logon);
        }
    }
}

fn connection(node: Xml) -> Connection {
    Connection {
        console: flag(node, "connectToConsole", false),
        start_program: text(node, "startProgram"),
        work_dir: text(node, "workingDir"),
        load_balance: text(node, "loadBalanceInfo"),
        ..Default::default()
    }
}

fn display(node: Xml, inherited: &Display) -> Option<Display> {
    let desktop = own(node, "remoteDesktop");
    let view = own(node, "displaySettings");
    if desktop.is_none() && view.is_none() {
        return None;
    }

    let mut out = inherited.clone();
    if let Some(el) = desktop {
        (out.width, out.height) = size(&text(el, "size")).unwrap_or((out.width, out.height));
        out.color_depth = text(el, "colorDepth").parse().ok().filter(|d| [15, 16, 24, 32].contains(d)).unwrap_or(out.color_depth);
    }

    if let Some(el) = view {
        out.thumbnail_scale = text(el, "thumbnailScale").parse().unwrap_or(1).clamp(1, 5);
        out.docked = scaled(flag(el, "smartSizeDockedWindows", false));
        out.undocked = scaled(flag(el, "smartSizeUndockedWindows", false));
    }

    Some(out)
}

fn scaled(smart: bool) -> ResizeMode {
    match smart {
        true => ResizeMode::Scale,
        false => ResizeMode::Match,
    }
}

fn local(node: Xml) -> Local {
    let audio = match text(node, "audioRedirection").as_str() {
        "Remote" | "1" => Audio::Server,
        "DoNotPlay" | "NoSound" | "2" => Audio::Off,
        _ => Audio::Here,
    };
    let system_keys = match text(node, "keyboardHook").as_str() {
        "Client" | "0" => SystemKeys::Here,
        "Remote" | "1" => SystemKeys::Always,
        _ => SystemKeys::FullScreen,
    };
    let drives = child(node, "redirectDrivesList").into_iter().flat_map(|l| l.children()).filter_map(|c| c.text());
    let folders = drives.map(str::trim).filter(|d| d.len() == 1).map(|d| PathBuf::from(format!("{d}:\\"))).collect();

    Local {
        audio,
        microphone: matches!(text(node, "audioCaptureRedirection").as_str(), "Record" | "1"),
        clipboard: flag(node, "redirectClipboard", true),
        folders: if cfg!(windows) { folders } else { Vec::new() },
        printers: flag(node, "redirectPrinters", false),
        smart_cards: flag(node, "redirectSmartCards", false),
        keyboard: 0,
        system_keys,
    }
}

fn security(node: Xml) -> Security {
    let certificate = match text(node, "authentication").as_str() {
        "None" | "0" => CertPolicy::Ignore,
        "Required" | "1" => CertPolicy::Strict,
        _ => CertPolicy::Ask,
    };

    Security { certificate, nla: true }
}

fn decode(raw: &[u8]) -> Result<String> {
    if let Some(wide) = raw.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(utf16(wide));
    }

    let body = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);

    String::from_utf8(body.to_vec()).context("The file is not text")
}

fn read_rdg(raw: &str, title: &str, vault: &Vault) -> Result<(Node, Report)> {
    let doc = Document::parse(raw).map_err(|e| anyhow!("This is not a valid RDCMan file: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("RDCMan") {
        bail!("This is not an RDCMan file");
    }

    let file = child(root, "file").ok_or_else(|| anyhow!("The file has no server list in it"))?;
    let mut reader = Reader { vault, profiles: HashMap::new(), port: None, display: Display::default(), report: Report::default() };
    reader.read_profiles(root);
    let node = reader.group(file, title);
    reader.report.groups -= 1;

    Ok((node, reader.report))
}

fn read_rdp(raw: &str, title: &str) -> Result<(Node, Report)> {
    let fields: HashMap<String, &str> = raw.lines().filter_map(|l| l.trim().splitn(3, ':').collect::<Vec<_>>().try_into().ok()).map(|[key, _, value]: [&str; 3]| (key.to_lowercase(), value)).collect();
    let get = |key: &str| fields.get(key).map(|v| v.trim().to_string()).unwrap_or_default();
    let address = get("full address");
    if address.is_empty() {
        bail!("The file does not name a server");
    }

    let (host, port) = split_address(&address);
    let port = match port {
        RDP_PORT => get("server port").parse().unwrap_or(port),
        _ => port,
    };
    let mut node = Node::server(title, &host, port);
    let username = get("username");
    if !username.is_empty() {
        node.settings.logon = Some(Logon { username, domain: get("domain"), password: None });
    }

    let gateway = get("gatewayhostname");
    let mode = match get("gatewayusagemethod").as_str() {
        "1" => GatewayMode::Always,
        "2" => GatewayMode::WhenNeeded,
        _ => GatewayMode::Off,
    };
    if !gateway.is_empty() {
        node.settings.gateway = Some(Gateway { mode, host: gateway, ..Default::default() });
    }

    Ok((node, Report { servers: 1, ..Default::default() }))
}

pub fn import(path: &Path, vault: &Vault) -> Result<(Node, Report)> {
    let raw = std::fs::read(path).with_context(|| format!("Could not read {}", path.display()))?;
    let title = path.file_stem().unwrap_or_default().to_string_lossy();
    let body = decode(&raw)?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rdp")) {
        return read_rdp(&body, &title);
    }

    read_rdg(&body, &title, vault)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<RDCMan programVersion="2.90" schemaVersion="3"><file>
<credentialsProfiles><credentialsProfile inherit="None"><profileName scope="Local">ops</profileName><userName>opsuser</userName><password>AQAAANCMnd8=</password><domain>CORP</domain></credentialsProfile></credentialsProfiles>
<properties><expanded>True</expanded><name>Work</name></properties>
<logonCredentials inherit="None"><profileName scope="File">ops</profileName></logonCredentials>
<group><properties><expanded>False</expanded><name>Web</name></properties>
<connectionSettings inherit="None"><connectToConsole>False</connectToConsole><port>3391</port></connectionSettings>
<displaySettings inherit="None"><thumbnailScale>2</thumbnailScale><smartSizeDockedWindows>True</smartSizeDockedWindows></displaySettings>
<server><properties><displayName>web one</displayName><name>10.0.0.1</name><comment>main &amp; only</comment></properties>
<connectionSettings inherit="None"><connectToConsole>True</connectToConsole><port>3390</port></connectionSettings>
<logonCredentials inherit="FromParent" /></server>
<server><properties><name>db.local</name></properties><logonCredentials inherit="None"><profileName scope="Local">Custom</profileName><userName>sa</userName><password storeAsClearText="True">hunter2</password><domain>.</domain></logonCredentials><remoteDesktop inherit="None"><size>1280 x 1024</size></remoteDesktop></server>
<server><properties><connectionType>VirtualMachineConsoleConnect</connectionType><name>hyperv</name></properties></server>
</group></file></RDCMan>"#;

    fn vault() -> (PathBuf, Vault) {
        let dir = std::env::temp_dir().join(format!("harbor-rdg-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("key"), "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=").unwrap();
        let vault = Vault::open(&dir).unwrap();

        (dir, vault)
    }

    #[test]
    fn reads_groups_servers_and_profiles() {
        let (dir, vault) = vault();
        let (node, report) = read_rdg(SAMPLE, "x", &vault).unwrap();
        let mut lib = Library::default();
        lib.add(None, node);
        let servers = lib.servers();
        assert_eq!((report.servers, report.groups, report.passwords, report.lost_passwords), (2, 1, 1, 1));
        assert_eq!(report.skipped, ["hyperv"]);
        assert_eq!(servers[0].label(), "web one");
        assert_eq!(servers[0].notes, "main & only");
        assert_eq!(servers[0].as_server().unwrap().port, 3390);
        assert_eq!(servers[1].as_server().unwrap().port, 3391);
        let first = lib.profile(servers[0].id);
        assert_eq!((first.logon.username.as_str(), first.logon.domain.as_str()), ("opsuser", "CORP"));
        assert!(first.connection.console);
        assert_eq!((first.display.docked, first.display.undocked), (ResizeMode::Scale, ResizeMode::Match));
        let second = lib.profile(servers[1].id);
        assert_eq!(vault.open_secret(second.logon.password.as_ref().unwrap()).unwrap(), "hunter2");
        assert_eq!((second.display.width, second.display.height, second.display.docked), (1280, 1024, ResizeMode::Scale));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn group_profiles_stay_inside_their_group() {
        let (dir, vault) = vault();
        let profile = |user: &str| format!("<credentialsProfiles><credentialsProfile inherit=\"None\"><profileName scope=\"Local\">ops</profileName><userName>{user}</userName><password storeAsClearText=\"True\">{user}-pw</password><domain>CORP</domain></credentialsProfile></credentialsProfiles>");
        let uses = r#"<logonCredentials inherit="None"><profileName scope="File">ops</profileName></logonCredentials>"#;
        let server = |name: &str| format!("<server><properties><name>{name}</name></properties>{uses}</server>");
        let file = format!(
            "<RDCMan><file>{}<properties><name>Work</name></properties><group><properties><name>Lab</name></properties>{}{}</group><group><properties><name>Prod</name></properties>{}</group>{}</file></RDCMan>",
            profile("fileuser"),
            profile("labuser"),
            server("lab1"),
            server("prod1"),
            server("loose1"),
        );
        let (node, _) = read_rdg(&file, "x", &vault).unwrap();
        let mut lib = Library::default();
        lib.add(None, node);
        let signs_in = |name: &str| {
            let server = lib.servers().into_iter().find(|n| n.label() == name).unwrap();
            let logon = lib.profile(server.id).logon;

            (logon.username, vault.open_secret(logon.password.as_ref().unwrap()).unwrap())
        };
        assert_eq!(signs_in("lab1"), ("labuser".into(), "labuser-pw".into()));
        assert_eq!(signs_in("prod1"), ("fileuser".into(), "fileuser-pw".into()));
        assert_eq!(signs_in("loose1"), ("fileuser".into(), "fileuser-pw".into()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn external_entities_are_refused() {
        let (dir, vault) = vault();
        let evil = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/passwd">]><RDCMan><file><properties><name>&x;</name></properties></file></RDCMan>"#;
        assert!(read_rdg(evil, "x", &vault).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rdp_files() {
        let (node, _) = read_rdp("full address:s:box.example:3391\r\nusername:s:CORP\\me\r\ngatewayhostname:s:gw\r\ngatewayusagemethod:i:2\r\n", "box").unwrap();
        assert_eq!(node.as_server().unwrap().address(), "box.example:3391");
        assert_eq!(node.settings.gateway.unwrap().mode, GatewayMode::WhenNeeded);

        let (saved, _) = read_rdp("full address:s:box.example:3391\r\nserver port:i:3389\r\n", "box").unwrap();
        assert_eq!(saved.as_server().unwrap().address(), "box.example:3391");
        let (bare, _) = read_rdp("full address:s:box.example\r\nserver port:i:3392\r\n", "box").unwrap();
        assert_eq!(bare.as_server().unwrap().address(), "box.example:3392");
    }
}
