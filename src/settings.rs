use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gtk::glib;

use crate::appearance::Palette;
use crate::i18n::{Language, tr};
use crate::theme::{Color, DEFAULT_FONT, DEFAULT_FOREGROUND, FONTS, GridSettings, Profile};

pub const DEFAULT_FONT_SIZE: i32 = 16;

const FILE: &str = "settings.ini";
const GROUP: &str = "Defaults";
const RECENT_GROUP: &str = "Recent";
const MAX_RECENT: usize = 8;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum LanguageChoice {
    #[default]
    System,
    English,
    French,
    German,
    Spanish,
}

impl LanguageChoice {
    pub const ALL: [Self; 5] = [
        Self::System,
        Self::English,
        Self::French,
        Self::German,
        Self::Spanish,
    ];

    /// Returns the persistent configuration key for this `LanguageChoice`.
    pub fn key(self) -> &'static str {
        match self {
            // Use the system-following key.
            Self::System => "system",
            // Use the English language key.
            Self::English => "en",
            // Use the French language key.
            Self::French => "fr",
            // Use the German language key.
            Self::German => "de",
            // Use the Spanish language key.
            Self::Spanish => "es",
        }
    }

    /// Returns the display label for this `LanguageChoice`.
    pub fn label(self) -> &'static str {
        match self {
            // Localize the automatic system language option.
            Self::System => tr!(SystemLanguage),
            // Show English in its native name.
            Self::English => "English",
            // Show French in its native name.
            Self::French => "Français",
            // Show German in its native name.
            Self::German => "Deutsch",
            // Show Spanish in its native name.
            Self::Spanish => "Español",
        }
    }

    /// Resolves this `LanguageChoice` to a concrete `Language`.
    pub fn resolve(self) -> Language {
        match self {
            // Detect the active language from the system locales.
            Self::System => Language::system(),
            // Resolve directly to English.
            Self::English => Language::English,
            // Resolve directly to French.
            Self::French => Language::French,
            // Resolve directly to German.
            Self::German => Language::German,
            // Resolve directly to Spanish.
            Self::Spanish => Language::Spanish,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Preferences {
    pub language: LanguageChoice,
    pub palette: Palette,
    pub profile: Profile,
    pub font: &'static str,
    pub font_size: i32,
    pub color: Color,
    pub grid: GridSettings,
    pub turing_python_path: Option<PathBuf>,
    pub recent_projects: Vec<PathBuf>,
}

impl Default for Preferences {
    /// Returns the default `Preferences` configuration.
    fn default() -> Self {
        Self {
            language: LanguageChoice::default(),
            palette: Palette::default(),
            profile: Profile::default(),
            font: DEFAULT_FONT,
            font_size: DEFAULT_FONT_SIZE,
            color: DEFAULT_FOREGROUND,
            grid: GridSettings::default(),
            turing_python_path: None,
            recent_projects: Vec::new(),
        }
    }
}

impl Preferences {
    /// Loads `Preferences` from the user configuration directory.
    pub fn load() -> Self {
        Self::read(&directory())
    }

    /// Saves this `Preferences` instance to the user configuration directory.
    pub fn save(&self) -> io::Result<()> {
        self.write(&directory())
    }

    /// Inserts `path` at the front of `self.recent_projects`, removing duplicates and enforcing `MAX_RECENT`.
    /// - `path`: project file path to record as most recently used.
    pub fn record_recent(&mut self, path: &Path) {
        let path = path.to_path_buf();
        // Choice: deduplicate by removing any previous occurrence before inserting at index 0.
        self.recent_projects.retain(|existing| existing != &path);
        self.recent_projects.insert(0, path);
        // Choice: cap the recent project list at `MAX_RECENT` entries.
        self.recent_projects.truncate(MAX_RECENT);
    }

    /// Reads `Preferences` from `settings.ini` inside `directory`, falling back to defaults for missing or invalid values.
    /// - `directory`: configuration directory containing the settings file.
    fn read(directory: &Path) -> Self {
        let file = glib::KeyFile::new();
        let property = |key| file.string(GROUP, key).ok();
        let mut preferences = Self::default();
        // Parse individual keys only when the settings file can be loaded successfully.
        if file
            .load_from_file(directory.join(FILE), glib::KeyFileFlags::NONE)
            .is_ok()
        {
            // Apply the saved language choice if present, defaulting on unknown keys.
            if let Some(language) = property("Language") {
                preferences.language = LanguageChoice::ALL
                    .into_iter()
                    .find(|choice| choice.key() == language.as_str())
                    .unwrap_or_default();
            }
            let diagonal = property("ScreenSize");
            let orientation = property("Orientation");
            // Choice: fill missing screen size or orientation values from the default profile before lookup.
            preferences.profile = Profile::from_display(
                diagonal
                    .as_deref()
                    .unwrap_or(preferences.profile.diagonal()),
                orientation
                    .as_deref()
                    .unwrap_or(preferences.profile.orientation()),
            )
            .unwrap_or_default();
            // Accept the saved font only when it matches one of the built-in choices.
            if let Some(font) = property("Font")
                && let Some(choice) = FONTS.iter().find(|choice| choice.path == font.as_str())
            {
                preferences.font = choice.path;
            }
            // Choice: ignore font sizes outside `1..=128`.
            if let Ok(size) = file.integer(GROUP, "FontSize")
                && (1..=128).contains(&size)
            {
                preferences.font_size = size;
            }
            // Update the default foreground color only if the hex value parses cleanly.
            if let Some(color) = property("Color").as_deref().and_then(parse_hex_color) {
                preferences.color = color;
            }
            // Override grid visibility when a valid boolean is stored.
            if let Ok(visible) = file.boolean(GROUP, "GridVisible") {
                preferences.grid.visible = visible;
            }
            // Override grid snapping when a valid boolean is stored.
            if let Ok(snap) = file.boolean(GROUP, "GridSnap") {
                preferences.grid.snap = snap;
            }
            // Normalize and apply the saved grid step when present.
            if let Ok(step) = file.integer(GROUP, "GridStep") {
                preferences.grid.step = GridSettings::normalize_step(step);
            }
            // Store the custom Python path only when non-empty after trimming.
            if let Some(path) = property("TuringPythonPath")
                && !path.trim().is_empty()
            {
                preferences.turing_python_path = Some(PathBuf::from(path.as_str()));
            }
            for i in 0..MAX_RECENT {
                // Collect each non-empty recent project path up to `MAX_RECENT`.
                if let Ok(raw) = file.string(RECENT_GROUP, &format!("Path{i}"))
                    && !raw.trim().is_empty()
                {
                    preferences.recent_projects.push(PathBuf::from(raw.as_str()));
                }
            }
        }
        // Choice: fall back to the legacy `interface` file if `Palette` is missing or invalid, then to the default palette.
        preferences.palette = property("Palette")
            .as_deref()
            .and_then(Palette::from_key)
            .or_else(|| Palette::from_key(&fs::read_to_string(directory.join("interface")).ok()?))
            .unwrap_or_default();
        preferences
    }

    /// Writes this `Preferences` instance atomically to `settings.ini` inside `directory`.
    /// - `directory`: configuration directory where the settings file is stored.
    fn write(&self, directory: &Path) -> io::Result<()> {
        let data = glib::KeyFile::new();
        data.set_string(GROUP, "Language", self.language.key());
        data.set_string(GROUP, "Palette", self.palette.key());
        data.set_string(GROUP, "ScreenSize", self.profile.diagonal());
        data.set_string(GROUP, "Orientation", self.profile.orientation());
        data.set_string(GROUP, "Font", self.font);
        // Choice: clamp the persisted font size to `1..=128` to match reader validation.
        data.set_integer(GROUP, "FontSize", self.font_size.clamp(1, 128));
        let [r, g, b] = self.color;
        data.set_string(GROUP, "Color", &format!("#{r:02x}{g:02x}{b:02x}"));
        data.set_boolean(GROUP, "GridVisible", self.grid.visible);
        data.set_boolean(GROUP, "GridSnap", self.grid.snap);
        data.set_integer(GROUP, "GridStep", GridSettings::normalize_step(self.grid.step));
        // Persist the custom Python path only when one is configured.
        if let Some(path) = &self.turing_python_path {
            data.set_string(GROUP, "TuringPythonPath", &path.to_string_lossy());
        }
        // Choice: write at most `MAX_RECENT` recent project entries in order.
        for (i, path) in self.recent_projects.iter().take(MAX_RECENT).enumerate() {
            data.set_string(RECENT_GROUP, &format!("Path{i}"), &path.to_string_lossy());
        }

        fs::create_dir_all(directory)?;
        // Choice: write to a temp file in the same directory and persist it atomically to prevent truncated configs.
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(data.to_data().as_bytes())?;
        file.persist(directory.join(FILE))
            .map_err(|error| error.error)?;
        Ok(())
    }
}

/// Parses a `#RRGGBB` hex color string into an RGB `Color`.
/// - `raw`: input string containing a hex color literal.
fn parse_hex_color(raw: &str) -> Option<Color> {
    let hex = raw.trim().strip_prefix('#')?;
    // Choice: require exactly six ASCII hex digits after `#`.
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Returns the application's user configuration directory path.
fn directory() -> PathBuf {
    // Choice: store settings under the `turing-screen-design` subdirectory of the OS config directory.
    glib::user_config_dir().join("turing-screen-design")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_legacy_palette_and_round_trips_new_defaults() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        fs::write(path.join("interface"), "sauge\n").unwrap();
        let initial = Preferences::read(path);
        assert!(initial.palette == Palette::Sauge);
        assert_eq!(initial.language, LanguageChoice::System);
        assert_eq!(initial.profile, Profile::default());
        assert_eq!(initial.font, DEFAULT_FONT);
        assert_eq!(initial.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(initial.color, DEFAULT_FOREGROUND);

        for language in LanguageChoice::ALL {
            let preferences = Preferences {
                language,
                palette: Palette::Ardoise,
                profile: Profile::from_display("8.8", "landscape").unwrap(),
                font: "roboto/Roboto-Bold.ttf",
                font_size: 24,
                color: [255, 128, 64],
                grid: GridSettings {
                    visible: true,
                    snap: true,
                    step: 16,
                },
                turing_python_path: Some(PathBuf::from("/opt/turing python")),
                recent_projects: vec![
                    PathBuf::from("/tmp/my project 1.turing-project"),
                    PathBuf::from("/tmp/project;two.turing-project"),
                ],
            };
            preferences.write(path).unwrap();
            assert_eq!(Preferences::read(path), preferences);
        }
        fs::write(
            path.join(FILE),
            "[Defaults]\nLanguage=unknown\nScreenSize=invalid\nFont=missing/Font.ttf\nFontSize=999\nColor=notacolor\n",
        )
        .unwrap();
        assert_eq!(Preferences::read(path), initial);
    }
}
