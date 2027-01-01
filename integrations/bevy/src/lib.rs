//! Games in Juke, compiled to native code, inside Bevy.
//!
//! `GamePlugin` runs a whole game that makes and destroys its own objects, and gives each of them an entity to draw. It
//! knows nothing about any one game. Everything goes through the C interface in c_api/include/juke.h.
pub mod ffi;
mod files;
mod game;
mod host;
pub mod objects;
mod stamp;
pub use ffi::Juke;
pub use files::*;
pub use game::*;
pub use host::*;
use juke_c as _; // links the library; it offers no Rust interface
