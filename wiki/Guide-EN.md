# Getting started and using the canvas

[Home](Home) · **English** · [Français](Guide-FR) · [Deutsch](Guide-DE) · [Español](Guide-ES)

## Run on Linux

Install Rust 1.92 or later, `pkg-config`, and the GTK4 development files (GTK 4.6 or later). Run this command from the application repository root.

```sh
cargo run --locked
```

## Build a first layout

1. Use the two lists in the header to choose a [screen size and orientation](Screens-EN).
2. Drop a PNG or JPEG onto the canvas, or use **Background** in the bottom palette to open an image.
3. Drag a **CPU** block onto the canvas. Use the category list in the palette to find CPU frequency, temperatures, fan speeds, memory, disk, network, date, time, and uptime.
4. Drag a color or a compatible **Value**, **Bar**, **Circle**, or **History** style from **Appearance** onto a metric. The canvas uses simulated readings.
5. Drag a **Label** block to place text, or drop a UTF-8 `.txt` file onto the canvas to create a custom label. Drop the file onto an existing label to replace its text.

## Position and group elements

- Drag an element to move it. Use its blue corner handle to resize it, or enter **X**, **Y**, **Width**, and **Height** under **Geometry (px)**. Press **Enter** to apply a value. The padlock links width and height to preserve proportions.
- Use **Ctrl + click** to select several elements. **Align** and **Match size** use the last selected element as the reference. **Distribute** evens the gaps between at least three elements along the chosen axis.
- Choose **Group → Group** to combine the selected elements. Drag a member to move the group. Use the group’s corner handle to resize the layout together. Groups and their proportions setting are saved in the project.
- Drag rows in **Layers** to reorder them or into the delete area to remove them.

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

The zoom percentage and **Fit** button are below the canvas. Next, see [Projects, import, and export](Themes-EN).
