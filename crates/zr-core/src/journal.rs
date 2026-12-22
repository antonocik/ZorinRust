//! The install journal.
//!
//! Every change ZorinRust makes outside its own directory is written down here
//! first, with the value that was there before, so uninstalling puts the system
//! back exactly as it was. This is the Linux counterpart of WinRust's
//! `%ProgramFiles%\WinRust\journal\<plugin>.txt`.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Step {
    /// A file this program wrote. `previous` is what it held before, if anything.
    File {
        path: PathBuf,
        previous: Option<Vec<u8>>,
    },
    /// A directory this program created (empty ones are removed on undo).
    Dir { path: PathBuf },
    /// A symlink this program created.
    Symlink { path: PathBuf },
    /// A file this program replaced, with the old copy kept in `backup`.
    /// `backup: None` means the file did not exist before.
    BackedUp {
        path: PathBuf,
        backup: Option<PathBuf>,
    },
    /// A gsettings key, stored as the `gsettings get` output.
    Setting {
        key: String,
        previous: Option<String>,
    },
    /// A systemd user unit this program enabled.
    Unit {
        name: String,
        was_enabled: Option<bool>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Journal {
    pub program: String,
    pub version: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOutcome {
    Restored(PathBuf),
    Removed(PathBuf),
    Setting {
        key: String,
        previous: Option<String>,
    },
    Unit {
        name: String,
        was_enabled: Option<bool>,
    },
    Failed {
        path: PathBuf,
        error: String,
    },
}

impl Journal {
    pub fn new(program: &str) -> Self {
        Self {
            program: program.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            steps: Vec::new(),
        }
    }

    pub fn path_in(dir: &Path, program: &str) -> PathBuf {
        dir.join("journal").join(format!("{program}.json"))
    }

    /// Write a file, remembering what it held before.
    pub fn write_file(&mut self, path: &Path, contents: &[u8]) -> io::Result<()> {
        let previous = std::fs::read(path).ok();
        if let Some(parent) = path.parent() {
            self.create_dir_all(parent)?;
        }
        std::fs::write(path, contents)?;
        self.steps.push(Step::File {
            path: path.to_path_buf(),
            previous,
        });
        Ok(())
    }

    /// `create_dir_all`, recording only the directories it actually created.
    pub fn create_dir_all(&mut self, path: &Path) -> io::Result<()> {
        let mut missing = Vec::new();
        let mut current = Some(path);
        while let Some(dir) = current {
            if dir.exists() {
                break;
            }
            missing.push(dir.to_path_buf());
            current = dir.parent();
        }
        std::fs::create_dir_all(path)?;
        for dir in missing.into_iter().rev() {
            self.steps.push(Step::Dir { path: dir });
        }
        Ok(())
    }

    pub fn create_symlink(&mut self, link: &Path, target: &Path) -> io::Result<()> {
        if let Some(parent) = link.parent() {
            self.create_dir_all(parent)?;
        }
        let _ = std::fs::remove_file(link);
        std::os::unix::fs::symlink(target, link)?;
        self.steps.push(Step::Symlink {
            path: link.to_path_buf(),
        });
        Ok(())
    }

    /// Replace a file, keeping the previous copy in `backup_dir` so the journal
    /// stays small even for binaries.
    pub fn replace_file(
        &mut self,
        path: &Path,
        contents: &[u8],
        backup_dir: &Path,
    ) -> io::Result<()> {
        let backup = if path.exists() {
            std::fs::create_dir_all(backup_dir)?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".to_string());
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let backup = backup_dir.join(format!("{name}.{stamp}.bak"));
            std::fs::copy(path, &backup)?;
            Some(backup)
        } else {
            None
        };
        if let Some(parent) = path.parent() {
            self.create_dir_all(parent)?;
        }
        std::fs::write(path, contents)?;
        self.steps.push(Step::BackedUp {
            path: path.to_path_buf(),
            backup,
        });
        Ok(())
    }

    pub fn remember_setting(&mut self, key: &str, previous: Option<String>) {
        self.steps.push(Step::Setting {
            key: key.to_string(),
            previous,
        });
    }

    pub fn remember_unit(&mut self, name: &str, was_enabled: Option<bool>) {
        self.steps.push(Step::Unit {
            name: name.to_string(),
            was_enabled,
        });
    }

    pub fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        let path = Self::path_in(dir, &self.program);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &path)?;
        Ok(path)
    }

    pub fn load(dir: &Path, program: &str) -> Option<Self> {
        let path = Self::path_in(dir, program);
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn remove_file(dir: &Path, program: &str) -> io::Result<()> {
        let path = Self::path_in(dir, program);
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Reverse every step. Settings and units are handed back to the caller,
    /// which knows how to talk to `gsettings` and `systemctl --user`.
    pub fn undo(&self) -> Vec<UndoOutcome> {
        let mut outcomes = Vec::new();
        for step in self.steps.iter().rev() {
            match step {
                Step::File { path, previous } => match previous {
                    Some(bytes) => match std::fs::write(path, bytes) {
                        Ok(()) => outcomes.push(UndoOutcome::Restored(path.clone())),
                        Err(e) => outcomes.push(UndoOutcome::Failed {
                            path: path.clone(),
                            error: e.to_string(),
                        }),
                    },
                    None => match std::fs::remove_file(path) {
                        Ok(()) => outcomes.push(UndoOutcome::Removed(path.clone())),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {
                            outcomes.push(UndoOutcome::Removed(path.clone()))
                        }
                        Err(e) => outcomes.push(UndoOutcome::Failed {
                            path: path.clone(),
                            error: e.to_string(),
                        }),
                    },
                },
                Step::Dir { path } => match std::fs::remove_dir(path) {
                    Ok(()) => outcomes.push(UndoOutcome::Removed(path.clone())),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        outcomes.push(UndoOutcome::Removed(path.clone()))
                    }
                    // Not empty: something the user put there. Leave it alone.
                    Err(_) => {}
                },
                Step::BackedUp { path, backup } => match backup {
                    Some(backup) => match std::fs::copy(backup, path) {
                        Ok(_) => outcomes.push(UndoOutcome::Restored(path.clone())),
                        Err(e) => outcomes.push(UndoOutcome::Failed {
                            path: path.clone(),
                            error: e.to_string(),
                        }),
                    },
                    None => match std::fs::remove_file(path) {
                        Ok(()) => outcomes.push(UndoOutcome::Removed(path.clone())),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {
                            outcomes.push(UndoOutcome::Removed(path.clone()))
                        }
                        Err(e) => outcomes.push(UndoOutcome::Failed {
                            path: path.clone(),
                            error: e.to_string(),
                        }),
                    },
                },
                Step::Symlink { path } => match std::fs::remove_file(path) {
                    Ok(()) => outcomes.push(UndoOutcome::Removed(path.clone())),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        outcomes.push(UndoOutcome::Removed(path.clone()))
                    }
                    Err(e) => outcomes.push(UndoOutcome::Failed {
                        path: path.clone(),
                        error: e.to_string(),
                    }),
                },
                Step::Setting { key, previous } => outcomes.push(UndoOutcome::Setting {
                    key: key.clone(),
                    previous: previous.clone(),
                }),
                Step::Unit { name, was_enabled } => outcomes.push(UndoOutcome::Unit {
                    name: name.clone(),
                    was_enabled: *was_enabled,
                }),
            }
        }
        outcomes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn written_files_are_removed_and_replaced_files_are_restored() {
        let dir = TempDir::new("journal-files");

        let fresh = dir.join("bin/zr-panel");
        let existing = dir.join("config/existing.conf");
        std::fs::create_dir_all(existing.parent().unwrap()).unwrap();
        std::fs::write(&existing, b"original").unwrap();

        let mut journal = Journal::new("test");
        journal.write_file(&fresh, b"binary").unwrap();
        journal.write_file(&existing, b"replaced").unwrap();

        assert_eq!(std::fs::read(&existing).unwrap(), b"replaced");
        let outcomes = journal.undo();
        assert!(!fresh.exists());
        assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        assert!(outcomes.contains(&UndoOutcome::Removed(fresh)));
        assert!(outcomes.contains(&UndoOutcome::Restored(existing)));
    }

    #[test]
    fn created_directories_are_removed_but_only_when_empty() {
        let dir = TempDir::new("journal-dirs");
        let nested = dir.join("a/b/c");
        let mut journal = Journal::new("test");
        journal.create_dir_all(&nested).unwrap();
        assert!(nested.exists());
        journal.undo();
        assert!(!dir.join("a").exists());

        let mut journal = Journal::new("test");
        journal.create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("user-file"), b"keep").unwrap();
        journal.undo();
        assert!(nested.exists(), "non-empty directory must survive");
    }

    #[test]
    fn symlinks_are_removed() {
        let dir = TempDir::new("journal-link");
        let target = dir.write("target.txt", "x");
        let link = dir.join("bin/tool");
        let mut journal = Journal::new("test");
        journal.create_symlink(&link, &target).unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        journal.undo();
        assert!(link.symlink_metadata().is_err());
    }

    #[test]
    fn settings_and_units_are_handed_back_in_reverse_order() {
        let mut journal = Journal::new("test");
        journal.remember_setting("org.gnome.shell.keybindings.custom", None);
        journal.remember_setting(
            "org.gnome.desktop.interface.color-scheme",
            Some("'default'".into()),
        );
        journal.remember_unit("zr-panel.service", Some(false));

        let outcomes = journal.undo();
        assert_eq!(outcomes.len(), 3);
        assert_eq!(
            outcomes[0],
            UndoOutcome::Unit {
                name: "zr-panel.service".into(),
                was_enabled: Some(false)
            }
        );
        assert!(matches!(outcomes[1], UndoOutcome::Setting { .. }));
    }

    #[test]
    fn journal_round_trips_through_disk() {
        let dir = TempDir::new("journal-save");
        let mut journal = Journal::new("zr-panel");
        journal.remember_setting("a", Some("b".into()));
        let path = journal.save(dir.path()).unwrap();
        assert!(path.exists());
        let loaded = Journal::load(dir.path(), "zr-panel").unwrap();
        assert_eq!(loaded.program, "zr-panel");
        assert_eq!(loaded.steps, journal.steps);
        Journal::remove_file(dir.path(), "zr-panel").unwrap();
        assert!(Journal::load(dir.path(), "zr-panel").is_none());
    }

    #[test]
    fn replaced_binaries_are_restored_from_the_backup_copy() {
        let dir = TempDir::new("journal-backup");
        let binary = dir.write("bin/zr-panel", "old binary");
        let backups = dir.join("backup");
        let mut journal = Journal::new("test");
        journal
            .replace_file(&binary, b"new binary", &backups)
            .unwrap();
        assert_eq!(std::fs::read(&binary).unwrap(), b"new binary");
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);

        journal.undo();
        assert_eq!(std::fs::read(&binary).unwrap(), b"old binary");
    }

    #[test]
    fn new_files_written_with_replace_file_are_removed() {
        let dir = TempDir::new("journal-backup-new");
        let binary = dir.join("bin/zr-launcher");
        let backups = dir.join("backup");
        let mut journal = Journal::new("test");
        journal.replace_file(&binary, b"binary", &backups).unwrap();
        assert!(!backups.exists(), "nothing to back up for a new file");
        journal.undo();
        assert!(!binary.exists());
    }

    #[test]
    fn undo_of_a_missing_file_is_not_an_error() {
        let dir = TempDir::new("journal-missing");
        let mut journal = Journal::new("test");
        journal.write_file(&dir.join("gone.txt"), b"x").unwrap();
        std::fs::remove_file(dir.join("gone.txt")).unwrap();
        let outcomes = journal.undo();
        assert!(matches!(outcomes[0], UndoOutcome::Removed(_)));
    }
}
