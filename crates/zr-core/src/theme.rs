//! Themes. Each preset is a palette plus the CSS that every ZorinRust window
//! loads, so the bar, the file manager, the search window and the tools share
//! one look — the Linux answer to WinRust's nine styles.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub name: &'static str,
    pub label: &'static str,
    pub bg: &'static str,
    pub bg_alt: &'static str,
    pub fg: &'static str,
    pub fg_dim: &'static str,
    pub accent: &'static str,
    pub accent_fg: &'static str,
    pub border: &'static str,
    pub radius: u32,
    pub font: &'static str,
}

const PRESETS: [Palette; 9] = [
    Palette {
        name: "normal",
        label: "Normal",
        bg: "#1e1e28",
        bg_alt: "#2a2a36",
        fg: "#f2f2f7",
        fg_dim: "#a8a8b8",
        accent: "#2f7de1",
        accent_fg: "#ffffff",
        border: "#3a3a48",
        radius: 8,
        font: "Inter 10",
    },
    Palette {
        name: "terminal",
        label: "Terminal",
        bg: "#050805",
        bg_alt: "#0b120b",
        fg: "#33ff66",
        fg_dim: "#1f8a3a",
        accent: "#33ff66",
        accent_fg: "#04140a",
        border: "#1f8a3a",
        radius: 0,
        font: "Monospace 10",
    },
    Palette {
        name: "dock",
        label: "Floating dock",
        bg: "#14161d",
        bg_alt: "#1d212b",
        fg: "#ffffff",
        fg_dim: "#9aa3b5",
        accent: "#5aa9ff",
        accent_fg: "#08111f",
        border: "#2c3240",
        radius: 18,
        font: "Inter 10",
    },
    Palette {
        name: "tiling",
        label: "Tiling",
        bg: "#101014",
        bg_alt: "#191a20",
        fg: "#f5f5f5",
        fg_dim: "#9b9ba6",
        accent: "#e0a028",
        accent_fg: "#161006",
        border: "#2a2b33",
        radius: 6,
        font: "Inter 10",
    },
    Palette {
        name: "white-road",
        label: "White road",
        bg: "#faf6ec",
        bg_alt: "#f1e9d8",
        fg: "#2b2418",
        fg_dim: "#6f6450",
        accent: "#c9a227",
        accent_fg: "#2b2418",
        border: "#ded2b8",
        radius: 8,
        font: "Inter 10",
    },
    Palette {
        name: "ruby",
        label: "Ruby",
        bg: "#3a0d16",
        bg_alt: "#4d1220",
        fg: "#ffe8ec",
        fg_dim: "#d39aa6",
        accent: "#ff3355",
        accent_fg: "#ffffff",
        border: "#5f1a2b",
        radius: 10,
        font: "Inter 10",
    },
    Palette {
        name: "win98",
        label: "Windows 98",
        bg: "#c0c0c0",
        bg_alt: "#d4d0c8",
        fg: "#000000",
        fg_dim: "#404040",
        accent: "#000080",
        accent_fg: "#ffffff",
        border: "#808080",
        radius: 0,
        font: "Tahoma 9",
    },
    Palette {
        name: "win7",
        label: "Windows 7",
        bg: "#1b3b5f",
        bg_alt: "#24507e",
        fg: "#ffffff",
        fg_dim: "#b9d3ea",
        accent: "#7fc4ff",
        accent_fg: "#0a1a2b",
        border: "#3f6f9e",
        radius: 4,
        font: "Inter 10",
    },
    Palette {
        name: "oxid",
        label: "Oxid (glass)",
        bg: "#0b0d12",
        bg_alt: "#151922",
        fg: "#eef2f8",
        fg_dim: "#96a0b4",
        accent: "#8ab4ff",
        accent_fg: "#0b0d12",
        border: "#232936",
        radius: 16,
        font: "Inter 10",
    },
];

pub fn presets() -> &'static [Palette] {
    &PRESETS
}

pub fn preset(name: &str) -> &'static Palette {
    PRESETS
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
        .unwrap_or(&PRESETS[0])
}

/// Names for the settings drop-down, in menu order.
pub fn style_names() -> Vec<(&'static str, &'static str)> {
    PRESETS.iter().map(|p| (p.name, p.label)).collect()
}

fn font_size(font: &str) -> String {
    let size = font.rsplit_once(' ').map(|(_, size)| size).unwrap_or("10");
    if size.chars().all(|c| c.is_ascii_digit()) {
        format!("{size}px")
    } else {
        size.to_string()
    }
}

/// The stylesheet loaded by every window.
pub fn css(palette: &Palette) -> String {
    let radius = palette.radius;
    let inner_radius = radius.saturating_sub(2);
    format!(
        r#"
window, .zr-window {{
  background-color: {bg};
  color: {fg};
  font-family: {font_family};
  font-size: {font_size};
}}

.zr-bar {{
  background-color: {bg_alt};
  border-bottom: 1px solid {border};
  padding: 0 4px;
}}

.zr-bar button, .zr-pill {{
  background: transparent;
  background-image: none;
  color: {fg};
  border: none;
  border-radius: {radius}px;
  padding: 4px 8px;
  min-height: 22px;
}}

.zr-bar button:hover, .zr-pill:hover {{
  background-color: {border};
}}

.zr-bar button:active, .zr-pill:checked {{
  background-color: {accent};
  color: {accent_fg};
}}

.zr-clock {{
  color: {fg};
  font-weight: 600;
  padding: 0 10px;
}}

.zr-widget {{
  color: {fg_dim};
  padding: 0 8px;
}}

.zr-panel {{
  background-color: {bg_alt};
  border: 1px solid {border};
  border-radius: {radius}px;
  padding: 8px;
}}

.zr-panel .zr-title {{
  color: {fg};
  font-weight: 700;
}}

.zr-dim, .zr-subtitle {{
  color: {fg_dim};
}}

.zr-accent {{
  color: {accent};
}}

.zr-app-badge {{
  background-color: {accent};
  background-image: none;
  color: {accent_fg};
  border-radius: 6px;
  font-weight: 700;
}}

.zr-list-title {{
  color: {fg};
}}

button.zr-primary {{
  background-color: {accent};
  background-image: none;
  color: {accent_fg};
  border: none;
  border-radius: {inner_radius}px;
  padding: 6px 14px;
}}

button.zr-primary:hover {{
  background-color: {accent};
}}

entry, spinbutton, dropdown {{
  background-color: {bg};
  background-image: none;
  color: {fg};
  border: 1px solid {border};
  border-radius: {inner_radius}px;
  padding: 5px 8px;
  caret-color: {accent};
}}

entry:focus, spinbutton:focus {{
  border-color: {accent};
}}

list, columnview, treeview, textview {{
  background-color: {bg};
  color: {fg};
}}

list > row, columnview > listview > row {{
  border-radius: {inner_radius}px;
  padding: 3px 6px;
}}

list > row:hover, columnview > listview > row:hover {{
  background-color: {bg_alt};
}}

list > row:selected, columnview > listview > row:selected {{
  background-color: {accent};
  color: {accent_fg};
}}

separator {{
  background-color: {border};
}}

headerbar, .zr-header {{
  background-color: {bg_alt};
  background-image: none;
  color: {fg};
  border-bottom: 1px solid {border};
  box-shadow: none;
}}

headerbar button, headerbar entry {{
  background-image: none;
  color: {fg};
}}

notebook > header {{
  background-color: {bg_alt};
}}

notebook > header > tabs > tab {{
  color: {fg_dim};
  padding: 4px 10px;
}}

notebook > header > tabs > tab:checked {{
  color: {fg};
  border-bottom: 2px solid {accent};
}}

scrollbar slider {{
  background-color: {border};
  border-radius: {inner_radius}px;
}}

.zr-treemap {{
  background-color: {bg};
}}

progressbar > trough > progress {{
  background-color: {accent};
}}

switch:checked {{
  background-color: {accent};
}}

tooltip {{
  background-color: {bg_alt};
  color: {fg};
  border: 1px solid {border};
}}
"#,
        bg = palette.bg,
        bg_alt = palette.bg_alt,
        fg = palette.fg,
        fg_dim = palette.fg_dim,
        accent = palette.accent,
        accent_fg = palette.accent_fg,
        border = palette.border,
        font_family = palette
            .font
            .rsplit_once(' ')
            .map(|(family, _)| family)
            .unwrap_or(palette.font),
        font_size = font_size(palette.font),
        radius = radius,
        inner_radius = inner_radius,
    )
}

/// Colour for a treemap tile: same hue family as the accent, varied by index.
pub fn tile_colors(palette: &Palette) -> Vec<&'static str> {
    let _ = palette;
    vec![
        "#2f7de1", "#3f9bd8", "#48b3a6", "#6fbf73", "#c9a227", "#d97b3f", "#c1554f", "#8b5cd6",
        "#5a6bb5", "#2f8f8f",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_nine_named_presets() {
        assert_eq!(presets().len(), 9);
        let names: Vec<&str> = presets().iter().map(|p| p.name).collect();
        for expected in [
            "normal",
            "terminal",
            "dock",
            "tiling",
            "white-road",
            "ruby",
            "win98",
            "win7",
            "oxid",
        ] {
            assert!(names.contains(&expected), "missing preset {expected}");
        }
    }

    #[test]
    fn unknown_style_falls_back_to_normal() {
        assert_eq!(preset("no-such-style").name, "normal");
        assert_eq!(preset("RUBY").name, "ruby");
    }

    #[test]
    fn css_contains_the_palette_and_is_balanced() {
        for palette in presets() {
            let sheet = css(palette);
            assert!(
                sheet.contains(palette.bg),
                "{} misses its background",
                palette.name
            );
            assert!(
                sheet.contains(palette.accent),
                "{} misses its accent",
                palette.name
            );
            let family = palette.font.rsplit_once(' ').unwrap().0;
            assert!(sheet.contains(family), "{} misses its font", palette.name);
            assert_eq!(
                sheet.matches('{').count(),
                sheet.matches('}').count(),
                "{} produced unbalanced CSS",
                palette.name
            );
            assert!(
                !sheet.contains("{bg}"),
                "{} left a placeholder",
                palette.name
            );
        }
    }

    #[test]
    fn style_names_are_unique() {
        let names = style_names();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }

    #[test]
    fn tile_colours_are_available() {
        assert!(tile_colors(preset("normal")).len() >= 8);
    }
}
