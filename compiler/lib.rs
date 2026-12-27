//! Juke as one language, compiled to native code.
//!
//! `syntax` reads the text, `check` gives every name a meaning and hands over the form in `ir`, which knows nothing
//! about C. `shortcuts` makes that form faster where nobody can notice, `c` writes it as C, `toolchain` has it compiled,
//! and `world` runs it. The runtime that the compiled code needs is in ../runtime. docs/specification.md says what all of
//! it has to do.
pub mod c;
pub mod check;
pub mod ir;
pub mod shortcuts;
pub mod syntax;
pub mod toolchain;
mod world;
pub use toolchain::Speed;
pub use world::*;
