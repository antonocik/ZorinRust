# Packaging

There is no `.deb` yet. `zr-install` is the packaging: it places the files the
same way a package would, records them, and can take them away again.

## Where things land

With the default `--prefix ~/.local`:

| Path | Written by | Contents |
| --- | --- | --- |
| `~/.local/bin/zr-*` | `install` | the executables, mode 0755 |
| `~/.local/share/applications/zr-*.desktop` | `install` | menu entries |
| `~/.config/systemd/user/zr-panel.service` | `install` | user unit for the bar |
| `~/.local/share/zorinrust/journal/zorinrust.json` | `install` | ordered list of changes |
| `~/.local/share/zorinrust/backup/` | `install` | copies of files it replaced |
| `~/.config/zorinrust/config.toml` | first run of any window | settings |

`--prefix /usr/local` installs system-wide; then the unit goes to
`/etc/systemd/user` semantics via `systemctl --user`, which is what you want on a
shared machine. Use `sudo` for the file copy in that case.

## Hooks

`install` runs two session hooks unless `--no-hooks` is given:

```bash
systemctl --user daemon-reload
systemctl --user enable --now zr-panel.service
gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings ...
```

The previous `custom-keybindings` list is recorded first, so `uninstall` restores
it exactly, including leaving other applications' shortcuts untouched.

## Building a distro package

The binaries are ordinary release builds:

```bash
cargo build --release
install -Dm755 target/release/zr-panel /usr/bin/zr-panel
```

A distro package should install to `/usr`, write the `.desktop` files itself, and
enable `zr-panel.service` for the user — i.e. do the same work as `zr-install`
but through the package manager. Keep `zr-install` out of the package in that
case, since two owners of the same paths is how upgrades go wrong.
