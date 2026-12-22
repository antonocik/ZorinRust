//! `zr-launcher` — Alt+Space search.
//!
//! One entry, applications ranked by the shared fuzzy matcher and files found
//! in the background. `text:word` searches inside files, `app:name` limits the
//! results to applications, exactly like WinRust's `rust-search`.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use zr_core::desktop::{self, DesktopEntry};
use zr_core::search::{self, FileHit, FileSearchOptions};

type SearchResults = Receiver<(u64, Vec<FileHit>)>;
use zr_core::{fmt, xdg};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.Launcher";

#[derive(Clone)]
enum Action {
    Launch(DesktopEntry),
    Open(PathBuf),
}

struct State {
    entries: Vec<DesktopEntry>,
    actions: RefCell<Vec<Action>>,
    files: RefCell<Vec<FileHit>>,
    generation: Cell<u64>,
    cancel: RefCell<std::sync::Arc<AtomicBool>>,
    results: RefCell<Option<SearchResults>>,
    list: gtk::ListBox,
    status: gtk::Label,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        ui::install_css();
    });
    app.connect_activate(build);
    app.run()
}

fn build(app: &gtk::Application) {
    let config = ui::config();
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("ZorinRust search")
        .default_width(640)
        .default_height(440)
        .decorated(false)
        .build();

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("zr-panel");
    root.set_margin_top(6);
    root.set_margin_bottom(6);
    root.set_margin_start(6);
    root.set_margin_end(6);

    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Search applications and files…"));
    root.append(&entry);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("zr-results");
    root.append(&ui::scrolled(&list));

    let status = ui::label("", "zr-dim");
    status.set_halign(gtk::Align::Start);
    root.append(&status);

    window.set_child(Some(&root));

    let state = Rc::new(State {
        entries: desktop::scan(&xdg::desktop_dirs()),
        actions: RefCell::new(Vec::new()),
        files: RefCell::new(Vec::new()),
        generation: Cell::new(0),
        cancel: RefCell::new(std::sync::Arc::new(AtomicBool::new(false))),
        results: RefCell::new(None),
        list: list.clone(),
        status: status.clone(),
    });

    // Applications are ranked on every keystroke; files arrive later.
    {
        let state = state.clone();
        let options = config.search_options();
        entry.connect_search_changed(move |entry| {
            let query = entry.text().to_string();
            start_query(&state, &query, &options);
        });
    }

    {
        let state = state.clone();
        let window = window.clone();
        entry.connect_activate(move |_| {
            activate_selected(&state, &window);
        });
    }

    // Arrow keys move the selection, Escape closes.
    let key_controller = gtk::EventControllerKey::new();
    {
        let state = state.clone();
        let window = window.clone();
        let entry = entry.clone();
        key_controller.connect_key_pressed(move |_, key, _, _| match key {
            gtk::gdk::Key::Escape => {
                window.close();
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Down => {
                move_selection(&state.list, 1);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Up => {
                move_selection(&state.list, -1);
                glib::Propagation::Stop
            }
            _ => {
                let _ = &entry;
                glib::Propagation::Proceed
            }
        });
    }
    window.add_controller(key_controller);

    {
        let state = state.clone();
        list.connect_row_activated(move |_, row| {
            let index = row.index();
            run_action(&state, index);
        });
    }

    // Poll the worker once per 80 ms; cheap and avoids cross-thread GTK calls.
    {
        let state = state.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let incoming = state
                .results
                .borrow()
                .as_ref()
                .and_then(|rx| rx.try_recv().ok());
            if let Some((generation, hits)) = incoming {
                if generation == state.generation.get() {
                    *state.files.borrow_mut() = hits;
                    render(&state);
                }
            }
            glib::ControlFlow::Continue
        });
    }

    start_query(&state, "", &config.search_options());
    window.present();
    entry.grab_focus();
}

fn start_query(state: &Rc<State>, query: &str, options: &FileSearchOptions) {
    state.generation.set(state.generation.get() + 1);
    let generation = state.generation.get();
    state.cancel.borrow().store(true, Ordering::Relaxed);
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    *state.cancel.borrow_mut() = cancel.clone();
    *state.files.borrow_mut() = Vec::new();

    let (prefix, term) = search::split_prefix(query);
    let apps_only = prefix == Some("app");
    let content = prefix == Some("text") || options.content;

    let mut app_hits: Vec<(usize, i32)> = Vec::new();
    if !apps_only || prefix.is_some() {
        app_hits = search::rank_apps(&state.entries, term, 8);
    }
    let mut actions = Vec::new();
    while let Some(child) = state.list.first_child() {
        state.list.remove(&child);
    }
    for (index, _score) in &app_hits {
        let entry = state.entries[*index].clone();
        append_app_row(&state.list, &entry);
        actions.push(Action::Launch(entry));
    }

    if term.len() >= 2 && !apps_only {
        let options = FileSearchOptions {
            content,
            ..options.clone()
        };
        let term = term.to_string();
        let (tx, rx) = mpsc::channel();
        *state.results.borrow_mut() = Some(rx);
        std::thread::spawn(move || {
            let hits = search::search_files(&term, &options, &cancel);
            let _ = tx.send((generation, hits));
        });
    } else {
        *state.results.borrow_mut() = None;
    }

    *state.actions.borrow_mut() = actions;
    render(state);
    if let Some(first) = state.list.row_at_index(0) {
        state.list.select_row(Some(&first));
    }
}

fn append_app_row(list: &gtk::ListBox, entry: &DesktopEntry) {
    let row = gtk::ListBoxRow::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.set_margin_top(6);
    content.set_margin_bottom(6);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.append(&ui::app_icon(&entry.name, entry.icon.as_deref(), 24));
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    texts.append(&ui::label(&entry.name, ""));
    if let Some(comment) = &entry.comment {
        texts.append(&ui::label(comment, "zr-subtitle"));
    }
    content.append(&texts);
    row.set_child(Some(&content));
    list.append(&row);
}

fn append_file_row(list: &gtk::ListBox, hit: &FileHit) {
    let row = gtk::ListBoxRow::new();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.set_margin_top(4);
    content.set_margin_bottom(4);
    content.set_margin_start(8);
    content.set_margin_end(8);
    content.append(&ui::icon("text-x-generic", 20));
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let name = hit
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| hit.path.to_string_lossy().to_string());
    texts.append(&ui::label(&name, ""));
    let parent = hit
        .path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    texts.append(&ui::label(
        &format!("{parent} · {}", fmt::bytes(hit.size)),
        "zr-subtitle",
    ));
    content.append(&texts);
    row.set_child(Some(&content));
    list.append(&row);
}

fn render(state: &Rc<State>) {
    let selected = state.list.selected_row().map(|row| row.index());
    let files = state.files.borrow().clone();
    for hit in &files {
        append_file_row(&state.list, hit);
        state
            .actions
            .borrow_mut()
            .push(Action::Open(hit.path.clone()));
    }
    let total = state.actions.borrow().len();
    let apps = total.saturating_sub(files.len());
    state
        .status
        .set_text(&format!("{apps} applications · {} files", files.len()));
    if let Some(index) = selected {
        if let Some(row) = state.list.row_at_index(index) {
            state.list.select_row(Some(&row));
        }
    }
}

fn move_selection(list: &gtk::ListBox, delta: i32) {
    let current = list.selected_row().map(|row| row.index()).unwrap_or(0);
    let target = (current + delta).max(0);
    if let Some(row) = list.row_at_index(target) {
        list.select_row(Some(&row));
    }
}

fn activate_selected(state: &Rc<State>, window: &gtk::ApplicationWindow) {
    let index = state
        .list
        .selected_row()
        .map(|row| row.index())
        .unwrap_or(0);
    if run_action(state, index) {
        window.close();
    }
}

fn run_action(state: &Rc<State>, index: i32) -> bool {
    if index < 0 {
        return false;
    }
    let action = state.actions.borrow().get(index as usize).cloned();
    match action {
        Some(Action::Launch(entry)) => match ui::launch_desktop_entry(&entry) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("zr-launcher: cannot start {}: {error}", entry.name);
                false
            }
        },
        Some(Action::Open(path)) => match ui::open_path(&path) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("zr-launcher: cannot open {}: {error}", path.display());
                false
            }
        },
        None => false,
    }
}
