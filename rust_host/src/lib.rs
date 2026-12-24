//! The jump lab with its gameplay written in plain Rust and Bevy.
mod gameplay;
mod tuning;
use bevy::prelude::*;
use std::path::PathBuf;

pub use tuning::BUILT_IN;

pub struct RustPlugin {
    pub path: PathBuf,
}
impl Plugin for RustPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((tuning::TuningPlugin { path: self.path.clone() }, gameplay::plugin));
    }
}
