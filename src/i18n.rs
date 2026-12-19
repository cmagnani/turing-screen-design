use std::fmt::{Display, Write};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    French,
    German,
    Spanish,
}

impl Language {
    pub fn system() -> Self {
        Self::from_locales(
            gtk::glib::language_names()
                .iter()
                .map(|locale| locale.as_str()),
        )
    }

    fn from_locales<'a>(locales: impl IntoIterator<Item = &'a str>) -> Self {
        locales
            .into_iter()
            .find_map(|locale| {
                match locale
                    .split(['_', '-', '.', '@'])
                    .next()?
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "en" => Some(Self::English),
                    "fr" => Some(Self::French),
                    "de" => Some(Self::German),
                    "es" => Some(Self::Spanish),
                    _ => None,
                }
            })
            .unwrap_or_default()
    }
}

static LANGUAGE: OnceLock<Language> = OnceLock::new();

pub fn initialize(language: Language) {
    let _ = LANGUAGE.set(language);
}

pub fn language() -> Language {
    LANGUAGE.get().copied().unwrap_or_default()
}

macro_rules! catalog {
    ($($name:ident => $en:literal, $fr:literal, $de:literal, $es:literal;)+) => {
        #[derive(Clone, Copy)]
        pub enum Message { $($name,)+ }

        impl Message {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)+];

            pub fn in_language(self, language: Language) -> &'static str {
                match (self, language) {
                    $((Self::$name, Language::English) => $en,
                      (Self::$name, Language::French) => $fr,
                      (Self::$name, Language::German) => $de,
                      (Self::$name, Language::Spanish) => $es,)+
                }
            }
        }
    };
}

include!("messages.rs");

pub fn text(message: Message) -> &'static str {
    message.in_language(language())
}

pub fn format(message: Message, values: &[(&str, &dyn Display)]) -> String {
    let mut remaining = text(message);
    let mut result = String::new();
    while let Some((before, after)) = remaining.split_once('{') {
        let Some((key, tail)) = after.split_once('}') else {
            break;
        };
        result.push_str(before);
        if let Some((_, value)) = values.iter().find(|(name, _)| *name == key) {
            write!(result, "{value}").expect("writing to String");
        } else {
            write!(result, "{{{key}}}").expect("writing to String");
        }
        remaining = tail;
    }
    result.push_str(remaining);
    result
}

macro_rules! tr {
    ($message:ident) => {
        $crate::i18n::text($crate::i18n::Message::$message)
    };
    ($message:ident, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::format($crate::i18n::Message::$message, &[$((stringify!($name), &$value)),+])
    };
}

pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_locale_variants_and_unsupported_languages() {
        assert_eq!(
            Language::from_locales(["fr_CA.UTF-8", "C"]),
            Language::French
        );
        assert_eq!(Language::from_locales(["fr-BE"]), Language::French);
        assert_eq!(
            Language::from_locales(["de_DE.UTF-8", "en_GB"]),
            Language::German
        );
        assert_eq!(Language::from_locales(["es-MX"]), Language::Spanish);
        assert_eq!(Language::from_locales(["es_ES@euro"]), Language::Spanish);
        assert_eq!(
            Language::from_locales(["it_IT", "en_GB"]),
            Language::English
        );
        assert_eq!(Language::from_locales(["it_IT", "C"]), Language::English);
    }

    #[test]
    fn formatting_preserves_braces_in_user_values() {
        assert_eq!(
            tr!(ThemeCreated, path = "{name}/test"),
            "Theme created · {name}/test"
        );
    }

    #[test]
    fn translations_preserve_every_message_placeholder() {
        fn placeholders(template: &str) -> Vec<&str> {
            let mut keys = template
                .split('{')
                .skip(1)
                .map(|part| part.split_once('}').unwrap().0)
                .collect::<Vec<_>>();
            keys.sort_unstable();
            keys
        }

        for &message in Message::ALL {
            let english = message.in_language(Language::English);
            let expected = placeholders(english);
            for language in [Language::French, Language::German, Language::Spanish] {
                let translation = message.in_language(language);
                assert!(!translation.is_empty(), "{language:?}: {english}");
                assert_eq!(
                    placeholders(translation),
                    expected,
                    "{language:?}: {english}"
                );
            }
        }
    }
}
