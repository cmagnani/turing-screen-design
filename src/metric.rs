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

    /// Returns the localized display label for this `Scenario`.
    pub fn label(self) -> &'static str {
        // Map each scenario variant to its localized preview label.
        match self {
            // Use the idle preview label.
            Self::Idle => tr!(PreviewIdle),
            // Use the load preview label.
            Self::Load => tr!(PreviewLoad),
            // Use the maximum preview label.
            Self::Maximum => tr!(PreviewMaximum),
            // Use the live preview label.
            Self::Live => tr!(PreviewLive),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Gpu,
    Ram,
    CpuLoad1,
    CpuLoad5,
    CpuLoad15,
    CpuFrequency,
    CpuTemperature,
    GpuTemperature,
    CpuFan,
    GpuFan,
    GpuMemoryUsed,
    GpuMemoryTotal,
    GpuMemoryPercent,
    GpuFrequency,
    GpuFps,
    RamUsed,
    RamFree,
    RamTotal,
    SwapPercent,
    DiskPercent,
    DiskUsed,
    DiskFree,
    DiskTotal,
    EthernetDownload,
    EthernetDownloaded,
    EthernetUpload,
    EthernetUploaded,
    WifiDownload,
    WifiDownloaded,
    WifiUpload,
    WifiUploaded,
    Ping,
    Date,
    Time,
    Uptime,
    UptimeSeconds,
    WeatherTemperature,
    WeatherTemperatureFelt,
    WeatherUpdateTime,
    WeatherHumidity,
    WeatherDescription,
}

#[derive(Clone, Copy)]
enum Formats {
    All,
    WithoutCircle,
    WithoutText,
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
    pub const GROUPS: [&str; 9] = [
        "CPU", "GPU", "MEMORY", "DISK", "NET", "PING", "DATE", "UPTIME", "WEATHER",
    ];
    pub const ALL: [Self; 42] = [
        Self::Cpu,
        Self::Gpu,
        Self::Ram,
        Self::CpuLoad1,
        Self::CpuLoad5,
        Self::CpuLoad15,
        Self::CpuFrequency,
        Self::CpuTemperature,
        Self::GpuTemperature,
        Self::CpuFan,
        Self::GpuFan,
        Self::GpuMemoryUsed,
        Self::GpuMemoryTotal,
        Self::GpuMemoryPercent,
        Self::GpuFrequency,
        Self::GpuFps,
        Self::RamUsed,
        Self::RamFree,
        Self::RamTotal,
        Self::SwapPercent,
        Self::DiskPercent,
        Self::DiskUsed,
        Self::DiskFree,
        Self::DiskTotal,
        Self::EthernetDownload,
        Self::EthernetDownloaded,
        Self::EthernetUpload,
        Self::EthernetUploaded,
        Self::WifiDownload,
        Self::WifiDownloaded,
        Self::WifiUpload,
        Self::WifiUploaded,
        Self::Ping,
        Self::Date,
        Self::Time,
        Self::Uptime,
        Self::UptimeSeconds,
        Self::WeatherTemperature,
        Self::WeatherTemperatureFelt,
        Self::WeatherUpdateTime,
        Self::WeatherHumidity,
        Self::WeatherDescription,
    ];

    /// Returns the static `Spec` metadata entry for this `Metric`.
    fn spec(self) -> Spec {
        // Choice: centralize metadata in a single lookup table covering all metrics.
        match self {
            // Core usage percentages.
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
            // CPU load averages, temperatures, and fans.
            Self::CpuLoad1 => spec!(
                MetricCpuLoad1,
                "Charge CPU 1m",
                ["CPU", "LOAD", "ONE"],
                "TEXT",
                "25%",
                "100%",
                25.0,
                100,
                Text
            ),
            Self::CpuLoad5 => spec!(
                MetricCpuLoad5,
                "Charge CPU 5m",
                ["CPU", "LOAD", "FIVE"],
                "TEXT",
                "20%",
                "100%",
                20.0,
                100,
                Text
            ),
            Self::CpuLoad15 => spec!(
                MetricCpuLoad15,
                "Charge CPU 15m",
                ["CPU", "LOAD", "FIFTEEN"],
                "TEXT",
                "15%",
                "100%",
                15.0,
                100,
                Text
            ),
            // Choice: disable radial rendering for CPU frequency values.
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
            // GPU memory and frame rate metrics.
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
            Self::GpuMemoryTotal => spec!(
                MetricGpuMemoryTotal,
                "VRAM totale",
                ["GPU", "MEMORY_TOTAL"],
                "TEXT",
                "16384 M",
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
            // Choice: disable radial rendering for GPU frequency values.
            Self::GpuFrequency => spec!(
                MetricGpuFrequency,
                "Fréq. GPU",
                ["GPU", "FREQUENCY"],
                "TEXT",
                "2.10 GHz",
                "9.99 GHz",
                2.1,
                4,
                WithoutCircle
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
                All
            ),
            // RAM usage metrics.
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
            // Choice: exclude plain text presentation for swap percentage.
            Self::SwapPercent => spec!(
                MetricSwapPercent,
                "Swap %",
                ["MEMORY", "SWAP"],
                "PERCENT_TEXT",
                "20%",
                "100%",
                20.0,
                100,
                WithoutText
            ),
            // Disk usage metrics.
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
            // Choice: allow only text and history graphs for Ethernet throughput rates.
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
            Self::EthernetDownloaded => spec!(
                MetricEthernetDownloaded,
                "Ethernet reçu",
                ["NET", "ETH", "DOWNLOADED"],
                "TEXT",
                "4.8 G",
                "999.9 G",
                0.0,
                100,
                Text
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
            Self::EthernetUploaded => spec!(
                MetricEthernetUploaded,
                "Ethernet envoyé",
                ["NET", "ETH", "UPLOADED"],
                "TEXT",
                "1.2 G",
                "999.9 G",
                0.0,
                100,
                Text
            ),
            // Choice: allow only text and history graphs for Wi-Fi throughput rates.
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
            Self::WifiDownloaded => spec!(
                MetricWifiDownloaded,
                "Wi-Fi reçu",
                ["NET", "WLO", "DOWNLOADED"],
                "TEXT",
                "1.5 G",
                "999.9 G",
                0.0,
                100,
                Text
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
            Self::WifiUploaded => spec!(
                MetricWifiUploaded,
                "Wi-Fi envoyé",
                ["NET", "WLO", "UPLOADED"],
                "TEXT",
                "420 M",
                "999.9 G",
                0.0,
                100,
                Text
            ),
            // Network latency metric.
            Self::Ping => spec!(
                MetricPing,
                "Ping",
                ["PING"],
                "TEXT",
                "18 ms",
                "999 ms",
                18.0,
                150,
                All
            ),
            // Date and time metrics; date uses a localized sample string.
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
            // System uptime metrics; formatted uptime uses a localized sample string.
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
            Self::UptimeSeconds => spec!(
                MetricUptimeSeconds,
                "Uptime (s)",
                ["UPTIME", "SECONDS"],
                "TEXT",
                "4294036",
                "99999999",
                0.0,
                100,
                Text
            ),
            // Weather metrics.
            Self::WeatherTemperature => spec!(
                MetricWeatherTemperature,
                "Météo temp.",
                ["WEATHER", "TEMPERATURE"],
                "TEXT",
                "17.5°C",
                "-25.0°C",
                17.5,
                50,
                Text
            ),
            Self::WeatherTemperatureFelt => spec!(
                MetricWeatherTemperatureFelt,
                "Météo ressentie",
                ["WEATHER", "TEMPERATURE_FELT"],
                "TEXT",
                "(17.2°C)",
                "(-25.0°C)",
                17.2,
                50,
                Text
            ),
            Self::WeatherUpdateTime => spec!(
                MetricWeatherUpdateTime,
                "Météo MAJ",
                ["WEATHER", "UPDATE_TIME"],
                "TEXT",
                "@15:33",
                "@23:59",
                0.0,
                100,
                Text
            ),
            Self::WeatherHumidity => spec!(
                MetricWeatherHumidity,
                "Météo humidité",
                ["WEATHER", "HUMIDITY"],
                "TEXT",
                "45%",
                "100%",
                45.0,
                100,
                Text
            ),
            Self::WeatherDescription => spec!(
                MetricWeatherDescription,
                "Météo état",
                ["WEATHER", "WEATHER_DESCRIPTION"],
                "TEXT",
                "Cloudy",
                "Partly cloudy",
                0.0,
                100,
                Text
            ),
        }
    }

    /// Returns the localized display label for this `Metric`.
    pub fn label(self) -> &'static str {
        i18n::text(self.spec().message)
    }
    /// Returns the stable serialization key used in project files for this `Metric`.
    pub fn project_key(self) -> &'static str {
        // Choice: version 1 project files use the original French captions as identifiers.
        self.spec().project_key
    }

    /// Returns the theme data path segments identifying this `Metric`.
    pub fn path(self) -> &'static [&'static str] {
        self.spec().path
    }
    /// Returns the top-level group name derived from the first path segment of this `Metric`.
    pub fn group(self) -> &'static str {
        // Choice: reuse the first path segment so group names stay aligned with theme keys.
        self.path()[0]
    }
    /// Returns the maximum reference scale value used to plot this `Metric`.
    pub fn scale_max(self) -> i32 {
        self.spec().max
    }
    /// Returns the simulated preview text for this `Metric` under a given `Scenario`.
    /// - `scenario`: preview scenario selecting idle, normal, live, or maximum text.
    pub fn simulated_text(self, scenario: Scenario) -> &'static str {
        // Select simulated text according to the active preview scenario.
        match scenario {
            // Prefer idle sample text when defined, otherwise fall back to the default sample.
            Scenario::Idle => self
                .idle_sample()
                .map_or_else(|| self.spec().sample, |(text, _)| text),
            // Choice: reuse the default sample text for both load and live preview modes.
            Scenario::Load | Scenario::Live => self.spec().sample,
            // Use localized worst-case text for date and uptime, or the metric's fitting text.
            Scenario::Maximum => match self {
                // Use the localized maximum-width date sample.
                Self::Date => tr!(DateFitting),
                // Use the localized maximum-width uptime sample.
                Self::Uptime => tr!(UptimeFitting),
                // Fall back to the static fitting string for all other metrics.
                _ => self.fitting_text(),
            },
        }
    }
    /// Returns the worst-case sample string used to size text bounds for this `Metric`.
    pub fn fitting_text(self) -> &'static str {
        self.spec().fitting
    }

    /// Returns the simulated numeric value for this `Metric` for a scenario and presentation.
    /// - `scenario`: preview scenario selecting idle, normal, live, or maximum value.
    /// - `style`: presentation style controlling whether the value is truncated.
    pub fn simulated_value(self, scenario: Scenario, style: Presentation) -> f64 {
        // Resolve the raw simulated value based on the preview scenario.
        let value = match scenario {
            // Prefer the idle numeric sample when defined, otherwise fall back to the default.
            Scenario::Idle => self
                .idle_sample()
                .map_or_else(|| self.spec().number, |(_, value)| value),
            // Choice: reuse the default numeric sample for both load and live preview modes.
            Scenario::Load | Scenario::Live => self.spec().number,
            // Use the metric's maximum scale value in maximum preview mode.
            Scenario::Maximum => f64::from(self.scale_max()),
        };
        // Choice: truncate bar values to whole steps to match discrete bar rendering.
        if style == Presentation::Bar {
            value.trunc()
        // Keep the fractional value for non-bar presentations.
        } else {
            value
        }
    }

    /// Returns an optional idle text and numeric sample pair for this `Metric`.
    fn idle_sample(self) -> Option<(&'static str, f64)> {
        // Choice: provide lighter idle overrides only for dynamic metrics that change at rest.
        Some(match self {
            Self::Cpu => ("5%", 5.0),
            Self::Gpu => ("2%", 2.0),
            Self::Ram => ("12%", 12.0),
            Self::CpuLoad1 => ("3%", 3.0),
            Self::CpuLoad5 => ("4%", 4.0),
            Self::CpuLoad15 => ("5%", 5.0),
            Self::CpuFrequency => ("0.80 GHz", 0.8),
            Self::GpuFrequency => ("0.40 GHz", 0.4),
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
            Self::Ping => ("12 ms", 12.0),
            Self::EthernetDownload
            | Self::EthernetUpload
            | Self::WifiDownload
            | Self::WifiUpload => ("0 B/s", 0.0),
            // Return `None` for metrics without a distinct idle override.
            _ => return None,
        })
    }

    /// Returns the theme configuration key for this `Metric` under the given `Presentation`.
    /// - `style`: presentation style whose corresponding theme key is requested.
    pub fn key(self, style: Presentation) -> &'static str {
        // Map each presentation style to its corresponding theme key.
        match style {
            // Use the metric-specific key for plain value text.
            Presentation::Value => self.spec().value_key,
            // Use the shared bar graph key.
            Presentation::Bar => "GRAPH",
            // Use the shared radial gauge key.
            Presentation::Radial => "RADIAL",
            // Use the shared history line graph key.
            Presentation::History => "LINE_GRAPH",
        }
    }

    /// Reports whether this `Metric` supports rendering in the given `Presentation`.
    /// - `style`: presentation style to check for compatibility.
    pub fn supports(self, style: Presentation) -> bool {
        // Check compatibility against the metric's allowed format set.
        match self.spec().formats {
            // Allow every presentation style.
            Formats::All => true,
            // Choice: upstream 3.10 gives its radial renderer a string for CPU frequency.
            Formats::WithoutCircle => style != Presentation::Radial,
            // Exclude plain value text presentation.
            Formats::WithoutText => style != Presentation::Value,
            // Allow only plain value text and history line graph presentations.
            Formats::TextAndHistory => matches!(style, Presentation::Value | Presentation::History),
            // Allow only plain value text presentation.
            Formats::Text => style == Presentation::Value,
        }
    }

    /// Returns the default `Presentation` style for this `Metric`.
    pub fn default_presentation(self) -> Presentation {
        // Choice: prefer plain value text when supported, otherwise fall back to a bar graph.
        if self.supports(Presentation::Value) {
            Presentation::Value
        // Fall back to bar presentation when text value is unsupported.
        } else {
            Presentation::Bar
        }
    }

    /// Returns the default polling interval in seconds for this `Metric`.
    pub fn default_interval(self) -> i32 {
        // Choice: poll weather every 5 minutes and all other metrics every second.
        if self.group() == "WEATHER" { 300 } else { 1 }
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
