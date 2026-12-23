# Getting started and using the canvas

[Home](Home) · **English** · [Français](Guide-FR) · [Deutsch](Guide-DE) · [Español](Guide-ES)

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run this command from the application repository root.

```sh
cargo run --locked
```

You can also pass a `.turing-project` file, a `theme.yaml` file, or a theme folder as an argument, or open it directly from your file manager.

## Build a first layout

The toolbar uses a collapsible tabbed ribbon (**File**, **Home**, **View**, **Arrange**, **Essentials**, **CPU and GPU**, **Memory and disk**, **Network**, and **Date and time**). Use the chevron button on the top right to collapse or expand it. The quick-access bar next to it keeps **Undo**, **Preview scenario** (during preview), **Preview**, and **About** always reachable.

1. Go to **View → Screen** to choose a [screen size and orientation](Screens-EN). The header shows the active resolution in pixels.
2. Drop a PNG or JPEG onto the canvas, or click **Background** in **Home** or **Essentials** to open an image.
3. Click a block tile to insert it at the center of the canvas, or drag it onto the canvas. **Essentials** contains the most common metrics and **Text**; use **CPU and GPU**, **Memory and disk**, **Network**, and **Date and time** for the full set of 23 metrics (including **VRAM used** under **Graphics card**).
4. Select a block to customize it in **Block settings** on the right:
   - **Label text**: edit text inline and click **Apply** (you can also drop a UTF-8 `.txt` file onto the canvas to create a label, or onto an existing label to replace its text).
   - **Style**: pick a compatible **Value**, **Bar**, **Circle**, or **History** style for metric blocks.
   - **Font**: search 38 built-in Turing Smart Screen Python fonts (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC, and Source Han Sans). Custom fonts from imported themes are preserved.
   - **Size (px)**: leave **Auto** active to fit the block, or turn it off to set an explicit size from **1 to 128 px**.
   - **Text anchor**: pick **Horizontal** (**Left**, **Center**, **Right**) and **Vertical** (**Top**, **Middle**, **Bottom**) for all 9 anchor positions.
   - **Color**: choose any RGB color.
   - **Show block background** and **Show metric label**: toggle visibility where supported.
5. Alternatively, expand **Drag styles and colors** under **Block settings** to drag style tiles or one of 5 preset color swatches directly onto a block.

## Position, group, and manage layers

- Drag an element to move it. Use its blue corner handle to resize it, or enter **X**, **Y**, **Width**, and **Height** under **Geometry (px)**. Press **Enter** or leave the field to apply a value; press **Escape** to cancel. The padlock links width and height to preserve proportions.
- Use **Ctrl + click** to select several elements. Under **Arrange** (or **Home → Layout**), **Align** and **Match size** use the last selected element as the reference, and **Distribute** evens the gaps between at least three elements along the chosen axis.
- Choose **Group** to combine selected elements (and **Ungroup** to separate them). Drag a member to move the group, and use the group’s corner handle to resize the layout together. Groups and their proportions lock are saved in the project.
- In **Layers**, groups appear as collapsible branches with an expand/collapse arrow. Double-click any layer or group name to rename it inline (1–80 printable characters; **Enter** confirms, **Escape** cancels). Drag rows to reorder them, drop an item onto another item to create or join a group, drop into a group, drop onto **Drop outside the group** to extract an item, or drag a layer or group into the delete area to remove it.

## Preview and inspect the canvas

- Toggle **Outlines** in **View** to show or hide dashed outlines around unselected objects while editing.
- Click **Preview** in the ribbon quick-access bar, **Home**, or **View** to hide editing overlays and the inspector. Switch **Preview scenario** between **Idle**, **Under load**, and **Maximum values**. Click **Back to editing** to return.
- Watch **Theme checks** in the header bar for live export readiness (**Theme ready**, **Empty theme**, **1 issue**, or issue count). Click an issue in the popover to select and focus the affected element(s) on the canvas.

## Canvas shortcuts

| Action | Shortcut |
| --- | --- |
| Move the selection by 1 px | Arrow keys |
| Move the selection by 10 px | Shift + arrow keys |
| Duplicate selected blocks or groups | Ctrl + D |
| Delete the selection | Delete |
| Undo | Ctrl + Z |
| Zoom around the pointer | Ctrl + mouse wheel |
| Pan the zoomed view | Hold Space and drag |

The zoom controls (**−**, percentage, **+**, and **Fit**) are available in **Home** and **View**. Next, see [Projects, import, and export](Themes-EN).
