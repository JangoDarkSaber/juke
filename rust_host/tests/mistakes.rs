//! Ten easy mistakes, and when each language notices them. docs/comparison.md shows the same table.
use lua_jump_lab::world::{Reload, Sensed, World};
use volley_jump_lab::ffi::{self, Volley};

#[derive(Debug, PartialEq, Clone, Copy)]
enum Noticed {
    /// The save is refused and the game goes on with the last good version.
    WhenSaved,
    /// An error names the line, but only once somebody plays that part.
    WhenPlayed,
    /// The game goes on and does the wrong thing.
    Never,
}
use Noticed::*;

struct Mistake {
    what: &'static str,
    volley: (&'static str, &'static str, Noticed),
    lua: (&'static str, &'static str, Noticed),
}
const MISTAKES: [Mistake; 10] = [
    Mistake {
        what: "a missing bracket",
        volley: ("fn update(me", "fn update me", WhenSaved),
        lua: ("Player:update(input)", "Player:update input)", WhenSaved),
    },
    Mistake {
        what: "a misspelled setting",
        volley: ("p.tuning.jump_speed", "p.tuning.jump_sped", WhenSaved),
        lua: ("self.jump_speed", "self.jump_sped", WhenPlayed),
    },
    Mistake {
        what: "a misspelled variable",
        volley: ("!dir.is_zero()", "!dri.is_zero()", WhenSaved),
        lua: ("if can_jump and", "if can_jmp and", WhenPlayed),
    },
    Mistake {
        what: "a time where a speed belongs",
        volley: ("= 7.5mps", "= 7.5s", WhenSaved),
        lua: ("jump_speed = 7.5,", "jump_speed = 0.12,", Never),
    },
    Mistake {
        what: "text where a number belongs",
        volley: ("= 7.5mps", "= \"high\"", WhenSaved),
        lua: ("jump_speed = 7.5,", "jump_speed = \"high\",", WhenPlayed),
    },
    Mistake {
        what: "a speed used as a distance",
        volley: ("p.push += dir * (distance - previous)", "p.push += dir * speed", WhenSaved),
        lua: ("slide(direction * self.dash_distance", "slide(direction * self.run_speed", Never),
    },
    Mistake {
        what: "asking about the button and not whether it is pressed",
        volley: ("if input.jump.pressed {", "if input.jump {", WhenSaved),
        lua: ("if input.jump.pressed then", "if input.jump then", Never),
    },
    Mistake {
        what: "a missing argument",
        volley: ("dash(me, dir.normalized(), p.tuning.dash_speed)", "dash(me, p.tuning.dash_speed)", WhenSaved),
        lua: ("self:start(\"dash\", input.move:direction())", "self:start(\"dash\")", WhenPlayed),
    },
    Mistake {
        what: "a call to a function that does not exist",
        volley: ("me.replace(\"dash\", action)", "me.replace(\"dash\", dahs(me))", WhenSaved),
        lua: ("self:start(\"dash\",", "self:start(\"dahs\",", WhenPlayed),
    },
    Mistake {
        what: "a file with the wrong logic, such as a longer dash",
        volley: ("let duration = 0.15s", "let duration = 0.3s", Never),
        lua: ("dash_time = 0.15,", "dash_time = 0.3,", Never),
    },
];

fn edit(text: &str, (from, to, _): (&str, &str, Noticed)) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}
/// Jumps and dashes for two seconds.
fn script(tick: u32) -> (f32, bool, bool) {
    (1.0, tick % 60 == 5, tick % 40 == 10)
}

fn volley(text: &str) -> Noticed {
    let mut v = Volley::new(volley_jump_lab::BUILT_IN, 60, 64).unwrap();
    let ada = v.spawn("Player", "Ada", 0).unwrap();
    if v.reload(text).is_err() {
        return WhenSaved;
    }
    let mut height = 0.0;
    for tick in 0..120 {
        let (x, jump, dash) = script(tick);
        let flags = [(jump, ffi::JUMP), (dash, ffi::DASH), (height <= 0.0, ffi::ON_GROUND)];
        let flags = flags.iter().filter(|f| f.0).map(|f| f.1).sum();
        let moves = v.tick(&[ffi::Input { object: ada, move_x: x, move_y: 0.0, flags }]).unwrap();
        height = (height + moves.iter().map(|m| m.dy).sum::<f32>()).max(0.0);
    }
    if v.messages().is_empty() { Never } else { WhenPlayed }
}
fn lua(text: &str) -> Noticed {
    let mut w = World::new(lua_jump_lab::BUILT_IN, 60).unwrap();
    let ada = w.spawn("Player", "Ada").unwrap();
    if let Reload::Refused(_) = w.load(text) {
        return WhenSaved;
    }
    let mut height = 0f32;
    for tick in 0..120 {
        let (x, jump, dash) = script(tick);
        w.sense(ada, Sensed { position: [0.0, height, 0.0], on_ground: height <= 0.0 });
        w.step(x, 0.0, jump, dash).unwrap();
        height = (height + w.moved(ada).unwrap()[1]).max(0.0);
    }
    if w.messages().is_empty() { Never } else { WhenPlayed }
}

#[test]
fn each_mistake_is_noticed_when_the_table_says() {
    for m in MISTAKES {
        assert_eq!(volley(&edit(volley_jump_lab::BUILT_IN, m.volley)), m.volley.2, "Volley: {}", m.what);
        assert_eq!(lua(&edit(lua_jump_lab::BUILT_IN, m.lua)), m.lua.2, "Lua: {}", m.what);
    }
}
