//! Human-readable formatting shared by every window.

/// `1536` -> `1.5 KiB`. Uses 1024-based units, one decimal below 10.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// `1536` -> `1.5K`, for dense columns and the bar.
pub fn bytes_short(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    if n < 1024 {
        return format!("{n}B");
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1}{}", UNITS[unit])
    } else {
        format!("{value:.0}{}", UNITS[unit])
    }
}

/// `42.0` -> `42%`, `4.2` -> `4.2%`.
pub fn percent(value: f64) -> String {
    let value = value.clamp(0.0, 100.0);
    if value < 10.0 {
        format!("{value:.1}%")
    } else {
        format!("{value:.0}%")
    }
}

/// `3725` -> `1h 2m`, `45` -> `45s`.
pub fn duration(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    if hours < 24 {
        let rest = minutes % 60;
        if rest == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h {rest}m")
        }
    } else {
        let days = hours / 24;
        let rest = hours % 24;
        if rest == 0 {
            format!("{days}d")
        } else {
            format!("{days}d {rest}h")
        }
    }
}

/// Seconds since midnight plus a `HH:MM` format string (strftime-like subset).
pub fn clock(seconds_since_midnight: u64, format: &str) -> String {
    let hour24 = (seconds_since_midnight / 3600) % 24;
    let minute = (seconds_since_midnight / 60) % 60;
    let second = seconds_since_midnight % 60;
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    let mut out = String::with_capacity(format.len() + 4);
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('H') => out.push_str(&format!("{hour24:02}")),
            Some('M') => out.push_str(&format!("{minute:02}")),
            Some('S') => out.push_str(&format!("{second:02}")),
            Some('I') => out.push_str(&format!("{hour12:02}")),
            Some('p') => out.push_str(if hour24 < 12 { "AM" } else { "PM" }),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_units() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1536), "1.5 KiB");
        assert_eq!(bytes(46 * 1024 * 1024), "46 MiB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn bytes_short_units() {
        assert_eq!(bytes_short(512), "512B");
        assert_eq!(bytes_short(1536), "1.5K");
        assert_eq!(bytes_short(46 * 1024 * 1024), "46M");
    }

    #[test]
    fn percent_rounds_wide_values() {
        assert_eq!(percent(4.24), "4.2%");
        assert_eq!(percent(42.4), "42%");
        assert_eq!(percent(-3.0), "0.0%");
        assert_eq!(percent(140.0), "100%");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(45), "45s");
        assert_eq!(duration(120), "2m");
        assert_eq!(duration(3725), "1h 2m");
        assert_eq!(duration(3 * 86400 + 7200), "3d 2h");
    }

    #[test]
    fn clock_formats() {
        let t = 13 * 3600 + 5 * 60 + 9;
        assert_eq!(clock(t, "%H:%M"), "13:05");
        assert_eq!(clock(t, "%I:%M %p"), "01:05 PM");
        assert_eq!(clock(0, "%I %p"), "12 AM");
        assert_eq!(clock(t, "100%%"), "100%");
    }
}
