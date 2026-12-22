//! Disk usage scanning: a tree of sizes plus the data for the treemap.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub max_depth: usize,
    pub cross_device: bool,
    pub max_entries: usize,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            max_depth: 12,
            cross_device: false,
            max_entries: 200_000,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
    pub children: Vec<Node>,
}

impl Node {
    pub fn files(&self) -> u64 {
        self.children.iter().map(|c| c.files()).sum::<u64>() + if self.is_dir { 0 } else { 1 }
    }

    /// Children sorted biggest first.
    pub fn sorted_children(&self) -> Vec<&Node> {
        let mut children: Vec<&Node> = self.children.iter().collect();
        children.sort_by_key(|node| std::cmp::Reverse(node.size));
        children
    }
}

fn dir_size(path: &Path, device: u64, options: &ScanOptions, budget: &mut usize) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.filter_map(Result::ok) {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let Ok(meta) = entry.metadata() else { continue };
        if options.cross_device {
            use std::os::unix::fs::MetadataExt;
            if meta.dev() != device {
                continue;
            }
        }
        if meta.is_dir() {
            total += dir_size(&entry.path(), device, options, budget);
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    total
}

fn walk(path: &Path, depth: usize, options: &ScanOptions, device: u64, budget: &mut usize) -> Node {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let Ok(entries) = std::fs::read_dir(path) else {
        return Node {
            name,
            path: path.to_path_buf(),
            size: 0,
            is_dir: true,
            children: Vec::new(),
        };
    };

    let mut children = Vec::new();
    let mut size = 0;
    for entry in entries.filter_map(Result::ok) {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let child_path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !options.cross_device {
            use std::os::unix::fs::MetadataExt;
            if meta.dev() != device {
                continue;
            }
        }
        if meta.is_dir() {
            let child = if depth + 1 >= options.max_depth {
                Node {
                    name: child_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    path: child_path.clone(),
                    size: dir_size(&child_path, device, options, budget),
                    is_dir: true,
                    children: Vec::new(),
                }
            } else {
                walk(&child_path, depth + 1, options, device, budget)
            };
            size += child.size;
            children.push(child);
        } else if meta.is_file() {
            size += meta.len();
            children.push(Node {
                name: child_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                path: child_path,
                size: meta.len(),
                is_dir: false,
                children: Vec::new(),
            });
        }
    }
    children.sort_by_key(|node| std::cmp::Reverse(node.size));
    Node {
        name,
        path: path.to_path_buf(),
        size,
        is_dir: true,
        children,
    }
}

pub fn scan(root: &Path, options: &ScanOptions) -> Node {
    use std::os::unix::fs::MetadataExt;
    let device = std::fs::metadata(root).map(|m| m.dev()).unwrap_or(0);
    let mut budget = options.max_entries;
    walk(root, 0, options, device, &mut budget)
}

/// Directories worth showing on the "biggest" list, ignoring noise.
pub fn top_entries(node: &Node, limit: usize) -> Vec<&Node> {
    let mut all: Vec<&Node> = Vec::new();
    fn collect<'a>(node: &'a Node, out: &mut Vec<&'a Node>, depth: usize) {
        if depth > 6 {
            return;
        }
        for child in &node.children {
            if child.size == 0 {
                continue;
            }
            out.push(child);
            if child.is_dir {
                collect(child, out, depth + 1);
            }
        }
    }
    collect(node, &mut all, 0);
    all.sort_by_key(|node| std::cmp::Reverse(node.size));
    all.truncate(limit);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn fixture() -> TempDir {
        let dir = TempDir::new("du");
        dir.write("a.bin", &"x".repeat(1000));
        dir.write("sub/b.bin", &"y".repeat(2000));
        dir.write("sub/deep/c.bin", &"z".repeat(3000));
        dir
    }

    #[test]
    fn sizes_add_up_from_the_leaves() {
        let dir = fixture();
        let node = scan(dir.path(), &ScanOptions::default());
        assert_eq!(node.size, 6000);
        assert_eq!(node.files(), 3);
        assert!(node
            .children
            .iter()
            .any(|c| c.name == "sub" && c.size == 5000));
    }

    #[test]
    fn children_are_sorted_biggest_first() {
        let dir = fixture();
        let node = scan(dir.path(), &ScanOptions::default());
        let sizes: Vec<u64> = node.sorted_children().iter().map(|c| c.size).collect();
        assert_eq!(sizes, vec![5000, 1000]);
    }

    #[test]
    fn depth_limit_still_counts_bytes_below_it() {
        let dir = fixture();
        let options = ScanOptions {
            max_depth: 1,
            ..Default::default()
        };
        let node = scan(dir.path(), &options);
        assert_eq!(node.size, 6000);
        let sub = node.children.iter().find(|c| c.name == "sub").unwrap();
        assert_eq!(sub.size, 5000);
        assert!(sub.children.is_empty());
    }

    #[test]
    fn symlinks_are_not_followed() {
        let dir = TempDir::new("du-link");
        dir.write("real/data.bin", &"a".repeat(500));
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        let node = scan(dir.path(), &ScanOptions::default());
        assert_eq!(
            node.size, 500,
            "symlinked directory must not be counted twice"
        );
    }

    #[test]
    fn top_entries_returns_the_largest_files_and_folders() {
        let dir = fixture();
        let node = scan(dir.path(), &ScanOptions::default());
        let top = top_entries(&node, 3);
        assert_eq!(top[0].name, "sub");
        assert_eq!(top.len(), 3);
        assert!(top.iter().all(|n| n.size > 0));
    }

    #[test]
    fn missing_directory_yields_an_empty_node() {
        let node = scan(Path::new("/nonexistent/zr-du"), &ScanOptions::default());
        assert_eq!(node.size, 0);
        assert!(node.children.is_empty());
    }
}
