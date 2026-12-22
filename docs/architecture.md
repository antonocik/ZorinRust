# Architecture

ZorinRust is a set of small executables that share one library. Nothing runs as
root, nothing listens on a socket, and no component depends on another being
alive. That is the same shape as WinRust: separate "plugins" that agree on files
instead of calling each other.

```
crates/zr-core   pure logic, no GTK: config, desktop entries, exec, search,
                 /proc, treemap, disk usage, cleaner rules, journal, theme, i18n
crates/zr-ui     GTK4 helpers: stylesheet install, icons, sparkline, dialogs
apps/zr-panel    the bar
apps/zr-launcher the search window
apps/zr-explorer the file manager
apps/zr-taskmgr  process list and performance graphs
apps/zr-du       treemap of disk usage
apps/zr-clean    disk cleaner
apps/zr-install  installer, journal and uninstaller
```

`zr-core` has no GTK dependency, which is why 118 tests run on a machine with no
display. Everything a window does that is worth checking (ranking, layout,
allow-listing, formatting) is a function there.

## Shared state

Two files carry all the state between programs:

- `~/.config/zorinrust/config.toml` — style, bar edge and thickness, pinned
  apps, widget switches, search roots. Every program loads it on start; the bar
  rewrites it when the settings popover changes something.
- `~/.local/share/zorinrust/journal/zorinrust.json` — written only by
  `zr-install`, read only by `zr-install uninstall`. It lists each change
  (file written, directory created, setting changed, unit enabled) in order.

Because the state is files, any program can be restarted without telling the
others. There is no daemon to crash.

## The bar

`zr-panel` builds one `CenterBox` per bar: start (search button and pinned apps),
center (clock), end (CPU, RAM, settings, power). Widgets are rebuilt on any
settings change; the `Handles` struct keeps the live labels and sparklines so the
two-second timer can update them in place instead of rebuilding.

Placement has two paths:

- Wayland with `gtk4-layer-shell`: a layer-shell surface anchored to the chosen
  edge, with an exclusive zone equal to the bar thickness, so windows do not
  draw under it.
- Anything else (X11, or a compositor without layer-shell): an undecorated
  window sized to the monitor. Nothing reserves space, which is why the README
  calls Wayland the main target.

The stylesheet is generated from a `Palette` in `zr-core::theme`, not written by
hand, so `theme::css` can be asserted in a unit test (every palette must produce
a sheet mentioning its accent, its font family, and its corner radius).

## Threads

GTK is single-threaded, so the rule everywhere is: the UI thread never blocks.
Long work runs on a `std::thread` and comes back through an `mpsc` channel that a
`glib::timeout_add_local` polls.

- Search: each keystroke bumps a generation counter, cancels the previous worker
  with an `AtomicBool`, and spawns a new one. A result whose generation is stale
  is dropped.
- Disk usage: one worker per scan; the window shows "Scanning…" until the tree
  arrives.
- Cleaner: measuring and deleting are separate workers, so the window stays
  responsive while a cache is measured.

## Search

`zr_core::search` splits an optional prefix (`app:`, `text:`), ranks applications
with a fuzzy matcher that rewards prefix and word-boundary hits, and walks the
configured roots with an exclude list. Content search reads files up to a size
cap and reports the matching line. Ranking and prefix parsing are pure functions
with tests; only the walk touches the disk.

## Disk usage

`du::scan` builds a tree with cumulative sizes, `du::top_entries` flattens it for
the side list, and `treemap::squarify` turns child sizes into rectangles. The
layout is a pure function over `(values, width, height)`, so the geometry is
tested without Cairo: tiles must cover the area, keep the aspect ratio sane, and
respect the input order.

## Cleaner

A rule is a path, a kind (everything, or files older than N days) and a risk
level. `clean::plan` measures without deleting; `clean::apply` refuses any path
that is not inside an allow-listed root, and takes a `dry_run` flag. That
refusal is the safety boundary: a bad rule cannot delete `$HOME`.

## Installer

`zr-install` writes through `Journal`, never directly:

- `replace_file` copies the old file into a backup directory and records
  `BackedUp { path, backup }`, so the journal stays small even for binaries.
- `remember_setting` and `remember_unit` record previous gsettings values and
  whether a unit was enabled.
- `uninstall` replays the steps in reverse: restore or remove files, reset
  settings, disable units.

Hooks (`systemctl --user`, `gsettings`) are skipped with `--no-hooks`, which is
how the integration tests install into a temporary prefix without touching the
real session.
