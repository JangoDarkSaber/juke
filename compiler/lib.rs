//! Juke as one language, compiled to native code.
//!
//! `syntax` reads the text of a file, `files` puts several of them together, `identity` finds out what the program is
//! called, `check` gives every name a meaning and hands over the form in `ir`, which knows nothing about C. `facts` finds
//! out what is certain about it, `shortcuts` makes it faster where nobody can notice, `c` writes it as C, `toolchain` has it
//! compiled, and `world` runs it. The runtime that the compiled code needs is in ../runtime. docs/specification.md says
//! what all of it has to do.
pub mod c;
pub mod check;
pub mod facts;
pub mod files;
pub mod identity;
pub mod ir;
mod libraries;
pub mod names;
pub mod room;
pub mod shortcuts;
pub mod syntax;
pub mod toolchain;
mod world;
pub use files::Files;
pub use toolchain::Speed;
pub use world::*;
