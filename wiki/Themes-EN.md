# Projects, import, and export

[Home](Home) · [Getting started](Guide-EN) · [Metrics and options](Metrics-EN) · **English** · [Français](Themes-FR) · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Save, rename, templates, and recent projects

Projects are saved manually to an editable `.turing-project` file when you click **Save** (in **File**, **Home**, or the ribbon quick-access bar) or press **Ctrl + S**. Use **Save as…** (**Ctrl + Shift + S**) in **File** to save a copy under a new name or location. The file stores the display profile, backdrop style and effects, shapes, image layers, custom sensors, layers, custom layer and group names, hidden/locked states, styles, fonts, explicit font sizes, 9-position text anchors, advanced options, groups, and embedded background.

- **Projects folder**: open the default storage directory (`~/.local/share/turing-screen-design/projects`, or `$XDG_DATA_HOME/turing-screen-design/projects`).
- **Templates…**: open **File → Templates…** to start a new layout from one of 6 ready-made templates (3.5″ portrait, two 3.5″ landscape layouts, 5″ landscape, 2.1″/2.8″ round, and 9.2″ landscape).
- **Recent**: open **File → Recent** to reopen up to 8 recently used projects.
- **Rename**: use **Rename** in **File** or **Home** to rename the current project file (1–100 characters; no path separators, control characters, or leading dot; existing projects are never overwritten).
- **Undo / Redo**: **Ctrl + Z** and **Ctrl + Shift + Z** (or **Ctrl + Y**) undo and redo up to 50 steps from the current editing session.

The header and window title display the project name and a **(Modified)** indicator whenever there are unsaved changes. Closing the window, creating a **New project**, clicking **Open**, or dropping a `.turing-project` or theme onto the canvas with unsaved edits opens an **Unsaved changes** dialog offering **Save**, **Close without saving** / **Continue without saving**, or **Cancel**. If an open project was changed elsewhere or can no longer be written when you save, the editor saves your changes as a copy in the projects folder.

## Import or reopen an existing theme

Use **Open** to select a theme’s `theme.yaml` or `theme.turing-project`, drop the file or its enclosing folder onto the canvas, or pass it on the command line. Keep the referenced images alongside the theme in their original relative locations.

- **Unmodified Turing Screen Design exports**: when the SHA-256 checksums stored in `theme.yaml` match `background.png` and `theme.turing-project`, the editor restores the exact editable project (original wallpaper, backdrop effects, vector shapes, image layers, custom sensors, groups, custom names, and advanced options) as a detached copy without altering the exported folder. If the export had no internal project name, the editor recovers the enclosing folder name.
- **External or modified themes**: the editor creates a new project from `theme.yaml`, inferring the project name from the enclosing folder (or the custom `.yaml` filename). Static images are imported (`STATIC_IMAGES`), and supported text, **custom sensors (`CUSTOM`)**, and metric blocks (including fonts, explicit sizes, 9-position anchors, all 42 built-in metrics, and radial/history/bar options) remain editable. The import summary reports skipped items, such as unsupported sensors or missing images.

Imported themes and reopened exports start clean (not marked modified) and are written to the projects folder only when you click **Save** (**Ctrl + S**) or **Save as…** (**Ctrl + Shift + S**).

## Export and preview a theme

1. Check **Theme checks** in the header to ensure the theme is ready for export.
2. Click **Export** in **File** or **Home** and select a local folder, or drop the folder onto that button.
3. The editor creates a subfolder named after your project (adding `-2`, `-3`, … if a folder with that name already exists), or `turing-design-…` if the project is unnamed. The folder contains `theme.yaml`, `background.png`, and a checksummed `theme.turing-project` snapshot for lossless reopening:
   - **Vector shapes** from the **Draw** tab are baked into `background.png` and omitted from `theme.yaml`, while remaining editable when reopening `theme.turing-project`.
   - **Image layers** are exported as `STATIC_IMAGES`, **custom sensors** under `STATS / CUSTOM`, and **advanced options** (radial, history, bar, text, interval, min/max) are written directly to `theme.yaml`.
4. To install manually, choose Turing Smart Screen Python’s `res/themes` folder as the destination or copy the generated subfolder there. To preview it from the Python project directory, replace `my-theme` with the actual subfolder name. [Turing Smart Screen Python theme guide](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py my-theme
```

## Install & Test directly in Turing Smart Screen Python

Use **File → Install & Test** to deploy and preview your theme in one click:

1. Set the **Turing Smart Screen Python folder** in **File → Settings**.
2. Click **Install & Test** under **File**.
3. The editor exports the theme into `res/themes/<name>`. Existing folders marked with `.turing-screen-design-managed` are updated safely; unmanaged folders with the same name are preserved by appending `-2`, `-3`, ….
4. It updates `THEME:` in `config.yaml` and automatically restarts the detected `systemd` service (system or user) or launches `theme-editor.py`. Administrator elevation via `pkexec` is requested only when needed.

## If export is blocked

Open **Theme checks** in the header to review all active issues at once. Affected items are highlighted on the canvas while editing, and clicking an issue selects and scrolls the element(s) into view.

- **Overlapping items**. Separate the highlighted text or metric areas. The display refresh needs distinct areas for each item.
- **Duplicate metrics**. Export accepts one block for each metric and style combination. Choose another compatible style for the copy or delete it.
- **Items outside the visible area**. Move the highlighted element back inside the visible screen area (important on round 2.1″/2.8″ displays and the 9.2″ landscape 1920 × 462 px region).
- **Empty canvas**. Add at least a background image or an element before exporting.

Check the target size in [Displays and settings](Screens-EN).
