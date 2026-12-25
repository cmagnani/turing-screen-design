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

    pub fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::English => "en",
            Self::French => "fr",
            Self::German => "de",
            Self::Spanish => "es",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => tr!(SystemLanguage),
            Self::English => "English",
            Self::French => "Français",
            Self::German => "Deutsch",
            Self::Spanish => "Español",
        }
    }

    pub fn resolve(self) -> Language {
        match self {
            Self::System => Language::system(),
            Self::English => Language::English,
            Self::French => Language::French,
            Self::German => Language::German,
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
    pub fn load() -> Self {
        Self::read(&directory())
    }

    pub fn save(&self) -> io::Result<()> {
        self.write(&directory())
    }

    pub fn record_recent(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.recent_projects.retain(|existing| existing != &path);
        self.recent_projects.insert(0, path);
        self.recent_projects.truncate(MAX_RECENT);
    }

    fn read(directory: &Path) -> Self {
        let file = glib::KeyFile::new();
        let property = |key| file.string(GROUP, key).ok();
        let mut preferences = Self::default();
        if file
            .load_from_file(directory.join(FILE), glib::KeyFileFlags::NONE)
            .is_ok()
        {
            if let Some(language) = property("Language") {
                preferences.language = LanguageChoice::ALL
                    .into_iter()
                    .find(|choice| choice.key() == language.as_str())
                    .unwrap_or_default();
            }
            let diagonal = property("ScreenSize");
            let orientation = property("Orientation");
            preferences.profile = Profile::from_display(
                diagonal
                    .as_deref()
                    .unwrap_or(preferences.profile.diagonal()),
                orientation
                    .as_deref()
                    .unwrap_or(preferences.profile.orientation()),
            )
            .unwrap_or_default();
            if let Some(font) = property("Font")
                && let Some(choice) = FONTS.iter().find(|choice| choice.path == font.as_str())
            {
                preferences.font = choice.path;
            }
            if let Ok(size) = file.integer(GROUP, "FontSize")
                && (1..=128).contains(&size)
            {
                preferences.font_size = size;
            }
            if let Some(color) = property("Color").as_deref().and_then(parse_hex_color) {
                preferences.color = color;
            }
            if let Ok(visible) = file.boolean(GROUP, "GridVisible") {
                preferences.grid.visible = visible;
            }
            if let Ok(snap) = file.boolean(GROUP, "GridSnap") {
                preferences.grid.snap = snap;
            }
            if let Ok(step) = file.integer(GROUP, "GridStep") {
                preferences.grid.step = GridSettings::normalize_step(step);
            }
            if let Some(path) = property("TuringPythonPath")
                && !path.trim().is_empty()
            {
                preferences.turing_python_path = Some(PathBuf::from(path.as_str()));
            }
            for i in 0..MAX_RECENT {
                if let Ok(raw) = file.string(RECENT_GROUP, &format!("Path{i}"))
                    && !raw.trim().is_empty()
                {
                    preferences.recent_projects.push(PathBuf::from(raw.as_str()));
                }
            }
        }
        preferences.palette = property("Palette")
            .as_deref()
            .and_then(Palette::from_key)
            .or_else(|| Palette::from_key(&fs::read_to_string(directory.join("interface")).ok()?))
            .unwrap_or_default();
        preferences
    }

    fn write(&self, directory: &Path) -> io::Result<()> {
        let data = glib::KeyFile::new();
        data.set_string(GROUP, "Language", self.language.key());
        data.set_string(GROUP, "Palette", self.palette.key());
        data.set_string(GROUP, "ScreenSize", self.profile.diagonal());
        data.set_string(GROUP, "Orientation", self.profile.orientation());
        data.set_string(GROUP, "Font", self.font);
        data.set_integer(GROUP, "FontSize", self.font_size.clamp(1, 128));
        let [r, g, b] = self.color;
        data.set_string(GROUP, "Color", &format!("#{r:02x}{g:02x}{b:02x}"));
        data.set_boolean(GROUP, "GridVisible", self.grid.visible);
        data.set_boolean(GROUP, "GridSnap", self.grid.snap);
        data.set_integer(GROUP, "GridStep", GridSettings::normalize_step(self.grid.step));
        if let Some(path) = &self.turing_python_path {
            data.set_string(GROUP, "TuringPythonPath", &path.to_string_lossy());
        }
        for (i, path) in self.recent_projects.iter().take(MAX_RECENT).enumerate() {
            data.set_string(RECENT_GROUP, &format!("Path{i}"), &path.to_string_lossy());
        }

        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(data.to_data().as_bytes())?;
        file.persist(directory.join(FILE))
            .map_err(|error| error.error)?;
        Ok(())
    }
}

fn parse_hex_color(raw: &str) -> Option<Color> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn directory() -> PathBuf {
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
