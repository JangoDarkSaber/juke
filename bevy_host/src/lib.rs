//! The jump lab with its gameplay written in Volley. Bevy reaches Volley only through runtime/include/volley.h.
pub mod ffi;
mod plugin;
pub use plugin::{BUILT_IN, VolleyPlugin};
