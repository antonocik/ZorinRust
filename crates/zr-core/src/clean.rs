//! The disk cleaner: a list of known junk locations, measured first, deleted
//! only inside allow-listed roots.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// Rebuilt automatically, safe to delete.
    Safe,
    /// Loses history or state the user may miss (trash, logs).
    Caution,
    /// Needs root; shown but disabled for a normal user.
    NeedsRoot,
}

impl Risk {
    pub fn label(&self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::Caution => "caution",
            Risk::NeedsRoot => "needs root",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    /// Everything inside the directory.
    Contents,
    /// Only files older than this many days.
    OlderThan(u64),
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub path: PathBuf,
    pub kind: RuleKind,
    pub risk: Risk,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub rule: String,
    pub title: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub entries: u64,
    pub risk: Risk,
    pub kind: RuleKind,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub rule: String,
    pub path: PathBuf,
    pub removed_bytes: u64,
    pub removed_entries: u64,
    pub error: Option<String>,
}

/// Junk inside the user's home, the equivalent of WinRust's per-user clean-up.
pub fn home_rules(home: &Path) -> Vec<Rule> {
    vec![
        Rule {
            id: "cache",
            title: "Application cache",
            description: "~/.cache — thumbnails, web caches, build leftovers",
            path: home.join(".cache"),
            kind: RuleKind::Contents,
            risk: Risk::Safe,
        },
        Rule {
            id: "thumbnails",
            title: "Thumbnails",
            description: "Cached previews, rebuilt on demand",
            path: home.join(".cache/thumbnails"),
            kind: RuleKind::Contents,
            risk: Risk::Safe,
        },
        Rule {
            id: "trash",
            title: "Trash",
            description: "Files you deleted but never emptied",
            path: home.join(".local/share/Trash"),
            kind: RuleKind::Contents,
            risk: Risk::Caution,
        },
        Rule {
            id: "journal",
            title: "Recent files list",
            description: "~/.local/share/recently-used.xbel",
            path: home.join(".local/share/recently-used.xbel"),
            kind: RuleKind::Contents,
            risk: Risk::Caution,
        },
        Rule {
            id: "logs",
            title: "Old logs",
            description: "~/.local/state/logs older than 30 days",
            path: home.join(".local/state"),
            kind: RuleKind::OlderThan(30),
            risk: Risk::Caution,
        },
    ]
}

/// System junk. Measured always; deleting needs root.
pub fn system_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "apt",
            title: "APT package cache",
            description: "/var/cache/apt/archives — downloaded .deb files",
            path: PathBuf::from("/var/cache/apt/archives"),
            kind: RuleKind::Contents,
            risk: Risk::NeedsRoot,
        },
        Rule {
            id: "systemd-journal",
            title: "systemd journal",
            description: "/var/log/journal — old boot logs",
            path: PathBuf::from("/var/log/journal"),
            kind: RuleKind::OlderThan(14),
            risk: Risk::NeedsRoot,
        },
        Rule {
            id: "crash",
            title: "Crash reports",
            description: "/var/crash",
            path: PathBuf::from("/var/crash"),
            kind: RuleKind::Contents,
            risk: Risk::NeedsRoot,
        },
    ]
}

fn is_old_enough(meta: &std::fs::Metadata, days: u64) -> bool {
    if days == 0 {
        return true;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age > Duration::from_secs(days * 86_400))
        .unwrap_or(false)
}

fn measure_path(path: &Path, kind: RuleKind) -> (u64, u64) {
    if !path.exists() {
        return (0, 0);
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.is_file() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0;
    let mut entries = 0;
    let walker = walkdir::WalkDir::new(path)
        .follow_links(false)
        .max_depth(64)
        .into_iter()
        .filter_map(Result::ok);
    for entry in walker {
        if entry.depth() == 0 {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if let RuleKind::OlderThan(days) = kind {
            if !is_old_enough(&meta, days) {
                continue;
            }
        }
        if meta.is_file() {
            bytes += meta.len();
            entries += 1;
        }
    }
    (bytes, entries)
}

pub fn measure(rule: &Rule) -> Item {
    let (bytes, entries) = measure_path(&rule.path, rule.kind);
    Item {
        rule: rule.id.to_string(),
        title: rule.title.to_string(),
        path: rule.path.clone(),
        bytes,
        entries,
        risk: rule.risk,
        kind: rule.kind,
    }
}

pub fn plan(rules: &[Rule]) -> Vec<Item> {
    rules.iter().map(measure).collect()
}

/// Paths that may be deleted: inside the user's home, or one of the system
/// cache roots. `/`, `/home`, `$HOME` itself and anything outside never qualify.
pub fn is_deletable(path: &Path, home: &Path, allow_root: bool) -> bool {
    if path == Path::new("/") || path == home || path.parent().is_none() {
        return false;
    }
    if path.starts_with(home.join(".cache"))
        || path.starts_with(home.join(".local/share/Trash"))
        || path.starts_with(home.join(".local/state"))
        || path == home.join(".local/share/recently-used.xbel")
    {
        return true;
    }
    if allow_root {
        return path.starts_with("/var/cache")
            || path.starts_with("/var/log")
            || path.starts_with("/var/crash")
            || path.starts_with("/tmp");
    }
    false
}

fn delete_contents(path: &Path, kind: RuleKind) -> (u64, u64, Option<String>) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, 0, None);
    };
    if meta.is_file() {
        let size = meta.len();
        return match std::fs::remove_file(path) {
            Ok(()) => (size, 1, None),
            Err(e) => (0, 0, Some(e.to_string())),
        };
    }
    if !meta.is_dir() {
        return (0, 0, None);
    }
    let mut bytes = 0;
    let mut entries = 0;
    let mut error = None;
    let Ok(read) = std::fs::read_dir(path) else {
        return (0, 0, Some("cannot read directory".to_string()));
    };
    for entry in read.filter_map(Result::ok) {
        let child = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&child) else {
            continue;
        };
        if let RuleKind::OlderThan(days) = kind {
            if !is_old_enough(&meta, days) {
                continue;
            }
        }
        let (size, count) = measure_path(&child, kind);
        let result = if meta.is_dir() {
            std::fs::remove_dir_all(&child)
        } else {
            std::fs::remove_file(&child)
        };
        match result {
            Ok(()) => {
                bytes += size;
                entries += count.max(1);
            }
            Err(e) => error = Some(e.to_string()),
        }
    }
    (bytes, entries, error)
}

pub fn apply(items: &[Item], home: &Path, allow_root: bool, dry_run: bool) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for item in items {
        if item.bytes == 0 {
            continue;
        }
        if !is_deletable(&item.path, home, allow_root) {
            outcomes.push(Outcome {
                rule: item.rule.clone(),
                path: item.path.clone(),
                removed_bytes: 0,
                removed_entries: 0,
                error: Some("refused: path is not in an allowed location".to_string()),
            });
            continue;
        }
        if dry_run {
            outcomes.push(Outcome {
                rule: item.rule.clone(),
                path: item.path.clone(),
                removed_bytes: item.bytes,
                removed_entries: item.entries,
                error: None,
            });
            continue;
        }
        let (bytes, entries, error) = delete_contents(&item.path, item.kind);
        outcomes.push(Outcome {
            rule: item.rule.clone(),
            path: item.path.clone(),
            removed_bytes: bytes,
            removed_entries: entries,
            error,
        });
    }
    outcomes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn measures_cache_directory() {
        let dir = TempDir::new("clean-measure");
        dir.write(".cache/app/blob.bin", &"a".repeat(2048));
        dir.write(".cache/other.txt", "hello");
        let rules = home_rules(dir.path());
        let item = measure(&rules[0]);
        assert_eq!(item.bytes, 2053);
        assert_eq!(item.entries, 2);
        assert_eq!(item.risk, Risk::Safe);
    }

    #[test]
    fn missing_paths_measure_zero() {
        let dir = TempDir::new("clean-missing");
        let rules = home_rules(dir.path());
        let items = plan(&rules);
        assert!(items.iter().all(|i| i.bytes == 0));
    }

    #[test]
    fn old_files_only_are_counted_for_age_rules() {
        let dir = TempDir::new("clean-age");
        let old = dir.write(".local/state/app.log", &"o".repeat(100));
        let new = dir.write(".local/state/app2.log", &"n".repeat(100));
        let stale = SystemTime::now() - Duration::from_secs(40 * 86_400);
        let file = std::fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(stale).unwrap();
        drop(file);

        let rule = Rule {
            id: "logs",
            title: "Old logs",
            description: "",
            path: dir.join(".local/state"),
            kind: RuleKind::OlderThan(30),
            risk: Risk::Caution,
        };
        let item = measure(&rule);
        assert_eq!(item.bytes, 100, "only the 40-day-old file counts");
        assert!(new.exists());
    }

    #[test]
    fn deletable_paths_are_inside_allowed_roots_only() {
        let home = Path::new("/home/zorin");
        assert!(is_deletable(&home.join(".cache/app"), home, false));
        assert!(is_deletable(
            &home.join(".local/share/Trash/files"),
            home,
            false
        ));
        assert!(!is_deletable(home, home, false));
        assert!(!is_deletable(Path::new("/"), home, true));
        assert!(!is_deletable(Path::new("/home"), home, true));
        assert!(!is_deletable(Path::new("/etc/passwd"), home, true));
        assert!(!is_deletable(
            Path::new("/var/cache/apt/archives"),
            home,
            false
        ));
        assert!(is_deletable(
            Path::new("/var/cache/apt/archives"),
            home,
            true
        ));
    }

    #[test]
    fn dry_run_reports_without_deleting() {
        let dir = TempDir::new("clean-dry");
        let file = dir.write(".cache/app/blob.bin", &"a".repeat(1024));
        let rules = home_rules(dir.path());
        let items = plan(&rules);
        let outcomes = apply(&items, dir.path(), false, true);
        assert!(file.exists());
        assert_eq!(outcomes[0].removed_bytes, 1024);
        assert!(outcomes[0].error.is_none());
    }

    #[test]
    fn apply_removes_cache_contents_but_keeps_the_directory() {
        let dir = TempDir::new("clean-apply");
        dir.write(".cache/app/blob.bin", &"a".repeat(1024));
        dir.write(".cache/app/nested/deep.bin", &"b".repeat(512));
        let rules = home_rules(dir.path());
        let items: Vec<Item> = plan(&rules)
            .into_iter()
            .filter(|i| i.rule == "cache")
            .collect();
        let outcomes = apply(&items, dir.path(), false, false);
        assert_eq!(outcomes[0].removed_bytes, 1536);
        assert!(outcomes[0].error.is_none());
        assert!(dir.join(".cache").exists());
        assert_eq!(std::fs::read_dir(dir.join(".cache")).unwrap().count(), 0);
    }

    #[test]
    fn paths_outside_allowed_roots_are_refused() {
        let dir = TempDir::new("clean-refuse");
        let victim = dir.write("precious.txt", "keep me");
        let item = Item {
            rule: "fake".into(),
            title: "fake".into(),
            path: victim.clone(),
            bytes: 7,
            entries: 1,
            risk: Risk::Safe,
            kind: RuleKind::Contents,
        };
        let outcomes = apply(&[item], dir.path(), false, false);
        assert!(victim.exists());
        assert!(outcomes[0].error.as_deref().unwrap().contains("refused"));
    }

    #[test]
    fn system_rules_are_marked_needs_root() {
        assert!(system_rules().iter().all(|r| r.risk == Risk::NeedsRoot));
    }
}
