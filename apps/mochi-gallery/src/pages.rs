//! The gallery's pages. Page code decides layout and words; looks come from
//! `mochi-design` through [`Ui`].

use std::rc::Rc;

use mochi_design::components::{self, ButtonKind, ButtonSize, Tone};
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle, Material, Preferences, max_transparency};
use mochi_design::tokens::{Elevation, Motion, Radius, Text, size, space};
use mochi_design::{Color, ThemeId};

use crate::painter::{Align, Canvas, Rect};
use crate::ui::{Id, Memory, Ui};

const SIDEBAR: f32 = 228.0;
const MARGIN: f32 = 36.0;
const CONTENT_MAX: f32 = 920.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Colour,
    Type,
    Components,
    Personalise,
    Mochi,
}

impl Page {
    pub const ALL: [Self; 6] =
        [Self::Welcome, Self::Colour, Self::Type, Self::Components, Self::Personalise, Self::Mochi];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::Colour => "Colour",
            Self::Type => "Type and shape",
            Self::Components => "Components",
            Self::Personalise => "Personalise",
            Self::Mochi => "Mochi and icons",
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Welcome => Icon::Cloud,
            Self::Colour => Icon::Palette,
            Self::Type => Icon::Text,
            Self::Components => Icon::Controls,
            Self::Personalise => Icon::Brush,
            Self::Mochi => Icon::Smile,
        }
    }
}

const DOCK: [(Icon, &str, Tone); 7] = [
    (Icon::Folder, "Files", Tone::Warning),
    (Icon::Globe, "Browser", Tone::Info),
    (Icon::Music, "Music", Tone::Danger),
    (Icon::Image, "Photos", Tone::Success),
    (Icon::Chart, "Pulse", Tone::Info),
    (Icon::Note, "Notes", Tone::Warning),
    (Icon::Controls, "Studio", Tone::Neutral),
];

/// Sample values behind the demo controls.
struct Demo {
    running: [bool; DOCK.len()],
    auto_hide: bool,
    magnify: bool,
    widgets: [bool; 2],
    volume: f32,
    layout: usize,
    expression: usize,
}

pub struct App {
    pub prefs: Preferences,
    pub page: Page,
    pub memory: Memory,
    design: Rc<Design>,
    system_animations: bool,
    scroll: f32,
    content_height: f32,
    demo: Demo,
}

impl App {
    pub fn new(prefs: Preferences, system_animations: bool) -> Self {
        Self {
            design: Rc::new(prefs.resolve(system_animations)),
            prefs,
            page: Page::Welcome,
            memory: Memory::default(),
            system_animations,
            scroll: 0.0,
            content_height: 0.0,
            demo: Demo {
                running: [true, true, false, false, true, false, false],
                auto_hide: false,
                magnify: true,
                widgets: [true, false],
                volume: 0.6,
                layout: 1,
                expression: 0,
            },
        }
    }

    pub fn design(&self) -> &Rc<Design> {
        &self.design
    }

    pub fn set_system_animations(&mut self, on: bool) {
        self.system_animations = on;
        self.design = Rc::new(self.prefs.resolve(on));
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount;
    }

    /// Draws one frame. Returns true if another is needed right away.
    pub fn draw(&mut self, canvas: &Canvas, width: f32, height: f32, elapsed_ms: f32) -> bool {
        let design = Rc::clone(&self.design);
        let before = self.prefs.clone();
        let window = Rect::new(0.0, 0.0, width, height);
        let view = Rect::new(SIDEBAR, 0.0, (width - SIDEBAR).max(1.0), height);

        if let Some(rect) = self.memory.reveal.take().filter(|r| r.x >= SIDEBAR) {
            if rect.y < MARGIN {
                self.scroll -= MARGIN - rect.y;
            } else if rect.bottom() > height - MARGIN {
                self.scroll += rect.bottom() - (height - MARGIN);
            }
        }
        self.scroll = self.scroll.clamp(0.0, (self.content_height - height).max(0.0));

        canvas.clear(design.theme.color.background);
        let mut memory = std::mem::take(&mut self.memory);
        let mut ui = Ui::new(canvas, &design, &mut memory, elapsed_ms, window);
        self.sidebar(&mut ui, height);

        ui.clip = view;
        let content = (view.w - MARGIN * 2.0).min(CONTENT_MAX);
        let (x, top) = (SIDEBAR + MARGIN, MARGIN - self.scroll);
        let page = self.page;
        canvas.clipped(view, || {
            let bottom = match page {
                Page::Welcome => self.welcome(&mut ui, x, top, content, height),
                Page::Colour => colour(&ui, x, top, content),
                Page::Type => type_and_shape(&ui, x, top, content),
                Page::Components => self.components(&mut ui, x, top, content),
                Page::Personalise => self.personalise(&mut ui, x, top, content),
                Page::Mochi => self.mochi(&mut ui, x, top, content),
            };
            self.content_height = bottom + self.scroll + MARGIN;
        });

        let mut again = ui.end();
        self.memory = memory;
        if self.prefs != before {
            self.design = Rc::new(self.prefs.resolve(self.system_animations));
            again = true;
        }
        again
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.scroll = 0.0;
    }

    fn sidebar(&mut self, ui: &mut Ui, height: f32) {
        let design = ui.design;
        let color = &design.theme.color;
        ui.canvas.fill(Rect::new(0.0, 0.0, SIDEBAR, height), 0.0, color.surface);
        ui.canvas.fill(Rect::new(SIDEBAR - 1.0, 0.0, 1.0, height), 0.0, color.border);
        ui.canvas.mascot(20.0, 22.0, 46.0, Expression::Calm, 0.0, &design.theme.mascot);
        ui.canvas.text(Rect::new(76.0, 24.0, 140.0, 34.0), "MOCHI", Text::Title, color.text, Align::Left);

        let mut y = 84.0;
        for (index, page) in Page::ALL.into_iter().enumerate() {
            let row = Rect::new(space::MD, y, SIDEBAR - space::XL, 40.0);
            if ui.nav_item(Id("page", index), row, page.label(), page.icon(), page == self.page) {
                self.go(page);
                ui.redraw();
            }
            y += 44.0;
        }

        y = (height - 168.0).max(y + space::LG);
        ui.canvas.text(
            Rect::new(space::XL, y, 160.0, 20.0),
            "Theme",
            Text::Caption,
            color.text_secondary,
            Align::Left,
        );
        y += 26.0;
        for (index, theme) in ThemeId::ALL.into_iter().enumerate() {
            let row = Rect::new(space::MD, y, SIDEBAR - space::XL, 36.0);
            let icon = [Icon::Cloud, Icon::Moon, Icon::Smile][index];
            let label = ["Cloud Light", "Cloud Dark", "Cotton Candy"][index];
            if ui.nav_item(Id("theme", index), row, label, icon, theme == self.prefs.theme) {
                self.prefs.theme = theme;
            }
            y += 40.0;
        }
    }

    fn welcome(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32, height: f32) -> f32 {
        let design = ui.design;
        let color = &design.theme.color;
        let desk = Rect::new(x, y, w, (height - MARGIN * 2.0).clamp(500.0, 680.0));
        ui.canvas.scene(desk, design.radius(Radius::Panel), &design.theme.scene);
        ui.bar(Rect::new(x + space::LG, y + space::LG, w - space::XXL, size::BAR_HEIGHT));

        let middle = desk.y + desk.h * 0.46;
        let text_x = x + space::HUGE;
        let wide = (w * 0.50).min(430.0);
        let text_y = middle - 96.0;
        let h = ui.canvas.paragraph(
            text_x,
            text_y,
            wide,
            "Make your desktop feel like yours.",
            Text::Display,
            color.text,
        );
        let body = "This gallery shows every colour, shape and control MOCHI is built from. Change one thing and everything follows.";
        let b =
            ui.canvas.paragraph(text_x, text_y + h + space::MD, wide - 20.0, body, Text::Body, color.text);
        let row = text_y + h + b + space::MD + space::XL;
        let (used, personalise) = ui.button(
            Id("hero", 0),
            text_x,
            row,
            "Personalise",
            Some(Icon::Brush),
            ButtonKind::Primary,
            ButtonSize::Large,
            true,
        );
        let (_, browse) = ui.button(
            Id("hero", 1),
            text_x + used + space::MD,
            row,
            "See components",
            None,
            ButtonKind::Secondary,
            ButtonSize::Large,
            true,
        );
        if personalise {
            self.go(Page::Personalise);
        } else if browse {
            self.go(Page::Components);
        }

        let figure = (w * 0.34).min(290.0);
        ui.canvas.mascot(
            x + w * 0.79 - figure / 2.0,
            middle - figure * 0.45,
            figure,
            Expression::Calm,
            0.0,
            &design.theme.mascot,
        );
        ui.dock(
            "dock",
            x + w / 2.0,
            desk.bottom() - space::LG,
            size::DOCK_TILE,
            &DOCK,
            &mut self.demo.running,
        );
        desk.bottom()
    }

    fn components(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let gap = space::LG;
        let half = (w - gap) / 2.0;
        let mut y = heading(
            ui,
            x,
            y,
            w,
            "Components",
            "Hover, click, or use Tab, arrows and Space. Every state is live.",
        );

        let inner = card(ui, Rect::new(x, y, w, 220.0), "Buttons");
        let kinds = [
            (ButtonKind::Primary, "Apply theme"),
            (ButtonKind::Secondary, "Preview"),
            (ButtonKind::Quiet, "Skip"),
            (ButtonKind::Danger, "Delete preset"),
        ];
        let mut bx = inner.x;
        for (index, (kind, label)) in kinds.into_iter().enumerate() {
            let icon = (kind == ButtonKind::Danger).then_some(Icon::Trash);
            bx += ui.button(Id("kind", index), bx, inner.y, label, icon, kind, ButtonSize::Medium, true).0
                + space::MD;
        }
        bx = inner.x;
        for (index, (button_size, label)) in
            [(ButtonSize::Small, "Small"), (ButtonSize::Medium, "Medium"), (ButtonSize::Large, "Large")]
                .into_iter()
                .enumerate()
        {
            let top = inner.y + 60.0 + (44.0 - button_size.height()) / 2.0;
            bx +=
                ui.button(Id("size", index), bx, top, label, None, ButtonKind::Primary, button_size, true).0
                    + space::MD;
        }
        ui.button(
            Id("off", 0),
            bx,
            inner.y + 64.0,
            "Unavailable",
            None,
            ButtonKind::Primary,
            ButtonSize::Medium,
            false,
        );
        note(
            ui,
            inner.x,
            inner.y + 120.0,
            inner.w,
            "One primary button per view. Danger always has an icon as well as a colour.",
        );
        y += 220.0 + gap;

        let inner = card(ui, Rect::new(x, y, half, 304.0), "Choices");
        ui.toggle(
            Id("auto-hide", 0),
            inner.x,
            inner.y,
            inner.w,
            "Hide the dock when not in use",
            &mut self.demo.auto_hide,
        );
        ui.toggle(
            Id("magnify", 0),
            inner.x,
            inner.y + 40.0,
            inner.w,
            "Lift icons on hover",
            &mut self.demo.magnify,
        );
        let [clock, weather] = &mut self.demo.widgets;
        ui.checkbox(Id("clock", 0), inner.x, inner.y + 88.0, "Clock widget", clock);
        ui.checkbox(Id("weather", 0), inner.x + inner.w / 2.0, inner.y + 88.0, "Weather widget", weather);
        ui.slider(
            Id("volume", 0),
            inner.x,
            inner.y + 132.0,
            inner.w,
            "Volume",
            &mut self.demo.volume,
            1.0,
            percent,
        );
        if let Some(picked) = ui.segments(
            "layout",
            Rect::new(inner.x, inner.y + 190.0, inner.w, 38.0),
            &["Compact", "Cosy", "Roomy"],
            self.demo.layout,
        ) {
            self.demo.layout = picked;
            ui.redraw();
        }

        let inner = card(ui, Rect::new(x + half + gap, y, half, 304.0), "Status");
        let mut bx = inner.x;
        for (label, tone) in [
            ("Saved", Tone::Success),
            ("Update", Tone::Info),
            ("Low battery", Tone::Warning),
            ("Failed", Tone::Danger),
        ] {
            bx += ui.badge(bx, inner.y, label, tone) + space::SM;
        }
        for (index, (label, load)) in
            [("Processor", 0.23), ("Memory", 0.78), ("Disk", 0.94)].into_iter().enumerate()
        {
            ui.meter(Id("load", index), inner.x, inner.y + 44.0 + index as f32 * 52.0, inner.w, label, load);
        }
        note(
            ui,
            inner.x,
            inner.y + 202.0,
            inner.w,
            "Colour never works alone: high values are also written out.",
        );
        y += 304.0 + gap;

        let area = Rect::new(x, y, w, 250.0);
        ui.surface(area, components::card(ui.design));
        let color = &ui.design.theme.color;
        let center = x + w / 2.0;
        ui.canvas.mascot(center - 50.0, y + 22.0, 100.0, Expression::Curious, 0.0, &ui.design.theme.mascot);
        ui.canvas.text(
            Rect::new(x, y + 112.0, w, 24.0),
            "No presets yet",
            Text::Heading,
            color.text,
            Align::Center,
        );
        ui.canvas.text(
            Rect::new(x, y + 138.0, w, 20.0),
            "Save the look you have now, and switch back to it any time.",
            Text::Body,
            color.text_secondary,
            Align::Center,
        );
        let bw = ui.button_width("Save this look", None, ButtonSize::Medium);
        ui.button(
            Id("empty", 0),
            center - bw / 2.0,
            y + 178.0,
            "Save this look",
            None,
            ButtonKind::Primary,
            ButtonSize::Medium,
            true,
        );
        area.bottom()
    }

    fn personalise(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let y = heading(ui, x, y, w, "Personalise", "Changes apply straight away, everywhere.");
        let design = ui.design;
        let gap = space::LG;
        let left = (w * 0.42).clamp(300.0, 380.0);

        let inner = card(ui, Rect::new(x, y, left, 520.0), "Look");
        let color = &design.theme.color;
        let mut row = inner.y;
        ui.canvas.text(Rect::new(inner.x, row, inner.w, 20.0), "Accent", Text::Body, color.text, Align::Left);
        row += 28.0;
        let own = self.prefs.theme.load().color.accent;
        let swatches = [
            None,
            Some(Color::rgb(0xC8, 0xC0, 0xF2)),
            Some(Color::rgb(0xBC, 0xE8, 0xD5)),
            Some(Color::rgb(0xFB, 0xD3, 0xA6)),
            Some(Color::rgb(0x45, 0x62, 0xE0)),
            Some(Color::rgb(0x20, 0x26, 0x38)),
        ];
        for (index, accent) in swatches.into_iter().enumerate() {
            let shown = accent.unwrap_or(own);
            if ui.swatch(
                Id("accent", index),
                inner.x + index as f32 * 42.0,
                row,
                shown,
                self.prefs.accent == accent,
            ) {
                self.prefs.accent = accent;
            }
        }
        row += 52.0;
        ui.slider(
            Id("corners", 0),
            inner.x,
            row,
            inner.w,
            "Corner roundness",
            &mut self.prefs.corners,
            1.5,
            percent,
        );
        row += 60.0;
        ui.slider(Id("motion", 0), inner.x, row, inner.w, "Animation", &mut self.prefs.animation, 1.0, |v| {
            if v == 0.0 { "Off".into() } else { percent(v) }
        });
        row += 60.0;
        let cap = max_transparency(&design.theme);
        if self.prefs.material != Material::Solid {
            self.prefs.transparency = self.prefs.transparency.min(cap);
        }
        ui.slider(
            Id("glass", 0),
            inner.x,
            row,
            inner.w,
            "Panel transparency",
            &mut self.prefs.transparency,
            cap,
            percent,
        );
        row += 64.0;
        ui.canvas.text(
            Rect::new(inner.x, row, inner.w, 20.0),
            "Panel material",
            Text::Body,
            color.text,
            Align::Left,
        );
        let materials = [Material::Solid, Material::Mica, Material::Acrylic];
        let chosen = materials.iter().position(|m| *m == self.prefs.material).unwrap_or(0);
        if let Some(index) = ui.segments(
            "material",
            Rect::new(inner.x, row + 26.0, inner.w, 38.0),
            &["Solid", "Mica", "Acrylic"],
            chosen,
        ) {
            self.prefs.material = materials[index];
        }
        row += 82.0;
        ui.canvas.text(Rect::new(inner.x, row, inner.w, 20.0), "Icons", Text::Body, color.text, Align::Left);
        let chosen = usize::from(self.prefs.icons == IconStyle::Duotone);
        if let Some(index) =
            ui.segments("icons", Rect::new(inner.x, row + 26.0, inner.w, 38.0), &["Line", "Duotone"], chosen)
        {
            self.prefs.icons = [IconStyle::Line, IconStyle::Duotone][index];
        }

        let desk = Rect::new(x + left + gap, y, w - left - gap, 400.0);
        ui.canvas.scene(desk, design.radius(Radius::Panel), &design.theme.scene);
        ui.bar(Rect::new(desk.x + space::MD, desk.y + space::MD, desk.w - space::XL, size::BAR_HEIGHT));
        let panel = components::panel(design);
        let widget = Rect::new(desk.x + space::XL, desk.y + 92.0, (desk.w - space::HUGE).min(250.0), 148.0);
        ui.surface(widget, panel);
        ui.canvas.text(
            Rect::new(widget.x + 20.0, widget.y + 16.0, widget.w, 44.0),
            "10:24",
            Text::Display,
            panel.ink,
            Align::Left,
        );
        ui.canvas.text(
            Rect::new(widget.x + 20.0, widget.y + 58.0, widget.w, 22.0),
            "Sunday 20 December",
            Text::Body,
            panel.ink,
            Align::Left,
        );
        ui.button(
            Id("widget", 0),
            widget.x + 20.0,
            widget.y + 94.0,
            "Open calendar",
            None,
            ButtonKind::Primary,
            ButtonSize::Medium,
            true,
        );
        let tile = ((desk.w - space::XL) / DOCK.len() as f32 - space::SM - 4.0).min(44.0);
        ui.dock(
            "preview-dock",
            desk.x + desk.w / 2.0,
            desk.bottom() - space::MD,
            tile,
            &DOCK,
            &mut self.demo.running,
        );

        let words = format!(
            "Any accent stays readable: MOCHI adjusts the label colours. Transparency stops at {} so text is \
             clear on every wallpaper. Mica and Acrylic look alike here, as this preview has no blur.",
            percent(cap)
        );
        let needed = ui.canvas.text_height(&words, Text::Body, desk.w - 40.0) + 40.0;
        let tip = Rect::new(desk.x, desk.bottom() + gap, desk.w, needed.max(520.0 - desk.h - gap));
        ui.surface(tip, components::card(design));
        ui.canvas.paragraph(
            tip.x + 20.0,
            tip.y + 20.0,
            tip.w - 40.0,
            &words,
            Text::Body,
            color.text_secondary,
        );
        tip.bottom().max(y + 520.0)
    }

    fn mochi(&mut self, ui: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let mut y = heading(
            ui,
            x,
            y,
            w,
            "Mochi and icons",
            "Mochi appears when there is something to say: hello, empty, waiting or done.",
        );
        let design = ui.design;
        let color = &design.theme.color;
        let stage = Rect::new(x, y, w, 330.0);
        ui.canvas.scene(stage, design.radius(Radius::Panel), &design.theme.scene);
        let expression = Expression::ALL[self.demo.expression];
        let figure = 250.0;
        ui.canvas.mascot(
            x + w * 0.28 - figure / 2.0,
            y + 60.0,
            figure,
            expression,
            0.0,
            &design.theme.mascot,
        );
        let text_x = x + w * 0.54;
        let use_for = match expression {
            Expression::Calm => "The resting face. Branding, the welcome screen and the About page.",
            Expression::Curious => "Looking for something. Onboarding, search and empty lists.",
            Expression::Delighted => "Something worked. Setup finished, or a preset was saved.",
            Expression::Sleepy => "Resting to save power. Paused wallpaper, or gaming mode.",
            Expression::Concerned => "Something needs a look. Always next to words that say how to fix it.",
        };
        ui.canvas.text(
            Rect::new(text_x, y + 112.0, w * 0.4, 32.0),
            expression.name(),
            Text::Title,
            color.text,
            Align::Left,
        );
        ui.canvas.paragraph(text_x, y + 150.0, w * 0.40, use_for, Text::Body, color.text);
        y = stage.bottom() + space::LG;
        let names = Expression::ALL.map(Expression::name);
        if let Some(picked) =
            ui.segments("expression", Rect::new(x, y, w, 42.0), &names, self.demo.expression)
        {
            self.demo.expression = picked;
            ui.redraw();
        }
        y += 42.0 + space::LG;

        let columns = ((w - 40.0) / 88.0).floor().max(1.0);
        let rows = (Icon::ALL.len() as f32 / columns).ceil();
        let area = Rect::new(x, y, w, 74.0 + rows * 76.0);
        let inner = card(ui, area, "Icons");
        let step = inner.w / columns;
        for (index, icon) in Icon::ALL.into_iter().enumerate() {
            let (column, row) = (index as f32 % columns, (index as f32 / columns).floor());
            let cell = Rect::new(inner.x + column * step, inner.y + row * 76.0, step, 68.0);
            ui.canvas.icon(
                icon,
                cell.x + step / 2.0,
                cell.y + 22.0,
                28.0,
                color.text,
                color.accent.fade(0.8),
                design.icons,
            );
            ui.canvas.text(
                Rect::new(cell.x, cell.y + 44.0, step, 18.0),
                &format!("{icon:?}"),
                Text::Caption,
                color.text_secondary,
                Align::Center,
            );
        }
        area.bottom()
    }
}

fn percent(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

/// Page title and one line under it. Returns where the content starts.
fn heading(ui: &Ui, x: f32, y: f32, w: f32, title: &str, line: &str) -> f32 {
    let color = &ui.design.theme.color;
    ui.canvas.text(Rect::new(x, y, w, 42.0), title, Text::Display, color.text, Align::Left);
    let h = ui.canvas.paragraph(x, y + 46.0, w, line, Text::Body, color.text_secondary);
    y + 46.0 + h + space::XL
}

/// A titled card. Returns the area for its content.
fn card(ui: &Ui, rect: Rect, title: &str) -> Rect {
    ui.surface(rect, components::card(ui.design));
    let inner = rect.inset(20.0);
    ui.canvas.text(Rect { h: 22.0, ..inner }, title, Text::Heading, ui.design.theme.color.text, Align::Left);
    Rect::new(inner.x, inner.y + 36.0, inner.w, inner.h - 36.0)
}

fn note(ui: &Ui, x: f32, y: f32, w: f32, text: &str) {
    ui.canvas.paragraph(x, y, w, text, Text::Body, ui.design.theme.color.text_secondary);
}

fn colour(ui: &Ui, x: f32, y: f32, w: f32) -> f32 {
    let design = ui.design;
    let theme = &design.theme;
    let c = &theme.color;
    let mut y = heading(
        ui,
        x,
        y,
        w,
        "Colour",
        "Soft colours fill, deep colours write. Pastels are too pale for text, so each has a darker partner.",
    );

    let inner = card(ui, Rect::new(x, y, w, 166.0), "Brand palette");
    let brand = [
        ("Cloud White", 0xF7F8FC_u32),
        ("Mochi Blue", 0xA8D8F0),
        ("Sky Lavender", 0xC8C0F2),
        ("Cotton Pink", 0xF3C6D8),
        ("Soft Mint", 0xBCE8D5),
        ("Midnight", 0x202638),
    ];
    let step = (inner.w + space::MD) / brand.len() as f32;
    for (index, (name, hex)) in brand.into_iter().enumerate() {
        let [_, r, g, b] = hex.to_be_bytes();
        let at = Rect::new(inner.x + step * index as f32, inner.y, step - space::MD, 48.0);
        ui.canvas.fill(at, design.radius(Radius::Medium), Color::rgb(r, g, b));
        ui.canvas.outline(at, design.radius(Radius::Medium), 1.0, c.border);
        ui.canvas.text(Rect { y: at.y + 52.0, h: 18.0, ..at }, name, Text::Caption, c.text, Align::Left);
        ui.canvas.text(
            Rect { y: at.y + 69.0, h: 18.0, ..at },
            &format!("#{hex:06X}"),
            Text::Caption,
            c.text_secondary,
            Align::Left,
        );
    }
    y += 166.0 + space::LG;

    let half = (w - space::LG) / 2.0;
    let left = card(ui, Rect::new(x, y, half, 352.0), "Surfaces and lines");
    let surfaces = [
        ("Background", c.background),
        ("Surface", c.surface),
        ("Surface raised", c.surface_raised),
        ("Surface sunken", c.surface_sunken),
        ("Border", c.border),
        ("Border strong", c.border_strong),
        ("Focus", c.focus),
        ("Accent", c.accent),
        ("Companion", c.companion),
    ];
    for (index, (name, color)) in surfaces.into_iter().enumerate() {
        let row = Rect::new(left.x, left.y + index as f32 * 31.0, left.w, 24.0);
        let chip = Rect { w: 40.0, ..row };
        ui.canvas.fill(chip, 7.0, color);
        ui.canvas.outline(chip, 7.0, 1.0, c.border_strong.fade(0.5));
        ui.canvas.text(Rect { x: row.x + 54.0, ..row }, name, Text::Body, c.text, Align::Left);
        ui.canvas.text(row, &color.to_hex(), Text::Caption, c.text_secondary, Align::Right);
    }

    let right = card(ui, Rect::new(x + half + space::LG, y, half, 352.0), "Readable pairs");
    let pairs = [
        ("Text", c.text, c.surface),
        ("Text secondary", c.text_secondary, c.surface),
        ("Text tertiary", c.text_tertiary, c.surface),
        ("Accent ink", design.accent_ink, c.surface),
        ("On accent", design.on_accent, c.accent),
        ("Success", theme.success.ink, theme.success.fill),
        ("Warning", theme.warning.ink, theme.warning.fill),
        ("Danger", theme.danger.ink, theme.danger.fill),
        ("Info", theme.info.ink, theme.info.fill),
    ];
    for (index, (name, ink, fill)) in pairs.into_iter().enumerate() {
        let row = Rect::new(right.x, right.y + index as f32 * 31.0, right.w, 26.0);
        let chip = Rect { w: 150.0, ..row };
        ui.canvas.fill(chip, 8.0, fill);
        ui.canvas.outline(chip, 8.0, 1.0, c.border);
        ui.canvas.text(Rect { x: chip.x + 12.0, ..chip }, name, Text::Label, ink, Align::Left);
        ui.canvas.text(
            row,
            &format!("{:.1} : 1", ink.contrast(fill)),
            Text::Caption,
            c.text_secondary,
            Align::Right,
        );
    }
    y + 352.0
}

fn type_and_shape(ui: &Ui, x: f32, y: f32, w: f32) -> f32 {
    let design = ui.design;
    let c = &design.theme.color;
    let mut y =
        heading(ui, x, y, w, "Type and shape", "Six text sizes, eight gaps, four corners and four heights.");

    let inner = card(ui, Rect::new(x, y, w, 290.0), "Type");
    let mut row = inner.y;
    for text in Text::ALL {
        let spec = text.spec();
        let line = Rect::new(inner.x, row, inner.w, spec.line + 10.0);
        ui.canvas.text(line, "A desktop that feels like yours", text, c.text, Align::Left);
        ui.canvas.text(
            line,
            &format!("{text:?}  {:.0} / {:.0}", spec.size, spec.line),
            Text::Caption,
            c.text_secondary,
            Align::Right,
        );
        row += line.h;
    }
    y += 290.0 + space::LG;

    let half = (w - space::LG) / 2.0;
    let left = card(ui, Rect::new(x, y, half, 292.0), "Spacing");
    for (index, (name, value)) in space::SCALE.into_iter().enumerate() {
        let row = Rect::new(left.x, left.y + index as f32 * 26.0, left.w, 20.0);
        ui.canvas.text(row, name, Text::Body, c.text, Align::Left);
        ui.canvas.fill(Rect::new(row.x + 64.0, row.y + 3.0, value * 3.0, 14.0), 3.0, design.accent_ink);
        ui.canvas.text(row, &format!("{value:.0}"), Text::Caption, c.text_secondary, Align::Right);
    }

    let right = card(ui, Rect::new(x + half + space::LG, y, half, 292.0), "Corners and height");
    let step = (right.w + space::LG) / 4.0;
    for (index, radius) in Radius::ALL.into_iter().enumerate() {
        let tile = Rect::new(right.x + step * index as f32, right.y + 2.0, step - space::LG, 64.0);
        ui.canvas.fill(tile, design.radius(radius), c.accent);
        ui.canvas.outline(tile, design.radius(radius), size::BORDER_STATE, design.accent_ink);
        ui.canvas.text(
            Rect { y: tile.bottom() + 4.0, h: 18.0, ..tile },
            &format!("{radius:?}"),
            Text::Caption,
            c.text_secondary,
            Align::Center,
        );
    }
    for (index, elevation) in Elevation::ALL.into_iter().enumerate() {
        let tile = Rect::new(right.x + step * index as f32, right.y + 122.0, step - space::LG, 64.0);
        let radius = design.radius(Radius::Medium);
        ui.canvas.shadow(tile, radius, elevation, c.shadow);
        ui.canvas.fill(tile, radius, c.surface_raised);
        ui.canvas.outline(tile, radius, 1.0, c.border);
        ui.canvas.text(
            Rect { y: tile.bottom() + 14.0, h: 18.0, ..tile },
            &format!("{elevation:?}"),
            Text::Caption,
            c.text_secondary,
            Align::Center,
        );
    }
    y += 292.0 + space::LG;

    let inner = card(ui, Rect::new(x, y, w, 108.0), "Motion");
    let speeds =
        [(Motion::Quick, "hover and press"), (Motion::Gentle, "toggles"), (Motion::Settle, "panels")];
    for (index, (motion, what)) in speeds.into_iter().enumerate() {
        let at = Rect::new(inner.x + inner.w / 3.0 * index as f32, inner.y, inner.w / 3.0, 20.0);
        let words = format!("{motion:?}  {:.0} ms, {what}", design.duration(motion));
        ui.canvas.text(at, &words, Text::Body, c.text_secondary, Align::Left);
    }
    y + 108.0
}
