//! The jump lab with native Juke. Open game/player.jk in any editor, change it and save.
fn main() -> bevy::app::AppExit {
    lab::visuals::run("Juke jump lab, native", "player.jk", |path| juke_bevy::JumpLabPlugin { path })
}
