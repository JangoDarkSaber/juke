//! Parts that no object has. They are checked as if an object had them, and nothing of them is in the game. A link to one
//! leads to nobody, whatever code does with it.
use juke::{Files, Link, Options, Speed, Value, World, check, files, ir};

/// Everything that a part can have, and that other code can do with it. No object has any of these.
const KIT: &str = "part Kit {
    tuning { most = 5 }
    n = 1
    ready = true
    way: Direction
    spot: Place
    friend: Rat?
    clock: Stopwatch
    pause: Countdown
    slow: Boost
    glow: Flag
    body: Body
    lid: Lid(weight: 2)
    nums: list of number
    spots: list of Place
    rats: list of Rat
    grains: list of Grain

    function number(x: number) {
        n += x * most
        return n
    }
    function vector() { return way * 2 }
    function is_ready() { return ready and not glow.is_on() }
    function word() { return \"a kit\" }
    function somebody() { return friend }
    function itself() { return self }
    function clear() {
        n = 0
        lid.open = true
        for each g in grains { g.grow(1) }
        if friend { friend.met(self) }
        for each k in all(Kit) { if k != self { k.n += 1 } }
    }
    task work(times: number) {
        glow.hold()
        slow.hold(\"work\", 0.5)
        for each i in 1 to times { wait 0.1s }
        wait body.slide(vec(1m, 0m, 0m), 0.2s)
        say(word())
        start lid.creak()
        destroy self
    }
}
part Lid {
    tuning { weight = 1 }
    open = false
    task creak() {
        wait 0.1s
        cue(\"creak\")
        open = not open
    }
}
part Grain {
    x = 1
    fresh = true
    at: Place
    to: Rat?
    function grow(by: number) {
        x += by
        return x
    }
}
";
/// Whoever does all of that. The numbers say what has happened: nothing should, but for what is at the end.
const RATS: &str = "object Rat {
    body: Body(radius: 1m)
    kit: Kit?
    other: Kit?
    n = 0
    v: Direction
    yes = false
    order = 0
    after = 0

    on update {
        if order == 1 and kit { all_of(kit) }
        if order == 2 { start follow(1) }
        if order == 3 { start keep(1) }
        if order == 4 {
            for each k in all(Kit) {
                all_of(k)
                if k.n > 1 { continue }
                break
            }
            for each l in all(Lid) { l.open = true }
        }
        if order == 5 {
            while kit { n += kit.n }
            if kit and other and kit.n > other.n or other and other.ready { n += 1 }
            if not kit { n += 100 }
        }
        if order == 6 {
            let k = find()
            if k { n += k.number(1) }
            if k == kit { n += 1000 }
            if kit != none { n += 1 }
            other = kit
        }
        if order == 7 {
            n = all(Kit).count + all(Lid).count
            let sum = n + 1
            if kit { sum = kit.number(sum) + kit.grains.count }
            n = sum
        }
        if order == 8 and kit {
            stop kit.work
            destroy kit
        }
        if order > 0 { after += order }
        order = 0
    }
    on touch(who: Kit) { all_of(who) }
    function met(who: Kit) { n += who.n }
    function find() {
        if other { return other }
        return kit
    }
    task follow(x: number) {
        needs kit
        kit.n = x
        wait 0.1s
        n += 1
    }
    task keep(x: number) {
        let k = kit
        if k { n += 1 }
        needs k
        while true {
            k.n += x
            k.grains.clear()
            wait 0.1s
        }
    }
    function all_of(who: Kit) {
        n += 1
        n += who.n + who.lid.weight + who.nums.count + who.rats.count + who.slow.amount() + who.number(2)
        v = who.way + who.vector() + who.itself().way
        v.x = who.spot.y / 1m
        yes = who.ready or who.is_ready() or who.glow.is_on() or who.clock.within(1s) or who.pause.finished()
        yes = who.nums.has(1) or who.rats.has(self) or who.lid.open
        say(who.word())
        cue(\"met\")
        let friend = who.somebody()
        if friend { friend.met(who) }
        who.friend = self
        who.n += 1
        who.way = vec(1, 0, 0)
        who.way.y -= 1
        who.spot = body.place
        who.ready = not who.ready
        who.body.velocity.x = 1m/s
        who.body.run(vec(1m/s, 0m/s, 0m/s))
        who.clock.restart()
        who.clock.clear()
        who.pause.start(1s)
        who.slow.add(\"mud\", 0.5, 1s)
        who.nums.add(n)
        who.nums.resize(who.nums.count + 1)
        who.nums[0] = who.nums[0] + 1
        who.nums[0] += who.nums[who.nums.count - 1]
        who.nums.remove(1)
        who.nums.clear()
        who.spots.add(body.place)
        who.spots[0].x = 1m
        who.spots[0] = who.spots[0] * 2
        body.place = who.spots[0]
        who.rats.add(self)
        who.rats.remove(self)
        who.grains.add(Grain(x: 2, to: self))
        let g = who.grains[0]
        g.x += g.grow(1)
        g.fresh = who.grains[1].fresh
        if g.to { n += 1 }
        who.grains[1] = g
        who.grains[1].at.x = who.grains[0].at.y
        for each x in who.nums { n += x }
        for each r in who.rats { r.n += 1 }
        for each g2 in who.grains { g2.x = 1 }
        for each i in 0 to who.grains.count - 1 { who.grains[i].x = i }
        who.clear()
        who.lid.open = false
        start who.work(2)
        start who.lid.creak()
        stop who.work
        let rat = make Rat(kit: who, n: who.n) at who.spot
        rat.kit = who
        if n > 0 { destroy who }
    }
}
";

fn form(f: impl Into<Files>) -> ir::Program {
    check::check(f).unwrap_or_else(|e| panic!("{e:?}"))
}
/// An object for every part in here. Nobody ever makes one.
fn owners(src: &str) -> String {
    let names = src.lines().filter_map(|l| l.strip_prefix("part ")).filter_map(|l| l.split(' ').next());
    names.map(|n| format!("object Has{n} {{ it: {n} }}\n")).collect()
}
fn world(src: &str, speed: Speed) -> World {
    World::new(src, Options { speed, ..Default::default() })
        .unwrap_or_else(|e| panic!("line {}: {}", e.line, e.message))
}
fn told(w: &mut World) -> Vec<String> {
    let said: Vec<_> = std::iter::from_fn(|| w.next_message()).collect();
    said.into_iter().chain(std::iter::from_fn(|| w.next_ending())).map(|m| m.text).collect()
}
fn num(w: &World, who: Link, field: &str) -> f32 {
    let Some(Value::Num(v)) = w.get(who, field) else { panic!("{field}") };
    v
}

/// What is wrong in a part is found, and it makes no difference whether an object has it.
#[test]
fn a_part_is_checked_even_if_nobody_has_it() {
    let game = "object Game { n = 0 }\npart Other { x = 1 }\n";
    let chain: String = (1..9).map(|i| format!("part A{i} {{ a: A{} }}\n", i + 1)).collect();
    let deep = format!("a: A1\n}}\n{chain}part A9 {{ x = 1");
    for (inside, line, want) in [
        ("x: Bogus", 4, "there is no type called Bogus"),
        ("x = 1s + 1m", 4, "cannot add a time and a distance"),
        ("x: speed = 1s", 4, "x is a speed, but this is a time"),
        ("tuning { x = 1 }\ny = z", 5, "z is not known here. A first value can only use tuning from above"),
        ("o: Other(y: 1)", 4, "Other has no tuning called y"),
        ("o: Game", 4, "Game is an object, so this can only be a link to one: Game?"),
        ("p: Part", 3, "Part contains itself"),
        (&deep, 13, "A8 contains itself"),
        ("all: list of Text", 4, "there is no type called Text"),
        (
            "all: list of Part",
            4,
            "Part is kept in a list, so it can only hold numbers, places, yes or no, and links such as Bird?",
        ),
        ("a: Body\nb: Body", 5, "Part already has a Body"),
        ("x = 1\nx = 2", 5, "x already means something in Part"),
        ("function f() { return y }", 4, "y is not defined"),
        ("function f(x: number) { x += 1s }", 4, "cannot add a plain number and a time"),
        ("function f(o: Other?) { return o.x }", 4, "o may be missing. Check it first with \"if o\""),
        ("function f(o: Other) { return o.y }", 4, "an Other has no y"),
        ("function f(o: Other) { o.go() }", 4, "there is no function called go"),
        ("function f(o: Other) { start o.go() }", 4, "Other has no task called go"),
        (
            "function f() { return f() }",
            4,
            "f calls itself before a line has said what it gives back. Put the return that ends it first",
        ),
        ("function f() { wait 1s }", 4, "only a task can wait"),
        (
            "function f() { make Other }",
            4,
            "Other is a part, and belongs to the object that has it. make takes an object",
        ),
        (
            "function f() { make Part }",
            4,
            "Part is a part, and belongs to the object that has it. make takes an object",
        ),
        ("function f() { let o = Other(x: 1) }", 4, "no list keeps an Other, so there is no place for a new one"),
        ("task t() { wait 1m }", 4, "wait needs a time, but this is a distance"),
        ("task t() { }\nfunction f() { t() }", 5, "t takes time. Write \"start t(...)\" to begin it and go on"),
        ("on update { }", 4, "a part has no events of its own yet"),
        ("on update { x = 1 }", 4, "x is not defined"),
        ("function f() { return owner }", 4, "owner is not defined"),
    ] {
        let src = format!("{game}part Part {{\n{inside}\n}}\n");
        for src in [src.clone(), format!("{src}object Somebody {{ it: Part }}\n")] {
            let e = check::check(&src[..]).expect_err(&src);
            // which one has two of them is all that an object adds
            assert_eq!((e.at.line, &e.message.replace("Somebody", "Part")[..]), (line, want), "{src}")
        }
    }
}

/// The form, the C and the names for the world outside are those of the game alone, wherever the parts are written.
#[test]
fn nothing_of_it_is_in_the_game() {
    let kit = KIT.replace("Rat", "Rattle");
    let games = [
        include_str!("../examples/player.jk"),
        include_str!("../examples/gems/gems.jk"),
        include_str!("../benchmarks/gameplay/crowd.jk"),
        include_str!("../benchmarks/gameplay/guards.jk"),
        include_str!("../benchmarks/sprites/painter.jk"),
        include_str!("../benchmarks/sprites/fast.jk"),
        include_str!("replay.jk"),
    ];
    for game in games {
        // the parts speak of an object, so there has to be one. It is there without them as well
        let game = &format!("{game}\nobject Rattle {{\n    n = 0\n    function met(who: Kit) {{ n += 1 }}\n}}\n")
            .replace("(who: Kit)", "(who: number)");
        let kit = &kit.replace("friend.met(self)", "friend.met(1)");
        let alone = form(&game[..]);
        // everything but the number of the program, which file a line is in, and who everybody is
        let look = |mut p: ir::Program| {
            p.id = 0;
            p.lines = Default::default();
            p.names = Default::default();
            juke::shortcuts::take(&mut p, 32);
            (format!("{p:#?}"), juke::c::write(&p, "game.jk"))
        };
        let want = look(form(&game[..]));
        let behind = form(&format!("{game}{kit}")[..]);
        assert_ne!(behind.id, alone.id, "it is another text all the same");
        let same = |(a, b): (String, String), what: &str| {
            for (a, b) in [(a, &want.0), (b, &want.1)] {
                let line = a.lines().zip(b.lines()).find(|(a, b)| a != b);
                assert!(a == *b, "{what}: {line:?}")
            }
        };
        same(look(behind), "behind the game");
        let files =
            Files(vec![("main.jk".into(), format!("{game}use kit\n")), ("kit.jk".into(), format!("use main\n{kit}"))]);
        same(look(form(&files)), "in another file");
        // in front of it, every line of the game is further down
        let down = kit.lines().count();
        let up = |text: String| -> String {
            let one = |l: &str| match l.trim().strip_prefix("line: ").and_then(|n| n.strip_suffix(',')) {
                Some(n) => format!("line: {},\n", n.parse::<usize>().unwrap() - down),
                None => format!("{}\n", l.trim()),
            };
            text.lines().map(one).collect()
        };
        let front = up(look(form(&format!("{kit}{game}")[..])).0);
        let plain: String = want.0.lines().map(|l| format!("{}\n", l.trim())).collect();
        let line = front.lines().zip(plain.lines()).find(|(a, b)| a != b);
        assert!(front == plain, "in front of the game: {line:?}")
    }
}

/// Code does everything with links to parts that nobody has. It goes as if there were objects that have them, and none of
/// those had been made yet.
#[test]
fn a_link_to_it_leads_to_nobody() {
    let (alone, with) = (format!("{RATS}{KIT}"), format!("{RATS}{KIT}{}", owners(KIT)));
    assert!(owners(KIT).contains("object HasKit { it: Kit }\nobject HasLid"));
    for speed in [Speed::Edit, Speed::Play, Speed::Check] {
        let mut both = [world(&alone, speed), world(&with, speed)];
        let rats = both.each_mut().map(|w| [0, 1].map(|_| w.spawn("Rat", "rat", 0).unwrap()));
        for order in 0..=8 {
            for (w, rats) in both.iter_mut().zip(rats) {
                // the world outside can hand over anybody, and a rat has no kit
                assert!(w.set(rats[0], "kit", Value::Link(rats[1])));
                assert!(rats.iter().all(|r| w.set(*r, "order", Value::Num(order as f32))));
            }
            for _ in 0..20 {
                both.iter_mut().for_each(|w| assert!(w.tick(&[])));
                let [a, b] = &mut both;
                assert_eq!(told(a), told(b), "order {order}");
                assert_eq!((a.all("Rat").len(), a.live_tasks()), (b.all("Rat").len(), b.live_tasks()));
                for (x, y) in rats[0].iter().zip(&rats[1]) {
                    for f in ["n", "v.x", "v.y", "after", "body.place.x"] {
                        assert_eq!(num(a, *x, f), num(b, *y, f), "{f} after order {order}")
                    }
                    assert_eq!(a.get(*x, "yes"), b.get(*y, "yes"))
                }
            }
        }
        // 100 because there is no kit, 1000 because both are nobody, and in the end the 1 of `sum`
        let [a, _] = &mut both;
        assert_eq!((num(a, rats[0][1], "n"), num(a, rats[0][1], "after")), (1.0, 36.0));
        assert!(a.spawn("Kit", "no", 0).is_none() && a.tunings().is_empty(), "the world outside knows nothing of it")
    }
}

/// Whatever somebody gets wrong is told in the same way, whether an object has the part or not.
#[test]
fn mistakes_are_the_same_as_if_an_object_had_it() {
    let src = format!("{RATS}{KIT}");
    let lines: Vec<&str> = src.lines().collect();
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut below = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as usize % n
    };
    let (mut fine, mut said) = (0, std::collections::BTreeSet::new());
    for _ in 0..4000 {
        let mut new: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let i = below(lines.len());
        let words = |l: &str| -> Vec<String> { l.split([' ', '.', '(', ')']).map(String::from).collect() };
        let (from, to) = (words(lines[i]), words(lines[below(lines.len())]));
        match below(4) {
            0 => _ = new.remove(i),
            1 => new.insert(i, lines[below(lines.len())].into()),
            _ => new[i] = lines[i].replacen(&from[below(from.len())], &to[below(to.len())], 1),
        }
        let new = new.join("\n") + "\n";
        // what is no program at all is somebody else's concern
        if files::together(&new[..].into()).is_err() {
            continue;
        }
        let (alone, with) = (check::check(&new[..]), check::check(&format!("{new}{}", owners(&new))[..]));
        match (alone, with) {
            (Ok(_), Ok(_)) => fine += 1,
            (Err(a), Err(b)) => {
                let named = b.message.replacen("Has", "", 1);
                assert!(a.at == b.at && (a.message == b.message || a.message == named), "{a:?}\n{b:?}\n{new}");
                said.insert(a.message);
            }
            // a list has it as well then, and that asks for more
            (Ok(_), Err(b)) if b.message.contains(" is kept in a list") => {}
            (a, b) => panic!("{:?}\n{:?}\n{new}", a.err(), b.err()),
        }
    }
    assert!(fine > 1000 && said.len() > 120, "{fine} were fine, and {} different mistakes", said.len())
}

/// A library speaks of its own parts, and what the objects of a game are like is none of its concern as long as nobody uses it.
#[test]
fn it_cannot_get_in_the_way_of_a_game() {
    let library = "part Health {
    left = 3
    function hurt(by: number) { left -= by }
}
part Weapon {
    target: Health?
    function hit(who: Health) {
        who.hurt(1)
        target = who
        for each h in all(Health) { if h != who { hit(h) } }
    }
    task burst() {
        needs target
        hit(target)
    }
}
part Pair {
    a: Health
    b: Health
    function first() {
        let one = a
        return one
    }
}
";
    // two of them in one object, only in a list, in both, or nowhere
    for has in ["a: Health\n    b: Health", "all: list of Health", "a: Health\n    all: list of Health", "n = 1"] {
        form(&format!("object Boss {{\n    {has}\n}}\n{library}")[..]);
        form(&format!("{library}object Boss {{\n    {has}\n}}\n")[..]);
    }
    // the game has one of them, so it is clear whom it means, whatever Pair is like
    form(
        &format!(
            "object Boss {{\n    a: Health\n    foe: Health?\n    on update {{ if foe {{ foe.hurt(1) }} }}\n}}\n{library}"
        )[..],
    );
    // but whoever uses it has to say whom it means. That is told where the code asks for somebody
    let twice = "Boss has more than one Health, so it is not clear which one is meant";
    let listed = "a Health is only kept in lists, so there can be no link to one";
    for (has, want) in [("a: Health\n    b: Health", twice), ("all: list of Health", listed)] {
        for (uses, line) in [
            ("on update { if foe { n = foe.left } }", 6),
            ("on update { if not foe { n = 1 } }", 6),
            ("on update { while foe { foe.hurt(1) } }", 6),
            ("on update { if n > 1 and foe and foe.left > 1 { n = 1 } }", 6),
            ("task t() {\n needs foe\n foe.hurt(1) }", 7),
            ("function hit(who: Health) { who.hurt(1) }", 6),
            ("on update { for each h in all(Health) { h.hurt(1) } }", 6),
        ] {
            let src = format!(
                "object Boss {{\n    {has}{}\n    n = 0\n    foe: Health?\n    {uses}\n}}\n{library}",
                if has.contains('\n') { "" } else { "\n    m = 0" }
            );
            let e = check::check(&src[..]).expect_err(&src);
            assert_eq!((e.at.line, &e.message[..]), (line, want), "{src}")
        }
    }
}

/// An edit can give the part to an object, and take it away again. The link was there all the time.
#[test]
fn an_edit_gives_it_to_an_object() {
    let game = |has: &str| {
        format!(
            "part Health {{
    left = 10
    function hurt(by: number) {{ left -= by }}
}}
object Wolf {{
    n = 0
    {has}
}}
object Mage {{
    foe: Health?
    hits = 0
    seen = 0
    on update {{
        seen = all(Health).count
        if foe {{
            foe.hurt(1)
            hits += 1
        }}
    }}
}}
"
        )
    };
    for speed in [Speed::Edit, Speed::Play] {
        let mut w = world(&game(""), speed);
        let (wolf, mage) = (w.spawn("Wolf", "wolf", 0).unwrap(), w.spawn("Mage", "mage", 0).unwrap());
        assert!(w.set(mage, "foe", Value::Link(wolf)));
        let ticks = |w: &mut World, want: [f32; 2]| {
            (0..3).for_each(|_| assert!(w.tick(&[])));
            assert_eq!((["hits", "seen"].map(|f| num(w, mage, f)), told(w)), (want, vec![]))
        };
        ticks(&mut w, [0.0, 0.0]);
        w.reload(&game("health: Health")[..]).unwrap();
        ticks(&mut w, [3.0, 1.0]);
        assert_eq!(num(&w, wolf, "health.left"), 7.0);
        w.reload(&game("")[..]).unwrap();
        ticks(&mut w, [3.0, 0.0]);
        w.reload(&game("health: Health")[..]).unwrap();
        ticks(&mut w, [6.0, 1.0]);
        assert_eq!(num(&w, wolf, "health.left"), 7.0)
    }
}
