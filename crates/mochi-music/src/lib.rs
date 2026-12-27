//! The thinking part of the music player. Everything here is pure, so it can be
//! tested without a song playing.

pub mod library;
pub mod lrc;
pub mod motion;
pub mod tapping;

pub use library::{Found, Track};
pub use lrc::{Line, Lyrics, Word};
pub use motion::{Pose, Style};
pub use tapping::Tapping;
