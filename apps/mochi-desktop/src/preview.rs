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
use mochi_music::{Lyrics, Style, Sync, Track};
use mochi_paint::{Align, Canvas, PngWriter, Rect, Resources};
use windows::core::Result;

use crate::apps::Pixels;
use crate::backdrop::{Behind, Shown};
use crate::colors::Gradient;
use crate::dock::{self, Dock};
use crate::effects::Effect;
use crate::facts::{Battery, Focus, Load, Now};
use crate::layout::Outside;
use crate::media::{Bell, Playing, Words};
use crate::menu::Music;
use crate::mixer::{App, Volume};
use crate::notch::{self, Form, Mode, Notch, Notice, Paint, Tab};
use crate::pc::{CityTime, Drive, PAST, Pc};
use crate::pocket::Pocket;
use crate::scenes::{Painter, Scene as Wallpaper};
use crate::settings::{Own, Settings, Task, TaskbarMode};
use crate::setups::Setup;
use crate::skins::Skin;
use crate::sound::{BANDS, Bands};
use crate::studio::music::Part;
use crate::studio::{self, Page, Stage, Studio};
use crate::taskbar;
use crate::touch::Touch;
use crate::verse::players::Keep as Player;
use crate::verse::words::Words as Lines;
use crate::verse::{self, Form as PlayerForm, Look, Mix, Preset, Visual, desk};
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
            playing: song(16.3, true),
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
                    let bar = Rect::new(0.0, taskbar::ABOVE, w, 48.0);
                    let behind: Behind = shown.behind(Rect::new(0.0, taskbar::ABOVE - top, w, h));
                    taskbar::draw(&canvas, &design, bar, true, effect, Some(&behind));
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

/// One picture on a sheet of MusicVerse.
struct Cell {
    mix: Mix,
    lyrics: Arc<Lyrics>,
    now: f64,
    scene: Wallpaper,
    art: bool,
    /// The pointer lies on the player.
    over: bool,
}

/// How a cell is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Show {
    Player,
    Small,
    Full,
}

/// Lyrics that are hard to set, for looking at.
fn hard_lyrics() -> [(&'static str, Arc<Lyrics>); 6] {
    let read = |text: &str| Arc::new(Lyrics::parse(text, 30.0));
    let around = |line: &str| read(&format!("[00:00.00]Before\n[00:08.00]{line}\n[00:16.00]After it"));
    [
        (
            "long",
            around(
                "And every single one of the seventeen lanterns that we hung above the harbour is still burning tonight, though nobody remembers who was asked to light them or why",
            ),
        ),
        ("short", around("Oh")),
        (
            "unicode",
            around(
                "\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947} \u{926}\u{941}\u{928}\u{93f}\u{92f}\u{93e} \u{645}\u{631}\u{62d}\u{628}\u{627} \u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\u{4e16}\u{754c} \u{1f319}",
            ),
        ),
        ("two voices", around("Quédate un rato, el día es nuevo\n[00:08.00]Stay a while, the day is new")),
        ("one word", around("Unbelievably-long-hyphenated-interconnectedness")),
        (
            "untimed",
            read(
                "Morning light on quiet screens\nLittle clouds in blue and cream\nStay a while, the day is new\nI saved a patch of sky for you\nSoft and slow we drift along",
            ),
        ),
    ]
}

fn draw_cell(canvas: &Canvas, res: &Resources, design: &Design, cell: &Cell, (w, h): (f32, f32), how: Show) {
    let mut playing = verse::sample_song(cell.now);
    playing.art = cell.art.then(cover);
    playing.page = 1;
    let bands = bands();
    let show = verse::Show {
        res,
        design,
        mix: &cell.mix,
        playing: Some(&playing),
        lyrics: Some(&cell.lyrics),
        now: cell.now,
        page: 1,
        keys: "Ctrl + Alt + Page Down",
        time: 7.3,
        volume: Some(Volume { level: 0.62, muted: false }),
        bands: &bands,
        listens: true,
        still: false,
        quality: verse::Quality::Balanced,
        elapsed: 16.0,
    };
    let (mut keep, mut lines) = (Player::default(), Lines::default());
    let screen = Rect::new(0.0, 0.0, w, h);
    if how == Show::Full {
        show.full(canvas, screen, &mut keep, &mut lines, &mut Touch::default());
        return;
    }
    let shown = Shown::sample(canvas, cell.scene, design, (w, h));
    let behind = shown.as_ref().map(|shown| shown.behind(screen));
    Painter::default().draw(cell.scene, canvas, res, design, (w, h), 48.4, &bands);
    if how == Show::Small {
        show.small(canvas, behind.as_ref(), screen, &[], &mut keep, &mut lines);
        return;
    }
    let (pw, ph) = cell.mix.player.size();
    let area = Rect::new((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
    let mut touch = Touch { pointer: cell.over.then_some((w / 2.0, h / 2.0)), ..Default::default() };
    for _ in 0..90 {
        if !keep.opens(cell.mix.player, cell.over) {
            break;
        }
        let hidden = Rect { x: area.x - 4000.0, ..area };
        show.player(canvas, None, hidden, false, &mut keep, &mut touch);
    }
    show.player(canvas, behind.as_ref(), area, false, &mut keep, &mut touch);
}

/// The players, looks, visuals and themes of MusicVerse.
fn write_music(folder: &Path, png: &PngWriter, res: &Resources) -> Result<()> {
    let design = |theme| Preferences { theme, ..Default::default() }.resolve(true);
    let (dark, light) = (design(ThemeId::CloudDark), design(ThemeId::CloudLight));
    let sample = Arc::new(verse::sample());
    let sheet = |name: &str, design: &Design, (w, h): (f32, f32), columns: usize, all: &[Cell], how: Show| {
        let rows = all.len().div_ceil(columns);
        let size = ((w * columns as f32) as u32, (h * rows as f32) as u32);
        png.write(res, size, 1.0, &folder.join(name), |target| {
            let canvas = Canvas::begin(target, res, design)?;
            for (index, cell) in all.iter().enumerate() {
                let at = ((index % columns) as f32 * w, (index / columns) as f32 * h);
                canvas.posed(0.0, 0.0, 1.0, at, || {
                    canvas.clipped(Rect::new(0.0, 0.0, w, h), || {
                        draw_cell(&canvas, res, design, cell, (w, h), how);
                    });
                });
            }
            canvas.finish()
        })
    };
    let scenes = [Wallpaper::Aurora, Wallpaper::Waves, Wallpaper::Petals];
    let cell = |mix: Mix, index: usize| Cell {
        mix,
        lyrics: sample.clone(),
        // In a line without word times.
        now: 5.0,
        scene: scenes[index % 3],
        art: true,
        over: false,
    };
    let base = Mix::default();
    let mut players: Vec<Cell> = PlayerForm::SHOWN
        .iter()
        .enumerate()
        .map(|(i, form)| cell(Mix { player: *form, ..base }, i))
        .collect();
    for form in [PlayerForm::Capsule, PlayerForm::Album, PlayerForm::Line] {
        players.push(Cell { over: true, ..cell(Mix { player: form, ..base }, players.len()) });
    }
    for form in [PlayerForm::Card, PlayerForm::Album] {
        players.push(Cell { art: false, ..cell(Mix { player: form, ..base }, players.len()) });
    }
    sheet("music-players.png", &dark, (820.0, 510.0), 3, &players, Show::Player)?;
    sheet("music-players-light.png", &light, (820.0, 510.0), 3, &players, Show::Player)?;

    let alone = Mix { show_player: false, ..base };
    let looks = |now: f64, lyrics: &Arc<Lyrics>, scene: Option<Wallpaper>, art: bool| -> Vec<Cell> {
        let looks = Look::ALL.iter().enumerate();
        let made = looks.map(|(i, look)| Cell {
            now,
            lyrics: lyrics.clone(),
            scene: scene.unwrap_or(scenes[i % 3]),
            art,
            ..cell(Mix { look: *look, ..alone }, i)
        });
        made.collect()
    };
    let size = (1000.0, 460.0);
    sheet("music-lyrics.png", &dark, size, 3, &looks(5.0, &sample, None, true), Show::Small)?;
    // In the middle of a line with word times.
    sheet("music-words.png", &dark, size, 3, &looks(9.95, &sample, None, true), Show::Small)?;
    let bright = looks(5.0, &sample, Some(Wallpaper::Petals), false);
    sheet("music-lyrics-light.png", &light, size, 3, &bright, Show::Small)?;
    for (name, lyrics) in hard_lyrics() {
        let name = format!("music-hard-{}.png", name.replace(' ', "-"));
        sheet(&name, &dark, size, 3, &looks(9.0, &lyrics, None, true), Show::Small)?;
    }
    // How each line comes, from shortly before its time until it has arrived.
    let mut coming = Vec::new();
    for (index, look) in Look::ALL.iter().enumerate() {
        for now in [3.9, 4.0, 4.06, 4.3] {
            coming.push(Cell { now, ..cell(Mix { look: *look, ..alone }, index) });
        }
    }
    sheet("music-coming.png", &dark, size, 4, &coming, Show::Small)?;

    let visuals = Visual::ALL.iter().filter(|visual| **visual != Visual::None);
    let visuals: Vec<_> =
        visuals.enumerate().map(|(i, v)| cell(Mix { visual: *v, lyrics: false, ..alone }, i)).collect();
    sheet("music-sound.png", &dark, (1000.0, 300.0), 3, &visuals, Show::Small)?;
    let themes: Vec<_> = Preset::ALL.iter().enumerate().map(|(i, preset)| cell(preset.mix(), i)).collect();
    sheet("music-themes.png", &dark, (1536.0, 864.0), 3, &themes, Show::Small)?;
    let full = |count: usize| -> Vec<Cell> {
        Look::ALL
            .iter()
            .take(count)
            .enumerate()
            .map(|(i, look)| cell(Mix { look: *look, ..base }, i))
            .collect()
    };
    sheet("music-full.png", &dark, (1536.0, 960.0), 3, &full(12), Show::Full)?;
    // Other screens: upright, very wide, and small.
    sheet("music-full-upright.png", &dark, (1080.0, 1920.0), 4, &full(8), Show::Full)?;
    sheet("music-full-wide.png", &dark, (2560.0, 1080.0), 2, &full(8), Show::Full)?;
    sheet("music-full-small.png", &dark, (800.0, 600.0), 4, &full(12), Show::Full)
}

/// A plain icon: a round tile with a soft change of colour.
fn icon(from: [f32; 3], to: [f32; 3]) -> Pixels {
    let side = 60u32;
    let data = (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 / 59.0 - 0.5, (i / side) as f32 / 59.0 - 0.5);
            let out = ((x.abs() - 0.28).max(0.0)).hypot((y.abs() - 0.28).max(0.0)) - 0.21;
            let solid = (0.5 - out * 60.0).clamp(0.0, 1.0);
            let ring = ((x.hypot(y) - 0.2).abs() < 0.05) as u8 as f32;
            let part = |c: usize| {
                let color = from[c] + (to[c] - from[c]) * (y + 0.5);
                ((color + (255.0 - color) * ring * 0.8) * solid) as u8
            };
            [part(2), part(1), part(0), (solid * 255.0) as u8]
        })
        .collect();
    Pixels { width: side, height: side, data }
}

/// The dock on the lower part of a screen, above the taskbar, in each theme.
fn write_dock(folder: &Path, png: &PngWriter, res: &Resources) -> Result<()> {
    let (w, h) = (760.0, 230.0);
    let first = Preferences::default().resolve(true);
    png.write(res, (w as u32 * 2, h as u32 * 2), 1.5, &folder.join("dock.png"), |target| {
        let canvas = Canvas::begin(target, res, &first)?;
        for (index, theme) in ThemeId::ALL.into_iter().enumerate() {
            let design = Preferences { theme, ..Default::default() }.resolve(true);
            let corner = ((index % 2) as f32 * w, (index / 2) as f32 * h);
            let scene = [Wallpaper::Waves, Wallpaper::Aurora, Wallpaper::Petals, Wallpaper::Rain][index];
            let shown = Shown::sample(&canvas, scene, &design, (w, h));
            let at = |x: f32, y: f32, draw: &dyn Fn()| {
                canvas.posed(0.0, 0.0, 1.0, (corner.0 + x, corner.1 + y), draw);
            };
            at(0.0, 0.0, &|| {
                canvas.clipped(Rect::new(0.0, 0.0, w, h), || {
                    Painter::default().draw(scene, &canvas, res, &design, (w, h), 48.4, &bands());
                });
                canvas.fill(Rect::new(0.0, h - 48.0, w, 48.0), 0.0, Color::rgb(30, 32, 40).fade(0.8));
            });
            let icons = vec![
                ("Browser", icon([96.0, 170.0, 240.0], [60.0, 110.0, 220.0])),
                ("Notes", icon([250.0, 206.0, 110.0], [240.0, 150.0, 80.0])),
                ("Drawing", icon([244.0, 150.0, 180.0], [214.0, 90.0, 150.0])),
                ("Mail", icon([120.0, 210.0, 180.0], [50.0, 150.0, 140.0])),
                ("Photos", icon([180.0, 150.0, 240.0], [120.0, 90.0, 210.0])),
            ];
            let free = Rect::new(0.0, 0.0, w, h - 48.0);
            let Some(spot) = dock::arrange(free, None, &dock::Options::default(), icons.len() + 1, 1.0)
            else {
                continue;
            };
            let window = spot.window(1.0);
            let dock = std::cell::RefCell::new(Dock::sample(spot, icons, Bell::new(Default::default(), 0)));
            let on = (spot.panel.x - window.x + 80.0, spot.panel.y - window.y + 30.0);
            let behind = shown.as_ref().map(|s| s.behind(Rect::new(-window.x, -window.y, w, h)));
            at(window.x, window.y, &|| {
                let mut touch = Touch { pointer: Some(on), ..Default::default() };
                let effect = Effect::Acrylic;
                dock.borrow_mut().draw(&canvas, &design, effect, behind.as_ref(), 1.0, &mut touch);
            });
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
            let bar = Rect::new(0.0, taskbar::ABOVE, SCREEN.0, 48.0);
            at(&canvas, 0.0, top - taskbar::ABOVE, &|| {
                let whole = Rect::new(0.0, taskbar::ABOVE - top, SCREEN.0, SCREEN.1);
                let behind = shown.as_ref().map(|shown| shown.behind(whole));
                taskbar::draw(&canvas, &design, bar, true, Effect::Auto, behind.as_ref());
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
    write_dock(folder, &png, &res)?;
    write_music(folder, &png, &res)?;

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

    // The pages of the gallery, in a light and in a dark theme.
    let first = [Page::Setups, Page::Wallpapers, Page::Widgets, Page::Look, Page::Taskbar, Page::Notch];
    let parts = Part::ALL.map(|(part, _)| part).into_iter().chain([Part::Timing]).collect::<Vec<_>>();
    let pages: Vec<_> = first.into_iter().chain(parts.iter().map(|_| Page::Music)).collect();
    for (index, page) in pages.into_iter().enumerate() {
        let theme = ThemeId::ALL[index % 2];
        let design = Preferences { theme, ..Default::default() }.resolve(true);
        let looks: Vec<_> = Skin::ALL.iter().map(|skin| Rc::new(skin.design(&design))).collect();
        let mut settings = Settings { theme, wallpaper: "aurora".into(), ..Default::default() };
        if page == Page::Setups {
            Setup::Night.apply(&mut settings);
        }
        if page == Page::Taskbar {
            settings.taskbar = TaskbarMode::WithDock;
        }
        let outside = Outside {
            switches: [Some(true), Some(true), Some(false), Some(true), Some(false)],
            windows_11: true,
            ..Default::default()
        };
        let view = sample.view(true);
        let mut studio = Studio::default();
        if let Some(part) = index.checked_sub(first.len()).map(|index| parts[index]) {
            studio.verse.part = part;
            settings.verse.use_mix(Preset::ALL[index].mix());
        }
        let mine = vec![("My evening".to_owned(), Preset::CosmicDrift.mix())];
        let music = Music { song: Some((Some(Sync::Lines), 100)), mine, away: false };
        let track = song(16.3, false).track;
        let mut work = desk::Desk::open("none.lrc".into(), track, SONG, 0.0);
        work.sheet.set_time(4, None);
        work.sheet.choose(3);
        // The timing page twice: with the correction, and with the editor.
        let editing = index == first.len() + Part::ALL.len();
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
                outside: &outside,
                view: &view,
                music: &music,
                desk: editing.then_some(&work),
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

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    use super::*;

    /// Songs that are not as tidy as the sample.
    fn odd_songs() -> Vec<Arc<Lyrics>> {
        let long = "word ".repeat(70);
        let endless = "la".repeat(140);
        let texts = [
            "[00:01.00]a".to_owned(),
            format!("[00:00.00]{long}\n[00:09.00]{endless}\n[00:09.10]x"),
            "[00:02.00]\u{0645}\u{0631}\u{062d}\u{0628}\u{0627} \u{0628}\u{0643}\n\
             [00:04.00]\u{0928}\u{092e}\u{0938}\u{094d}\u{0924}\u{0947} \u{0926}\u{0941}\u{0928}\n\
             [00:06.00]\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\u{4e16}\u{754c}\n[00:08.00]\u{1f3b5} \u{1f469}\u{200d}\u{1f680} hey"
                .to_owned(),
            "[00:03.00]same\n[00:03.00]time\n[00:03.01]again\n[59:00.00]much later".to_owned(),
            "[offset:nan]\n[00:03.00]<00:03.00>one <00:02.00>back <00:03.00>\n[00:05.00]...".to_owned(),
        ];
        let mut songs: Vec<_> = texts.iter().map(|text| Lyrics::parse(text, 12.0)).collect();
        songs.push(verse::sample());
        songs.push(Lyrics::parse("no times\nat all", 12.0));
        songs.push(Lyrics::default());
        songs.into_iter().map(Arc::new).collect()
    }

    /// Draws into a picture that nobody keeps.
    fn on_canvas(name: &str, draw: impl FnOnce(&Resources, &Canvas, &Design)) {
        // SAFETY: a test thread of its own; nothing else on it uses COM.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let res = Resources::new().expect("graphics");
        let design = Preferences::default().resolve(true);
        let file = std::env::temp_dir().join(format!("mochi-{name}-{}.png", std::process::id()));
        let png = PngWriter::new().expect("graphics");
        png.write(&res, (900, 700), 1.0, &file, |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            draw(&res, &canvas, &design);
            canvas.finish()
        })
        .expect("draws");
        let _ = std::fs::remove_file(file);
    }

    /// While it opens there is less than no room for the lyrics.
    #[test]
    fn the_notch_opens_and_closes_with_any_song() {
        on_canvas("notch", |res, canvas, design| {
            let sample = Sample::new();
            // Pictures come in different numbers per second, and some come late.
            let paces = [[8.0; 2], [16.0; 2], [33.0; 2], [70.0; 2], [16.0, 400.0]];
            let styles = Style::ALL.iter().flat_map(|style| [(*style, true), (*style, false)]);
            let cases = odd_songs()
                .into_iter()
                .flat_map(|song| styles.clone().map(move |style| (song.clone(), style)));
            for (number, (lyrics, (style, tall))) in cases.enumerate() {
                let settings =
                    Settings { lyrics_style: style_name(style), notch_tall: tall, ..Default::default() };
                let mut playing = sample.playing.clone();
                playing.track.duration = 0.0;
                let words = Words::Found(lyrics);
                // Every pace for the scrolling list, and one of them for each of the rest.
                let list = style == Style::Flow && tall;
                for (_, pace) in paces.iter().enumerate().filter(|(i, _)| list || *i == number % paces.len())
                {
                    let mut notch = Notch::settled(Mode::Closed, Tab::Home);
                    for frame in 0..60 {
                        // Closed at first, then it opens, and closes again half-way.
                        let open = (2..14).contains(&frame) || frame > 20;
                        notch.mode = if open { Mode::Open } else { Mode::Closed };
                        let elapsed = pace[frame % 2];
                        let view = notch::View {
                            settings: &settings,
                            now: &sample.now,
                            battery: None,
                            focus: &sample.focus,
                            song: Some("Song"),
                            playing: Some(&playing),
                            words: &words,
                            loudness: 0.7,
                            elapsed,
                            notice: None,
                            volume: None,
                            apps: &[],
                            pocket: &Pocket::default(),
                            load: Load { cpu: 0.2, memory: 0.5, disk: 0.8 },
                            pc: &sample.pc,
                            weather: &Report::Off,
                        };
                        notch.draw(canvas, res, design, &view, &mut Touch::default());
                    }
                }
            }
        });
    }

    #[test]
    fn every_look_and_player_can_draw_any_song() {
        on_canvas("verse", |res, canvas, design| {
            let bands = bands();
            for (number, lyrics) in odd_songs().iter().enumerate() {
                let mut playing = verse::sample_song(0.0);
                if number % 2 == 0 {
                    playing.track.duration = 0.0;
                }
                (playing.track.title, playing.track.artist) = if number % 3 == 0 {
                    (String::new(), String::new())
                } else {
                    ("T".repeat(300), "A".into())
                };
                for (index, look) in Look::ALL.iter().enumerate() {
                    let player = PlayerForm::ALL[index % PlayerForm::ALL.len()];
                    let visual = Visual::ALL[index % Visual::ALL.len()];
                    let room = verse::Room::ALL[index % verse::Room::ALL.len()];
                    let motion = verse::Motion::ALL[(index + number) % 3];
                    let mix = Mix { look: *look, player, visual, room, motion, ..Mix::default() };
                    let (mut keep, mut lines) = (Player::default(), Lines::default());
                    for step in 0..14 {
                        let now =
                            [-1.0, 0.0, 1.0, 2.0, 3.0, 3.005, 4.1, 6.5, 8.9, 9.05, 9.5, 11.9, 14.0, 4e3]
                                [step];
                        let show = verse::Show {
                            res,
                            design,
                            mix: &mix,
                            playing: Some(&playing),
                            lyrics: Some(lyrics),
                            now,
                            page: step * 9,
                            keys: "",
                            time: now as f32,
                            volume: None,
                            bands: &bands,
                            listens: step % 2 == 0,
                            still: step == 7,
                            quality: verse::Quality::ALL[step % 4],
                            elapsed: 16.0,
                        };
                        let (w, h) = look.size();
                        let area = Rect::new(0.0, 0.0, w, h);
                        show.words(canvas, None, area, &mut keep, &mut lines);
                        let (w, h) = player.size();
                        let touch = &mut Touch::default();
                        show.player(canvas, None, Rect::new(0.0, 0.0, w, h), step == 3, &mut keep, touch);
                        if step % 5 == 0 {
                            let small = Rect::new(0.0, 0.0, [1536.0, 640.0, 200.0][step / 5], 360.0);
                            show.full(canvas, small, &mut keep, &mut lines, touch);
                        }
                    }
                }
            }
        });
    }
}
