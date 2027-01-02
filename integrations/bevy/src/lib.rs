//! Games in Juke, compiled to native code, inside Bevy.
//!
//! `GamePlugin` runs a whole game that makes and destroys its own objects, and gives each of them an entity to draw. It
//! knows nothing about any one game. Everything goes through the C interface in c_api/include/juke.h.
//!
//! # Saving while the game runs
//!
//! What somebody saves gets into the running game, all files together, once nothing has changed in any of them for 50 milliseconds
//! ([`QUIET`]). Until then, the game goes on with what it has. Every change begins the wait anew. So saves that follow each other faster
//! are one change. And as long as a program writes one of the files all the time, nothing gets in, whatever else somebody edits. Only
//! those files count that the game still has after an edit. A game that is only starting does not wait.
//!
//! The wait is for programs that write a file in several steps. What is there in between can be a game as well, only without a field or
//! with other rules. What a running game loses to that does not come back with the rest.
//!
//! **It makes it unlikely that half of a file gets in, and does not rule it out.** Nobody can see whether a program has finished writing.
//! If it stops for longer in the middle of a file, the game gets what is there. So a program that makes Juke files should never write
//! into one that a game uses. It should write a new file next to it, and then give that one the name of the old one, with
//! `std::fs::rename` in Rust or `os.replace` in Python. Then nobody ever finds half of a file, however long it takes.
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
