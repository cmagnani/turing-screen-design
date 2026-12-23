# Projects, import, and export

[Home](Home) · [Getting started](Guide-EN) · **English** · [Français](Themes-FR) · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Save, rename, and reopen a project

Edits are saved automatically in an editable `.turing-project` file. It stores the display profile, layers, custom layer and group names, styles, fonts, explicit font sizes, 9-position text anchors, groups, and embedded background. Use **Projects folder** under **File** to open its location. By default, the folder is `~/.local/share/turing-screen-design/projects`, or `$XDG_DATA_HOME/turing-screen-design/projects` if a custom data directory is set.

Use **Rename** in **File** or **Home** to rename the current project file (1–100 characters; no path separators, control characters, or leading dot; existing projects are never overwritten).

Drop the project file onto the canvas, select it with **Open**, or pass it as a command-line argument (or open it from your file manager) to continue editing. If an open project was changed elsewhere or can no longer be written, the editor saves your changes as a copy in the projects folder. **Ctrl + Z** can undo up to 50 changes from the current editing session.

## Import or reopen an existing theme

Use **Open** to select a theme’s `theme.yaml` or `theme.turing-project`, drop the file or its enclosing folder onto the canvas, or pass it on the command line. Keep the referenced images alongside the theme in their original relative locations.

- **Unmodified Turing Screen Design exports**: when the SHA-256 checksums stored in `theme.yaml` match `background.png` and `theme.turing-project`, the editor restores the exact editable project (original wallpaper, groups, custom names, and settings) as a detached copy without altering the exported folder.
- **External or modified themes**: the editor creates a new project from `theme.yaml`. Static images are combined into the background, and supported text and metric blocks (including fonts, explicit sizes, 9-position anchors, **VRAM used**, and radial/history options) remain editable. The import summary reports skipped items, such as unsupported sensors or missing images.

## Export, install, and preview a theme

1. Check **Theme checks** in the header to ensure the theme is ready for export.
2. Click **Export** in **File** or **Home** and select a local folder, or drop the folder onto that button.
3. The editor creates a subfolder named after your project (adding `-2`, `-3`, … if a folder with that name already exists), or `turing-design-…` if the project is unnamed. The folder contains `theme.yaml`, `background.png`, and a checksummed `theme.turing-project` snapshot for lossless reopening. To install the theme, choose Turing Smart Screen Python’s `res/themes` folder as the destination or copy the generated subfolder there.
4. Select the theme in Turing Smart Screen Python. To preview it on your computer, run the command below from the Python project directory, replacing `my-theme` with the actual subfolder name. [Turing Smart Screen Python theme guide](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py my-theme
```

## If export is blocked

Open **Theme checks** in the header to review all active issues at once. Affected items are highlighted on the canvas while editing, and clicking an issue selects and scrolls the element(s) into view.

- **Overlapping items**. Separate the highlighted text or metric areas. The display refresh needs distinct areas for each item.
- **Duplicate metrics**. Export accepts one block for each metric and style combination. Choose another compatible style for the copy or delete it.
- **Items outside the visible area**. Move the highlighted element back inside the visible screen area (important on round 2.1″/2.8″ displays and the 9.2″ landscape 1920 × 462 px region).
- **Empty canvas**. Add at least a background image or an element before exporting.

Check the target size in [Displays and settings](Screens-EN).
