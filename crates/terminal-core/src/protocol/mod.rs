//! Shell-integration protocol markers and streaming OSC tap.

pub mod markers;
pub mod osc_tap;

pub use markers::{OscMarker, PrivateOscEvent};
pub use osc_tap::{OscTap, TapOutput};
