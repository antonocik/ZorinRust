//! Small string table for the shell's chrome.
//!
//! The interface is English unless `language` in the config asks for another
//! language, in which case `LANG` decides. WinRust ships translated READMEs;
//! this goes one step further and translates the menus too.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub fn parse(setting: &str) -> Lang {
        let value = if setting.trim().is_empty() {
            std::env::var("LANG").unwrap_or_default()
        } else {
            setting.to_string()
        };
        let value = value.to_lowercase();
        if value.starts_with("id") {
            Lang::Id
        } else {
            Lang::En
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }
}

const STRINGS: &[(&str, &str, &str)] = &[
    ("apps", "Applications", "Aplikasi"),
    ("settings", "Settings", "Pengaturan"),
    ("power", "Power", "Daya"),
    ("power_off", "Power off", "Matikan"),
    ("restart", "Restart", "Mulai ulang"),
    ("log_out", "Log out", "Keluar"),
    ("suspend", "Suspend", "Tidur"),
    ("bar_settings", "Bar settings", "Pengaturan panel"),
    ("style", "Style", "Gaya"),
    ("edge", "Edge", "Sisi"),
    ("edge_top", "Top", "Atas"),
    ("edge_bottom", "Bottom", "Bawah"),
    ("edge_left", "Left", "Kiri"),
    ("edge_right", "Right", "Kanan"),
    ("show_cpu", "Show CPU", "Tampilkan CPU"),
    ("show_memory", "Show memory", "Tampilkan memori"),
    ("show_clock", "Show clock", "Tampilkan jam"),
    (
        "autohide",
        "Do not reserve screen space",
        "Jangan sisakan ruang layar",
    ),
    ("search", "Search", "Cari"),
    ("files", "Files", "Berkas"),
    ("task_manager", "Task Manager", "Manajer Tugas"),
    ("disk_usage", "Disk usage", "Pemakaian disk"),
    ("disk_cleaner", "Disk cleaner", "Pembersih disk"),
    ("close", "Close", "Tutup"),
    ("cancel", "Cancel", "Batal"),
    ("open", "Open", "Buka"),
    ("quit_app", "Quit", "Keluar aplikasi"),
    ("reload_apps", "Reload applications", "Muat ulang aplikasi"),
];

pub fn t(lang: Lang, key: &str) -> &str {
    match STRINGS.iter().find(|(name, _, _)| *name == key) {
        Some((_, en, id)) => match lang {
            Lang::En => en,
            Lang::Id => id,
        },
        None => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_have_every_string() {
        for (key, en, id) in STRINGS {
            assert!(!en.is_empty(), "{key} has no English text");
            assert!(!id.is_empty(), "{key} has no Indonesian text");
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = STRINGS.iter().map(|(key, _, _)| *key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), STRINGS.len());
    }

    #[test]
    fn unknown_keys_fall_back_to_the_key() {
        assert_eq!(t(Lang::En, "no-such-key"), "no-such-key");
    }

    #[test]
    fn indonesian_locales_select_indonesian() {
        assert_eq!(Lang::parse("id_ID.UTF-8"), Lang::Id);
        assert_eq!(Lang::parse("id"), Lang::Id);
        assert_eq!(Lang::parse("en_GB.UTF-8"), Lang::En);
        assert_eq!(Lang::parse("fr_FR.UTF-8"), Lang::En);
    }

    #[test]
    fn translated_strings_differ_from_english() {
        assert_eq!(t(Lang::Id, "apps"), "Aplikasi");
        assert_eq!(t(Lang::En, "apps"), "Applications");
    }
}
