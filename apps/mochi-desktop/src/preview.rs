//! Draws the notch, the widgets and the taskbar panels with sample content into
//! PNG files.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::tokens::Text;
use mochi_design::{Color, Preferences, ThemeId};
use mochi_music::{Lyrics, Style, Track};
use mochi_paint::{Align, Canvas, PngWriter, Rect, Resources};
use windows::Win32::Foundation::RECT;
use windows::core::Result;

use crate::apps::Pixels;
use crate::backdrop::{Behind, Shown};
use crate::colors::Gradient;
use crate::effects::Effect;
use crate::facts::{Battery, Focus, Load, Now};
use crate::media::{Playing, Words};
use crate::mixer::{App, Volume};
use crate::notch::{self, Form, Mode, Notch, Notice, Paint, Tab};
use crate::pc::{CityTime, Drive, PAST, Pc};
use crate::pocket::Pocket;
use crate::scenes::{Painter, Scene as Wallpaper};
use crate::settings::{Own, Settings, Task};
use crate::setups::Setup;
use crate::skins::Skin;
use crate::sound::{BANDS, Bands};
use crate::studio::{self, Page, Stage, Studio};
use crate::taskbar;
use crate::touch::Touch;
use crate::weather::{Day, Forecast, Report, Sky};
use crate::widgets::{self, Keep, Panel, Widget};

const SCREEN: (f32, f32) = (1536.0, 960.0);
/// Written for this preview.
const SONG: &str = "[00:06.00]Morning light on quiet screens\n[00:10.00]Little clouds in blue and cream\n\
    [00:14.00]Stay a while, the day is new\n[00:18.00]I saved a patch of sky for you\n\
    [00:22.00]Soft and slow we drift along\n[00:26.00]Humming half a sleepy song\n[00:40.00]Stay a while";

fn cover() -> Arc<Pixels> {
    let side = 96u32;
    let data = (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 / 96.0, (i / side) as f32 / 96.0);
            let sun = ((x - 0.68).powi(2) + (y - 0.34).powi(2)).sqrt() < 0.17;
            let hill = y > 0.72 - 0.12 * (x * 7.0).sin();
            let [r, g, b] = match (hill, sun) {
                (true, _) => [58.0, 62.0 + 40.0 * x, 128.0],
                (_, true) => [255.0, 226.0, 180.0],
                _ => [240.0 - 60.0 * y, 140.0 + 40.0 * y, 170.0 + 50.0 * x],
            };
            [b as u8, g as u8, r as u8, 255]
        })
        .collect();
    Arc::new(Pixels { width: side, height: side, data })
}

fn song(position: f64, art: bool) -> Playing {
    let track = Track {
        title: "Patch of Sky".into(),
        artist: "The Quiet Clouds".into(),
        album: "Preview".into(),
        duration: 184.0,
    };
    let mut playing = Playing::new(track, true, position);
    playing.art = art.then(cover);
    playing
}

/// How the notch should look in one picture.
#[derive(Clone, Default)]
struct Scene {
    mode: Mode,
    tab: Tab,
    playing: Option<Playing>,
    words: Words,
    notice: Option<Notice>,
    settings: Settings,
    /// With files and texts.
    full: bool,
}

struct Sample {
    now: Now,
    focus: Focus,
    playing: Playing,
    words: Words,
    own: Own,
    nothing: Own,
    pc: Pc,
    cities: Vec<CityTime>,
    weather: Report,
    photo: Arc<Pixels>,
    apps: Vec<App>,
    pocket: Pocket,
}

impl Sample {
    fn new() -> Self {
        let now = Now {
            year: 2026,
            month: 12,
            day: 20,
            weekday: 6,
            hour: 10,
            minute: 24,
            time: "10:24".into(),
            date: "Sunday 20 December".into(),
            month_name: "December".into(),
            days: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].map(str::to_owned),
            ..Default::default()
        };
        let words = Words::Found(Arc::new(Lyrics::parse(SONG, 184.0)));
        let task = |text: &str, done| Task { text: text.into(), done };
        let own = Own {
            note: "Ask Robin about the blue paint. Bring the long ladder!".into(),
            tasks: vec![
                task("Water the plants", true),
                task("Send the holiday cards", false),
                task("Twenty minutes of piano", false),
                task("Find the other glove", false),
            ],
            ..Default::default()
        };
        let wave = |i: usize, speed: f32| (i as f32 * speed).sin() * 0.5 + 0.5;
        let line = |speed: f32, size: f32| {
            (0..PAST).map(|i| (0.15 + wave(i, speed) * wave(i, 0.13)) * size).collect()
        };
        let pc = Pc {
            down: line(0.31, 4_200_000.0),
            up: line(0.53, 600_000.0),
            busy: line(0.41, 0.6),
            cores: (0..12).map(|i| 0.08 + 0.7 * wave(i, 1.7)).collect(),
            drives: vec![
                Drive { letter: 'C', used: 402 << 30, total: 476 << 30 },
                Drive { letter: 'D', used: 310 << 30, total: 931 << 30 },
            ],
            memory: (9_300 << 20, 16_100 << 20),
            on_for: 183_900,
            processor: "Sample Core 12".into(),
            windows: "Windows 11 25H2".into(),
        };
        let city = |name: &str, hour, text: &str| CityTime {
            name: name.into(),
            hour,
            minute: 24,
            text: text.into(),
        };
        let day = |weekday, sky, high, low| Day { weekday, sky, high, low };
        let forecast = Forecast {
            city: "Cloudville".into(),
            now: 8.0,
            sky: Sky::Partly,
            night: false,
            days: vec![
                day(6, Sky::Partly, 9.0, 3.0),
                day(0, Sky::Rain, 7.0, 4.0),
                day(1, Sky::Storm, 8.0, 2.0),
                day(2, Sky::Snow, 1.0, -4.0),
                day(3, Sky::Clear, 3.0, -2.0),
            ],
        };
        Self {
            now,
            focus: Focus::default(),
            playing: song(16.0, true),
            words,
            own,
            nothing: Own::default(),
            pc,
            cities: vec![
                city("New York", 5, "05:24"),
                city("London", 10, "10:24"),
                city("Tokyo", 19, "19:24"),
            ],
            weather: Report::Found(Arc::new(forecast)),
            photo: cover(),
            apps: vec![App::named("Music player", 0.8), App::named("Browser", 0.45), App::named("Chat", 0.3)],
            pocket: Pocket {
                files: ["Garden plan.pdf", "Holiday.jpg", "Voice note.m4a", "Budget.xlsx", "Old photos"]
                    .map(|name| Path::new("C:\\").join(name))
                    .into(),
                texts: ["Meet at the old lighthouse at six", "#A8D8F0", "Two cups of flour, one of sugar"]
                    .map(str::to_owned)
                    .into(),
            },
        }
    }

    fn notch(&self, canvas: &Canvas, res: &Resources, design: &Design, scene: &Scene) {
        let mut notch = Notch::settled(scene.mode, scene.tab);
        let (song, nothing) = ("Stay a while, the day is new", Pocket::default());
        let view = notch::View {
            settings: &scene.settings,
            now: &self.now,
            battery: Some(Battery { percent: 82, charging: false }),
            focus: &self.focus,
            song: scene.playing.as_ref().map(|_| song),
            playing: scene.playing.as_ref(),
            words: &scene.words,
            loudness: 0.7,
            elapsed: 16.0,
            notice: scene.notice,
            volume: Some(Volume { level: 0.62, muted: false }),
            apps: if scene.full { &self.apps } else { &[] },
            pocket: if scene.full { &self.pocket } else { &nothing },
            load: Load { cpu: 0.23, memory: 0.58, disk: 0.86 },
            pc: &self.pc,
            weather: &Report::Off,
        };
        notch.draw(canvas, res, design, &view, &mut Touch::default());
    }

    /// `full` adds music and everything that people enter themselves.
    fn view(&self, full: bool) -> widgets::View<'_> {
        widgets::View {
            now: &self.now,
            battery: Some(Battery { percent: 82, charging: false }),
            load: Load { cpu: 0.23, memory: 0.58, disk: 0.86 },
            focus: &self.focus,
            playing: full.then_some(&self.playing),
            words: &self.words,
            style: Style::Glow,
            elapsed: 16.0,
            own: if full { &self.own } else { &self.nothing },
            pc: &self.pc,
            cities: &self.cities,
            weather: if full { self.weather.clone() } else { Report::Off },
            photo: full.then(|| self.photo.clone()),
            bands: if full { bands() } else { [0.0; BANDS] },
        }
    }

    fn widget(&self, canvas: &Canvas, res: &Resources, base: &Design, kind: Widget, card: &Card) {
        let (view, design) = (self.view(card.full), card.skin.design(base));
        let behind = card.shown.map(|shown| {
            let (x, y) = (widgets::MARGIN - card.at.0, widgets::MARGIN - card.at.1);
            shown.behind(Rect::new(x, y, card.screen.0, card.screen.1))
        });
        let panel = Panel { skin: card.skin, effect: card.effect, behind: behind.as_ref() };
        widgets::draw(kind, &panel, canvas, res, &design, &view, &mut Keep::default(), &mut Touch::default());
    }
}

/// How a widget should look in one picture.
#[derive(Clone, Copy)]
struct Card<'a> {
    skin: Skin,
    effect: Effect,
    full: bool,
    shown: Option<&'a Shown>,
    at: (f32, f32),
    screen: (f32, f32),
}

fn bands() -> Bands {
    std::array::from_fn(|i| 0.75 * (i as f32 * 0.55).sin().abs() / (1.0 + i as f32 * 0.03))
}

/// Stands in for the buttons that Windows draws.
fn sample_buttons(canvas: &Canvas, design: &Design, top: f32) {
    let white = Color::WHITE;
    let icons = [Icon::Grid, Icon::Folder, Icon::Globe, Icon::Music, Icon::Image, Icon::Note, Icon::Chart];
    for (index, icon) in icons.into_iter().enumerate() {
        let x = 615.0 + 44.0 * index as f32;
        canvas.icon(icon, x, top + 24.0, 24.0, white, design.theme.color.accent, IconStyle::Duotone);
    }
    for (icon, x) in [(Icon::Wifi, 1320.0), (Icon::Bell, 1352.0), (Icon::Battery, 1384.0)] {
        canvas.icon(icon, x, top + 24.0, 17.0, white, white.fade(0.0), IconStyle::Duotone);
    }
    for (y, text) in [(5.0, "10:24"), (23.0, "20/12/2026")] {
        canvas.text(Rect::new(1400.0, top + y, 112.0, 20.0), text, Text::Caption, white, Align::Right);
    }
}

fn style_name(style: Style) -> String {
    style.name().to_lowercase()
}

/// Other widgets on each of the large pictures.
fn some_for(theme: ThemeId) -> [Widget; 8] {
    use Widget::*;
    match theme {
        ThemeId::CloudLight => [Today, Clock, Calendar, System, Mochi, Music, Weather, Tasks],
        ThemeId::CloudDark => [Flip, Rings, Orbit, Album, Week, Hive, Arch, Links],
        ThemeId::CottonCandy => [Colour, Ticks, Moon, Sidebar, Photo, YearDots, Spaced, Focus],
        ThemeId::Noir => [Slim, Stack, BigDay, Dots, Month, Network, World, Battery],
    }
}

/// The pages of the notch, its messages, shapes and colours.
fn write_pages(folder: &Path, png: &PngWriter, res: &Resources, sample: &Sample) -> Result<()> {
    let design = Preferences::default().resolve(true);
    let mut scenes = Vec::new();
    let texts = Settings { notch_texts: true, ..Default::default() };
    for full in [true, false] {
        for tab in [Tab::Sound, Tab::Shelf, Tab::Copied, Tab::Focus, Tab::Pc, Tab::Home] {
            if full || matches!(tab, Tab::Shelf | Tab::Copied) {
                let settings = if full { texts.clone() } else { Settings::default() };
                scenes.push(Scene { mode: Mode::Open, tab, settings, full, ..Default::default() });
            }
        }
    }
    let volume = Volume { level: 0.62, muted: false };
    for notice in [Notice::Volume(volume), Notice::Plugged(82), Notice::Low(10), Notice::Copied] {
        scenes.push(Scene { mode: Mode::Closed, notice: Some(notice), ..Default::default() });
    }
    for (index, colors) in Gradient::ALL.into_iter().enumerate() {
        let settings = Settings {
            notch_form: Form::ALL[(index + 1) % 2],
            notch_paint: Paint::ALL[2 - index % 3],
            notch_colors: colors,
            ..Default::default()
        };
        let (playing, words) = (Some(sample.playing.clone()), sample.words.clone());
        let mode = if index < 5 { Mode::Open } else { Mode::Closed };
        scenes.push(Scene { mode, playing, words, settings, ..Default::default() });
    }
    let (w, h) = (notch::SIZE.0, 304.0);
    let rows = scenes.len().div_ceil(4) as f32;
    png.write(res, ((w * 4.0) as u32, (h * rows) as u32), 1.0, &folder.join("notch-pages.png"), |target| {
        let canvas = Canvas::begin(target, res, &design)?;
        canvas.scene(Rect::new(0.0, 0.0, w * 4.0, h * rows), 0.0, &design.theme.scene);
        for (index, scene) in scenes.iter().enumerate() {
            canvas.posed(0.0, 0.0, 1.0, ((index % 4) as f32 * w, (index / 4) as f32 * h), || {
                sample.notch(&canvas, res, &design, scene);
            });
        }
        canvas.finish()
    })
}

/// The four materials, over a light and a dark wallpaper.
fn write_effects(folder: &Path, png: &PngWriter, res: &Resources, sample: &Sample) -> Result<()> {
    let (w, h) = (540.0, 560.0);
    png.write(res, ((w * 4.0) as u32, (h * 2.0) as u32), 1.0, &folder.join("effects.png"), |target| {
        let design = Preferences::default().resolve(true);
        let canvas = Canvas::begin(target, res, &design)?;
        for (row, (theme, scene)) in
            [(ThemeId::CloudLight, Wallpaper::Waves), (ThemeId::CloudDark, Wallpaper::Aurora)]
                .into_iter()
                .enumerate()
        {
            let design = Preferences { theme, ..Default::default() }.resolve(true);
            let Some(shown) = Shown::sample(&canvas, scene, &design, (w, h)) else { continue };
            for (column, effect) in Effect::ALL.into_iter().skip(1).enumerate() {
                let corner = (w * column as f32, h * row as f32);
                let at = |x: f32, y: f32, draw: &dyn Fn()| {
                    canvas.posed(0.0, 0.0, 1.0, (corner.0 + x, corner.1 + y), draw);
                };
                at(0.0, 0.0, &|| {
                    canvas.clipped(Rect::new(0.0, 0.0, w, h), || {
                        Painter::default().draw(scene, &canvas, res, &design, (w, h), 48.4, &bands());
                    });
                });
                let places = [
                    (Widget::Today, 20.0, 20.0),
                    (Widget::Rings, 364.0, 20.0),
                    (Widget::Weather, 20.0, 192.0),
                    (Widget::Ticks, 364.0, 192.0),
                ];
                for (kind, x, y) in places {
                    let shown = Some(&shown);
                    let card =
                        Card { skin: Skin::Card, effect, full: true, shown, at: (x, y), screen: (w, h) };
                    at(x - widgets::MARGIN, y - widgets::MARGIN, &|| {
                        sample.widget(&canvas, res, &design, kind, &card);
                    });
                }
                let top = h - 60.0;
                at(0.0, top - taskbar::ABOVE, &|| {
                    let panels = [RECT { left: 60, top: 3, right: 480, bottom: 45 }];
                    let behind: Behind = shown.behind(Rect::new(0.0, taskbar::ABOVE - top, w, h));
                    taskbar::draw(&canvas, &design, &panels, 1.0, true, effect, Some(&behind));
                });
                let label = Rect::new(0.0, 372.0, w, 30.0);
                at(0.0, 0.0, &|| {
                    canvas.text(label, effect.label(), Text::Title, Color::WHITE, Align::Center)
                });
            }
        }
        canvas.finish()
    })
}

pub fn write(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let res = Resources::new()?;
    let png = PngWriter::new()?;
    let sample = Sample::new();
    let at = |canvas: &Canvas, x: f32, y: f32, draw: &dyn Fn()| canvas.posed(0.0, 0.0, 1.0, (x, y), draw);

    for theme in ThemeId::ALL {
        let design = Preferences { theme, ..Default::default() }.resolve(true);
        let file = folder.join(format!("desktop-{}.png", theme.slug()));
        png.write(&res, (SCREEN.0 as u32, SCREEN.1 as u32), 1.0, &file, |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            let scene = match theme {
                ThemeId::CloudLight => Wallpaper::Clouds,
                ThemeId::CloudDark => Wallpaper::Aurora,
                ThemeId::CottonCandy => Wallpaper::Petals,
                ThemeId::Noir => Wallpaper::Waves,
            };
            Painter::default().draw(scene, &canvas, &res, &design, SCREEN, 48.4, &bands());
            let shown = Shown::sample(&canvas, scene, &design, SCREEN);
            // The notch is open in this picture, so the cards leave room for all of it.
            let mut taken = vec![Rect { h: 292.0, ..widgets::notch_area(SCREEN, 1.0) }];
            for kind in some_for(theme) {
                let size = kind.size();
                let (x, y) = widgets::free_spot(size, &taken, SCREEN);
                taken.push(Rect::new(x, y, size.0, size.1));
                at(&canvas, x - widgets::MARGIN, y - widgets::MARGIN, &|| {
                    let card = Card {
                        skin: if theme == ThemeId::CloudDark { Skin::Glass } else { Skin::Card },
                        effect: if theme == ThemeId::Noir { Effect::Clear } else { Effect::Auto },
                        full: true,
                        shown: shown.as_ref(),
                        at: (x, y),
                        screen: SCREEN,
                    };
                    sample.widget(&canvas, &res, &design, kind, &card);
                });
            }
            let scene = Scene {
                mode: if theme == ThemeId::CloudLight { Mode::Closed } else { Mode::Open },
                playing: Some(sample.playing.clone()),
                words: sample.words.clone(),
                settings: Settings { lyrics_style: "flow".into(), ..Default::default() },
                ..Default::default()
            };
            at(&canvas, (SCREEN.0 - notch::SIZE.0) / 2.0, 0.0, &|| {
                sample.notch(&canvas, &res, &design, &scene);
            });
            let top = SCREEN.1 - 48.0;
            let panel = |left: i32, right: i32| RECT { left, top: 3, right, bottom: 45 };
            let panels = [panel(584, 911), panel(1292, 1532)];
            at(&canvas, 0.0, top - taskbar::ABOVE, &|| {
                let whole = Rect::new(0.0, taskbar::ABOVE - top, SCREEN.0, SCREEN.1);
                let behind = shown.as_ref().map(|shown| shown.behind(whole));
                taskbar::draw(&canvas, &design, &panels, 1.0, true, Effect::Auto, behind.as_ref());
            });
            sample_buttons(&canvas, &design, top);
            canvas.finish()
        })?;
    }

    // Every state of the notch, and every lyrics animation in the middle of a move.
    let design = Preferences::default().resolve(true);
    let (w, h) = (notch::SIZE.0, 304.0);
    let size = ((w * 3.0) as u32, (h * 5.0) as u32);
    png.write(&res, size, 1.0, &folder.join("notch.png"), |target| {
        let canvas = Canvas::begin(target, &res, &design)?;
        canvas.scene(Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32), 0.0, &design.theme.scene);
        let place = |index: usize, mode, playing: Option<&Playing>, words: &Words, style| {
            let settings = Settings { lyrics_style: style_name(style), ..Default::default() };
            let (playing, words) = (playing.cloned(), words.clone());
            let scene = Scene { mode, playing, words, settings, ..Default::default() };
            at(&canvas, (index % 3) as f32 * w, (index / 3) as f32 * h, &|| {
                sample.notch(&canvas, &res, &design, &scene);
            });
        };
        place(0, Mode::Lip, None, &Words::Off, Style::Flow);
        place(1, Mode::Closed, None, &Words::Off, Style::Flow);
        place(2, Mode::Closed, Some(&sample.playing), &sample.words, Style::Flow);
        place(3, Mode::Open, None, &Words::Off, Style::Flow);
        let states = [Words::Off, Words::Searching, Words::Missing, Words::Offline, sample.words.clone()];
        for (index, words) in states.iter().enumerate() {
            let playing = song(if index == 4 { 34.0 } else { 16.0 }, index == 4);
            place(4 + index, Mode::Open, Some(&playing), words, Style::Glow);
        }
        for (index, style) in Style::ALL.into_iter().enumerate() {
            place(9 + index, Mode::Open, Some(&song(15.55, true)), &sample.words, style);
        }
        canvas.finish()
    })?;

    write_pages(folder, &png, &res, &sample)?;
    write_effects(folder, &png, &res, &sample)?;

    // Every widget, with and without content, and a few of them in every look.
    let sheets: [(&str, &[Skin], bool); 3] = [
        ("widgets", &[Skin::Card], true),
        ("widgets-empty", &[Skin::Card], false),
        ("looks", &Skin::ALL, true),
    ];
    let scenes = [
        Wallpaper::Petals,
        Wallpaper::Waves,
        Wallpaper::Aurora,
        Wallpaper::Rain,
        Wallpaper::Snow,
        Wallpaper::Code,
    ];
    let some =
        [Widget::Today, Widget::Weather, Widget::Clock, Widget::Countdown, Widget::System, Widget::Network];
    for (name, skins, full) in sheets {
        let all = skins.len() == 1;
        let (width, height) = if all { (2820.0, 1440.0) } else { (372.0 * 6.0, 892.0) };
        let file = folder.join(format!("{name}.png"));
        png.write(&res, (width as u32, height as u32), 1.0, &file, |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            let w = width / skins.len() as f32;
            for (index, skin) in skins.iter().enumerate() {
                let theme = ThemeId::ALL[index % 4];
                let design = Preferences { theme, ..Default::default() }.resolve(true);
                let left = w * index as f32;
                let shown = Shown::sample(&canvas, scenes[index], &design, (w, height));
                at(&canvas, left, 0.0, &|| {
                    let painter = Painter::default();
                    painter.draw(scenes[index], &canvas, &res, &design, (w, height), 48.4, &bands());
                });
                let mut taken = Vec::new();
                for kind in if all { &Widget::ALL[..] } else { &some[..] } {
                    let size = kind.size();
                    let (x, y) = widgets::free_spot(size, &taken, (w + 4.0, height + 60.0));
                    taken.push(Rect::new(x, y, size.0, size.1));
                    at(&canvas, left + x - widgets::MARGIN, y - widgets::MARGIN, &|| {
                        let card = Card {
                            skin: *skin,
                            effect: Effect::Auto,
                            full,
                            shown: shown.as_ref(),
                            at: (x, y),
                            screen: (w, height),
                        };
                        sample.widget(&canvas, &res, &design, *kind, &card);
                    });
                }
            }
            canvas.finish()
        })?;
    }

    // The pages of the gallery, two in a light and two in a dark theme.
    let pages = [Page::Setups, Page::Wallpapers, Page::Widgets, Page::Look, Page::Notch];
    for (index, page) in pages.into_iter().enumerate() {
        let theme = ThemeId::ALL[index % 2];
        let design = Preferences { theme, ..Default::default() }.resolve(true);
        let looks: Vec<_> = Skin::ALL.iter().map(|skin| Rc::new(skin.design(&design))).collect();
        let mut settings = Settings { theme, wallpaper: "aurora".into(), ..Default::default() };
        if page == Page::Setups {
            Setup::Night.apply(&mut settings);
        }
        let view = sample.view(true);
        let mut studio = Studio::default();
        (studio.page, studio.focus) = (page, Some(6));
        let size = (studio::SIZE.0 as u32, studio::SIZE.1 as u32);
        png.write(&res, size, 1.5, &folder.join(format!("gallery-{index}.png")), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            let stage = Stage {
                canvas: &canvas,
                res: &res,
                design: &design,
                looks: &looks,
                settings: &settings,
                view: &view,
            };
            studio.draw(&stage, &mut Touch::default());
            canvas.finish()
        })?;
    }

    // Every moving wallpaper, at one moment.
    let (w, h) = (640.0, 400.0);
    let dark = Preferences { theme: ThemeId::CloudDark, ..Default::default() }.resolve(true);
    png.write(&res, (w as u32 * 3, h as u32 * 4), 1.0, &folder.join("wallpapers.png"), |target| {
        let canvas = Canvas::begin(target, &res, &design)?;
        let painter = Painter::default();
        let scenes =
            Wallpaper::ALL.into_iter().map(|scene| (scene, &design)).chain([(Wallpaper::Clouds, &dark)]);
        for (index, (scene, design)) in scenes.enumerate() {
            at(&canvas, (index % 3) as f32 * w, (index / 3) as f32 * h, &|| {
                painter.draw(scene, &canvas, &res, design, (w, h), 48.4, &bands());
            });
        }
        canvas.finish()
    })?;

    // The icons: on a tile for the program, plain for the small one near the clock.
    for side in [16u32, 20, 24, 32, 40, 48, 64, 128, 256] {
        let s = side as f32;
        png.write(&res, (side, side), 1.0, &folder.join(format!("app-{side}.png")), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            canvas.scene(Rect::new(0.0, 0.0, s, s), s * 0.23, &design.theme.scene);
            let w = s * 0.82;
            canvas.mascot((s - w) / 2.0, s * 0.14, w, Expression::Calm, 0.0, &design.theme.mascot);
            canvas.finish()
        })?;
        png.write(&res, (side, side), 1.0, &folder.join(format!("tray-{side}.png")), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            canvas.mascot(0.0, s * 0.08, s, Expression::Calm, 0.0, &design.theme.mascot);
            canvas.finish()
        })?;
    }
    Ok(())
}
