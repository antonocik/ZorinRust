# AGENTS.md

Repository memory for agents working on ZorinRust, a Linux port of
[HuhDept/WinRust](https://github.com/HuhDept/WinRust). Read
`docs/architecture.md` before changing how the programs cooperate and
`docs/porting.md` before porting another WinRust feature.

## Layout

```
crates/zr-core   pure logic, no GTK. All the testable behaviour lives here.
crates/zr-ui     GTK4 helpers (stylesheet, icons, sparkline, dialogs).
apps/zr-*        one executable per component; each is a thin shell over zr-core.
apps/zr-install  installer + journal + uninstaller (has integration tests).
tests/ui-smoke.sh, scripts/screenshots.sh   headless GUI checks.
```

## Commands

```bash
export PATH=$HOME/.cargo/bin:$PATH     # rustup toolchain lives in ~/.cargo
scripts/build.sh                       # release build, layer-shell if available
cargo test --workspace                 # 118 tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
tests/ui-smoke.sh target/debug         # needs xvfb
scripts/screenshots.sh target/debug    # needs xvfb + imagemagick
```

## Conventions

- `zr-core` must not depend on GTK. If a rule needs testing, it belongs there as
  a pure function (`search::rank_apps`, `treemap::squarify`, `clean::plan`,
  `theme::css`, `i18n::t`).
- Every string a user sees in the bar goes through `i18n::t`; add the key to the
  table and both languages, or `both_languages_have_every_string` fails.
- The installer never writes a file directly. It writes through `Journal`
  (`replace_file`, `remember_setting`, `remember_unit`) so `uninstall` can undo
  it. Keep it that way; the integration tests depend on it.
- The cleaner must keep refusing paths outside allow-listed roots in
  `clean::apply`. That check is the safety boundary, not a nicety.
- UI code runs on the GTK thread only. Long work goes on a `std::thread`, comes
  back through an `mpsc` channel, and is drained by
  `glib::timeout_add_local`. Searches also carry a generation counter so stale
  results are dropped.

## Gotchas

- This machine has **no display**. `cargo test` and `cargo build` work; running a
  window needs `Xvfb` (see `tests/ui-smoke.sh`). Layer-shell is unavailable on
  X11, so `zr-panel` falls back to an undecorated window; guard
  `gtk4_layer_shell::is_supported()` behind a Wayland display check or GTK logs a
  critical.
- `gtk4-layer-shell` is an **opt-in feature** (`--features zr-panel/layer-shell`),
  not a default. Ubuntu 24.04 (the base of ZorinOS 18) packages only the GTK3
  variant, so a default-on dependency makes `cargo build` fail there.
  `scripts/build.sh` probes pkg-config and enables it when present.
- Target floor is GTK 4.10 because of `AlertDialog`; ZorinOS 17 is Ubuntu 22.04
  with GTK 4.6 and cannot run the binaries. Verified against Ubuntu 24.04.
- `gtk4 0.9` targets GTK 4.10. `AlertDialog` needs the `v4_10` feature (already
  enabled). `ListBox::remove_all` does not exist; remove children in a loop.
- GTK CSS is strict: font sizes need units (`10px`, not `10`), and Adwaita paints
  some widgets with `background-image`, so custom rules that set a colour also
  set `background-image: none`.
- `ui::label` left-aligns text (`xalign 0`). Centre something explicitly if it
  needs it (the clock does).
- Icons: the theme may not have a name. Use `ui::app_icon` (initial badge
  fallback) for applications and `ui::icon` elsewhere.
- The default `zr-install --data-dir` is the ZorinRust data directory itself
  (`~/.local/share/zorinrust`), so the journal is at
  `<data-dir>/journal/zorinrust.json` and backups at `<data-dir>/backup`.
- Tests that spawn `zr-install` must set `XDG_CONFIG_HOME` and `XDG_DATA_HOME` to
  a sandbox and pass `--no-hooks`, otherwise they touch the real session.
