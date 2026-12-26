//! The jump lab with Juke. A host that was written for the reference runtime needs no change at all, so these are the
//! files of bevy_host/, one for one. They still use the names from when Juke was called Volley.
#[path = "../../bevy_host/src/ffi.rs"]
pub mod ffi;
#[path = "../../bevy_host/src/plugin.rs"]
mod jump_lab;
pub use ffi::Volley as Juke;
use juke_c as _; // links the library; it offers no Rust interface
pub use jump_lab::VolleyPlugin as JumpLabPlugin;
pub const BUILT_IN: &str = include_str!("../../../examples/player.jk");
