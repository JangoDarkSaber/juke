//! Games in Volley as one language, compiled to native code, inside Bevy.
//!
//! `jump_lab` is the plugin of bevy_host/, file for file: a host that was written for the reference runtime needs no
//! change at all. `game` is for whole games that make and destroy their own objects.
#[path = "../../bevy_host/src/ffi.rs"]
pub mod ffi;
mod game;
pub mod gems;
#[path = "../../bevy_host/src/plugin.rs"]
mod jump_lab;
pub mod objects;
pub use game::*;
pub use jump_lab::VolleyPlugin as JumpLabPlugin;
use volley_native_c as _; // links the library; it offers no Rust interface
pub const BUILT_IN: &str = include_str!("../../game/player.volley");
