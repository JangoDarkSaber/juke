//! Games in several files: a game stays the same when it is divided, a file knows what it names, the main file decides the
//! order, and every message says which file it means.
use juke::{
    Event, Files, Link, Options, Refusal, Value, World, c,
    check::check,
    files::uses,
    ir,
    syntax::{Error, Top},
};

mod divide;
use divide::*;

const ALL: [(&str, &str); 8] = [
    ("the jump lab", include_str!("../examples/player.jk")),
    ("gems", include_str!("../examples/gems/gems.jk")),
    ("replay", include_str!("replay.jk")),
    ("crowd", include_str!("../benchmarks/gameplay/crowd.jk")),
    ("guards", include_str!("../benchmarks/gameplay/guards.jk")),
    ("sparks", include_str!("../benchmarks/gameplay/sparks.jk")),
    ("painter", include_str!("../benchmarks/sprites/painter.jk")),
    ("three", THREE),
];
/// Everything that can name an object or a part.
const THREE: &str = "part Health {
    left = 100
    function hurt(by: number) { left -= by }
}
object Arena {
    wolves: list of Wolf
    on update {
        if wolves.count < 3 { wolves.add(make Wolf(size: 2)) }
        for each w in all(Wolf) { w.health.hurt(1) }
    }
}
object Hero {
    health: Health
    body: Body(radius: 1m)
    on update { }
}
part Mark { worth = 1 }
object Wolf {
    tuning { size = 1 }
    health: Health
    target: Hero?
    marks: list of Mark
    body: Body(radius: 1m)
    on update {
        if marks.count == 0 { marks.add(Mark(worth: size)) }
        for each h in all(Hero) { chase(h) }
    }
    on touch(h: Hero) { h.health.hurt(1) }
    function chase(h: Hero) { target = h }
    task rest(near: Hero) { wait 1s }
}
";

fn files(all: &[(&str, &str)]) -> Files {
    Files(all.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}
fn wrong(all: &[(&str, &str)]) -> String {
    let Error { file, at, message } = check(&files(all)).expect_err(all[0].1);
    format!("{file}:{}:{}: {message}", at.line, at.col)
}
/// Everything about a program that decides what becomes of it, with the text of each line instead of its number.
fn all_of(f: &Files, p: &ir::Program) -> String {
    let ir::Program { kinds, funs, texts, rows, vectors, names_parts, at_once, id, lines, names: _ } = p;
    let form = format!("{:?}", (kinds, funs, texts, rows, vectors, names_parts, at_once, id));
    let mut parts = form.split("line: ");
    let mut out = parts.next().unwrap().to_string();
    for part in parts {
        let (n, rest) = part.split_at(part.find(|c: char| !c.is_ascii_digit()).unwrap());
        let (file, line) = lines.find(n.parse().unwrap());
        let text = &f.0.iter().find(|t| t.0 == file).unwrap().1;
        out += &format!("line: {:?}{rest}", if line == 0 { "" } else { text.lines().nth(line as usize - 1).unwrap() })
    }
    out
}
/// The text of every line that the C names for a debugger, one after the other.
fn for_a_debugger(f: &Files, p: &ir::Program) -> Vec<String> {
    let c = c::write(p, "");
    let named = c.lines().filter_map(|l| l.strip_prefix("#line ")?.split_once(' ')).filter(|n| n.1 != "\"juke\"");
    let text = |(n, file): (&str, &str)| {
        let file = f.0.iter().find(|t| t.0 == file.trim_matches('"')).unwrap();
        file.1.lines().nth(n.parse::<usize>().unwrap() - 1).unwrap().to_string()
    };
    named.map(text).collect()
}

/// However a game is divided, everything about it stays the same: its number, its order, all of its code, and to which text a
/// line leads, for messages and for a debugger.
#[test]
fn a_divided_game_is_the_same_game() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let (mut most, mut last) = (0, 0);
    for (name, src) in ALL {
        let one = files(&[("game.jk", src)]);
        let one = (check(&one).unwrap(), one);
        assert_eq!(one.0.id, check(src).unwrap().id);
        for i in 0..25 {
            let f = divided(src, &mut rng);
            let p = check(&f).unwrap();
            assert_eq!(p.id, one.0.id, "{name}, {i}: {f:?}");
            assert_eq!(all_of(&f, &p), all_of(&one.1, &one.0), "{name}, {i}: {f:?}");
            assert_eq!(for_a_debugger(&f, &p), for_a_debugger(&one.1, &one.0), "{name}, {i}: {f:?}");
            most = most.max(p.lines.0.len());
            last += f.0[0].1.contains(NOT_NAMED) as u32
        }
    }
    assert!(
        most == 8 && last > 20,
        "{most} files at most, and {last} games in which the main file does not name all of them"
    )
}

/// The same text with another word in the place of this one.
fn word(text: &str, from: &str, to: &str) -> String {
    let is = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let parts = text.split_inclusive(|c| !is(c)).map(|p| match p.trim_end_matches(|c| !is(c)) {
        w if w == from => to.to_string() + &p[w.len()..],
        _ => p.to_string(),
    });
    parts.collect()
}
/// The same game once more, but now things in different files have the same name. Every other file calls them what they were
/// called before, so nothing else has to change. Gives back who they were, or nothing if there is just one.
fn with_one_name(f: &Files, rng: &mut Rng) -> Option<(Files, Vec<(bool, String)>)> {
    let mut chosen: Vec<(usize, bool, String)> = vec![];
    for (i, (file, text)) in f.0.iter().enumerate().skip(1) {
        let is_named =
            f.0[0].1.lines().any(|l| Some(l) == file.strip_suffix(".jk").map(|n| format!("use {n}")).as_deref());
        let all = things(text).into_iter().filter_map(|t| {
            let first = t.lines().find(|l| l.starts_with("object ") || l.starts_with("part "))?;
            let (is_object, name) = (first.starts_with("object"), first.split_whitespace().nth(1)?);
            // the host has to know an object by its old name, and only the main file can see to that. Tasks of parts are in
            // the order of their names. And "an Arena" would not become "a Thing"
            let fits = if is_object { is_named } else { !t.contains("task ") };
            (fits && !name.starts_with(['A', 'E', 'I', 'O', 'U'])).then(|| (i, is_object, name.to_string()))
        });
        let mut all: Vec<_> = all.collect();
        if !all.is_empty() && rng.below(4) > 0 {
            chosen.push(all.swap_remove(rng.below(all.len())))
        }
    }
    let mut new = f.clone();
    for (i, _, name) in &chosen {
        let path = f.0[*i].0.strip_suffix(".jk").unwrap();
        for (j, (_, text)) in new.0.iter_mut().enumerate() {
            *text = if j == *i {
                word(text, name, "Thing")
            } else {
                text.replace(&format!("use {path}\n"), &format!("use {path} with Thing as {name}\n"))
            }
        }
    }
    (chosen.len() > 1).then(|| (new, chosen.into_iter().map(|(_, is_object, name)| (is_object, name)).collect()))
}
/// Several files can have the same name for something. Then everything about the game is as if they had other names, and it does
/// not matter what a file calls those that it uses.
#[test]
fn a_game_is_the_same_whatever_a_file_calls_the_others() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let (mut games, mut most, mut only_objects, mut other_names) = (0, 0, 0, 0);
    for (name, src) in ALL {
        for i in 0..60 {
            let before = divided(src, &mut rng);
            let Some((after, chosen)) = with_one_name(&before, &mut rng) else { continue };
            let look = |f: &Files| {
                let mut p = check(f).unwrap_or_else(|e| panic!("{name}, {i}: {e:?}\n{f:?}"));
                let id = std::mem::take(&mut p.id);
                (id, chosen.iter().fold(all_of(f, &p), |all, (_, n)| word(&all, n, "Thing")))
            };
            let (was, is) = (look(&before), look(&after));
            assert_eq!(is.1, was.1, "{name}, {i}: {after:?}");
            // the host knows the objects by their old names, and the number goes by those. Of parts it has the own names
            assert_eq!(is.0 == was.0, chosen.iter().all(|c| c.0), "{name}, {i}: {after:?}");
            (games, most) = (games + 1, most.max(chosen.len()));
            only_objects += chosen.iter().all(|c| c.0) as u32;

            // a file that is not the main file calls one of them something else
            let (_, who) = &chosen[rng.below(chosen.len())];
            let users = (1..after.0.len()).filter(|i| after.0[*i].1.contains(&format!(" with Thing as {who}\n")));
            if let Some(user) = users.last() {
                let mut other = after.clone();
                other.0[user].1 = word(&other.0[user].1, who, "SomethingElse");
                other_names += u32::from(other.0[user].1.matches("SomethingElse").count() > 1);
                let (new, old) = (check(&other).unwrap(), check(&after).unwrap());
                assert_eq!((new.id, c::write(&new, "")), (old.id, c::write(&old, "")), "{name}, {i}: {other:?}")
            }
        }
    }
    println!("{games} games, {most} with one name, {only_objects} times only objects, and {other_names} other names");
    assert!(games > 150 && most > 3 && only_objects > 30 && other_names > 30)
}

/// Whoever is in the main file has a turn where it stands there, and whoever is in another file where the main file names it.
/// Files that only others name come last.
#[test]
fn the_main_file_decides_who_acts_first() {
    let object = |n: &str| format!("object {n} {{ on update {{ }} }}\n");
    let order = |all: &[(&str, &str)]| {
        // `A` in here is an object, and everything else stays as it is
        let line = |l: &str| if l.len() == 1 { object(l) } else { format!("{l}\n") };
        let texts: Vec<String> = all.iter().map(|f| f.1.split(", ").map(line).collect()).collect();
        let all: Vec<_> = all.iter().zip(&texts).map(|(f, t)| (f.0, &t[..])).collect();
        let p = check(&files(&all)).unwrap_or_else(|e| panic!("{all:?}: {e:?}"));
        p.kinds.iter().map(|k| k.name.to_string()).collect::<String>()
    };
    let (a, b, c) = (("a.jk", "A"), ("b.jk", "B"), ("c.jk", "C"));
    assert_eq!(order(&[("main.jk", "use a, M, use b, N"), a, b]), "AMBN");
    assert_eq!(order(&[("main.jk", "M, use b, use a"), a, b]), "MBA");
    // what is in one file stays together. So it is another order if something else has been between A and B
    assert_eq!(order(&[("main.jk", "A, M, B")]), "AMB");
    assert_eq!(order(&[("main.jk", "use a, M"), ("a.jk", "A, B")]), "ABM");
    // in which order a host hands over the files does not matter, only which one is the main file
    assert_eq!(order(&[("main.jk", "M, use b, use a"), b, a]), "MBA");
    // the main file decides, even if another file names somebody before
    assert_eq!(order(&[("main.jk", "use a, use b, M"), ("a.jk", "use b, A"), b]), "ABM");
    assert_eq!(order(&[("main.jk", "use a, use b, M"), ("a.jk", "use c, A"), ("b.jk", "use a, B"), c]), "ABMC");
    // whom only others name: first those that a names, and then those that b names
    let d = ("d.jk", "use main, D");
    assert_eq!(
        order(&[("main.jk", "use a, M, use b"), ("a.jk", "A, use d"), ("b.jk", "use d, use c, B"), c, d]),
        "AMBDC"
    );
    assert_eq!(
        order(&[("main.jk", "M, use a"), ("a.jk", "use b, A"), ("b.jk", "use c, B"), ("c.jk", "use main, C")]),
        "MABC"
    );
    // a file that nobody names is not part of the game, whatever is in it
    assert_eq!(order(&[("main.jk", "M"), ("a.jk", "nonsense, A")]), "M");
    assert_eq!(order(&[("main.jk", "use x/a, use a, M"), a, ("x/a.jk", "X")]), "XAM");
}

/// Files that the main file does not name follow each other breadth-first. This is the example in the specification, and there
/// the game says itself who has the first turn. Depth-first, the pack would be right behind the wolf.
#[test]
fn files_that_only_others_name_come_last_and_breadth_first() {
    let example = [
        ("arena", "level hero"),
        ("level", "wolf gem"),
        ("hero", "sword gem"),
        ("wolf", "pack level"),
        ("gem", ""),
        ("sword", ""),
        ("pack", ""),
    ];
    let text = |(name, uses): (&str, &str)| {
        let uses: String = uses.split_whitespace().map(|u| format!("use {u}\n")).collect();
        (format!("{name}.jk"), format!("{uses}object {} {{ on update {{ cue(\"{name}\") }} }}\n", name.to_uppercase()))
    };
    let all = Files(example.map(text).to_vec());
    let mut w = world(&all);
    // whoever is older has the first turn only among its own kind
    for (name, _) in example.iter().rev() {
        w.spawn(&name.to_uppercase(), name, 0).unwrap();
    }
    assert!(w.tick(&[]));
    let turns = w.events().into_iter().filter_map(|e| if let Event::Cue { name, .. } = e { Some(name) } else { None });
    assert_eq!(turns.collect::<Vec<_>>(), ["level", "hero", "arena", "wolf", "gem", "sword", "pack"]);

    let id = |f: &Files| check(f).unwrap().id;
    // the level no longer names the gem, so the sword comes before it, and that is another program
    let without = |f: &Files| with(f, 1, "use gem\n", "");
    assert_ne!(id(&without(&all)), id(&all));
    // naming somebody again changes nothing
    assert_eq!(id(&with(&all, 5, "object", "use pack\nuse gem\nuse arena\nobject")), id(&all));
    // a main file that names everybody says the same order by itself, and nobody else can change it
    let whole = with(&all, 0, "} }\n", "} }\nuse wolf\nuse gem\nuse sword\nuse pack\n");
    assert_eq!((id(&whole), id(&without(&whole))), (id(&all), id(&all)));
    // If it names only one more, that one comes before the others that it leaves out, also at its end. If it first names those that
    // were before it, everybody stays where they are
    let more = |lines: &str| id(&with(&all, 0, "} }\n", &format!("}} }}\n{lines}")));
    assert_eq!((more("use wolf\n"), more("use wolf\nuse gem\nuse sword\n")), (id(&all), id(&all)));
    assert!(more("use sword\n") != id(&all) && more("use gem\nuse wolf\nuse sword\n") != id(&all));

    let book = include_str!("../docs/specification.md");
    for (name, uses) in &example[..4] {
        let main = if *name == "arena" { ", the main file" } else { "" };
        let uses: Vec<String> = uses.split(' ').map(|u| format!("`{u}`")).collect();
        let row = format!("| `{name}.jk`{main} | {} |", uses.join(", "));
        assert!(book.contains(&row), "this is not in the specification: {row}")
    }
    assert!(book.contains("come `wolf`, `gem` and `sword`, and then `pack`"))
}

/// The same for files that use each other in any way, circles too. What is expected is worked out round by round, as the
/// specification says it, and not with a queue as in the compiler.
#[test]
fn the_order_is_the_one_in_the_specification() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let (mut rounds_seen, mut differs) = (0, 0);
    for _ in 0..500 {
        let n = 2 + rng.below(9);
        // whom each file names, from top to bottom
        let uses: Vec<Vec<usize>> = (0..n)
            .map(|i| {
                let mut all: Vec<usize> = (0..n).filter(|j| *j != i).collect();
                (0..rng.below(4).min(all.len())).map(|_| all.remove(rng.below(all.len()))).collect()
            })
            .collect();
        // each has an object somewhere between those lines
        let place: Vec<usize> = uses.iter().map(|u| rng.below(u.len() + 1)).collect();
        let text = |i: usize| {
            let mut lines: Vec<String> = uses[i].iter().map(|j| format!("use f{j}\n")).collect();
            lines.insert(place[i], format!("object O{i} {{ on update {{ }} }}\n"));
            (format!("f{i}.jk"), lines.concat())
        };
        let f = Files((0..n).map(text).collect());

        let mut want = uses[0].clone();
        want.insert(place[0], 0);
        let mut round = uses[0].clone();
        let mut rounds = 0;
        while !round.is_empty() {
            let mut next = vec![];
            for j in round.iter().flat_map(|i| &uses[*i]) {
                if !want.contains(j) && !next.contains(j) {
                    next.push(*j)
                }
            }
            want.extend(&next);
            rounds += usize::from(!next.is_empty());
            round = next
        }
        let kinds = |p: ir::Program| p.kinds.iter().map(|k| k.name[1..].parse().unwrap()).collect::<Vec<usize>>();
        assert_eq!(check(&f).map(kinds), Ok(want.clone()), "{uses:?}, {place:?}");

        // depth-first, to see that these games can tell the difference
        fn deep(i: usize, uses: &[Vec<usize>], all: &mut Vec<usize>) {
            for j in &uses[i] {
                if !all.contains(j) {
                    all.push(*j);
                    deep(*j, uses, all)
                }
            }
        }
        let mut other = want[..=uses[0].len()].to_vec();
        for i in &uses[0] {
            deep(*i, &uses, &mut other)
        }
        rounds_seen = rounds_seen.max(rounds);
        differs += usize::from(other != want)
    }
    assert!(
        rounds_seen >= 5 && differs > 50,
        "{rounds_seen} rounds at most, and {differs} are not the same depth-first"
    )
}

/// A file knows what is in it, and what is in the files that it names. What those know is their own business. That holds
/// wherever a type can stand.
#[test]
fn a_file_only_knows_what_it_names() {
    let other = "part Mark { worth = 1 }\nobject Wolf {\n health: Health\n body: Body(radius: 1m)\n on update { }\n}\npart Health { left = 1 }\n";
    let main = |line: &str| {
        let (field, code) = if line.starts_with(' ') { (line, "") } else { ("", line) };
        format!("object Hero {{\n body: Body(radius: 1m)\n marks: list of Mark\n{field}\n on update {{ {code} }}\n}}\n")
    };
    for (line, who) in [
        (" target: Wolf?", "Wolf"),
        (" health: Health", "Health"),
        (" health: Health(left: 2)", "Health"),
        (" friend: Health?", "Health"),
        (" wolves: list of Wolf", "Wolf"),
        (" function hit(w: Wolf) { }", "Wolf"),
        (" task hunt(w: Wolf?) { wait 1s }", "Wolf"),
        (" on touch(w: Wolf) { }", "Wolf"),
        ("make Wolf", "Wolf"),
        ("make Wolf at body.place", "Wolf"),
        ("for each w in all(Wolf) { }", "Wolf"),
        ("if all(Wolf).count > 2 { }", "Wolf"),
        ("while all(Wolf).count > 2 { return }", "Wolf"),
        ("if true { while false { for each i in 1 to 2 { let w = make Wolf } } }", "Wolf"),
    ] {
        let text = main(line);
        let not_known = text.replace(" marks: list of Mark\n", "\n");
        let at = not_known.lines().position(|l| l.contains(who)).unwrap();
        // a list begins with its first word
        let begins = |l: &str| l.find("list of Wolf").or(l.find(who)).unwrap() + 1;
        let col = begins(not_known.lines().nth(at).unwrap());
        let how = format!("{who} is in other.jk. Write \"use other\" at the top of this file to use it here");
        let all = |t: &str| {
            wrong(&[
                ("main.jk", "use hero\nuse other\nobject Game { on update { } }"),
                ("hero.jk", t),
                ("other.jk", other),
            ])
        };
        assert_eq!(all(&not_known), format!("hero.jk:{}:{col}: {how}", at + 1));
        // over somebody else is not enough
        let over = format!("use main\n{not_known}");
        let how = how.replace("at the top of this file", "below \"use main\"");
        assert_eq!(all(&over), format!("hero.jk:{}:{col}: {how}", at + 2));
        if !line.contains("left:") {
            let named = format!("use other\n{text}");
            let all =
                [("main.jk", "use hero\nobject Game { on update { } }"), ("hero.jk", &named), ("other.jk", other)];
            check(&files(&all)).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        }
    }
    // a part that is written down for a list of somebody else, also if nothing is in the brackets
    let wolf = "use mark\nobject Wolf {\n marks: list of Mark\n}";
    for mark in ["Mark(worth: 2)", "Mark()"] {
        let hero =
            format!("use wolf\nobject Hero {{\n foe: Wolf?\n on update {{ if foe {{ foe.marks.add({mark}) }} }}\n}}");
        let all = [("hero.jk", &hero[..]), ("wolf.jk", wolf), ("mark.jk", "part Mark { worth = 1 }")];
        let how = "Mark is in mark.jk. Write \"use mark\" at the end of this file to use it here, so that the order stays as it is";
        assert_eq!(wrong(&all), format!("hero.jk:4:37: {how}"));
        check(&files(&[("hero.jk", &format!("{hero}\nuse mark")), all[1], all[2]])).unwrap();
    }
    // others can only use the main file if its name could stand in the code
    for (name, fine) in [("start", "start"), ("jump-lab", "jump_lab"), ("2048", "_2048"), ("my game", "my_game")] {
        let all = |wolf: &str| {
            let main = format!("{name}.jk");
            files(&[(&main, "use wolf\nobject Game { on update { } }"), ("wolf.jk", wolf)])
        };
        let how = if name == fine {
            format!("Write \"use {name}\" at the top of this file to use it here")
        } else {
            format!("Call that file {fine}.jk, and write \"use {fine}\" at the top of this one")
        };
        let e = check(&all("object Wolf { of: Game? }")).unwrap_err();
        assert_eq!((&e.file[..], e.message), ("wolf.jk", format!("Game is in {name}.jk. {how}")));
        let there = check(&all(&format!("use {fine}\nobject Wolf {{ of: Game? }}")));
        assert_eq!(there.is_ok(), name == fine, "{name}: {there:?}");
        assert_eq!(uses(&format!("use {name}")).is_empty(), name != fine, "{name}")
    }
    // nobody has to name what is only reached over somebody
    let hero = "use wolf\nobject Hero {\n foe: Wolf?\n on update { if foe { foe.health.left -= 1 } }\n}";
    let wolf = "use health\nobject Wolf {\n health: Health\n on update { }\n}";
    check(&files(&[("hero.jk", hero), ("wolf.jk", wolf), ("health.jk", "part Health { left = 1 }")])).unwrap();
}

/// `Wolf()` can also be a call. Then it is one, whoever is called like that in another file.
#[test]
fn a_function_can_be_called_like_somebody_in_another_file() {
    let hero = "object Hero {\n n = 0\n on update { Wolf()\n n = count()\n start rest() }\n function Wolf() { n += 1 }\n function count() { return 3 }\n task rest() { wait 1s }\n}";
    let others = "object Wolf { }\npart count { }\npart rest { }";
    check(&files(&[("main.jk", "use hero\nuse others"), ("hero.jk", hero), ("others.jk", others)])).unwrap();
}

/// `use` only means something between objects and parts. Everywhere else it is a name.
#[test]
fn use_stays_a_name() {
    let door = "object Door {\n use = 0\n on update { work(use) }\n function work(use_it: number) { use += use_it }\n}";
    check(door).unwrap();
    let door = "object Door {\n uses = 0\n on update { use() }\n function use() { uses += 1 }\n task used() { wait 1s\n use() }\n}";
    check(door).unwrap();
    check("object Door {\n on update { let use = 1\n say_it(use) }\n function say_it(n: number) { }\n}").unwrap();
}

#[test]
fn mistakes_say_which_file_they_are_in() {
    let (game, wolf) = ("object Game { on update { } }", "object Wolf {\n    on update { }\n}");
    for (main, second, message) in [
        (
            "use wolf",
            "object Wolf {\n    speed = 3km\n}",
            "wolf.jk:2:13: there is no unit called km. Juke knows m, s, ms, m/s and m/s^2",
        ),
        ("use wolf", "object Wolf {\n    on update {\n", "wolf.jk:2:1: the end of the file does not belong here"),
        ("use wolf", "object Wolf {\n    on update { bite() }\n}", "wolf.jk:2:17: there is no function called bite"),
        ("use wolf", "", "wolf.jk:1:1: there is nothing in this file"),
        ("use wolf", "// soon\n\n", "wolf.jk:1:1: there is nothing in this file"),
        (
            "use wolf",
            "object Game { }",
            "main.jk:1:1: for the host, Game in wolf.jk and Game in main.jk would both be called Game. Give one of them another name in this file, as in \"use wolf with Game as WolfGame\"",
        ),
        ("use wolf", "use wolf\nobject Wolf { }", "wolf.jk:1:1: a file knows what is in it, so it does not use itself"),
        ("use wolf\nuse wolf", wolf, "main.jk:2:1: this file uses wolf already"),
        ("use wolves", wolf, "main.jk:1:1: there is no file called wolves.jk"),
        ("use Wolf", wolf, "main.jk:1:1: there is no file called Wolf.jk"),
        ("use more/wolf", wolf, "main.jk:1:1: there is no file called more/wolf.jk"),
        ("use wolf, hero", wolf, "main.jk:1:9: this line should end here, but there is more: ,"),
        ("use \"wolf.jk\"", wolf, "main.jk:1:5: a file is named without quotes and without .jk, as in use enemies"),
        ("use wolf.jk", wolf, "main.jk:1:5: a file is named without quotes and without .jk, as in use enemies"),
        ("use wolf-2", wolf, "main.jk:1:9: this line should end here, but there is more: -"),
        // every word can be the name of a file
        ("use object", wolf, "main.jk:1:1: there is no file called object.jk"),
        ("use task/start", wolf, "main.jk:1:1: there is no file called task/start.jk"),
        ("use", wolf, "main.jk:1:4: expected a name, but found the end of the line"),
    ] {
        assert_eq!(wrong(&[("main.jk", &format!("{main}\n{game}\n")), ("wolf.jk", second)]), message);
    }
    // in the third file, after two that have no end of a line
    let third = "part Health {\n\n  left = 1 + 1s\n}";
    let all = [
        ("main.jk", "use b\nobject Game { on update { } }"),
        ("b.jk", "use c\nobject B { h: Health }"),
        ("c.jk", third),
    ];
    assert_eq!(wrong(&all), "c.jk:3:12: cannot add a plain number and a time");
    let parts = [("main.jk", "use b\npart A { }"), ("b.jk", "part B { }")];
    assert_eq!(wrong(&parts), "main.jk:1:1: there is no object in this game");
    assert_eq!(wrong(&[("main.jk", "part A { }")]), "main.jk:1:1: there is no object in this file");
    // a game in one file has no name for it
    let e = check("use wolf\nobject Game { }").unwrap_err();
    assert_eq!((&e.file[..], e.at.line, &e.message[..]), ("", 1, "there is no file called wolf.jk"));
    assert_eq!(check(&Files(vec![])).unwrap_err().message, "there is no object in this file");
}

fn world(f: &Files) -> World {
    World::new(f, Options::default()).unwrap_or_else(|e| panic!("{e:?}"))
}
fn told(w: &mut World) -> Vec<String> {
    std::iter::from_fn(|| w.next_message()).map(|m| m.text).collect()
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}
const GAME: &str = "use wolf
use more/hero

object Game {
    ticks = 0
    on update { ticks += 1 }
}
";
const WOLF: &str = "// a wolf
use more/hero

object Wolf {
    tuning { bite = 2 }
    health = 10
    bites = 0
    mood = 0
    body: Body(radius: 1m)
    hunts = false
    on update {
        if hunts {
            start hunt()
            hunts = false
        }
        if health == 5 { fail() }
    }
    on touch(h: Hero) {
        h.left -= bite

        if h.left < 0 { fail() }
    }
    task hunt() {
        wait 0.1s
        bites += bite
        wait 0.1s
        fail()
    }
    function fail() {
        health = 1
        say(\"no\")
        let all = 10 / 0
        wounds.resize(all)
    }
    wounds: list of number
}
";
const HERO: &str = "object Hero {
    left = 3
    body: Body(radius: 1m)
}
";
fn game() -> Files {
    files(&[("game.jk", GAME), ("wolf.jk", WOLF), ("more/hero.jk", HERO)])
}
/// The same with something else in one of the files.
fn with(f: &Files, i: usize, from: &str, to: &str) -> Files {
    let mut f = f.clone();
    assert!(f.0[i].1.contains(from), "{from}");
    f.0[i].1 = f.0[i].1.replace(from, to);
    f
}

/// An update, a touch and a task that fail name the file and the line in it. A game in one file goes on without that.
#[test]
fn the_running_game_says_which_file_it_means() {
    let (mut w, line) = (world(&game()), 1 + WOLF.lines().position(|l| l.contains("resize")).unwrap());
    let wolf = w.spawn("Wolf", "Wolf", 0).unwrap();
    let stopped = |what: &str| format!("Wolf.{what} stopped at line {line} of wolf.jk: A list cannot be this long");
    assert!(w.tick(&[]) && told(&mut w).is_empty());
    w.set(wolf, "health", Value::Num(5.0));
    assert!(w.tick(&[]));
    assert_eq!(told(&mut w), ["no".to_string(), stopped("update")]);
    // the step has been undone, so the same happens again until somebody ends it
    assert_eq!(num(&w, wolf, "health"), 5.0);
    w.set(wolf, "health", Value::Num(10.0));
    // two meters apart from the hero is close enough
    let hero = w.spawn("Hero", "Hero", 0).unwrap();
    w.set(hero, "left", Value::Num(1.0));
    assert!(w.tick(&[]) && w.tick(&[]));
    assert_eq!(told(&mut w), ["no".to_string(), stopped("touch")]);

    // one file, and everything as it was before there were several
    let one = "object A {\n x: list of number\n on update {\n  x.resize(-1)\n }\n}";
    for f in [Files::from(one), files(&[("a.jk", one)])] {
        let mut w = world(&f);
        w.spawn("A", "A", 0).unwrap();
        assert!(w.tick(&[]));
        assert_eq!(told(&mut w), ["A.update stopped at line 4: A list cannot be this long"]);
    }
    // a name that is too long is cut, and not in the middle of a letter
    for before in 0..2 {
        let main = format!("{}{}.jk", "a".repeat(before), "ü".repeat(100));
        let mut w = world(&files(&[(&main, &format!("use b\n{one}")), ("b.jk", "part B { }")]));
        w.spawn("A", "A", 0).unwrap();
        assert!(w.tick(&[]));
        let said = told(&mut w).remove(0);
        assert!(said.starts_with(&format!("A.update stopped at line 5 of {}ü", "a".repeat(before))), "{said}");
        assert!(said.ends_with("ü: A list cannot be this long"), "{said}");
    }
}

/// Which file something stands in is not part of a program, as little as the line. So whoever puts an object into a file of its
/// own while the game runs has changed nothing: a task goes on where it was, and its messages name the new place.
#[test]
fn moving_something_to_another_file_changes_nothing() {
    let own = |f: &str| f.lines().filter(|l| !l.starts_with("use ")).map(|l| format!("{l}\n")).collect::<String>();
    let line = |text: &str| 1 + text.lines().position(|l| l.contains("resize")).unwrap();
    let one = Files::from(&(own(WOLF) + HERO + &own(GAME)));
    let elsewhere = format!("\n\nuse game\n\n{}", own(WOLF));
    let two = files(&[("game.jk", &format!("use wild/wolf\n{HERO}{}", own(GAME))), ("wild/wolf.jk", &elsewhere)]);
    let of = |f: &Files, i: usize| match i {
        0 => format!("line {}", line(&f.0[0].1)),
        _ => format!("line {} of {}", line(&f.0[i].1), f.0[i].0),
    };
    let versions = [(game(), 1), (one, 0), (two, 1)];
    for (i, (from, _)) in versions.iter().enumerate() {
        for (j, (to, at)) in versions.iter().enumerate() {
            let alone = |edits: &[&Files]| {
                let mut w = world(from);
                let wolf = w.spawn("Wolf", "Wolf", 0).unwrap();
                w.set(wolf, "hunts", Value::Bool(true));
                for t in 0..9 {
                    if let Some(e) = edits.get(t) {
                        w.reload(*e).unwrap_or_else(|e| panic!("{e:?}"))
                    }
                    assert!(w.tick(&[]));
                }
                let (kept, half) = (w.kept().versions, num(&w, wolf, "bites"));
                (0..9).for_each(|_| assert!(w.tick(&[])));
                (kept, half, w.hash(), told(&mut w), num(&w, wolf, "bites"))
            };
            let (plain, moved) = (alone(&[]), alone(&[to]));
            assert_eq!((moved.0, moved.1), (1, plain.1), "{i} to {j}: the task runs in the old code");
            assert_eq!((moved.2, moved.4), (plain.2, plain.4), "{i} to {j}");
            let said = format!("hunt stopped at {}: A list cannot be this long", of(to, *at));
            assert_eq!(moved.3, ["no".to_string(), said], "{i} to {j}");
            // there and back again
            assert_eq!(alone(&[to, from]), plain, "{i} to {j}");
        }
    }
}

/// An edit in one file goes in with all the others or not at all, and whatever is in the way has a file.
#[test]
fn an_edit_in_one_file_reaches_the_running_game() {
    let old = game();
    let mut w = world(&old);
    let wolf = w.spawn("Wolf", "Wolf", 0).unwrap();
    w.set(wolf, "bites", Value::Num(7.0));
    assert!(w.tick(&[]));
    w.reload(&with(&old, 1, "bite = 2", "bite = 5")).unwrap();
    assert_eq!((w.tuning(wolf, "bite"), num(&w, wolf, "bites")), (Some((5.0, false)), 7.0));
    // a file and a kind that were not there before
    let mut more = with(&old, 0, "use wolf\n", "use wolf\nuse fox\n");
    more.0.push(("fox.jk".into(), "object Fox { age = 3 }".into()));
    w.reload(&more).unwrap();
    let fox = w.spawn("Fox", "Fox", 0).unwrap();
    assert_eq!(num(&w, fox, "age"), 3.0);

    let hash = w.hash();
    let line = |text: &str| 1 + WOLF.lines().position(|l| l.trim_start().starts_with(text)).unwrap() as u32;
    let mut refused = |f: &Files| w.reload(f).unwrap_err();
    // it compiles, and does not fit the running game
    let Refusal { code, file, line: at, message, .. } = refused(&with(&more, 1, "mood = 0", "mood = 0s"));
    assert_eq!((code, &file[..], at), (false, "wolf.jk", line("mood = 0")), "{message}");
    let gone = refused(&with(&old, 0, "use wolf\n", "use wolf\n"));
    assert!(!gone.code && gone.message.contains("Fox"), "{gone:?}");
    // it does not compile
    let Refusal { code, file, line: at, .. } = refused(&with(&more, 1, "health = 1\n", "health = one\n"));
    assert_eq!((code, &file[..], at), (true, "wolf.jk", line("say(") - 1));
    let Refusal { code, file, line: at, message, .. } = refused(&with(&more, 0, "use fox", "use foxes"));
    assert_eq!((code, &file[..], at, &message[..]), (true, "game.jk", 2, "there is no file called foxes.jk"));
    let Refusal { file, message, .. } = refused(&with(&more, 3, "object Fox { age = 3 }", ""));
    assert_eq!((&file[..], &message[..]), ("fox.jk", "there is nothing in this file"));
    assert_eq!(w.hash(), hash, "a refused edit has changed something");
}

/// Whoever has to find the files before the game can be compiled asks each of them whom it names. That works even if there is
/// a mistake somewhere else in it.
#[test]
fn a_file_says_whom_it_names() {
    let text = "use a\n  use  more / wolf  // here\nuse b.jk\nuseful\nuse\n// use c\nobject A { use = 1 km\n use d\nuse \"e\"\nuse f/\nuse _g1";
    assert_eq!(uses(text), ["a.jk", "more/wolf.jk", "d.jk", "_g1.jk"]);
    // whatever the compiler takes is found as well
    let mut rng = Rng(99);
    for src in ALL.map(|a| a.1) {
        for (name, text) in divided(src, &mut rng).0 {
            let all = juke::syntax::file(&text, 0).unwrap().all;
            let named =
                all.iter().filter_map(|t| if let Top::Use(to, _) = t { Some(format!("{to}.jk")) } else { None });
            assert_eq!(uses(&text), named.collect::<Vec<_>>(), "{name}");
        }
    }
}
