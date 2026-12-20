//! What people choose, kept in `%APPDATA%\MOCHI\desktop.toml`.

use std::path::{Path, PathBuf};

use mochi_design::ThemeId;
use mochi_music::Style;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DockShape {
    /// A floating pill.
    #[default]
    Cloud,
    /// Stands on the bottom edge of the screen.
    Shelf,
    /// Apps and tools on separate panels.
    Islands,
    /// Icons only.
    Clear,
}

impl DockShape {
    pub const ALL: [Self; 4] = [Self::Cloud, Self::Shelf, Self::Islands, Self::Clear];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cloud => "Cloud",
            Self::Shelf => "Shelf",
            Self::Islands => "Islands",
            Self::Clear => "Clear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeId,
    pub dock_shape: DockShape,
    /// Apps kept in the dock. `None` follows the Windows taskbar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dock_apps: Option<Vec<String>>,
    pub lyrics_style: String,
    /// Off until the person agrees: it sends song names to a lyrics library.
    pub lyrics_online: bool,
    pub player_open: bool,
    pub player_small: bool,
    /// Top-left corner in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_at: Option<(i32, i32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeId::default(),
            dock_shape: DockShape::default(),
            dock_apps: None,
            lyrics_style: Style::default().name().to_lowercase(),
            lyrics_online: false,
            player_open: true,
            player_small: false,
            player_at: None,
        }
    }
}

impl Settings {
    pub fn style(&self) -> Style {
        Style::from_name(&self.lyrics_style).unwrap_or_default()
    }

    /// Reads the file. A missing file gives the defaults; a broken one is kept
    /// next to the new one, so nothing a person wrote by hand is lost.
    pub fn load(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("mochi-desktop: {} is not valid, using the defaults: {error}", file.display());
            let _ = std::fs::copy(file, file.with_extension("toml.broken"));
            Self::default()
        })
    }

    /// Writes to a second file first, so a crash cannot leave half a file.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("toml.new");
        std::fs::write(&new, text)?;
        std::fs::rename(new, file)
    }
}

/// `MOCHI_CONFIG` names another file, for trying things out.
pub fn file() -> PathBuf {
    std::env::var_os("MOCHI_CONFIG").map_or_else(
        || PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("MOCHI").join("desktop.toml"),
        PathBuf::from,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip_and_a_broken_file_is_kept() {
        let folder = std::env::temp_dir().join(format!("mochi-settings-{}", std::process::id()));
        let file = folder.join("desktop.toml");
        let settings = Settings {
            theme: ThemeId::Noir,
            dock_shape: DockShape::Islands,
            dock_apps: Some(vec![r"C:\Apps\A b.lnk".into()]),
            player_at: Some((-20, 40)),
            ..Default::default()
        };
        settings.save(&file).expect("saves");
        assert_eq!(Settings::load(&file), settings);
        std::fs::write(&file, "theme = \"cloud-light\"\nfuture_option = 1").expect("writes");
        assert_eq!(Settings::load(&file), Settings::default(), "unknown options are ignored");
        std::fs::write(&file, "theme = 5").expect("writes");
        assert_eq!(Settings::load(&file), Settings::default());
        assert!(folder.join("desktop.toml.broken").exists());
        std::fs::remove_dir_all(folder).expect("cleans up");
    }

    #[test]
    fn lyrics_stay_offline_until_someone_agrees() {
        assert!(!Settings::default().lyrics_online);
    }
}
