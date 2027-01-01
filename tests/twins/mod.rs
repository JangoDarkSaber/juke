//! A game that runs, and the same once more, which nobody edits. If an edit is turned down, or if it is the same program, nobody can
//! tell the two apart.
#![allow(dead_code)] // not every test needs all of it
use juke::{Files, Options, World};

pub fn world(f: &Files) -> World {
    World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
}
pub fn told(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
pub struct Both {
    pub w: World,
    pub twin: World,
}
impl Both {
    /// With one of each kind, all of them busy already.
    pub fn new(f: &Files, kinds: &[&str]) -> Both {
        let [w, twin] = [(); 2].map(|_| {
            let mut w = world(f);
            kinds.iter().for_each(|k| _ = w.spawn(k, k, 0).unwrap());
            w
        });
        let mut both = Both { w, twin };
        both.go_on(5);
        both
    }
    /// Nobody can tell which of the two has been edited.
    pub fn go_on(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let [a, b] = [&mut self.w, &mut self.twin].map(|w| {
                assert!(w.tick(&[]));
                (w.hash(), w.events(), told(w))
            });
            assert_eq!(a, b)
        }
    }
    /// This edit is turned down, and the game goes on as if there had been none.
    pub fn refuses(&mut self, f: &Files, field: &str, message: &str) {
        let kept = |w: &World| (w.kept().versions, w.kept().kinds, w.kept().texts);
        let before = kept(&self.w);
        // the second time, it does not have to be compiled any more
        for _ in 0..2 {
            let why = self.w.reload(f).expect_err(message);
            assert!(!why.code, "{why:?}");
            assert_eq!((&format!("{}:{}: {}", why.file, why.line, why.message)[..], &why.field[..]), (message, field));
            assert_eq!(kept(&self.w), before, "{message}")
        }
        self.go_on(12)
    }
    /// Both get this edit, so there is still nothing to tell them apart.
    pub fn both_take(&mut self, f: &Files) {
        for w in [&mut self.w, &mut self.twin] {
            w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"))
        }
        self.go_on(5)
    }
    /// This is the same program, so what runs goes on in the new code.
    pub fn goes_on_in(&mut self, f: &Files) {
        self.w.reload(f).unwrap_or_else(|e| panic!("{e:?}\n{f:?}"));
        assert_eq!(self.w.kept().versions, 1, "something still runs in the old code: {f:?}");
        self.go_on(12)
    }
}
