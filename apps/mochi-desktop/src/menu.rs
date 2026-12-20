//! The menu of the small icon. It is a normal Windows menu, so the keyboard and
//! screen readers work in it.

use mochi_design::ThemeId;
use mochi_music::Style;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::colors::Gradient;
use crate::effects::Effect;
use crate::notch::{Form, Paint};
use crate::pc::CITIES;
use crate::scenes::Scene;
use crate::settings::{Settings, TaskbarLook, WidgetSize};
use crate::setups::Setup;
use crate::skins::Skin;
use crate::wallpaper::Source;
use crate::widgets::{Group, Widget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Look(TaskbarLook),
    Gallery,
    Setup(Setup),
    /// Back to what the person had before the first setup.
    Undo,
    Widget(Widget),
    /// The look of all widgets.
    Skin(Skin),
    /// The look of one widget; `None` follows the others.
    WidgetSkin(Widget, Option<Skin>),
    /// What all widgets are made of, and what one of them is.
    Effect(Effect),
    WidgetEffect(Widget, Option<Effect>),
    BarEffect(Effect),
    /// Change what a widget shows.
    Edit(Widget),
    /// A city of the world clock.
    City(usize),
    /// One of the shortcuts.
    Open(usize),
    /// A file on the shelf of the notch.
    File(usize),
    Wallpaper(Option<Scene>),
    WallpaperFile,
    OnBattery,
    Size(WidgetSize),
    Lock,
    Tidy,
    Notch,
    NotchAlways,
    NotchTall,
    NotchForm(Form),
    NotchPaint(Paint),
    NotchColors(Gradient),
    NotchGlow,
    Notices,
    /// Remember copied texts.
    Texts,
    Style(Style),
    Online,
    Theme(ThemeId),
    Startup,
    Quit,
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
    fn show(self, owner: HWND, at: POINT, choices: &[Choice]) -> Option<Choice> {
        // SAFETY: `owner` is our window. The menu is destroyed once, after use.
        unsafe {
            // Without this, clicking elsewhere would not close the menu.
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenu(self.handle, flags, at.x, at.y, None, owner, None);
            let _ = DestroyMenu(self.handle);
            usize::try_from(chosen.0).ok()?.checked_sub(1).and_then(|index| choices.get(index)).copied()
        }
    }
}

pub fn main(owner: HWND, at: POINT, settings: &Settings, startup: bool) -> Option<Choice> {
    let mut list = Vec::new();
    let build = |list: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        let looks = Menu::new()?;
        for look in TaskbarLook::ALL {
            looks.item(list, look.label(), look == settings.taskbar, Choice::Look(look))?;
        }
        looks.line()?;
        for effect in Effect::ALL {
            let label = if effect == Effect::Auto { "Standard material" } else { effect.label() };
            looks.item(list, label, effect == settings.bar_effect, Choice::BarEffect(effect))?;
        }
        menu.item(list, "Open the gallery…", false, Choice::Gallery)?;
        menu.line()?;
        let setups = Menu::new()?;
        for setup in Setup::ALL {
            setups.item(list, setup.label(), setup.is_used(settings), Choice::Setup(setup))?;
        }
        if settings.before.is_some() {
            setups.line()?;
            setups.item(list, "Back to my own setup", false, Choice::Undo)?;
        }
        menu.group("Setups", setups)?;
        let wallpapers = Menu::new()?;
        let source = Source::read(&settings.wallpaper);
        wallpapers.item(list, "Your Windows wallpaper", source.is_none(), Choice::Wallpaper(None))?;
        wallpapers.line()?;
        for scene in Scene::ALL {
            let on = source == Some(Source::Scene(scene));
            wallpapers.item(list, scene.label(), on, Choice::Wallpaper(Some(scene)))?;
        }
        wallpapers.line()?;
        let file = matches!(source, Some(Source::Video(_) | Source::Picture(_)));
        wallpapers.item(list, "Your film or picture…", file, Choice::WallpaperFile)?;
        wallpapers.line()?;
        wallpapers.item(list, "Move on battery", settings.wallpaper_on_battery, Choice::OnBattery)?;
        menu.group("Live wallpaper", wallpapers)?;
        menu.group("Taskbar", looks)?;
        let widgets = Menu::new()?;
        for group in Group::ALL {
            let some = Menu::new()?;
            for kind in group.widgets() {
                let on = settings.widgets.iter().any(|w| w.kind == kind);
                some.item(list, kind.label(), on, Choice::Widget(kind))?;
            }
            widgets.group(group.label(), some)?;
        }
        widgets.line()?;
        let skins = Menu::new()?;
        for skin in Skin::ALL {
            skins.item(list, skin.label(), skin == settings.skin, Choice::Skin(skin))?;
        }
        widgets.group("Look", skins)?;
        let effects = Menu::new()?;
        for effect in Effect::ALL {
            effects.item(list, effect.label(), effect == settings.effect, Choice::Effect(effect))?;
        }
        widgets.group("Material", effects)?;
        for size in WidgetSize::ALL {
            widgets.item(list, size.label(), size == settings.widget_size, Choice::Size(size))?;
        }
        widgets.line()?;
        widgets.item(list, "Lock in place", settings.widgets_locked, Choice::Lock)?;
        widgets.item(list, "Tidy up", false, Choice::Tidy)?;
        menu.group("Widgets", widgets)?;
        let notch = Menu::new()?;
        notch.item(list, "Show the notch", settings.notch, Choice::Notch)?;
        notch.item(
            list,
            "Keep it open over maximised windows",
            settings.notch_always,
            Choice::NotchAlways,
        )?;
        notch.item(list, "Show all lyrics", settings.notch_tall, Choice::NotchTall)?;
        notch.item(
            list,
            "Tell about volume, charger and copying",
            settings.notch_notices,
            Choice::Notices,
        )?;
        notch.item(list, "Keep copied texts", settings.notch_texts, Choice::Texts)?;
        notch.line()?;
        for form in Form::ALL {
            notch.item(list, form.label(), form == settings.notch_form, Choice::NotchForm(form))?;
        }
        notch.line()?;
        for paint in Paint::ALL {
            notch.item(list, paint.label(), paint == settings.notch_paint, Choice::NotchPaint(paint))?;
        }
        notch.item(list, "Glowing edge", settings.notch_glow, Choice::NotchGlow)?;
        let colors = Menu::new()?;
        for gradient in Gradient::ALL {
            let on = gradient == settings.notch_colors;
            colors.item(list, gradient.label(), on, Choice::NotchColors(gradient))?;
        }
        notch.group("Colours", colors)?;
        menu.group("Notch", notch)?;
        let styles = Menu::new()?;
        for style in Style::ALL {
            styles.item(list, style.name(), style == settings.style(), Choice::Style(style))?;
        }
        menu.group("Lyrics animation", styles)?;
        let themes = Menu::new()?;
        for theme in ThemeId::ALL {
            themes.item(list, theme.label(), theme == settings.theme, Choice::Theme(theme))?;
        }
        menu.group("Theme", themes)?;
        menu.line()?;
        menu.item(list, "Find lyrics online", settings.lyrics_online, Choice::Online)?;
        menu.item(list, "Start with Windows", startup, Choice::Startup)?;
        menu.line()?;
        menu.item(list, "Quit MOCHI", false, Choice::Quit)?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}

/// The menu of one widget.
pub fn widget(owner: HWND, at: POINT, kind: Widget, settings: &Settings) -> Option<Choice> {
    let mut list = Vec::new();
    let build = |list: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        if kind.editable() {
            menu.item(list, "Change…", false, Choice::Edit(kind))?;
        }
        if kind == Widget::World {
            let cities = Menu::new()?;
            for (index, (name, _)) in CITIES.iter().enumerate() {
                let on = settings.own.cities.iter().any(|city| city == name);
                cities.item(list, name, on, Choice::City(index))?;
            }
            menu.group("Cities", cities)?;
        }
        let own = settings.widgets.iter().find(|w| w.kind == kind).and_then(|w| w.skin);
        let looks = Menu::new()?;
        looks.item(list, "Like the others", own.is_none(), Choice::WidgetSkin(kind, None))?;
        looks.line()?;
        for skin in Skin::ALL {
            looks.item(list, skin.label(), own == Some(skin), Choice::WidgetSkin(kind, Some(skin)))?;
        }
        menu.group("Look", looks)?;
        let own = settings.widgets.iter().find(|w| w.kind == kind).and_then(|w| w.effect);
        let effects = Menu::new()?;
        effects.item(list, "Like the others", own.is_none(), Choice::WidgetEffect(kind, None))?;
        effects.line()?;
        for effect in Effect::ALL {
            let choice = Choice::WidgetEffect(kind, Some(effect));
            effects.item(list, effect.label(), own == Some(effect), choice)?;
        }
        menu.group("Material", effects)?;
        menu.line()?;
        menu.item(list, "Lock all in place", settings.widgets_locked, Choice::Lock)?;
        menu.item(list, &format!("Remove {}", kind.label()), false, Choice::Widget(kind))?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}
