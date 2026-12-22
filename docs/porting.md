# Porting notes: WinRust → ZorinRust

What changed, why, and what is not there yet. The Windows original is the
reference: if a behaviour here looks arbitrary, the table usually says which
Windows mechanism it replaced.

## Mechanism mapping

| WinRust (Windows) | ZorinRust (Linux) | Why |
| --- | --- | --- |
| Win32 windows, `RegisterClass`, message loop | GTK4 `ApplicationWindow` and signals | GTK is the native toolkit on ZorinOS (GNOME) |
| Registry (`HKCU\Software\WinRust`) | `~/.config/zorinrust/config.toml` | A file is inspectable, diffable, and needs no API |
| Named pipes between plugins | Files only: config plus journal | No daemon, so nothing can deadlock or crash together |
| Admin elevation (UAC manifest) | Per-user install in `~/.local`, `sudo` only for system paths | A shell does not need root to draw a bar |
| `plugin-launcher.exe` with an embedded payload | `zr-install` plus journal and backup | Same contract: install, remember, uninstall cleanly |
| Taskbar via `SHAppBarMessage` (reserved edge) | `wlr-layer-shell` exclusive zone | The Wayland equivalent of an appbar |
| `Start` menu search over the index | `zr-launcher` walking configured roots | No system index to query; the walk is bounded and cached per keystroke |
| NTFS MFT scan for disk usage | `du::scan` walking directories | No MFT on ext4/btrfs; the walk is threaded instead |
| `GetSystemTimes`, `GlobalMemoryStatusEx` | `/proc/stat`, `/proc/meminfo` | Direct, cheap, no extra dependency |
| `EnumProcesses`, `OpenProcess`, `TerminateProcess` | `/proc/*/stat`, `kill(2)` | SIGTERM is the polite equivalent of a close request |
| `SHFileOperation` to the Recycle Bin | `gio::File::trash` | Same user-visible behaviour (Trash) |
| Shell execute / file associations | `xdg-open`, `Exec` from `.desktop` | The desktop's own handler |
| Autostart via `Run` key | systemd user unit `zr-panel.service` | Survives logout properly and can be inspected with `systemctl --user` |
| Global hotkey via `RegisterHotKey` | GNOME custom keybinding through gsettings | GNOME owns the keymap; the installer adds and later removes the binding |
| MUI `.rc` string tables | `zr-core::i18n` table (en, id) | Small enough to keep in code, testable for completeness |

## Deliberate differences

- **No elevation.** Windows needed admin to replace shell components. Here
  everything lands in the user's home; `--prefix /usr/local` exists for people
  who want it system-wide and are willing to use `sudo`.
- **No registry-shaped settings.** Unknown keys in the TOML are ignored rather
  than merged, so a typo does not silently change behaviour.
- **Uninstall is a first-class command.** The journal is written before any
  change, so `zr-install uninstall` restores overwritten files and resets the
  keybinding. On Windows, uninstalling a shell replacement was the hard part.
- **Themes are data.** Four palettes live in `zr-core::theme`; the stylesheet is
  generated. Adding a theme means adding a `Palette`, not editing CSS strings in
  six places.
- **Dry run by default in the cleaner.** The Windows cleaner deleted as it went.
  Here the first press measures and reports, and only a second, explicit press
  removes anything.

## Not ported yet

| WinRust feature | Status | Notes |
| --- | --- | --- |
| Open-window list on the taskbar | Missing | Needs a Wayland protocol (`wlr-foreign-toplevel-management`) or a GNOME extension; on X11 `_NET_CLIENT_LIST` would be enough. The pinned-app running marker is the placeholder. |
| Tray icons | Missing | GNOME has no tray; would need an AppIndicator host. |
| Per-monitor bars | Partial | One bar on the primary monitor; layer-shell supports per-monitor placement, the config does not expose it yet. |
| Widgets/plugins with a manifest | Simplified | Components are fixed at build time; the installer still treats them as independent units. |
| Update channel with a signed manifest | Missing | WinRust ships an update key. A Linux port would use the distro package or a signed release artifact. |

## Runtime targets

| Target | GTK | Status |
| --- | --- | --- |
| ZorinOS 18 / Ubuntu 24.04 | 4.14 | Verified: build, 118 tests, six windows under Xvfb. |
| ZorinOS 17 / Ubuntu 22.04 | 4.6 | Not supported. `AlertDialog` needs 4.10; dropping it to a hand-built dialog is the way in if this becomes necessary. |
| Debian 13 | 4.18 | Verified (development machine). |

Ubuntu 24.04 packages `libgtk-layer-shell` (GTK3) but not
`libgtk4-layer-shell`, so layer-shell is a cargo feature that
`scripts/build.sh` enables only when pkg-config finds the library. Without it
the bar is an undecorated window: visible, but it does not reserve screen space.
Build `gtk4-layer-shell` from source to get the docked bar.

## Verification approach

- `cargo test --workspace` covers ranking, layout, rules, journal, theme, i18n,
  formatting and the installer end to end (install into a temporary prefix,
  assert files, uninstall, assert restoration).
- `tests/ui-smoke.sh` launches each window under Xvfb and fails if a process dies
  before it is asked to stop. It catches missing GTK features and CSS parse
  errors, which are the two things unit tests cannot see.
- Screenshots in `docs/screenshots` are produced by the same script, so the
  images in the README are reproducible rather than decorative.
