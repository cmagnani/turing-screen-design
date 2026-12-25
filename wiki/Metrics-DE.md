# Messwerte, eigene Sensoren und erweiterte Optionen

[Startseite](Home) · [Erste Schritte](Guide-DE) · [Projekte und Designs](Themes-DE) · [Bildschirme und Einstellungen](Screens-DE) · [English](Metrics-EN) · [Français](Metrics-FR) · **Deutsch** · [Español](Metrics-ES)

Turing Screen Design enthält **30 integrierte Messwerte** für Turing Smart Screen Python 3.10.0, Unterstützung für **eigene Sensoren (`CUSTOM`)** sowie **Erweiterte Optionen** je Blocktyp.

## Integrierte Messwerte (30)

Die Tabelle nennt das Register im Menüband, den in `theme.yaml` exportierten `STATS`-Pfad (ggf. mit Textfeld), die kompatiblen Stile und ob das Szenario **Live (Linux)** reale Systemwerte aus `/proc`, `sysfs`/`hwmon`, dem Dateisystem `/` oder der Systemuhr liest.

### CPU und GPU

| Gruppe | Messwert | `STATS`-Pfad | Kompatible Stile | Live (Linux) |
| --- | --- | --- | --- | --- |
| Prozessor | **CPU** | `CPU / PERCENTAGE` | Wert, Balken, Kreis, Verlauf | Ja (`/proc/stat`) |
| Prozessor | **CPU-Takt** | `CPU / FREQUENCY` | Wert, Balken, Verlauf | Ja (`cpufreq` / `/proc/cpuinfo`) |
| Prozessor | **CPU-Temp.** | `CPU / TEMPERATURE` | Wert, Balken, Kreis, Verlauf | Ja (`hwmon` / `thermal_zone0`) |
| Prozessor | **CPU-Lüfter** | `CPU / FAN_SPEED` | Wert, Balken, Kreis, Verlauf | Simuliert |
| Grafikkarte | **GPU** | `GPU / PERCENTAGE` | Wert, Balken, Kreis, Verlauf | Simuliert |
| Grafikkarte | **VRAM belegt** | `GPU / MEMORY_USED` | Wert | Simuliert |
| Grafikkarte | **VRAM %** | `GPU / MEMORY_PERCENT` | Wert, Balken, Kreis, Verlauf | Simuliert |
| Grafikkarte | **GPU-Temp.** | `GPU / TEMPERATURE` | Wert, Balken, Kreis, Verlauf | Ja (`hwmon`: `amdgpu`/`nouveau`/`radeon`) |
| Grafikkarte | **GPU-Lüfter** | `GPU / FAN_SPEED` | Wert, Balken, Kreis, Verlauf | Simuliert |
| Grafikkarte | **GPU-FPS** | `GPU / FPS` | Wert, Balken, Verlauf | Simuliert |

### Speicher und Laufwerk

| Gruppe | Messwert | `STATS`-Pfad | Kompatible Stile | Live (Linux) |
| --- | --- | --- | --- | --- |
| Speicher | **RAM** | `MEMORY / VIRTUAL` (`PERCENT_TEXT`) | Wert, Balken, Kreis, Verlauf | Ja (`/proc/meminfo`) |
| Speicher | **RAM belegt** | `MEMORY / VIRTUAL` (`USED`) | Wert | Ja (`/proc/meminfo`) |
| Speicher | **RAM frei** | `MEMORY / VIRTUAL` (`FREE`) | Wert | Ja (`/proc/meminfo`) |
| Speicher | **RAM gesamt** | `MEMORY / VIRTUAL` (`TOTAL`) | Wert | Ja (`/proc/meminfo`) |
| Speicher | **Swap %** | `MEMORY / SWAP` (`PERCENT_TEXT`) | Wert, Balken, Kreis, Verlauf | Ja (`/proc/meminfo`) |
| Speicher | **Swap belegt** | `MEMORY / SWAP` (`USED`) | Wert | Ja (`/proc/meminfo`) |
| Speicher | **Swap frei** | `MEMORY / SWAP` (`FREE`) | Wert | Ja (`/proc/meminfo`) |
| Speicher | **Swap gesamt** | `MEMORY / SWAP` (`TOTAL`) | Wert | Ja (`/proc/meminfo`) |
| Laufwerk | **Laufwerk %** | `DISK / USED` (`PERCENT_TEXT`) | Wert, Balken, Kreis, Verlauf | Ja (`/` Dateisystem) |
| Laufwerk | **Laufwerk belegt** | `DISK / USED` (`TEXT`) | Wert | Ja (`/` Dateisystem) |
| Laufwerk | **Laufwerk frei** | `DISK / FREE` (`TEXT`) | Wert | Ja (`/` Dateisystem) |
| Laufwerk | **Laufwerk gesamt** | `DISK / TOTAL` (`TEXT`) | Wert | Ja (`/` Dateisystem) |

### Netzwerk

| Gruppe | Messwert | `STATS`-Pfad | Kompatible Stile | Live (Linux) |
| --- | --- | --- | --- | --- |
| Ethernet | **Ethernet ↓** | `NET / ETH / DOWNLOAD` | Wert, Verlauf | Ja (`/proc/net/dev`) |
| Ethernet | **Ethernet ↑** | `NET / ETH / UPLOAD` | Wert, Verlauf | Ja (`/proc/net/dev`) |
| Ethernet | **Ping** | `NET / PING` | Wert, Verlauf | Simuliert |
| WLAN | **WLAN ↓** | `NET / WLO / DOWNLOAD` | Wert, Verlauf | Ja (`/proc/net/dev`) |
| WLAN | **WLAN ↑** | `NET / WLO / UPLOAD` | Wert, Verlauf | Ja (`/proc/net/dev`) |

### Datum und Uhrzeit

| Gruppe | Messwert | `STATS`-Pfad | Kompatible Stile | Live (Linux) |
| --- | --- | --- | --- | --- |
| Uhr | **Datum** | `DATE / DAY` | Wert | Ja (Systemuhr) |
| Uhr | **Uhrzeit** | `DATE / HOUR` | Wert | Ja (Systemuhr) |
| System | **Laufzeit** | `UPTIME / FORMATTED` | Wert | Ja (`/proc/uptime`) |

## Eigene Sensoren (`CUSTOM`)

Über **Datum und Uhrzeit → Eigener Sensor** fügen Sie einen Block für Werte hinzu, die von einem eigenen Skript in Turing Smart Screen Python bereitgestellt werden.

- **Sensorname (CUSTOM)**: Bezeichner unter `STATS / CUSTOM / <name>` in `theme.yaml`.
- **Beispielwert**: Vorschautext auf der Arbeitsfläche beim Bearbeiten und in der Vorschau.
- **Kompatible Stile**: **Wert**, **Balken**, **Kreis** und **Verlauf** mit denselben Schrift-, Farb- und erweiterten Optionen wie integrierte Messwerte.
- Eigene Sensoren bleiben beim Import einer `theme.yaml` und beim Wiederöffnen einer `.turing-project`-Datei vollständig erhalten.

## Erweiterte Optionen je Blocktyp

Klappen Sie **Erweiterte Optionen** in den **Blockeinstellungen** aus, um Darstellung und YAML-Export genau anzupassen.

| Blocktyp | Option | Beschreibung |
| --- | --- | --- |
| Messwert (allgemein) | **Einheit anzeigen** | Einheit (`%`, `°C`, `GHz`, …) ein- oder ausblenden |
| Messwert (allgemein) | **Intervall (s)** | Aktualisierungsintervall für `INTERVAL` |
| Messwert (allgemein) | **Min.-Wert** / **Max.-Wert** | Eigene Skalengrenzen für Balken, Anzeigen und Verlauf |
| Messwert (allgemein) | **Messwert-Beschriftung** | Eigener Beschriftungstext für den Messwert |
| Messwert (allgemein) | **Beschriftungsfarbe** | Separate RGB-Farbe für die Beschriftung |
| Messwert (allgemein) | **Blockhintergrund** | Eigene RGB-Hintergrundfarbe für den Block |
| Balken | **Balkenrahmen** | Rahmen um den Fortschrittsbalken ein-/ausblenden |
| Balken | **Spurfarbe** | RGB-Farbe des leeren Balkenbereichs |
| Uhr / Datum | **Format** | Benutzerdefiniertes Datums-/Uhrzeitformat |
| Kreisanzeige | **Startwinkel** / **Endwinkel** | Bogenwinkel in Grad (z. B. `135°` bis `45°` für eine 270°-Anzeige) |
| Kreisanzeige | **Im Uhrzeigersinn** | Richtung des Fortschrittsbogens |
| Kreisanzeige | **Bogenstärke** | Strichstärke des Rings |
| Kreisanzeige | **Wert anzeigen** | Mittleren Textwert ein- oder ausblenden |
| Kreisanzeige | **Spur anzeigen** | Hintergrundring ein- oder ausblenden |
| Verlaufsdiagramm | **Verlaufspunkte** | Anzahl gespeicherter Messpunkte (`HISTORY_SIZE`) |
| Verlaufsdiagramm | **Autoskalierung** | Y-Achse automatisch an aktuelle Werte anpassen |
| Verlaufsdiagramm | **Linienstärke** | Dicke der Diagrammlinie (`LINE_WIDTH`) |
| Verlaufsdiagramm | **Achsen anzeigen** / **Achsenfarbe** | Achsen ein-/ausblenden und RGB-Farbe festlegen |
| Formen (Register **Zeichnen**) | **Gefüllt** | Form füllen oder nur Umriss zeichnen |
| Formen (Register **Zeichnen**) | **Stärke (px)** | Umriss- oder Linienstärke (**1–64 px**) |
| Formen (Register **Zeichnen**) | **Deckkraft (%)** | Transparenz der Form (**0–100 %**) |
| Formen (Register **Zeichnen**) | **Radius (px)** | Eckenradius für abgerundete Karten und Rechtecke |

Weiter geht es mit [Projekte, Import und Export](Themes-DE) oder [Bildschirme und Einstellungen](Screens-DE).
