//! The jump lab with its gameplay written in Volley. Bevy reaches Volley only through runtime/include/volley.h.
pub mod ffi;
mod plugin;
pub use plugin::VolleyPlugin;
use volley_runtime as _; // links the library; it offers no Rust interface
pub const BUILT_IN: &str = include_str!("../../game/player.vol");
