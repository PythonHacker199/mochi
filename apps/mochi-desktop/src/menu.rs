//! The menu of the small icon. It is a normal Windows menu, so the keyboard and
//! screen readers work in it.

use mochi_design::ThemeId;
use mochi_music::{Style, Sync};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::colors::Gradient;
use crate::dock::{Hiding, Hover, Pace, Place, Reveal, Shape, Spacing};
use crate::effects::Effect;
use crate::layout::{Outside, Screen};
use crate::native::Switch;
use crate::notch::{Form, Layout, Paint};
use crate::pc::CITIES;
use crate::scenes::Scene;
use crate::settings::{Every, Fit, Keep, Part, Settings, SetupBar, Smooth, TaskbarMode, WidgetSize};
use crate::setups::Setup;
use crate::skins::Skin;
use crate::studio::designer::Step;
use crate::taskbar::{BarColor, BarLook};
use crate::verse::piece::{Shape as StageShape, Start};
use crate::verse::{self, Change, Desk, Form as PlayerForm, Look, Motion, Preset, Saved, Spot, Visual};
use crate::wallpaper::Source;
use crate::widgets::{Group, Widget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Taskbar(TaskbarMode),
    /// What setups may do to the taskbar.
    SetupBar(SetupBar),
    /// A setting of Windows itself.
    Windows(Switch),
    WindowsBack,
    /// A page of the Windows settings app.
    WindowsPage(WindowsPage),
    /// Hide the notch and the dock, and let the wallpaper stand still.
    Gaming,
    /// Bring the dock out now.
    DockShow,
    DockOpen(usize),
    DockAdd,
    DockRemove(usize),
    /// One place nearer to the start, or to the end.
    DockMove(usize, bool),
    DockPlace(Place),
    DockHiding(Hiding),
    DockReveal(Reveal),
    DockPace(Pace),
    DockSize(WidgetSize),
    DockStyle(Shape),
    DockSpacing(Spacing),
    DockHover(Hover),
    /// Another picture for one of them, and its own again.
    DockIcon(usize),
    DockPlain(usize),
    DockScreen(usize),
    Gallery,
    Setup(Setup),
    /// One of the person's own scenes.
    Mine(usize),
    /// What the designer asks for.
    Scene(Step),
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
    /// How large one of them is.
    WidgetSize(Widget, Option<WidgetSize>),
    /// What the dock is made of, and how the panel behind the taskbar looks.
    BarEffect(Effect),
    BarLook(BarLook),
    BarColor(BarColor),
    BarSolid(u8),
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
    /// The wallpaper of another screen. `None` shows the same as the main one.
    Wall(u8, Option<Scene>),
    WallFile(u8),
    Fit(Fit),
    Keep(Keep),
    Favourite(Scene),
    Smooth(Smooth),
    Measure(Every),
    OnBattery,
    Size(WidgetSize),
    Lock,
    Tidy,
    Notch,
    NotchAlways,
    NotchTall,
    NotchForm(Form),
    NotchLayout(Layout),
    NotchScreen(Option<u8>),
    /// Puts a widget on another screen.
    WidgetScreen(Widget, Option<u8>),
    NotchPaint(Paint),
    NotchColors(Gradient),
    NotchGlow,
    Notices,
    /// Show when an app uses the camera or the microphone.
    NotchSigns,
    /// Remember what is copied.
    Texts,
    /// The settings of the notch in the gallery.
    NotchSettings,
    /// Open a copied link.
    Address(usize),
    Style(Style),
    /// Something about MusicVerse.
    Music(Change),
    Online,
    Theme(ThemeId),
    Startup,
    /// Keep a list of what was used, and empty it.
    Remember,
    ClearHistory,
    Reset(Part),
    Backup,
    Restore,
    /// The folder with all files of MOCHI.
    Files,
    Quit,
}

/// What only Windows itself can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowsPage {
    /// Also for the taskbars on other screens.
    Taskbar,
    /// The accent colour.
    Colors,
}

impl WindowsPage {
    pub const fn address(self) -> &'static str {
        match self {
            Self::Taskbar => "ms-settings:taskbar",
            Self::Colors => "ms-settings:colors",
        }
    }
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
        // A single "&" would underline the next letter.
        let label = label.replace('&', "&&");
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

/// What a screen is called for the person.
pub fn screen_name(index: usize, screen: &Screen) -> String {
    let main = if screen.main { ", main" } else { "" };
    format!("Screen {} ({} × {}{main})", index + 1, screen.whole.w, screen.whole.h)
}

/// Everything about the dock that is not one of its items.
fn dock_options(menu: &Menu, list: &mut Vec<Choice>, settings: &Settings, outside: &Outside) -> Result<()> {
    let dock = &settings.dock;
    menu.item(list, "Add an app…", false, Choice::DockAdd)?;
    menu.line()?;
    let some = Menu::new()?;
    for style in Shape::ALL {
        some.item(list, style.label(), *style == dock.style, Choice::DockStyle(*style))?;
    }
    menu.group("Style", some)?;
    let some = Menu::new()?;
    for place in Place::ALL {
        some.item(list, place.label(), *place == dock.place, Choice::DockPlace(*place))?;
    }
    menu.group("Place", some)?;
    let some = Menu::new()?;
    for hiding in Hiding::ALL {
        some.item(list, hiding.label(), *hiding == dock.hiding, Choice::DockHiding(*hiding))?;
    }
    menu.group("Goes out of the way", some)?;
    let some = Menu::new()?;
    for reveal in Reveal::ALL {
        some.item(list, reveal.label(), *reveal == dock.reveal, Choice::DockReveal(*reveal))?;
    }
    menu.group("Comes back", some)?;
    let some = Menu::new()?;
    for pace in Pace::ALL {
        some.item(list, pace.label(), *pace == dock.pace, Choice::DockPace(*pace))?;
    }
    menu.group("Movement", some)?;
    let some = Menu::new()?;
    for size in WidgetSize::ALL {
        some.item(list, size.label(), size == dock.size, Choice::DockSize(size))?;
    }
    menu.group("Size", some)?;
    if outside.screens.len() > 1 {
        let used = outside.screen(&dock.screen).map(|screen| screen.name.as_str());
        let some = Menu::new()?;
        for (index, screen) in outside.screens.iter().enumerate() {
            let on = used == Some(screen.name.as_str());
            some.item(list, &screen_name(index, screen), on, Choice::DockScreen(index))?;
        }
        menu.group("Screen", some)?;
    }
    Ok(())
}

/// The menu of the dock. `item` is what the pointer is on.
pub fn dock(
    owner: HWND,
    at: POINT,
    item: Option<usize>,
    settings: &Settings,
    outside: &Outside,
) -> Option<Choice> {
    let mut list = Vec::new();
    let build = |list: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        if let Some(index) = item {
            menu.item(list, "Open", false, Choice::DockOpen(index))?;
            if index > 0 {
                menu.item(list, "Move towards the start", false, Choice::DockMove(index, false))?;
            }
            if index + 1 < settings.dock.items.len() {
                menu.item(list, "Move towards the end", false, Choice::DockMove(index, true))?;
            }
            menu.item(list, "Another icon…", false, Choice::DockIcon(index))?;
            if settings.dock.items.get(index).is_some_and(|item| settings.dock.icons.contains_key(item)) {
                menu.item(list, "Its own icon again", false, Choice::DockPlain(index))?;
            }
            menu.item(list, "Take out of the dock", false, Choice::DockRemove(index))?;
            menu.line()?;
        }
        dock_options(&menu, list, settings, outside)?;
        menu.line()?;
        menu.item(list, "Switch the dock off", false, Choice::Taskbar(TaskbarMode::Native))?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}

/// What the main menu shows besides the settings.
pub struct Now<'a> {
    pub startup: bool,
    pub outside: &'a Outside,
    /// The names of what is in the dock.
    pub items: Vec<String>,
    /// The names of the person's own scenes.
    pub scenes: Vec<String>,
    pub music: Music,
}

/// What the menus of MusicVerse show besides the settings.
pub struct Music {
    /// What is known about the times of the song's lyrics, if it has any, and by how much
    /// they are corrected.
    pub song: Option<(Option<Sync>, i32)>,
    /// The person's own mixes.
    pub mine: Vec<Saved>,
    pub away: bool,
    /// The lyrics fill a screen now.
    pub immersive: bool,
}

/// Corrections to choose from, in milliseconds. Less is sooner.
pub const STEPS: [i32; 7] = [-500, -250, -100, 0, 100, 250, 500];

/// A submenu with one tick.
fn pick<T: Copy + PartialEq>(
    list: &mut Vec<Choice>,
    parent: &Menu,
    title: &str,
    all: &[T],
    now: T,
    label: impl Fn(T) -> &'static str,
    change: impl Fn(T) -> Change,
) -> Result<()> {
    let some = Menu::new()?;
    for one in all {
        some.item(list, label(*one), *one == now, Choice::Music(change(*one)))?;
    }
    parent.group(title, some)
}

/// Everything about MusicVerse.
fn music_options(
    list: &mut Vec<Choice>,
    settings: &Settings,
    outside: &Outside,
    now: &Music,
) -> Result<Menu> {
    let (options, mix) = (&settings.verse, &settings.verse.mix);
    let menu = Menu::new()?;
    menu.item(list, "Show MusicVerse", options.on, Choice::Music(Change::On))?;
    if options.on {
        let keys = if options.keys == verse::Keys::Off { "" } else { options.keys.label() };
        let label =
            if keys.is_empty() { "Hide it for now".into() } else { format!("Hide it for now\t{keys}") };
        menu.item(list, &label, now.away, Choice::Music(Change::Hide))?;
    }
    menu.item(list, "Immersive lyrics", now.immersive, Choice::Music(Change::Full))?;
    menu.item(list, "Compact player", options.on && !options.staged, Choice::Music(Change::Compact))?;
    menu.line()?;
    let stages = Menu::new()?;
    for start in Start::READY {
        let on = options.on && options.piece().is_some_and(|piece| piece.from == *start);
        stages.item(list, start.label(), on, Choice::Music(Change::Enter(*start)))?;
    }
    if let Some(piece) = options.piece() {
        pick(
            list,
            &stages,
            "On the desktop",
            StageShape::ALL,
            piece.shape,
            StageShape::label,
            Change::Shape,
        )?;
    }
    menu.group("Composition", stages)?;
    let themes = Menu::new()?;
    for preset in Preset::ALL {
        let on = options.uses(&preset.mix(), None);
        themes.item(list, preset.label(), on, Choice::Music(Change::Preset(*preset)))?;
    }
    if !now.mine.is_empty() {
        themes.line()?;
        for (index, own) in now.mine.iter().enumerate() {
            let on = options.uses(&own.mix, own.stage.as_ref());
            themes.item(list, &own.name, on, Choice::Music(Change::Mine(index)))?;
        }
    }
    themes.line()?;
    themes.item(list, "Save this one…", false, Choice::Music(Change::Save))?;
    themes.item(list, "Import a theme…", false, Choice::Music(Change::Bring))?;
    themes.item(list, "Export this one…", false, Choice::Music(Change::Export))?;
    themes.item(list, "Folder with your themes…", false, Choice::Music(Change::Folder))?;
    menu.group("Theme", themes)?;
    let layers = Menu::new()?;
    for (label, on, change) in [
        ("Player", mix.show_player, Change::ShowPlayer),
        ("Lyrics", mix.lyrics, Change::Lyrics),
        ("Artwork", mix.cover, Change::Cover),
        ("Sound shape", mix.show_sound, Change::ShowSound),
    ] {
        layers.item(list, label, on, Choice::Music(change))?;
    }
    menu.group("Layers", layers)?;
    pick(list, &menu, "Player", PlayerForm::SHOWN, mix.player, PlayerForm::label, Change::Player)?;
    pick(list, &menu, "Place of the player", Spot::ALL, mix.player_at, Spot::label, Change::PlayerAt)?;
    pick(list, &menu, "Look of the lyrics", Look::ALL, mix.look, Look::label, Change::Look)?;
    pick(list, &menu, "Place of the lyrics", Spot::ALL, mix.lyrics_at, Spot::label, Change::LyricsAt)?;
    pick(list, &menu, "Shape for the sound", Visual::ALL, mix.visual, Visual::label, Change::Visual)?;
    pick(list, &menu, "Movement", Motion::ALL, mix.motion, Motion::label, Change::Motion)?;
    if options.on {
        menu.item(list, "Move the lyrics", false, Choice::Music(Change::MoveLyrics))?;
    }
    menu.line()?;
    if let Some((sync, by)) = now.song {
        let song = Menu::new()?;
        if sync.is_some_and(|sync| sync != Sync::None) {
            for step in STEPS {
                let label = match step {
                    0 => "In time (0)".to_owned(),
                    step if step < 0 => format!("{} ms sooner", -step),
                    step => format!("{step} ms later"),
                };
                song.item(list, &label, step == by, Choice::Music(Change::LaterTo(step)))?;
            }
            song.line()?;
        } else if sync.is_some() {
            song.item(list, "Next line", false, Choice::Music(Change::Turn(1)))?;
            song.item(list, "Previous line", false, Choice::Music(Change::Turn(-1)))?;
            song.line()?;
        }
        song.item(list, "Edit words and times…", false, Choice::Music(Change::Desk(Desk::Open)))?;
        song.item(list, "Take them from a file…", false, Choice::Music(Change::Desk(Desk::Import)))?;
        song.item(list, "Write them…", false, Choice::Music(Change::Desk(Desk::New)))?;
        menu.group("Lyrics of this song", song)?;
    }
    menu.item(list, "In front of other windows", options.front, Choice::Music(Change::Front))?;
    menu.item(list, "Only while music plays", options.only_playing, Choice::Music(Change::OnlyPlaying))?;
    menu.item(list, "Less movement on battery", options.calm, Choice::Music(Change::Calm))?;
    menu.item(list, "Move with the real sound", options.listen, Choice::Music(Change::Listen))?;
    pick(
        list,
        &menu,
        "Quality",
        verse::Quality::ALL,
        options.quality,
        verse::Quality::label,
        Change::Quality,
    )?;
    pick(
        list,
        &menu,
        "Shortcut to hide it",
        verse::Keys::ALL,
        options.keys,
        verse::Keys::label,
        Change::Keys,
    )?;
    if outside.screens.len() > 1 {
        let used = outside.screen(&options.screen).map(|screen| screen.name.as_str());
        let some = Menu::new()?;
        for (index, screen) in outside.screens.iter().enumerate() {
            let on = used == Some(screen.name.as_str());
            some.item(list, &screen_name(index, screen), on, Choice::Music(Change::Screen(index)))?;
        }
        menu.group("Screen", some)?;
    }
    Ok(menu)
}

/// The menu of the player and of the lyrics.
pub fn music(owner: HWND, at: POINT, settings: &Settings, outside: &Outside, now: &Music) -> Option<Choice> {
    let mut list = Vec::new();
    let build = |list: &mut Vec<Choice>| -> Result<Menu> {
        let menu = music_options(list, settings, outside, now)?;
        menu.line()?;
        menu.item(list, "All options in the gallery…", false, Choice::Gallery)?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}

fn taskbar(list: &mut Vec<Choice>, settings: &Settings, now: &Now) -> Result<Menu> {
    let menu = Menu::new()?;
    for mode in TaskbarMode::ALL {
        menu.item(list, mode.label(), mode == settings.taskbar, Choice::Taskbar(mode))?;
    }
    menu.line()?;
    let some = Menu::new()?;
    for look in BarLook::ALL {
        some.item(list, look.label(), *look == settings.bar_look(), Choice::BarLook(*look))?;
    }
    menu.group("Look of the panel", some)?;
    let some = Menu::new()?;
    for bar in SetupBar::ALL {
        some.item(list, bar.label(), bar == settings.setup_bar, Choice::SetupBar(bar))?;
    }
    menu.group("When I use a scene", some)?;
    let some = Menu::new()?;
    for (switch, on) in Switch::ALL.into_iter().zip(now.outside.switches) {
        if let Some(on) = on {
            some.item(list, switch.label(), on, Choice::Windows(switch))?;
        }
    }
    some.line()?;
    if !settings.windows_changed.is_empty() {
        some.item(list, "Put back what MOCHI changed", false, Choice::WindowsBack)?;
    }
    some.item(list, "More in Windows…", false, Choice::WindowsPage(WindowsPage::Taskbar))?;
    some.item(list, "Accent colour in Windows…", false, Choice::WindowsPage(WindowsPage::Colors))?;
    menu.group("Settings of Windows", some)?;
    Ok(menu)
}

pub fn main(owner: HWND, at: POINT, settings: &Settings, now: &Now) -> Option<Choice> {
    let mut list = Vec::new();
    let build = |list: &mut Vec<Choice>| -> Result<Menu> {
        let menu = Menu::new()?;
        menu.item(list, "Open the gallery…", false, Choice::Gallery)?;
        menu.line()?;
        let setups = Menu::new()?;
        for setup in Setup::ALL {
            setups.item(list, setup.label(), setup.is_used(settings), Choice::Setup(setup))?;
        }
        if !now.scenes.is_empty() {
            setups.line()?;
            for (index, name) in now.scenes.iter().enumerate() {
                setups.item(list, name, false, Choice::Mine(index))?;
            }
        }
        if settings.before.is_some() {
            setups.line()?;
            setups.item(list, "Back to my own desktop", false, Choice::Undo)?;
        }
        menu.group("Scenes", setups)?;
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
        menu.group("Taskbar", taskbar(list, settings, now)?)?;
        if settings.taskbar == TaskbarMode::WithDock {
            let dock = Menu::new()?;
            for (index, name) in now.items.iter().enumerate() {
                dock.item(list, name, false, Choice::DockOpen(index))?;
            }
            dock.line()?;
            dock.item(list, "Bring it out now", false, Choice::DockShow)?;
            dock_options(&dock, list, settings, now.outside)?;
            menu.group("Dock", dock)?;
        }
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
            "Tell about volume, charger, devices and copying",
            settings.notch_notices,
            Choice::Notices,
        )?;
        notch.item(list, "Show camera and microphone", settings.notch_signs, Choice::NotchSigns)?;
        notch.item(list, "Keep what is copied", settings.notch_texts, Choice::Texts)?;
        notch.line()?;
        for form in Form::ALL {
            notch.item(list, form.label(), form == settings.notch_form, Choice::NotchForm(form))?;
        }
        notch.line()?;
        for paint in Paint::ALL {
            notch.item(list, paint.label(), paint == settings.notch_paint, Choice::NotchPaint(paint))?;
        }
        notch.item(list, "Coloured edge", settings.notch_glow, Choice::NotchGlow)?;
        let layouts = Menu::new()?;
        for layout in Layout::ALL {
            layouts.item(
                list,
                layout.label(),
                *layout == settings.notch_layout,
                Choice::NotchLayout(*layout),
            )?;
        }
        notch.group("While it is closed", layouts)?;
        let colors = Menu::new()?;
        for gradient in Gradient::ALL {
            let on = gradient == settings.notch_colors;
            colors.item(list, gradient.label(), on, Choice::NotchColors(gradient))?;
        }
        notch.group("Colours", colors)?;
        menu.group("Notch", notch)?;
        menu.group("MusicVerse", music_options(list, settings, now.outside, &now.music)?)?;
        let styles = Menu::new()?;
        for style in Style::ALL {
            styles.item(list, style.name(), style == settings.style(), Choice::Style(style))?;
        }
        menu.group("Lyrics in the notch", styles)?;
        let themes = Menu::new()?;
        for theme in ThemeId::ALL {
            themes.item(list, theme.label(), theme == settings.theme, Choice::Theme(theme))?;
        }
        menu.group("Theme", themes)?;
        menu.line()?;
        menu.item(list, "Find lyrics online", settings.lyrics_online, Choice::Online)?;
        menu.item(list, "Gaming mode", settings.gaming, Choice::Gaming)?;
        menu.item(list, "Start with Windows", now.startup, Choice::Startup)?;
        menu.line()?;
        menu.item(list, "Quit MOCHI", false, Choice::Quit)?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}

/// The menu of one widget.
pub fn widget(
    owner: HWND,
    at: POINT,
    kind: Widget,
    settings: &Settings,
    outside: &Outside,
) -> Option<Choice> {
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
        let placed = settings.widgets.iter().find(|w| w.kind == kind);
        let sizes = Menu::new()?;
        let own = placed.and_then(|w| w.size);
        sizes.item(list, "Like the others", own.is_none(), Choice::WidgetSize(kind, None))?;
        sizes.line()?;
        for size in WidgetSize::ALL {
            sizes.item(list, size.label(), own == Some(size), Choice::WidgetSize(kind, Some(size)))?;
        }
        menu.group("Size", sizes)?;
        if outside.screens.len() > 1 {
            let some = Menu::new()?;
            for (index, screen) in outside.screens.iter().enumerate() {
                let number = (!screen.main).then(|| screen.number());
                let on = placed.is_some_and(|w| w.screen == number);
                some.item(list, &screen_name(index, screen), on, Choice::WidgetScreen(kind, number))?;
            }
            menu.group("Screen", some)?;
        }
        menu.line()?;
        menu.item(list, "Lock all in place", settings.widgets_locked, Choice::Lock)?;
        menu.item(list, &format!("Remove {}", kind.label()), false, Choice::Widget(kind))?;
        Ok(menu)
    };
    build(&mut list).ok()?.show(owner, at, &list)
}
