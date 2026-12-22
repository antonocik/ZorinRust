//! XDG base directories. Every function has a pure variant that takes the
//! environment values so the resolution rules can be tested.

use std::path::PathBuf;

pub const APP_DIR: &str = "zorinrust";

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// `$XDG_CONFIG_HOME`, defaulting to `~/.config`.
pub fn config_home() -> PathBuf {
    resolve_config_home(env_path("XDG_CONFIG_HOME"), home())
}

/// `$XDG_DATA_HOME`, defaulting to `~/.local/share`.
pub fn data_home() -> PathBuf {
    resolve_data_home(env_path("XDG_DATA_HOME"), home())
}

/// `$XDG_CACHE_HOME`, defaulting to `~/.cache`.
pub fn cache_home() -> PathBuf {
    env_path("XDG_CACHE_HOME").unwrap_or_else(|| home().join(".cache"))
}

pub fn home() -> PathBuf {
    env_path("HOME").unwrap_or_else(|| PathBuf::from("/"))
}

/// `$XDG_DATA_DIRS`, defaulting to `/usr/local/share:/usr/share`.
pub fn data_dirs() -> Vec<PathBuf> {
    resolve_data_dirs(std::env::var("XDG_DATA_DIRS").ok().as_deref())
}

/// Directories holding `applications/*.desktop`, highest priority first.
pub fn desktop_dirs() -> Vec<PathBuf> {
    desktop_dirs_from(&data_dirs())
}

pub fn desktop_dirs_from(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = dirs.iter().map(|d| d.join("applications")).collect();
    out.push(data_home().join("applications"));
    out
}

/// `~/.config/zorinrust`
pub fn config_dir() -> PathBuf {
    config_home().join(APP_DIR)
}

/// `~/.local/share/zorinrust`
pub fn data_dir() -> PathBuf {
    data_home().join(APP_DIR)
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn resolve_config_home(value: Option<PathBuf>, home: PathBuf) -> PathBuf {
    value.unwrap_or_else(|| home.join(".config"))
}

pub fn resolve_data_home(value: Option<PathBuf>, home: PathBuf) -> PathBuf {
    value.unwrap_or_else(|| home.join(".local/share"))
}

pub fn resolve_data_dirs(value: Option<&str>) -> Vec<PathBuf> {
    match value {
        Some(v) if !v.trim().is_empty() => v
            .split(':')
            .filter(|p| p.starts_with('/'))
            .map(PathBuf::from)
            .collect(),
        _ => vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_home_defaults_to_dot_config() {
        let home = PathBuf::from("/home/zorin");
        assert_eq!(
            resolve_config_home(None, home.clone()),
            PathBuf::from("/home/zorin/.config")
        );
        assert_eq!(
            resolve_config_home(Some(PathBuf::from("/tmp/cfg")), home),
            PathBuf::from("/tmp/cfg")
        );
    }

    #[test]
    fn data_home_defaults_to_local_share() {
        assert_eq!(
            resolve_data_home(None, PathBuf::from("/home/zorin")),
            PathBuf::from("/home/zorin/.local/share")
        );
    }

    #[test]
    fn data_dirs_use_environment_order_and_skip_relative() {
        let dirs = resolve_data_dirs(Some("/opt/share:/usr/share:relative/path"));
        assert_eq!(
            dirs,
            vec![PathBuf::from("/opt/share"), PathBuf::from("/usr/share")]
        );
    }

    #[test]
    fn data_dirs_fall_back_to_system_paths() {
        assert_eq!(
            resolve_data_dirs(None),
            vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share")
            ]
        );
        assert_eq!(resolve_data_dirs(Some("  ")).len(), 2);
    }

    #[test]
    fn desktop_dirs_append_user_directory_last() {
        let dirs = desktop_dirs_from(&[PathBuf::from("/usr/share")]);
        assert_eq!(dirs[0], PathBuf::from("/usr/share/applications"));
        assert_eq!(dirs.len(), 2);
    }
}
