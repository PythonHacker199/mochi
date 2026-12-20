//! Themes: colour roles loaded from `assets/themes/*.toml`.

use serde::{Deserialize, Serialize};

use crate::color::Color;

/// Contrast needed for text (WCAG AA).
pub const TEXT_RATIO: f32 = 4.5;
/// Contrast needed for outlines, icons and focus rings that carry meaning.
pub const GRAPHIC_RATIO: f32 = 3.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    #[default]
    CloudLight,
    CloudDark,
    CottonCandy,
    Noir,
}

impl ThemeId {
    pub const ALL: [Self; 4] = [Self::CloudLight, Self::CloudDark, Self::CottonCandy, Self::Noir];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::CloudLight => "cloud-light",
            Self::CloudDark => "cloud-dark",
            Self::CottonCandy => "cotton-candy",
            Self::Noir => "noir",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CloudLight => "Cloud Light",
            Self::CloudDark => "Cloud Dark",
            Self::CottonCandy => "Cotton Candy",
            Self::Noir => "Noir",
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::CloudLight => include_str!("../../../assets/themes/cloud-light.toml"),
            Self::CloudDark => include_str!("../../../assets/themes/cloud-dark.toml"),
            Self::CottonCandy => include_str!("../../../assets/themes/cotton-candy.toml"),
            Self::Noir => include_str!("../../../assets/themes/noir.toml"),
        }
    }

    /// Loads the built-in theme.
    ///
    /// # Panics
    /// Never in a tested build: the files are compiled in and `built_in_themes_are_valid`
    /// parses every one of them.
    pub fn load(self) -> Theme {
        match Theme::from_toml(self.source()) {
            Ok(theme) => theme,
            Err(error) => panic!("built-in theme {} is broken: {error}", self.slug()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,
    pub color: Palette,
    pub success: Status,
    pub warning: Status,
    pub danger: Status,
    pub info: Status,
    pub mascot: MascotPalette,
    pub scene: Scene,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    /// Behind everything.
    pub background: Color,
    /// Cards and sidebars.
    pub surface: Color,
    /// Menus, tooltips, floating panels.
    pub surface_raised: Color,
    /// Wells: slider tracks, segmented controls, meters.
    pub surface_sunken: Color,
    /// Decorative separators. Never the only sign of a control.
    pub border: Color,
    /// Outlines that carry meaning, such as an unchecked checkbox.
    pub border_strong: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    /// The soft fill for the main action and selected things.
    pub accent: Color,
    /// A second soft colour for decoration.
    pub companion: Color,
    pub focus: Color,
    pub shadow: Color,
}

/// A soft fill plus an ink that is readable on it and on every surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub fill: Color,
    pub ink: Color,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MascotPalette {
    pub body_top: Color,
    pub body_bottom: Color,
    pub outline: Color,
    pub face: Color,
    pub cheek: Color,
}

/// The default wallpaper gradient, also used behind previews.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub top: Color,
    pub middle: Color,
    pub bottom: Color,
}

#[derive(Debug)]
pub enum ThemeError {
    Parse(toml::de::Error),
    /// The theme parsed but these pairs are too hard to read.
    Contrast(Vec<ContrastCheck>),
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "{error}"),
            Self::Contrast(failed) => {
                write!(f, "too little contrast:")?;
                failed.iter().try_for_each(|c| {
                    write!(f, " {} on {} is {:.2}, needs {};", c.ink, c.backdrop, c.ratio, c.needed)
                })
            }
        }
    }
}

impl std::error::Error for ThemeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(error) => Some(error),
            Self::Contrast(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContrastCheck {
    pub ink: &'static str,
    pub backdrop: &'static str,
    pub ratio: f32,
    pub needed: f32,
}

impl ContrastCheck {
    pub fn passes(&self) -> bool {
        self.ratio >= self.needed
    }
}

impl Theme {
    /// Parses a theme and rejects it if any required pair is unreadable.
    /// Imported themes go through here too, so a bad file cannot break the UI.
    pub fn from_toml(source: &str) -> Result<Self, ThemeError> {
        let theme: Self = toml::from_str(source).map_err(ThemeError::Parse)?;
        let failed: Vec<_> = theme.contrast_checks().into_iter().filter(|c| !c.passes()).collect();
        if failed.is_empty() { Ok(theme) } else { Err(ThemeError::Contrast(failed)) }
    }

    pub fn is_dark(&self) -> bool {
        self.appearance == Appearance::Dark
    }

    /// The surfaces text may sit on.
    pub fn backdrops(&self) -> [(&'static str, Color); 4] {
        let c = &self.color;
        [
            ("background", c.background),
            ("surface", c.surface),
            ("surface_raised", c.surface_raised),
            ("surface_sunken", c.surface_sunken),
        ]
    }

    /// Text colour for labels on the accent fill.
    pub fn on_accent(&self) -> Color {
        let dark = if self.is_dark() { self.color.surface } else { self.color.text };
        dark.readable_on(&[self.color.accent], TEXT_RATIO)
    }

    /// The accent as text or a meaningful outline. Pastels are too pale for
    /// either on white, so this is a deeper shade of the same hue.
    pub fn accent_ink(&self) -> Color {
        self.color.accent.readable_on(&self.backdrops().map(|(_, c)| c), TEXT_RATIO)
    }

    /// Every pair of colours MOCHI relies on being able to tell apart.
    pub fn contrast_checks(&self) -> Vec<ContrastCheck> {
        let c = &self.color;
        let mut checks = Vec::with_capacity(48);
        let mut add = |ink, a: Color, backdrop, b: Color, needed| {
            checks.push(ContrastCheck { ink, backdrop, ratio: a.contrast(b), needed });
        };
        for (name, backdrop) in self.backdrops() {
            add("text", c.text, name, backdrop, TEXT_RATIO);
            add("text_secondary", c.text_secondary, name, backdrop, TEXT_RATIO);
            add("text_tertiary", c.text_tertiary, name, backdrop, TEXT_RATIO);
            add("accent_ink", self.accent_ink(), name, backdrop, TEXT_RATIO);
            add("success.ink", self.success.ink, name, backdrop, TEXT_RATIO);
            add("warning.ink", self.warning.ink, name, backdrop, TEXT_RATIO);
            add("danger.ink", self.danger.ink, name, backdrop, TEXT_RATIO);
            add("info.ink", self.info.ink, name, backdrop, TEXT_RATIO);
            add("border_strong", c.border_strong, name, backdrop, GRAPHIC_RATIO);
            add("focus", c.focus, name, backdrop, GRAPHIC_RATIO);
        }
        let scene = [
            ("scene.top", self.scene.top),
            ("scene.middle", self.scene.middle),
            ("scene.bottom", self.scene.bottom),
        ];
        for (name, backdrop) in scene {
            add("text", c.text, name, backdrop, TEXT_RATIO);
        }
        add("on_accent", self.on_accent(), "accent", c.accent, TEXT_RATIO);
        add("success.ink", self.success.ink, "success.fill", self.success.fill, TEXT_RATIO);
        add("warning.ink", self.warning.ink, "warning.fill", self.warning.fill, TEXT_RATIO);
        add("danger.ink", self.danger.ink, "danger.fill", self.danger.fill, TEXT_RATIO);
        add("info.ink", self.info.ink, "info.fill", self.info.fill, TEXT_RATIO);
        add("mascot.face", self.mascot.face, "mascot.body", self.mascot.body_bottom, GRAPHIC_RATIO);
        checks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_are_valid() {
        for id in ThemeId::ALL {
            if let Err(error) = Theme::from_toml(id.source()) {
                panic!("{}: {error}", id.slug());
            }
        }
    }

    #[test]
    fn brand_palette_is_used() {
        let sources: String = ThemeId::ALL.iter().map(|id| id.source()).collect();
        for brand in ["#F7F8FC", "#A8D8F0", "#C8C0F2", "#F3C6D8", "#BCE8D5", "#202638"] {
            assert!(sources.contains(brand), "{brand} is missing");
        }
    }

    #[test]
    fn unreadable_theme_is_rejected_with_the_failing_pair() {
        let bad = ThemeId::CloudLight.source().replace("text = \"#202638\"", "text = \"#EEEEEE\"");
        match Theme::from_toml(&bad) {
            Err(ThemeError::Contrast(failed)) => assert!(failed.iter().any(|c| c.ink == "text")),
            other => panic!("expected a contrast error, got {other:?}"),
        }
    }

    #[test]
    fn typos_and_bad_colours_are_rejected() {
        let source = ThemeId::CloudLight.source();
        let typo = source.replace("focus =", "focsu =");
        let bad_hex = source.replace("\"#2C6F9E\"", "\"blue\"");
        assert!(matches!(Theme::from_toml(&typo), Err(ThemeError::Parse(_))));
        assert!(matches!(Theme::from_toml(&bad_hex), Err(ThemeError::Parse(_))));
    }
}
