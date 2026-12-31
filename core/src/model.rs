use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::secrets::Sealed;

pub type NodeId = u64;

pub const RDP_PORT: u16 = 3389;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Logon {
    pub username: String,
    pub domain: String,
    pub password: Option<Sealed>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GatewayMode {
    #[default]
    Off,
    Always,
    WhenNeeded,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gateway {
    pub mode: GatewayMode,
    pub host: String,
    pub same_logon: bool,
    pub username: String,
    pub domain: String,
    pub password: Option<Sealed>,
}

impl Default for Gateway {
    fn default() -> Self {
        Self { mode: GatewayMode::Off, host: String::new(), same_logon: true, username: String::new(), domain: String::new(), password: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connection {
    pub console: bool,
    pub reconnect: bool,
    pub start_program: String,
    pub work_dir: String,
    pub load_balance: String,
}

impl Default for Connection {
    fn default() -> Self {
        Self { console: false, reconnect: true, start_program: String::new(), work_dir: String::new(), load_balance: String::new() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizeMode {
    #[default]
    Match,
    Scale,
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    pub docked: ResizeMode,
    pub undocked: ResizeMode,
    pub width: u16,
    pub height: u16,
    pub color_depth: u32,
    pub match_scaling: bool,
    pub thumbnail_scale: u8,
    pub wallpaper: bool,
    pub font_smoothing: bool,
    pub animations: bool,
    pub themes: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            docked: ResizeMode::Match,
            undocked: ResizeMode::Match,
            width: 1920,
            height: 1080,
            color_depth: 32,
            match_scaling: true,
            thumbnail_scale: 1,
            wallpaper: true,
            font_smoothing: true,
            animations: true,
            themes: true,
        }
    }
}

impl Display {
    pub fn mode(&self, undocked: bool) -> ResizeMode {
        match undocked {
            true => self.undocked,
            false => self.docked,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Audio {
    #[default]
    Here,
    Server,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemKeys {
    Here,
    #[default]
    FullScreen,
    Always,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Local {
    pub audio: Audio,
    pub microphone: bool,
    pub clipboard: bool,
    pub folders: Vec<PathBuf>,
    pub printers: bool,
    pub smart_cards: bool,
    pub keyboard: u32,
    pub system_keys: SystemKeys,
}

impl Default for Local {
    fn default() -> Self {
        Self { audio: Audio::Here, microphone: false, clipboard: true, folders: Vec::new(), printers: false, smart_cards: false, keyboard: 0, system_keys: SystemKeys::FullScreen }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CertPolicy {
    #[default]
    Ask,
    Strict,
    Ignore,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Security {
    pub certificate: CertPolicy,
    pub nla: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self { certificate: CertPolicy::Ask, nla: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub logon: Logon,
    pub gateway: Gateway,
    pub connection: Connection,
    pub display: Display,
    pub local: Local,
    pub security: Security,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logon: Option<Logon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gateway: Option<Gateway>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<Connection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<Display>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local: Option<Local>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<Security>,
}

fn replace<T: Clone>(slot: &mut T, with: &Option<T>) {
    if let Some(value) = with {
        *slot = value.clone();
    }
}

macro_rules! carry {
    ($to:expr, $was:expr, $now:expr, $($field:ident),+) => {{
        $(if $was.$field != $now.$field {
            $to.$field = $now.$field.clone();
        })+
    }};
}

impl Profile {
    pub fn apply(&mut self, over: &Overrides) {
        replace(&mut self.logon, &over.logon);
        replace(&mut self.gateway, &over.gateway);
        replace(&mut self.connection, &over.connection);
        replace(&mut self.display, &over.display);
        replace(&mut self.local, &over.local);
        replace(&mut self.security, &over.security);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub favorite: bool,
    pub last_connected: Option<DateTime<Utc>>,
}

impl Server {
    pub fn address(&self) -> String {
        match (self.port, self.host.contains(':')) {
            (0 | RDP_PORT, _) => self.host.clone(),
            (port, true) => format!("[{}]:{port}", self.host),
            (port, false) => format!("{}:{port}", self.host),
        }
    }

    pub fn port(&self) -> u16 {
        match self.port {
            0 => RDP_PORT,
            port => port,
        }
    }
}

pub fn split_address(text: &str) -> (String, u16) {
    let text = text.trim();
    if let Some((host, rest)) = text.strip_prefix('[').and_then(|t| t.split_once(']')) {
        let port = rest.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(RDP_PORT);

        return (host.to_string(), port);
    }

    if text.matches(':').count() != 1 {
        return (text.to_string(), RDP_PORT);
    }

    let (host, port) = text.split_once(':').unwrap_or((text, ""));

    match port.parse() {
        Ok(port) => (host.to_string(), port),
        Err(_) => (text.to_string(), RDP_PORT),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub expanded: bool,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Group(Group),
    Server(Server),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default)]
    pub settings: Overrides,
    #[serde(flatten)]
    pub kind: Kind,
}

impl Node {
    pub fn server(name: &str, host: &str, port: u16) -> Self {
        let kind = Kind::Server(Server { host: host.to_string(), port, ..Default::default() });

        Self { id: 0, name: name.to_string(), notes: String::new(), settings: Overrides::default(), kind }
    }

    pub fn group(name: &str, children: Vec<Node>) -> Self {
        Self { id: 0, name: name.to_string(), notes: String::new(), settings: Overrides::default(), kind: Kind::Group(Group { expanded: true, children }) }
    }

    pub fn as_server(&self) -> Option<&Server> {
        match &self.kind {
            Kind::Server(server) => Some(server),
            Kind::Group(_) => None,
        }
    }

    pub fn as_server_mut(&mut self) -> Option<&mut Server> {
        match &mut self.kind {
            Kind::Server(server) => Some(server),
            Kind::Group(_) => None,
        }
    }

    pub fn as_group(&self) -> Option<&Group> {
        match &self.kind {
            Kind::Group(group) => Some(group),
            Kind::Server(_) => None,
        }
    }

    pub fn as_group_mut(&mut self) -> Option<&mut Group> {
        match &mut self.kind {
            Kind::Group(group) => Some(group),
            Kind::Server(_) => None,
        }
    }

    pub fn is_group(&self) -> bool {
        self.as_group().is_some()
    }

    pub fn children(&self) -> &[Node] {
        self.as_group().map(|g| g.children.as_slice()).unwrap_or_default()
    }

    pub fn label(&self) -> &str {
        match (&self.kind, self.name.is_empty()) {
            (Kind::Server(server), true) => &server.host,
            _ => &self.name,
        }
    }

    pub fn servers<'a>(&'a self, out: &mut Vec<&'a Node>) {
        if !self.is_group() {
            out.push(self);
        }

        for child in self.children() {
            child.servers(out);
        }
    }

    fn carry(&mut self, was: &Node, now: &Node) {
        carry!(self, was, now, name, notes);
        carry!(self.settings, was.settings, now.settings, logon, gateway, connection, display, local, security);
        match (&mut self.kind, &was.kind, &now.kind) {
            (Kind::Server(to), Kind::Server(was), Kind::Server(now)) => carry!(to, was, now, host, port, favorite, last_connected),
            (Kind::Group(to), Kind::Group(was), Kind::Group(now)) => carry!(to, was, now, expanded),
            _ => {}
        }
    }

    fn renumber(&mut self, next: &mut NodeId) {
        self.id = *next;
        *next += 1;
        for child in self.as_group_mut().map(|g| g.children.iter_mut()).into_iter().flatten() {
            child.renumber(next);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub version: u32,
    next_id: NodeId,
    #[serde(default)]
    pub defaults: Profile,
    pub nodes: Vec<Node>,
}

impl Default for Library {
    fn default() -> Self {
        Self { version: 1, next_id: 1, defaults: Profile::default(), nodes: Vec::new() }
    }
}

fn find(nodes: &[Node], id: NodeId) -> Option<&Node> {
    nodes.iter().find_map(|n| match n.id == id {
        true => Some(n),
        false => find(n.children(), id),
    })
}

fn find_mut(nodes: &mut [Node], id: NodeId) -> Option<&mut Node> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }

        let hit = node.as_group_mut().and_then(|g| find_mut(&mut g.children, id));
        if hit.is_some() {
            return hit;
        }
    }

    None
}

fn trail(nodes: &[Node], id: NodeId, path: &mut Vec<NodeId>) -> bool {
    for node in nodes {
        path.push(node.id);
        if node.id == id || trail(node.children(), id, path) {
            return true;
        }

        path.pop();
    }

    false
}

fn take(nodes: &mut Vec<Node>, id: NodeId) -> Option<Node> {
    if let Some(idx) = nodes.iter().position(|n| n.id == id) {
        return Some(nodes.remove(idx));
    }

    nodes.iter_mut().filter_map(Node::as_group_mut).find_map(|g| take(&mut g.children, id))
}

impl Library {
    pub fn get(&self, id: NodeId) -> Option<&Node> {
        find(&self.nodes, id)
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        find_mut(&mut self.nodes, id)
    }

    pub fn path(&self, id: NodeId) -> Vec<NodeId> {
        let mut path = Vec::new();
        trail(&self.nodes, id, &mut path);

        path
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let path = self.path(id);

        path.len().checked_sub(2).map(|idx| path[idx])
    }

    pub fn location(&self, id: NodeId) -> String {
        let path = self.path(id);
        let names: Vec<&str> = path.iter().rev().skip(1).rev().filter_map(|id| self.get(*id)).map(Node::label).collect();

        names.join(" / ")
    }

    pub fn inherited(&self, parent: Option<NodeId>) -> Profile {
        let mut profile = self.defaults.clone();
        for id in parent.map(|id| self.path(id)).unwrap_or_default() {
            if let Some(node) = self.get(id) {
                profile.apply(&node.settings);
            }
        }

        profile
    }

    pub fn profile(&self, id: NodeId) -> Profile {
        self.inherited(Some(id))
    }

    pub fn children(&self, parent: Option<NodeId>) -> &[Node] {
        match parent {
            Some(id) => self.get(id).map(Node::children).unwrap_or_default(),
            None => &self.nodes,
        }
    }

    fn children_mut(&mut self, parent: Option<NodeId>) -> &mut Vec<Node> {
        let parent = parent.filter(|id| self.get(*id).is_some_and(Node::is_group));
        let Some(id) = parent else {
            return &mut self.nodes;
        };

        &mut find_mut(&mut self.nodes, id).and_then(Node::as_group_mut).expect("checked above").children
    }

    pub fn add(&mut self, parent: Option<NodeId>, mut node: Node) -> NodeId {
        let id = self.next_id;
        node.renumber(&mut self.next_id);
        self.children_mut(parent).push(node);

        id
    }

    pub fn remove(&mut self, id: NodeId) -> Option<Node> {
        take(&mut self.nodes, id)
    }

    pub fn bring_back(&mut self, earlier: Library) {
        let next_id = self.next_id.max(earlier.next_id);
        *self = Library { next_id, ..earlier };
    }

    /// Takes back the change that led from `before` to `after` and keeps everything done since.
    pub fn undo(&mut self, before: Library, after: &Library) {
        let now = self.clone();
        self.bring_back(before);
        carry!(self.defaults, after.defaults, now.defaults, logon, gateway, connection, display, local, security);
        let mut all = Vec::new();
        for node in &now.nodes {
            walk(node, &mut all);
        }

        for node in &all {
            let Some(was) = after.get(node.id) else {
                let mut fresh = (*node).clone();
                if let Some(group) = fresh.as_group_mut() {
                    group.children.clear();
                }

                let home = now.path(node.id).into_iter().rev().skip(1).find(|id| self.get(*id).is_some());
                self.children_mut(home).push(fresh);
                continue;
            };
            let Some(kept) = self.get_mut(node.id) else {
                continue;
            };
            kept.carry(was, node);
            let parent = now.parent(node.id);
            if parent != after.parent(node.id) && parent.is_none_or(|id| self.get(id).is_some()) {
                self.move_to(node.id, parent, None);
            }
        }

        self.follow_order(None, &now, after);
        for group in all.iter().filter(|n| n.is_group()) {
            self.follow_order(Some(group.id), &now, after);
        }
    }

    fn follow_order(&mut self, parent: Option<NodeId>, now: &Library, after: &Library) {
        let order: Vec<NodeId> = now.children(parent).iter().map(|n| n.id).collect();
        let stayed: Vec<NodeId> = after.children(parent).iter().map(|n| n.id).filter(|id| order.contains(id)).collect();
        let gone = parent.is_some_and(|id| self.get(id).is_none());
        if gone || order.starts_with(&stayed) {
            return;
        }

        let list = self.children_mut(parent);
        let mut spot = None;
        let mut spots: Vec<(Option<usize>, Node)> = Vec::new();
        for node in list.drain(..) {
            spot = order.iter().position(|id| *id == node.id).or(spot);
            spots.push((spot, node));
        }

        spots.sort_by_key(|(spot, _)| *spot);
        list.extend(spots.into_iter().map(|(_, node)| node));
    }

    pub fn can_move(&self, id: NodeId, parent: Option<NodeId>) -> bool {
        parent.is_none_or(|p| !self.path(p).contains(&id))
    }

    pub fn move_to(&mut self, id: NodeId, parent: Option<NodeId>, before: Option<NodeId>) -> bool {
        if before == Some(id) || !self.can_move(id, parent) {
            return false;
        }

        let Some(node) = self.remove(id) else {
            return false;
        };
        let list = self.children_mut(parent);
        let idx = before.and_then(|b| list.iter().position(|n| n.id == b)).unwrap_or(list.len());
        list.insert(idx, node);

        true
    }

    pub fn duplicate(&mut self, id: NodeId) -> Option<NodeId> {
        let mut copy = self.get(id)?.clone();
        copy.name = format!("{} copy", copy.label());
        let parent = self.parent(id);

        Some(self.add(parent, copy))
    }

    pub fn sort(&mut self, parent: Option<NodeId>) {
        self.children_mut(parent).sort_by_key(|n| (!n.is_group(), n.label().to_lowercase()));
    }

    pub fn servers(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        for node in &self.nodes {
            node.servers(&mut out);
        }

        out
    }

    pub fn servers_in(&self, id: NodeId) -> Vec<&Node> {
        let mut out = Vec::new();
        if let Some(node) = self.get(id) {
            node.servers(&mut out);
        }

        out
    }

    pub fn same_content(&self, other: &Self) -> bool {
        let [mut a, mut b] = [self.clone(), other.clone()];
        for node in a.nodes.iter_mut().chain(b.nodes.iter_mut()) {
            visit(node, &mut settle);
        }

        a == b
    }

    pub fn without_secrets(&self) -> Self {
        let mut copy = self.clone();
        copy.defaults.logon.password = None;
        copy.defaults.gateway.password = None;
        for node in &mut copy.nodes {
            visit(node, &mut forget);
        }

        copy
    }
}

fn walk<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(node);
    for child in node.children() {
        walk(child, out);
    }
}

fn visit(node: &mut Node, act: &mut impl FnMut(&mut Node)) {
    act(node);
    for child in node.as_group_mut().map(|g| g.children.iter_mut()).into_iter().flatten() {
        visit(child, act);
    }
}

fn settle(node: &mut Node) {
    match &mut node.kind {
        Kind::Group(group) => group.expanded = true,
        Kind::Server(server) => server.last_connected = None,
    }
}

fn forget(node: &mut Node) {
    if let Some(logon) = &mut node.settings.logon {
        logon.password = None;
    }

    if let Some(gateway) = &mut node.settings.gateway {
        gateway.password = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Library, NodeId, NodeId, NodeId) {
        let mut lib = Library::default();
        let outer = lib.add(None, Node::group("Prod", vec![]));
        let inner = lib.add(Some(outer), Node::group("Web", vec![]));
        let web = lib.add(Some(inner), Node::server("web1", "10.0.0.1", 3389));

        (lib, outer, inner, web)
    }

    #[test]
    fn nearest_override_wins() {
        let (mut lib, outer, inner, web) = sample();
        lib.get_mut(outer).unwrap().settings.logon = Some(Logon { username: "outer".into(), ..Default::default() });
        assert_eq!(lib.profile(web).logon.username, "outer");
        lib.get_mut(inner).unwrap().settings.logon = Some(Logon { username: "inner".into(), ..Default::default() });
        assert_eq!(lib.profile(web).logon.username, "inner");
        assert_eq!(lib.profile(outer).logon.username, "outer");
    }

    #[test]
    fn group_cannot_move_into_itself() {
        let (mut lib, outer, inner, web) = sample();
        assert!(!lib.move_to(outer, Some(inner), None));
        assert!(!lib.move_to(outer, Some(outer), None));
        assert!(lib.move_to(web, None, Some(outer)));
        assert_eq!(lib.nodes[0].id, web);
        assert_eq!(lib.servers().len(), 1);
    }

    #[test]
    fn copies_get_new_ids() {
        let (mut lib, outer, ..) = sample();
        let copy = lib.duplicate(outer).unwrap();
        let mut ids: Vec<_> = lib.servers().iter().map(|n| n.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 2);
        assert_ne!(copy, outer);
    }

    #[test]
    fn going_back_never_reuses_ids() {
        let (mut lib, ..) = sample();
        let earlier = lib.clone();
        let later = lib.add(None, Node::server("later", "10.0.0.9", 3389));
        lib.bring_back(earlier.clone());
        assert_eq!(lib.nodes, earlier.nodes);
        assert!(lib.get(later).is_none());
        let fresh = lib.add(None, Node::server("fresh", "10.0.0.5", 3389));
        assert!(fresh > later);
    }

    #[test]
    fn undo_keeps_what_was_done_since() {
        let (mut lib, outer, inner, web) = sample();
        let db = lib.add(None, Node::server("db", "10.0.0.2", 3389));
        let before = lib.clone();
        lib.remove(db);
        let after = lib.clone();
        let fresh = lib.add(Some(inner), Node::server("fresh", "10.0.0.5", 3389));
        lib.get_mut(web).unwrap().as_server_mut().unwrap().host = "10.0.0.7".into();
        lib.defaults.logon.username = "joe".into();
        lib.move_to(inner, None, Some(outer));
        lib.undo(before.clone(), &after);
        assert_eq!(lib.nodes.iter().map(|n| n.id).collect::<Vec<_>>(), [inner, outer, db]);
        assert_eq!(lib.children(Some(inner)).iter().map(|n| n.id).collect::<Vec<_>>(), [web, fresh]);
        assert_eq!(lib.get(web).unwrap().as_server().unwrap().host, "10.0.0.7");
        assert_eq!(lib.defaults.logon.username, "joe");

        let (before, mut lib) = (before.clone(), before);
        let lab = lib.add(None, Node::group("Lab", vec![Node::server("lab1", "10.0.1.1", 3389)]));
        let after = lib.clone();
        let fresh = lib.add(Some(lab), Node::server("fresh", "10.0.0.5", 3389));
        lib.move_to(db, Some(lab), None);
        lib.undo(before, &after);
        assert_eq!(lib.nodes.iter().map(|n| n.id).collect::<Vec<_>>(), [outer, db, fresh]);
    }

    #[test]
    fn addresses() {
        assert_eq!(split_address("host"), ("host".into(), 3389));
        assert_eq!(split_address("host:3390"), ("host".into(), 3390));
        assert_eq!(split_address("[fe80::1]:99"), ("fe80::1".into(), 99));
        assert_eq!(split_address("fe80::1"), ("fe80::1".into(), 3389));
    }
}
