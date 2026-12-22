//! `zr-taskmgr` — the task manager.
//!
//! Two pages: a live process list with end/force-quit, and a performance page
//! with CPU, memory and load graphs. Reads `/proc` directly, like WinRust's
//! `rtaskmgr-win32` reads the Windows performance counters.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use zr_core::{fmt, proc};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.TaskManager";
const MAX_ROWS: usize = 80;

struct TaskManager {
    window: gtk::ApplicationWindow,
    list: gtk::ListBox,
    filter: gtk::SearchEntry,
    status: gtk::Label,
    processes: RefCell<Vec<proc::Process>>,
    previous: RefCell<proc::CpuTimes>,
    previous_ticks: RefCell<std::collections::HashMap<i32, u64>>,
    delta_total: std::cell::Cell<u64>,
    cores: std::cell::Cell<usize>,
    cpu_graph: ui::Sparkline,
    mem_graph: ui::Sparkline,
    load_graph: ui::Sparkline,
    cpu_value: gtk::Label,
    mem_value: gtk::Label,
    load_value: gtk::Label,
    info: gtk::Label,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        ui::install_css();
    });
    app.connect_activate(|app| {
        let manager = Rc::new(build(app));
        manager.refresh();
        start_refresh(&manager);
        manager.window.present();
    });
    app.run()
}

fn build(app: &gtk::Application) -> Rc<TaskManager> {
    let window = ui::window(app, "Task Manager — ZorinRust", 900, 620);

    let header = gtk::HeaderBar::new();
    let end = ui::text_button("End task", "");
    let force = ui::text_button("Force quit", "");
    header.pack_end(&end);
    header.pack_end(&force);
    window.set_titlebar(Some(&header));

    let notebook = gtk::Notebook::new();

    // Processes page.
    let processes = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let filter = gtk::SearchEntry::new();
    filter.set_placeholder_text(Some("Filter by name, command or pid"));
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    let status = ui::label("", "zr-dim");
    status.set_halign(gtk::Align::Start);
    status.set_margin_start(8);
    processes.append(&filter);
    processes.append(&ui::scrolled(&list));
    processes.append(&status);
    notebook.append_page(&processes, Some(&gtk::Label::new(Some("Processes"))));

    // Performance page.
    let performance = gtk::Box::new(gtk::Orientation::Vertical, 10);
    performance.set_margin_top(12);
    performance.set_margin_bottom(12);
    performance.set_margin_start(12);
    performance.set_margin_end(12);
    let palette = ui::install_css();
    let cpu_graph = ui::Sparkline::new(560, 90, palette.accent, 60).expanding();
    let mem_graph = ui::Sparkline::new(560, 70, palette.accent_fg, 60).expanding();
    let load_graph = ui::Sparkline::new(560, 50, "#c9a227", 60).expanding();
    let cpu_value = ui::label("CPU —", "zr-title");
    let mem_value = ui::label("Memory —", "zr-title");
    let load_value = ui::label("Load —", "zr-title");
    let info = ui::label("", "zr-dim");
    for (title, graph) in [
        (&cpu_value, &cpu_graph),
        (&mem_value, &mem_graph),
        (&load_value, &load_graph),
    ] {
        performance.append(title);
        performance.append(&graph.area);
    }
    performance.append(&info);
    notebook.append_page(&performance, Some(&gtk::Label::new(Some("Performance"))));

    window.set_child(Some(&notebook));

    let manager = TaskManager {
        window: window.clone(),
        list: list.clone(),
        filter: filter.clone(),
        status,
        processes: RefCell::new(Vec::new()),
        previous: RefCell::new(proc::cpu_times()),
        previous_ticks: RefCell::new(std::collections::HashMap::new()),
        delta_total: std::cell::Cell::new(1),
        cores: std::cell::Cell::new(1),
        cpu_graph,
        mem_graph,
        load_graph,
        cpu_value,
        mem_value,
        load_value,
        info,
    };

    {
        let manager = Rc::new(manager);
        {
            let manager = manager.clone();
            end.connect_clicked(move |_| manager.end_selected(libc_sigterm()));
        }
        {
            let manager = manager.clone();
            force.connect_clicked(move |_| manager.end_selected(libc_sigkill()));
        }
        {
            let manager = manager.clone();
            filter.connect_search_changed(move |_| manager.render());
        }
        manager
    }
}

fn libc_sigterm() -> i32 {
    15
}

fn libc_sigkill() -> i32 {
    9
}

fn start_refresh(manager: &Rc<TaskManager>) {
    let manager = manager.clone();
    glib::timeout_add_seconds_local(2, move || {
        manager.refresh();
        glib::ControlFlow::Continue
    });
}

impl TaskManager {
    fn refresh(&self) {
        let current = proc::cpu_times();
        let previous = *self.previous.borrow();
        let cpu = proc::cpu_percent(&previous, &current);
        let delta_total = current.total().saturating_sub(previous.total());
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        *self.previous.borrow_mut() = current;

        self.delta_total.set(delta_total.max(1));
        self.cores.set(cores);
        let processes = proc::list_processes(Path::new("/proc"));
        *self.processes.borrow_mut() = processes;

        let mem = proc::meminfo();
        let load = proc::loadavg();
        let uptime = proc::uptime_secs();

        self.cpu_value
            .set_text(&format!("CPU — {}", fmt::percent(cpu)));
        self.mem_value.set_text(&format!(
            "Memory — {} of {} ({})",
            fmt::bytes(mem.used_kb() * 1024),
            fmt::bytes(mem.total_kb * 1024),
            fmt::percent(mem.used_percent())
        ));
        self.load_value.set_text(&format!(
            "Load — {:.2} {:.2} {:.2} on {cores} cores",
            load.one, load.five, load.fifteen
        ));
        self.info.set_text(&format!(
            "Up {}{}",
            fmt::duration(uptime),
            if mem.swap_total_kb > 0 {
                format!(
                    " · swap {} of {}",
                    fmt::bytes(mem.swap_used_kb() * 1024),
                    fmt::bytes(mem.swap_total_kb * 1024)
                )
            } else {
                String::new()
            }
        ));
        self.cpu_graph.push(cpu);
        self.mem_graph.push(mem.used_percent());
        self.load_graph
            .push((load.one / cores as f64 * 100.0).clamp(0.0, 100.0));

        self.render();

        let mut previous_ticks = self.previous_ticks.borrow_mut();
        previous_ticks.clear();
        for process in self.processes.borrow().iter() {
            previous_ticks.insert(process.pid, process.cpu_ticks);
        }
    }

    fn cpu_share(&self, process: &proc::Process, delta_total: u64, cores: usize) -> f64 {
        let previous = self
            .previous_ticks
            .borrow()
            .get(&process.pid)
            .copied()
            .unwrap_or(process.cpu_ticks);
        proc::process_cpu_percent(previous, process.cpu_ticks, delta_total, cores)
    }

    fn render(&self) {
        let selected = self.selected_pid();
        let filter = self.filter.text().to_lowercase();
        let delta_total = self.delta_total.get();
        let cores = self.cores.get();

        let mut rows: Vec<(f64, proc::Process)> = self
            .processes
            .borrow()
            .iter()
            .filter(|process| {
                filter.is_empty()
                    || process.name.to_lowercase().contains(&filter)
                    || process.cmdline.to_lowercase().contains(&filter)
                    || process.pid.to_string() == filter
            })
            .map(|process| (self.cpu_share(process, delta_total, cores), process.clone()))
            .collect();
        rows.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.1.rss_kb.cmp(&a.1.rss_kb))
        });
        rows.truncate(MAX_ROWS);

        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for (cpu, process) in &rows {
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(&process.pid.to_string());
            let grid = gtk::Grid::builder()
                .column_spacing(12)
                .margin_top(3)
                .margin_bottom(3)
                .margin_start(8)
                .margin_end(8)
                .build();
            let name = ui::label(&process.name, "");
            name.set_halign(gtk::Align::Start);
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_width_chars(28);
            let pid = ui::label(&process.pid.to_string(), "zr-dim");
            pid.set_width_chars(7);
            let threads = ui::label(&process.threads.to_string(), "zr-dim");
            threads.set_width_chars(4);
            let cpu_label = ui::label(&fmt::percent(*cpu), "");
            cpu_label.set_width_chars(6);
            cpu_label.set_halign(gtk::Align::End);
            let memory = ui::label(&fmt::bytes(process.rss_kb * 1024), "");
            memory.set_width_chars(8);
            memory.set_halign(gtk::Align::End);
            grid.attach(&name, 0, 0, 1, 1);
            grid.attach(&pid, 1, 0, 1, 1);
            grid.attach(&threads, 2, 0, 1, 1);
            grid.attach(&cpu_label, 3, 0, 1, 1);
            grid.attach(&memory, 4, 0, 1, 1);
            row.set_child(Some(&grid));
            self.list.append(&row);
            if Some(process.pid) == selected {
                self.list.select_row(Some(&row));
            }
        }
        self.status.set_text(&format!(
            "{} processes · {} shown",
            self.processes.borrow().len(),
            rows.len()
        ));
    }

    fn selected_pid(&self) -> Option<i32> {
        self.list
            .selected_row()
            .and_then(|row| row.widget_name().parse::<i32>().ok())
    }

    fn end_selected(&self, signal: i32) {
        let Some(pid) = self.selected_pid() else {
            return;
        };
        if pid <= 1 || pid == std::process::id() as i32 {
            let dialog = gtk::AlertDialog::builder()
                .message("That process cannot be ended from here.")
                .buttons(["OK"])
                .build();
            dialog.show(Some(&self.window));
            return;
        }
        let name = self
            .processes
            .borrow()
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| pid.to_string());
        let action = if signal == libc_sigkill() {
            "Force quit"
        } else {
            "End task"
        };
        let dialog = gtk::AlertDialog::builder()
            .message(format!("{action}: {name} ({pid})?"))
            .detail(if signal == libc_sigkill() {
                "Unsaved work in this program will be lost."
            } else {
                "The program is asked to close and can still save its work."
            })
            .buttons(["Cancel", action])
            .cancel_button(0)
            .default_button(0)
            .build();
        let parent = self.window.clone();
        let window = parent.clone();
        dialog.choose(
            Some(&parent),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if result.ok() == Some(1) {
                    if let Err(error) = proc::kill(pid, signal) {
                        let failure = gtk::AlertDialog::builder()
                            .message(format!("Cannot end {pid}: {error}"))
                            .buttons(["OK"])
                            .build();
                        failure.show(Some(&window));
                    }
                }
            },
        );
    }
}
