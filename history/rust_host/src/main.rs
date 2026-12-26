//! Rust jump lab. Open game/player.ron in any editor, change a number and save.
//! To change src/gameplay.rs while it runs: dx serve --hot-patch -p rust_jump_lab --features hot
//!
//! The modules are included here as well as in lib.rs because hot patching only reaches code in the program itself.
mod gameplay;
mod tuning;
use bevy::prelude::*;

fn main() -> AppExit {
    lab::visuals::run("Rust jump lab", "player.ron", |path| {
        move |app: &mut App| {
            app.add_plugins((tuning::TuningPlugin { path: path.clone() }, gameplay::plugin));
        }
    })
}
