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

    pub fn label(self) -> &'static str {
        match self {
            Self::Argile => tr!(Clay),
            Self::Sauge => tr!(Sage),
            Self::Ardoise => tr!(Slate),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Argile => "argile",
            Self::Sauge => "sauge",
            Self::Ardoise => "ardoise",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|palette| palette.key() == key.trim())
    }

    pub fn css(self) -> String {
        let palette = match self {
            Self::Argile => include_str!("palettes/argile.css"),
            Self::Sauge => include_str!("palettes/sauge.css"),
            Self::Ardoise => include_str!("palettes/ardoise.css"),
        };
        let mut definitions = Vec::new();
        for line in palette.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("@define-color ") else {
                continue;
            };
            let Some(rest) = rest.strip_suffix(';') else {
                continue;
            };
            if let Some((name, value)) = rest.split_once(char::is_whitespace) {
                let name = name.trim();
                let value = value.trim();
                if !name.is_empty() && !value.is_empty() {
                    definitions.push((name, value));
                }
            }
        }
        definitions.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        let mut expanded = include_str!("style.css").to_owned();
        for (name, value) in definitions {
            expanded = expanded.replace(&format!("@{name}"), value);
        }
        expanded
    }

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
