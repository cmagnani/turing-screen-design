# Displays and settings

[Home](Home) · [Getting started](Guide-EN) · [Projects and themes](Themes-EN) · **English** · [Français](Screens-FR) · [Deutsch](Screens-DE) · [Español](Screens-ES)

## Screen profiles

Use **View → Screen** in the ribbon to choose the screen size and toggle between **Portrait** and **Landscape** for the open project. The header bar shows the active resolution in pixels. When the canvas dimensions change, the editor adjusts object positions and sizes and preserves the background’s aspect ratio. The dimensions below are the theme’s exported size in pixels. [Screen sizes in Turing Smart Screen Python 3.10.0](https://raw.githubusercontent.com/mathoudebine/turing-smart-screen-python/3.10.0/library/display.py)

| Screen | Portrait | Landscape |
| --- | ---: | ---: |
| 0.96″ (WeAct) | 80 × 160 | 160 × 80 |
| 2.1″ (round) | 480 × 480 | 480 × 480 |
| 2.8″ (round) | 480 × 480 | 480 × 480 |
| 3.5″ | 320 × 480 | 480 × 320 |
| 4.6″ | 320 × 960 | 960 × 320 |
| 5″ | 480 × 800 | 800 × 480 |
| 5.2″ | 720 × 1280 | 1280 × 720 |
| 8″ | 800 × 1280 | 1280 × 800 |
| 8.8″ | 480 × 1920 | 1920 × 480 |
| 9.2″ | 480 × 1920 | 1920 × 480 |
| 12.3″ | 720 × 1920 | 1920 × 720 |

- **Round displays**. The preview masks the corners, and **Theme checks** flags items placed outside the visible circular area. The export keeps the complete 480 × 480 px image.
- **9.2″ display**. The preview shows the visible 1920 × 462 px area in landscape, and **Theme checks** flags items outside that visible region. The export keeps 1920 × 480 px for Turing Smart Screen Python to crop. [Turing Smart Screen Python 3.10.0 release notes](https://github.com/mathoudebine/turing-smart-screen-python/releases/tag/3.10.0)

## Defaults for new projects

Open the **File** tab to switch the interface palette quickly via **Colors** (**Clay**, **Sage**, **Slate**) or open **Settings**. There you can change the interface color theme, language, and the screen size and orientation to use when starting a new project. The initial defaults are **3.5″** and **Portrait**. Existing projects keep their own profiles.

The editor supports English, French, German, and Spanish. **System default** follows the system language and uses English when that language is unsupported. A manual language choice takes effect after restarting the editor.

Settings are stored in `$XDG_CONFIG_HOME/turing-screen-design/settings.ini`, with `~/.config/turing-screen-design/settings.ini` as the default location on Linux.

## About and updates

Click **About** in the top-right quick-access bar of the ribbon to see the installed version, the latest GitHub version, the repository link, and the compatibility target (`Turing Smart Screen Python 3.10.0`). Use **Check again** to refresh the status manually.

The editor checks GitHub automatically at startup. When a newer release is available, a dot appears on the **About** button and a dismissible banner displays a **View release** link.
