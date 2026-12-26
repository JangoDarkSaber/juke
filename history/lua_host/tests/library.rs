//! What the gameplay library promises, one rule at a time. The door and the guard are the ones from the reading test.
use lua_jump_lab::world::{Reload, Sensed, World};
use mlua::{FromLua, Function};

const LIFT: &str = r#"
local Lift = define("Lift", { height = 3, travel_time = 1 })
function Lift:created()
    self.trips = 0
    self:loop("patrol")
end
function Lift:patrol()
    self.trips = self.trips + 1
    self.body:move_to(vec(0, self.height, 0), self.travel_time)
    sleep(0.5)
    self.body:move_to(vec(0, 0, 0), self.travel_time)
    sleep(0.5)
end
"#;
const DOOR: &str = r#"
local Switch = define("Switch")
local Door = define("Door")

function Switch:created()
    self.door = nil
end

function Switch:touched(player)
    if exists(self.door) then
        self.door:start("open")
    end
end

function Door:created()
    self.open_position = vec(0, 3, 0)
    self.closed_position = vec(0, 0, 0)
end

function Door:open()
    self.body:move_to(self.open_position, 1)
    sleep(3)
    self.body:move_to(self.closed_position, 1)
end
"#;
const GUARD: &str = r#"
local Player = define("Player")
function Player:created() self.health = 100 end

local Guard = define("Guard", { wind_up = 1, damage = 10 })
function Guard:created() self.eyes_glow = false end
function Guard:attack(player)
    self.eyes_glow = true
    on_stop(function() self.eyes_glow = false end)
    sleep(self.wind_up)
    player.health = player.health - self.damage
end
"#;

struct Play {
    w: World,
    at: Vec<[f32; 3]>,
}
impl Play {
    fn new(source: &str) -> Play {
        Play { w: World::new(source, 60).unwrap_or_else(|e| panic!("{e:?}")), at: vec![] }
    }
    fn add(&mut self, class: &str, name: &str) -> usize {
        self.at.push([0.0; 3]);
        self.w.spawn(class, name).unwrap()
    }
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            for (id, at) in self.at.iter().enumerate() {
                self.w.sense(id, Sensed { position: *at, on_ground: false });
            }
            self.w.step(0.0, 0.0, false, false).unwrap();
            for (id, at) in self.at.iter_mut().enumerate() {
                let by = self.w.moved(id).unwrap_or_default();
                *at = [at[0] + by[0], at[1] + by[1], at[2] + by[2]];
            }
        }
    }
    fn get<T: FromLua>(&self, id: usize, name: &str) -> T {
        self.w.object(id).unwrap().get(name).unwrap()
    }
    fn set(&self, id: usize, name: &str, value: impl mlua::IntoLua) {
        self.w.object(id).unwrap().set(name, value).unwrap();
    }
    fn start(&self, id: usize, name: &str, with: Option<usize>) {
        let object = self.w.object(id).unwrap();
        object.get::<Function>("start").unwrap().call::<()>((object, name, with.map(|w| self.w.object(w)))).unwrap();
    }
    fn live(&mut self, source: &str) {
        match self.w.load(source) {
            Reload::Live(_) => {}
            Reload::Waiting(why) => panic!("waiting: {why}"),
            Reload::Refused(why) => panic!("refused: {why:?}"),
        }
    }
    fn refused(&mut self, source: &str) -> (u32, String) {
        match self.w.load(source) {
            Reload::Refused(why) => (why.line, why.message),
            _ => panic!("accepted"),
        }
    }
    fn said(&mut self) -> String {
        self.w.messages().into_iter().map(|m| m.1).collect::<Vec<_>>().join("\n")
    }
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn the_door_opens_waits_and_closes_and_a_second_step_starts_it_over() {
    let mut p = Play::new(DOOR);
    let (switch, door) = (p.add("Switch", "Switch"), p.add("Door", "Door"));
    p.set(switch, "door", p.w.object(door).unwrap());
    let touch = |p: &Play| {
        let s = p.w.object(switch).unwrap();
        s.get::<Function>("touched").unwrap().call::<()>(s).unwrap()
    };
    touch(&p);
    p.run(180);
    assert!(near(p.at[door][1], 3.0));
    touch(&p);
    p.run(235);
    assert!(near(p.at[door][1], 3.0), "it closed as if the second step had not happened");
    p.run(65);
    assert!(near(p.at[door][1], 0.0));
    p.w.remove(door);
    touch(&p);
    p.run(1);
    assert_eq!(p.said(), "");
}

#[test]
fn an_attack_stops_when_either_side_is_gone_and_tidies_up() {
    #[derive(PartialEq)]
    enum Leaves {
        Nobody,
        Guard,
        Player,
    }
    for leaves in [Leaves::Nobody, Leaves::Guard, Leaves::Player] {
        let mut p = Play::new(GUARD);
        let (guard, player) = (p.add("Guard", "Guard"), p.add("Player", "Ada"));
        p.start(guard, "attack", Some(player));
        p.run(30);
        assert!(p.get::<bool>(guard, "eyes_glow"));
        match leaves {
            Leaves::Nobody => {}
            Leaves::Guard => p.w.remove(guard),
            Leaves::Player => p.w.remove(player),
        }
        p.run(60);
        if leaves != Leaves::Guard {
            assert!(!p.get::<bool>(guard, "eyes_glow"));
        }
        if leaves != Leaves::Player {
            assert_eq!(p.get::<i32>(player, "health"), if leaves == Leaves::Nobody { 90 } else { 100 });
        } else {
            assert!(p.w.history().contains("attack on Guard stopped: Ada is gone"), "{}", p.w.history());
        }
        assert_eq!(p.said(), "");
    }
}

#[test]
fn an_effect_that_is_waiting_happens_once_when_the_code_changes() {
    let mut p = Play::new(GUARD);
    let (guard, player) = (p.add("Guard", "Guard"), p.add("Player", "Ada"));
    p.start(guard, "attack", Some(player));
    for i in 0..5 {
        p.run(10);
        p.live(&GUARD.replace("wind_up = 1", &format!("wind_up = 1.{i}")));
    }
    p.run(120);
    assert_eq!(p.get::<i32>(player, "health"), 90);
}

#[test]
fn a_loop_takes_in_an_edit_at_its_next_round_without_a_jump() {
    let mut p = Play::new(LIFT);
    let lift = p.add("Lift", "Lift");
    p.run(30);
    let before = p.at[lift][1];
    p.live(&LIFT.replace("sleep(0.5)", "sleep(0.1)").replace("height = 3", "height = 4"));
    p.run(1);
    assert!((p.at[lift][1] - before).abs() < 0.06, "it jumped");
    p.run(150); // the rest of the old round
    assert_eq!(p.get::<i32>(lift, "trips"), 2);
    p.run(132); // a round of the new one
    assert_eq!(p.get::<i32>(lift, "trips"), 3);
    assert_eq!(p.said(), "");
}

#[test]
fn a_change_that_running_code_could_trip_over_waits_and_a_loop_lets_it_in() {
    let mut p = Play::new(LIFT);
    let lift = p.add("Lift", "Lift");
    p.run(30);
    let without = LIFT.replace("self.trips = 0", "self.count = 0").replace("self.trips = self.trips + 1", "");
    let mut waited = 0;
    while let Reload::Waiting(why) = p.w.load(&without) {
        assert!(why.contains("Lift.trips") && why.contains("patrol"), "{why}");
        p.run(1);
        waited += 1;
        assert!(waited < 200, "it waits for ever");
    }
    assert!((150..=152).contains(&waited), "{waited}"); // to the end of this round
    assert_eq!(p.get::<i32>(lift, "count"), 0);
    p.run(200);
    assert_eq!(p.said(), "");
}

#[test]
fn a_loop_between_two_rounds_can_be_removed_or_lose_its_owner() {
    let removed = LIFT.replace("    self:loop(\"patrol\")\n", "").replace("Lift:patrol()", "Lift:ride()");
    for owner_leaves in [false, true] {
        let mut p = Play::new(LIFT);
        let lift = p.add("Lift", "Lift");
        p.run(30);
        // hold a save back until the round has ended, without letting it in
        while let Reload::Waiting(_) = p.w.load(&removed) {
            p.run(1);
            if owner_leaves && p.at[lift][1] == 0.0 {
                p.run(40);
                p.w.remove(lift);
            }
        }
        p.run(100);
        assert_eq!(p.said(), "");
        if !owner_leaves {
            assert!(p.w.history().contains("patrol on Lift stopped: an edit removed it"), "{}", p.w.history());
        }
    }
}

#[test]
fn code_that_never_ends_is_pointed_out_after_an_edit() {
    let endless = LIFT
        .replace("self:loop(", "self:start(")
        .replace("    self.trips = self.trips + 1\n", "    while true do self.trips = self.trips + 1 sleep(0.1) end\n");
    let endless = endless.split("    self.body:move_to(vec(0, self.height").next().unwrap().to_string() + "end\n";
    let mut p = Play::new(&endless);
    p.add("Lift", "Lift");
    p.run(30);
    p.live(&endless.replace("sleep(0.1)", "sleep(0.2)"));
    p.run(330);
    assert!(p.said().contains("patrol on Lift is still running the code from before the edit"));
}

#[test]
fn a_value_that_changes_its_kind_starts_over_and_says_so() {
    let mut p = Play::new(GUARD);
    let player = p.add("Player", "Ada");
    p.set(player, "health", 55);
    p.live(&GUARD.replace("self.health = 100", "self.health = \"fine\""));
    assert_eq!(p.get::<String>(player, "health"), "fine");
    assert_eq!(p.said(), "Player.health is now a string and starts over");
}

#[test]
fn a_new_name_keeps_the_value_if_the_file_says_so() {
    let renamed = |more: &str| {
        GUARD
            .replace("define(\"Player\")", &format!("define(\"Player\", {{}}, {{ renamed = {{ {more} }} }})"))
            .replace("self.health = 100", "self.life = 100")
            .replace("player.health", "player.life")
    };
    let mut p = Play::new(GUARD);
    let player = p.add("Player", "Ada");
    p.set(player, "health", 55);
    assert!(p.refused(&renamed("health = \"lief\"")).1.contains("Player does not have it"));
    let text = renamed("health = \"life\"").replace("self.life = 100", "self.life = \"100\"");
    assert_eq!(p.refused(&text).1, "Player.health is a number, so it cannot become life, which is a string");
    p.live(&renamed("health = \"life\""));
    assert_eq!(p.get::<i32>(player, "life"), 55);
}

#[test]
fn values_the_game_changed_at_the_top_of_the_file_are_kept() {
    let source = "local rounds, UP, best = 0, 2, {}\nlocal function add() rounds = rounds + UP end\n\
        local Player = define(\"Player\")\nfunction Player:created() self.seen, self.first = 0, 0 end\n\
        function Player:update()\n    add()\n    best.first = best.first or rounds\n\
        self.seen, self.first = rounds, best.first\nend";
    let mut p = Play::new(source);
    let player = p.add("Player", "Ada");
    p.run(3);
    p.live(&source.replace("0, 2,", "0, 10,"));
    p.run(1);
    assert_eq!(p.get::<i32>(player, "seen"), 16); // the count is kept, and the edited step is used
    assert_eq!(p.get::<i32>(player, "first"), 2); // so is what was put in the table
    p.live(&source.replace("rounds", "turns"));
    assert!(p.said().contains("rounds had changed while playing, and its value is lost"));
}

#[test]
fn mistakes_name_the_line() {
    let mut p = Play::new(GUARD);
    let (player, guard) = (p.add("Player", "Ada"), p.add("Guard", "Guard"));
    let (line, why) =
        p.refused(&GUARD.replace("self.eyes_glow = false end\nfunction", "self.eyes_glow = end\nfunction"));
    assert!(line == 6 && why.contains("unexpected symbol"), "{line} {why}");
    let (line, why) = p.refused(&GUARD.replace("{ wind_up", "{ reach = metres, wind_up"));
    assert_eq!((line, &why[..]), (5, "metres is not defined"));
    let (line, why) = p.refused(&GUARD.replace("{ wind_up", "{ places = {}, wind_up"));
    assert!(line == 5 && why.contains("shared by every Guard"), "{line} {why}");
    let (_, why) = p.refused(&GUARD.replace("define(\"Player\")", "define(\"Hero\")"));
    assert_eq!(why, "Player is still used by objects in the level");

    // the rest are only found when the line runs
    for (wrong, why) in [
        ("self.eyes_glwo = true", "Guard has no eyes_glwo. Give it a starting value in Guard:created()"),
        ("self.eyes_glow = self.eyes_glwo", "Guard has no eyes_glwo"),
        ("sleeep(1)", "sleeep is not defined"),
        ("eyes = true", "eyes is not defined. Write \"local\" in front to make it"),
        ("self:start(\"atack\")", "Guard has no function called atack"),
        ("while true do end", "this ran too long and was stopped"),
    ] {
        p.live(&GUARD.replace("self.eyes_glow = true", wrong));
        p.start(guard, "attack", Some(player));
        let said = p.said();
        assert!(said.starts_with(&format!("player.lua:8: {why}")), "{said}");
    }
}

#[test]
fn the_same_fault_in_every_tick_is_reported_once_after_each_save() {
    let source = "local A = define(\"A\")\nfunction A:update() self:jmup() end\n";
    let mut p = Play::new(source);
    p.add("A", "Ada");
    p.run(100);
    assert_eq!(p.w.messages().len(), 1);
    p.live(&format!("{source}\n"));
    p.run(100);
    assert_eq!(p.w.messages().len(), 1);
}

#[test]
fn a_save_reaches_thousands_of_objects() {
    let mut p = Play::new(GUARD);
    let all: Vec<usize> = (0..20_000).map(|_| p.add("Player", "Ada")).collect();
    p.live(&GUARD.replace("self.health = 100", "self.health = 100 self.armor = 5"));
    p.run(1);
    assert!(all.iter().all(|id| p.get::<i32>(*id, "armor") == 5));
    assert_eq!(p.said(), "");
}

#[test]
fn an_object_that_is_gone_gives_a_clear_error() {
    let source = "local A = define(\"A\")\nfunction A:created() self.other = nil end\n\
        function A:update() if self.other then log(self.other.body) end end";
    let mut p = Play::new(source);
    let (a, b) = (p.add("A", "Ada"), p.add("A", "Bo"));
    p.set(a, "other", p.w.object(b).unwrap());
    p.w.remove(b);
    p.run(1);
    assert!(p.said().starts_with("player.lua:3: Bo is gone. Check exists() first"));
}

#[test]
fn an_endless_file_is_refused_and_the_game_goes_on() {
    let mut p = Play::new(LIFT);
    let lift = p.add("Lift", "Lift");
    let (line, why) = p.refused(&format!("while true do end\n{LIFT}"));
    assert_eq!((line, &why[..]), (1, "this ran too long and was stopped"));
    p.run(60);
    assert!(near(p.at[lift][1], 3.0));
}

#[test]
fn tidying_up_cannot_wait_or_start_anything() {
    let source = |tidy: &str| {
        format!(
            r#"
local Guard = define("Guard")
function Guard:created() self.rounds, self.other_done, self.tidied = 0, false, false end
function Guard:patrol()
    on_stop(function() {tidy} end)
    while true do self.rounds = self.rounds + 1 sleep(0.1) end
end
function Guard:other()
    self:stop("patrol")
    self.other_done = true
end
function Guard:stop_itself()
    self:stop("stop_itself")
    on_stop(function() self.tidied = true end)
end
"#
        )
    };
    // Starting the same function again used to leave one more of them running each time
    let mut p = Play::new(&source("self:start(\"patrol\")"));
    let guard = p.add("Guard", "Guard");
    for _ in 0..5 {
        p.start(guard, "patrol", None);
    }
    p.run(1);
    let before: u32 = p.get(guard, "rounds");
    p.run(6);
    assert_eq!(p.get::<u32>(guard, "rounds") - before, 1);
    assert!(p.said().contains("on_stop is for tidying up, so it cannot start patrol"));

    // Waiting used to pause whichever function had caused the stop
    for slow in ["sleep(5)", "self.body:move_to(vec(), 5)", "self.body:slide(vec(1), 5)"] {
        let mut p = Play::new(&source(slow));
        let guard = p.add("Guard", "Guard");
        p.start(guard, "patrol", None);
        p.run(1);
        p.start(guard, "other", None);
        p.run(1);
        assert!(p.get::<bool>(guard, "other_done"), "{slow}");
        assert!(p.said().contains("only works in a function that was started"), "{slow}");
    }

    let mut p = Play::new(&source(""));
    let guard = p.add("Guard", "Guard");
    p.start(guard, "stop_itself", None);
    assert!(p.get::<bool>(guard, "tidied"));
}
