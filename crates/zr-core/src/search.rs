//! Fuzzy ranking for the launcher, plus file and text search.
//!
//! The ranking is the same idea as WinRust's Alt+Space search: the shortest,
//! earliest match wins, word starts beat the middle of a word, and an acronym
//! match is enough to find `Visual Studio Code` with `vsc`.

use crate::desktop::DesktopEntry;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use walkdir::WalkDir;

/// Score one candidate. `None` means "no match".
pub fn score(query: &str, haystack: &str) -> Option<i32> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let haystack = haystack.to_lowercase();
    if haystack.is_empty() {
        return None;
    }

    if haystack == query {
        return Some(1200);
    }
    let mut best: Option<i32> = None;
    if let Some(pos) = haystack.find(&query) {
        let at_word_start = pos == 0
            || haystack[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_alphanumeric());
        let base = if pos == 0 {
            1000
        } else if at_word_start {
            800
        } else {
            600
        };
        best = Some(base - (pos as i32) - (haystack.len() as i32 / 4));
    }

    if let Some(score) = subsequence_score(&query, &haystack) {
        best = Some(best.map_or(score, |b| b.max(score)));
    }

    let acronym: String = haystack
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(|w| w.chars().next())
        .collect();
    if acronym.len() >= 2 && acronym.contains(&query) {
        let score = 700 - (acronym.len() as i32 - query.len() as i32) * 10;
        best = Some(best.map_or(score, |b| b.max(score)));
    }

    best
}

fn subsequence_score(query: &str, haystack: &str) -> Option<i32> {
    let hay: Vec<char> = haystack.chars().collect();
    let mut positions = Vec::with_capacity(query.len());
    let mut cursor = 0;
    for qc in query.chars() {
        let mut found = None;
        while cursor < hay.len() {
            if hay[cursor] == qc {
                found = Some(cursor);
                cursor += 1;
                break;
            }
            cursor += 1;
        }
        positions.push(found?);
    }
    let mut score = 300;
    for (i, pos) in positions.iter().enumerate() {
        if *pos == 0 || hay.get(pos - 1).is_some_and(|c| !c.is_alphanumeric()) {
            score += 40;
        }
        if i > 0 && *pos == positions[i - 1] + 1 {
            score += 25;
        }
    }
    Some(score - positions[0] as i32 - (hay.len() as i32 / 8))
}

/// Rank desktop entries for a query, best first.
pub fn rank_apps(entries: &[DesktopEntry], query: &str, limit: usize) -> Vec<(usize, i32)> {
    let mut hits: Vec<(usize, i32)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let by_name = score(query, &entry.name);
            let by_text = score(query, &entry.search_text());
            match (by_name, by_text) {
                (None, None) => None,
                (a, b) => Some((index, a.unwrap_or(0).max(b.unwrap_or(0)))),
            }
        })
        .collect();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hits.truncate(limit);
    hits
}

#[derive(Debug, Clone)]
pub struct FileHit {
    pub path: PathBuf,
    pub score: i32,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct FileSearchOptions {
    pub roots: Vec<PathBuf>,
    pub excludes: Vec<String>,
    pub max_results: usize,
    pub deadline: Option<Duration>,
    pub include_hidden: bool,
    pub max_depth: usize,
    /// `text:` queries look inside files instead of at their names.
    pub content: bool,
    pub max_file_size: u64,
}

impl Default for FileSearchOptions {
    fn default() -> Self {
        Self {
            roots: vec![crate::xdg::home()],
            excludes: vec![
                ".git".into(),
                "node_modules".into(),
                "target".into(),
                ".cache".into(),
            ],
            max_results: 100,
            deadline: Some(Duration::from_millis(1500)),
            include_hidden: false,
            max_depth: 24,
            content: false,
            max_file_size: 4 * 1024 * 1024,
        }
    }
}

/// Exclusion entries match a path component anywhere (`node_modules`) or a
/// path prefix (`/srv/builds`).
pub fn is_excluded(path: &Path, excludes: &[String]) -> bool {
    let text = path.to_string_lossy();
    excludes.iter().any(|rule| {
        let rule = rule.trim();
        if rule.is_empty() {
            return false;
        }
        if rule.starts_with('/') {
            text.starts_with(rule)
        } else {
            path.components()
                .any(|c| c.as_os_str().to_string_lossy() == rule)
        }
    })
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(1024).any(|b| *b == 0)
}

fn read_text(path: &Path, limit: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if looks_binary(&bytes) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).to_string())
}

/// Search file names (or contents with `content: true`).
pub fn search_files(query: &str, options: &FileSearchOptions, cancel: &AtomicBool) -> Vec<FileHit> {
    let started = Instant::now();
    let mut hits: Vec<FileHit> = Vec::new();
    if query.trim().is_empty() {
        return hits;
    }

    for root in &options.roots {
        if !root.exists() {
            continue;
        }
        let walker = WalkDir::new(root)
            .max_depth(options.max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                let path = entry.path();
                if is_excluded(path, &options.excludes) {
                    return false;
                }
                if !options.include_hidden && entry.depth() > 0 {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with('.') && entry.file_type().is_dir() {
                            return false;
                        }
                    }
                }
                true
            });

        for entry in walker.filter_map(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                return hits;
            }
            if let Some(deadline) = options.deadline {
                if started.elapsed() > deadline {
                    return sorted(hits, options.max_results);
                }
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let hit = if options.content {
                match read_text(path, options.max_file_size) {
                    Some(text) if text.to_lowercase().contains(&query.to_lowercase()) => {
                        Some(FileHit {
                            path: path.to_path_buf(),
                            score: 500,
                            size: entry.metadata().map(|m| m.len()).unwrap_or(0),
                        })
                    }
                    _ => None,
                }
            } else {
                score(query, &name).map(|score| FileHit {
                    path: path.to_path_buf(),
                    score,
                    size: entry.metadata().map(|m| m.len()).unwrap_or(0),
                })
            };
            if let Some(hit) = hit {
                hits.push(hit);
                if hits.len() >= options.max_results * 4 {
                    return sorted(hits, options.max_results);
                }
            }
        }
    }
    sorted(hits, options.max_results)
}

fn sorted(mut hits: Vec<FileHit>, limit: usize) -> Vec<FileHit> {
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.path.as_os_str().len().cmp(&b.path.as_os_str().len()))
    });
    hits.truncate(limit);
    hits
}

/// Split `text:foo` / `app:bar` prefixes.
pub fn split_prefix(query: &str) -> (Option<&'static str>, &str) {
    let lower = query.to_lowercase();
    if lower.starts_with("text:") {
        (Some("text"), query[5..].trim())
    } else if lower.starts_with("app:") {
        (Some("app"), query[4..].trim())
    } else {
        (None, query.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::parse_desktop;
    use crate::testutil::TempDir;

    fn apps() -> Vec<DesktopEntry> {
        [
            ("Files", "org.gnome.Nautilus.desktop", "nautilus"),
            ("Terminal", "org.gnome.Terminal.desktop", "gnome-terminal"),
            ("Visual Studio Code", "code.desktop", "code"),
            (
                "Text Editor",
                "org.gnome.TextEditor.desktop",
                "gnome-text-editor",
            ),
            (
                "Settings",
                "org.gnome.Settings.desktop",
                "gnome-control-center",
            ),
        ]
        .iter()
        .map(|(name, id, exec)| {
            let content = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n");
            parse_desktop(&content, id, Path::new("/x")).unwrap()
        })
        .collect()
    }

    #[test]
    fn exact_and_prefix_matches_rank_first() {
        let list = apps();
        let ranked = rank_apps(&list, "files", 3);
        assert_eq!(list[ranked[0].0].name, "Files");
    }

    #[test]
    fn acronym_matches_multiword_names() {
        let list = apps();
        let ranked = rank_apps(&list, "vsc", 5);
        assert_eq!(list[ranked[0].0].name, "Visual Studio Code");
    }

    #[test]
    fn subsequence_match_finds_typos_omitting_letters() {
        let list = apps();
        let ranked = rank_apps(&list, "trmnl", 5);
        assert_eq!(list[ranked[0].0].name, "Terminal");
    }

    #[test]
    fn nonsense_query_matches_nothing() {
        assert!(rank_apps(&apps(), "qqqqzzz", 5).is_empty());
        assert_eq!(score("zzz", "Terminal"), None);
    }

    #[test]
    fn empty_query_keeps_original_order() {
        let list = apps();
        let ranked = rank_apps(&list, "", 3);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].0, 0);
    }

    #[test]
    fn word_start_beats_mid_word() {
        let a = score("term", "Terminal").unwrap();
        let b = score("term", "Determinate").unwrap();
        assert!(a > b, "{a} should beat {b}");
    }

    #[test]
    fn exclusion_rules_match_components_and_prefixes() {
        let excludes = vec!["node_modules".to_string(), "/srv/builds".to_string()];
        assert!(is_excluded(
            Path::new("/home/z/a/node_modules/x.rs"),
            &excludes
        ));
        assert!(is_excluded(Path::new("/srv/builds/out.bin"), &excludes));
        assert!(!is_excluded(Path::new("/home/z/src/main.rs"), &excludes));
        assert!(!is_excluded(
            Path::new("/home/z/node_modules.rs"),
            &excludes
        ));
    }

    #[test]
    fn finds_files_by_name_and_respects_excludes() {
        let dir = TempDir::new("search-files");
        dir.write("src/main.rs", "fn main() {}");
        dir.write("src/lib.rs", "pub fn x() {}");
        dir.write("target/debug/main.rs", "junk");
        dir.mkdir("node_modules/pkg");
        dir.write("node_modules/pkg/main.rs", "junk");

        let options = FileSearchOptions {
            roots: vec![dir.path().to_path_buf()],
            excludes: vec!["target".into(), "node_modules".into()],
            deadline: None,
            ..Default::default()
        };
        let cancel = AtomicBool::new(false);
        let hits = search_files("main.rs", &options, &cancel);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("src/main.rs"));
    }

    #[test]
    fn content_search_reads_inside_files_and_skips_binaries() {
        let dir = TempDir::new("search-content");
        dir.write("notes.txt", "the quick brown fox");
        dir.write("other.txt", "nothing here");
        std::fs::write(dir.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();

        let options = FileSearchOptions {
            roots: vec![dir.path().to_path_buf()],
            content: true,
            deadline: None,
            ..Default::default()
        };
        let cancel = AtomicBool::new(false);
        let hits = search_files("quick brown", &options, &cancel);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].path.ends_with("notes.txt"));
    }

    #[test]
    fn cancellation_stops_the_walk() {
        let dir = TempDir::new("search-cancel");
        for i in 0..20 {
            dir.write(&format!("f{i}.txt"), "x");
        }
        let options = FileSearchOptions {
            roots: vec![dir.path().to_path_buf()],
            deadline: None,
            ..Default::default()
        };
        let cancel = AtomicBool::new(true);
        assert!(search_files("f", &options, &cancel).is_empty());
    }

    #[test]
    fn prefixes_are_split_off_the_query() {
        assert_eq!(split_prefix("text:hello"), (Some("text"), "hello"));
        assert_eq!(split_prefix("APP:Files"), (Some("app"), "Files"));
        assert_eq!(split_prefix("plain"), (None, "plain"));
    }
}
