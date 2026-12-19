# Turing Screen Design

**English** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md)

A standalone Linux editor for creating [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python) themes. Built with Rust and GTK4, it lets you arrange backgrounds, labels, and system metrics on a drag-and-drop canvas.

## Features

- All 11 screen sizes supported by Turing Smart Screen Python 3.10.0, with portrait and landscape layouts and circular previews for round displays.
- CPU, GPU, memory, disk, and network metrics with compatible value, bar, circular gauge, and history graph styles. The preview uses simulated readings.
- Precise position and size controls, alignment, equal spacing, grouping, and undo.
- Automatic saving to `.turing-project` files that you can reopen by dropping them onto the canvas.

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run the following command from the repository root.

```sh
cargo run --locked
```

## Create and export a theme

1. Choose a screen size and orientation, then drag a PNG or JPEG background and metric blocks onto the canvas.
2. Arrange the elements. Use **Ctrl + mouse wheel** to zoom, **Space + drag** to pan, and **Fit** to see the entire theme.
3. Use **Export** or drop a destination folder onto that button. The editor creates a `turing-design-…` folder with `theme.yaml` and `background.png`. To install the theme, choose Turing Smart Screen Python’s `res/themes` folder as the destination.

To start from an existing theme, open its `theme.yaml` or drop its folder onto the canvas. The editor reports any items it skips during import.

## Settings

The gear button opens **Settings**, where you can choose the interface language, color theme, and default screen size and orientation for new projects. The interface follows the system language and supports English, French, German, and Spanish. It falls back to English for other languages. Manual language changes take effect after restarting the editor.
