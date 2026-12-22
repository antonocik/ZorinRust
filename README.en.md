# ZorinRust

A Windows shell replacement — taskbar, File Explorer, file search, Task Manager —
rewritten for **ZorinOS / Linux** in Rust with GTK4.

This is a port of [HuhDept/WinRust](https://github.com/HuhDept/WinRust). The
Windows version uses Win32, the registry, named pipes and the NTFS MFT; this one
uses Wayland/X11, a TOML file and `/proc`. No administrator rights are needed to
install or remove it.

![Bar](docs/screenshots/panel.png)

## What is in the box

| Component | Program | Windows counterpart |
| --- | --- | --- |
| Bar | `zr-panel` | `topbar` — pinned apps, clock, CPU/RAM, power menu |
| Search | `zr-launcher` | `rust-search` — one box for apps and files |
| Files | `zr-explorer` | `Rust Explorer` |
| Task Manager | `zr-taskmgr` | `rtaskmgr-win32` |
| Disk usage | `zr-du` | treemap of a folder |
| Disk cleaner | `zr-clean` | caches, trash, old logs |
| Installer | `zr-install` | `plugin-launcher` — install, journal, uninstall |

Every program is its own executable, the same "plugin" model WinRust uses. They
do not talk over IPC: settings come from one TOML file and the installer records
every change in a JSON journal that can be reversed.

## Screenshots

| Search (Super+Space) | Files |
| --- | --- |
| ![Search](docs/screenshots/launcher.png) | ![Files](docs/screenshots/explorer.png) |

| Task Manager | Performance | Bar settings |
| --- | --- | --- |
| ![Task Manager](docs/screenshots/taskmgr.png) | ![Performance](docs/screenshots/taskmgr-performance.png) | ![Settings](docs/screenshots/panel-settings.png) |

| Disk usage | Cleaner |
| --- | --- |
| ![Disk usage](docs/screenshots/du.png) | ![Cleaner](docs/screenshots/clean.png) |

## Requirements

- **ZorinOS 18** (Ubuntu 24.04, GTK 4.14) or any distro with **GTK 4.10+**
- ZorinOS 17 does not work: it is Ubuntu 22.04 with GTK 4.6
- To build: Rust 1.85+

```bash
sudo apt install build-essential pkg-config libgtk-4-dev
```

## Build

```bash
scripts/build.sh
```

The script adds `gtk4-layer-shell` support only when the library is present.
Ubuntu 24.04 — the base of ZorinOS 18 — does not package it, so the bar is a
plain window and reserves no screen space. To dock it on Wayland:

```bash
git clone https://github.com/wmww/gtk4-layer-shell
cd gtk4-layer-shell && meson setup build && sudo ninja -C build install && cd ..
scripts/build.sh
```

## Install

Fastest on ZorinOS 18: grab the
[prebuilt tarball](https://github.com/antonocik/ZorinRust/releases) and run

```bash
tar xzf zorinrust-0.1.0-ubuntu24.04-amd64.tar.gz
cd zorinrust-0.1.0 && ./bin/zr-install install --prefix ~/.local
```

From source:

```bash
./target/release/zr-install install
```

The installer copies the binaries to `~/.local/bin`, writes `.desktop` entries,
installs `zr-panel.service` as a systemd user service, starts it, and binds
`Super+Space` to the search window through gsettings.

Before touching anything it records every file in
`~/.local/share/zorinrust/journal/zorinrust.json`; files it overwrites are copied
to `~/.local/share/zorinrust/backup` first.

```bash
zr-install install --dry-run
zr-install install --only panel,launcher
zr-install install --prefix /usr/local --no-hooks
zr-install status
zr-install uninstall
```

## Usage

- **Super+Space** opens search. `app:name` limits it to applications,
  `text:word` searches inside files.
- **Bar**: left icon opens search, pinned apps launch, the clock shows the date,
  the gear opens bar settings, the power button offers log out / restart / off.
- **Files**: double-click to open, right-click for open / terminal / copy path /
  rename / trash, `+` creates a folder, the eye shows hidden files.
- **Task Manager**: select a process and *End task* (SIGTERM) or *Force quit*
  (SIGKILL); the Performance tab graphs CPU, memory and load.
- **Disk usage**: click a tile to descend; the right list ranks the biggest
  entries.
- **Cleaner**: *Analyze* first, then *Clean*. *Dry run* is on by default, so the
  first press only reports what it would remove.

## Configuration

`~/.config/zorinrust/config.toml`:

```toml
style = "normal"          # normal | ruby | emerald | midnight
language = ""             # empty = follow $LANG ("id" for Indonesian)
pinned = ["firefox.desktop", "org.gnome.Nautilus.desktop"]

[bar]
edge = "top"
thickness = 36
show_cpu = true
show_memory = true
show_clock = true
clock_format = "%H:%M"

[search]
roots = ["~"]
excludes = [".git", "node_modules", "target"]
max_results = 80
content = false
```

## Verified on

Build, all 118 tests and every window were run on **Ubuntu 24.04.5** — the base
of ZorinOS 18 — with GTK 4.14.5 and glibc 2.39, without layer-shell. The release
binaries were built in the same environment, so they run on ZorinOS 18 as is.

## Tests

```bash
cargo test --workspace          # 118 tests: core logic, installer, theme
cargo clippy --workspace --all-targets
tests/ui-smoke.sh               # launches every window under Xvfb (needs xvfb)
```

All the logic worth testing (search, treemap layout, cleaner rules, journal,
theme, translations) lives in `zr-core` with no GTK dependency, so it runs
without a display.

## Known limits

- The bar has no list of open windows yet, only a running marker per pinned app.
- Wayland is the main target. On X11 the bar is a plain undecorated window, so it
  does not reserve screen space.
- No tray/AppIndicator support yet.
- The cleaner only touches allow-listed locations (`~/.cache`,
  `~/.local/share/Trash`, `~/.local/state`); never personal files.

## Version history

See [CHANGELOG.md](CHANGELOG.md) and the
[latest release](https://github.com/antonocik/ZorinRust/releases).

## License

MIT OR Apache-2.0, as upstream. Derived from
[HuhDept/WinRust](https://github.com/HuhDept/WinRust) (© Lemxy).
