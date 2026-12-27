//! The thinking part of the music player. Everything here is pure, so it can be
//! tested without a song playing.

pub mod clock;
pub mod library;
pub mod lrc;
pub mod motion;
pub mod sheet;

pub use clock::{Clock, Report, Trust};
pub use library::{Found, Track};
pub use lrc::{Line, Lyrics, Sync, Word};
pub use motion::{Pose, Style};
pub use sheet::Sheet;
