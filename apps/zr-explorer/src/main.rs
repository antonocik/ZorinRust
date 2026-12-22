//! `zr-explorer` — the file manager.
//!
//! The Linux counterpart of WinRust's Rust Explorer: a places sidebar, a
//! back/forward history, a filter box, and the usual file actions. Files open
//! with the desktop's default handler, folders open in this window.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use zr_core::{fmt, xdg};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.Explorer";

struct Explorer {
    window: gtk::ApplicationWindow,
    list: gtk::ListBox,
    path_entry: gtk::Entry,
    filter: gtk::SearchEntry,
    status: gtk::Label,
    history: RefCell<Vec<PathBuf>>,
    position: RefCell<usize>,
    current: RefCell<PathBuf>,
    entries: RefCell<Vec<Entry>>,
    show_hidden: RefCell<bool>,
}

#[derive(Clone)]
struct Entry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    size: u64,
    modified: Option<String>,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        ui::install_css();
    });
    app.connect_activate(|app| {
        let explorer = Rc::new(build(app));
        explorer.navigate(&xdg::home());
        explorer.window.present();
    });
    app.run()
}

fn build(app: &gtk::Application) -> Rc<Explorer> {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Files — ZorinRust")
        .default_width(1000)
        .default_height(640)
        .build();

    let header = gtk::HeaderBar::new();
    let back = ui::icon_button("go-previous-symbolic", "Back");
    let forward = ui::icon_button("go-next-symbolic", "Forward");
    let up = ui::icon_button("go-up-symbolic", "Parent folder");
    let refresh = ui::icon_button("view-refresh-symbolic", "Refresh");
    let new_folder_button = ui::icon_button("folder-new-symbolic", "New folder");
    let hidden = gtk::ToggleButton::builder()
        .icon_name("view-reveal-symbolic")
        .tooltip_text("Show hidden files")
        .build();
    hidden.add_css_class("flat");
    for widget in [&back, &forward, &up, &refresh, &new_folder_button] {
        header.pack_start(widget);
    }
    header.pack_end(&hidden);

    let path_entry = gtk::Entry::new();
    path_entry.set_hexpand(true);
    path_entry.set_placeholder_text(Some("Path"));
    header.set_title_widget(Some(&path_entry));
    window.set_titlebar(Some(&header));

    let filter = gtk::SearchEntry::new();
    filter.set_placeholder_text(Some("Filter this folder"));
    filter.set_hexpand(true);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(false);

    let status = ui::label("", "zr-dim");
    status.set_halign(gtk::Align::Start);
    status.set_margin_start(8);

    let sidebar = gtk::ListBox::new();
    sidebar.set_selection_mode(gtk::SelectionMode::Single);
    sidebar.add_css_class("zr-panel");
    for (label, icon) in [
        ("Home", "user-home-symbolic"),
        ("Desktop", "user-desktop-symbolic"),
        ("Documents", "folder-documents-symbolic"),
        ("Downloads", "folder-download-symbolic"),
        ("Pictures", "folder-pictures-symbolic"),
        ("Music", "folder-music-symbolic"),
        ("Videos", "folder-videos-symbolic"),
        ("Trash", "user-trash-symbolic"),
        ("File system", "drive-harddisk-symbolic"),
    ] {
        let row = gtk::ListBoxRow::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(8);
        content.append(&ui::icon(icon, 16));
        content.append(&ui::label(label, ""));
        row.set_child(Some(&content));
        row.set_widget_name(label);
        sidebar.append(&row);
    }

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&sidebar));
    paned.set_position(180);
    let right = gtk::Box::new(gtk::Orientation::Vertical, 4);
    right.append(&filter);
    right.append(&ui::scrolled(&list));
    right.append(&status);
    paned.set_end_child(Some(&right));
    paned.set_vexpand(true);
    window.set_child(Some(&paned));

    let explorer = Explorer {
        window: window.clone(),
        list: list.clone(),
        path_entry: path_entry.clone(),
        filter: filter.clone(),
        status,
        history: RefCell::new(Vec::new()),
        position: RefCell::new(0),
        current: RefCell::new(xdg::home()),
        entries: RefCell::new(Vec::new()),
        show_hidden: RefCell::new(false),
    };

    {
        let explorer = Rc::new(explorer);
        {
            let explorer = explorer.clone();
            back.connect_clicked(move |_| explorer.go(-1));
        }
        {
            let explorer = explorer.clone();
            forward.connect_clicked(move |_| explorer.go(1));
        }
        {
            let explorer = explorer.clone();
            up.connect_clicked(move |_| {
                let current = explorer.current.borrow().clone();
                if let Some(parent) = current.parent() {
                    explorer.navigate(parent);
                }
            });
        }
        {
            let explorer = explorer.clone();
            refresh.connect_clicked(move |_| {
                let current = explorer.current.borrow().clone();
                explorer.navigate(&current);
            });
        }
        {
            let explorer = explorer.clone();
            new_folder_button.connect_clicked(move |_| new_folder(&explorer));
        }
        {
            let explorer = explorer.clone();
            hidden.connect_toggled(move |button| {
                *explorer.show_hidden.borrow_mut() = button.is_active();
                explorer.reload();
            });
        }
        {
            let explorer = explorer.clone();
            path_entry.connect_activate(move |entry| {
                let path = PathBuf::from(shellexpand(entry.text().as_str()));
                if path.is_dir() {
                    explorer.navigate(&path);
                }
            });
        }
        {
            let explorer = explorer.clone();
            filter.connect_search_changed(move |_| explorer.reload());
        }
        {
            let explorer = explorer.clone();
            list.connect_row_activated(move |_, row| {
                if let Some(entry) = explorer.entry_at(row.index()) {
                    if entry.is_dir {
                        explorer.navigate(&entry.path);
                    } else if let Err(error) = ui::open_path(&entry.path) {
                        eprintln!("zr-explorer: cannot open {}: {error}", entry.path.display());
                    }
                }
            });
        }
        {
            let explorer = explorer.clone();
            sidebar.connect_row_activated(move |_, row| {
                let name = row.widget_name().to_string();
                let home = xdg::home();
                let target = match name.as_str() {
                    "Home" => home.clone(),
                    "File system" => PathBuf::from("/"),
                    "Trash" => {
                        let _ = ui::launch("xdg-open", &["trash:///".to_string()]);
                        return;
                    }
                    other => home.join(other),
                };
                if target.is_dir() {
                    explorer.navigate(&target);
                }
            });
        }
        {
            let explorer = explorer.clone();
            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            gesture.connect_pressed(move |_, _, x, y| {
                let Some(row) = explorer.list.row_at_y(y as i32) else {
                    return;
                };
                if let Some(entry) = explorer.entry_at(row.index()) {
                    show_row_menu(&explorer, &row, &entry, x as i32, y as i32);
                }
            });
            list.add_controller(gesture);
        }
        explorer
    }
}

fn shellexpand(text: &str) -> String {
    let text = text.trim();
    if text == "~" {
        xdg::home().to_string_lossy().to_string()
    } else if let Some(rest) = text.strip_prefix("~/") {
        xdg::home().join(rest).to_string_lossy().to_string()
    } else {
        text.to_string()
    }
}

impl Explorer {
    fn navigate(&self, path: &Path) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        *self.current.borrow_mut() = path.clone();
        {
            let mut history = self.history.borrow_mut();
            let mut position = self.position.borrow_mut();
            history.truncate(*position + 1);
            if history.last() != Some(&path) {
                history.push(path.clone());
            }
            *position = history.len().saturating_sub(1);
        }
        self.path_entry.set_text(&path.to_string_lossy());
        self.reload();
    }

    fn go(&self, delta: isize) {
        let mut position = self.position.borrow_mut();
        let history = self.history.borrow();
        let target =
            (*position as isize + delta).clamp(0, history.len().saturating_sub(1) as isize);
        if let Some(path) = history.get(target as usize).cloned() {
            *position = target as usize;
            drop(position);
            drop(history);
            *self.current.borrow_mut() = path.clone();
            self.path_entry.set_text(&path.to_string_lossy());
            self.reload();
        }
    }

    fn entry_at(&self, index: i32) -> Option<Entry> {
        self.entries.borrow().get(index as usize).cloned()
    }

    fn reload(&self) {
        let current = self.current.borrow().clone();
        let show_hidden = *self.show_hidden.borrow();
        let filter = self.filter.text().to_lowercase();
        let mut entries = Vec::new();
        if let Ok(read) = std::fs::read_dir(&current) {
            for entry in read.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().to_string();
                if !show_hidden && name.starts_with('.') {
                    continue;
                }
                if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                entries.push(Entry {
                    path: entry.path(),
                    name,
                    is_dir: meta.is_dir(),
                    size: if meta.is_file() { meta.len() } else { 0 },
                    modified: meta.modified().ok().map(ui::format_mtime),
                });
            }
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for entry in &entries {
            self.list.append(&row_for(entry));
        }
        let total: u64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
        self.status.set_text(&format!(
            "{} items · {} · {}",
            entries.len(),
            fmt::bytes(total),
            current.display()
        ));
        *self.entries.borrow_mut() = entries;
    }
}

fn new_folder(explorer: &Rc<Explorer>) {
    let current = explorer.current.borrow().clone();
    let parent = explorer.window.clone();
    let window = parent.clone();
    let explorer = explorer.clone();
    prompt(
        &parent,
        "New folder",
        "Folder name",
        "untitled folder",
        move |name| {
            let path = current.join(&name);
            if let Err(error) = std::fs::create_dir(&path) {
                error_dialog(&window, &format!("Cannot create folder: {error}"));
            }
            explorer.reload();
        },
    );
}

fn row_for(entry: &Entry) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.set_margin_top(4);
    content.set_margin_bottom(4);
    content.set_margin_start(8);
    content.set_margin_end(8);

    content.append(&ui::file_icon(&entry.path, entry.is_dir));

    let name = ui::label(&entry.name, "");
    name.set_halign(gtk::Align::Start);
    name.set_hexpand(true);
    content.append(&name);

    let size = if entry.is_dir {
        String::new()
    } else {
        fmt::bytes(entry.size)
    };
    let size_label = ui::label(&size, "zr-dim");
    size_label.set_width_chars(9);
    size_label.set_halign(gtk::Align::End);
    content.append(&size_label);

    let modified = ui::label(entry.modified.as_deref().unwrap_or(""), "zr-dim");
    modified.set_width_chars(16);
    content.append(&modified);

    row.set_child(Some(&content));
    row
}

fn show_row_menu(explorer: &Rc<Explorer>, row: &gtk::ListBoxRow, entry: &Entry, x: i32, y: i32) {
    let popover = gtk::Popover::new();
    popover.set_parent(row);
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x, y, 1, 1)));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 2);
    content.add_css_class("zr-panel");

    let open = gtk::Button::with_label(if entry.is_dir {
        "Open"
    } else {
        "Open with default app"
    });
    {
        let explorer = explorer.clone();
        let entry = entry.clone();
        let popover = popover.clone();
        open.connect_clicked(move |_| {
            popover.popdown();
            if entry.is_dir {
                explorer.navigate(&entry.path);
            } else {
                let _ = ui::open_path(&entry.path);
            }
        });
    }
    content.append(&open);

    let terminal = gtk::Button::with_label("Open in Terminal");
    {
        let entry = entry.clone();
        let popover = popover.clone();
        terminal.connect_clicked(move |_| {
            popover.popdown();
            let dir = if entry.is_dir {
                entry.path.clone()
            } else {
                entry.path.parent().unwrap_or(Path::new("/")).to_path_buf()
            };
            let _ = ui::launch(
                "x-terminal-emulator",
                &[format!("--working-directory={}", dir.display())],
            );
        });
    }
    content.append(&terminal);

    let copy_path = gtk::Button::with_label("Copy path");
    {
        let entry = entry.clone();
        let popover = popover.clone();
        copy_path.connect_clicked(move |_| {
            popover.popdown();
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(&entry.path.to_string_lossy());
            }
        });
    }
    content.append(&copy_path);

    let rename = gtk::Button::with_label("Rename…");
    {
        let explorer = explorer.clone();
        let entry = entry.clone();
        let popover = popover.clone();
        rename.connect_clicked(move |_| {
            popover.popdown();
            prompt(&explorer.window, "Rename", "New name", &entry.name, {
                let window = explorer.window.clone();
                let path = entry.path.clone();
                move |name| {
                    let target = path.with_file_name(name);
                    if let Err(error) = std::fs::rename(&path, &target) {
                        error_dialog(&window, &format!("Cannot rename: {error}"));
                    }
                }
            });
            explorer.reload();
        });
    }
    content.append(&rename);

    let delete = gtk::Button::with_label("Move to Trash");
    {
        let explorer = explorer.clone();
        let entry = entry.clone();
        let popover = popover.clone();
        delete.connect_clicked(move |_| {
            popover.popdown();
            let dialog = gtk::AlertDialog::builder()
                .message(format!("Move “{}” to the trash?", entry.name))
                .buttons(["Cancel", "Move to Trash"])
                .cancel_button(0)
                .default_button(0)
                .build();
            let explorer = explorer.clone();
            let parent = explorer.window.clone();
            let window = parent.clone();
            let path = entry.path.clone();
            dialog.choose(
                Some(&parent),
                None::<&gtk::gio::Cancellable>,
                move |result| {
                    if result.ok() == Some(1) {
                        let file = gtk::gio::File::for_path(&path);
                        if let Err(error) = file.trash(None::<&gtk::gio::Cancellable>) {
                            error_dialog(&window, &format!("Cannot trash: {error}"));
                        }
                        explorer.reload();
                    }
                },
            );
        });
    }
    content.append(&delete);

    popover.set_child(Some(&content));
    popover.popup();
}

fn prompt(
    parent: &gtk::ApplicationWindow,
    title: &str,
    label: &str,
    initial: &str,
    on_accept: impl Fn(String) + 'static,
) {
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(360)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&ui::label(label, "zr-dim"));
    let entry = gtk::Entry::new();
    entry.set_text(initial);
    entry.select_region(0, -1);
    content.append(&entry);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let accept = ui::text_button("OK", "zr-primary");
    buttons.append(&cancel);
    buttons.append(&accept);
    content.append(&buttons);
    dialog.set_child(Some(&content));

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    let on_accept = std::rc::Rc::new(on_accept);
    {
        let dialog = dialog.clone();
        let entry = entry.clone();
        let on_accept = on_accept.clone();
        accept.connect_clicked(move |_| {
            let text = entry.text().to_string();
            if !text.trim().is_empty() {
                on_accept(text);
                dialog.close();
            }
        });
    }
    {
        let dialog = dialog.clone();
        let entry = entry.clone();
        entry.connect_activate(move |entry| {
            let text = entry.text().to_string();
            if !text.trim().is_empty() {
                on_accept(text);
                dialog.close();
            }
        });
    }
    dialog.present();
    entry.grab_focus();
}

fn error_dialog(parent: &gtk::ApplicationWindow, message: &str) {
    let dialog = gtk::AlertDialog::builder()
        .message(message)
        .buttons(["OK"])
        .build();
    dialog.show(Some(parent));
}
