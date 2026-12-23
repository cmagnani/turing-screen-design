# Turing Screen Design

**English** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md)

A standalone Linux editor for creating [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python) themes. Built with Rust and GTK4, it lets you design backgrounds, labels, and system metrics in a tabbed ribbon workspace, preview simulated states, verify export readiness, and reopen exported themes without losing editability.

## Features

- All 11 screen sizes supported by Turing Smart Screen Python 3.10.0, with portrait and landscape layouts and circular previews for round displays.
- 23 CPU, GPU (including VRAM used), memory, disk, network, clock, and uptime metrics with compatible value, bar, circular gauge, and history graph styles.
- Collapsible ribbon interface with click-or-drag block insertion, precise geometry controls, alignment, equal spacing, hierarchical collapsible **Layers** with inline renaming, grouping, and undo.
- **Block settings** inspector with inline label text, style selector, searchable catalog of 38 built-in fonts, automatic or explicit font size (1–128 px), 9-position text anchor, full RGB color picker, and background/label visibility toggles.
- **Preview** mode with **Idle**, **Under load**, and **Maximum values** scenarios, toggleable **Outlines** while editing, and live **Theme checks** (including visible-area validation for round and 9.2″ displays).
- Automatic saving to `.turing-project` files, project renaming, direct file opening from the command line or file manager, and re-editable exports containing `theme.turing-project`.

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run the following command from the repository root.

```sh
cargo run --locked
```

You can also pass a `.turing-project` file, a `theme.yaml` file, or a theme folder as a command-line argument (or open it directly from your file manager).

## Create and export a theme

1. Choose a screen size and orientation under **View → Screen**, then drop a PNG or JPEG background onto the canvas (or click **Background** in **Home** or **Essentials**).
2. Insert **Text** and metric blocks from **Essentials** or the category tabs by clicking (centered) or dragging onto the canvas. Customize them in **Block settings** on the right, or expand **Drag styles and colors** to drop styles and preset swatches directly onto a block.
3. Arrange elements using **Arrange** (or **Home → Layout**), **Geometry (px)**, and the **Layers** tree. Use **Ctrl + mouse wheel** to zoom, **Space + drag** to pan, and the zoom controls (**−**, percentage, **+**, **Fit**) in **Home** or **View**.
4. Toggle **Outlines** in **View** if helpful while editing, and click **Preview** in the ribbon quick-access bar, **Home**, or **View** to inspect **Idle**, **Under load**, and **Maximum values**. Resolve any alerts shown by **Theme checks** in the header.
5. Optionally use **Rename** in **File** or **Home** to name the project, then click **Export** or drop a destination folder onto that button. Named projects export to a subfolder matching the project name (adding `-2`, `-3`, … if it already exists); unnamed projects use `turing-design-…`. The folder contains `theme.yaml`, `background.png`, and a checksummed `theme.turing-project` snapshot. To install the theme, choose Turing Smart Screen Python’s `res/themes` folder as the destination.

To continue editing an unmodified export or start from an existing theme, open its `theme.yaml`, its `theme.turing-project`, or drop its folder onto the canvas. Unmodified Turing Screen Design exports reopen as an exact detached copy; external or modified themes are imported from YAML with a summary of any skipped items.

## Settings and updates

The **File** tab provides the **Colors** quick menu (**Clay**, **Sage**, **Slate**) and **Settings**, where you can choose the interface language, color theme, and default screen size and orientation for new projects. The interface follows the system language and supports English, French, German, and Spanish (falling back to English for other languages). Manual language changes take effect after restarting the editor.

Click **About** in the top-right quick-access bar to view the installed version, compatibility target (`Turing Smart Screen Python 3.10.0`), and repository link. The editor checks GitHub automatically at startup and shows an indicator dot and dismissible banner with a **View release** link when a newer version is available.
