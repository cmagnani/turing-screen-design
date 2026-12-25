use crate::i18n::{self, Message, tr};
use crate::theme::Presentation;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scenario {
    Idle,
    Load,
    Maximum,
    Live,
}

impl Scenario {
    pub const ALL: [Self; 4] = [Self::Idle, Self::Load, Self::Maximum, Self::Live];

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => tr!(PreviewIdle),
            Self::Load => tr!(PreviewLoad),
            Self::Maximum => tr!(PreviewMaximum),
            Self::Live => tr!(PreviewLive),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Gpu,
    Ram,
    CpuFrequency,
    CpuTemperature,
    GpuTemperature,
    CpuFan,
    GpuFan,
    GpuMemoryUsed,
    GpuMemoryPercent,
    GpuFps,
    RamUsed,
    RamFree,
    RamTotal,
    SwapPercent,
    SwapUsed,
    SwapFree,
    SwapTotal,
    DiskPercent,
    DiskUsed,
    DiskFree,
    DiskTotal,
    EthernetDownload,
    EthernetUpload,
    WifiDownload,
    WifiUpload,
    Ping,
    Date,
    Time,
    Uptime,
}

#[derive(Clone, Copy)]
enum Formats {
    All,
    WithoutCircle,
    TextAndHistory,
    Text,
}

struct Spec {
    message: Message,
    project_key: &'static str,
    path: &'static [&'static str],
    value_key: &'static str,
    sample: &'static str,
    fitting: &'static str,
    number: f64,
    max: i32,
    formats: Formats,
}

macro_rules! spec {
    ($message:ident, $project_key:literal, [$($node:literal),+], $key:literal, $sample:expr, $fitting:expr, $value:expr, $max:expr, $formats:ident) => {
        Spec { message: Message::$message, project_key: $project_key, path: &[$($node),+], value_key: $key, sample: $sample,
            fitting: $fitting, number: $value, max: $max, formats: Formats::$formats }
    };
}

impl Metric {
    pub const GROUPS: [&str; 7] = ["CPU", "GPU", "MEMORY", "DISK", "NET", "DATE", "UPTIME"];
    pub const ALL: [Self; 30] = [
        Self::Cpu,
        Self::Gpu,
        Self::Ram,
        Self::CpuFrequency,
        Self::CpuTemperature,
        Self::GpuTemperature,
        Self::CpuFan,
        Self::GpuFan,
        Self::GpuMemoryUsed,
        Self::GpuMemoryPercent,
        Self::GpuFps,
        Self::RamUsed,
        Self::RamFree,
        Self::RamTotal,
        Self::SwapPercent,
        Self::SwapUsed,
        Self::SwapFree,
        Self::SwapTotal,
        Self::DiskPercent,
        Self::DiskUsed,
        Self::DiskFree,
        Self::DiskTotal,
        Self::EthernetDownload,
        Self::EthernetUpload,
        Self::WifiDownload,
        Self::WifiUpload,
        Self::Ping,
        Self::Date,
        Self::Time,
        Self::Uptime,
    ];

    fn spec(self) -> Spec {
        match self {
            Self::Cpu => spec!(
                MetricCpu,
                "CPU",
                ["CPU", "PERCENTAGE"],
                "TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::Gpu => spec!(
                MetricGpu,
                "GPU",
                ["GPU", "PERCENTAGE"],
                "TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::Ram => spec!(
                MetricRam,
                "RAM",
                ["MEMORY", "VIRTUAL"],
                "PERCENT_TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::CpuFrequency => spec!(
                MetricCpuFrequency,
                "Fréq. CPU",
                ["CPU", "FREQUENCY"],
                "TEXT",
                "2.40 GHz",
                "9.99 GHz",
                2.4,
                6,
                WithoutCircle
            ),
            Self::CpuTemperature => spec!(
                MetricCpuTemperature,
                "Temp. CPU",
                ["CPU", "TEMPERATURE"],
                "TEXT",
                "67°C",
                "110°C",
                67.0,
                110,
                All
            ),
            Self::GpuTemperature => spec!(
                MetricGpuTemperature,
                "Temp. GPU",
                ["GPU", "TEMPERATURE"],
                "TEXT",
                "67°C",
                "110°C",
                67.0,
                110,
                All
            ),
            Self::CpuFan => spec!(
                MetricCpuFan,
                "Vent. CPU",
                ["CPU", "FAN_SPEED"],
                "TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::GpuFan => spec!(
                MetricGpuFan,
                "Vent. GPU",
                ["GPU", "FAN_SPEED"],
                "TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::GpuMemoryUsed => spec!(
                MetricGpuMemoryUsed,
                "VRAM utilisée",
                ["GPU", "MEMORY_USED"],
                "TEXT",
                "8192 M",
                "99999 M",
                0.0,
                100,
                Text
            ),
            Self::GpuMemoryPercent => spec!(
                MetricGpuMemoryPercent,
                "VRAM %",
                ["GPU", "MEMORY_PERCENT"],
                "TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::GpuFps => spec!(
                MetricGpuFps,
                "FPS GPU",
                ["GPU", "FPS"],
                "TEXT",
                "60 FPS",
                "999 FPS",
                60.0,
                144,
                WithoutCircle
            ),
            Self::RamUsed => spec!(
                MetricRamUsed,
                "RAM utilisée",
                ["MEMORY", "VIRTUAL"],
                "USED",
                "32768 M",
                "999999 M",
                0.0,
                100,
                Text
            ),
            Self::RamFree => spec!(
                MetricRamFree,
                "RAM libre",
                ["MEMORY", "VIRTUAL"],
                "FREE",
                "32768 M",
                "999999 M",
                0.0,
                100,
                Text
            ),
            Self::RamTotal => spec!(
                MetricRamTotal,
                "RAM totale",
                ["MEMORY", "VIRTUAL"],
                "TOTAL",
                "65536 M",
                "999999 M",
                0.0,
                100,
                Text
            ),
            Self::SwapPercent => spec!(
                MetricSwapPercent,
                "Swap %",
                ["MEMORY", "SWAP"],
                "PERCENT_TEXT",
                "20%",
                "100%",
                20.0,
                100,
                All
            ),
            Self::SwapUsed => spec!(
                MetricSwapUsed,
                "Swap utilisé",
                ["MEMORY", "SWAP"],
                "USED",
                "1024 M",
                "99999 M",
                0.0,
                100,
                Text
            ),
            Self::SwapFree => spec!(
                MetricSwapFree,
                "Swap libre",
                ["MEMORY", "SWAP"],
                "FREE",
                "7168 M",
                "99999 M",
                0.0,
                100,
                Text
            ),
            Self::SwapTotal => spec!(
                MetricSwapTotal,
                "Swap total",
                ["MEMORY", "SWAP"],
                "TOTAL",
                "8192 M",
                "99999 M",
                0.0,
                100,
                Text
            ),
            Self::DiskPercent => spec!(
                MetricDiskPercent,
                "Disque %",
                ["DISK", "USED"],
                "PERCENT_TEXT",
                "50%",
                "100%",
                50.0,
                100,
                All
            ),
            Self::DiskUsed => spec!(
                MetricDiskUsed,
                "Disque utilisé",
                ["DISK", "USED"],
                "TEXT",
                "500 G",
                "99999 G",
                0.0,
                100,
                Text
            ),
            Self::DiskFree => spec!(
                MetricDiskFree,
                "Disque libre",
                ["DISK", "FREE"],
                "TEXT",
                "500 G",
                "99999 G",
                0.0,
                100,
                Text
            ),
            Self::DiskTotal => spec!(
                MetricDiskTotal,
                "Disque total",
                ["DISK", "TOTAL"],
                "TEXT",
                "1000 G",
                "99999 G",
                0.0,
                100,
                Text
            ),
            Self::EthernetDownload => spec!(
                MetricEthernetDownload,
                "Ethernet ↓",
                ["NET", "ETH", "DOWNLOAD"],
                "TEXT",
                "5.2 M/s",
                "99.9 M/s",
                5_200_000.0,
                10_000_000,
                TextAndHistory
            ),
            Self::EthernetUpload => spec!(
                MetricEthernetUpload,
                "Ethernet ↑",
                ["NET", "ETH", "UPLOAD"],
                "TEXT",
                "1.1 M/s",
                "99.9 M/s",
                1_100_000.0,
                3_000_000,
                TextAndHistory
            ),
            Self::WifiDownload => spec!(
                MetricWifiDownload,
                "Wi-Fi ↓",
                ["NET", "WLO", "DOWNLOAD"],
                "TEXT",
                "38.0 K/s",
                "99.9 M/s",
                38_000.0,
                65_000,
                TextAndHistory
            ),
            Self::WifiUpload => spec!(
                MetricWifiUpload,
                "Wi-Fi ↑",
                ["NET", "WLO", "UPLOAD"],
                "TEXT",
                "9.5 K/s",
                "99.9 M/s",
                9_500.0,
                20_000,
                TextAndHistory
            ),
            Self::Ping => spec!(
                MetricPing,
                "Ping",
                ["NET", "PING"],
                "TEXT",
                "18 ms",
                "999 ms",
                18.0,
                150,
                TextAndHistory
            ),
            Self::Date => spec!(
                MetricDate,
                "Date",
                ["DATE", "DAY"],
                "TEXT",
                tr!(DateSample),
                "28 sept. 2023",
                0.0,
                100,
                Text
            ),
            Self::Time => spec!(
                MetricTime,
                "Heure",
                ["DATE", "HOUR"],
                "TEXT",
                "16:16:49",
                "23:59:59 UTC",
                0.0,
                100,
                Text
            ),
            Self::Uptime => spec!(
                MetricUptime,
                "Uptime",
                ["UPTIME", "FORMATTED"],
                "TEXT",
                tr!(UptimeSample),
                "999 days, 23:59:59",
                0.0,
                100,
                Text
            ),
        }
    }

    pub fn label(self) -> &'static str {
        i18n::text(self.spec().message)
    }
    pub fn project_key(self) -> &'static str {
        // Version 1 project files use the original French captions as identifiers.
        self.spec().project_key
    }

    pub fn path(self) -> &'static [&'static str] {
        self.spec().path
    }
    pub fn group(self) -> &'static str {
        self.path()[0]
    }
    pub fn scale_max(self) -> i32 {
        self.spec().max
    }
    pub fn simulated_text(self, scenario: Scenario) -> &'static str {
        match scenario {
            Scenario::Idle => self
                .idle_sample()
                .map_or_else(|| self.spec().sample, |(text, _)| text),
            Scenario::Load | Scenario::Live => self.spec().sample,
            Scenario::Maximum => match self {
                Self::Date => tr!(DateFitting),
                Self::Uptime => tr!(UptimeFitting),
                _ => self.fitting_text(),
            },
        }
    }
    pub fn fitting_text(self) -> &'static str {
        self.spec().fitting
    }

    pub fn simulated_value(self, scenario: Scenario, style: Presentation) -> f64 {
        let value = match scenario {
            Scenario::Idle => self
                .idle_sample()
                .map_or_else(|| self.spec().number, |(_, value)| value),
            Scenario::Load | Scenario::Live => self.spec().number,
            Scenario::Maximum => f64::from(self.scale_max()),
        };
        if style == Presentation::Bar {
            value.trunc()
        } else {
            value
        }
    }

    fn idle_sample(self) -> Option<(&'static str, f64)> {
        Some(match self {
            Self::Cpu => ("5%", 5.0),
            Self::Gpu => ("2%", 2.0),
            Self::Ram => ("12%", 12.0),
            Self::CpuFrequency => ("0.80 GHz", 0.8),
            Self::CpuTemperature => ("38°C", 38.0),
            Self::GpuTemperature => ("34°C", 34.0),
            Self::CpuFan => ("25%", 25.0),
            Self::GpuFan => ("0%", 0.0),
            Self::GpuMemoryUsed => ("2048 M", 0.0),
            Self::GpuMemoryPercent => ("15%", 15.0),
            Self::GpuFps => ("0 FPS", 0.0),
            Self::RamUsed => ("8192 M", 0.0),
            Self::RamFree => ("57344 M", 0.0),
            Self::SwapPercent => ("0%", 0.0),
            Self::SwapUsed => ("0 M", 0.0),
            Self::Ping => ("12 ms", 12.0),
            Self::EthernetDownload
            | Self::EthernetUpload
            | Self::WifiDownload
            | Self::WifiUpload => ("0 B/s", 0.0),
            _ => return None,
        })
    }

    pub fn key(self, style: Presentation) -> &'static str {
        match style {
            Presentation::Value => self.spec().value_key,
            Presentation::Bar => "GRAPH",
            Presentation::Radial => "RADIAL",
            Presentation::History => "LINE_GRAPH",
        }
    }

    pub fn supports(self, style: Presentation) -> bool {
        match self.spec().formats {
            Formats::All => true,
            // Upstream 3.10 gives its radial renderer a string for CPU frequency.
            Formats::WithoutCircle => style != Presentation::Radial,
            Formats::TextAndHistory => matches!(style, Presentation::Value | Presentation::History),
            Formats::Text => style == Presentation::Value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_text_is_locale_independent_and_covers_upstream_formats() {
        assert_eq!(Metric::Date.fitting_text(), "28 sept. 2023");
        assert!(Metric::Date.fitting_text().chars().count() > 10);
        assert_eq!(Metric::Uptime.fitting_text(), "999 days, 23:59:59");
        assert_eq!(Metric::Uptime.fitting_text().chars().count(), 18);
    }
}
