//! Games in Juke, compiled to native code, inside Bevy.
//!
//! `JumpLabPlugin` is the plugin of history/bevy_host/, file for file: a host that was written for the reference runtime needs no
//! change at all, so its two files still use the names from when Juke was called Volley. `GamePlugin` is for whole games
//! that make and destroy their own objects.
#[path = "../../../history/bevy_host/src/ffi.rs"]
pub mod ffi;
mod game;
#[path = "../../../history/bevy_host/src/plugin.rs"]
mod jump_lab;
pub mod objects;
pub use ffi::Volley as Juke;
pub use game::*;
use juke_c as _;
pub use jump_lab::VolleyPlugin as JumpLabPlugin; // links the library; it offers no Rust interface
pub const BUILT_IN: &str = include_str!("../../../examples/player.jk");
