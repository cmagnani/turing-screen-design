use gtk::CssProvider;

use crate::i18n::tr;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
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

    pub fn apply(self, provider: &CssProvider) {
        let colors = match self {
            Self::Argile => include_str!("palettes/argile.css"),
            Self::Sauge => include_str!("palettes/sauge.css"),
            Self::Ardoise => include_str!("palettes/ardoise.css"),
        };
        provider.load_from_data(&format!("{colors}\n{}", include_str!("style.css")));
    }
}
