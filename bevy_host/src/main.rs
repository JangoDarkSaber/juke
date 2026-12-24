//! Volley jump lab. Open game/player.vol in any editor, change it and save.
fn main() -> bevy::app::AppExit {
    lab::visuals::run("Volley jump lab", "player.vol", |path| volley_jump_lab::VolleyPlugin { path })
}
