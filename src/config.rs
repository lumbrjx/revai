//! `~/.config/revai/config.toml`. Every key is optional.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Icons {
    Plain,
    Nerd,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct UiCfg {
    pub animate: bool,
    pub flip_ms: u64,
    pub icons: Icons,
    /// Syntax colors for code (true color terminals only).
    pub syntax: bool,
    /// Mouse: wheel, clicks and hover.
    pub mouse: bool,
}

impl Default for UiCfg {
    fn default() -> Self {
        UiCfg {
            animate: true,
            flip_ms: 300,
            icons: Icons::Plain,
            syntax: true,
            mouse: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub ui: UiCfg,
}

pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("revai").join("config.toml")
}

impl Config {
    /// Load from `path` (or the default path). A missing file gives defaults.
    pub fn load(path: Option<&Path>) -> anyhow::Result<Config> {
        let path = path.map(Path::to_path_buf).unwrap_or_else(default_path);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => anyhow::bail!("cannot read {}: {e}", path.display()),
        };
        toml::from_str(&text).map_err(|e| anyhow::anyhow!("bad config {}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_text(text: &str) -> anyhow::Result<Config> {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("config.toml");
        std::fs::write(&p, text).unwrap();
        Config::load(Some(&p))
    }

    #[test]
    fn empty_config_gives_defaults() {
        let c = load_text("").unwrap();
        assert!(c.ui.animate);
        assert_eq!(c.ui.flip_ms, 300);
        assert_eq!(c.ui.icons, Icons::Plain);
    }

    #[test]
    fn partial_config_overrides() {
        let c = load_text("[ui]\nflip_ms = 500\nicons = \"nerd\"\n").unwrap();
        assert_eq!(c.ui.flip_ms, 500);
        assert_eq!(c.ui.icons, Icons::Nerd);
        assert!(c.ui.animate);
    }

    #[test]
    fn mouse_defaults_on_and_can_be_turned_off() {
        assert!(load_text("").unwrap().ui.mouse);
        assert!(!load_text("[ui]\nmouse = false\n").unwrap().ui.mouse);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = tempfile::tempdir().unwrap();
        let c = Config::load(Some(&d.path().join("nope.toml"))).unwrap();
        assert_eq!(c.ui.flip_ms, 300);
    }

    #[test]
    fn bad_icons_value_is_an_error() {
        assert!(load_text("[ui]\nicons = \"fancy\"\n").is_err());
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert!(load_text("[other]\nx = 1\n[ui]\nfoo = 2\n").is_ok());
    }
}
