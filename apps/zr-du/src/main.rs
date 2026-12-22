//! `zr-du` — the disk usage map.
//!
//! A squarified treemap of one folder: click a tile to go deeper, the biggest
//! entries are listed next to it. WinRust builds the same map from the NTFS
//! MFT; here the tree comes from a normal directory walk, run off the UI thread.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use zr_core::du::{self, Node, ScanOptions};
use zr_core::{fmt, theme, treemap, xdg};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.DiskUsage";

struct Map {
    window: gtk::ApplicationWindow,
    area: gtk::DrawingArea,
    path_entry: gtk::Entry,
    status: gtk::Label,
    biggest: gtk::ListBox,
    node: Rc<RefCell<Option<Node>>>,
    tiles: Rc<RefCell<Vec<(treemap::Tile, PathBuf, bool)>>>,
    history: RefCell<Vec<PathBuf>>,
    palette: &'static zr_core::theme::Palette,
    receiver: RefCell<Option<Receiver<Node>>>,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        ui::install_css();
    });
    app.connect_activate(|app| {
        let map = Rc::new(build(app));
        map.scan(&xdg::home());
        map.window.present();
    });
    app.run()
}

fn build(app: &gtk::Application) -> Rc<Map> {
    let window = ui::window(app, "Disk usage — ZorinRust", 1080, 680);

    let header = gtk::HeaderBar::new();
    let up = ui::icon_button("go-up-symbolic", "Parent folder");
    let rescan = ui::icon_button("view-refresh-symbolic", "Scan again");
    header.pack_start(&up);
    header.pack_end(&rescan);

    let path_entry = gtk::Entry::new();
    path_entry.set_hexpand(true);
    path_entry.set_placeholder_text(Some("Folder to scan"));
    header.set_title_widget(Some(&path_entry));
    window.set_titlebar(Some(&header));

    let palette = theme::preset(&ui::config().style);
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.add_css_class("zr-treemap");

    let biggest = gtk::ListBox::new();
    biggest.set_selection_mode(gtk::SelectionMode::Single);
    let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
    side.append(&ui::label("Biggest entries", "zr-title"));
    side.append(&ui::scrolled(&biggest));
    side.set_size_request(300, -1);

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&area));
    paned.set_end_child(Some(&side));
    paned.set_position(760);
    paned.set_vexpand(true);

    let status = ui::label("", "zr-dim");
    status.set_halign(gtk::Align::Start);
    status.set_margin_start(8);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
    root.append(&paned);
    root.append(&status);
    window.set_child(Some(&root));

    let map = Map {
        window: window.clone(),
        area: area.clone(),
        path_entry: path_entry.clone(),
        status,
        biggest,
        node: Rc::new(RefCell::new(None)),
        tiles: Rc::new(RefCell::new(Vec::new())),
        history: RefCell::new(Vec::new()),
        palette,
        receiver: RefCell::new(None),
    };

    {
        let map = Rc::new(map);
        {
            let map = map.clone();
            up.connect_clicked(move |_| map.go_up());
        }
        {
            let map = map.clone();
            rescan.connect_clicked(move |_| {
                let current = map.current_path();
                map.scan(&current);
            });
        }
        {
            let map = map.clone();
            path_entry.connect_activate(move |entry| {
                let path = PathBuf::from(entry.text().as_str());
                if path.is_dir() {
                    map.scan(&path);
                }
            });
        }
        {
            let map = map.clone();
            let click = gtk::GestureClick::new();
            click.connect_pressed(move |_, _, x, y| {
                let target = map
                    .tiles
                    .borrow()
                    .iter()
                    .find(|(tile, _, _)| tile.contains(x as f32, y as f32))
                    .map(|(_, path, is_dir)| (path.clone(), *is_dir));
                if let Some((path, is_dir)) = target {
                    if is_dir {
                        map.scan(&path);
                    } else if let Err(error) = ui::open_path(&path) {
                        eprintln!("zr-du: cannot open {}: {error}", path.display());
                    }
                }
            });
            area.add_controller(click);
        }
        {
            let area = map.area.clone();
            let drawing = map.clone();
            area.set_draw_func(move |_, cr, width, height| {
                draw_map(&drawing, cr, width as f32, height as f32);
            });
        }
        {
            let map = map.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                let incoming = map
                    .receiver
                    .borrow()
                    .as_ref()
                    .and_then(|rx| rx.try_recv().ok());
                if let Some(node) = incoming {
                    map.show(node);
                }
                glib::ControlFlow::Continue
            });
        }
        map
    }
}

fn draw_map(map: &Rc<Map>, cr: &gtk::cairo::Context, width: f32, height: f32) {
    let node = map.node.borrow();
    let Some(node) = node.as_ref() else {
        return;
    };
    let children = node.sorted_children();
    if children.is_empty() {
        return;
    }
    let values: Vec<f64> = children.iter().map(|c| c.size as f64).collect();
    let tiles = treemap::squarify(&values, width, height);
    let colors = theme::tile_colors(map.palette);

    let mut stored = Vec::new();
    for tile in &tiles {
        let Some(child) = children.get(tile.index) else {
            continue;
        };
        let (r, g, b) = hex(colors[tile.index % colors.len()]);
        cr.set_source_rgb(r, g, b);
        cr.rectangle(
            tile.x as f64 + 1.0,
            tile.y as f64 + 1.0,
            (tile.w - 2.0).max(0.0) as f64,
            (tile.h - 2.0).max(0.0) as f64,
        );
        let _ = cr.fill();

        if tile.w > 60.0 && tile.h > 22.0 {
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.move_to(tile.x as f64 + 6.0, tile.y as f64 + 16.0);
            let label = format!(
                "{}  {}",
                truncate(&child.name, (tile.w / 7.0) as usize),
                fmt::bytes_short(child.size)
            );
            let _ = cr.show_text(&label);
        }
        stored.push((*tile, child.path.clone(), child.is_dir));
    }
    *map.tiles.borrow_mut() = stored;
}

fn truncate(text: &str, max: usize) -> String {
    if max == 0 || text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn hex(color: &str) -> (f64, f64, f64) {
    let hex = color.trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(hex.get(range).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    (parse(0..2), parse(2..4), parse(4..6))
}

impl Map {
    fn current_path(&self) -> PathBuf {
        self.node
            .borrow()
            .as_ref()
            .map(|n| n.path.clone())
            .unwrap_or_else(xdg::home)
    }

    fn go_up(&self) {
        let current = self.current_path();
        if let Some(parent) = current.parent() {
            self.scan(parent);
        }
    }

    fn scan(&self, path: &Path) {
        let path = path.to_path_buf();
        self.path_entry.set_text(&path.to_string_lossy());
        self.status.set_text("Scanning…");
        {
            let mut history = self.history.borrow_mut();
            history.push(path.clone());
        }
        let options = ScanOptions::default();
        let (tx, rx) = mpsc::channel();
        *self.receiver.borrow_mut() = Some(rx);
        std::thread::spawn(move || {
            let node = du::scan(&path, &options);
            let _ = tx.send(node);
        });
    }

    fn show(&self, node: Node) {
        self.status.set_text(&format!(
            "{} · {} files · {} folders",
            fmt::bytes(node.size),
            node.files(),
            node.children.iter().filter(|c| c.is_dir).count()
        ));
        self.path_entry.set_text(&node.path.to_string_lossy());

        while let Some(child) = self.biggest.first_child() {
            self.biggest.remove(&child);
        }
        for entry in du::top_entries(&node, 40) {
            let row = gtk::ListBoxRow::new();
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            content.set_margin_top(3);
            content.set_margin_bottom(3);
            content.set_margin_start(6);
            content.set_margin_end(6);
            content.append(&ui::icon(
                if entry.is_dir {
                    "folder-symbolic"
                } else {
                    "text-x-generic"
                },
                16,
            ));
            let name = ui::label(&entry.name, "");
            name.set_hexpand(true);
            name.set_halign(gtk::Align::Start);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            content.append(&name);
            content.append(&ui::label(&fmt::bytes(entry.size), "zr-dim"));
            row.set_child(Some(&content));
            row.set_widget_name(&entry.path.to_string_lossy());
            self.biggest.append(&row);
        }
        *self.node.borrow_mut() = Some(node);
        self.area.queue_draw();
    }
}
