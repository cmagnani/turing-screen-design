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
    /// Detects the best supported `Language` from the system's preferred locales.
    pub fn system() -> Self {
        Self::from_locales(
            gtk::glib::language_names()
                .iter()
                .map(|locale| locale.as_str()),
        )
    }

    /// Selects the first supported `Language` matching an ordered list of locale strings.
    /// - `locales`: locale identifiers ordered by preference.
    fn from_locales<'a>(locales: impl IntoIterator<Item = &'a str>) -> Self {
        locales
            .into_iter()
            .find_map(|locale| {
                // Choice: compare only the lowercased primary language subtag before `_`, `-`, `.`, or `@`.
                match locale
                    .split(['_', '-', '.', '@'])
                    .next()?
                    .to_ascii_lowercase()
                    .as_str()
                {
                    // Match English locales.
                    "en" => Some(Self::English),
                    // Match French locales.
                    "fr" => Some(Self::French),
                    // Match German locales.
                    "de" => Some(Self::German),
                    // Match Spanish locales.
                    "es" => Some(Self::Spanish),
                    // Skip unsupported locale codes.
                    _ => None,
                }
            })
            // Choice: fall back to `Language::English` when no locale is supported.
            .unwrap_or_default()
    }
}

static LANGUAGE: OnceLock<Language> = OnceLock::new();

/// Sets the global active `Language` if it has not been initialized yet.
/// - `language`: language to store for subsequent translations.
pub fn initialize(language: Language) {
    // Choice: ignore repeated calls so the first chosen language stays fixed for the process lifetime.
    let _ = LANGUAGE.set(language);
}

/// Returns the active global `Language`, defaulting when uninitialized.
pub fn language() -> Language {
    // Choice: fall back to `Language::English` if `initialize` has not run yet.
    LANGUAGE.get().copied().unwrap_or_default()
}

macro_rules! catalog {
    ($($name:ident => $en:literal, $fr:literal, $de:literal, $es:literal;)+) => {
        #[derive(Clone, Copy)]
        pub enum Message { $($name,)+ }

        impl Message {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)+];

            /// Returns the localized string for this `Message` in the requested `Language`.
            /// - `language`: target language for the translation lookup.
            pub fn in_language(self, language: Language) -> &'static str {
                match (self, language) {
                    // Return the matching translation for each message and language pair.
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

/// Returns the localized string for a `Message` in the active global language.
/// - `message`: catalog entry to translate.
pub fn text(message: Message) -> &'static str {
    message.in_language(language())
}

/// Formats a localized `Message` by substituting `{name}` placeholders with provided values.
/// - `message`: catalog entry whose template string is formatted.
/// - `values`: slice of `(name, value)` pairs used for placeholder substitution.
pub fn format(message: Message, values: &[(&str, &dyn Display)]) -> String {
    let mut remaining = text(message);
    let mut result = String::new();
    // Scan forward for each opening brace denoting a potential placeholder.
    while let Some((before, after)) = remaining.split_once('{') {
        // Stop scanning if an opening brace has no matching closing brace.
        let Some((key, tail)) = after.split_once('}') else {
            break;
        };
        result.push_str(before);
        // Replace the placeholder when a matching key is found in `values`.
        if let Some((_, value)) = values.iter().find(|(name, _)| *name == key) {
            write!(result, "{value}").expect("writing to String");
        // Choice: leave unknown placeholders verbatim so missing substitutions remain visible.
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
