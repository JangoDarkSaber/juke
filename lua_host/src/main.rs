//! Lua jump lab. Open game/player.lua in any editor, change it and save.
fn main() -> bevy::app::AppExit {
    lab::visuals::run("Lua jump lab", "player.lua", |path| lua_jump_lab::LuaPlugin { path })
}
