//! Which part of a panel the pointer is on.

use mochi_design::components::State;
use mochi_paint::Rect;

use crate::menu::Choice;
use crate::notch::{Field, Part as Span, Tab};
use crate::pocket::Filter;
use crate::scenes::Scene;
use crate::studio::Page;
use crate::studio::designer::Edit;
use crate::studio::easel::Stroke;
use crate::studio::music::Part;
use crate::studio::options::Section;
use crate::studio::shelves::Shelf;
use crate::widgets::{Group, Widget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Previous,
    PlayPause,
    Next,
    /// Play in any order, and again.
    Shuffle,
    Repeat,
    NextStyle,
    /// Switch between one line and the whole list of lyrics.
    Taller,
    AllowLyrics,
    RetryLyrics,
    /// The progress bar; the pointer says where to.
    Scrub,
    /// Jump to a line of the lyrics.
    Line(usize),
    /// Lyrics without times go on, or back, by so many lines.
    Turn(i8),
    /// The correction of this song's lyrics, and the one for all songs. The pointer says
    /// how much.
    Later,
    Delay,
    FocusToggle,
    FocusReset,
    /// Another length, in minutes.
    FocusFor(u16),
    /// Another page of the notch.
    Tab(Tab),
    /// The volume of everything, and of one app. The pointer says how loud.
    Volume,
    AppVolume(usize),
    Mute,
    /// A file on the shelf.
    File(usize),
    ForgetFile(usize),
    ClearFiles,
    /// Puts something on the clipboard once more, pins it, opens the link in it, or lets
    /// go of it.
    CopyAgain(usize),
    PinClip(usize),
    OpenClip(usize),
    ForgetClip(usize),
    /// Only some of the copied things.
    Filter(Filter),
    /// Focus, break or stopwatch.
    Span(Span),
    WatchToggle,
    WatchReset,
    /// The keyboard goes into this field of the notch, and what is in it goes away.
    Type(Field),
    Untype(Field),
    /// The notch stays open.
    Hold,
    NotchSettings,
    /// One of the apps in the notch.
    Quick(usize),
    /// A picture of the whole screen, or of a part of it.
    Capture,
    CaptureArea,
    Microphone,
    KeepTexts,
    /// Tick a task, or take the tick away.
    Task(usize),
    ForgetTask(usize),
    ClearTasks,
    /// Open one of the shortcuts.
    Open(usize),
    NextPhoto,
    /// Open something in the dock, or put something in it.
    Dock(usize),
    DockAdd,
    /// Type or choose what a widget shows.
    Edit(Widget),
    /// Another page of the gallery.
    Page(Page),
    /// Another part of the page about music.
    Part(Part),
    /// Other widgets in the gallery, and the page with them.
    Group(Group),
    Widgets(Group),
    /// Another part of the settings, and other wallpapers.
    Section(Section),
    Shelf(Shelf),
    /// Look at a wallpaper without using it, and as large as possible.
    Look(Scene),
    Large,
    /// A step in the scene designer.
    Draft(Edit),
    /// A step on the canvas for compositions.
    Paint(Stroke),
    /// Another screen in the settings, and the designer for it.
    Screen(Option<u8>),
    Arrange(Option<u8>),
    /// Something that is also in the menu.
    Choose(Choice),
    /// The whole closed notch.
    OpenNotch,
}

impl Action {
    /// Whether it follows the pointer while the button is held.
    pub const fn slides(self) -> bool {
        matches!(self, Self::Volume | Self::AppVolume(_) | Self::Later | Self::Delay)
    }
}

#[derive(Default)]
pub struct Touch {
    pub pointer: Option<(f32, f32)>,
    pub pressed: Option<Action>,
    /// Filled while drawing. Later targets lie on top of earlier ones.
    pub targets: Vec<(Rect, Action)>,
}

impl Touch {
    pub fn hit(&self) -> Option<(Rect, Action)> {
        let (x, y) = self.pointer?;
        self.targets.iter().rev().find(|(rect, _)| rect.contains(x, y)).copied()
    }

    /// Registers a target and tells how it should look.
    pub fn target(&mut self, rect: Rect, action: Action) -> State {
        self.targets.push((rect, action));
        let on = |yes: bool| f32::from(u8::from(yes));
        let over = self.pointer.is_some_and(|(x, y)| rect.contains(x, y));
        State { hover: on(over), press: on(over && self.pressed == Some(action)), ..State::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_topmost_target_wins_and_press_needs_the_same_one() {
        let mut touch = Touch { pointer: Some((5.0, 5.0)), ..Default::default() };
        touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::OpenNotch);
        touch.target(Rect::new(4.0, 4.0, 4.0, 4.0), Action::Next);
        assert_eq!(touch.hit().map(|(_, a)| a), Some(Action::Next));
        touch.pressed = Some(Action::OpenNotch);
        assert_eq!(touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::OpenNotch).press, 1.0);
        assert_eq!(touch.target(Rect::new(0.0, 0.0, 10.0, 10.0), Action::Next).press, 0.0);
        touch.pointer = None;
        assert_eq!(touch.hit(), None);
    }
}
