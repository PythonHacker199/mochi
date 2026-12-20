//! What people choose, kept in `%APPDATA%\MOCHI\desktop.toml`.

use std::path::{Path, PathBuf};

use mochi_design::ThemeId;
use mochi_music::Style;
use serde::{Deserialize, Serialize};

use crate::widgets::Widget;

/// How the Windows taskbar is shaped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskbarLook {
    /// Apps and tray on separate floating panels, with the weather button beside them.
    #[default]
    Islands,
    /// Only the apps and the tray.
    Dock,
    /// One floating bar.
    Bar,
    /// Left as Windows draws it.
    Windows,
}

impl TaskbarLook {
    pub const ALL: [Self; 4] = [Self::Islands, Self::Dock, Self::Bar, Self::Windows];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Islands => "Islands",
            Self::Dock => "Dock",
            Self::Bar => "Floating bar",
            Self::Windows => "Windows default",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl WidgetSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    pub const fn scale(self) -> f32 {
        match self {
            Self::Small => 0.8,
            Self::Medium => 1.0,
            Self::Large => 1.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Placed {
    pub kind: Widget,
    /// Top-left corner in pixels. `None` lets MOCHI find a free spot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeId,
    pub taskbar: TaskbarLook,
    pub notch: bool,
    /// Stay visible over maximised windows.
    pub notch_always: bool,
    /// Open the notch with the whole list of lyrics.
    pub notch_tall: bool,
    pub lyrics_style: String,
    /// Off until the person agrees: it sends song names to a lyrics library.
    pub lyrics_online: bool,
    pub widget_size: WidgetSize,
    pub widgets_locked: bool,
    // Last, because TOML wants tables after plain values.
    pub widgets: Vec<Placed>,
}

impl Default for Settings {
    fn default() -> Self {
        let placed = |kind| Placed { kind, at: None };
        Self {
            theme: ThemeId::default(),
            taskbar: TaskbarLook::default(),
            notch: true,
            notch_always: false,
            notch_tall: false,
            lyrics_style: Style::default().name().to_lowercase(),
            lyrics_online: false,
            widget_size: WidgetSize::default(),
            widgets_locked: false,
            widgets: [Widget::Today, Widget::Clock, Widget::Calendar, Widget::System, Widget::Mochi]
                .map(placed)
                .into(),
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
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|error| {
            eprintln!("mochi-desktop: {} is not valid, using the defaults: {error}", file.display());
            let _ = std::fs::copy(file, file.with_extension("toml.broken"));
            Self::default()
        });
        // Each widget exists once.
        let mut seen = Vec::new();
        settings.widgets.retain(|w| {
            !seen.contains(&w.kind) && {
                seen.push(w.kind);
                true
            }
        });
        settings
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
            taskbar: TaskbarLook::Dock,
            widgets: vec![Placed { kind: Widget::Music, at: Some((-20, 40)) }],
            ..Default::default()
        };
        settings.save(&file).expect("saves");
        assert_eq!(Settings::load(&file), settings);
        // Version 0.1 had other options; they are ignored.
        std::fs::write(&file, "theme = \"noir\"\ndock_shape = \"shelf\"\nplayer_at = [1, 2]")
            .expect("writes");
        assert_eq!(Settings::load(&file), Settings { theme: ThemeId::Noir, ..Default::default() });
        let twice = "widgets = [{ kind = \"clock\" }, { kind = \"clock\", at = [1, 2] }]";
        std::fs::write(&file, twice).expect("writes");
        assert_eq!(Settings::load(&file).widgets.len(), 1);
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
