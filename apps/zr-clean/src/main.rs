//! `zr-clean` — the disk cleaner.
//!
//! Measures known junk locations first, shows what each one costs, and only
//! deletes inside allow-listed roots. "Dry run" is on by default, so the first
//! press reports what would go without touching anything.

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use zr_core::clean::{self, Item, Risk, Rule};
use zr_core::{fmt, xdg};
use zr_ui as ui;

const APP_ID: &str = "org.zorinrust.Cleaner";

struct Cleaner {
    window: gtk::ApplicationWindow,
    list: gtk::ListBox,
    status: gtk::Label,
    dry_run: gtk::Switch,
    include_system: gtk::Switch,
    rules: Vec<Rule>,
    items: Rc<RefCell<Vec<Item>>>,
    checks: Rc<RefCell<Vec<(String, gtk::CheckButton)>>>,
    receiver: RefCell<Option<Receiver<Vec<Item>>>>,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        ui::install_css();
    });
    app.connect_activate(|app| {
        let cleaner = Rc::new(build(app));
        cleaner.analyze();
        cleaner.window.present();
    });
    app.run()
}

fn build(app: &gtk::Application) -> Rc<Cleaner> {
    let window = ui::window(app, "Disk cleaner — ZorinRust", 760, 620);

    let header = gtk::HeaderBar::new();
    let analyze = ui::text_button("Analyze", "");
    let clean = ui::text_button("Clean", "zr-primary");
    header.pack_end(&clean);
    header.pack_end(&analyze);
    window.set_titlebar(Some(&header));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_top(10);
    root.set_margin_bottom(10);
    root.set_margin_start(10);
    root.set_margin_end(10);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    root.append(&ui::scrolled(&list));

    let options = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let dry_label = ui::label("Dry run (report only)", "");
    let dry_run = gtk::Switch::new();
    dry_run.set_active(true);
    options.append(&dry_label);
    options.append(&dry_run);
    options.append(&ui::label("   ", ""));
    let system_label = ui::label("Include system locations (needs root)", "");
    let include_system = gtk::Switch::new();
    options.append(&system_label);
    options.append(&include_system);
    root.append(&options);

    let status = ui::label("Measuring…", "zr-dim");
    status.set_halign(gtk::Align::Start);
    root.append(&status);
    window.set_child(Some(&root));

    let mut rules = clean::home_rules(&xdg::home());
    rules.extend(clean::system_rules());

    let cleaner = Cleaner {
        window: window.clone(),
        list: list.clone(),
        status,
        dry_run,
        include_system,
        rules,
        items: Rc::new(RefCell::new(Vec::new())),
        checks: Rc::new(RefCell::new(Vec::new())),
        receiver: RefCell::new(None),
    };

    {
        let cleaner = Rc::new(cleaner);
        {
            let cleaner = cleaner.clone();
            analyze.connect_clicked(move |_| cleaner.analyze());
        }
        {
            let cleaner = cleaner.clone();
            clean.connect_clicked(move |_| cleaner.clean());
        }
        {
            let switch = cleaner.include_system.clone();
            let reacting = cleaner.clone();
            switch.connect_active_notify(move |_| {
                reacting.render();
            });
        }
        {
            let cleaner = cleaner.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
                let incoming = cleaner
                    .receiver
                    .borrow()
                    .as_ref()
                    .and_then(|rx| rx.try_recv().ok());
                if let Some(items) = incoming {
                    *cleaner.items.borrow_mut() = items;
                    cleaner.render();
                }
                glib::ControlFlow::Continue
            });
        }
        cleaner
    }
}

impl Cleaner {
    fn selected_rules(&self) -> Vec<Rule> {
        self.rules.clone()
    }

    fn analyze(&self) {
        self.status.set_text("Measuring…");
        let rules = self.selected_rules();
        let (tx, rx) = mpsc::channel();
        *self.receiver.borrow_mut() = Some(rx);
        std::thread::spawn(move || {
            let items = clean::plan(&rules);
            let _ = tx.send(items);
        });
    }

    fn render(&self) {
        let include_system = self.include_system.is_active();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let items = self.items.borrow();
        let mut total = 0u64;
        let mut visible = 0usize;
        let mut checks = Vec::new();
        for item in items.iter() {
            if item.risk == Risk::NeedsRoot && !include_system {
                continue;
            }
            total += item.bytes;
            visible += 1;
            let row = gtk::ListBoxRow::new();
            row.set_activatable(false);
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            content.set_margin_top(6);
            content.set_margin_bottom(6);
            content.set_margin_start(6);
            content.set_margin_end(6);

            let check = gtk::CheckButton::new();
            check.set_active(item.bytes > 0);
            check.set_sensitive(item.bytes > 0);
            content.append(&check);
            checks.push((item.rule.clone(), check));

            let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
            texts.append(&ui::label(&item.title, ""));
            texts.append(&ui::label(
                &format!("{} · {}", item.path.display(), item.risk.label()),
                "zr-subtitle",
            ));
            texts.set_hexpand(true);
            content.append(&texts);

            let size = ui::label(&fmt::bytes(item.bytes), "");
            size.set_width_chars(10);
            size.set_halign(gtk::Align::End);
            content.append(&size);
            row.set_child(Some(&content));
            self.list.append(&row);
        }
        self.status.set_text(&format!(
            "{} found across {visible} locations",
            fmt::bytes(total)
        ));
        *self.checks.borrow_mut() = checks;
    }

    fn clean(&self) {
        let dry_run = self.dry_run.is_active();
        let include_system = self.include_system.is_active();
        let enabled: Vec<String> = self
            .checks
            .borrow()
            .iter()
            .filter(|(_, check)| check.is_active())
            .map(|(rule, _)| rule.clone())
            .collect();
        let items: Vec<Item> = self
            .items
            .borrow()
            .iter()
            .filter(|item| item.bytes > 0 && enabled.contains(&item.rule))
            .filter(|item| item.risk != Risk::NeedsRoot || include_system)
            .cloned()
            .collect();
        if items.is_empty() {
            self.status.set_text("Nothing to clean.");
            return;
        }
        let total: u64 = items.iter().map(|i| i.bytes).sum();
        let dialog = gtk::AlertDialog::builder()
            .message(if dry_run {
                format!("Dry run: would free {}", fmt::bytes(total))
            } else {
                format!("Delete {} of cached files?", fmt::bytes(total))
            })
            .detail(if dry_run {
                "Nothing will be deleted. Turn off Dry run to actually clean."
            } else {
                "Only caches, trash and old logs are touched. Your documents are never deleted."
            })
            .buttons(["Cancel", if dry_run { "Report" } else { "Clean" }])
            .cancel_button(0)
            .default_button(0)
            .build();

        let parent = self.window.clone();
        let status = self.status.clone();
        let home = xdg::home();
        dialog.choose(
            Some(&parent),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if result.ok() != Some(1) {
                    return;
                }
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let outcomes = clean::apply(&items, &home, include_system, dry_run);
                    let _ = tx.send(outcomes);
                });
                let status = status.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    let incoming = rx.try_recv().ok();
                    match incoming {
                        Some(outcomes) => {
                            let freed: u64 = outcomes.iter().map(|o| o.removed_bytes).sum();
                            let errors = outcomes.iter().filter(|o| o.error.is_some()).count();
                            status.set_text(&format!(
                                "{}{} freed{}",
                                if dry_run { "Dry run: " } else { "" },
                                fmt::bytes(freed),
                                if errors > 0 {
                                    format!(" · {errors} locations skipped")
                                } else {
                                    String::new()
                                }
                            ));
                            glib::ControlFlow::Break
                        }
                        None => glib::ControlFlow::Continue,
                    }
                });
            },
        );
    }
}
