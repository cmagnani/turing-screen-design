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
    /// Returns the sampled reading for a metric from `&self`, if available.
    /// - `metric`: metric identifier to look up.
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
    /// Creates a default collector by delegating to `Self::new`.
    fn default() -> Self {
        Self::new()
    }
}

impl LiveCollector {
    /// Creates a new collector seeded with initial CPU and network counters.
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

    /// Samples system sensors, updates `&mut self` rolling histories and baselines, and returns a `LiveSnapshot`.
    pub fn sample(&mut self) -> LiveSnapshot {
        let mut readings = HashMap::new();
        let now = Instant::now();

        // Compute CPU utilization only when a previous counter snapshot exists to diff against.
        if let Ok(stat) = fs::read_to_string("/proc/stat")
            && let Some(curr) = parse_proc_stat_totals(&stat)
            && let Some(prev) = self.prev_cpu.replace(curr)
            && let Some(pct) = cpu_percent(prev, curr)
        {
            self.push(&mut readings, Metric::Cpu, format!("{pct:.0}%"), pct);
        }

        // Read load averages when `/proc/loadavg` is accessible.
        if let Ok(loadavg) = fs::read_to_string("/proc/loadavg") {
            // Choice: fall back to 1 logical CPU if parallelism detection fails.
            let cpus = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            // Record load averages only when all three intervals parse cleanly.
            if let Some((l1, l5, l15)) = parse_proc_loadavg(&loadavg, cpus) {
                self.push(&mut readings, Metric::CpuLoad1, format!("{l1:.0}%"), l1);
                self.push(&mut readings, Metric::CpuLoad5, format!("{l5:.0}%"), l5);
                self.push(&mut readings, Metric::CpuLoad15, format!("{l15:.0}%"), l15);
            }
        }

        // Record CPU frequency when exposed by sysfs or `/proc/cpuinfo`.
        if let Some(ghz) = read_cpu_freq_ghz() {
            self.push(
                &mut readings,
                Metric::CpuFrequency,
                format!("{ghz:.2} GHz"),
                ghz,
            );
        }

        let (cpu_temp, gpu_temp) = read_hwmon_temps();
        // Record CPU temperature when a valid sensor reading is found.
        if let Some(t) = cpu_temp {
            self.push(
                &mut readings,
                Metric::CpuTemperature,
                format!("{t:.0}°C"),
                t,
            );
        }
        // Record GPU temperature when a valid sensor reading is found.
        if let Some(t) = gpu_temp {
            self.push(
                &mut readings,
                Metric::GpuTemperature,
                format!("{t:.0}°C"),
                t,
            );
        }

        // Record RAM and swap metrics when `/proc/meminfo` can be read and parsed.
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

        // Record root filesystem usage when GIO returns valid size info.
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

        // Record cumulative network totals and rates when `/proc/net/dev` is readable.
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
            // Compute per-second rates only when a previous network snapshot exists.
            if let Some((prev, prev_time)) = self.prev_net.replace((curr, now)) {
                let dt = now.duration_since(prev_time).as_secs_f64();
                // Choice: require more than 0.05 s between samples to avoid noisy rate spikes.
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

        // Record formatted uptime and raw seconds when `/proc/uptime` can be read and parsed.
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

        // Record local date and time strings when GLib resolves the current wall clock.
        if let Ok(dt) = glib::DateTime::now_local() {
            // Insert the formatted date when formatting succeeds.
            if let Ok(date) = dt.format("%d %b %Y") {
                self.push(&mut readings, Metric::Date, date.to_string(), 0.0);
            }
            // Insert the formatted time when formatting succeeds.
            if let Ok(time) = dt.format("%H:%M:%S") {
                self.push(&mut readings, Metric::Time, time.to_string(), 0.0);
            }
        }

        LiveSnapshot { readings }
    }

    /// Appends a metric value to `&mut self` rolling history and inserts its reading into `readings`.
    /// - `readings`: snapshot map receiving the new `LiveReading`.
    /// - `metric`: metric identifier being updated.
    /// - `text`: formatted display text for the reading.
    /// - `value`: numeric sample stored in the reading and history buffer.
    fn push(
        &mut self,
        readings: &mut HashMap<Metric, LiveReading>,
        metric: Metric,
        text: String,
        value: f64,
    ) {
        let buf = self.history.entry(metric).or_default();
        // Choice: keep a fixed-size sliding window of `HISTORY_CAPACITY` samples by evicting the oldest entry.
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

/// Parses aggregate CPU busy and total jiffies from `/proc/stat` text.
/// - `text`: raw contents of `/proc/stat`.
pub fn parse_proc_stat_totals(text: &str) -> Option<CpuTotals> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|v| v.parse().ok())
        .collect();
    // Require at least user, nice, system, and idle columns to compute totals.
    if vals.len() < 4 {
        return None;
    }
    // Choice: treat both idle (column 3) and iowait (column 4, when present) as idle time.
    let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
    let total: u64 = vals.iter().sum();
    Some(CpuTotals {
        busy: total.saturating_sub(idle),
        total,
    })
}

/// Computes CPU usage percentage between two `CpuTotals` samples.
/// - `prev`: earlier aggregate CPU counter snapshot.
/// - `curr`: later aggregate CPU counter snapshot.
pub fn cpu_percent(prev: CpuTotals, curr: CpuTotals) -> Option<f64> {
    let dt = curr.total.saturating_sub(prev.total);
    // Avoid dividing by zero when counters have not advanced.
    if dt == 0 {
        return None;
    }
    let db = curr.busy.saturating_sub(prev.busy);
    // Choice: clamp the percentage to `0.0..=100.0` to guard against counter anomalies.
    Some((db as f64 / dt as f64 * 100.0).clamp(0.0, 100.0))
}

/// Parses 1-, 5-, and 15-minute load averages from `/proc/loadavg` as per-CPU percentages.
/// - `text`: raw contents of `/proc/loadavg`.
/// - `cpu_count`: number of logical CPUs used to normalize the load averages.
pub fn parse_proc_loadavg(text: &str, cpu_count: usize) -> Option<(f64, f64, f64)> {
    let mut parts = text.split_whitespace();
    let l1 = parts.next()?.parse::<f64>().ok()?;
    let l5 = parts.next()?.parse::<f64>().ok()?;
    let l15 = parts.next()?.parse::<f64>().ok()?;
    // Choice: clamp `cpu_count` to at least 1 to prevent division by zero.
    let scale = 100.0 / (cpu_count.max(1) as f64);
    // Choice: clamp negative values to 0.0 while leaving loads above 100% uncapped.
    Some((
        (l1 * scale).max(0.0),
        (l5 * scale).max(0.0),
        (l15 * scale).max(0.0),
    ))
}

/// Parses RAM and swap usage statistics from `/proc/meminfo` text.
/// - `text`: raw contents of `/proc/meminfo`.
pub fn parse_proc_meminfo(text: &str) -> Option<MemSnapshot> {
    let mut mem_total = 0.0;
    let mut mem_avail = 0.0;
    let mut swap_total = 0.0;
    let mut swap_free = 0.0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        // Skip lines that do not contain both a key and a value token.
        let (Some(key), Some(val)) = (parts.next(), parts.next()) else {
            continue;
        };
        // Skip lines whose value cannot be parsed as a number.
        let Ok(kb) = val.parse::<f64>() else {
            continue;
        };
        match key {
            // Capture total physical RAM in KiB.
            "MemTotal:" => mem_total = kb,
            // Capture available physical RAM in KiB.
            "MemAvailable:" => mem_avail = kb,
            // Capture total swap space in KiB.
            "SwapTotal:" => swap_total = kb,
            // Capture free swap space in KiB.
            "SwapFree:" => swap_free = kb,
            // Ignore unrelated `/proc/meminfo` entries.
            _ => {}
        }
    }
    // Return `None` when total RAM is missing or non-positive.
    if mem_total <= 0.0 {
        return None;
    }
    let mem_used = (mem_total - mem_avail).max(0.0);
    let swap_used = (swap_total - swap_free).max(0.0);
    Some(MemSnapshot {
        // Choice: clamp percentages to `0.0..=100.0` to tolerate transient kernel inconsistencies.
        ram_percent: (mem_used / mem_total * 100.0).clamp(0.0, 100.0),
        ram_used_mb: mem_used / 1024.0,
        ram_free_mb: mem_avail / 1024.0,
        ram_total_mb: mem_total / 1024.0,
        // Compute swap percentage only when swap space is configured.
        swap_percent: if swap_total > 0.0 {
            (swap_used / swap_total * 100.0).clamp(0.0, 100.0)
        // Default swap usage to 0.0 when no swap is present.
        } else {
            0.0
        },
    })
}

/// Sums cumulative Ethernet and Wi-Fi RX/TX byte counters from `/proc/net/dev` text.
/// - `text`: raw contents of `/proc/net/dev`.
pub fn parse_proc_net_dev(text: &str) -> NetTotals {
    let mut totals = NetTotals::default();
    // Choice: skip the two header lines at the top of `/proc/net/dev`.
    for line in text.lines().skip(2) {
        // Skip malformed rows without an interface separator colon.
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        let cols: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        // Require at least 9 columns so RX bytes (index 0) and TX bytes (index 8) exist.
        if cols.len() < 9 {
            continue;
        }
        let rx = cols[0];
        let tx = cols[8];
        // Choice: classify interfaces by Linux predictable/legacy naming prefixes (`eth`/`en` vs `wl`).
        if iface.starts_with("eth") || iface.starts_with("en") {
            totals.eth_rx = totals.eth_rx.saturating_add(rx);
            totals.eth_tx = totals.eth_tx.saturating_add(tx);
        // Accumulate wireless interface counters.
        } else if iface.starts_with("wl") {
            totals.wifi_rx = totals.wifi_rx.saturating_add(rx);
            totals.wifi_tx = totals.wifi_tx.saturating_add(tx);
        }
    }
    totals
}

/// Parses whole uptime seconds from the first field of `/proc/uptime` text.
/// - `text`: raw contents of `/proc/uptime`.
pub fn parse_uptime_seconds(text: &str) -> Option<u64> {
    let first = text.split_whitespace().next()?;
    let secs = first.parse::<f64>().ok()?;
    // Choice: clamp negative values to 0.0 before truncating to `u64`.
    Some(secs.max(0.0) as u64)
}

/// Formats a duration in seconds as `HH:MM:SS` or `Dd HH:MM:SS`.
/// - `secs`: elapsed uptime in whole seconds.
fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let h = rem / 3_600;
    let m = (rem % 3_600) / 60;
    let s = rem % 60;
    // Include the day prefix only when uptime is at least one full day.
    if days > 0 {
        format!("{days}d {h:02}:{m:02}:{s:02}")
    // Omit the day prefix for uptimes under 24 hours.
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

/// Formats a transfer rate in bytes per second using SI units (`B/s`, `K/s`, or `M/s`).
/// - `bytes_per_sec`: throughput in bytes per second.
fn format_rate(bytes_per_sec: f64) -> String {
    // Choice: use decimal SI thresholds (10^6 and 10^3) for compact rate labels.
    if bytes_per_sec >= 1_000_000.0 {
        format!("{:.1} M/s", bytes_per_sec / 1_000_000.0)
    // Display kilobytes per second when at least 1,000 B/s.
    } else if bytes_per_sec >= 1_000.0 {
        format!("{:.1} K/s", bytes_per_sec / 1_000.0)
    // Display whole bytes per second for low rates.
    } else {
        format!("{bytes_per_sec:.0} B/s")
    }
}

/// Formats a byte count using SI units (`B`, `K`, `M`, or `G`).
/// - `bytes`: cumulative byte count to format.
fn format_bytes(bytes: u64) -> String {
    let b = bytes as f64;
    // Choice: use decimal SI thresholds (10^9, 10^6, and 10^3) for compact byte labels.
    if b >= 1_000_000_000.0 {
        format!("{:.1} G", b / 1_000_000_000.0)
    // Display megabytes when at least 1,000,000 bytes.
    } else if b >= 1_000_000.0 {
        format!("{:.1} M", b / 1_000_000.0)
    // Display kilobytes when at least 1,000 bytes.
    } else if b >= 1_000.0 {
        format!("{:.1} K", b / 1_000.0)
    // Display exact bytes below 1,000 bytes.
    } else {
        format!("{bytes} B")
    }
}

/// Reads the current CPU clock frequency in GHz from sysfs with a `/proc/cpuinfo` fallback.
fn read_cpu_freq_ghz() -> Option<f64> {
    // Choice: prefer `cpu0/cpufreq/scaling_cur_freq` (reported in kHz) before parsing `/proc/cpuinfo`.
    if let Ok(raw) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        && let Ok(khz) = raw.trim().parse::<f64>()
    {
        return Some(khz / 1_000_000.0);
    }
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in cpuinfo.lines() {
        // Return the first valid `cpu MHz` entry converted from MHz to GHz.
        if let Some(rest) = line.strip_prefix("cpu MHz")
            && let Some((_, val)) = rest.split_once(':')
            && let Ok(mhz) = val.trim().parse::<f64>()
        {
            return Some(mhz / 1_000.0);
        }
    }
    None
}

/// Reads CPU and GPU temperatures in degrees Celsius from sysfs hwmon and thermal zone interfaces.
fn read_hwmon_temps() -> (Option<f64>, Option<f64>) {
    let mut cpu_temp = None;
    let mut gpu_temp = None;
    // Scan hwmon devices when `/sys/class/hwmon` is readable.
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let dir = entry.path();
            let name = fs::read_to_string(dir.join("name"))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let raw = fs::read_to_string(dir.join("temp1_input")).ok();
            // Choice: accept only temperatures in `0.0..=150.0` °C to discard bogus sensor values.
            let Some(temp) = raw
                .and_then(|s| s.trim().parse::<f64>().ok())
                .map(|milli| milli / 1000.0)
                .filter(|&t| (0.0..=150.0).contains(&t))
            else {
                continue;
            };
            // Choice: keep the first reading matching known CPU sensor driver names.
            if cpu_temp.is_none()
                && (name.contains("coretemp") || name.contains("k10temp") || name.contains("zenpower"))
            {
                cpu_temp = Some(temp);
            // Choice: keep the first reading matching known GPU sensor driver names.
            } else if gpu_temp.is_none()
                && (name.contains("amdgpu") || name.contains("nouveau") || name.contains("radeon"))
            {
                gpu_temp = Some(temp);
            }
        }
    }
    // Choice: fall back to `thermal_zone0` for CPU temperature when no matching hwmon sensor was found.
    if cpu_temp.is_none()
        && let Ok(raw) = fs::read_to_string("/sys/class/thermal/thermal_zone0/temp")
        && let Ok(milli) = raw.trim().parse::<f64>()
    {
        let t = milli / 1000.0;
        // Apply the same `0.0..=150.0` °C sanity range to the fallback reading.
        if (0.0..=150.0).contains(&t) {
            cpu_temp = Some(t);
        }
    }
    (cpu_temp, gpu_temp)
}

/// Queries used, free, total (in GiB), and used percentage for the root filesystem (`/`).
fn read_disk_usage() -> Option<(f64, f64, f64, f64)> {
    let info = gio::File::for_path("/")
        .query_filesystem_info(
            "filesystem::size,filesystem::free",
            gio::Cancellable::NONE,
        )
        .ok()?;
    let size = info.attribute_uint64("filesystem::size") as f64;
    let free = info.attribute_uint64("filesystem::free") as f64;
    // Return `None` when the filesystem reports zero or invalid total size.
    if size <= 0.0 {
        return None;
    }
    let used = (size - free).max(0.0);
    // Choice: convert byte counts to binary GiB (`1024^3`) to match memory units.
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
