//! What people can personalise, and how those choices become a usable design.

use serde::Deserialize;

use crate::color::Color;
use crate::theme::{TEXT_RATIO, Theme, ThemeId};
use crate::tokens::{Motion, Radius};

/// Segoe UI Variable ships with Windows 11, so MOCHI does not bundle a font.
pub const DEFAULT_FONT: &str = "Segoe UI Variable";

/// What floating panels are made of. The renderer maps these to Windows backdrops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    Solid,
    #[default]
    Mica,
    Acrylic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    Line,
    #[default]
    Duotone,
}

/// The saved appearance settings. Out-of-range values are clamped on use, so a
/// hand-edited file can never make the interface unusable.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub theme: ThemeId,
    /// Replaces the theme's accent. Readable label colours are derived from it.
    pub accent: Option<Color>,
    /// 0.0 is opaque. Capped per theme so text stays readable on any wallpaper.
    pub transparency: f32,
    pub material: Material,
    /// 0.0 turns animation off, 1.0 is normal speed.
    pub animation: f32,
    /// 0.0 is square, 1.0 is the default, 1.5 is extra round.
    pub corners: f32,
    pub icons: IconStyle,
    pub font: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: ThemeId::default(),
            accent: None,
            transparency: 0.2,
            material: Material::default(),
            animation: 1.0,
            corners: 1.0,
            icons: IconStyle::default(),
            font: DEFAULT_FONT.to_owned(),
        }
    }
}

/// `value` limited to `min..=max`, or `fallback` if it is not a number.
fn tame(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_nan() { fallback } else { value.clamp(min, max) }
}

impl Preferences {
    /// Turns preferences into the design the renderer draws with.
    ///
    /// `system_animations` is the Windows "Animation effects" setting. When it is
    /// off, MOCHI does not animate, whatever the slider says.
    pub fn resolve(&self, system_animations: bool) -> Design {
        let mut theme = self.theme.load();
        if let Some(accent) = self.accent {
            theme.color.accent = Color { a: 255, ..accent };
        }
        let transparency = match self.material {
            Material::Solid => 0.0,
            Material::Mica | Material::Acrylic => tame(self.transparency, 0.0, max_transparency(&theme), 0.0),
        };
        let font = self.font.trim();
        Design {
            accent_ink: theme.accent_ink(),
            on_accent: theme.on_accent(),
            theme,
            transparency,
            animation: if system_animations { tame(self.animation, 0.0, 1.0, 1.0) } else { 0.0 },
            corners: tame(self.corners, 0.0, 1.5, 1.0),
            icons: self.icons,
            font: if font.is_empty() { DEFAULT_FONT.to_owned() } else { font.to_owned() },
        }
    }
}

/// The most transparent a panel may be while its main text still passes 4.5:1
/// over the worst possible wallpaper (pure black or pure white).
///
/// Only `text` is guaranteed, so translucent panels must not use secondary or
/// tertiary text.
pub fn max_transparency(theme: &Theme) -> f32 {
    let panel = theme.color.surface_raised;
    let readable = |transparency: f32| {
        [Color::BLACK, Color::WHITE].iter().all(|wallpaper| {
            let seen = panel.fade(1.0 - transparency).over(*wallpaper);
            theme.color.text.contrast(seen) >= TEXT_RATIO
        })
    };
    (0..=100).map(|p| p as f32 / 100.0).take_while(|t| readable(*t)).last().unwrap_or(0.0)
}

/// Everything a renderer needs, fully resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub theme: Theme,
    pub accent_ink: Color,
    pub on_accent: Color,
    pub transparency: f32,
    pub animation: f32,
    pub corners: f32,
    pub icons: IconStyle,
    pub font: String,
}

impl Design {
    pub fn radius(&self, radius: Radius) -> f32 {
        radius.base() * self.corners
    }

    /// Animation length in milliseconds; 0.0 means "jump to the end".
    pub fn duration(&self, motion: Motion) -> f32 {
        motion.base_ms() * self.animation
    }

    /// Fill for panels that float over the wallpaper.
    pub fn panel_fill(&self) -> Color {
        self.theme.color.surface_raised.fade(1.0 - self.transparency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::GRAPHIC_RATIO;

    #[test]
    fn any_accent_stays_readable_in_every_theme() {
        for theme in ThemeId::ALL {
            for hue in [
                (0, 0, 0),
                (255, 255, 255),
                (255, 0, 0),
                (0, 255, 0),
                (0, 0, 255),
                (128, 128, 128),
                (255, 255, 0),
            ] {
                let accent = Some(Color::rgb(hue.0, hue.1, hue.2));
                let design = Preferences { theme, accent, ..Default::default() }.resolve(true);
                let failed: Vec<_> =
                    design.theme.contrast_checks().into_iter().filter(|c| !c.passes()).collect();
                assert!(failed.is_empty(), "{theme:?} {hue:?}: {failed:?}");
                assert!(design.accent_ink.contrast(design.theme.color.surface) >= GRAPHIC_RATIO);
            }
        }
    }

    #[test]
    fn transparency_is_capped_so_panel_text_survives_any_wallpaper() {
        for theme in ThemeId::ALL {
            let design = Preferences { theme, transparency: 1.0, ..Default::default() }.resolve(true);
            assert!(design.transparency > 0.2, "{theme:?} should allow visible transparency");
            for level in 0..=255 {
                let seen = design.panel_fill().over(Color::rgb(level, level, level));
                let ratio = design.theme.color.text.contrast(seen);
                // Alpha is rounded to 8 bits, hence the small allowance.
                assert!(ratio >= TEXT_RATIO - 0.05, "{theme:?} grey {level}: {ratio}");
            }
        }
    }

    #[test]
    fn wild_values_are_tamed() {
        let wild = Preferences {
            transparency: f32::NAN,
            animation: -5.0,
            corners: f32::INFINITY,
            font: "  ".into(),
            ..Default::default()
        }
        .resolve(true);
        assert_eq!((wild.transparency, wild.animation, wild.corners), (0.0, 0.0, 1.5));
        assert_eq!(wild.font, DEFAULT_FONT);
    }

    #[test]
    fn windows_animation_setting_wins() {
        let design = Preferences::default().resolve(false);
        assert_eq!(design.duration(Motion::Settle), 0.0);
    }

    #[test]
    fn solid_material_is_opaque() {
        let prefs = Preferences { material: Material::Solid, ..Default::default() };
        assert_eq!(prefs.resolve(true).panel_fill().a, 255);
    }
}
