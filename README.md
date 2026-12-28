# Turing Screen Design

**English** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Wiki](https://github.com/cmagnani/turing-screen-design/wiki)

A standalone Linux editor for creating [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python) themes. Built with Rust and GTK4, it lets you start from built-in templates, design backdrops, vector shapes, image layers, labels, and system metrics in a 10-tab ribbon workspace, preview simulated or live Linux readings, verify export readiness, reopen exported themes losslessly, and install & test directly in Turing Smart Screen Python.

## Features

- All 11 screen sizes supported by Turing Smart Screen Python 3.10.0, with portrait and landscape layouts and circular/9.2″ visible-area previews.
- **6 starter templates** (**File → Templates…**) passing all export checks out of the box (3.5″ portrait, two 3.5″ landscape layouts, 5″ landscape, 2.1″/2.8″ round, and 9.2″ landscape).
- **42 built-in metrics** across CPU (including 1m/5m/15m load), GPU (VRAM used/total/%, frequency, FPS), RAM, Swap, disk, network (rates, totals, Ping), clock, uptime, and **Weather** (temperature, feels like, humidity, condition, update time), plus **custom sensors (`CUSTOM`)**.
- **Theme metadata & advanced widget options**: configure **Author** and **Backplate LED** (`RGB_LED`) under **View → Theme**, plus per-block **Min width**, **Reverse direction** for bars, and radial **Segments**, **Segment gap**, **Rounded caps**, **Text offset**, and **Crop box**.
- **Draw tab & image layers**: vector shapes (**Square**, **Circle**, **Line**) with fill, thickness (1–64 px), opacity, rounded corners, and 12 swatches, plus PNG/JPEG/SVG image layers (`STATIC_IMAGES`).
- **Backdrop styles & effects**: solid fill, linear or radial gradients (with angle), background dim (%), and blur (px).
- Collapsible 10-tab ribbon with click-or-drag insertion, marquee multi-selection, **Grid** & **Snap** (4/8/10/16 px), copy/paste & copy/paste style, align/distribute, collapsible **Layers** with inline renaming and per-layer **Hide/Lock**, and 50-step **Undo / Redo**.
- **Block settings** inspector with inline label text, style selector, searchable catalog of 38 built-in fonts with live preview, explicit font size (1–128 px) or **Auto**, 9-position text anchor, full RGB picker, automatic **Background palette** (5 dominant colors), canvas **Eyedropper**, and collapsible **Advanced options**.
- **Preview** mode with **Idle**, **Under load**, **Maximum values**, and **Live (Linux)** scenarios, toggleable **Outlines** while editing, and live **Theme checks**.
- Manual saving (**Save** / **Ctrl + S**, **Save as…** / **Ctrl + Shift + S**) with **(Modified)** indicator and unsaved-changes prompts, **Recent** projects (up to 8), project renaming, re-editable exports containing `theme.turing-project`, and one-click **Install & Test** into Turing Smart Screen Python.

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run the following command from the repository root.

```sh
cargo run --locked
```

You can also pass a `.turing-project` file, a `theme.yaml` file, or a theme folder as a command-line argument (or open it directly from your file manager).

## Create, export, and test a theme

1. Start from **File → Templates…** or choose a screen size and orientation under **View → Screen**, then drop a PNG/JPEG background or style the backdrop under **View → Backdrop**.
2. Insert **Text**, **Add image** layers (PNG, JPEG, SVG), metric blocks, **Custom sensor**, or **Draw** shapes by clicking (centered) or dragging onto the canvas. Customize them in **Block settings** (including **Background palette**, **Eyedropper**, and **Advanced options**).
3. Arrange elements using marquee selection, **View → Grid**, **Home** clipboard controls, **Arrange**, **Geometry (px)**, and **Layers** (hide/lock, group, rename). Use **Ctrl + mouse wheel** to zoom, **Space + drag** to pan, and **Undo / Redo** (`Ctrl + Z` / `Ctrl + Shift + Z`).
4. Toggle **Outlines** in **View** if helpful while editing, and click **Preview** to inspect **Idle**, **Under load**, **Maximum values**, or **Live (Linux)**. Resolve any alerts shown by **Theme checks** in the header.
5. Click **Export** to write `theme.yaml`, `background.png`, and a checksummed `theme.turing-project` snapshot (shapes are baked into `background.png` while staying editable in `theme.turing-project`), or click **File → Install & Test** after setting your Turing Smart Screen Python folder in **Settings**.

To continue editing an unmodified export or start from an existing theme, open its `theme.yaml`, its `theme.turing-project`, or drop its folder onto the canvas. The editor infers the project name from the folder (or custom YAML filename) and leaves the project clean until you click **Save** (**Ctrl + S**) or **Save as…** (**Ctrl + Shift + S**).

## Settings and updates

The **File** tab provides the **Colors** quick menu (**Clay**, **Sage**, **Slate**) and **Settings**, where you can configure the interface language, color theme, default screen size and orientation, **Default font** (with preview), **Default font size**, default color, and **Turing Smart Screen Python folder**. The interface supports English, French, German, and Spanish (following the system language and falling back to English). Manual language changes take effect after restarting the editor.

Click **About** in the top-right quick-access bar to view the installed version, compatibility target (`Turing Smart Screen Python 3.10.0`), and repository link. The editor checks GitHub automatically at startup and shows an indicator dot and dismissible banner with a **View release** link when a newer version is available.

For full documentation, see the [multilingual project Wiki](https://github.com/cmagnani/turing-screen-design/wiki).
