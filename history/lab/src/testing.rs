//! Plays the lab without a window, for tests. Both versions run the same scripts.
use crate::*;
use bevy::time::TimeUpdateStrategy;
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Game {
    pub app: App,
    pub path: PathBuf,
    pub ada: Entity,
    pub bo: Entity,
    saves: Vec<Saved>,
}
static GAMES: AtomicU32 = AtomicU32::new(0);
impl Game {
    /// `source` is the starting text of the game file. Every update runs exactly one tick.
    pub fn new<P: Plugin>(hz: u32, source: &str, gameplay: impl FnOnce(PathBuf) -> P) -> Game {
        let path =
            std::env::temp_dir().join(format!("lab-{}-{}", std::process::id(), GAMES.fetch_add(1, Ordering::Relaxed)));
        fs::write(&path, source).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, LabPlugin { hz }, gameplay(path.clone())))
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        let [ada, bo] = PLAYERS.map(|p| app.world_mut().spawn(p).id());
        app.update();
        Game { app, path, ada, bo, saves: vec![] }
    }
    /// One frame. Presses last for one tick.
    pub fn press(&mut self, x: f32, jump: bool, dash: bool) {
        let mut c = self.app.world_mut().resource_mut::<Controls>();
        c.direction.x = x;
        c.jump |= jump;
        c.dash |= dash;
        self.app.update();
        self.saves.extend(self.app.world_mut().resource_mut::<Messages<Saved>>().drain()); // Bevy keeps messages for two frames only
    }
    pub fn wait(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.press(0.0, false, false)
        }
    }
    pub fn at(&self, e: Entity) -> Vec3 {
        self.app.world().get::<Body>(e).unwrap().pos
    }
    /// How high Ada and Bo go in one jump.
    pub fn jump(&mut self) -> (f32, f32) {
        let mut top = (0f32, 0f32);
        for i in 0..400 {
            self.press(0.0, i == 2, false);
            top = (top.0.max(self.at(self.ada).y), top.1.max(self.at(self.bo).y))
        }
        top
    }
    pub fn save(&mut self, text: &str) {
        std::thread::sleep(std::time::Duration::from_millis(15));
        fs::write(&self.path, text).unwrap()
    }
    pub fn saved_so_far(&self) -> usize {
        self.saves.len()
    }
    pub fn saved(&mut self) -> Vec<Saved> {
        std::mem::take(&mut self.saves)
    }
    pub fn ticks_per_frame(&mut self, n: u32) {
        self.app.insert_resource(TimeUpdateStrategy::FixedTimesteps(n));
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
