# ZorinRust

Shell pengganti Windows — taskbar, File Explorer, pencarian file, Task Manager —
yang ditulis ulang untuk **ZorinOS / Linux** dengan Rust dan GTK4.

Ini adalah port dari [HuhDept/WinRust](https://github.com/HuhDept/WinRust). Versi
Windows memakai Win32, registry, named pipe, dan MFT NTFS; versi ini memakai
Wayland/X11, berkas TOML, dan `/proc`. Tidak perlu hak admin untuk memasang atau
menghapus.

![Bar](docs/screenshots/panel.png)

## Isi paket

| Komponen | Program | Menggantikan di Windows |
| --- | --- | --- |
| Bar | `zr-panel` | `topbar` — taskbar dengan app tersemat, jam, CPU/RAM, menu daya |
| Pencarian | `zr-launcher` | `rust-search` — satu kotak untuk aplikasi dan file |
| Files | `zr-explorer` | `Rust Explorer` — penjelajah berkas dua panel |
| Task Manager | `zr-taskmgr` | `rtaskmgr-win32` — proses, CPU, memori |
| Disk usage | `zr-du` | peta treemap isi folder |
| Disk cleaner | `zr-clean` | pembersih cache, trash, log lama |
| Installer | `zr-install` | `plugin-launcher` — pasang, catat, dan bisa dibatalkan |

Setiap program adalah executable sendiri, sama seperti model "plugin" WinRust.
Mereka tidak saling memanggil lewat IPC: konfigurasi dibaca dari satu berkas TOML
dan installer mencatat setiap perubahan ke jurnal JSON yang bisa dibalik.

## Tangkapan layar

| Pencarian (Super+Space) | Files |
| --- | --- |
| ![Pencarian](docs/screenshots/launcher.png) | ![Files](docs/screenshots/explorer.png) |

| Task Manager | Performa | Pengaturan bar |
| --- | --- | --- |
| ![Task Manager](docs/screenshots/taskmgr.png) | ![Performa](docs/screenshots/taskmgr-performance.png) | ![Pengaturan](docs/screenshots/panel-settings-id.png) |

| Disk usage | Pembersih |
| --- | --- |
| ![Disk usage](docs/screenshots/du.png) | ![Pembersih](docs/screenshots/clean.png) |

## Kebutuhan

- ZorinOS 17/18 atau distro lain dengan **GTK 4.10+** dan **glib 2.74+**
- Opsional: `libgtk4-layer-shell` agar bar bisa menempel di tepi layar Wayland
- Untuk membangun: Rust 1.85+

```bash
sudo apt install build-essential pkg-config libgtk-4-dev libgtk4-layer-shell-dev
```

## Membangun

```bash
cargo build --release
```

## Memasang

```bash
./target/release/zr-install install
```

Yang dilakukan installer:

1. menyalin executable ke `~/.local/bin`
2. menulis `.desktop` ke `~/.local/share/applications` (muncul di menu aplikasi)
3. memasang `zr-panel.service` sebagai layanan systemd pengguna dan menjalankannya
4. mengikat `Super+Space` ke `zr-launcher` lewat gsettings

Sebelum mengubah apa pun, setiap berkas dicatat ke jurnal
`~/.local/share/zorinrust/journal/zorinrust.json`; berkas lama yang tertimpa
disimpan di `~/.local/share/zorinrust/backup`.

Pilihan lain:

```bash
zr-install install --dry-run          # lihat rencananya saja
zr-install install --only panel,launcher
zr-install install --prefix /usr/local --no-hooks   # tanpa systemctl/gsettings
zr-install status                     # apa yang terpasang
zr-install list                       # daftar komponen
zr-install uninstall                  # kembalikan semuanya seperti semula
```

`uninstall` mengembalikan berkas yang tertimpa, menghapus yang dibuat, mematikan
layanan, dan mengembalikan daftar keybinding GNOME. Tidak ada sisa.

## Pemakaian

- **Super+Space** — buka pencarian. Ketik nama aplikasi atau file.
  `app:nama` hanya mencari aplikasi, `text:kata` mencari isi berkas.
- **Bar** — klik ikon kiri untuk pencarian, klik aplikasi tersemat untuk
  menjalankannya, klik jam untuk tanggal, klik gerigi untuk pengaturan bar
  (gaya, sisi, widget), klik tombol daya untuk keluar/matikan.
- **Files** — klik dua kali folder untuk masuk, klik kanan untuk menu
  (buka, buka di Terminal, salin path, ganti nama, pindah ke Trash), tombol
  `+` untuk folder baru, ikon mata untuk berkas tersembunyi.
- **Task Manager** — pilih proses lalu *End task* (SIGTERM) atau *Force quit*
  (SIGKILL); tab Performance menampilkan grafik CPU, memori, dan load.
- **Disk usage** — klik kotak untuk masuk ke folder; daftar "Biggest entries"
  di kanan mengurutkan yang paling besar.
- **Pembersih** — *Analyze* dulu, lalu *Clean*. Mode *Dry run* aktif secara
  bawaan sehingga percobaan pertama hanya melaporkan, tidak menghapus.

## Konfigurasi

`~/.config/zorinrust/config.toml`, dibuat otomatis saat pertama dijalankan:

```toml
style = "normal"          # normal | ruby | emerald | midnight
language = ""             # kosong = ikut $LANG ("id" untuk Bahasa Indonesia)
pinned = ["firefox.desktop", "org.gnome.Nautilus.desktop"]

[bar]
edge = "top"              # top | bottom | left | right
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

## Uji

```bash
cargo test --workspace          # 118 uji: logika inti, installer, tema
cargo clippy --workspace --all-targets
tests/ui-smoke.sh               # menjalankan setiap jendela di Xvfb (butuh xvfb)
```

Logika yang bisa diuji (pencarian, treemap, aturan pembersih, jurnal, tema,
terjemahan) berada di `zr-core` tanpa GTK, jadi bisa diuji tanpa layar.

## Batasan versi ini

- Bar belum menampilkan daftar jendela yang sedang terbuka (hanya penanda
  aplikasi berjalan). Ini pekerjaan berikutnya; lihat `docs/porting.md`.
- Wayland adalah target utama. Di X11 bar menjadi jendela biasa tanpa
  layer-shell, jadi ruang layar tidak dipesan.
- Belum ada dukungan tray/AppIndicator.
- Terjemahan (Indonesia/Inggris) baru mencakup bar; jendela lain masih
  berbahasa Inggris.
- Pembersih tidak pernah menyentuh berkas pribadi: hanya lokasi yang ada di
  daftar aturan (`~/.cache`, `~/.local/share/Trash`, `~/.local/state`).

## Riwayat versi

Lihat [CHANGELOG.md](CHANGELOG.md) dan
[rilis terbaru](https://github.com/antonocik/ZorinRust/releases).

## Lisensi

MIT OR Apache-2.0, sama seperti WinRust. Karya turunan dari
[HuhDept/WinRust](https://github.com/HuhDept/WinRust) (© Lemxy).
