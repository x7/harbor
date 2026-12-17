use std::cmp::Reverse;

use harbor_core::model::*;

use crate::icons::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    All,
    Favorites,
    Recent,
    Group(NodeId),
}

const RECENT: usize = 25;

pub const LIBRARY: [(Place, Icon, &str, &str); 3] = [
    (Place::All, Icon::Rack, "All servers", "1"),
    (Place::Favorites, Icon::Star, "Favorites", "2"),
    (Place::Recent, Icon::History, "Recent", "3"),
];

impl Place {
    pub fn group(self) -> Option<NodeId> {
        match self {
            Place::Group(id) => Some(id),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        LIBRARY.iter().find(|(place, ..)| *place == self).map_or("", |(_, _, title, _)| title)
    }

    pub fn servers(self, lib: &Library) -> Vec<&Node> {
        let mut all = match self {
            Place::Group(id) => return lib.servers_in(id),
            _ => lib.servers(),
        };
        let last = |n: &Node| n.as_server().and_then(|s| s.last_connected);
        if self == Place::Favorites {
            all.retain(|n| n.as_server().is_some_and(|s| s.favorite));
        }

        if self == Place::Recent {
            all.retain(|n| last(n).is_some());
            all.sort_by_key(|n| Reverse(last(n)));
            all.truncate(RECENT);
        }

        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_is_newest_first_and_favorites_only_holds_starred() {
        let mut lib = Library::default();
        for (idx, name) in ["old", "never", "new"].iter().enumerate() {
            let mut node = Node::server(name, name, RDP_PORT);
            let server = node.as_server_mut().unwrap();
            server.favorite = *name == "never";
            server.last_connected = (*name != "never").then(|| chrono::DateTime::from_timestamp(idx as i64 * 100, 0).unwrap());
            lib.add(None, node);
        }

        let names = |place: Place| place.servers(&lib).iter().map(|n| n.label().to_string()).collect::<Vec<_>>();
        assert_eq!(names(Place::Recent), ["new", "old"]);
        assert_eq!(names(Place::Favorites), ["never"]);
        assert_eq!(names(Place::All).len(), 3);
    }
}
