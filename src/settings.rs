use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gtk::glib;

use crate::appearance::Palette;
use crate::i18n::{Language, tr};
use crate::theme::Profile;

const FILE: &str = "settings.ini";
const GROUP: &str = "Defaults";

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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Preferences {
    pub language: LanguageChoice,
    pub palette: Palette,
    pub profile: Profile,
}

impl Preferences {
    pub fn load() -> Self {
        Self::read(&directory())
    }

    pub fn save(self) -> io::Result<()> {
        self.write(&directory())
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
        }
        preferences.palette = property("Palette")
            .as_deref()
            .and_then(Palette::from_key)
            .or_else(|| Palette::from_key(&fs::read_to_string(directory.join("interface")).ok()?))
            .unwrap_or_default();
        preferences
    }

    fn write(self, directory: &Path) -> io::Result<()> {
        let data = glib::KeyFile::new();
        data.set_string(GROUP, "Language", self.language.key());
        data.set_string(GROUP, "Palette", self.palette.key());
        data.set_string(GROUP, "ScreenSize", self.profile.diagonal());
        data.set_string(GROUP, "Orientation", self.profile.orientation());

        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(data.to_data().as_bytes())?;
        file.persist(directory.join(FILE))
            .map_err(|error| error.error)?;
        Ok(())
    }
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

        for language in LanguageChoice::ALL {
            let preferences = Preferences {
                language,
                palette: Palette::Ardoise,
                profile: Profile::from_display("8.8", "landscape").unwrap(),
            };
            preferences.write(path).unwrap();
            assert!(Preferences::read(path) == preferences);
        }
        fs::write(
            path.join(FILE),
            "[Defaults]\nLanguage=unknown\nScreenSize=invalid\n",
        )
        .unwrap();
        assert!(Preferences::read(path) == initial);
    }
}
