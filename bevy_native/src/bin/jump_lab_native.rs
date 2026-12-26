//! The jump lab with native Volley. Open game/player.volley in any editor, change it and save.
fn main() -> bevy::app::AppExit {
    lab::visuals::run("Volley jump lab, native", "player.volley", |path| volley_bevy_native::JumpLabPlugin { path })
}
