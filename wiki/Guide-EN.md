# Getting started and using the canvas

[Home](Home) · **English** · [Français](Guide-FR) · [Deutsch](Guide-DE) · [Español](Guide-ES) · [Metrics and options](Metrics-EN)

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run this command from the application repository root.

```sh
cargo run --locked
```

You can also pass a `.turing-project` file, a `theme.yaml` file, or a theme folder as an argument, or open it directly from your file manager.

## Build a first layout

The toolbar uses a collapsible 10-tab ribbon (**File**, **Home**, **View**, **Arrange**, **Essentials**, **CPU and GPU**, **Memory and disk**, **Network**, **Date and time**, and **Draw**). Use the chevron button on the top right to collapse or expand it. The quick-access bar next to it keeps **Save**, **Undo**, **Redo**, **Preview scenario** (during preview), **Preview**, and **About** always reachable. The header displays the project name along with a **(Modified)** indicator whenever there are unsaved changes.

![Turing Screen Design workspace with the Essentials ribbon, canvas, and Layers panel](images/guide-workspace.png)

### Start fast from a template

Open **File → Templates…** to start from one of 5 ready-made layouts that pass all export checks out of the box:

- **Compact Modern (3.5″ portrait)**: gradient backdrop with rounded cards and clock.
- **Dark Desk (3.5″ landscape)**: dual 270° gauges for CPU and GPU with RAM/Disk bars.
- **Full Dashboard (5″ landscape)**: history graphs, temperatures, VRAM, network, and clock.
- **Circular Dial (2.1″ / 2.8″ round)**: centered ring gauge tailored to round displays.
- **Panoramic Bar (9.2″ landscape)**: wide strip layout fitted inside 1920 × 462 px.

### Step-by-step layout

1. Go to **View → Screen** to choose a [screen size and orientation](Screens-EN). The header shows the active resolution in pixels.
2. Drop a PNG or JPEG onto the canvas, or click **Background** in **Home** or **Essentials** to open an image. Under **View → Backdrop**, choose a **Solid**, **Linear gradient** (with angle), or **Radial gradient** backdrop fill, and adjust **Dim (%)** or **Blur (px)** to improve foreground readability.
3. Click a block tile to insert it at the center of the canvas, or drag it onto the canvas. **Essentials** contains the most common metrics, **Text**, and **Add image** (PNG, JPEG, and SVG layers); use **CPU and GPU**, **Memory and disk**, **Network**, and **Date and time** for all **30 built-in metrics** and **Custom sensor** (`CUSTOM`). See [Metrics and options](Metrics-EN) for the complete reference.
4. Use the **Draw** tab to insert vector **Shapes** (**Square**, **Circle**, **Line**) with **Filled**, **Thickness (px)** (1–64 px), **Opacity (%)**, **Radius (px)** (rounded corners), 12 color swatches, or a custom RGB color, plus **Add image** layers.
5. Select a block (or several blocks at once for batch editing) to customize it in **Block settings** on the right:
   - **Label text**: edit text inline and click **Apply** (you can also drop a UTF-8 `.txt` file onto the canvas to create a label, or onto an existing label to replace its text).
   - **Style**: pick a compatible **Value**, **Bar**, **Circle**, or **History** style for metric blocks.
   - **Font**: search 38 built-in Turing Smart Screen Python fonts (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC, and Source Han Sans) with a live **Example** preview. Custom fonts from imported themes are preserved.
   - **Size (px)**: leave **Auto** active to fit the block, or turn it off to set an explicit size from **1 to 128 px**.
   - **Text anchor**: pick **Horizontal** (**Left**, **Center**, **Right**) and **Vertical** (**Top**, **Middle**, **Bottom**) for all 9 anchor positions.
   - **Color**, **Background palette**, and **Eyedropper**: choose any RGB color, click one of up to 5 dominant colors extracted automatically from the background image, or activate the eyedropper to pick a color directly from the canvas (**Esc** cancels).
   - **Show block background** and **Show metric label**: toggle visibility where supported.
   - **Advanced options**: expand this section for per-block options (unit visibility, interval, min/max range, bar outline and track color, clock format, radial angles/thickness/direction, history points/autoscale/axes, and more — see [Metrics and options](Metrics-EN)).
6. Alternatively, expand **Drag styles and colors** under **Block settings** to drag style tiles or preset color swatches directly onto a block.

![Block settings panel for a selected metric block](images/guide-block-settings.png)

## Position, grid, clipboard, and layers

- Drag on an empty area of the canvas to draw a **marquee selection** rectangle around multiple elements, or use **Ctrl + click** to toggle individual items. The header displays the count when multiple blocks are selected.
- Drag an element to move it. Use its blue corner handle to resize it, or enter **X**, **Y**, **Width**, and **Height** under **Geometry (px)**. Press **Enter** or leave the field to apply a value; press **Escape** to cancel. The padlock links width and height to preserve proportions.
- Open **View → Grid** to toggle **Show grid**, enable **Snap**, and pick the **Grid step** (**4**, **8**, **10**, or **16 px**).
- Under **Home**, use the clipboard controls to **Copy**, **Paste**, **Copy style**, and **Paste style** across blocks.
- Under **Arrange** (or **Home → Layout**), **Align** and **Match size** use the last selected element as the reference, and **Distribute** evens the gaps between at least three elements along the chosen axis.
- Choose **Group** to combine selected elements (and **Ungroup** to separate them). Drag a member to move the group, and use the group’s corner handle to resize the layout together. Groups and their proportions lock are saved in the project.
- In **Layers**, groups appear as collapsible branches with an expand/collapse arrow. Each row provides **Hide / Show layer** (eye) and **Lock / Unlock layer** (padlock) buttons. Double-click any layer or group name to rename it inline (1–80 printable characters; **Enter** confirms, **Escape** cancels). Drag rows to reorder them, drop an item onto another item to create or join a group, drop into a group, drop onto **Drop outside the group** to extract an item, or drag a layer or group into the delete area to remove it.

![Arrange tab with a selected group highlighted on the canvas and in Layers](images/guide-arrange-layers.png)

## Preview and inspect the canvas

- Toggle **Outlines** in **View** to show or hide dashed outlines around unselected objects while editing.
- Click **Preview** in the ribbon quick-access bar, **Home**, or **View** to hide editing overlays and the inspector. Switch **Preview scenario** between **Idle**, **Under load**, **Maximum values**, and **Live (Linux)** (which reads real CPU, frequency, temperature, RAM, swap, disk, network, uptime, and clock data on Linux). Click **Back to editing** to return.
- Watch **Theme checks** in the header bar for live export readiness (**Theme ready**, **Empty theme**, **1 issue**, or issue count). Click an issue in the popover to select and focus the affected element(s) on the canvas.

![Simulated Preview mode showing the Under load scenario without editing overlays](images/guide-preview.png)

## Canvas shortcuts

| Action | Shortcut |
| --- | --- |
| Move the selection by 1 px | Arrow keys |
| Move the selection by 10 px | Shift + arrow keys |
| Copy / Cut / Paste selection | Ctrl + C / Ctrl + X / Ctrl + V |
| Copy / Paste block style | Ctrl + Shift + C / Ctrl + Shift + V |
| Duplicate selected blocks or groups | Ctrl + D |
| Delete the selection | Delete |
| Save / Save as… | Ctrl + S / Ctrl + Shift + S |
| Undo / Redo | Ctrl + Z / Ctrl + Shift + Z (or Ctrl + Y) |
| Zoom around the pointer | Ctrl + mouse wheel |
| Pan the zoomed view | Hold Space and drag |
| Cancel eyedropper or field edit | Esc |

The zoom controls (**−**, percentage, **+**, and **Fit**) are available in **Home** and **View**. Next, see [Projects, import, and export](Themes-EN).
