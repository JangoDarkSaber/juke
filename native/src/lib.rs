//! Volley as one language, compiled to native code.
//!
//! `syntax` reads the text, `check` gives every name a meaning and hands over the form in `ir`, which knows nothing
//! about C. `c` writes that as C, `toolchain` has it compiled, and `world` runs it. The runtime that the compiled code
//! needs is in rt/. All of it is held against the reference runtime in ../runtime.
pub mod c;
pub mod check;
pub mod ir;
pub mod syntax;
pub mod toolchain;
mod world;
pub use toolchain::Speed;
pub use world::*;
