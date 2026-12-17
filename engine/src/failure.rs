use ironrdp_client::rdp::RdpOutputEvent;
use ironrdp_connector::{ConnectorError, ConnectorErrorKind};
use ironrdp_session::GracefulDisconnectReason;
use ironrdp_pdu::rdp::server_error_info::{ErrorInfo, ProtocolIndependentCode as Code};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Closed,
    SignedOut,
    Server,
    Login,
    Certificate,
    Unreachable,
    Lost,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub cause: Cause,
    pub message: String,
    pub advice: &'static str,
    pub detail: String,
}

impl Failure {
    pub(crate) fn new(cause: Cause, message: &str, detail: String) -> Self {
        Self { cause, message: message.to_string(), advice: "", detail }
    }

    fn advise(self, advice: &'static str) -> Self {
        Self { advice, ..self }
    }

    pub(crate) fn closed() -> Self {
        Self::new(Cause::Closed, "Disconnected", String::new())
    }

    pub fn calm(&self) -> bool {
        matches!(self.cause, Cause::Closed | Cause::SignedOut)
    }

    pub fn can_retry(&self) -> bool {
        matches!(self.cause, Cause::Lost | Cause::Unreachable)
    }
}

pub(crate) fn chain(error: &dyn std::error::Error) -> String {
    let mut out = error.to_string();
    let mut next = error.source();
    while let Some(inner) = next {
        let text = inner.to_string();
        if !out.contains(&text) {
            out = format!("{out}: {text}");
        }

        next = inner.source();
    }

    out
}

fn io_kind(error: &(dyn std::error::Error + 'static)) -> Option<std::io::ErrorKind> {
    let mut next = Some(error);
    while let Some(inner) = next {
        if let Some(io) = inner.downcast_ref::<std::io::Error>() {
            return Some(io.kind());
        }

        next = inner.source();
    }

    None
}

pub(crate) fn from_connect(error: &ConnectorError) -> Failure {
    let detail = chain(error);
    let lower = detail.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["certificate", "unknownissuer", "notvalidforname"]) {
        return Failure::new(Cause::Certificate, "Certificate not accepted", detail).advise("This server is set to accept trusted certificates only. You can change that on its Security page.");
    }

    if matches!(error.kind(), ConnectorErrorKind::AccessDenied | ConnectorErrorKind::Credssp(_)) || has(&["logon_failure", "logondenied", "logon denied"]) {
        return Failure::new(Cause::Login, login_message(&lower), detail);
    }

    if matches!(error.kind(), ConnectorErrorKind::Negotiation(_)) {
        return Failure::new(Cause::Server, "Sign-in method not allowed", detail).advise("The server wants a different way of signing in. Try switching Network Level Authentication on its Security page.");
    }

    use std::io::ErrorKind as Io;
    let slow = ("The server didn't answer", "Check that it's turned on and that this network or VPN can reach it.");
    let (message, advice) = match io_kind(error) {
        Some(Io::ConnectionRefused) => ("Connection refused", "Check that Remote Desktop is on there and the port is right."),
        Some(Io::TimedOut) => slow,
        Some(Io::HostUnreachable | Io::NetworkUnreachable) => ("Server out of reach", "This network has no way to reach it. If it needs a VPN, connect to that first."),
        _ if has(&["lookup", "resolve", "name or service", "no such host", "nodename"]) => ("Server not found", "Check the spelling of the address. Short names often only work on the office network or VPN."),
        _ if has(&["timed out", "timeout"]) => slow,
        Some(_) => ("Connection lost while signing in", "The server stopped answering partway through. Trying again often works."),
        None => return Failure::new(Cause::Other, "Could not connect", detail),
    };

    Failure::new(Cause::Unreachable, message, detail).advise(advice)
}

fn login_message(detail: &str) -> &'static str {
    let table = [
        ("expired", "The password has expired"),
        ("must_change", "The password has to be changed before signing in"),
        ("must change", "The password has to be changed before signing in"),
        ("locked", "The account is locked"),
        ("disabled", "The account is disabled"),
    ];

    table.iter().find(|(word, _)| detail.contains(word)).map_or("The user name or password is wrong", |(_, text)| text)
}

pub(crate) fn from_info(info: ErrorInfo) -> Option<Failure> {
    let detail = info.description();
    let ErrorInfo::ProtocolIndependentCode(code) = info else {
        return Some(Failure::new(Cause::Server, "The server ended the session", detail));
    };
    let (cause, message, advice) = match code {
        Code::None => return None,
        Code::LogoffByUser | Code::RpcInitiatedLogoff => (Cause::SignedOut, "Signed out", ""),
        Code::RpcInitiatedDisconnectByuser => (Cause::SignedOut, "Disconnected from inside the session", ""),
        Code::RpcInitiatedDisconnect => (Cause::Server, "An administrator ended the session", ""),
        Code::DisconnectedByOtherconnection => (Cause::Server, "Opened on another computer", "Someone signed in to this session from somewhere else. Connecting again takes it back."),
        Code::IdleTimeout => (Cause::Server, "Closed for being idle", "The server closes sessions nobody is using. Your programs may still be open there."),
        Code::LogonTimeout => (Cause::Server, "Session time limit reached", "The server only allows sessions to last so long. Your programs may still be open there."),
        Code::ServerInsufficientPrivileges => (Cause::Login, "This user is not allowed to sign in with Remote Desktop", ""),
        Code::ServerDeniedConnection => (Cause::Server, "The server turned the connection down", "It may be full or closed to new sessions. An administrator can check."),
        Code::ServerFreshCredentialsRequired => (Cause::Login, "The server wants the password typed in every time", ""),
        Code::ServerShutdown | Code::ServerReboot => (Cause::Lost, "The server is restarting", "Give it a minute, then connect again."),
        _ => (Cause::Server, "The server ended the session", ""),
    };

    Some(Failure::new(cause, message, detail).advise(advice))
}

pub(crate) fn from_end(event: RdpOutputEvent) -> Option<Failure> {
    match event {
        RdpOutputEvent::ConnectionFailure(error) => Some(from_connect(&error)),
        RdpOutputEvent::Terminated(Ok(GracefulDisconnectReason::UserInitiated)) => Some(Failure::closed()),
        RdpOutputEvent::Terminated(Ok(reason)) => Some(Failure::new(Cause::Server, "The server ended the session", reason.description())),
        RdpOutputEvent::Terminated(Err(error)) => Some(Failure::new(Cause::Lost, "Connection lost", chain(&error)).advise("Check that this computer is still online, then connect again.")),
        _ => None,
    }
}
