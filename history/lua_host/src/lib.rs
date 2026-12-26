//! The jump lab with its gameplay written in Lua. The gameplay library is in gameplay.lua.
mod plugin;
pub mod world;
pub use plugin::{BUILT_IN, LuaPlugin};
