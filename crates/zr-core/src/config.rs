//! User settings: `~/.config/zorinrust/config.toml`.
//!
//! Every field has a default so an old file keeps working after an update.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub fn as_str(&self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    pub fn parse(value: &str) -> Option<Edge> {
        match value.to_lowercase().as_str() {
            "top" => Some(Edge::Top),
            "bottom" => Some(Edge::Bottom),
            "left" => Some(Edge::Left),
            "right" => Some(Edge::Right),
            _ => None,
        }
    }

    pub fn is_vertical(&self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    pub edge: Edge,
    pub thickness: u32,
    pub autohide: bool,
    pub show_cpu: bool,
    pub show_memory: bool,
    pub show_clock: bool,
    pub show_power: bool,
    pub clock_format: String,
    pub centered_apps: bool,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            edge: Edge::Top,
            thickness: 36,
            autohide: false,
            show_cpu: true,
            show_memory: true,
            show_clock: true,
            show_power: true,
            clock_format: "%H:%M".to_string(),
            centered_apps: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig {
    pub roots: Vec<PathBuf>,
    pub excludes: Vec<String>,
    pub max_results: usize,
    /// Search inside text files by default (slower).
    pub content: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            roots: vec![crate::xdg::home()],
            excludes: vec![
                ".git".into(),
                ".cache".into(),
                "node_modules".into(),
                "target".into(),
                ".local/share/Trash".into(),
            ],
            max_results: 80,
            content: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Theme name: normal, terminal, dock, tiling, white-road, ruby, win98, win7, oxid.
    pub style: String,
    /// `en` or `id`; empty means "follow the desktop".
    pub language: String,
    pub bar: BarConfig,
    pub search: SearchConfig,
    /// Desktop ids pinned to the bar.
    pub pinned: Vec<String>,
    /// Show the desktop clock in 24-hour form.
    pub clock_24h: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            style: "normal".to_string(),
            language: String::new(),
            bar: BarConfig::default(),
            search: SearchConfig::default(),
            pinned: vec![
                "org.gnome.Nautilus.desktop".into(),
                "org.gnome.Terminal.desktop".into(),
                "org.gnome.TextEditor.desktop".into(),
                "firefox_firefox.desktop".into(),
                "zr-settings.desktop".into(),
            ],
            clock_24h: true,
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Config {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Config::default();
        };
        toml::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn search_options(&self) -> crate::search::FileSearchOptions {
        crate::search::FileSearchOptions {
            roots: self.search.roots.clone(),
            excludes: self.search.excludes.clone(),
            max_results: self.search.max_results,
            content: self.search.content,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.style, "normal");
        assert_eq!(config.bar.edge, Edge::Top);
        assert!(config.bar.show_cpu && config.bar.show_memory && config.bar.show_clock);
        assert!(!config.search.roots.is_empty());
        assert!(config.search.excludes.iter().any(|e| e == "node_modules"));
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = TempDir::new("config");
        let path = dir.join("nested/config.toml");
        let mut config = Config {
            style: "ruby".into(),
            ..Default::default()
        };
        config.bar.edge = Edge::Left;
        config.bar.thickness = 48;
        config.pinned.push("code.desktop".into());
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
    }

    #[test]
    fn partial_files_keep_defaults_for_missing_keys() {
        let dir = TempDir::new("config-partial");
        let path = dir.write("config.toml", "[bar]\nthickness = 52\nedge = \"bottom\"\n");
        let config = Config::load(&path);
        assert_eq!(config.bar.thickness, 52);
        assert_eq!(config.bar.edge, Edge::Bottom);
        assert!(config.bar.show_cpu, "unset keys keep their default");
        assert_eq!(config.style, "normal");
    }

    #[test]
    fn broken_file_falls_back_to_defaults() {
        let dir = TempDir::new("config-broken");
        let path = dir.write("config.toml", "this is = not toml [");
        assert_eq!(Config::load(&path), Config::default());
    }

    #[test]
    fn missing_file_is_not_an_error() {
        assert_eq!(
            Config::load(Path::new("/nonexistent/zorinrust/config.toml")),
            Config::default()
        );
    }

    #[test]
    fn edges_parse_both_ways() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            assert_eq!(Edge::parse(edge.as_str()), Some(edge));
        }
        assert_eq!(Edge::parse("sideways"), None);
        assert!(Edge::Left.is_vertical());
        assert!(!Edge::Top.is_vertical());
    }

    #[test]
    fn search_options_follow_the_config() {
        let mut config = Config::default();
        config.search.max_results = 12;
        config.search.content = true;
        let options = config.search_options();
        assert_eq!(options.max_results, 12);
        assert!(options.content);
    }
}
