# Changelog

All notable changes to ZorinRust. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[SemVer](https://semver.org/).

## [0.1.0] — 2026-12-22

First release: WinRust's components rebuilt as native Linux programs.

### Added

- `zr-panel` — bar with pinned applications, running markers, clock with date
  popover, live CPU and memory sparklines, settings popover (style, edge,
  widget switches) and a power menu. Layer-shell surface on Wayland, undecorated
  window elsewhere.
- `zr-launcher` — one search box for applications and files, with `app:` and
  `text:` prefixes, fuzzy ranking, exclude list, cancellable background scans.
- `zr-explorer` — file browser with places sidebar, hidden-file toggle, new
  folder, rename, copy path, open in terminal and move to Trash.
- `zr-taskmgr` — process list with per-process CPU deltas and memory, SIGTERM
  and SIGKILL actions behind a confirmation dialog, plus a performance tab
  graphing CPU, memory and load average.
- `zr-du` — disk usage treemap with a ranked "biggest entries" list and
  click-to-descend navigation.
- `zr-clean` — cleaner with allow-listed rules, measure-then-delete flow and a
  dry run that is on by default.
- `zr-install` — journal-first installer: copies binaries, writes `.desktop`
  entries, installs and enables `zr-panel.service`, binds `Super+Space`, and
  `uninstall` restores every overwritten file and setting.
- `zr-core` — GTK-free library: config, desktop entries, exec expansion, search,
  `/proc` readers, treemap layout, disk usage, cleaner rules, journal, theme
  palettes, string table (English, Indonesian).
- `zr-ui` — shared GTK4 helpers: stylesheet install, icon and initial-badge
  fallbacks, sparkline widget, dialogs.
- Four themes (`normal`, `ruby`, `emerald`, `midnight`) generated from palettes,
  so the stylesheet is testable.
- `tests/ui-smoke.sh` launches every window under Xvfb; `scripts/screenshots.sh`
  regenerates the images used in the README.

### Changed

- `gtk4-layer-shell` is now an opt-in cargo feature instead of a default
  dependency. Ubuntu 24.04, the base of ZorinOS 18, only packages the GTK3
  variant, so the previous default made `cargo build` fail there.
- `scripts/build.sh` builds everything and enables layer-shell when pkg-config
  finds it; the `Makefile` uses it.

### Notes

- 118 tests, `clippy` clean, `cargo fmt --check` clean.
- No prebuilt binaries are attached: GTK4 binaries built on this machine link
  against a newer glibc than ZorinOS 17/18 ships. Build from source with
  `cargo build --release`.
- Not ported yet: open-window list on the bar, tray icons, per-monitor bars.
  See `docs/porting.md`.

[0.1.0]: https://github.com/antonocik/ZorinRust/releases/tag/v0.1.0
