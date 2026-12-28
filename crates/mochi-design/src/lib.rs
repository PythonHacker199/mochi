//! MOCHI Design: the visual language of MOCHI as data and pure functions.
//!
//! This crate knows nothing about windows, GPUs or drawing APIs. A renderer asks
//! it "what does a hovered primary button look like?" and draws the answer, so
//! the look stays the same whichever UI framework MOCHI ends up using.
//!
//! Start with [`Preferences`] and call [`Preferences::resolve`] to get a [`Design`].

pub mod color;
pub mod components;
pub mod icons;
pub mod mascot;
pub mod prefs;
pub mod shape;
pub mod theme;
pub mod tokens;
pub mod wordmark;

pub use color::Color;
pub use prefs::{Design, IconStyle, Material, Preferences};
pub use theme::{Theme, ThemeError, ThemeId};
