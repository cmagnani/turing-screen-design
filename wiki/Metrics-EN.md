# Metrics, custom sensors, and advanced options

[Home](Home) · [Getting started](Guide-EN) · [Projects and themes](Themes-EN) · [Displays and settings](Screens-EN) · **English** · [Français](Metrics-FR) · [Deutsch](Metrics-DE) · [Español](Metrics-ES)

Turing Screen Design includes **30 built-in metrics** matching Turing Smart Screen Python 3.10.0, support for **custom sensors (`CUSTOM`)**, and per-block **Advanced options**.

## Built-in metrics (30)

The table lists each metric’s ribbon tab, its `theme.yaml` `STATS` path (and default text field where applicable), compatible block styles, and whether the **Live (Linux)** preview scenario reads real system values from `/proc`, `sysfs`/`hwmon`, disk stats, or the local clock.

### CPU and GPU

| Group | Metric | `STATS` path | Compatible styles | Live (Linux) |
| --- | --- | --- | --- | --- |
| Processor | **CPU** | `CPU / PERCENTAGE` | Value, Bar, Circle, History | Yes (`/proc/stat`) |
| Processor | **CPU freq.** | `CPU / FREQUENCY` | Value, Bar, History | Yes (`cpufreq` / `/proc/cpuinfo`) |
| Processor | **CPU temp.** | `CPU / TEMPERATURE` | Value, Bar, Circle, History | Yes (`hwmon` / `thermal_zone0`) |
| Processor | **CPU fan** | `CPU / FAN_SPEED` | Value, Bar, Circle, History | Simulated |
| Graphics card | **GPU** | `GPU / PERCENTAGE` | Value, Bar, Circle, History | Simulated |
| Graphics card | **VRAM used** | `GPU / MEMORY_USED` | Value | Simulated |
| Graphics card | **VRAM %** | `GPU / MEMORY_PERCENT` | Value, Bar, Circle, History | Simulated |
| Graphics card | **GPU temp.** | `GPU / TEMPERATURE` | Value, Bar, Circle, History | Yes (`hwmon`: `amdgpu`/`nouveau`/`radeon`) |
| Graphics card | **GPU fan** | `GPU / FAN_SPEED` | Value, Bar, Circle, History | Simulated |
| Graphics card | **GPU FPS** | `GPU / FPS` | Value, Bar, History | Simulated |

### Memory and disk

| Group | Metric | `STATS` path | Compatible styles | Live (Linux) |
| --- | --- | --- | --- | --- |
| Memory | **RAM** | `MEMORY / VIRTUAL` (`PERCENT_TEXT`) | Value, Bar, Circle, History | Yes (`/proc/meminfo`) |
| Memory | **RAM used** | `MEMORY / VIRTUAL` (`USED`) | Value | Yes (`/proc/meminfo`) |
| Memory | **RAM free** | `MEMORY / VIRTUAL` (`FREE`) | Value | Yes (`/proc/meminfo`) |
| Memory | **RAM total** | `MEMORY / VIRTUAL` (`TOTAL`) | Value | Yes (`/proc/meminfo`) |
| Memory | **Swap %** | `MEMORY / SWAP` (`PERCENT_TEXT`) | Value, Bar, Circle, History | Yes (`/proc/meminfo`) |
| Memory | **Swap used** | `MEMORY / SWAP` (`USED`) | Value | Yes (`/proc/meminfo`) |
| Memory | **Swap free** | `MEMORY / SWAP` (`FREE`) | Value | Yes (`/proc/meminfo`) |
| Memory | **Swap total** | `MEMORY / SWAP` (`TOTAL`) | Value | Yes (`/proc/meminfo`) |
| Disk | **Disk %** | `DISK / USED` (`PERCENT_TEXT`) | Value, Bar, Circle, History | Yes (`/` filesystem) |
| Disk | **Disk used** | `DISK / USED` (`TEXT`) | Value | Yes (`/` filesystem) |
| Disk | **Disk free** | `DISK / FREE` (`TEXT`) | Value | Yes (`/` filesystem) |
| Disk | **Disk total** | `DISK / TOTAL` (`TEXT`) | Value | Yes (`/` filesystem) |

### Network

| Group | Metric | `STATS` path | Compatible styles | Live (Linux) |
| --- | --- | --- | --- | --- |
| Ethernet | **Ethernet ↓** | `NET / ETH / DOWNLOAD` | Value, History | Yes (`/proc/net/dev`) |
| Ethernet | **Ethernet ↑** | `NET / ETH / UPLOAD` | Value, History | Yes (`/proc/net/dev`) |
| Ethernet | **Ping** | `NET / PING` | Value, History | Simulated |
| Wi-Fi | **Wi-Fi ↓** | `NET / WLO / DOWNLOAD` | Value, History | Yes (`/proc/net/dev`) |
| Wi-Fi | **Wi-Fi ↑** | `NET / WLO / UPLOAD` | Value, History | Yes (`/proc/net/dev`) |

### Date and time

| Group | Metric | `STATS` path | Compatible styles | Live (Linux) |
| --- | --- | --- | --- | --- |
| Clock | **Date** | `DATE / DAY` | Value | Yes (local clock) |
| Clock | **Time** | `DATE / HOUR` | Value | Yes (local clock) |
| System | **Uptime** | `UPTIME / FORMATTED` | Value | Yes (`/proc/uptime`) |

## Custom sensors (`CUSTOM`)

Under **Date and time → Custom sensor**, insert a custom sensor block to display data provided by a custom script in Turing Smart Screen Python.

- **Sensor name (CUSTOM)**: identifier written under `STATS / CUSTOM / <name>` in `theme.yaml`.
- **Sample value**: preview text shown on the canvas while editing or previewing.
- **Compatible styles**: **Value**, **Bar**, **Circle**, and **History**, with the same typography, colors, and advanced options as built-in metrics.
- Custom sensors round-trip cleanly when importing an existing `theme.yaml` or reopening a saved `.turing-project`.

## Advanced options per block type

Expand **Advanced options** in **Block settings** to fine-tune how each block renders and exports to `theme.yaml`.

| Block type | Option | Description |
| --- | --- | --- |
| Metric (common) | **Show unit** | Show or hide the unit suffix (`%`, `°C`, `GHz`, …) |
| Metric (common) | **Interval (s)** | Refresh interval written to `INTERVAL` |
| Metric (common) | **Min value** / **Max value** | Custom scale bounds for bars, gauges, and history graphs |
| Metric (common) | **Metric label text** | Override the caption displayed alongside a metric |
| Metric (common) | **Label color** | Separate RGB color for the metric label |
| Metric (common) | **Block background** | Custom RGB fill behind the block |
| Bar | **Bar outline** | Toggle the border around the progress bar |
| Bar | **Track color** | RGB color for the unfilled bar track |
| Clock / Date | **Format** | Custom date/time display format string |
| Radial gauge | **Start angle** / **End angle** | Arc sweep angles in degrees (e.g., `135°` to `45°` for a 270° gauge) |
| Radial gauge | **Clockwise** | Draw the progress arc clockwise or counter-clockwise |
| Radial gauge | **Arc thickness** | Stroke width of the radial gauge ring |
| Radial gauge | **Show center value** | Show or hide the numeric readout inside the ring |
| Radial gauge | **Show track** | Show or hide the background ring track |
| History graph | **History points** | Number of samples kept (`HISTORY_SIZE`) |
| History graph | **Autoscale** | Automatically fit the Y axis to recent values |
| History graph | **Line width** | Thickness of the plotted curve (`LINE_WIDTH`) |
| History graph | **Show axes** / **Axis color** | Toggle axes and choose their RGB color |
| Shapes (**Draw** tab) | **Filled** | Fill the shape or stroke its outline only |
| Shapes (**Draw** tab) | **Thickness (px)** | Outline or line width (**1–64 px**) |
| Shapes (**Draw** tab) | **Opacity (%)** | Shape transparency (**0–100%**) |
| Shapes (**Draw** tab) | **Radius (px)** | Corner radius for rounded rectangles / cards |

Next, see [Projects, import, and export](Themes-EN) or [Displays and settings](Screens-EN).
