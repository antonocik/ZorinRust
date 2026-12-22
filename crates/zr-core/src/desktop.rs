//! Reading freedesktop `.desktop` entries, the Linux counterpart of the
//! Start-menu shortcuts WinRust reads from the shell folders.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    /// File name relative to the applications directory, `/` replaced by `-`.
    pub id: String,
    pub name: String,
    pub generic_name: Option<String>,
    pub comment: Option<String>,
    pub exec: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub terminal: bool,
    pub no_display: bool,
    pub path: PathBuf,
}

impl DesktopEntry {
    /// Lowercased text a query is matched against: name, generic name, keywords.
    pub fn search_text(&self) -> String {
        let mut text = self.name.clone();
        if let Some(generic) = &self.generic_name {
            text.push(' ');
            text.push_str(generic);
        }
        for keyword in &self.keywords {
            text.push(' ');
            text.push_str(keyword);
        }
        text.to_lowercase()
    }
}

/// Locale suffixes to try, most specific first (`pt_BR` -> `pt`).
pub fn locale_candidates(locale: &str) -> Vec<String> {
    let base = locale.split(['.', '@']).next().unwrap_or(locale);
    let mut out = Vec::new();
    if !base.is_empty() {
        out.push(base.to_string());
        if let Some(lang) = base.split('_').next() {
            if lang != base {
                out.push(lang.to_string());
            }
        }
    }
    out
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(';') => out.push(';'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn split_key(key: &str) -> (&str, Option<&str>) {
    match key.find('[') {
        Some(start) if key.ends_with(']') => (&key[..start], Some(&key[start + 1..key.len() - 1])),
        _ => (key, None),
    }
}

/// Parse one `.desktop` file. Returns `None` for hidden entries and anything
/// that is not `Type=Application`.
pub fn parse_desktop(content: &str, id: &str, path: &Path) -> Option<DesktopEntry> {
    parse_desktop_with_locale(content, id, path, None)
}

pub fn parse_desktop_with_locale(
    content: &str,
    id: &str,
    path: &Path,
    locale: Option<&str>,
) -> Option<DesktopEntry> {
    let locales = locale.map(locale_candidates).unwrap_or_default();
    let mut group = String::new();
    let mut values: HashMap<String, String> = HashMap::new();
    let mut localized: HashMap<String, HashMap<String, String>> = HashMap::new();

    for raw in content.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            group = line[1..line.len() - 1].to_string();
            continue;
        }
        if group != "Desktop Entry" {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match split_key(key) {
            (base, Some(lang)) => {
                localized
                    .entry(base.to_string())
                    .or_default()
                    .insert(lang.to_string(), unescape(value));
            }
            (base, None) => {
                values.insert(base.to_string(), unescape(value));
            }
        }
    }

    if values.get("Type").map(String::as_str) != Some("Application") {
        return None;
    }
    if values.get("Hidden").map(String::as_str) == Some("true") {
        return None;
    }

    let pick = |key: &str| -> Option<String> {
        for lang in &locales {
            if let Some(v) = localized.get(key).and_then(|m| m.get(lang)) {
                return Some(v.clone());
            }
        }
        values.get(key).cloned()
    };

    let name = pick("Name")?;
    let exec = values.get("Exec").cloned().unwrap_or_default();
    if exec.trim().is_empty() {
        return None;
    }

    Some(DesktopEntry {
        id: id.to_string(),
        name,
        generic_name: pick("GenericName"),
        comment: pick("Comment"),
        exec,
        icon: values.get("Icon").cloned(),
        categories: values
            .get("Categories")
            .map(|c| split_list(c))
            .unwrap_or_default(),
        keywords: values
            .get("Keywords")
            .map(|k| split_list(k))
            .unwrap_or_default(),
        terminal: values.get("Terminal").map(String::as_str) == Some("true"),
        no_display: values.get("NoDisplay").map(String::as_str) == Some("true"),
        path: path.to_path_buf(),
    })
}

/// Locale from the environment, e.g. `id_ID.UTF-8`.
pub fn default_locale() -> Option<String> {
    std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LC_MESSAGES"))
        .or_else(|_| std::env::var("LANG"))
        .ok()
        .filter(|l| !l.is_empty() && l != "C" && l != "POSIX")
}

/// Read every applications directory. Earlier directories win on duplicate ids,
/// mirroring how the desktop reads them.
pub fn scan(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    scan_with_locale(dirs, default_locale().as_deref())
}

pub fn scan_with_locale(dirs: &[PathBuf], locale: Option<&str>) -> Vec<DesktopEntry> {
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut out = Vec::new();
    for dir in dirs {
        let walker = walkdir::WalkDir::new(dir)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok);
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for item in walker {
            if !item.file_type().is_file() {
                continue;
            }
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(relative) = path.strip_prefix(dir) else {
                continue;
            };
            let id = relative
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "-");
            found.push((id, path.to_path_buf()));
        }
        found.sort();
        for (id, path) in found {
            if seen.contains_key(&id) {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(entry) = parse_desktop_with_locale(&content, &id, &path, locale) else {
                continue;
            };
            seen.insert(id, ());
            if !entry.no_display {
                out.push(entry);
            }
        }
    }
    out.sort_by_key(|entry| entry.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    const NAUTILUS: &str = "\
[Desktop Entry]
Type=Application
Name=Files
Name[id]=Berkas
GenericName=File Manager
Comment=Browse the filesystem
Exec=nautilus --new-window %U
Icon=org.gnome.Nautilus
Terminal=false
Categories=GNOME;GTK;System;FileManager;
Keywords=folder;manager;
";

    #[test]
    fn parses_application_entry() {
        let entry = parse_desktop(NAUTILUS, "org.gnome.Nautilus.desktop", Path::new("/x")).unwrap();
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.generic_name.as_deref(), Some("File Manager"));
        assert_eq!(entry.exec, "nautilus --new-window %U");
        assert_eq!(entry.icon.as_deref(), Some("org.gnome.Nautilus"));
        assert_eq!(entry.categories.len(), 4);
        assert_eq!(entry.keywords, vec!["folder", "manager"]);
        assert!(!entry.terminal);
        assert!(!entry.no_display);
    }

    #[test]
    fn localized_name_wins_when_locale_matches() {
        let entry =
            parse_desktop_with_locale(NAUTILUS, "n.desktop", Path::new("/x"), Some("id_ID.UTF-8"))
                .unwrap();
        assert_eq!(entry.name, "Berkas");
    }

    #[test]
    fn unknown_locale_falls_back_to_plain_name() {
        let entry =
            parse_desktop_with_locale(NAUTILUS, "n.desktop", Path::new("/x"), Some("ja_JP"))
                .unwrap();
        assert_eq!(entry.name, "Files");
    }

    #[test]
    fn locale_candidates_try_region_then_language() {
        assert_eq!(locale_candidates("pt_BR.UTF-8"), vec!["pt_BR", "pt"]);
        assert_eq!(locale_candidates("id"), vec!["id"]);
    }

    #[test]
    fn hidden_and_non_application_entries_are_skipped() {
        let hidden = "[Desktop Entry]\nType=Application\nName=X\nExec=x\nHidden=true\n";
        assert!(parse_desktop(hidden, "x", Path::new("/x")).is_none());
        let link = "[Desktop Entry]\nType=Link\nName=X\nExec=x\n";
        assert!(parse_desktop(link, "x", Path::new("/x")).is_none());
        let no_exec = "[Desktop Entry]\nType=Application\nName=X\n";
        assert!(parse_desktop(no_exec, "x", Path::new("/x")).is_none());
    }

    #[test]
    fn desktop_actions_group_is_ignored() {
        let content = "\
[Desktop Entry]
Type=Application
Name=Editor
Exec=editor %F

[Desktop Action new]
Name=New Window
Exec=editor --new
";
        let entry = parse_desktop(content, "e", Path::new("/x")).unwrap();
        assert_eq!(entry.name, "Editor");
        assert_eq!(entry.exec, "editor %F");
    }

    #[test]
    fn escapes_are_decoded() {
        let content = "[Desktop Entry]\nType=Application\nName=A\\sB\\nC\nExec=x\n";
        let entry = parse_desktop(content, "e", Path::new("/x")).unwrap();
        assert_eq!(entry.name, "A B\nC");
    }

    #[test]
    fn no_display_is_kept_in_parse_but_filtered_by_scan() {
        let dir = TempDir::new("desktop-scan");
        dir.write(
            "applications/visible.desktop",
            "[Desktop Entry]\nType=Application\nName=Visible\nExec=visible\n",
        );
        dir.write(
            "applications/hidden.desktop",
            "[Desktop Entry]\nType=Application\nName=Hidden\nExec=h\nNoDisplay=true\n",
        );
        dir.write("applications/broken.desktop", "this is not a desktop file");
        let entries = scan_with_locale(&[dir.join("applications")], None);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Visible");
    }

    #[test]
    fn earlier_directory_wins_on_duplicate_id() {
        let system = TempDir::new("desktop-sys");
        let user = TempDir::new("desktop-user");
        system.write(
            "applications/app.desktop",
            "[Desktop Entry]\nType=Application\nName=System App\nExec=sys\n",
        );
        user.write(
            "applications/app.desktop",
            "[Desktop Entry]\nType=Application\nName=User App\nExec=user\n",
        );
        let entries = scan_with_locale(
            &[user.join("applications"), system.join("applications")],
            None,
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "User App");
    }

    #[test]
    fn nested_desktop_files_get_dashed_ids() {
        let dir = TempDir::new("desktop-nested");
        dir.write(
            "applications/kde/app.desktop",
            "[Desktop Entry]\nType=Application\nName=KDE App\nExec=kde\n",
        );
        let entries = scan_with_locale(&[dir.join("applications")], None);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "kde-app.desktop");
    }

    #[test]
    fn search_text_includes_generic_name_and_keywords() {
        let entry = parse_desktop(NAUTILUS, "n", Path::new("/x")).unwrap();
        let text = entry.search_text();
        assert!(text.contains("files"));
        assert!(text.contains("file manager"));
        assert!(text.contains("folder"));
    }
}
