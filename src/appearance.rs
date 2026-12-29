use gtk::CssProvider;

use crate::i18n::tr;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Palette {
    #[default]
    Argile,
    Sauge,
    Ardoise,
}

impl Palette {
    pub const ALL: [Self; 3] = [Self::Argile, Self::Sauge, Self::Ardoise];

    /// Returns the localized display label for this `Palette`.
    pub fn label(self) -> &'static str {
        match self {
            // Map the clay palette to its localized name.
            Self::Argile => tr!(Clay),
            // Map the sage palette to its localized name.
            Self::Sauge => tr!(Sage),
            // Map the slate palette to its localized name.
            Self::Ardoise => tr!(Slate),
        }
    }

    /// Returns the persistent configuration key for this `Palette`.
    pub fn key(self) -> &'static str {
        match self {
            // Return the key for the clay palette.
            Self::Argile => "argile",
            // Return the key for the sage palette.
            Self::Sauge => "sauge",
            // Return the key for the slate palette.
            Self::Ardoise => "ardoise",
        }
    }

    /// Finds the `Palette` matching a configuration key, ignoring surrounding whitespace.
    /// - `key`: serialized palette identifier to look up.
    pub fn from_key(key: &str) -> Option<Self> {
        // Choice: trim whitespace so keys read from plain files still match.
        Self::ALL
            .into_iter()
            .find(|palette| palette.key() == key.trim())
    }

    /// Builds the expanded stylesheet CSS for this `Palette` by substituting color tokens.
    pub fn css(self) -> String {
        let palette = match self {
            // Load the clay palette color definitions.
            Self::Argile => include_str!("palettes/argile.css"),
            // Load the sage palette color definitions.
            Self::Sauge => include_str!("palettes/sauge.css"),
            // Load the slate palette color definitions.
            Self::Ardoise => include_str!("palettes/ardoise.css"),
        };
        let mut definitions = Vec::new();
        for line in palette.lines() {
            let line = line.trim();
            // Skip lines that do not declare a GTK color definition.
            let Some(rest) = line.strip_prefix("@define-color ") else {
                continue;
            };
            // Skip malformed color definitions missing a trailing semicolon.
            let Some(rest) = rest.strip_suffix(';') else {
                continue;
            };
            // Split the declaration into token name and color value at the first whitespace.
            if let Some((name, value)) = rest.split_once(char::is_whitespace) {
                let name = name.trim();
                let value = value.trim();
                // Ignore incomplete definitions where either the name or value is empty.
                if !name.is_empty() && !value.is_empty() {
                    definitions.push((name, value));
                }
            }
        }
        // Choice: sort longest names first so replacing `@name` cannot corrupt longer shared prefixes.
        definitions.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let mut expanded = include_str!("style.css").to_owned();
        for (name, value) in definitions {
            expanded = expanded.replace(&format!("@{name}"), value);
        }
        expanded
    }

    /// Loads this `Palette`'s expanded CSS into a GTK stylesheet provider.
    /// - `provider`: target `CssProvider` to update with the stylesheet data.
    pub fn apply(self, provider: &CssProvider) {
        provider.load_from_data(&self.css());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_css_expands_all_tokens_and_distinguishes_workspace_stage() {
        let expected = [
            (Palette::Argile, "#eee5da"),
            (Palette::Sauge, "#e2ede6"),
            (Palette::Ardoise, "#121a27"),
        ];
        for (palette, stage) in expected {
            let css = palette.css();
            assert!(!css.contains("@editor_"), "unexpanded @editor_ in {css}");
            assert!(!css.contains("@tone_"), "unexpanded @tone_ in {css}");
            assert!(
                css.contains(&format!("background-color: {stage};")),
                "missing workspace stage {stage} for {}",
                palette.key()
            );
        }
    }
}
