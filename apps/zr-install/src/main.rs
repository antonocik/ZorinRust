//! `zr-install` — the installer.
//!
//! Installs the ZorinRust programs into `~/.local`, writes their `.desktop`
//! entries, starts the bar as a systemd user service and binds the search
//! window to Super+Space. Every change is journalled first, so `uninstall`
//! puts the machine back exactly as it was — the same contract as WinRust's
//! `plugin-launcher`.

use std::path::{Path, PathBuf};
use std::process::Command;
use zr_core::journal::{Journal, UndoOutcome};
use zr_core::xdg;

const KEYBINDING_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/zorinrust-launcher/";
const MEDIA_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";

pub struct DesktopFile {
    pub file: &'static str,
    pub name: &'static str,
    pub comment: &'static str,
    pub exec: &'static str,
    pub icon: &'static str,
    pub categories: &'static str,
}

pub struct Component {
    pub id: &'static str,
    pub title: &'static str,
    pub binaries: &'static [&'static str],
    pub desktop: Option<DesktopFile>,
    pub unit: Option<&'static str>,
    pub keybinding: bool,
}

pub const COMPONENTS: &[Component] = &[
    Component {
        id: "panel",
        title: "Bar (taskbar replacement)",
        binaries: &["zr-panel"],
        desktop: None,
        unit: Some("zr-panel.service"),
        keybinding: false,
    },
    Component {
        id: "launcher",
        title: "Search (Super+Space)",
        binaries: &["zr-launcher"],
        desktop: Some(DesktopFile {
            file: "zr-launcher.desktop",
            name: "ZorinRust Search",
            comment: "Search applications and files",
            exec: "zr-launcher",
            icon: "system-search-symbolic",
            categories: "Utility;",
        }),
        unit: None,
        keybinding: true,
    },
    Component {
        id: "explorer",
        title: "Files (file manager)",
        binaries: &["zr-explorer"],
        desktop: Some(DesktopFile {
            file: "zr-explorer.desktop",
            name: "ZorinRust Files",
            comment: "Browse files and folders",
            exec: "zr-explorer %U",
            icon: "system-file-manager",
            categories: "System;FileManager;",
        }),
        unit: None,
        keybinding: false,
    },
    Component {
        id: "taskmgr",
        title: "Task Manager",
        binaries: &["zr-taskmgr"],
        desktop: Some(DesktopFile {
            file: "zr-taskmgr.desktop",
            name: "ZorinRust Task Manager",
            comment: "Processes, CPU and memory",
            exec: "zr-taskmgr",
            icon: "utilities-system-monitor",
            categories: "System;Monitor;",
        }),
        unit: None,
        keybinding: false,
    },
    Component {
        id: "du",
        title: "Disk usage map",
        binaries: &["zr-du"],
        desktop: Some(DesktopFile {
            file: "zr-du.desktop",
            name: "ZorinRust Disk Usage",
            comment: "See what takes space",
            exec: "zr-du",
            icon: "drive-harddisk",
            categories: "System;Filesystem;",
        }),
        unit: None,
        keybinding: false,
    },
    Component {
        id: "clean",
        title: "Disk cleaner",
        binaries: &["zr-clean"],
        desktop: Some(DesktopFile {
            file: "zr-clean.desktop",
            name: "ZorinRust Disk Cleaner",
            comment: "Remove caches, trash and old logs",
            exec: "zr-clean",
            icon: "user-trash",
            categories: "System;Settings;",
        }),
        unit: None,
        keybinding: false,
    },
];

pub fn desktop_content(desktop: &DesktopFile) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment={comment}\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories={categories}\n\
         StartupNotify=true\n\
         X-ZorinRust=true\n",
        name = desktop.name,
        comment = desktop.comment,
        exec = desktop.exec,
        icon = desktop.icon,
        categories = desktop.categories,
    )
}

pub fn unit_content(exec: &Path, description: &str) -> String {
    format!(
        "[Unit]\n\
         Description={description}\n\
         PartOf=graphical-session.target\n\
         After=graphical-session.target\n\n\
         [Service]\n\
         Type=simple\n\
         ExecStart={exec}\n\
         Restart=on-failure\n\
         RestartSec=2\n\n\
         [Install]\n\
         WantedBy=graphical-session.target\n",
        description = description,
        exec = exec.display(),
    )
}

/// Parse the `@as ['/a/', '/b/']` form `gsettings get` prints.
pub fn parse_string_list(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\'' {
            continue;
        }
        let mut item = String::new();
        while let Some(inner) = chars.next() {
            match inner {
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        item.push(escaped);
                    }
                }
                '\'' => break,
                other => item.push(other),
            }
        }
        out.push(item);
    }
    out
}

pub fn format_string_list(items: &[String]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\'', "\\'")))
        .collect();
    format!("[{}]", quoted.join(", "))
}

#[derive(Debug, Clone)]
pub struct Options {
    pub prefix: PathBuf,
    pub from: PathBuf,
    pub data_dir: PathBuf,
    pub only: Option<Vec<String>>,
    pub dry_run: bool,
    pub hooks: bool,
}

impl Default for Options {
    fn default() -> Self {
        let prefix = xdg::data_home()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| xdg::home().join(".local"));
        let from = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            prefix,
            from,
            data_dir: xdg::data_dir(),
            only: None,
            dry_run: false,
            hooks: true,
        }
    }
}

fn selected<'a>(options: &Options) -> Vec<&'a Component> {
    COMPONENTS
        .iter()
        .filter(|component| match &options.only {
            Some(ids) => ids.iter().any(|id| id == component.id),
            None => true,
        })
        .collect()
}

fn run(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn gsettings_get(schema: &str, key: &str) -> Option<String> {
    run("gsettings", &["get", schema, key])
}

fn gsettings_set(schema: &str, key: &str, value: &str) {
    let _ = run("gsettings", &["set", schema, key, value]);
}

fn gsettings_reset(schema: &str, key: &str) {
    let _ = run("gsettings", &["reset", schema, key]);
}

fn unit_enabled(unit: &str) -> Option<bool> {
    let output = run("systemctl", &["--user", "is-enabled", unit])?;
    Some(output.starts_with("enabled"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    let options = match parse_options(&args[1..]) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("zr-install: {error}");
            std::process::exit(2);
        }
    };

    let result = match command {
        "install" => install(&options),
        "uninstall" | "remove" => uninstall(&options),
        "status" => status(&options),
        "list" => {
            list();
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("zorinrust {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            usage();
            Ok(())
        }
    };

    if let Err(error) = result {
        eprintln!("zr-install: {error}");
        std::process::exit(1);
    }
}

fn usage() {
    println!(
        "ZorinRust installer {version}

Usage:
  zr-install install   [options]   install the selected components
  zr-install uninstall [options]   undo everything the journal recorded
  zr-install status                show what is installed
  zr-install list                  list the components
  zr-install version

Options:
  --prefix DIR      where binaries and .desktop files go (default: ~/.local)
  --from DIR        where the built binaries are (default: next to this program)
  --data-dir DIR    where the journal lives (default: ~/.local/share/zorinrust)
  --only a,b        install only these components
  --dry-run         print what would happen, change nothing
  --no-hooks        do not call systemctl or gsettings
",
        version = env!("CARGO_PKG_VERSION")
    );
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let mut value = || -> Result<String, String> {
            index += 1;
            args.get(index)
                .cloned()
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        match arg {
            "--prefix" => options.prefix = PathBuf::from(value()?),
            "--from" => options.from = PathBuf::from(value()?),
            "--data-dir" => options.data_dir = PathBuf::from(value()?),
            "--only" => {
                options.only = Some(
                    value()?
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            }
            "--dry-run" => options.dry_run = true,
            "--no-hooks" => options.hooks = false,
            other => return Err(format!("unknown option {other}")),
        }
        index += 1;
    }
    if let Some(ids) = &options.only {
        for id in ids {
            if !COMPONENTS.iter().any(|c| c.id == id) {
                return Err(format!("unknown component {id}"));
            }
        }
    }
    Ok(options)
}

fn install(options: &Options) -> Result<(), String> {
    let bin_dir = options.prefix.join("bin");
    let applications = options.prefix.join("share/applications");
    let units = xdg::config_dir().join("systemd/user");
    let backup_dir = options.data_dir.join("backup");
    let mut journal = Journal::new("zorinrust");
    let mut installed = 0;

    for component in selected(options) {
        let mut missing = false;
        for binary in component.binaries {
            let source = options.from.join(binary);
            if !source.exists() {
                eprintln!(
                    "  ! {}: {} not found in {}",
                    component.id,
                    binary,
                    options.from.display()
                );
                missing = true;
                break;
            }
        }
        if missing {
            continue;
        }

        if options.dry_run {
            println!(
                "would install {} ({})",
                component.title,
                component.binaries.join(", ")
            );
            installed += 1;
            continue;
        }

        for binary in component.binaries {
            let source = options.from.join(binary);
            let target = bin_dir.join(binary);
            let contents = std::fs::read(&source).map_err(|e| format!("{source:?}: {e}"))?;
            journal
                .replace_file(&target, &contents, &backup_dir)
                .map_err(|e| format!("cannot install {target:?}: {e}"))?;
            set_executable(&target)?;
        }

        if let Some(desktop) = &component.desktop {
            let target = applications.join(desktop.file);
            journal
                .replace_file(&target, desktop_content(desktop).as_bytes(), &backup_dir)
                .map_err(|e| format!("cannot write {target:?}: {e}"))?;
        }

        if let Some(unit) = component.unit {
            let exec = bin_dir.join(component.binaries[0]);
            let target = units.join(unit);
            let previous = if options.hooks {
                unit_enabled(unit)
            } else {
                None
            };
            journal
                .replace_file(
                    &target,
                    unit_content(&exec, component.title).as_bytes(),
                    &backup_dir,
                )
                .map_err(|e| format!("cannot write {target:?}: {e}"))?;
            journal.remember_unit(unit, previous);
            if options.hooks {
                let _ = run("systemctl", &["--user", "daemon-reload"]);
                let _ = run("systemctl", &["--user", "enable", "--now", unit]);
            }
        }

        if component.keybinding && options.hooks {
            let previous = gsettings_get(MEDIA_KEYS_SCHEMA, "custom-keybindings");
            journal.remember_setting(
                &format!("{MEDIA_KEYS_SCHEMA} custom-keybindings"),
                previous.clone(),
            );
            let mut list = previous
                .as_deref()
                .map(parse_string_list)
                .unwrap_or_default();
            if !list.iter().any(|entry| entry == KEYBINDING_PATH) {
                list.push(KEYBINDING_PATH.to_string());
                gsettings_set(
                    MEDIA_KEYS_SCHEMA,
                    "custom-keybindings",
                    &format_string_list(&list),
                );
            }
            let path = format!("{CUSTOM_KEYS_SCHEMA}:{KEYBINDING_PATH}");
            gsettings_set(&path, "name", "'ZorinRust Search'");
            gsettings_set(&path, "command", "'zr-launcher'");
            gsettings_set(&path, "binding", "'<Super>space'");
        }

        println!("installed {}", component.title);
        installed += 1;
    }

    if options.dry_run {
        println!("dry run: {installed} components would be installed");
        return Ok(());
    }

    journal
        .save(&options.data_dir)
        .map_err(|e| format!("cannot save the journal: {e}"))?;
    println!(
        "done: {installed} components, journal at {}",
        Journal::path_in(&options.data_dir, "zorinrust").display()
    );
    if options.hooks {
        println!("the bar starts now and at every sign-in (systemctl --user status zr-panel)");
    }
    Ok(())
}

fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(path)
        .map_err(|e| format!("{path:?}: {e}"))?
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).map_err(|e| format!("{path:?}: {e}"))
}

fn uninstall(options: &Options) -> Result<(), String> {
    let Some(journal) = Journal::load(&options.data_dir, "zorinrust") else {
        println!("nothing is installed (no journal found)");
        return Ok(());
    };

    if options.dry_run {
        println!("would undo {} recorded steps", journal.steps.len());
        return Ok(());
    }

    let outcomes = journal.undo();
    let mut failures = 0;
    for outcome in &outcomes {
        match outcome {
            UndoOutcome::Restored(path) => println!("restored {}", path.display()),
            UndoOutcome::Removed(path) => println!("removed {}", path.display()),
            UndoOutcome::Setting { key, previous } => {
                if options.hooks {
                    let (schema, name) = split_setting_key(key);
                    match previous {
                        Some(value) => gsettings_set(schema, name, value),
                        None => gsettings_reset(schema, name),
                    }
                }
                println!("restored setting {key}");
            }
            UndoOutcome::Unit { name, was_enabled } => {
                if options.hooks {
                    let _ = run("systemctl", &["--user", "disable", "--now", name]);
                    if *was_enabled == Some(true) {
                        let _ = run("systemctl", &["--user", "enable", "--now", name]);
                    }
                    let _ = run("systemctl", &["--user", "daemon-reload"]);
                }
                println!("stopped {name}");
            }
            UndoOutcome::Failed { path, error } => {
                failures += 1;
                eprintln!("  ! {}: {error}", path.display());
            }
        }
    }

    Journal::remove_file(&options.data_dir, "zorinrust")
        .map_err(|e| format!("cannot remove the journal: {e}"))?;
    let backup_dir = options.data_dir.join("backup");
    let _ = std::fs::remove_dir_all(&backup_dir);
    println!(
        "done: {} steps undone{}",
        outcomes.len(),
        if failures > 0 {
            format!(", {failures} failed")
        } else {
            String::new()
        }
    );
    Ok(())
}

fn split_setting_key(key: &str) -> (&str, &str) {
    match key.rsplit_once(' ') {
        Some((schema, name)) => (schema, name),
        None => (key, ""),
    }
}

fn status(options: &Options) -> Result<(), String> {
    match Journal::load(&options.data_dir, "zorinrust") {
        None => println!("ZorinRust is not installed"),
        Some(journal) => {
            println!(
                "ZorinRust {} installed, {} recorded changes",
                journal.version,
                journal.steps.len()
            );
            for component in COMPONENTS {
                let binary = options.prefix.join("bin").join(component.binaries[0]);
                println!(
                    "  {:<10} {:<32} {}",
                    component.id,
                    component.title,
                    if binary.exists() {
                        "installed"
                    } else {
                        "missing"
                    }
                );
            }
        }
    }
    Ok(())
}

fn list() {
    println!("{:<10} {:<34} programs", "id", "component");
    for component in COMPONENTS {
        println!(
            "{:<10} {:<34} {}",
            component.id,
            component.title,
            component.binaries.join(", ")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_files_have_every_required_key() {
        let content = desktop_content(COMPONENTS[1].desktop.as_ref().unwrap());
        assert!(content.starts_with("[Desktop Entry]\n"));
        assert!(content.contains("Type=Application"));
        assert!(content.contains("Name=ZorinRust Search"));
        assert!(content.contains("Exec=zr-launcher"));
        assert!(content.contains("Terminal=false"));
    }

    #[test]
    fn unit_starts_the_bar_and_is_wanted_by_the_session() {
        let content = unit_content(Path::new("/home/z/.local/bin/zr-panel"), "Bar");
        assert!(content.contains("ExecStart=/home/z/.local/bin/zr-panel"));
        assert!(content.contains("WantedBy=graphical-session.target"));
        assert!(content.contains("Restart=on-failure"));
    }

    #[test]
    fn gsettings_lists_round_trip() {
        let text = "@as []";
        assert!(parse_string_list(text).is_empty());
        let text = "['/org/gnome/custom0/', '/org/gnome/custom1/']";
        let parsed = parse_string_list(text);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[1], "/org/gnome/custom1/");
        assert_eq!(format_string_list(&parsed), text);
    }

    #[test]
    fn every_component_has_a_unique_id_and_a_binary() {
        let mut ids: Vec<&str> = COMPONENTS.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COMPONENTS.len());
        assert!(COMPONENTS.iter().all(|c| !c.binaries.is_empty()));
    }

    #[test]
    fn only_filters_the_component_list() {
        let options = Options {
            only: Some(vec!["panel".to_string()]),
            ..Default::default()
        };
        let chosen = selected(&options);
        assert_eq!(chosen.len(), 1);
        assert_eq!(chosen[0].id, "panel");
    }

    #[test]
    fn unknown_options_and_components_are_rejected() {
        assert!(parse_options(&["--nope".to_string()]).is_err());
        assert!(parse_options(&["--only".to_string(), "ghost".to_string()]).is_err());
        assert!(parse_options(&["--prefix".to_string()]).is_err());
    }

    #[test]
    fn setting_keys_split_into_schema_and_name() {
        assert_eq!(
            split_setting_key("org.gnome.foo custom-keybindings"),
            ("org.gnome.foo", "custom-keybindings")
        );
    }
}
