//! The jump lab with native Juke. Open examples/player.jk in any editor, change it and save.
fn main() -> bevy::app::AppExit {
    lab::visuals::run("Juke jump lab, native", "../../examples/player.jk", |path| jump_lab_native::JumpLabPlugin {
        path,
    })
}
