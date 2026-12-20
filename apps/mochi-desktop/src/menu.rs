//! Right-click and Mochi menus. These are normal Windows menus, so the keyboard
//! and screen readers work in them.

use mochi_design::ThemeId;
use mochi_music::Style;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::settings::{DockShape, Settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Theme(ThemeId),
    Shape(DockShape),
    Style(Style),
    Player,
    SmallPlayer,
    Online,
    Quit,
    Open,
    Keep,
    Close,
}

struct Menu {
    handle: HMENU,
}

impl Menu {
    fn new() -> Result<Self> {
        // SAFETY: plain creation; destroyed in `show` or with its parent menu.
        Ok(Self { handle: unsafe { CreatePopupMenu()? } })
    }

    fn item(&self, choices: &mut Vec<Choice>, label: &str, on: bool, choice: Choice) -> Result<()> {
        choices.push(choice);
        let flags = MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: the label outlives the call. Ids start at 1; 0 means "nothing chosen".
        unsafe { AppendMenuW(self.handle, flags, choices.len(), &HSTRING::from(label)) }
    }

    fn group(&self, label: &str, group: Self) -> Result<()> {
        // SAFETY: the parent takes over the submenu.
        unsafe { AppendMenuW(self.handle, MF_POPUP, group.handle.0 as usize, &HSTRING::from(label)) }
    }

    fn line(&self) -> Result<()> {
        // SAFETY: a separator needs no text.
        unsafe { AppendMenuW(self.handle, MF_SEPARATOR, 0, PCWSTR::null()) }
    }

    /// Shows the menu and waits for a choice. `at` is in screen pixels.
    fn show(self, owner: HWND, at: POINT, upwards: bool, choices: &[Choice]) -> Option<Choice> {
        // SAFETY: `owner` is our window. The menu is destroyed once, after use.
        unsafe {
            let before = GetForegroundWindow();
            // Without this, clicking elsewhere would not close the menu.
            let _ = SetForegroundWindow(owner);
            let side = if upwards { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
            let chosen = TrackPopupMenu(self.handle, TPM_RETURNCMD | side, at.x, at.y, None, owner, None);
            let _ = DestroyMenu(self.handle);
            let _ = SetForegroundWindow(before);
            usize::try_from(chosen.0).ok()?.checked_sub(1).and_then(|index| choices.get(index)).copied()
        }
    }
}

/// The menu behind the Mochi button.
pub fn main(owner: HWND, at: POINT, settings: &Settings) -> Option<Choice> {
    let mut choices = Vec::new();
    let build = |choices: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        let themes = Menu::new()?;
        for theme in ThemeId::ALL {
            themes.item(choices, theme.label(), theme == settings.theme, Choice::Theme(theme))?;
        }
        menu.group("Theme", themes)?;
        let shapes = Menu::new()?;
        for shape in DockShape::ALL {
            shapes.item(choices, shape.label(), shape == settings.dock_shape, Choice::Shape(shape))?;
        }
        menu.group("Dock shape", shapes)?;
        let styles = Menu::new()?;
        for style in Style::ALL {
            styles.item(choices, style.name(), style == settings.style(), Choice::Style(style))?;
        }
        menu.group("Lyrics animation", styles)?;
        menu.line()?;
        menu.item(choices, "Music player", settings.player_open, Choice::Player)?;
        menu.item(choices, "Small player", settings.player_small, Choice::SmallPlayer)?;
        menu.item(choices, "Find lyrics online", settings.lyrics_online, Choice::Online)?;
        menu.line()?;
        menu.item(choices, "Quit MOCHI", false, Choice::Quit)?;
        Ok(menu)
    };
    build(&mut choices).ok()?.show(owner, at, false, &choices)
}

/// The menu of one app in the dock.
pub fn app(owner: HWND, at: POINT, open: bool, kept: bool) -> Option<Choice> {
    let mut choices = Vec::new();
    let build = |choices: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        menu.item(choices, if open { "New window" } else { "Open" }, false, Choice::Open)?;
        menu.item(choices, "Keep in dock", kept, Choice::Keep)?;
        if open {
            menu.line()?;
            menu.item(choices, "Close", false, Choice::Close)?;
        }
        Ok(menu)
    };
    build(&mut choices).ok()?.show(owner, at, true, &choices)
}
