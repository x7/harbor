use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub look: Look,
    pub thumbnails: bool,
    pub compact: bool,
    pub sidebar: f32,
    pub command_is_ctrl: bool,
    pub confirm_quit: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { look: Look::System, thumbnails: true, compact: false, sidebar: 250.0, command_is_ctrl: cfg!(target_os = "macos"), confirm_quit: true }
    }
}

impl Prefs {
    pub fn load(home: &Path) -> Self {
        std::fs::read(home.join("prefs.json")).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
    }

    pub fn save(&self, home: &Path) -> anyhow::Result<()> {
        harbor_core::store::write_atomic(&home.join("prefs.json"), &serde_json::to_vec_pretty(self)?)
    }
}
