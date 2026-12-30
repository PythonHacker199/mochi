//! Draws the notch, the widgets and the taskbar panels with sample content into
//! PNG files.

use std::path::Path;
use std::sync::Arc;

use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::tokens::Text;
use mochi_design::{Color, Preferences, ThemeId};
use mochi_music::{Lyrics, Style, Sync, Track};
use mochi_paint::{Align, Canvas, PngWriter, Rect, Resources, to_png};
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;
use windows::core::Result;

use crate::apps::Pixels;
use crate::backdrop::{Behind, Shown};
use crate::colors::Gradient;
use crate::dock::{self, Dock, Quick};
use crate::effects::Effect;
use crate::facts::{Battery, Focus, Load, Now};
use crate::gadgets::Gadget;
use crate::history::{History, Thing};
use crate::layout::{Outside, Screen};
use crate::media::{Bell, Playing, Words};
use crate::menu::Music;
use crate::mixer::{App, Volume};
use crate::notch::{self, Form, Layout, Mode, Notch, Notice, Paint, Tab};
use crate::pc::{CityTime, Drive, PAST, Pc};
use crate::pocket::{Pocket, Shot};
use crate::scenes::{Painter, Scene as Wallpaper};
use crate::settings::{Own, Settings, Task, TaskbarMode};
use crate::setups::{SceneFile, Setup};
use crate::signs::Signs;
use crate::skins::Skin;
use crate::sound::{BANDS, Bands, Heard, PAST as PAST_ROWS, WAVE};
use crate::studio::designer::{Layer as DeskLayer, Subject};
use crate::studio::easel::{Source, Stroke};
use crate::studio::music::Part;
use crate::studio::options::Section;
use crate::studio::{self, Page, Stage, Studio};
use crate::taskbar::{self, BarLook};
use crate::touch::Action;
use crate::touch::Touch;
use crate::verse::piece::{Back, Format, Kind as PieceKind, Layer, Light, Piece, Scheme, Start, Stuff};
use crate::verse::players::Keep as Player;
use crate::verse::stage::{Play, Props, Why};
use crate::verse::words::Words as Lines;
use crate::verse::words::chance;
use crate::verse::{self, Form as PlayerForm, Look, Mix, Preset, Visual, desk};
use crate::weather::{Day, Forecast, Report, Sky};
use crate::widgets::{self, Group, Keep, Panel, Widget};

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
#[derive(Clone)]
struct Scene {
    mode: Mode,
    tab: Tab,
    playing: Option<Playing>,
    words: Words,
    notice: Option<Notice>,
    settings: Settings,
    /// With files and texts.
    full: bool,
    /// Somebody listens and watches, and headphones are there.
    busy: bool,
    /// The person has typed something, or uses another part of a page.
    pages: fn(&mut notch::Pages),
    /// Where the pointer is.
    pointer: Option<(f32, f32)>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            tab: Tab::default(),
            playing: None,
            words: Words::default(),
            notice: None,
            settings: Settings::default(),
            full: false,
            busy: false,
            pages: |_| {},
            pointer: None,
        }
    }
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
    gadgets: Vec<Gadget>,
    signs: Signs,
    quick: Quick,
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
            held: line(0.07, 0.7),
            graphics: line(0.23, 0.8),
            read: line(0.61, 38_000_000.0),
            written: line(0.37, 9_000_000.0),
            heat: Some(47.0),
            every: 2.0,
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
            pocket: sample_pocket(),
            gadgets: vec![
                Gadget { name: "Cloud Buds".into(), percent: Some(86) },
                Gadget { name: "Travel mouse".into(), percent: Some(41) },
            ],
            signs: Signs { camera: Some("Chat".into()), microphone: Some("Chat".into()) },
            quick: Quick::sample(sample_icons(), Bell::new(Default::default(), 0)),
        }
    }

    fn notch(&self, canvas: &Canvas, res: &Resources, design: &Design, scene: &Scene) {
        let mut notch = Notch::settled(scene.mode, scene.tab);
        (scene.pages)(&mut notch.pages);
        self.step(&mut notch, (canvas, res, design), scene, 16.0);
    }

    fn step(
        &self,
        notch: &mut Notch,
        (canvas, res, design): (&Canvas, &Resources, &Design),
        scene: &Scene,
        elapsed: f32,
    ) {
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
            elapsed,
            notice: scene.notice.as_ref(),
            volume: Some(Volume { level: 0.62, muted: false }),
            apps: if scene.full { &self.apps } else { &[] },
            pocket: if scene.full { &self.pocket } else { &nothing },
            load: Load { cpu: 0.23, memory: 0.58, disk: 0.86 },
            pc: &self.pc,
            weather: if scene.busy { &self.weather } else { &Report::Off },
            extra: notch::Extra {
                gadgets: if scene.busy { &self.gadgets } else { &[] },
                signs: scene.busy.then_some(&self.signs),
                quick: Some(&self.quick),
                silent: Some(false),
                ..Default::default()
            },
        };
        let mut touch = Touch { pointer: scene.pointer, ..Default::default() };
        notch.draw(canvas, res, design, &view, &mut touch);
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

fn sample_pocket() -> Pocket {
    let mut pocket = Pocket::with_pins(&["https://github.com/PythonHacker199/mochi".into()]);
    pocket.files = ["Garden plan.pdf", "Holiday.jpg", "Voice note.m4a", "Budget.xlsx", "Old photos"]
        .map(|name| Path::new("C:\\").join(name))
        .into();
    let texts = [
        "The blue paint is in the garden house",
        "robin@example.com",
        "Two cups of flour, one of sugar",
        "https://example.com/lighthouse",
        "#A8D8F0",
        "Meet at the old lighthouse at six",
    ];
    texts.into_iter().for_each(|text| pocket.add_text(text.into()));
    let cover = cover();
    let shot = to_png(cover.width, cover.height, &cover.data).and_then(|png| Shot::new(&png));
    pocket.add_picture(shot.expect("a sample picture"));
    pocket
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
fn write_pages(folder: &Path, png: &Sheets, res: &Resources, sample: &Sample) -> Result<()> {
    use notch::{Field, Part};
    let design = Preferences::default().resolve(true);
    let own = Settings { notch_texts: true, own: sample.own.clone(), ..Default::default() };
    let playing = || (Some(sample.playing.clone()), sample.words.clone());
    let open = |tab: Tab| {
        let settings = own.clone();
        Scene { mode: Mode::Open, tab, settings, full: true, busy: true, ..Default::default() }
    };
    let song = |tab: Tab| {
        let (playing, words) = playing();
        Scene { playing, words, ..open(tab) }
    };
    let empty = |tab: Tab| Scene { mode: Mode::Open, tab, ..Default::default() };
    let mut scenes = vec![
        song(Tab::Home),
        open(Tab::Home),
        empty(Tab::Home),
        song(Tab::Music),
        open(Tab::Focus),
        Scene { pages: |pages| pages.part = Part::Watch, ..empty(Tab::Focus) },
        open(Tab::Copied),
        Scene {
            pages: |pages| (pages.typing, pages.query) = (Some(Field::Search), "light".into()),
            ..open(Tab::Copied)
        },
        open(Tab::Pc),
        open(Tab::Sound),
        open(Tab::Shelf),
        empty(Tab::Pc),
        empty(Tab::Copied),
        empty(Tab::Shelf),
        empty(Tab::Music),
        Scene {
            pages: |pages| (pages.typing, pages.draft) = (Some(Field::Task), "Buy more blue paint".into()),
            pointer: Some((420.0, 105.0)),
            ..open(Tab::Focus)
        },
    ];
    for (index, colors) in Gradient::ALL.into_iter().enumerate() {
        let settings = Settings {
            notch_form: Form::ALL[(index + 1) % 2],
            notch_paint: Paint::ALL[index % 4],
            notch_colors: colors,
            ..own.clone()
        };
        scenes.push(Scene { settings, ..song(if index % 3 == 0 { Tab::Music } else { Tab::Home }) });
    }
    let (w, h) = (notch::SIZE.0, 324.0);
    let sheet = |name: &str, scenes: &[Scene], (w, h): (f32, f32), columns: usize| {
        let rows = scenes.len().div_ceil(columns) as f32;
        let size = (w * columns as f32, h * rows);
        png.write(res, (size.0 as u32, size.1 as u32), 1.0, &folder.join(name), |target| {
            let canvas = Canvas::begin(target, res, &design)?;
            canvas.scene(Rect::new(0.0, 0.0, size.0, size.1), 0.0, &design.theme.scene);
            for (index, scene) in scenes.iter().enumerate() {
                let corner = ((index % columns) as f32 * w, (index / columns) as f32 * h);
                canvas.posed(0.0, 0.0, 1.0, corner, || {
                    canvas.clipped(Rect::new(0.0, 0.0, w, h), || sample.notch(&canvas, res, &design, scene));
                });
            }
            canvas.finish()
        })
    };
    sheet("notch-pages.png", &scenes, (w, h), 3)?;

    // What it says while it is closed.
    let volume = Volume { level: 0.62, muted: false };
    let buds = sample.gadgets[0].clone();
    let closed = |busy: bool, full: bool| Scene { busy, full, ..Default::default() };
    let mut scenes = vec![closed(false, false), closed(false, true), closed(true, false)];
    for busy in [false, true] {
        let (playing, words) = playing();
        scenes.push(Scene { playing, words, ..closed(busy, false) });
    }
    for notice in [
        Notice::Volume(volume),
        Notice::Plugged(82),
        Notice::Low(10),
        Notice::Copied,
        Notice::Arrived(buds),
        Notice::Captured,
        Notice::Sorry("The picture was not saved"),
    ] {
        scenes.push(Scene { notice: Some(notice), ..Default::default() });
    }
    sheet("notch-closed.png", &scenes, (w, 64.0), 2)
}

/// The four materials, over a light and a dark wallpaper.
fn write_effects(folder: &Path, png: &Sheets, res: &Resources, sample: &Sample) -> Result<()> {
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
                at(0.0, top, &|| {
                    let bar = Rect::new(0.0, 0.0, w, 48.0);
                    let behind: Behind = shown.behind(Rect::new(0.0, -top, w, h));
                    let look = Settings { bar_effect: effect, ..Default::default() }.bar_look();
                    let style = taskbar::Style { look, ..Default::default() };
                    taskbar::draw(&canvas, &design, bar, true, style, Some(&behind));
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
        piece: None,
        heard: None,
        safe: None,
        why: Why::Missing,
        wall: None,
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
fn write_music(folder: &Path, png: &Sheets, res: &Resources) -> Result<()> {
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

/// Artworks for the sheets: a warm evening, a head in the light of one lamp, and a
/// picture that is wider than high.
fn artwork(which: usize) -> Arc<Pixels> {
    let (w, h) = if which == 2 { (640u32, 400u32) } else { (560, 560) };
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    let smooth = |a: f32, b: f32, v: f32| {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let grain = (chance(x as usize, y as usize) - 0.5) * 0.05;
            let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
                std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
            };
            let color = match which {
                1 => {
                    // A head, a neck and shoulders, lit from the right.
                    let body = |cx: f32, cy: f32, rx: f32, ry: f32| -> Option<f32> {
                        let (dx, dy) = ((u - cx) / rx, (v - cy) / ry);
                        let far = dx * dx + dy * dy;
                        (far < 1.0).then(|| {
                            let z = (1.0 - far).sqrt();
                            (dx * 0.78 - dy * 0.38 + z * 0.32).max(0.0)
                        })
                    };
                    let head = body(0.52, 0.38, 0.19, 0.25);
                    let neck = body(0.50, 0.66, 0.095, 0.22);
                    let trunk = body(0.48, 1.12, 0.46, 0.40);
                    let light = head.or(neck.map(|v| v * 0.7)).or(trunk.map(|v| v * 0.55));
                    let wall = 0.10 + 0.16 * smooth(0.2, 1.0, u) * (1.0 - v * 0.5);
                    let value = light.map_or(wall, |light| 0.03 + light.powf(0.9) * 0.95);
                    [value, value * 0.96, value * 0.92]
                }
                2 => {
                    let sea = smooth(0.0, 1.0, (v - 0.55) * 3.0);
                    let sky = mix([0.10, 0.35, 0.52], [0.98, 0.74, 0.40], smooth(0.0, 0.6, v));
                    let wave = ((v * 90.0).sin() * 0.5 + 0.5) * 0.08;
                    let water = mix([0.06, 0.42, 0.50], [0.02, 0.16, 0.26], v).map(|c| c + wave);
                    let sun = (u - 0.62).hypot((v - 0.46) * 0.62);
                    let sky = mix(sky, [1.0, 0.95, 0.80], 1.0 - smooth(0.055, 0.065, sun));
                    if v > 0.56 { mix(sky, water, sea.min(1.0)) } else { sky }
                }
                _ => {
                    let sky = mix([0.93, 0.36, 0.24], [0.99, 0.80, 0.52], smooth(0.0, 0.75, v));
                    let sun = (u - 0.64).hypot(v - 0.40);
                    let mut color = mix(sky, [1.0, 0.94, 0.78], 1.0 - smooth(0.155, 0.16, sun));
                    for (level, tone, speed) in [
                        (0.66, [0.60, 0.20, 0.30], 5.0),
                        (0.77, [0.30, 0.12, 0.27], 8.0),
                        (0.88, [0.11, 0.07, 0.17], 6.0),
                    ] {
                        let hill = level + 0.05 * (u * speed + level * 9.0).sin();
                        color = mix(color, tone, smooth(hill, hill + 0.004, v));
                    }
                    color
                }
            };
            let [r, g, b] = color.map(|c| ((c + grain).clamp(0.0, 1.0) * 255.0) as u8);
            data.extend([b, g, r, 255]);
        }
    }
    Arc::new(Pixels { width: w, height: h, data })
}

/// A measurement that nobody made, only for pictures: a few tones and a beat.
fn heard() -> Heard {
    let bands = |time: f32| -> Bands {
        std::array::from_fn(|i| {
            let place = i as f32 / BANDS as f32;
            let tone = |at: f32, wide: f32, speed: f32| {
                let near = (-((place - at) / wide).powi(2)).exp();
                near * (0.55 + 0.45 * (time * speed).sin().abs())
            };
            (tone(0.12, 0.08, 4.0)
                + 0.7 * tone(0.36, 0.05, 2.3)
                + 0.55 * tone(0.52, 0.07, 3.1)
                + 0.45 * tone(0.78, 0.10, 5.7)
                + 0.06)
                .min(1.0)
        })
    };
    let now = bands(9.6);
    Heard {
        wave: std::array::from_fn(|i| {
            let t = i as f32 / WAVE as f32;
            0.30 * (t * 41.0).sin() + 0.13 * (t * 103.0 + 1.0).sin() + 0.05 * (t * 311.0).sin()
        }),
        db: now.map(|v| -66.0 + v * 56.0),
        peaks: now.map(|v| -60.0 + v * 56.0),
        parts: [0.74, 0.46, 0.33],
        level: -14.2,
        beat: 0.7,
        past: (0..PAST_ROWS).map(|i| bands(i as f32 * 0.1)).collect(),
        minute: (0..200).map(|i| 0.52 + 0.24 * (i as f32 * 0.06).sin() + 0.10 * chance(i, 3)).collect(),
    }
}

/// How a composition is shown on a sheet.
#[derive(Clone)]
struct Staged {
    piece: Piece,
    art: Option<usize>,
    title: (&'static str, &'static str),
    lyrics: Option<Arc<Lyrics>>,
    now: f64,
    heard: bool,
    still: bool,
    why: Why,
}

/// Every composition, with everything that songs and screens can bring.
fn write_stages(folder: &Path, png: &Sheets, res: &Resources) -> Result<()> {
    let design = Preferences::default().resolve(true);
    let measured = heard();
    let sample = Arc::new(verse::sample());
    let covers = [artwork(0), artwork(1), artwork(2)];
    let trios = covers.each_ref().map(|cover| crate::colors::of_cover(cover));
    let sheet = |name: &str, (w, h): (f32, f32), columns: usize, scale: f32, all: &[Staged]| {
        let rows = all.len().div_ceil(columns);
        let size = (((w + 12.0) * columns as f32) as u32, ((h + 12.0) * rows as f32) as u32);
        png.write(res, size, scale, &folder.join(format!("stage-{name}.png")), |target| {
            let canvas = Canvas::begin(target, res, &design)?;
            canvas.clear(Color::rgb(120, 120, 124));
            for (index, one) in all.iter().enumerate() {
                let (x, y) = ((index % columns) as f32 * (w + 12.0), (index / columns) as f32 * (h + 12.0));
                let mut playing = verse::sample_song(one.now);
                (playing.track.title, playing.track.artist) = (one.title.0.into(), one.title.1.into());
                playing.art = one.art.map(|art| covers[art].clone());
                let area = Rect::new(x, y, w, h);
                // Only whole screens have a taskbar.
                let bar = if w.min(h) > 700.0 { 48.0 } else { 0.0 };
                if one.piece.is_clear() {
                    canvas.clipped(area, || {
                        canvas.placed(x, y, 1.0, || {
                            Painter::default().draw(
                                Wallpaper::Dusk,
                                &canvas,
                                res,
                                &design,
                                (w, h),
                                48.4,
                                &bands(),
                            );
                        });
                    });
                }
                let play = Play {
                    canvas: &canvas,
                    res,
                    design: &design,
                    piece: &one.piece,
                    area,
                    safe: Rect::new(0.0, 0.0, w, h - bar),
                    why: one.why,
                    wall: None,
                    playing: Some(&playing),
                    lyrics: one.lyrics.as_ref(),
                    now: one.now,
                    page: 0,
                    keys: "Ctrl + Alt + Page Down",
                    trio: one.art.and_then(|art| trios[art]),
                    heard: one.heard.then_some(&measured),
                    light: false,
                    still: one.still,
                    quality: verse::Quality::Balanced,
                    time: 0.0,
                };
                Props::default().draw(&play);
                // The taskbar stays where it is, in front of the background.
                let strip = Rect::new(x, y + h - bar, w, bar);
                canvas.fill(strip, 0.0, Color::rgb(28, 30, 38).fade(0.72));
            }
            canvas.finish()
        })
    };
    let names =
        [("Patch of Sky", "The Quiet Clouds"), ("Afterglow", "Mara Lind"), ("Low Tide", "Northern Post")];
    let one = |start: Start, index: usize| Staged {
        piece: start.piece(),
        art: Some(if start == Start::Noir { 1 } else { index % 3 }),
        title: names[index % 3],
        lyrics: Some(sample.clone()),
        now: 5.0,
        heard: true,
        still: false,
        why: Why::Missing,
    };
    let all: Vec<Start> = Start::ALL.iter().copied().filter(|start| *start != Start::Empty).collect();
    let every = |change: &dyn Fn(&mut Staged)| -> Vec<Staged> {
        let made = all.iter().enumerate().map(|(index, start)| {
            let mut one = one(*start, index);
            change(&mut one);
            one
        });
        made.collect()
    };
    // Screens as they are: 1920 x 1080 at 125 %, 1920 x 1200, 3440 x 1440, one that stands.
    let wide = (1536.0, 864.0);
    for (index, start) in all.iter().enumerate() {
        let name = format!("one-{}", format!("{start:?}").to_lowercase());
        sheet(&name, (1536.0, 960.0), 1, 1.0, &[one(*start, index)])?;
    }
    sheet("all", wide, 3, 0.47, &every(&|_| {}))?;
    // Another line, with times for its words, in the middle of it.
    sheet("words", wide, 3, 0.47, &every(&|one| one.now = 9.95))?;
    sheet("long", wide, 3, 0.47, &every(&|one| one.now = 13.5))?;
    sheet("without", wide, 3, 0.47, &every(&|one| (one.art, one.heard) = (None, false)))?;
    sheet("nolyrics", wide, 3, 0.47, &every(&|one| one.lyrics = None))?;
    let whys = [Why::Off, Why::Searching, Why::Missing, Why::Instrumental, Why::Offline];
    let mut quiet: Vec<Staged> = whys.iter().map(|why| one(Start::Verse, *why as usize)).collect();
    for (one, why) in quiet.iter_mut().zip(whys) {
        (one.lyrics, one.why, one.art) = (None, why, one.art.filter(|_| why != Why::Offline));
    }
    sheet("quiet", wide, 3, 0.47, &quiet)?;
    // Before the first line, and in a long break.
    let late =
        Arc::new(Lyrics::parse("[00:08.00]The first line comes late\n[00:10.00]And then another", 40.0));
    sheet("intro", wide, 3, 0.47, &every(&|one| (one.lyrics, one.now) = (Some(late.clone()), 5.0)))?;
    sheet("still", wide, 3, 0.47, &every(&|one| one.still = true))?;
    sheet("tall", (864.0, 1536.0), 6, 0.42, &every(&|one| one.now = 9.95))?;
    sheet("band", (1240.0, 340.0), 2, 0.75, &every(&|_| {}))?;
    sheet("ultra", (2293.0, 960.0), 2, 0.42, &every(&|_| {}))?;
    sheet("small", (480.0, 270.0), 4, 1.0, &every(&|_| {}))?;
    let mut backs = Vec::new();
    for back in Back::ALL {
        for (start, scheme) in
            [(Start::Verse, Scheme::Cover), (Start::Split, Scheme::Paper), (Start::Cascade, Scheme::Night)]
        {
            let mut one = one(start, backs.len());
            (one.piece.back, one.piece.scheme) = (Some(*back), scheme);
            backs.push(one);
        }
    }
    sheet("backs", wide, 3, 0.47, &backs)?;
    for (index, (name, lyrics)) in hard_lyrics().into_iter().enumerate() {
        let title = [
            (
                "A Very Long Title That Somebody Thought Was a Good Idea at the Time (Deluxe Edition)",
                "An Orchestra With Many Names and Guests",
            ),
            ("O", "X"),
            ("\u{4f60}\u{597d}\u{4e16}\u{754c}", "\u{6771}\u{4eac}"),
        ][index % 3];
        let name = format!("hard-{}", name.replace(' ', "-"));
        let lyrics = Some(lyrics);
        sheet(
            &name,
            wide,
            3,
            0.47,
            &every(&|one| (one.lyrics, one.title, one.now) = (lyrics.clone(), title, 9.0)),
        )?;
    }
    // On the whole screen, while the pointer is moved.
    png.write(res, (1536, 960), 1.0, &folder.join("stage-full.png"), |target| {
        let canvas = Canvas::begin(target, res, &design)?;
        let mut playing = verse::sample_song(5.0);
        playing.art = Some(covers[0].clone());
        let piece = Start::Universe.piece();
        let show = verse::Show {
            res,
            design: &design,
            mix: &Mix::default(),
            piece: Some(&piece),
            heard: None,
            safe: Some(Rect::new(0.0, 0.0, 1536.0, 912.0)),
            why: Why::Missing,
            wall: None,
            playing: Some(&playing),
            lyrics: Some(&sample),
            now: 5.0,
            page: 0,
            keys: "",
            time: 1.0,
            volume: Some(crate::mixer::Volume { level: 0.6, muted: false }),
            bands: &bands(),
            listens: false,
            still: false,
            quality: verse::Quality::Balanced,
            elapsed: 16.0,
        };
        let mut touch = Touch { pointer: Some((640.0, 880.0)), ..Touch::default() };
        let area = Rect::new(0.0, 0.0, 1536.0, 960.0);
        show.full(&piece, &canvas, None, area, &mut Player::default(), &mut touch);
        canvas.finish()
    })?;
    // Every scheme and every form of the layers that have several.
    let mut schemes = Vec::new();
    for scheme in Scheme::ALL {
        for start in [Start::Monument, Start::Editorial, Start::Geometry] {
            let mut one = one(start, schemes.len());
            one.piece.scheme = *scheme;
            schemes.push(one);
        }
    }
    sheet("schemes", wide, 3, 0.47, &schemes)?;
    let mut forms = Vec::new();
    for kind in PieceKind::ALL.iter().filter(|kind| kind.forms().len() > 1) {
        for form in 0..kind.forms().len() as u8 {
            let mut one = one(Start::Empty, forms.len());
            let mut layer = Layer::new(*kind, [80, 80, 840, 840]);
            (layer.form, layer.words) = (form, "Own words".into());
            one.piece = Piece { layers: vec![layer], ..one.piece };
            one.piece.scheme = if forms.len() % 2 == 0 { Scheme::Paper } else { Scheme::Night };
            forms.push(one);
        }
    }
    sheet("forms", (640.0, 400.0), 5, 0.8, &forms)?;
    let mut stuffs = Vec::new();
    for light in Light::ALL {
        for stuff in Stuff::ALL {
            let mut one = one(Start::Monument, 0);
            one.piece.layers.truncate(1);
            (one.piece.layers[0].stuff, one.piece.layers[0].light) = (*stuff, *light);
            stuffs.push(one);
        }
    }
    sheet("stuff", (640.0, 360.0), 5, 0.8, &stuffs)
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
fn write_dock(folder: &Path, png: &Sheets, res: &Resources) -> Result<()> {
    let (w, h) = (760.0, 270.0);
    let first = Preferences::default().resolve(true);
    let styles = dock::Shape::ALL;
    png.write(res, (w as u32 * 2, h as u32 * 3), 1.5, &folder.join("dock.png"), |target| {
        let canvas = Canvas::begin(target, res, &first)?;
        for (index, style) in styles.iter().enumerate() {
            let theme = ThemeId::ALL[index % ThemeId::ALL.len()];
            let options = dock::Options { style: *style, ..Default::default() };
            let design = Preferences { theme, ..Default::default() }.resolve(true);
            let corner = ((index % 2) as f32 * w, (index / 2) as f32 * h);
            let scene = [Wallpaper::Court, Wallpaper::Aurora, Wallpaper::Petals, Wallpaper::Rain][index % 4];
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
            let icons = sample_icons();
            let free = Rect::new(0.0, 0.0, w, h - 48.0);
            let Some(spot) = dock::arrange(free, None, &options, icons.len() + 1, 1.0) else {
                continue;
            };
            let window = spot.window(1.0);
            let dock = std::cell::RefCell::new(Dock::sample(spot, icons, Bell::new(Default::default(), 0)));
            let on = (spot.panel.x - window.x + 80.0, spot.panel.y - window.y + 30.0);
            let behind = shown.as_ref().map(|s| s.behind(Rect::new(-window.x, -window.y, w, h)));
            at(window.x, window.y, &|| {
                let mut touch = Touch { pointer: Some(on), ..Default::default() };
                let effect = Effect::Auto;
                let behind = behind.as_ref();
                dock.borrow_mut().draw(&canvas, &design, &options, effect, behind, 1.0, &mut touch);
            });
        }
        canvas.finish()
    })
}

/// Writes the sheets whose file has `only` in its name. All of them take a while.
struct Sheets {
    png: PngWriter,
    only: String,
}

impl Sheets {
    fn write(
        &self,
        res: &Resources,
        size: (u32, u32),
        scale: f32,
        file: &Path,
        draw: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        if name.contains(&self.only) { self.png.write(res, size, scale, file, draw) } else { Ok(()) }
    }
}

pub fn write(folder: &Path, only: &str) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let res = Resources::new()?;
    let png = Sheets { png: PngWriter::new()?, only: only.to_owned() };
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
            let bar = Rect::new(0.0, 0.0, SCREEN.0, 48.0);
            at(&canvas, 0.0, top, &|| {
                let whole = Rect::new(0.0, -top, SCREEN.0, SCREEN.1);
                let behind = shown.as_ref().map(|shown| shown.behind(whole));
                taskbar::draw(&canvas, &design, bar, true, taskbar::Style::default(), behind.as_ref());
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
            let tab = if playing.is_some() { Tab::Music } else { Tab::Home };
            let scene = Scene { mode, tab, playing, words, settings, ..Default::default() };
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
    write_stages(folder, &png, &res)?;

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
        Wallpaper::Court,
    ];
    let some =
        [Widget::Today, Widget::Weather, Widget::Clock, Widget::Countdown, Widget::System, Widget::Network];
    for (name, skins, full) in sheets {
        let all = skins.len() == 1;
        let (width, height) = if all { (2820.0, 1440.0) } else { (372.0 * Skin::ALL.len() as f32, 892.0) };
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

    // Every look of the panel behind the taskbar, for white and for black signs.
    let (w, h) = (720.0, 120.0);
    let size = (w as u32 * 2, h as u32 * BarLook::ALL.len() as u32);
    png.write(&res, size, 1.0, &folder.join("taskbar.png"), |target| {
        let canvas = Canvas::begin(target, &res, &design)?;
        for (index, look) in BarLook::ALL.iter().enumerate() {
            for (column, dark) in [(0.0, true), (1.0, false)] {
                let scene = if dark { Wallpaper::Aurora } else { Wallpaper::Court };
                let (x, y) = (w * column, h * index as f32);
                let shown = Shown::sample(&canvas, scene, &design, (w, h));
                at(&canvas, x, y, &|| {
                    canvas.clipped(Rect::new(0.0, 0.0, w, h), || {
                        Painter::default().draw(scene, &canvas, &res, &design, (w, h), 48.4, &bands());
                    });
                });
                at(&canvas, x, y + h - 48.0, &|| {
                    let behind = shown.as_ref().map(|s| s.behind(Rect::new(0.0, 48.0 - h, w, h)));
                    let style = taskbar::Style { look: *look, ..Default::default() };
                    let bar = Rect::new(0.0, 0.0, w, 48.0);
                    taskbar::draw(&canvas, &design, bar, dark, style, behind.as_ref());
                    let ink = if dark { Color::WHITE } else { Color::BLACK };
                    canvas.text(Rect { x: 20.0, ..bar }, look.label(), Text::Heading, ink, Align::Left);
                });
            }
        }
        canvas.finish()
    })?;

    // The closed notch in each layout, without and with a song.
    let (w, h) = (notch::SIZE.0, 76.0);
    let size = (w as u32 * 2, h as u32 * Layout::ALL.len() as u32);
    png.write(&res, size, 1.5, &folder.join("notch-layouts.png"), |target| {
        let canvas = Canvas::begin(target, &res, &design)?;
        canvas.clear(Color::rgb(196, 206, 224));
        for (index, layout) in Layout::ALL.iter().enumerate() {
            for (column, playing) in [(0.0, None), (1.0, Some(sample.playing.clone()))] {
                let settings = Settings { notch_layout: *layout, ..Default::default() };
                let scene = Scene { mode: Mode::Closed, playing, settings, ..Default::default() };
                at(&canvas, w * column, h * index as f32, &|| {
                    canvas.clipped(Rect::new(0.0, 0.0, w, h), || {
                        sample.notch(&canvas, &res, &design, &scene);
                    });
                });
            }
        }
        canvas.finish()
    })?;

    gallery(folder, &res, &png, &sample)?;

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

/// What a picture needs before it is drawn.
type Change = Box<dyn Fn(&mut Studio, &mut Settings)>;

/// Every page of the gallery, with a short name for its file.
fn pages() -> Vec<(String, Page, ThemeId, Change)> {
    let mut all: Vec<(String, Page, ThemeId, Change)> = Vec::new();
    let mut add = |name: &str, page, theme, change: Change| {
        all.push((name.to_owned(), page, theme, change));
    };
    let (light, dark) = (ThemeId::CloudLight, ThemeId::CloudDark);
    add("home", Page::Home, light, Box::new(|_, _| {}));
    add(
        "home-dark",
        Page::Home,
        dark,
        Box::new(|studio, _| studio.desk.open(Subject::Setup(Setup::Midnight))),
    );
    for (name, by) in
        [("home-2", 900.0), ("home-3", 1700.0), ("home-4", 2600.0), ("home-5", 3300.0), ("home-6", 9e5)]
    {
        add(name, Page::Home, light, Box::new(move |studio, _| studio.look_at(by)));
    }
    add(
        "scenes",
        Page::Scenes,
        light,
        Box::new(|studio, _| {
            studio.desk.open(Subject::Setup(Setup::Studio));
            studio.desk.layer = DeskLayer::Widget(Widget::Album);
        }),
    );
    add("scenes-add", Page::Scenes, dark, Box::new(|studio, _| studio.desk.adding = true));
    add("wallpapers", Page::Wallpapers, light, Box::new(|studio, _| studio.looked = Some(Wallpaper::Court)));
    add(
        "wallpapers-large",
        Page::Wallpapers,
        dark,
        Box::new(|studio, _| {
            (studio.looked, studio.large) = (Some(Wallpaper::Dusk), true);
        }),
    );
    for (index, group) in Group::ALL.into_iter().enumerate() {
        let theme = if index % 2 == 0 { light } else { dark };
        add(
            &format!("widgets-{index}"),
            Page::Widgets,
            theme,
            Box::new(move |studio, _| studio.group = group),
        );
    }
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let theme = if index % 2 == 0 { light } else { dark };
        add(
            &format!("settings-{index}"),
            Page::Settings,
            theme,
            Box::new(move |studio, settings| {
                studio.section = section;
                settings.taskbar = match section {
                    Section::Taskbar => TaskbarMode::Enhanced,
                    Section::Dock => TaskbarMode::WithDock,
                    _ => TaskbarMode::Native,
                };
            }),
        );
    }
    add("settings-search", Page::Settings, light, Box::new(|studio, _| studio.query = "colour".into()));
    let parts = Part::ALL.map(|(part, _)| part).into_iter().chain([Part::Timing]);
    for (index, part) in parts.enumerate() {
        let theme = if index % 2 == 0 { light } else { dark };
        add(
            &format!("music-{index}"),
            Page::Music,
            theme,
            Box::new(move |studio, settings| {
                studio.verse.part = part;
                settings.verse.use_mix(Preset::ALL[index].mix());
            }),
        );
    }
    // The library and the canvas, with compositions in use.
    add("stages", Page::Music, light, Box::new(|_, settings| settings.verse.use_piece(Start::Noir.piece())));
    add("stages-2", Page::Music, dark, Box::new(|studio, _| studio.look_at(1300.0)));
    add(
        "canvas",
        Page::Music,
        light,
        Box::new(|studio, _| {
            studio.act(Action::Paint(Stroke::Open(Source::Start(Start::Monument))));
            studio.act(Action::Paint(Stroke::Choose(Some(0))));
        }),
    );
    add(
        "canvas-words",
        Page::Music,
        dark,
        Box::new(|studio, settings| {
            settings.verse.use_piece(Start::Editorial.piece());
            studio.act(Action::Paint(Stroke::Open(Source::Used)));
            studio.act(Action::Paint(Stroke::Choose(Some(5))));
        }),
    );
    add(
        "canvas-add",
        Page::Music,
        light,
        Box::new(|studio, _| {
            studio.act(Action::Paint(Stroke::Open(Source::Start(Start::Poster))));
            studio.act(Action::Paint(Stroke::Adding));
        }),
    );
    add(
        "canvas-band",
        Page::Music,
        dark,
        Box::new(|studio, _| {
            studio.act(Action::Paint(Stroke::Open(Source::Start(Start::Data))));
            studio.act(Action::Paint(Stroke::Format(Format::Band)));
        }),
    );
    add(
        "music-staged",
        Page::Music,
        light,
        Box::new(|studio, settings| {
            studio.verse.part = Part::Lyrics;
            settings.verse.use_piece(Start::Universe.piece());
        }),
    );
    all
}

/// The pages of the gallery, in a light and in a dark theme.
fn gallery(folder: &Path, res: &Resources, png: &Sheets, sample: &Sample) -> Result<()> {
    let scenes = vec![SceneFile { name: "Late shift".into(), scene: Setup::Data.scene() }];
    let mut history = History::default();
    for (day, thing) in [
        (12, Thing::Wallpaper(Wallpaper::Snow)),
        (15, Thing::Look(Skin::Page)),
        (15, Thing::Widget(Widget::BigDay)),
        (18, Thing::Music(Preset::VelvetCinema)),
        (20, Thing::Setup(Setup::Midnight)),
        (20, Thing::Wallpaper(Wallpaper::Court)),
    ] {
        history.add(thing.kind(), thing.value(), &Now { day, ..sample.now.clone() });
    }
    let whole = Rect::new(0.0, 0.0, 1920.0, 1200.0);
    let screen = |name: &str, main, whole: Rect| Screen {
        name: name.to_owned(),
        main,
        whole,
        free: Rect { h: whole.h - 60.0, ..whole },
        scale: 1.25,
        hidden_bar: None,
    };
    for (name, page, theme, change) in pages() {
        let design = Preferences { theme, ..Default::default() }.resolve(true);
        let wallpaper = if theme == ThemeId::CloudLight { "court" } else { "aurora" };
        let mut settings = Settings { theme, wallpaper: wallpaper.into(), ..Default::default() };
        settings.favourites = vec!["snow".into()];
        let screens = vec![
            screen(r"\\.\DISPLAY1", true, whole),
            screen(r"\\.\DISPLAY2", false, Rect { x: 1920.0, w: 2560.0, h: 1440.0, ..whole }),
        ];
        let outside = Outside {
            screens,
            switches: [Some(true), Some(true), Some(false), Some(true), Some(false)],
            windows_11: true,
        };
        let view = sample.view(true);
        let mut studio = Studio::default();
        studio.page = page;
        change(&mut studio, &mut settings);
        let icons = sample_icons();
        settings.dock.items = icons.iter().map(|(name, _)| (*name).to_owned()).collect();
        if let Some(spot) = dock::arrange(whole, None, &settings.dock, icons.len() + 1, 1.0) {
            studio.mini.icons = Some(Dock::sample(spot, icons, Bell::new(Default::default(), 0)));
        }
        let mine =
            vec![verse::Saved { name: "My evening".to_owned(), mix: Preset::CosmicDrift.mix(), stage: None }];
        let music = Music { song: Some((Some(Sync::Lines), 100)), mine, away: false, immersive: false };
        let track = song(16.3, false).track;
        let mut work = desk::Desk::open("none.lrc".into(), track, SONG, 0.0);
        work.sheet.set_time(4, None);
        work.sheet.choose(3);
        // The timing page twice: with the correction, and with the editor.
        let editing = name == format!("music-{}", Part::ALL.len());
        let size = (studio::SIZE.0 as u32, studio::SIZE.1 as u32);
        png.write(res, size, 1.25, &folder.join(format!("gallery-{name}.png")), |target| {
            let canvas = Canvas::begin(target, res, &design)?;
            let stage = Stage {
                canvas: &canvas,
                res,
                design: &design,
                settings: &settings,
                outside: &outside,
                view: &view,
                music: &music,
                heard: None,
                desk: editing.then_some(&work),
                history: &history,
                scenes: &scenes,
                number: None,
                screen: (1536.0, 960.0),
                free: Rect::new(0.0, 0.0, 1536.0, 912.0),
                dark: true,
                startup: true,
                backdrop: None,
            };
            // Twice, because a page knows its length only after it was drawn. The library
            // makes one picture each time.
            for _ in 0..if name.starts_with("stages") { 8 } else { 1 } {
                studio.draw(&stage, &mut Touch::default());
            }
            studio.draw(&stage, &mut Touch::default());
            canvas.finish()
        })?;
    }
    Ok(())
}

fn sample_icons() -> Vec<(&'static str, Pixels)> {
    vec![
        ("Browser", icon([96.0, 170.0, 240.0], [60.0, 110.0, 220.0])),
        ("Notes", icon([250.0, 206.0, 110.0], [240.0, 150.0, 80.0])),
        ("Drawing", icon([244.0, 150.0, 180.0], [214.0, 90.0, 150.0])),
        ("Mail", icon([120.0, 210.0, 180.0], [50.0, 150.0, 140.0])),
        ("Photos", icon([180.0, 150.0, 240.0], [120.0, 90.0, 210.0])),
    ]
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

    /// Goes through the gallery as somebody would who clicks on everything, on odd screens
    /// too. What would leave the gallery is not done.
    #[test]
    fn every_page_can_be_used_on_any_screen() {
        on_canvas("walk", |res, canvas, design| {
            let sample = Sample::new();
            let view = sample.view(true);
            let history = History::default();
            let music = Music { song: None, mine: Vec::new(), away: false, immersive: false };
            let screen = |name: &str, main, x: f32, w: f32, h: f32, scale| Screen {
                name: name.to_owned(),
                main,
                whole: Rect::new(x, 0.0, w, h),
                free: Rect::new(x, 0.0, w, h - 48.0 * scale),
                scale,
                hidden_bar: None,
            };
            let first = screen(r"\\.\DISPLAY1", true, 0.0, 1366.0, 768.0, 1.0);
            let sets = [
                Vec::new(),
                vec![first.clone()],
                vec![first, screen(r"\\.\DISPLAY3", false, -1080.0, 1080.0, 1920.0, 1.5)],
            ];
            let mut seed = 7u32;
            for screens in sets {
                let (size, free) =
                    screens.first().map_or(((1536.0, 960.0), Rect::new(0.0, 0.0, 1536.0, 912.0)), |screen| {
                        ((screen.whole.w, screen.whole.h), screen.free)
                    });
                let outside = Outside { screens, ..Default::default() };
                let scenes = vec![SceneFile { name: "One".into(), scene: Setup::Neon.scene() }];
                let settings = Settings { wallpaper: "rain".into(), ..Default::default() };
                let mut studio = Studio::default();
                let mut seen = std::collections::HashSet::new();
                for step in 0..190 {
                    let mut touch = Touch::default();
                    let stage = Stage {
                        canvas,
                        res,
                        design,
                        settings: &settings,
                        outside: &outside,
                        view: &view,
                        music: &music,
                        heard: None,
                        desk: None,
                        history: &history,
                        scenes: &scenes,
                        number: None,
                        screen: size,
                        free,
                        dark: step % 2 == 0,
                        startup: false,
                        backdrop: None,
                    };
                    studio.draw(&stage, &mut touch);
                    assert!(!touch.targets.is_empty());
                    for (rect, action) in &touch.targets {
                        let whole = [rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite());
                        assert!(whole && rect.w > 0.0 && rect.h > 0.0, "{action:?} {rect:?}");
                    }
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    let index = (seed >> 16) as usize % touch.targets.len();
                    let (rect, action) = touch.targets[index];
                    if let Action::Page(page) = action {
                        studio.turn(page);
                    } else {
                        studio.act(action);
                    }
                    studio.focus = Some(index);
                    studio.reveal(&touch.targets);
                    if studio.desk.grab((rect.x + 4.0, rect.y + 4.0)) {
                        studio.desk.drag((rect.x + 90.0, rect.y - 60.0));
                        studio.desk.drop();
                    }
                    if studio.paints() && studio.easel.grab((rect.x + 4.0, rect.y + 4.0)) {
                        studio.easel.drag((rect.x + 90.0, rect.y - 60.0));
                        studio.easel.drop(None);
                    }
                    studio.scroll_by(if step % 3 == 0 { 400.0 } else { -150.0 });
                    seen.insert(format!("{:?}", studio.page));
                }
                assert_eq!(seen.len(), Page::ALL.len(), "{seen:?}");
            }
        });
    }

    /// The window is drawn many times while something is held. It must stay with the pointer.
    #[test]
    fn what_is_held_stays_with_the_pointer_while_the_window_is_drawn() {
        on_canvas("held", |res, canvas, design| {
            let sample = Sample::new();
            let view = sample.view(true);
            let (history, outside) = (History::default(), Outside::default());
            let music = Music { song: None, mine: Vec::new(), away: false, immersive: false };
            let mut settings = Settings::default();
            settings.verse.use_piece(Start::Monument.piece());
            settings.widgets = vec![crate::settings::Placed::new(Widget::BigDay)];
            let stage = Stage {
                canvas,
                res,
                design,
                settings: &settings,
                outside: &outside,
                view: &view,
                music: &music,
                heard: None,
                desk: None,
                history: &history,
                scenes: &[],
                number: None,
                screen: (1536.0, 960.0),
                free: Rect::new(0.0, 0.0, 1536.0, 912.0),
                dark: true,
                startup: false,
                backdrop: None,
            };
            let mut studio = Studio::default();
            studio.turn(Page::Music);
            studio.act(Action::Part(Part::Canvas));
            studio.draw(&stage, &mut Touch::default());
            assert!(studio.easel.grab((640.0, 290.0)));
            for step in 1..6 {
                studio.easel.drag((640.0 + 12.0 * step as f32, 290.0));
                studio.draw(&stage, &mut Touch::default());
            }
            assert!(studio.easel.drop(None) && studio.easel.changed);
            studio.draw(&stage, &mut Touch::default());
            let layers = &studio.easel.draft.as_ref().expect("a draft").layers;
            assert!(layers[0].place[0] > 80, "{:?}", layers[0].place);
            // The same for a widget of the desktop as it is.
            studio.turn(Page::Scenes);
            studio.desk.open(Subject::Desktop);
            let mut touch = Touch::default();
            studio.draw(&stage, &mut touch);
            let widget =
                Action::Draft(crate::studio::designer::Edit::Layer(DeskLayer::Widget(Widget::BigDay)));
            let (rect, _) = touch.targets.iter().find(|(_, action)| *action == widget).expect("is there");
            let at = (rect.x + 5.0, rect.y + 5.0);
            assert!(studio.desk.grab(at) && studio.desk.drag((at.0 + 90.0, at.1 + 120.0)));
            studio.draw(&stage, &mut touch);
            assert!(studio.desk.drop() && studio.desk.changed);
            let widgets = &studio.desk.draft.as_ref().expect("a draft").widgets;
            assert!(widgets[0].spot.is_some());
        });
    }

    /// Compositions on stages of any form, with songs that are hard to set, with and without
    /// artwork and sound, and with nothing at all.
    #[test]
    fn every_composition_can_draw_any_song() {
        let measured = heard();
        let mut silent = heard();
        (silent.wave, silent.level) = ([0.0; WAVE], crate::sound::FLOOR);
        silent.past.clear();
        silent.minute.clear();
        let sizes =
            [(960.0, 540.0), (270.0, 480.0), (1240.0, 340.0), (3440.0, 1440.0), (90.0, 60.0), (3.0, 2.0)];
        let covers = [artwork(0), artwork(2)];
        let mut number = 0usize;
        let mut all: Vec<Piece> = Start::ALL.iter().map(|start| start.piece()).collect();
        // One with every element there is, in each of its forms.
        let each = |form: u8| Piece {
            layers: PieceKind::ALL
                .iter()
                .map(|kind| Layer {
                    form: form % kind.forms().len() as u8,
                    ..Layer::new(*kind, [100, 100, 700, 700])
                })
                .collect(),
            ..Start::Empty.piece()
        };
        all.extend([each(0), each(1), each(2)]);
        // One frame for each, as on a screen: the graphics card gives up on endless ones.
        for piece in &all {
            on_canvas("stage", |res, canvas, design| {
                let mut keep = Props::default();
                for lyrics in odd_songs() {
                    for now in [-1.0, 3.005, 9.05, 4e3] {
                        number += 1;
                        let mut playing = verse::sample_song(now);
                        playing.track.duration = if number.is_multiple_of(3) { 0.0 } else { 24.0 };
                        playing.art = (number % 4 > 1).then(|| covers[number % 2].clone());
                        if number.is_multiple_of(5) {
                            (playing.track.title, playing.track.artist) = ("T ".repeat(200), String::new());
                        }
                        let (w, h) = sizes[number % sizes.len()];
                        let mut piece = piece.clone();
                        piece.motion = verse::Motion::ALL[number % 3];
                        piece.scheme = Scheme::ALL[number % Scheme::ALL.len()];
                        keep.draw(&Play {
                            canvas,
                            res,
                            design,
                            piece: &piece,
                            area: Rect::new(0.0, 0.0, w, h),
                            safe: Rect::new(0.0, 0.0, w, h * 0.95),
                            why: Why::Missing,
                            wall: None,
                            playing: (!number.is_multiple_of(7)).then_some(&playing),
                            lyrics: (!number.is_multiple_of(11)).then_some(&lyrics),
                            now,
                            page: number % 90,
                            keys: "",
                            trio: None,
                            heard: [None, Some(&measured), Some(&silent)][number % 3],
                            light: number.is_multiple_of(2),
                            still: number.is_multiple_of(9),
                            quality: verse::Quality::ALL[number % 4],
                            time: number as f32 * 0.1,
                        });
                    }
                }
            });
        }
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
                    let mut notch =
                        Notch::settled(Mode::Closed, if number % 2 == 0 { Tab::Music } else { Tab::Home });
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
                            extra: notch::Extra::default(),
                        };
                        notch.draw(canvas, res, design, &view, &mut Touch::default());
                    }
                }
            }
        });
    }

    /// All pages, from the first moment on, with much and with nothing to show.
    #[test]
    fn every_page_of_the_notch_opens_and_turns_at_any_pace() {
        on_canvas("pages", |res, canvas, design| {
            let sample = Sample::new();
            let odd = Settings {
                notch_texts: true,
                own: Own {
                    tasks: (0..40).map(|i| Task { text: "word ".repeat(i), done: i % 3 == 0 }).collect(),
                    ..Own::default()
                },
                ..Default::default()
            };
            for (round, pace) in [4.0, 16.0, 70.0, 400.0].into_iter().enumerate() {
                for tab in Tab::ALL {
                    for full in [true, false] {
                        let settings = Settings {
                            notch_paint: Paint::ALL[round],
                            notch_tall: full,
                            ..if full { odd.clone() } else { Settings::default() }
                        };
                        let scene = Scene {
                            settings,
                            full,
                            busy: full,
                            playing: full.then(|| sample.playing.clone()),
                            words: if full { sample.words.clone() } else { Words::Off },
                            pointer: Some((60.0 + 80.0 * round as f32, 120.0 + 30.0 * round as f32)),
                            ..Default::default()
                        };
                        let mut notch = Notch::settled(Mode::Closed, Tab::Home);
                        for frame in 0..40 {
                            if frame == 1 {
                                notch.mode = Mode::Open;
                            }
                            if frame == 6 {
                                notch.turn_to(tab);
                                notch.pages.typing = full.then_some(notch::Field::Task);
                                notch.pages.draft = "a long draft ".repeat(9);
                                notch.pages.scroll = 7 * round;
                            }
                            if frame == 30 {
                                notch.mode = Mode::Closed;
                            }
                            sample.step(&mut notch, (canvas, res, design), &scene, pace);
                        }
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
                            piece: None,
                            heard: None,
                            safe: None,
                            why: Why::Missing,
                            wall: None,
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
                            show.full(
                                &Start::READY[number % Start::READY.len()].piece(),
                                canvas,
                                None,
                                small,
                                &mut keep,
                                touch,
                            );
                        }
                    }
                }
            }
        });
    }
}
