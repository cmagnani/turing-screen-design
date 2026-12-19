# Projects, import, and export

[Home](Home) · [Getting started](Guide-EN) · **English** · [Français](Themes-FR) · [Deutsch](Themes-DE) · [Español](Themes-ES)

## Save and reopen a project

Edits are saved automatically in an editable `.turing-project` file. It stores the display profile, layers, styles, groups, and embedded background. Use **Projects folder** in the header to find it. By default, the folder is `~/.local/share/turing-screen-design/projects`, or `$XDG_DATA_HOME/turing-screen-design/projects` if a custom data directory is set.

Drop the project file onto the canvas or select it with **Open** to continue editing. If an open project was changed elsewhere or can no longer be written, the editor saves your changes as a copy in the projects folder. **Ctrl + Z** can undo up to 50 changes from the current editing session.

## Import an existing theme

Use **Open** to select the theme’s `theme.yaml`, or drop the file or its enclosing folder onto the canvas. Keep the referenced images alongside the theme in their original relative locations.

The import creates a new project. Static images are combined into the background. Supported text and metric blocks remain editable. The import summary reports skipped items, such as unsupported sensors or missing images.

## Export, install, and preview a theme

1. Click **Export** and select a local folder, or drop the folder onto that button.
2. The editor creates a `turing-design-…` subfolder with `theme.yaml` and `background.png`. To install the theme, choose Turing Smart Screen Python’s `res/themes` folder as the destination or copy the generated subfolder there.
3. Select the theme in Turing Smart Screen Python. To preview it on your computer, run the command below from the Python project directory, replacing `turing-design-ABCD12` with the actual subfolder name. [Turing Smart Screen Python theme guide](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py turing-design-ABCD12
```

## If export is blocked

- **Overlapping items**. Separate the highlighted text or metric areas. The display refresh needs distinct areas for each item.
- **Duplicate metrics**. Export accepts one block for each metric and style combination. Choose another compatible style for the copy or delete it.
- **Empty canvas**. Add at least a background image or an element before exporting.

Check the target size in [Displays and settings](Screens-EN).
