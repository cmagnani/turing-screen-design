use std::collections::{HashMap, VecDeque};
use std::fs;
use std::time::Instant;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::metric::Metric;

const HISTORY_CAPACITY: usize = 60;

#[derive(Clone, Debug)]
pub struct LiveReading {
    pub text: String,
    pub value: f64,
    pub history: Vec<f64>,
}

#[derive(Clone, Default, Debug)]
pub struct LiveSnapshot {
    readings: HashMap<Metric, LiveReading>,
}

impl LiveSnapshot {
    pub fn get(&self, metric: Metric) -> Option<&LiveReading> {
        self.readings.get(&metric)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTotals {
    pub busy: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemSnapshot {
    pub ram_percent: f64,
    pub ram_used_mb: f64,
    pub ram_free_mb: f64,
    pub ram_total_mb: f64,
    pub swap_percent: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetTotals {
    pub eth_rx: u64,
    pub eth_tx: u64,
    pub wifi_rx: u64,
    pub wifi_tx: u64,
}

pub struct LiveCollector {
    prev_cpu: Option<CpuTotals>,
    prev_net: Option<(NetTotals, Instant)>,
    history: HashMap<Metric, VecDeque<f64>>,
}

impl Default for LiveCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveCollector {
    pub fn new() -> Self {
        Self {
            prev_cpu: fs::read_to_string("/proc/stat")
                .ok()
                .and_then(|s| parse_proc_stat_totals(&s)),
            prev_net: fs::read_to_string("/proc/net/dev")
                .ok()
                .map(|s| (parse_proc_net_dev(&s), Instant::now())),
            history: HashMap::new(),
        }
    }

    pub fn sample(&mut self) -> LiveSnapshot {
        let mut readings = HashMap::new();
        let now = Instant::now();

        if let Ok(stat) = fs::read_to_string("/proc/stat")
            && let Some(curr) = parse_proc_stat_totals(&stat)
            && let Some(prev) = self.prev_cpu.replace(curr)
            && let Some(pct) = cpu_percent(prev, curr)
        {
            self.push(&mut readings, Metric::Cpu, format!("{pct:.0}%"), pct);
        }

        if let Ok(loadavg) = fs::read_to_string("/proc/loadavg") {
            let cpus = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            if let Some((l1, l5, l15)) = parse_proc_loadavg(&loadavg, cpus) {
                self.push(&mut readings, Metric::CpuLoad1, format!("{l1:.0}%"), l1);
                self.push(&mut readings, Metric::CpuLoad5, format!("{l5:.0}%"), l5);
                self.push(&mut readings, Metric::CpuLoad15, format!("{l15:.0}%"), l15);
            }
        }

        if let Some(ghz) = read_cpu_freq_ghz() {
            self.push(
                &mut readings,
                Metric::CpuFrequency,
                format!("{ghz:.2} GHz"),
                ghz,
            );
        }

        let (cpu_temp, gpu_temp) = read_hwmon_temps();
        if let Some(t) = cpu_temp {
            self.push(
                &mut readings,
                Metric::CpuTemperature,
                format!("{t:.0}°C"),
                t,
            );
        }
        if let Some(t) = gpu_temp {
            self.push(
                &mut readings,
                Metric::GpuTemperature,
                format!("{t:.0}°C"),
                t,
            );
        }

        if let Ok(meminfo) = fs::read_to_string("/proc/meminfo")
            && let Some(mem) = parse_proc_meminfo(&meminfo)
        {
            self.push(
                &mut readings,
                Metric::Ram,
                format!("{:.0}%", mem.ram_percent),
                mem.ram_percent,
            );
            self.push(
                &mut readings,
                Metric::RamUsed,
                format!("{:.0} M", mem.ram_used_mb),
                mem.ram_used_mb,
            );
            self.push(
                &mut readings,
                Metric::RamFree,
                format!("{:.0} M", mem.ram_free_mb),
                mem.ram_free_mb,
            );
            self.push(
                &mut readings,
                Metric::RamTotal,
                format!("{:.0} M", mem.ram_total_mb),
                mem.ram_total_mb,
            );
            self.push(
                &mut readings,
                Metric::SwapPercent,
                format!("{:.0}%", mem.swap_percent),
                mem.swap_percent,
            );
        }

        if let Some((used, free, total, pct)) = read_disk_usage() {
            self.push(&mut readings, Metric::DiskPercent, format!("{pct:.0}%"), pct);
            self.push(
                &mut readings,
                Metric::DiskUsed,
                format!("{used:.0} G"),
                used,
            );
            self.push(
                &mut readings,
                Metric::DiskFree,
                format!("{free:.0} G"),
                free,
            );
            self.push(
                &mut readings,
                Metric::DiskTotal,
                format!("{total:.0} G"),
                total,
            );
        }

        if let Ok(net) = fs::read_to_string("/proc/net/dev") {
            let curr = parse_proc_net_dev(&net);
            self.push(
                &mut readings,
                Metric::EthernetDownloaded,
                format_bytes(curr.eth_rx),
                curr.eth_rx as f64,
            );
            self.push(
                &mut readings,
                Metric::EthernetUploaded,
                format_bytes(curr.eth_tx),
                curr.eth_tx as f64,
            );
            self.push(
                &mut readings,
                Metric::WifiDownloaded,
                format_bytes(curr.wifi_rx),
                curr.wifi_rx as f64,
            );
            self.push(
                &mut readings,
                Metric::WifiUploaded,
                format_bytes(curr.wifi_tx),
                curr.wifi_tx as f64,
            );
            if let Some((prev, prev_time)) = self.prev_net.replace((curr, now)) {
                let dt = now.duration_since(prev_time).as_secs_f64();
                if dt > 0.05 {
                    let eth_dl = curr.eth_rx.saturating_sub(prev.eth_rx) as f64 / dt;
                    let eth_ul = curr.eth_tx.saturating_sub(prev.eth_tx) as f64 / dt;
                    let wifi_dl = curr.wifi_rx.saturating_sub(prev.wifi_rx) as f64 / dt;
                    let wifi_ul = curr.wifi_tx.saturating_sub(prev.wifi_tx) as f64 / dt;
                    self.push(
                        &mut readings,
                        Metric::EthernetDownload,
                        format_rate(eth_dl),
                        eth_dl,
                    );
                    self.push(
                        &mut readings,
                        Metric::EthernetUpload,
                        format_rate(eth_ul),
                        eth_ul,
                    );
                    self.push(
                        &mut readings,
                        Metric::WifiDownload,
                        format_rate(wifi_dl),
                        wifi_dl,
                    );
                    self.push(
                        &mut readings,
                        Metric::WifiUpload,
                        format_rate(wifi_ul),
                        wifi_ul,
                    );
                }
            }
        }

        if let Ok(uptime) = fs::read_to_string("/proc/uptime")
            && let Some(secs) = parse_uptime_seconds(&uptime)
        {
            self.push(&mut readings, Metric::Uptime, format_uptime(secs), secs as f64);
            self.push(
                &mut readings,
                Metric::UptimeSeconds,
                secs.to_string(),
                secs as f64,
            );
        }

        if let Ok(dt) = glib::DateTime::now_local() {
            if let Ok(date) = dt.format("%d %b %Y") {
                self.push(&mut readings, Metric::Date, date.to_string(), 0.0);
            }
            if let Ok(time) = dt.format("%H:%M:%S") {
                self.push(&mut readings, Metric::Time, time.to_string(), 0.0);
            }
        }

        LiveSnapshot { readings }
    }

    fn push(
        &mut self,
        readings: &mut HashMap<Metric, LiveReading>,
        metric: Metric,
        text: String,
        value: f64,
    ) {
        let buf = self.history.entry(metric).or_default();
        if buf.len() == HISTORY_CAPACITY {
            buf.pop_front();
        }
        buf.push_back(value);
        readings.insert(
            metric,
            LiveReading {
                text,
                value,
                history: buf.iter().copied().collect(),
            },
        );
    }
}

pub fn parse_proc_stat_totals(text: &str) -> Option<CpuTotals> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
    let total: u64 = vals.iter().sum();
    Some(CpuTotals {
        busy: total.saturating_sub(idle),
        total,
    })
}

pub fn cpu_percent(prev: CpuTotals, curr: CpuTotals) -> Option<f64> {
    let dt = curr.total.saturating_sub(prev.total);
    if dt == 0 {
        return None;
    }
    let db = curr.busy.saturating_sub(prev.busy);
    Some((db as f64 / dt as f64 * 100.0).clamp(0.0, 100.0))
}

pub fn parse_proc_loadavg(text: &str, cpu_count: usize) -> Option<(f64, f64, f64)> {
    let mut parts = text.split_whitespace();
    let l1 = parts.next()?.parse::<f64>().ok()?;
    let l5 = parts.next()?.parse::<f64>().ok()?;
    let l15 = parts.next()?.parse::<f64>().ok()?;
    let scale = 100.0 / (cpu_count.max(1) as f64);
    Some((
        (l1 * scale).max(0.0),
        (l5 * scale).max(0.0),
        (l15 * scale).max(0.0),
    ))
}

pub fn parse_proc_meminfo(text: &str) -> Option<MemSnapshot> {
    let mut mem_total = 0.0;
    let mut mem_avail = 0.0;
    let mut swap_total = 0.0;
    let mut swap_free = 0.0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(key), Some(val)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Ok(kb) = val.parse::<f64>() else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total = kb,
            "MemAvailable:" => mem_avail = kb,
            "SwapTotal:" => swap_total = kb,
            "SwapFree:" => swap_free = kb,
            _ => {}
        }
    }
    if mem_total <= 0.0 {
        return None;
    }
    let mem_used = (mem_total - mem_avail).max(0.0);
    let swap_used = (swap_total - swap_free).max(0.0);
    Some(MemSnapshot {
        ram_percent: (mem_used / mem_total * 100.0).clamp(0.0, 100.0),
        ram_used_mb: mem_used / 1024.0,
        ram_free_mb: mem_avail / 1024.0,
        ram_total_mb: mem_total / 1024.0,
        swap_percent: if swap_total > 0.0 {
            (swap_used / swap_total * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        },
    })
}

pub fn parse_proc_net_dev(text: &str) -> NetTotals {
    let mut totals = NetTotals::default();
    for line in text.lines().skip(2) {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if cols.len() < 9 {
            continue;
        }
        let rx = cols[0];
        let tx = cols[8];
        if iface.starts_with("eth") || iface.starts_with("en") {
            totals.eth_rx = totals.eth_rx.saturating_add(rx);
            totals.eth_tx = totals.eth_tx.saturating_add(tx);
        } else if iface.starts_with("wl") {
            totals.wifi_rx = totals.wifi_rx.saturating_add(rx);
            totals.wifi_tx = totals.wifi_tx.saturating_add(tx);
        }
    }
    totals
}

pub fn parse_uptime_seconds(text: &str) -> Option<u64> {
    let first = text.split_whitespace().next()?;
    let secs = first.parse::<f64>().ok()?;
    Some(secs.max(0.0) as u64)
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let h = rem / 3_600;
    let m = (rem % 3_600) / 60;
    let s = rem % 60;
    if days > 0 {
        format!("{days}d {h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

fn format_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec >= 1_000_000.0 {
        format!("{:.1} M/s", bytes_per_sec / 1_000_000.0)
    } else if bytes_per_sec >= 1_000.0 {
        format!("{:.1} K/s", bytes_per_sec / 1_000.0)
    } else {
        format!("{bytes_per_sec:.0} B/s")
    }
}

fn format_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_000_000_000.0 {
        format!("{:.1} G", b / 1_000_000_000.0)
    } else if b >= 1_000_000.0 {
        format!("{:.1} M", b / 1_000_000.0)
    } else if b >= 1_000.0 {
        format!("{:.1} K", b / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}

fn read_cpu_freq_ghz() -> Option<f64> {
    if let Ok(raw) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        && let Ok(khz) = raw.trim().parse::<f64>()
    {
        return Some(khz / 1_000_000.0);
    }
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in cpuinfo.lines() {
        if let Some(rest) = line.strip_prefix("cpu MHz")
            && let Some((_, val)) = rest.split_once(':')
            && let Ok(mhz) = val.trim().parse::<f64>()
        {
            return Some(mhz / 1_000.0);
        }
    }
    None
}

fn read_hwmon_temps() -> (Option<f64>, Option<f64>) {
    let mut cpu_temp = None;
    let mut gpu_temp = None;
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let dir = entry.path();
            let name = fs::read_to_string(dir.join("name"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let raw = fs::read_to_string(dir.join("temp1_input")).ok();
            let Some(temp) = raw
                .and_then(|s| s.trim().parse::<f64>().ok())
                .map(|milli| milli / 1000.0)
                .filter(|&t| (0.0..=150.0).contains(&t))
            else {
                continue;
            };
            if cpu_temp.is_none()
                && (name.contains("coretemp") || name.contains("k10temp") || name.contains("zenpower"))
            {
                cpu_temp = Some(temp);
            } else if gpu_temp.is_none()
                && (name.contains("amdgpu") || name.contains("nouveau") || name.contains("radeon"))
            {
                gpu_temp = Some(temp);
            }
        }
    }
    if cpu_temp.is_none()
        && let Ok(raw) = fs::read_to_string("/sys/class/thermal/thermal_zone0/temp")
        && let Ok(milli) = raw.trim().parse::<f64>()
    {
        let t = milli / 1000.0;
        if (0.0..=150.0).contains(&t) {
            cpu_temp = Some(t);
        }
    }
    (cpu_temp, gpu_temp)
}

fn read_disk_usage() -> Option<(f64, f64, f64, f64)> {
    let info = gio::File::for_path("/")
        .query_filesystem_info(
            "filesystem::size,filesystem::free",
            gio::Cancellable::NONE,
        )
        .ok()?;
    let size = info.attribute_uint64("filesystem::size") as f64;
    let free = info.attribute_uint64("filesystem::free") as f64;
    if size <= 0.0 {
        return None;
    }
    let used = (size - free).max(0.0);
    let gib = 1024.0 * 1024.0 * 1024.0;
    Some((used / gib, free / gib, size / gib, used / size * 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_meminfo_net_and_uptime_fixtures() {
        let s1 = "cpu  100 0 50 850 0 0 0 0 0 0\ncpu0 50 0 25 425 0 0 0 0\n";
        let s2 = "cpu  150 0 100 950 0 0 0 0 0 0\n";
        let t1 = parse_proc_stat_totals(s1).unwrap();
        let t2 = parse_proc_stat_totals(s2).unwrap();
        assert_eq!(cpu_percent(t1, t2), Some(50.0));

        let mem = parse_proc_meminfo(
            "MemTotal:       16000000 kB\nMemAvailable:    8000000 kB\nSwapTotal:       4000000 kB\nSwapFree:        3000000 kB\n",
        )
        .unwrap();
        assert!((mem.ram_percent - 50.0).abs() < 0.01);
        assert!((mem.swap_percent - 25.0).abs() < 0.01);

        let net = parse_proc_net_dev(
            "Inter-|\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets\n  enp3s0: 1000 1 0 0 0 0 0 0 2000 2 0 0 0 0 0 0\n  wlan0: 500 1 0 0 0 0 0 0 600 1 0 0 0 0 0 0\n",
        );
        assert_eq!(net.eth_rx, 1000);
        assert_eq!(net.eth_tx, 2000);
        assert_eq!(net.wifi_rx, 500);
        assert_eq!(net.wifi_tx, 600);

        assert_eq!(parse_uptime_seconds("93784.21 12345.0"), Some(93784));
        assert_eq!(format_uptime(93784), "1d 02:03:04");
        assert_eq!(parse_proc_loadavg("1.00 0.50 0.25 1/500 1234", 4), Some((25.0, 12.5, 6.25)));
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2_500), "2.5 K");
        assert_eq!(format_bytes(3_400_000), "3.4 M");
        assert_eq!(format_bytes(4_800_000_000), "4.8 G");
    }
}
