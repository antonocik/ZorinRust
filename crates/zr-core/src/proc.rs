//! `/proc` readers: CPU time, memory, load and the process table.
//!
//! Parsing is separated from file access so the tricky formats (`comm` may
//! contain spaces and parentheses) are covered by unit tests.

use std::path::Path;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuTimes {
    pub fn total(&self) -> u64 {
        self.user
            + self.nice
            + self.system
            + self.idle
            + self.iowait
            + self.irq
            + self.softirq
            + self.steal
    }

    pub fn busy(&self) -> u64 {
        self.total() - self.idle - self.iowait
    }
}

/// First `cpu ` line of `/proc/stat`.
pub fn parse_cpu_line(content: &str) -> Option<CpuTimes> {
    content
        .lines()
        .find(|line| line.starts_with("cpu "))
        .and_then(parse_cpu_fields)
}

/// One entry per core (`cpu0`, `cpu1`, ...).
pub fn parse_cpu_cores(content: &str) -> Vec<CpuTimes> {
    content
        .lines()
        .filter(|line| {
            line.starts_with("cpu") && line.as_bytes().get(3).is_some_and(u8::is_ascii_digit)
        })
        .filter_map(parse_cpu_fields)
        .collect()
}

fn parse_cpu_fields(line: &str) -> Option<CpuTimes> {
    let mut numbers = line
        .split_whitespace()
        .skip(1)
        .filter_map(|n| n.parse::<u64>().ok());
    Some(CpuTimes {
        user: numbers.next()?,
        nice: numbers.next()?,
        system: numbers.next()?,
        idle: numbers.next()?,
        iowait: numbers.next().unwrap_or(0),
        irq: numbers.next().unwrap_or(0),
        softirq: numbers.next().unwrap_or(0),
        steal: numbers.next().unwrap_or(0),
    })
}

/// Busy share between two samples, 0..=100.
pub fn cpu_percent(prev: &CpuTimes, cur: &CpuTimes) -> f64 {
    let total = cur.total().saturating_sub(prev.total());
    if total == 0 {
        return 0.0;
    }
    let busy = cur.busy().saturating_sub(prev.busy());
    (busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemInfo {
    pub total_kb: u64,
    pub available_kb: u64,
    pub free_kb: u64,
    pub buffers_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

impl MemInfo {
    pub fn used_kb(&self) -> u64 {
        self.total_kb.saturating_sub(self.available_kb)
    }

    pub fn used_percent(&self) -> f64 {
        if self.total_kb == 0 {
            return 0.0;
        }
        self.used_kb() as f64 / self.total_kb as f64 * 100.0
    }

    pub fn swap_used_kb(&self) -> u64 {
        self.swap_total_kb.saturating_sub(self.swap_free_kb)
    }
}

pub fn parse_meminfo(content: &str) -> Option<MemInfo> {
    let mut info = MemInfo::default();
    let mut seen_total = false;
    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let kb = value
            .split_whitespace()
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0);
        match key {
            "MemTotal" => {
                info.total_kb = kb;
                seen_total = true;
            }
            "MemAvailable" => info.available_kb = kb,
            "MemFree" => info.free_kb = kb,
            "Buffers" => info.buffers_kb = kb,
            "Cached" => info.cached_kb = kb,
            "SwapTotal" => info.swap_total_kb = kb,
            "SwapFree" => info.swap_free_kb = kb,
            _ => {}
        }
    }
    seen_total.then_some(info)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LoadAvg {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

pub fn parse_loadavg(content: &str) -> LoadAvg {
    let mut parts = content
        .split_whitespace()
        .filter_map(|n| n.parse::<f64>().ok());
    LoadAvg {
        one: parts.next().unwrap_or(0.0),
        five: parts.next().unwrap_or(0.0),
        fifteen: parts.next().unwrap_or(0.0),
    }
}

#[derive(Debug, Clone, Default)]
pub struct PidStat {
    pub pid: i32,
    pub name: String,
    pub state: char,
    pub ppid: i32,
    pub utime: u64,
    pub stime: u64,
    pub threads: u32,
    pub starttime: u64,
}

/// `/proc/<pid>/stat`. The `comm` field is wrapped in parentheses and may
/// itself contain spaces and parentheses, so it is located by the first `(`
/// and the last `)`.
pub fn parse_pid_stat(content: &str) -> Option<PidStat> {
    let open = content.find('(')?;
    let close = content.rfind(')')?;
    if close < open {
        return None;
    }
    let pid = content[..open].trim().parse::<i32>().ok()?;
    let name = content[open + 1..close].to_string();
    let rest: Vec<&str> = content[close + 1..].split_whitespace().collect();
    let state = rest.first()?.chars().next()?;
    let field = |index: usize| -> u64 {
        rest.get(index)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
    };
    Some(PidStat {
        pid,
        name,
        state,
        ppid: rest.get(1).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0),
        utime: field(11),
        stime: field(12),
        threads: field(17) as u32,
        starttime: field(19),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub name: String,
    pub state: char,
    pub rss_kb: u64,
    pub threads: u32,
    pub cpu_ticks: u64,
    pub starttime: u64,
    pub cmdline: String,
    pub uid: u32,
}

/// Read `/proc/<pid>/status` for `VmRSS` and `Uid`.
pub fn parse_status(content: &str) -> (u64, u32) {
    let mut rss = 0;
    let mut uid = 0;
    for line in content.lines() {
        if let Some(value) = line.strip_prefix("VmRSS:") {
            rss = value
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("Uid:") {
            uid = value
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        }
    }
    (rss, uid)
}

pub fn parse_cmdline(bytes: &[u8]) -> String {
    let text: String = bytes
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).to_string())
        .collect::<Vec<_>>()
        .join(" ");
    text.trim().to_string()
}

pub fn read_process(proc_root: &Path, pid: i32) -> Option<Process> {
    let dir = proc_root.join(pid.to_string());
    let stat = std::fs::read_to_string(dir.join("stat")).ok()?;
    let stat = parse_pid_stat(&stat)?;
    let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    let (rss_kb, uid) = parse_status(&status);
    let cmdline = std::fs::read(dir.join("cmdline"))
        .map(|bytes| parse_cmdline(&bytes))
        .unwrap_or_default();
    Some(Process {
        pid: stat.pid,
        ppid: stat.ppid,
        name: stat.name,
        state: stat.state,
        rss_kb,
        threads: stat.threads,
        cpu_ticks: stat.utime + stat.stime,
        starttime: stat.starttime,
        cmdline,
        uid,
    })
}

/// Every numeric entry of `/proc`, skipping processes that vanish mid-scan.
pub fn list_processes(proc_root: &Path) -> Vec<Process> {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
        .filter_map(|pid| read_process(proc_root, pid))
        .collect()
}

/// Per-process CPU share between two samples.
pub fn process_cpu_percent(
    prev_ticks: u64,
    cur_ticks: u64,
    delta_total_ticks: u64,
    cores: usize,
) -> f64 {
    if delta_total_ticks == 0 {
        return 0.0;
    }
    let used = cur_ticks.saturating_sub(prev_ticks) as f64;
    (used / delta_total_ticks as f64 * cores.max(1) as f64 * 100.0)
        .clamp(0.0, 100.0 * cores.max(1) as f64)
}

pub fn kill(pid: i32, signal: i32) -> std::io::Result<()> {
    if pid <= 1 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "refusing to signal pid <= 1",
        ));
    }
    let result = unsafe { libc::kill(pid, signal) };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

pub fn uptime_secs() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| {
            text.split_whitespace()
                .next()
                .and_then(|n| n.parse::<f64>().ok())
        })
        .unwrap_or(0.0) as u64
}

pub fn loadavg() -> LoadAvg {
    std::fs::read_to_string("/proc/loadavg")
        .map(|text| parse_loadavg(&text))
        .unwrap_or_default()
}

pub fn meminfo() -> MemInfo {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| parse_meminfo(&text))
        .unwrap_or_default()
}

pub fn cpu_times() -> CpuTimes {
    std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|text| parse_cpu_line(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  1200 300 800 15000 200 0 50 0 0 0\ncpu0 600 150 400 7500 100 0 25 0 0 0\ncpu1 600 150 400 7500 100 0 25 0 0 0\nintr 12345\n";

    #[test]
    fn parses_total_cpu_line() {
        let times = parse_cpu_line(STAT).unwrap();
        assert_eq!(times.user, 1200);
        assert_eq!(times.system, 800);
        assert_eq!(times.idle, 15000);
        assert_eq!(times.iowait, 200);
        assert_eq!(times.steal, 0);
        assert_eq!(times.total(), 17550);
        assert_eq!(times.busy(), 2350);
    }

    #[test]
    fn parses_per_core_lines_only() {
        let cores = parse_cpu_cores(STAT);
        assert_eq!(cores.len(), 2);
        assert_eq!(cores[1].user, 600);
    }

    #[test]
    fn cpu_percent_uses_the_delta() {
        let prev = CpuTimes {
            user: 100,
            idle: 100,
            ..Default::default()
        };
        let cur = CpuTimes {
            user: 150,
            idle: 150,
            ..Default::default()
        };
        assert!((cpu_percent(&prev, &cur) - 50.0).abs() < 0.001);
        assert_eq!(cpu_percent(&cur, &cur), 0.0);
    }

    const MEM: &str = "\
MemTotal:       16000000 kB
MemFree:         4000000 kB
MemAvailable:    9000000 kB
Buffers:          300000 kB
Cached:          3500000 kB
SwapTotal:       2000000 kB
SwapFree:        1500000 kB
";

    #[test]
    fn parses_memory_info() {
        let info = parse_meminfo(MEM).unwrap();
        assert_eq!(info.total_kb, 16_000_000);
        assert_eq!(info.available_kb, 9_000_000);
        assert_eq!(info.used_kb(), 7_000_000);
        assert!((info.used_percent() - 43.75).abs() < 0.01);
        assert_eq!(info.swap_used_kb(), 500_000);
    }

    #[test]
    fn meminfo_without_total_is_rejected() {
        assert!(parse_meminfo("MemFree: 1 kB\n").is_none());
    }

    #[test]
    fn parses_loadavg() {
        let load = parse_loadavg("0.52 0.48 0.40 2/512 12345\n");
        assert_eq!(load.one, 0.52);
        assert_eq!(load.fifteen, 0.40);
    }

    #[test]
    fn pid_stat_handles_parentheses_and_spaces_in_comm() {
        let line = "4242 (Web Content) S 100 4242 4242 0 -1 4194304 1000 0 0 0 55 66 0 0 20 0 7 0 987654 123456789 4321 18446744073709551615\n";
        let stat = parse_pid_stat(line).unwrap();
        assert_eq!(stat.pid, 4242);
        assert_eq!(stat.name, "Web Content");
        assert_eq!(stat.state, 'S');
        assert_eq!(stat.ppid, 100);
        assert_eq!(stat.utime, 55);
        assert_eq!(stat.stime, 66);
        assert_eq!(stat.threads, 7);
        assert_eq!(stat.starttime, 987654);
    }

    #[test]
    fn pid_stat_rejects_garbage() {
        assert!(parse_pid_stat("not a stat line").is_none());
        assert!(parse_pid_stat("1234 (x)").is_none());
    }

    #[test]
    fn status_gives_rss_and_uid() {
        let status = "Name:\tbash\nUid:\t1000\t1000\t1000\t1000\nVmRSS:\t  12345 kB\n";
        assert_eq!(parse_status(status), (12345, 1000));
    }

    #[test]
    fn cmdline_joins_nul_separated_arguments() {
        assert_eq!(
            parse_cmdline(b"code\0--new-window\0/home/z\0"),
            "code --new-window /home/z"
        );
        assert_eq!(parse_cmdline(b""), "");
    }

    #[test]
    fn process_cpu_percent_scales_with_cores() {
        let percent = process_cpu_percent(100, 200, 1000, 4);
        assert!((percent - 40.0).abs() < 0.001);
        assert_eq!(process_cpu_percent(100, 200, 0, 4), 0.0);
    }

    #[test]
    fn refuses_to_signal_init_and_invalid_pids() {
        assert!(kill(1, libc::SIGTERM).is_err());
        assert!(kill(0, libc::SIGTERM).is_err());
        assert!(kill(-5, libc::SIGTERM).is_err());
    }

    #[test]
    fn lists_live_processes() {
        let processes = list_processes(Path::new("/proc"));
        assert!(!processes.is_empty());
        assert!(processes.iter().any(|p| p.pid == std::process::id() as i32));
    }
}
