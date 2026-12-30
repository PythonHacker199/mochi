//! The settings. Every one of them is a row with a name, a sentence and a control, so
//! they all look the same, can be searched, and go through the same choices as the menu.

use mochi_design::ThemeId;
use mochi_design::icons::Icon;
use mochi_design::prefs::IconStyle;
use mochi_design::tokens::{Sign, Text};
use mochi_paint::{Align, Rect};

use super::{MAIN, MAST, Page, Stage, Studio, WIDE};
use crate::colors::{Gradient, stops};
use crate::dock::{Hiding, Hover, Pace, Place, Reveal, Shape, Spacing};
use crate::effects::Effect;
use crate::menu::{Choice, WindowsPage};
use crate::native::Switch;
use crate::notch::{Form, Layout, Paint};
use crate::player::Next;
use crate::scenes::Scene;
use crate::settings::{Every, Fit, Keep, Part, SetupBar, Smooth, TaskbarMode, WidgetSize};
use crate::setups::Arrangement;
use crate::skins::Skin;
use crate::taskbar::{BarColor, BarLook, SOLID};
use crate::touch::{Action, Touch};
use crate::verse::{Change, Keys, Quality};
use crate::widgets::Widget;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Appearance,
    Themes,
    Desktop,
    Screens,
    Widgets,
    Wallpaper,
    Notch,
    Music,
    Taskbar,
    Dock,
    Performance,
    Privacy,
    Shortcuts,
    Backup,
}

impl Section {
    pub const ALL: [Self; 14] = [
        Self::Appearance,
        Self::Themes,
        Self::Desktop,
        Self::Screens,
        Self::Widgets,
        Self::Wallpaper,
        Self::Notch,
        Self::Music,
        Self::Taskbar,
        Self::Dock,
        Self::Performance,
        Self::Privacy,
        Self::Shortcuts,
        Self::Backup,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Themes => "Themes",
            Self::Desktop => "Desktop",
            Self::Screens => "Screens",
            Self::Widgets => "Widgets",
            Self::Wallpaper => "Wallpaper",
            Self::Notch => "Notch",
            Self::Music => "MusicVerse",
            Self::Taskbar => "Taskbar",
            Self::Dock => "Dock",
            Self::Performance => "Performance",
            Self::Privacy => "Privacy",
            Self::Shortcuts => "Shortcuts",
            Self::Backup => "Backup and restore",
        }
    }

    const fn about(self) -> &'static str {
        match self {
            Self::Appearance => "How widgets are drawn, and what they are made of.",
            Self::Themes => "Your own desktop in each set of colours.",
            Self::Desktop => "How MOCHI starts, and how much it may change at once.",
            Self::Screens => "Your screens as they stand on your desk. Choose one to change it alone.",
            Self::Widgets => "What counts for all widgets. A right click on one changes it alone.",
            Self::Wallpaper => "What lies behind everything. Yours from Windows comes back when MOCHI ends.",
            Self::Notch => "The small dark shape at the top. It opens under the pointer.",
            Self::Music => "The player and the lyrics have a page of their own, with everything about them.",
            Self::Taskbar => {
                "The Windows taskbar stays where and what it is. MOCHI can put colour behind it."
            }
            Self::Dock => "A place for your own apps, beside the taskbar and never over it.",
            Self::Performance => "How often things are drawn and measured.",
            Self::Privacy => "What leaves this PC, and what MOCHI remembers. Most of it is off.",
            Self::Shortcuts => "Keys that work in the gallery, and one that works everywhere.",
            Self::Backup => "Everything is in one file that you can read.",
        }
    }

    /// The settings that go back together.
    const fn part(self) -> Option<Part> {
        Some(match self {
            Self::Appearance => Part::Appearance,
            Self::Themes => Part::Theme,
            Self::Widgets => Part::Widgets,
            Self::Wallpaper => Part::Wallpaper,
            Self::Notch => Part::Notch,
            Self::Taskbar => Part::Taskbar,
            Self::Dock => Part::Dock,
            Self::Performance => Part::Performance,
            Self::Desktop | Self::Screens | Self::Music | Self::Privacy | Self::Shortcuts | Self::Backup => {
                return None;
            }
        })
    }
}

enum Control<'a> {
    Switch(bool, Choice),
    Pick(Vec<(&'a str, bool, Choice)>),
    Do(Vec<(&'a str, Choice)>),
    /// Leads to another page.
    Go(&'a str, Action),
    Say(String),
}

struct Row<'a> {
    name: &'a str,
    about: &'a str,
    control: Control<'a>,
    /// Why it cannot be used now.
    why: Option<&'a str>,
}

fn row<'a>(name: &'a str, about: &'a str, control: Control<'a>) -> Row<'a> {
    Row { name, about, control, why: None }
}

impl<'a> Row<'a> {
    /// Can only be used if this is true.
    fn only(self, free: bool, why: &'a str) -> Self {
        Self { why: (!free).then_some(why), ..self }
    }

    fn fits(&self, section: Section, query: &str) -> bool {
        let mut text = format!("{} {} {}", section.label(), self.name, self.about);
        match &self.control {
            Control::Pick(all) => all.iter().for_each(|(label, ..)| text += &format!(" {label}")),
            Control::Do(all) => all.iter().for_each(|(label, _)| text += &format!(" {label}")),
            _ => {}
        }
        // "Color" finds "colour" too.
        let plain = |text: &str| text.to_lowercase().replace("colour", "color");
        let text = plain(&text);
        plain(query).split_whitespace().all(|word| text.contains(word))
    }
}

/// One of several values.
fn pick<T: Copy + PartialEq>(
    all: &[T],
    now: T,
    label: impl Fn(T) -> &'static str,
    choice: impl Fn(T) -> Choice,
) -> Control<'static> {
    Control::Pick(all.iter().map(|one| (label(*one), *one == now, choice(*one))).collect())
}

fn rows<'a>(stage: &'a Stage, section: Section, on: Option<u8>) -> Vec<Row<'a>> {
    use Control::{Do, Go, Pick, Say, Switch as Flip};
    let s = stage.settings;
    let music = |change: Change| Choice::Music(change);
    match section {
        Section::Appearance => vec![row(
            "Made of",
            "Clear and glass show your wallpaper, and take only as much colour as the words need.",
            pick(&Effect::ALL, s.effect, Effect::label, Choice::Effect),
        )],
        Section::Themes => Vec::new(),
        Section::Desktop => vec![
            row("Start with Windows", "MOCHI is there when you sign in.", Flip(stage.startup, Choice::Startup)),
            row(
                "Gaming mode",
                "No notch, no dock and no moving wallpaper until you switch it off.",
                Flip(s.gaming, Choice::Gaming),
            ),
            row(
                "Scenes and the taskbar",
                "What a scene may do there. Without your permission it does nothing.",
                pick(&SetupBar::ALL, s.setup_bar, SetupBar::label, Choice::SetupBar),
            ),
            row(
                "The desktop you had before",
                "It is kept when you use your first scene.",
                Do(vec![("Go back to it", Choice::Undo)]),
            )
            .only(s.before.is_some(), "Nothing to go back to: no scene was used yet."),
        ],
        Section::Screens => {
            let Some(screen) = stage.outside.numbered(on) else { return Vec::new() };
            let mut all = Vec::new();
            if let Some(number) = on {
                let wall = s.walls.iter().find(|wall| wall.screen == number);
                let now = wall.and_then(|wall| Scene::from_slug(&wall.wallpaper));
                let mut walls = vec![("Same as the main one", wall.is_none(), Choice::Wall(number, None))];
                walls.extend(Scene::ALL.map(|one| (one.label(), now == Some(one), Choice::Wall(number, Some(one)))));
                all.push(row("Wallpaper", "It comes back when this screen does.", Pick(walls)));
                all.push(row("Your own", "A film or picture only for this screen.", Do(vec![("Choose a file…", Choice::WallFile(number))])));
            } else {
                all.push(row("Wallpaper", "The main one. Others can have their own.", Go("Open the wallpapers", Action::Page(Page::Wallpapers))));
            }
            let index = stage.outside.screens.iter().position(|one| one.name == screen.name).unwrap_or(0);
            let here = |name: &str| stage.outside.screen(name).is_some_and(|one| one.name == screen.name);
            let notch = stage.outside.numbered(s.notch_screen).or(stage.outside.screens.first());
            let place = |on: bool, choice: Choice| Pick(vec![(if on { "It is here" } else { "Bring it here" }, on, choice)]);
            all.push(row("Notch", "On one screen at a time.", place(notch == Some(screen), Choice::NotchScreen(on))));
            all.push(row("Dock", "", place(here(&s.dock.screen), Choice::DockScreen(index))).only(s.taskbar == TaskbarMode::WithDock, "The dock is off."));
            all.push(row("MusicVerse", "", place(here(&s.verse.screen), music(Change::Screen(index)))));
            let count = s.widgets.iter().filter(|widget| widget.screen == on).count();
            let count = if count == 1 { "1 widget is here.".to_owned() } else { format!("{count} widgets are here.") };
            all.push(row("Widgets", "Drag them over, or arrange them in the designer.", Go("Arrange this screen", Action::Arrange(on))));
            all.push(row("", "", Say(count)));
            all
        }
        Section::Widgets => vec![
            row("Size", "For all that have no size of their own.", pick(&WidgetSize::ALL, s.widget_size, WidgetSize::label, Choice::Size)),
            row("Lock in place", "They cannot be dragged by mistake.", Flip(s.widgets_locked, Choice::Lock)),
            row("Tidy up", "Puts all of them side by side again.", Do(vec![("Tidy up", Choice::Tidy)])),
            row("Which ones", "All widgets, as they look on your wallpaper.", Go("Open the widgets", Action::Page(Page::Widgets))),
        ],
        Section::Wallpaper => {
            let own = Arrangement::of(s).has_own_wallpaper();
            vec![
                row("Which one", "MOCHI's own, or a film or picture of yours.", Go("Open the wallpapers", Action::Page(Page::Wallpapers))),
                row("Your own film or picture", "It stays where it is. MOCHI only shows it.", Do(vec![("Choose a file…", Choice::WallpaperFile)])),
                row("If it has another shape", "Cut at the edges, or shown whole on a plain colour.", pick(Fit::ALL, s.wallpaper_fit, Fit::label, Choice::Fit))
                    .only(own, "Only for your own films and pictures."),
                row("Part that stays", "When something is cut off.", pick(Keep::ALL, s.wallpaper_keep, Keep::label, Choice::Keep))
                    .only(own && s.wallpaper_fit == Fit::Fill, "Only for your own films and pictures that fill the screen."),
                row("Move on battery", "Off saves energy: the wallpaper then stands still.", Flip(s.wallpaper_on_battery, Choice::OnBattery)),
            ]
        }
        Section::Notch => vec![
            row("Show the notch", "", Flip(s.notch, Choice::Notch)),
            row("Shape", "", pick(&Form::ALL, s.notch_form, Form::label, Choice::NotchForm)),
            row("While it is closed", "What it says when nobody uses it.", pick(Layout::ALL, s.notch_layout, Layout::label, Choice::NotchLayout)),
            row("Filled with", "", pick(&Paint::ALL, s.notch_paint, Paint::label, Choice::NotchPaint)),
            row("Coloured edge", "A thin light in the colours below.", Flip(s.notch_glow, Choice::NotchGlow)),
            row("Stay over large windows", "Otherwise only a thin line is left while a window needs the place.", Flip(s.notch_always, Choice::NotchAlways)),
            row("Tell about changes", "Volume, charger, Bluetooth devices and copying, for a moment.", Flip(s.notch_notices, Choice::Notices)),
            row("Camera and microphone", "A green or orange dot while any app uses them.", Flip(s.notch_signs, Choice::NotchSigns)),
            row("Keep what is copied", "Texts, links, colours and the last 3 pictures, until MOCHI ends.", Flip(s.notch_texts, Choice::Texts)),
            row("Show all lyrics", "The whole list instead of one line.", Flip(s.notch_tall, Choice::NotchTall)),
        ],
        Section::Music => vec![
            row("Show MusicVerse", "It comes when a song starts in any app.", Flip(s.verse.on, music(Change::On))),
            row("Themes, player and lyrics", "", Go("Open MusicVerse", Action::Page(Page::Music))),
            row("Only while music plays", "It goes away when the song stops.", Flip(s.verse.only_playing, music(Change::OnlyPlaying))),
            row("In front of windows", "Otherwise it lies on the desktop, behind them.", Flip(s.verse.front, music(Change::Front))),
        ],
        Section::Taskbar => {
            let mode = s.taskbar;
            let on = mode == TaskbarMode::Enhanced;
            let look = s.bar_look();
            let mut all = vec![
                row("Look", "Windows draws its own signs. MOCHI only changes what is behind them.", pick(BarLook::ALL, look, BarLook::label, Choice::BarLook))
                    .only(on, "Choose \"enhanced\" above first."),
                row("Colour", "", pick(BarColor::ALL, s.bar_color, BarColor::label, Choice::BarColor))
                    .only(on && look.has_color(), "This look has no colour of its own."),
                row(
                    "See-through",
                    "Never more than the signs of Windows need to be readable.",
                    Pick(SOLID.map(|(part, label)| (label, part == s.bar_solid, Choice::BarSolid(part))).into()),
                )
                .only(on && look.sees_through(), "This look is always solid."),
            ];
            for (name, says) in checks(stage) {
                all.push(row(name, "", Say(says)));
            }
            for (switch, on) in Switch::ALL.into_iter().zip(stage.outside.switches) {
                if let Some(on) = on {
                    all.push(row(switch.label(), "A setting of Windows itself.", Flip(on, Choice::Windows(switch))));
                }
            }
            let pages = vec![
                ("Taskbar in Windows…", Choice::WindowsPage(WindowsPage::Taskbar)),
                ("Colours in Windows…", Choice::WindowsPage(WindowsPage::Colors)),
            ];
            all.push(row("More", "Pages of the Windows settings.", Do(pages)));
            all.push(
                row("As it was before", "Puts the settings of Windows back that MOCHI changed.", Do(vec![("Put back", Choice::WindowsBack)]))
                    .only(!s.windows_changed.is_empty(), "MOCHI has changed nothing."),
            );
            all
        }
        Section::Dock => {
            let d = &s.dock;
            let on = s.taskbar == TaskbarMode::WithDock;
            let why = "The dock is off.";
            let mode = if on { TaskbarMode::Native } else { TaskbarMode::WithDock };
            let mut all = vec![
                row("Show the dock", "Beside the taskbar. Drop apps, files and folders on it.", Flip(on, Choice::Taskbar(mode))),
                row("Style", "", pick(Shape::ALL, d.style, Shape::label, Choice::DockStyle)),
                row("Place", "", pick(Place::ALL, d.place, Place::label, Choice::DockPlace)),
                row("Size", "", pick(&WidgetSize::ALL, d.size, WidgetSize::label, Choice::DockSize)),
                row("Between the icons", "", pick(Spacing::ALL, d.spacing, Spacing::label, Choice::DockSpacing)),
                row("Under the pointer", "", pick(Hover::ALL, d.hover, Hover::label, Choice::DockHover)),
                row("Made of", "", pick(&Effect::ALL, s.bar_effect, |e| if e == Effect::Auto { "As the style" } else { e.label() }, Choice::BarEffect)),
                row("Goes out of the way", "", pick(Hiding::ALL, d.hiding, Hiding::label, Choice::DockHiding)),
                row("Comes back", "How long the pointer rests on its line.", pick(Reveal::ALL, d.reveal, Reveal::label, Choice::DockReveal)),
                row("Movement", "", pick(Pace::ALL, d.pace, Pace::label, Choice::DockPace)),
                row("What is in it", "Or drop it there. Drag icons to sort them; a right click takes one out.", Do(vec![("Add an app…", Choice::DockAdd)])),
            ];
            for one in all.iter_mut().skip(1) {
                one.why = (!on).then_some(why);
            }
            all
        }
        Section::Performance => vec![
            row("Moving wallpapers", "Fewer pictures in each second need less energy.", pick(Smooth::ALL, s.smooth, Smooth::label, Choice::Smooth)),
            row("Move on battery", "Off saves energy: the wallpaper then stands still.", Flip(s.wallpaper_on_battery, Choice::OnBattery)),
            row("Measure this PC", "How often system widgets read new numbers.", pick(Every::ALL, s.measure, Every::label, Choice::Measure)),
            row("MusicVerse", "Counts for shapes that move all the time. Lines always come in time.", pick(Quality::ALL, s.verse.quality, Quality::label, |q| music(Change::Quality(q)))),
            row("Less movement on battery", "In MusicVerse.", Flip(s.verse.calm, music(Change::Calm))),
            row("Gaming mode", "No notch, no dock and no moving wallpaper.", Flip(s.gaming, Choice::Gaming)),
            row("When nobody can see it", "", Say("Everything stops while a window fills the screen, the screen is off or the PC is locked.".into())),
        ],
        Section::Privacy => vec![
            row("Search for lyrics", "Sends the name of the song and the artist to lrclib.net. Nothing else, and only while this is on.", Flip(s.lyrics_online, Choice::Online)),
            row("Move with the real sound", "Listens to what the speakers play while something moves with it. It is never recorded, saved or sent.", Flip(s.verse.listen, music(Change::Listen))),
            row("Keep what is copied", "Only in memory, until MOCHI ends. Texts that you pin are written to a file on this PC.", Flip(s.notch_texts, Choice::Texts)),
            row("Weather", "Sends the name of your city to open-meteo.com, if you have typed one.", Do(vec![("Change the city…", Choice::Edit(Widget::Weather))])),
            row("Remember what I use", "For \"Again\" and \"Lately\" on the first page. It stays in a file on this PC.", Flip(s.remember, Choice::Remember)),
            row("That list", "", Do(vec![("Clear it", Choice::ClearHistory)])).only(!stage.history.entries.is_empty(), "It is empty."),
        ],
        Section::Shortcuts => {
            let mut all = vec![row(
                "Show or hide MusicVerse",
                "Works in every app.",
                pick(Keys::ALL, s.verse.keys, Keys::label, |k| music(Change::Keys(k))),
            )];
            for (name, keys) in [
                ("Go through everything", "Tab, Shift + Tab"),
                ("Go to what is beside it", "Arrow keys"),
                ("Use it", "Enter or Space"),
                ("Scroll", "Wheel, Page up, Page down, Home, End"),
                ("Close the gallery", "Esc"),
                ("In the designer: move a widget", "Arrow keys, with Shift in small steps"),
                ("Take back, do again", "Ctrl + Z, Ctrl + Y"),
                ("Save the scene", "Ctrl + S"),
                ("Take a widget out", "Delete"),
                ("In the notch: volume, song", "Wheel, Shift + wheel"),
            ] {
                all.push(row(name, "", Say(keys.into())));
            }
            all
        }
        Section::Backup => vec![
            row("Save a copy", "All settings with your scenes and themes, in one file.", Do(vec![("Save a copy…", Choice::Backup)])),
            row("Take a copy back", "What you have now is kept beside it, so you can go back.", Do(vec![("Choose a copy…", Choice::Restore)])),
            row("The files themselves", "", Do(vec![("Open the folder", Choice::Files)])),
            row("Start again", "All settings as on the first day. Your notes, tasks, scenes and themes stay.", Do(vec![("Reset the settings…", Choice::Reset(Part::All))])),
        ],
    }
}

/// Settings that are pictures on their page, as rows for the search.
fn pictured<'a>(stage: &Stage, section: Section) -> Vec<Row<'a>> {
    let s = stage.settings;
    match section {
        Section::Appearance => {
            vec![row("Look", "How widgets are drawn.", pick(&Skin::ALL, s.skin, Skin::label, Choice::Skin))]
        }
        Section::Themes => {
            vec![row("Colours", "The theme.", pick(&ThemeId::ALL, s.theme, ThemeId::label, Choice::Theme))]
        }
        Section::Taskbar => {
            let modes = pick(&TaskbarMode::ALL, s.taskbar, TaskbarMode::label, Choice::Taskbar);
            vec![row("What MOCHI adds", "The taskbar itself stays.", modes)]
        }
        Section::Notch => {
            let colors = pick(&Gradient::ALL, s.notch_colors, Gradient::label, Choice::NotchColors);
            vec![row("Colours", "Of the edge, the fill and the marks.", colors)]
        }
        _ => Vec::new(),
    }
}

/// Whether the panel behind the taskbar can be seen here, and why not.
fn checks(stage: &Stage) -> Vec<(&'static str, String)> {
    let outside = stage.outside;
    let glass = Switch::ALL.iter().zip(outside.switches).find(|(s, _)| **s == Switch::Transparent);
    let glass = glass.and_then(|(_, on)| on).unwrap_or(false);
    let version = if outside.windows_11 {
        "Windows 11: works.".to_owned()
    } else {
        "This is not Windows 11. The panel may not be visible.".to_owned()
    };
    let through = if glass {
        "Transparency is on: works.".to_owned()
    } else {
        "Transparency is off in Windows, so its taskbar hides the panel. The switch is below.".to_owned()
    };
    let signs = if stage.dark {
        "Windows draws white signs, so light looks become darker."
    } else {
        "Windows draws black signs, so dark looks become lighter."
    };
    vec![("Your version", version), ("Transparency", through), ("Readable", signs.to_owned())]
}

impl Studio {
    pub(super) fn options(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        let color = &stage.design.theme.color;
        let canvas = stage.canvas;
        let mut y = stage.page("Settings", "") - 34.0;
        y = stage.search(y, &self.query, "Type to search");
        let searching = !self.query.trim().is_empty();
        let sections = Section::ALL.map(|s| (s.label(), s == self.section && !searching, Action::Section(s)));
        stage.index(touch, y - 6.0, &sections);

        let mut y = MAST + 28.0 - self.scroll;
        let start = y;
        if searching {
            canvas.sign("Found", Sign::Page, (MAIN - 2.0, y), WIDE, color.text);
            y += 74.0;
            let mut any = false;
            for section in Section::ALL {
                let found: Vec<_> = pictured(stage, section)
                    .into_iter()
                    .chain(rows(stage, section, self.desk.on))
                    .filter(|row| row.fits(section, &self.query))
                    .collect();
                if found.is_empty() {
                    continue;
                }
                any = true;
                stage.button(touch, (MAIN, y), section.label(), false, Action::Section(section));
                y += 44.0;
                for row in &found {
                    y += self.setting(stage, touch, y, row);
                }
                y += 26.0;
            }
            if !any {
                let row = Rect::new(MAIN, y, WIDE, 24.0);
                let text = "No setting has these words.";
                canvas.text(row, text, Text::Body, color.text_secondary, Align::Left);
                y += 40.0;
            }
        } else {
            let section = self.section;
            canvas.sign(section.label(), Sign::Page, (MAIN - 2.0, y), WIDE, color.text);
            y += 66.0;
            canvas.paragraph(MAIN, y, WIDE, section.about(), Text::Body, color.text_secondary);
            y += 36.0;
            self.preview_of(stage, touch, section, &mut y);
            for row in &rows(stage, section, self.desk.on) {
                y += self.setting(stage, touch, y, row);
            }
            if section == Section::Notch {
                y = self.notch_colors(stage, touch, y);
            }
            if let Some(part) = section.part() {
                stage.rule(MAIN, y, WIDE);
                y += 14.0;
                let label = "Put this page back to how it was at first";
                stage.button(touch, (MAIN, y), label, false, Action::Choose(Choice::Reset(part)));
                y += 40.0;
            }
        }
        self.length = y - start + 60.0;
        Next::Never
    }

    /// One row. Returns its height.
    fn setting(&mut self, stage: &Stage, touch: &mut Touch, y: f32, row: &Row) -> f32 {
        const NAME: f32 = 286.0;
        let color = &stage.design.theme.color;
        let about = row.why.unwrap_or(row.about);
        let left = canvas_height(stage, about, NAME - 10.0);
        let at = Rect::new(MAIN + NAME + 14.0, y + 10.0, WIDE - NAME - 14.0, 0.0);
        let ink = if row.why.is_some() { color.text.fade(0.5) } else { color.text };
        let mut height = left;
        let muted = &mut Touch::default();
        // What cannot be used now is pale, says why, and takes no clicks.
        let touch = if row.why.is_some() { muted } else { touch };
        let draw = |touch: &mut Touch, height: &mut f32| match &row.control {
            Control::Switch(on, choice) => {
                stage.switch(touch, (at.x, at.y), if *on { "On" } else { "Off" }, *on, *choice);
            }
            Control::Pick(all) => {
                let all = all.iter().map(|(label, on, choice)| (*label, *on, Action::Choose(*choice)));
                *height = height.max(stage.options(touch, at, all.collect()) - y + 6.0);
            }
            Control::Do(all) => {
                let mut x = at.x;
                for (label, choice) in all {
                    x += stage.button(touch, (x, at.y - 5.0), label, false, Action::Choose(*choice)) + 24.0;
                }
            }
            Control::Go(label, action) => {
                stage.button(touch, (at.x, at.y - 5.0), label, false, *action);
            }
            Control::Say(text) => {
                let tall = stage.canvas.paragraph(at.x, at.y + 5.0, at.w, text, Text::Body, color.text);
                *height = height.max(tall + 26.0);
            }
        };
        if row.why.is_some() {
            let area = Rect { h: 160.0, ..at };
            stage.canvas.faded(Rect { y: y + 2.0, ..area }, 0.4, || draw(touch, &mut height));
        } else {
            draw(touch, &mut height);
        }
        if stage.is_seen(Rect::new(MAIN, y, WIDE, height)) {
            stage.rule(MAIN, y, WIDE);
            let name = Rect::new(MAIN, y + 13.0, NAME, 22.0);
            stage.canvas.text(name, row.name, Text::Heading, ink, Align::Left);
            stage.canvas.paragraph(MAIN, y + 36.0, NAME - 10.0, about, Text::Caption, color.text_secondary);
        }
        height
    }

    /// The same thing as on the desktop, drawn with what is chosen.
    fn preview_of(&mut self, stage: &Stage, touch: &mut Touch, section: Section, y: &mut f32) {
        let color = &stage.design.theme.color;
        let aspect = stage.screen.0 / stage.screen.1.max(1.0);
        let gap = 20.0;
        let tile_row = |touch: &mut Touch, tile: Rect, label: &str, about: &str, on: bool| {
            let lit = touch
                .targets
                .last()
                .is_some_and(|(rect, _)| touch.pointer.is_some_and(|(x, y)| rect.contains(x, y)))
                || self.focus == Some(touch.targets.len() - 1);
            stage.frame(tile, lit, on);
            let row = Rect::new(tile.x, tile.bottom() + 6.0, tile.w, 20.0);
            stage.canvas.text(row, label, Text::Heading, color.text, Align::Left);
            let row = Rect { y: row.y + 19.0, h: 18.0, ..row };
            stage.canvas.text(row, about, Text::Caption, color.text_secondary, Align::Left);
        };
        match section {
            Section::Themes => {
                let now = Arrangement::of(stage.settings);
                let w = (WIDE - gap) / 2.0;
                let h = w / aspect;
                for (index, theme) in ThemeId::ALL.into_iter().enumerate() {
                    let x = MAIN + (w + gap) * (index % 2) as f32;
                    let tile = Rect::new(x, *y + (h + 42.0) * (index / 2) as f32, w, h);
                    stage.reach(touch, Rect { h: h + 30.0, ..tile }, Action::Choose(Choice::Theme(theme)));
                    if stage.is_seen(tile) {
                        let scene = Arrangement { theme, ..now.clone() };
                        self.mini.thumb(stage, tile, 500 + theme as u32, &scene);
                        tile_row(touch, tile, theme.label(), "", theme == stage.settings.theme);
                    }
                }
                *y += (h + 42.0) * ThemeId::ALL.len().div_ceil(2) as f32 + 10.0;
            }
            Section::Appearance => {
                let w = (WIDE - gap * 2.0) / 3.0;
                let h = 128.0;
                let scene = self.field_scene(stage);
                for (index, skin) in Skin::ALL.into_iter().enumerate() {
                    let x = MAIN + (w + gap) * (index % 3) as f32;
                    let tile = Rect::new(x, *y + (h + 48.0) * (index / 3) as f32, w, h);
                    stage.reach(touch, Rect { h: h + 26.0, ..tile }, Action::Choose(Choice::Skin(skin)));
                    if stage.is_seen(tile) {
                        self.mini.wallpaper(stage, tile, scene, stage.settings.theme, None);
                        let (kw, kh) = Widget::Today.size();
                        let scale = 0.68;
                        let at = (tile.x + (w - kw * scale) / 2.0, tile.y + (h - kh * scale) / 2.0);
                        let what = (Widget::Today, skin, stage.settings.effect);
                        self.mini.one(stage, what, scene, tile, at, scale);
                        tile_row(touch, tile, skin.label(), "", skin == stage.settings.skin);
                    }
                }
                *y += (h + 48.0) * Skin::ALL.len().div_ceil(3) as f32;
            }
            Section::Notch => {
                let field = Rect::new(MAIN, *y, WIDE, 236.0);
                if stage.is_seen(field) {
                    let scene = self.field_scene(stage);
                    self.mini.wallpaper(stage, field, scene, stage.settings.theme, None);
                    self.mini.two_notches(stage, field);
                    stage.frame(field, false, false);
                }
                *y += 256.0;
            }
            Section::Taskbar => {
                let w = (WIDE - gap * 2.0) / 3.0;
                let h = 118.0;
                let about = ["Nothing is added", "A panel lies behind it", "Your own apps beside it"];
                for (index, mode) in TaskbarMode::ALL.into_iter().enumerate() {
                    let tile = Rect::new(MAIN + (w + gap) * index as f32, *y, w, h);
                    stage.reach(touch, Rect { h: h + 44.0, ..tile }, Action::Choose(Choice::Taskbar(mode)));
                    let name = ["Only Windows", "Enhanced", "With a dock"][index];
                    if stage.is_seen(tile) {
                        self.mini.foot(stage, tile, mode);
                        tile_row(touch, tile, name, about[index], mode == stage.settings.taskbar);
                    }
                }
                *y += h + 62.0;
            }
            Section::Dock => {
                let field = Rect::new(MAIN, *y, WIDE, 190.0);
                if stage.is_seen(field) {
                    self.mini.dock(stage, field);
                    stage.frame(field, false, false);
                }
                *y += 210.0;
            }
            Section::Screens => {
                let screens = &stage.outside.screens;
                let (mut left, mut top, mut right, mut foot) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for screen in screens {
                    let r = screen.whole;
                    (left, top) = (left.min(r.x), top.min(r.y));
                    (right, foot) = (right.max(r.right()), foot.max(r.bottom()));
                }
                let (w, h) = ((right - left).max(1.0), (foot - top).max(1.0));
                let scale = ((WIDE - 8.0) / w).min(250.0 / h);
                let theme = stage.settings.theme;
                for screen in screens {
                    let r = screen.whole;
                    let place = Rect::new(
                        MAIN + 4.0 + (r.x - left) * scale,
                        *y + 4.0 + (r.y - top) * scale,
                        r.w * scale - 6.0,
                        r.h * scale - 6.0,
                    );
                    let number = (!screen.main).then(|| screen.number());
                    let on = number == self.desk.on;
                    stage.reach(touch, place, Action::Screen(number));
                    if !stage.is_seen(place) {
                        continue;
                    }
                    let there = stage.on(screen);
                    let now = Arrangement {
                        theme,
                        ..Arrangement::of(stage.settings).portable(&stage.outside.rooms())
                    };
                    let id = 700 + u32::from(screen.number());
                    self.mini.thumb(&there, place, id, &now);
                    let lit = self.focus == Some(touch.targets.len() - 1);
                    stage.frame(place, lit, on);
                    let label = if screen.main { "Main".to_owned() } else { screen.number().to_string() };
                    let badge = Rect::new(place.x, place.bottom() - 26.0, stage.wide(&label), 26.0);
                    stage.canvas.fill(badge, 0.0, color.text);
                    stage.canvas.text(badge, &label, Text::Label, color.background, Align::Center);
                    let size = format!("{} × {}, {:.0} %", r.w, r.h, screen.scale * 100.0);
                    let words =
                        Rect::new(badge.right() + 8.0, badge.y, place.right() - badge.right() - 12.0, 26.0);
                    let ink = super::ink_on(self.field_scene(stage).tones(stage.design.theme.is_dark()).0);
                    stage.canvas.text(words, &size, Text::Caption, ink, Align::Left);
                }
                *y += h * scale + 24.0;
            }
            _ => {}
        }
    }

    /// Colours are shown and not only named.
    fn notch_colors(&mut self, stage: &Stage, touch: &mut Touch, mut y: f32) -> f32 {
        let color = &stage.design.theme.color;
        stage.rule(MAIN, y, WIDE);
        y += 13.0;
        stage.heading(MAIN, &mut y, "Colours");
        let cover = self.mini.notch.player.colors();
        let gap = 10.0;
        let w = (WIDE + gap) / Gradient::ALL.len() as f32 - gap;
        for (index, gradient) in Gradient::ALL.into_iter().enumerate() {
            let tile = Rect::new(MAIN + (w + gap) * index as f32, y, w, 34.0);
            let hover =
                stage.reach(touch, Rect { h: 56.0, ..tile }, Action::Choose(Choice::NotchColors(gradient)));
            let colors = stops(gradient.trio(stage.design, cover), 0.0, 1.0);
            stage.canvas.gradient(tile, 0.0, &colors, (tile.x, 0.0), (tile.right(), 0.0));
            let on = gradient == stage.settings.notch_colors;
            let lit = hover > 0.0 || self.focus == Some(touch.targets.len() - 1);
            stage.frame(tile, lit, false);
            if on {
                stage.canvas.outline(tile.inset(-3.0), 2.0, 2.5, color.text);
                let (x, y) = (tile.x + 12.0, tile.y + 12.0);
                let ink = super::ink_on(gradient.trio(stage.design, cover)[0]);
                stage.canvas.icon(Icon::Check, x, y, 14.0, ink, ink, IconStyle::Line);
            }
            let label = match gradient {
                Gradient::Cover => "Cover",
                Gradient::Theme => "Theme",
                other => other.label(),
            };
            let row = Rect::new(tile.x, tile.bottom() + 5.0, w + gap - 2.0, 18.0);
            stage.canvas.text(row, label, Text::Caption, color.text_secondary, Align::Left);
        }
        y + 76.0
    }
}

fn canvas_height(stage: &Stage, about: &str, width: f32) -> f32 {
    if about.is_empty() { 48.0 } else { 36.0 + stage.canvas.text_height(about, Text::Caption, width) + 14.0 }
}
