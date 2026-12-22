//! `zr-panel` — the bar.
//!
//! Replaces the stock taskbar the way WinRust's `topbar` does: pinned apps,
//! a clock, live CPU and memory widgets, a settings popover and a power menu.
//! On Wayland it is a layer-shell surface that reserves screen space; without
//! layer-shell it is an undecorated window.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use zr_core::config::{Config, Edge};
use zr_core::desktop::DesktopEntry;
use zr_core::i18n::{t, Lang};
use zr_core::theme::Palette;
use zr_core::{desktop, exec, fmt, proc, theme, xdg};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.Panel";

type Toggle = (fn(&Config) -> bool, fn(&mut Config, bool));

#[derive(Clone, Default)]
struct Handles {
    clock: Rc<RefCell<Option<gtk::Label>>>,
    cpu: Rc<RefCell<Option<gtk::Label>>>,
    mem: Rc<RefCell<Option<gtk::Label>>>,
    cpu_graph: Rc<RefCell<Option<ui::Sparkline>>>,
    mem_graph: Rc<RefCell<Option<ui::Sparkline>>>,
    pinned: Rc<RefCell<Vec<(String, gtk::Button)>>>,
}

#[derive(Clone)]
struct Bar {
    window: gtk::ApplicationWindow,
    lang: Lang,
    config: Rc<RefCell<Config>>,
    entries: Rc<RefCell<Vec<DesktopEntry>>>,
    palette: &'static Palette,
    previous_cpu: Rc<RefCell<proc::CpuTimes>>,
    handles: Handles,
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
    let config = Rc::new(RefCell::new(ui::config()));
    let palette = theme::preset(&config.borrow().style);
    let entries = Rc::new(RefCell::new(desktop::scan(&xdg::desktop_dirs())));

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("ZorinRust bar")
        .build();
    window.set_decorated(false);

    let lang = Lang::parse(&config.borrow().language);
    let bar = Bar {
        window: window.clone(),
        lang,
        config,
        entries,
        palette,
        previous_cpu: Rc::new(RefCell::new(proc::cpu_times())),
        handles: Handles::default(),
    };

    place_window(&window, &bar.config.borrow());
    install_extra_css(palette);
    window.set_child(Some(&bar.bar_widget()));
    start_clock(&bar);
    start_system_widgets(&bar);
    start_running_watch(&bar);
    window.present();
}

fn install_extra_css(palette: &'static Palette) {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&format!(
        r#"
.zr-running {{
  box-shadow: inset 0 -2px 0 {accent};
}}
.zr-clock-button {{
  font-weight: 600;
  padding: 0 10px;
}}
"#,
        accent = palette.accent
    ));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn place_window(window: &gtk::ApplicationWindow, config: &Config) {
    let thickness = config.bar.thickness as i32;
    let edge = config.bar.edge;
    if edge.is_vertical() {
        window.set_default_size(thickness, -1);
        window.set_size_request(thickness, -1);
    } else {
        window.set_default_size(-1, thickness);
        window.set_size_request(-1, thickness);
    }

    #[cfg(feature = "layer-shell")]
    {
        use gtk4_layer_shell::{Edge as LsEdge, Layer, LayerShell};
        let on_wayland = gtk::gdk::Display::default()
            .map(|display| display.type_().name().contains("Wayland"))
            .unwrap_or(false);
        if on_wayland && gtk4_layer_shell::is_supported() {
            window.init_layer_shell();
            window.set_namespace(Some("zr-panel"));
            window.set_layer(Layer::Top);
            let anchor = match edge {
                Edge::Top => LsEdge::Top,
                Edge::Bottom => LsEdge::Bottom,
                Edge::Left => LsEdge::Left,
                Edge::Right => LsEdge::Right,
            };
            window.set_anchor(anchor, true);
            window.set_anchor(LsEdge::Left, edge.is_vertical() || edge == Edge::Bottom);
            window.set_anchor(LsEdge::Right, edge.is_vertical() || edge == Edge::Bottom);
            window.set_anchor(LsEdge::Top, edge.is_vertical() || edge == Edge::Top);
            window.set_anchor(LsEdge::Bottom, edge.is_vertical() || edge == Edge::Top);
            window.set_exclusive_zone(if config.bar.autohide { 0 } else { thickness });
            return;
        }
    }
    window.set_decorated(false);
    // Without layer-shell nothing stretches the window, so size it to the monitor.
    if let Some(display) = gtk::gdk::Display::default() {
        if let Some(monitor) = display
            .monitors()
            .item(0)
            .and_then(|m| m.downcast::<gtk::gdk::Monitor>().ok())
        {
            let geometry = monitor.geometry();
            if edge.is_vertical() {
                window.set_default_size(thickness, geometry.height());
            } else {
                window.set_default_size(geometry.width(), thickness);
            }
        }
    }
}

impl Bar {
    fn bar_widget(&self) -> gtk::Widget {
        let config = self.config.borrow().clone();
        let orientation = if config.bar.edge.is_vertical() {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        };

        let start = gtk::Box::new(orientation, 2);
        let center = gtk::Box::new(orientation, 2);
        let end = gtk::Box::new(orientation, 2);
        for part in [&start, &center, &end] {
            part.add_css_class("zr-bar");
        }

        let start_button = ui::icon_button("view-app-grid-symbolic", t(self.lang, "apps"));
        start_button.connect_clicked(|_| {
            let _ = ui::launch("zr-launcher", &[]);
        });
        start.append(&start_button);

        let mut pinned = Vec::new();
        for id in &config.pinned {
            let entry = self.entries.borrow().iter().find(|e| &e.id == id).cloned();
            if let Some(entry) = entry {
                let button = self.app_button(&entry);
                start.append(&button);
                pinned.push((entry.id, button));
            }
        }
        *self.handles.pinned.borrow_mut() = pinned;

        if config.bar.show_clock {
            let clock = gtk::Label::new(Some(&ui::now_text(&config.bar.clock_format)));
            let button = gtk::MenuButton::builder().has_frame(false).build();
            button.set_child(Some(&clock));
            button.add_css_class("zr-pill");
            button.add_css_class("zr-clock-button");
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.5);
            }
            button.set_popover(Some(&self.clock_popover()));
            center.append(&button);
            *self.handles.clock.borrow_mut() = Some(clock);
        }

        if config.bar.show_cpu {
            let label = ui::label("CPU", "zr-widget");
            let graph = ui::Sparkline::new(46, 18, self.palette.accent, 60);
            let group = gtk::Box::new(orientation, 4);
            group.append(&label);
            group.append(&graph.area);
            end.append(&group);
            *self.handles.cpu.borrow_mut() = Some(label);
            *self.handles.cpu_graph.borrow_mut() = Some(graph);
        }

        if config.bar.show_memory {
            let label = ui::label("RAM", "zr-widget");
            let graph = ui::Sparkline::new(46, 18, self.palette.accent_fg, 60);
            let group = gtk::Box::new(orientation, 4);
            group.append(&label);
            group.append(&graph.area);
            end.append(&group);
            *self.handles.mem.borrow_mut() = Some(label);
            *self.handles.mem_graph.borrow_mut() = Some(graph);
        }

        end.append(&self.settings_button());
        if config.bar.show_power {
            end.append(&self.power_button());
        }

        let bar = gtk::CenterBox::new();
        bar.set_start_widget(Some(&start));
        bar.set_center_widget(Some(&center));
        bar.set_end_widget(Some(&end));
        bar.upcast()
    }

    fn app_button(&self, entry: &DesktopEntry) -> gtk::Button {
        let button = gtk::Button::builder().has_frame(false).build();
        button.set_child(Some(&ui::app_icon(&entry.name, entry.icon.as_deref(), 22)));
        button.set_tooltip_text(Some(&entry.name));
        button.add_css_class("zr-pill");
        let entry = entry.clone();
        button.connect_clicked(move |_| {
            if let Err(error) = ui::launch_desktop_entry(&entry) {
                eprintln!("zr-panel: cannot start {}: {error}", entry.name);
            }
        });
        button
    }

    fn clock_popover(&self) -> gtk::Popover {
        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.add_css_class("zr-panel");
        content.append(&ui::label(&ui::local_date(), "zr-title"));
        content.append(&ui::label(&ui::now_text("%H:%M:%S"), "zr-dim"));
        let calendar = gtk::Calendar::new();
        calendar.set_show_heading(false);
        content.append(&calendar);
        popover.set_child(Some(&content));
        popover
    }

    fn settings_button(&self) -> gtk::MenuButton {
        let button = gtk::MenuButton::builder()
            .has_frame(false)
            .icon_name("emblem-system-symbolic")
            .build();
        button.set_tooltip_text(Some(t(self.lang, "bar_settings")));
        button.add_css_class("zr-pill");
        button.set_popover(Some(&self.settings_popover()));
        button
    }

    fn settings_popover(&self) -> gtk::Popover {
        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.add_css_class("zr-panel");
        content.set_size_request(280, -1);
        content.append(&ui::label(t(self.lang, "bar_settings"), "zr-title"));

        content.append(&ui::label(t(self.lang, "style"), "zr-dim"));
        let styles = gtk::DropDown::from_strings(
            &theme::style_names()
                .iter()
                .map(|(_, label)| *label)
                .collect::<Vec<_>>(),
        );
        let names: Vec<&str> = theme::style_names().iter().map(|(name, _)| *name).collect();
        if let Some(index) = names.iter().position(|n| *n == self.config.borrow().style) {
            styles.set_selected(index as u32);
        }
        let bar = self.clone();
        styles.connect_selected_notify(move |dropdown| {
            let names: Vec<&str> = theme::style_names().iter().map(|(name, _)| *name).collect();
            if let Some(name) = names.get(dropdown.selected() as usize) {
                let name = name.to_string();
                bar.update_config(move |config| config.style = name);
            }
        });
        content.append(&styles);

        content.append(&ui::label(t(self.lang, "edge"), "zr-dim"));
        let edges = gtk::DropDown::from_strings(&[
            t(self.lang, "edge_top"),
            t(self.lang, "edge_bottom"),
            t(self.lang, "edge_left"),
            t(self.lang, "edge_right"),
        ]);
        edges.set_selected(match self.config.borrow().bar.edge {
            Edge::Top => 0,
            Edge::Bottom => 1,
            Edge::Left => 2,
            Edge::Right => 3,
        });
        let bar = self.clone();
        edges.connect_selected_notify(move |dropdown| {
            let edge = match dropdown.selected() {
                1 => Edge::Bottom,
                2 => Edge::Left,
                3 => Edge::Right,
                _ => Edge::Top,
            };
            bar.update_config(move |config| config.bar.edge = edge);
        });
        content.append(&edges);

        let toggles: [(&str, Toggle); 4] = [
            (
                t(self.lang, "show_cpu"),
                (
                    |c: &Config| c.bar.show_cpu,
                    |c: &mut Config, v: bool| c.bar.show_cpu = v,
                ),
            ),
            (
                t(self.lang, "show_memory"),
                (
                    |c: &Config| c.bar.show_memory,
                    |c: &mut Config, v: bool| c.bar.show_memory = v,
                ),
            ),
            (
                t(self.lang, "show_clock"),
                (
                    |c: &Config| c.bar.show_clock,
                    |c: &mut Config, v: bool| c.bar.show_clock = v,
                ),
            ),
            (
                t(self.lang, "autohide"),
                (
                    |c: &Config| c.bar.autohide,
                    |c: &mut Config, v: bool| c.bar.autohide = v,
                ),
            ),
        ];
        for (title, (getter, setter)) in toggles {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.append(&ui::label(title, ""));
            let switch = gtk::Switch::new();
            switch.set_active(getter(&self.config.borrow()));
            switch.set_halign(gtk::Align::End);
            switch.set_hexpand(true);
            let bar = self.clone();
            switch.connect_active_notify(move |switch| {
                let value = switch.is_active();
                bar.update_config(move |config| setter(config, value));
            });
            row.append(&switch);
            content.append(&row);
        }

        let reload = ui::text_button(t(self.lang, "reload_apps"), "");
        let bar = self.clone();
        reload.connect_clicked(move |_| {
            *bar.entries.borrow_mut() = desktop::scan(&xdg::desktop_dirs());
            bar.rebuild();
        });
        content.append(&reload);

        let quit = ui::text_button(t(self.lang, "quit_app"), "");
        quit.connect_clicked(|_| std::process::exit(0));
        content.append(&quit);

        popover.set_child(Some(&content));
        popover
    }

    fn power_button(&self) -> gtk::MenuButton {
        let button = gtk::MenuButton::builder()
            .has_frame(false)
            .icon_name("system-shutdown-symbolic")
            .build();
        button.set_tooltip_text(Some(t(self.lang, "power")));
        button.add_css_class("zr-pill");

        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.add_css_class("zr-panel");
        let actions: [(&str, [&str; 2], bool); 5] = [
            ("Lock", ["loginctl", "lock-session"], false),
            (
                t(self.lang, "log_out"),
                ["gnome-session-quit", "--logout"],
                true,
            ),
            (t(self.lang, "suspend"), ["systemctl", "suspend"], false),
            (t(self.lang, "restart"), ["systemctl", "reboot"], true),
            (t(self.lang, "power_off"), ["systemctl", "poweroff"], true),
        ];
        for (label, command, confirm) in actions {
            let button = gtk::Button::with_label(label);
            button.add_css_class("flat");
            let window = self.window.clone();
            button.connect_clicked(move |_| {
                if confirm {
                    ask_confirm(&window, label, command);
                } else {
                    run_command(&command);
                }
            });
            content.append(&button);
        }
        popover.set_child(Some(&content));
        button.set_popover(Some(&popover));
        button
    }

    fn update_config(&self, change: impl FnOnce(&mut Config)) {
        let edge_before = self.config.borrow().bar.edge;
        {
            let mut config = self.config.borrow_mut();
            change(&mut config);
            if let Err(error) = config.save(&xdg::config_file()) {
                eprintln!("zr-panel: cannot save settings: {error}");
            }
        }
        if self.config.borrow().bar.edge != edge_before {
            place_window(&self.window, &self.config.borrow());
        }
        ui::install_css();
        install_extra_css(self.palette);
        self.rebuild();
    }

    fn rebuild(&self) {
        self.window.set_child(Some(&self.bar_widget()));
    }
}

fn run_command(parts: &[&str]) {
    if parts.is_empty() {
        return;
    }
    let args: Vec<String> = parts[1..].iter().map(|s| s.to_string()).collect();
    if let Err(error) = ui::launch(parts[0], &args) {
        eprintln!("zr-panel: cannot run {}: {error}", parts[0]);
    }
}

fn ask_confirm(window: &gtk::ApplicationWindow, action: &str, command: [&str; 2]) {
    let dialog = gtk::AlertDialog::builder()
        .message(format!("{action} now?"))
        .detail("Open windows will be closed.")
        .buttons(["Cancel", action])
        .cancel_button(0)
        .default_button(0)
        .build();
    let program = command[0].to_string();
    let argument = command[1].to_string();
    dialog.choose(
        Some(window),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            if result.ok() == Some(1) {
                let _ = ui::launch(&program, std::slice::from_ref(&argument));
            }
        },
    );
}

fn start_clock(bar: &Bar) {
    let bar = bar.clone();
    glib::timeout_add_seconds_local(1, move || {
        let format = bar.config.borrow().bar.clock_format.clone();
        if let Some(label) = bar.handles.clock.borrow().as_ref() {
            label.set_text(&ui::now_text(&format));
        }
        glib::ControlFlow::Continue
    });
}

fn start_system_widgets(bar: &Bar) {
    let bar = bar.clone();
    glib::timeout_add_seconds_local(2, move || {
        let current = proc::cpu_times();
        let percent = proc::cpu_percent(&bar.previous_cpu.borrow(), &current);
        *bar.previous_cpu.borrow_mut() = current;
        if let Some(label) = bar.handles.cpu.borrow().as_ref() {
            label.set_text(&format!("CPU {}", fmt::percent(percent)));
        }
        if let Some(graph) = bar.handles.cpu_graph.borrow().as_ref() {
            graph.push(percent);
        }

        let mem = proc::meminfo();
        if let Some(label) = bar.handles.mem.borrow().as_ref() {
            label.set_text(&format!("RAM {}", fmt::percent(mem.used_percent())));
        }
        if let Some(graph) = bar.handles.mem_graph.borrow().as_ref() {
            graph.push(mem.used_percent());
        }
        glib::ControlFlow::Continue
    });
}

/// A marker under pinned apps that are running, refreshed from `/proc`.
fn start_running_watch(bar: &Bar) {
    let bar = bar.clone();
    glib::timeout_add_seconds_local(3, move || {
        let running: Vec<String> = proc::list_processes(Path::new("/proc"))
            .into_iter()
            .map(|process| {
                process
                    .cmdline
                    .split_whitespace()
                    .next()
                    .map(|program| {
                        Path::new(program)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    })
                    .unwrap_or_default()
            })
            .collect();

        let entries = bar.entries.borrow();
        for (id, button) in bar.handles.pinned.borrow().iter() {
            let Some(entry) = entries.iter().find(|e| &e.id == id) else {
                continue;
            };
            let Some(command) = exec::expand(&entry.exec, &exec::ExecContext::default()) else {
                continue;
            };
            let program = Path::new(&command.program)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if running.contains(&program) {
                button.add_css_class("zr-running");
            } else {
                button.remove_css_class("zr-running");
            }
        }
        glib::ControlFlow::Continue
    });
}
