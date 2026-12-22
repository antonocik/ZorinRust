//! GTK4 helpers shared by the ZorinRust windows: one theme for every window,
//! icon lookup with a text fallback, a sparkline and small widget builders.

use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;
use zr_core::config::Config;
use zr_core::desktop::DesktopEntry;
use zr_core::exec::{self, ExecContext};
use zr_core::theme::{self, Palette};
use zr_core::{fmt, xdg};

pub fn config() -> Config {
    Config::load(&xdg::config_file())
}

/// Load the stylesheet for the configured style into the default display.
pub fn install_css() -> &'static Palette {
    let config = config();
    let palette = theme::preset(&config.style);
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    if let Some(display) = gtk::gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        provider.load_from_data(&theme::css(palette));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    palette
}

/// Run a program detached from this one, so closing the window does not kill it.
pub fn launch(program: &str, args: &[String]) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(program);
    command.args(args);
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::null());
    command.stderr(std::process::Stdio::null());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().map(|_| ())
}

/// Start the program a `.desktop` entry describes.
pub fn launch_desktop_entry(entry: &DesktopEntry) -> std::io::Result<()> {
    let ctx = ExecContext {
        name: Some(&entry.name),
        icon: entry.icon.as_deref(),
        path: entry.path.to_str(),
    };
    let Some(mut command) = exec::expand(&entry.exec, &ctx) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the .desktop entry has no executable command",
        ));
    };
    if entry.terminal {
        command = exec::in_terminal(command, &exec::default_terminal());
    }
    launch(&command.program, &command.args)
}

/// Open a file or folder with the desktop's default handler.
pub fn open_path(path: &Path) -> std::io::Result<()> {
    launch("xdg-open", &[path.to_string_lossy().to_string()])
}

/// An icon from the theme, or a dot so nothing is invisible.
pub fn icon(name: &str, size: i32) -> gtk::Widget {
    let display = gtk::gdk::Display::default();
    let known = display
        .map(|d| gtk::IconTheme::for_display(&d).has_icon(name))
        .unwrap_or(false);
    if known {
        let image = gtk::Image::from_icon_name(name);
        image.set_pixel_size(size);
        image.upcast()
    } else {
        let label = gtk::Label::new(Some("•"));
        label.add_css_class("zr-dim");
        label.upcast()
    }
}

/// Icon for a file from its MIME type, or a folder icon.
pub fn file_icon(path: &Path, is_dir: bool) -> gtk::Widget {
    if is_dir {
        return icon("folder-symbolic", 20);
    }
    let (content_type, _) = gtk::gio::content_type_guess(Some(path), &[]);
    let gicon = gtk::gio::content_type_get_icon(&content_type);
    let image = gtk::Image::from_gicon(&gicon);
    image.set_pixel_size(20);
    image.upcast()
}

/// `2026-12-22 14:05` in local time.
pub fn format_mtime(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut tm);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    if !class.is_empty() {
        label.add_css_class(class);
    }
    label
}

/// Icon for an application, or its initial when the theme lacks the icon.
pub fn app_icon(display_name: &str, icon_name: Option<&str>, size: i32) -> gtk::Widget {
    let display = gtk::gdk::Display::default();
    let known = icon_name
        .map(|name| {
            display
                .as_ref()
                .map(|d| gtk::IconTheme::for_display(d).has_icon(name))
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if let (true, Some(name)) = (known, icon_name) {
        let image = gtk::Image::from_icon_name(name);
        image.set_pixel_size(size);
        return image.upcast();
    }
    let initial = display_name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    let badge = gtk::Label::new(Some(&initial));
    badge.add_css_class("zr-app-badge");
    badge.set_size_request(size, size);
    badge.upcast()
}

pub fn icon_button(icon_name: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::builder().has_frame(false).build();
    button.set_child(Some(&icon(icon_name, 16)));
    button.set_tooltip_text(Some(tooltip));
    button
}

pub fn text_button(text: &str, class: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    if !class.is_empty() {
        button.add_css_class(class);
    }
    button
}

pub fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .child(child)
        .build()
}

pub fn window(
    app: &gtk::Application,
    title: &str,
    width: i32,
    height: i32,
) -> gtk::ApplicationWindow {
    gtk::ApplicationWindow::builder()
        .application(app)
        .title(title)
        .default_width(width)
        .default_height(height)
        .build()
}

fn local_tm() -> libc::tm {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now, &mut tm);
    }
    tm
}

/// `(hour, minute, second)` in local time.
pub fn local_time() -> (u32, u32, u32) {
    let tm = local_tm();
    (tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32)
}

/// Local date as `Monday 22 December`.
pub fn local_date() -> String {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let tm = local_tm();
    let day = DAYS
        .get(tm.tm_wday.clamp(0, 6) as usize)
        .copied()
        .unwrap_or("");
    let month = MONTHS
        .get(tm.tm_mon.clamp(0, 11) as usize)
        .copied()
        .unwrap_or("");
    format!("{day} {} {month}", tm.tm_mday)
}

pub fn now_text(format: &str) -> String {
    let (h, m, s) = local_time();
    fmt::clock((h * 3600 + m * 60 + s) as u64, format)
}

fn parse_hex(color: &str) -> (f64, f64, f64) {
    let hex = color.trim_start_matches('#');
    let parse = |range: std::ops::Range<usize>| -> f64 {
        u8::from_str_radix(hex.get(range).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    (parse(0..2), parse(2..4), parse(4..6))
}

/// A rolling line graph for the bar and the performance page.
#[derive(Clone)]
pub struct Sparkline {
    pub area: gtk::DrawingArea,
    values: Rc<RefCell<VecDeque<f64>>>,
}

impl Sparkline {
    pub fn new(width: i32, height: i32, color: &'static str, capacity: usize) -> Self {
        let values: Rc<RefCell<VecDeque<f64>>> = Rc::new(RefCell::new(VecDeque::new()));
        let area = gtk::DrawingArea::builder()
            .content_width(width)
            .content_height(height)
            .build();
        let draw_values = values.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let (r, g, b) = parse_hex(color);
            cr.set_source_rgba(r, g, b, 0.15);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();

            let values = draw_values.borrow();
            if values.len() < 2 {
                return;
            }
            let step = w as f64 / (capacity.max(2) - 1) as f64;
            let offset = (capacity.max(2) - values.len()) as f64 * step;
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(1.5);
            for (i, value) in values.iter().enumerate() {
                let x = offset + i as f64 * step;
                let y = h as f64 - (value.clamp(0.0, 100.0) / 100.0 * h as f64);
                if i == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            let _ = cr.stroke();
        });
        Self { area, values }
    }

    /// Let the graph take the width its container offers instead of a fixed one.
    pub fn expanding(self) -> Self {
        self.area.set_hexpand(true);
        self.area.set_content_width(1);
        self
    }

    pub fn push(&self, value: f64) {
        let mut values = self.values.borrow_mut();
        values.push_back(value);
        while values.len() > 120 {
            values.pop_front();
        }
        drop(values);
        self.area.queue_draw();
    }

    pub fn last(&self) -> f64 {
        self.values.borrow().back().copied().unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colours_are_parsed() {
        let (r, g, b) = parse_hex("#ff8000");
        assert!((r - 1.0).abs() < 0.01);
        assert!((g - 0.502).abs() < 0.01);
        assert!(b.abs() < 0.01);
    }

    #[test]
    fn clock_text_follows_the_format() {
        let text = now_text("%H:%M");
        assert_eq!(text.len(), 5);
        assert!(text.contains(':'));
    }

    #[test]
    fn date_text_has_a_space() {
        assert!(local_date().contains(' '));
    }
}
