//! Who is who after an edit, for games that nobody would write, edited in every way. What becomes of everybody is worked out in
//! two other ways, and neither of them shares anything with the compiler:
//!
//! - **By the rules** in docs/specification.md, "Who is who", looking through every version that there has been.
//! - **By whoever makes the edits.** They know who moves and who is new, so no rule is needed. If the rules themselves had a hole,
//!   only this would find it.
//!
//! `GAMES=10000` plays more of them.
use juke::names::{Names, Past};
use juke::{Event, Files, Options, World, check::check, ir::Kind, ir::Program};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Debug, Formatter};

/// How the host hands a game over.
#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    /// Every file has a name.
    Named,
    /// Every file but the main one.
    MainWithout,
    /// The whole game is one text without a name.
    OneText,
}
/// A game as somebody would draw it: who there is, where they are, and whom their fields lead to. By their places here, so no
/// name is needed.
#[derive(Clone)]
struct Drawn {
    how: How,
    /// Paths. The main file comes first, and names all others.
    files: Vec<String>,
    all: Vec<One>,
}
#[derive(Clone)]
struct One {
    /// Who this really is. It is nowhere in the game, so the compiler cannot know it.
    truly: usize,
    is_object: bool,
    name: &'static str,
    file: usize,
    /// Something that can change.
    text: usize,
    /// A link, a part or a list, and to whom.
    fields: BTreeMap<usize, (usize, usize)>,
    /// What the main file calls them, if that is not their name.
    other: Option<String>,
    /// Whether they are private. That says nothing about who they are.
    hides: bool,
}
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
}
const NAMES: [&str; 12] =
    ["Door", "Health", "Coin", "Wolf", "Gem", "Bag", "Bird", "Tree", "Lamp", "Key", "Fish", "Rock"];

impl Drawn {
    fn new(how: How) -> Drawn {
        Drawn { how, files: (0..4).map(|i| format!("f{i}")).collect(), all: vec![] }
    }
    fn one(&self, r: &mut Rng, names: usize) -> One {
        let is_object = r.below(2) == 0;
        // a part only leads to objects here, so it cannot contain itself
        let to: Vec<usize> = (0..self.all.len()).filter(|i| is_object || self.all[*i].is_object).collect();
        let mut fields = BTreeMap::new();
        while !to.is_empty() && fields.len() < 3 && r.below(3) > 0 {
            let who = to[r.below(to.len())];
            fields.insert(fields.len(), (if self.all[who].is_object { 0 } else { r.below(3) }, who));
        }
        let (name, file) = (NAMES[r.below(names)], r.below(self.files.len()));
        One { truly: 0, is_object, name, file, text: r.below(3), fields, other: None, hides: false }
    }
    fn take_out(&mut self, i: usize) {
        self.all.remove(i);
        for o in &mut self.all {
            o.fields.retain(|_, f| f.1 != i);
            o.fields.values_mut().filter(|f| f.1 > i).for_each(|f| f.1 -= 1)
        }
    }
    /// What the main file calls somebody, and with it the host.
    fn called(&self, i: usize) -> &str {
        let o = &self.all[i];
        let other = o.other.as_deref().filter(|_| self.how != How::OneText && o.file != 0);
        other.unwrap_or(o.name)
    }
    /// Whether nobody names somebody who is private in another file. In one text, everybody can.
    fn is_open(&self) -> bool {
        let sees = |o: &One, who: usize| self.all[who].file == o.file || !self.all[who].hides;
        self.how == How::OneText || self.all.iter().all(|o| o.fields.values().all(|f| sees(o, f.1)))
    }
    /// Somebody hides now, or shows up again. It can also be that two of the same name change places in that. Then whoever could
    /// only mean the one means the other one from now on, without writing anything else.
    fn hide_or_show(&mut self, i: usize, r: &mut Rng) {
        let is_other = |o: &One| (o.name, o.is_object) == (self.all[i].name, self.all[i].is_object);
        let others = (0..self.all.len()).filter(|k| self.all[*k].file != self.all[i].file && is_other(&self.all[*k]));
        let others: Vec<usize> = others.collect();
        if others.is_empty() || r.below(3) == 0 {
            self.all[i].hides ^= true;
            if self.is_open() || r.below(8) == 0 {
                return;
            }
            self.all[i].hides = false
        } else {
            let k = others[r.below(others.len())];
            (self.all[i].hides, self.all[k].hides) = (true, false);
            let file = self.all[i].file;
            for f in self.all.iter_mut().filter(|o| o.file != file).flat_map(|o| o.fields.values_mut()) {
                if f.1 == i {
                    f.1 = k
                }
            }
        }
    }
    /// The file that somebody is in, for all that the host says.
    fn place(&self, i: usize) -> Option<String> {
        match (self.how, self.all[i].file) {
            (How::OneText, _) => None,
            (How::MainWithout, 0) => Some(String::new()),
            (_, f) => Some(format!("{}.jk", self.files[f])),
        }
    }
    /// Everybody in the order of the game. The main file names the others at its top, so what it has itself comes last.
    fn order(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.all.len()).collect();
        all.sort_by_key(|i| (self.all[*i].file == 0, self.all[*i].file));
        all
    }
    fn code(&self, i: usize) -> String {
        let goes_first = |o: &One, name: &str| match &o.other {
            Some(other) if o.file != 0 => other == name,
            _ => o.file == 0 && o.name == name,
        };
        let o = &self.all[i];
        let sort = ["part", "object"][o.is_object as usize];
        let mut out = format!("{}{sort} {} {{\n    n = {}\n", ["", "private "][o.hides as usize], o.name, o.text);
        for (k, (how, who)) in &o.fields {
            let to = &self.all[*who];
            let name = match o.file {
                f if f == to.file || self.how == How::OneText => to.name.to_string(),
                // what is in the main file, or has another name there, goes first. Then this one cannot be named
                0 if self.all.iter().enumerate().any(|(k, o)| k != *who && goes_first(o, self.called(*who))) => {
                    "Nobody".into()
                }
                // that would be somebody public of the same name, if there is one
                0 if to.hides && to.other.is_none() => "Nobody".into(),
                0 => self.called(*who).to_string(),
                _ => format!("Its{who}"),
            };
            out += &match (to.is_object, how) {
                (true, _) | (_, 0) => format!("    f{k}: {name}?\n"),
                (_, 1) => format!("    f{k}: {name}\n"),
                _ => format!("    f{k}: list of {name}\n"),
            }
        }
        out + ["}\n", "    on update { n += 1 }\n}\n"][o.is_object as usize]
    }
    /// What the host hands over. Every file but the main one has a name of its own for whoever is somewhere else.
    fn files(&self) -> Files {
        let all = |f: usize| (0..self.all.len()).filter(move |i| self.all[*i].file == f);
        if self.how == How::OneText {
            return Files::from(&self.order().into_iter().map(|i| self.code(i)).collect::<String>());
        }
        let text = |f: usize| {
            let mut out = String::new();
            let needs_main = all(f).any(|i| self.all[i].fields.values().any(|(_, who)| self.all[*who].file == 0));
            for g in (0..self.files.len()).filter(|g| *g != f && (*g > 0 || needs_main)) {
                let as_in_main = |i: usize| self.all[i].other.clone().map(|o| format!("{} as {o}", self.all[i].name));
                // Of private ones, only the main file can say what the host calls them. Another name is still tried for them if this
                // file needs one
                let needs = |i: usize| all(f).any(|k| self.all[k].fields.values().any(|(_, who)| *who == i));
                let shows = |i: &usize| !self.all[*i].hides || f == 0 && self.all[*i].is_object || needs(*i);
                let names: Vec<String> = match f {
                    0 => all(g).filter(shows).filter_map(as_in_main).collect(),
                    _ => all(g).filter(shows).map(|i| format!("{} as Its{i}", self.all[i].name)).collect(),
                };
                let with = if names.is_empty() { String::new() } else { format!(" with {}", names.join(", ")) };
                out += &format!("use {}{with}\n", self.files[g])
            }
            out + &all(f).map(|i| self.code(i)).collect::<String>()
        };
        let name = |f: usize| match (self.how, f) {
            (How::MainWithout, 0) => String::new(),
            _ => format!("{}.jk", self.files[f]),
        };
        Files((0..self.files.len()).map(|f| (name(f), text(f))).collect())
    }
    /// What an object has, with the fields of its parts, and whom they lead to.
    fn fields(&self, i: usize) -> Vec<(String, usize)> {
        let mut out = vec![];
        for (k, (how, who)) in &self.all[i].fields {
            if !self.all[*who].is_object && *how > 0 {
                out.extend(self.fields(*who).into_iter().map(|(path, to)| (format!("f{k}.{path}"), to)))
            }
            out.push((format!("f{k}"), *who))
        }
        out
    }
}
/// One line for each version, for messages.
impl Debug for Drawn {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        for i in self.order() {
            let o = &self.all[i];
            let sort = ["part", "object"][o.is_object as usize];
            write!(f, "{sort} {} ({}, n = {}) in {:?} as {}", o.name, o.truly, o.text, self.place(i), self.called(i))?;
            for (k, (how, who)) in &o.fields {
                write!(f, ", f{k}: {}{}", ["link to ", "", "list of "][*how], self.all[*who].truly)?
            }
            f.write_str("; ")?
        }
        Ok(())
    }
}
fn nobody(_: &str) -> bool {
    false
}
/// Nothing if it does not compile. If somebody names a private one in another file, it may not.
fn compiled(d: &Drawn) -> Option<Program> {
    let p = check(&d.files()).ok();
    assert!(p.is_none() || d.is_open(), "somebody is private: {d:?}\n{:?}", d.files());
    p
}
fn games(usual: usize) -> usize {
    std::env::var("GAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}
/// The first version of a game, with a number for everybody.
fn first(now: &Drawn) -> Option<(Program, Past)> {
    let mut p = compiled(now)?;
    let past;
    (p.names.who, past) = Names::default().go_on(&p.names, &Past::default(), &nobody).expect("nobody was here before");
    Some((p, past))
}

/// Every version that a game has had, and the number that everybody had in it.
struct Story(Vec<(Drawn, Vec<usize>)>);
impl Story {
    /// The last version that has this one, and where in it.
    fn last(&self, k: usize) -> (usize, usize) {
        let here = |v: usize| Some((v, self.0[v].1.iter().position(|w| *w == k)?));
        (0..self.0.len()).rev().find_map(here).expect("a number that somebody has")
    }
    /// Which file this one was in when that could be told for the last time.
    fn file(&self, k: usize) -> Option<String> {
        self.0.iter().rev().find_map(|(d, who)| d.place(who.iter().position(|w| *w == k)?))
    }
    /// How many there have been.
    fn count(&self) -> usize {
        self.0.iter().flat_map(|v| &v.1).max().map_or(0, |k| k + 1)
    }
    /// Whom somebody named in the last version that has them.
    fn whom(&self, k: usize) -> Vec<usize> {
        let (v, i) = self.last(k);
        let (d, who) = &self.0[v];
        d.all[i].fields.values().map(|f| who[f.1]).collect()
    }
    /// Who everybody would be in a new version. Nothing if somebody has moved and changed at the same time.
    fn who(&self, new: &Drawn) -> Option<Vec<usize>> {
        // Whom somebody names can only be asked when it is known who everybody is. If it is not the same as before after all, it
        // begins again without taking them for the same
        let mut not_back = BTreeSet::new();
        loop {
            let (who, moved, back) = self.unless(&not_back, new)?;
            let is_as_before = |(k, j): &(usize, usize)| {
                self.whom(*k) == new.all[*j].fields.values().map(|f| who[f.1]).collect::<Vec<_>>()
            };
            match back.iter().find(|b| !is_as_before(b)) {
                Some((_, j)) => _ = not_back.insert(*j),
                None => return moved.iter().all(is_as_before).then_some(who),
            }
        }
    }
    /// Who everybody is, who has moved, and who is only back if they name the same ones as before.
    fn unless(
        &self,
        not_back: &BTreeSet<usize>,
        new: &Drawn,
    ) -> Option<(Vec<usize>, Vec<(usize, usize)>, Vec<(usize, usize)>)> {
        let mut next = self.count();
        let everybody: Vec<usize> = (0..next).collect();
        let (mut who, mut moved, mut back) = (vec![usize::MAX; new.all.len()], vec![], vec![]);
        for j in new.order() {
            let (name, place) = (new.all[j].name, new.place(j));
            let had_it = |k: &usize| {
                let (v, i) = self.last(*k);
                self.0[v].0.all[i].name == name
            };
            let was_here = |k: &usize| {
                let (v, i) = self.last(*k);
                self.0[v].0.place(i) == place || self.file(*k) == place
            };
            let looks_like = |k: usize| {
                let (v, i) = self.last(k);
                self.0[v].0.looks(i) == new.looks(j)
            };
            let ever: Vec<usize> = everybody.iter().copied().filter(had_it).collect();
            let (before, mut gone): (Vec<usize>, Vec<usize>) =
                ever.iter().partition(|k| self.last(**k).0 + 1 == self.0.len());
            gone.sort_by_key(|k| std::cmp::Reverse(self.last(*k).0));
            let is_alone = new.all.iter().filter(|o| o.name == name).count() == 1;
            let have_files = |k: usize| place.is_some() && self.file(k).is_some();
            let has_moved = is_alone && before.len() == 1 && have_files(before[0]);
            let is_back = gone.iter().find(|k| was_here(k) && (ever.len() == 1 || place.is_some() && looks_like(**k)));
            who[j] = if let Some(k) = before.iter().find(|k| was_here(k)) {
                *k
            } else if has_moved && looks_like(before[0]) {
                moved.push((before[0], j));
                before[0]
            } else if let Some(k) = is_back.filter(|_| !not_back.contains(&j)) {
                if ever.len() > 1 {
                    back.push((*k, j))
                }
                *k
            } else if is_alone && ever.len() == 1 && !have_files(ever[0]) {
                ever[0]
            } else if has_moved {
                return None;
            } else {
                next += 1;
                next - 1
            }
        }
        Some((who, moved, back))
    }
    /// Whether a running game can go on with that one.
    fn can_become(&self, new: &Drawn, who: &[usize], there: &[String]) -> bool {
        let objects = |d: &Drawn| (0..d.all.len()).filter(|i| d.all[*i].is_object).collect::<Vec<_>>();
        let (old, was) = self.0.last().expect("a version");
        let now = |i: usize| who.iter().position(|w| *w == was[i]);
        // the first one that the host has ever known by this name
        let owner = |called: &str| {
            let has_it = |(d, who): &(Drawn, Vec<usize>)| {
                objects(d).into_iter().find(|i| d.called(*i) == called).map(|i| who[i])
            };
            self.0.iter().find_map(has_it)
        };
        let names = objects(new).into_iter().all(|j| owner(new.called(j)).is_none_or(|k| k == who[j]));
        let level = objects(old).into_iter().all(|i| match now(i).filter(|j| new.all[*j].is_object) {
            Some(j) => new.called(j) == old.called(i) || !there.iter().any(|t| t == old.called(i)),
            None => true,
        });
        let fields = objects(old).into_iter().all(|i| {
            let Some(j) = now(i).filter(|j| new.all[*j].is_object) else { return true };
            let is = new.fields(j);
            old.fields(i).iter().all(|(path, before)| match is.iter().find(|f| f.0 == *path) {
                Some((_, after)) => old.all[*before].name != new.all[*after].name || was[*before] == who[*after],
                None => true,
            })
        });
        names && level && fields
    }
}
impl Drawn {
    /// Everything that is written in there, but not whom it names.
    fn looks(&self, i: usize) -> (bool, usize, Vec<(usize, bool, usize)>) {
        let o = &self.all[i];
        let kind = |(k, (how, who)): (&usize, &(usize, usize))| match self.all[*who].is_object {
            true => (*k, true, 0),
            // a link to a part looks like a link to an object
            false => (*k, *how == 0, *how),
        };
        (o.is_object, o.text, o.fields.iter().map(kind).collect())
    }
    /// The same game with something else in it, or as it was once.
    fn edit(&mut self, r: &mut Rng, story: &Story) {
        let n = self.files.len();
        let i = r.below(self.all.len().max(1));
        match if self.all.is_empty() { 13 } else { r.below(18) } {
            0 => self.files[r.below(n)] = format!("more/f{}", r.below(9)),
            1 => self.files.swap(r.below(n), r.below(n)),
            2..=4 => self.all[i].file = r.below(n),
            5 => self.all[i].text = r.below(3),
            6 | 7 => self.all[i].other = [None, Some(format!("Host{}", r.below(4)))][r.below(2)].clone(),
            8 => self.all[i] = One { other: self.all[i].other.clone(), ..self.one(r, 6) },
            9 | 10 => self.take_out(i),
            11 => self.how = [How::Named, How::MainWithout, How::OneText][r.below(3)],
            12 => *self = story.0[r.below(story.0.len())].0.clone(),
            16 | 17 => self.hide_or_show(i, r),
            _ => {
                let one = self.one(r, 6);
                self.all.push(one)
            }
        }
    }
}
/// What is allowed, and who everybody is then, has to be the same every time. And whatever a game has taken can be taken back:
/// then everybody is who they were.
#[test]
fn an_edit_does_what_the_specification_says() {
    let mut r = Rng(0x2545_f491_4f6c_dd1d);
    let (mut edits, mut taken, mut same, mut moved, mut back, mut texts, mut hiding) = (0, 0, 0, 0, 0, 0, 0);
    for _ in 0..games(600) {
        let mut now = Drawn::new([How::Named, How::Named, How::OneText][r.below(3)]);
        for _ in 0..3 + r.below(5) {
            let one = now.one(&mut r, 6);
            now.all.push(one)
        }
        let Some((mut p, mut past)) = first(&now) else { continue };
        let numbers = Story(vec![]).who(&now).unwrap();
        let mut story = Story(vec![(now.clone(), numbers)]);
        for _ in 0..60 {
            let mut new = now.clone();
            (0..1 + r.below(3)).for_each(|_| new.edit(&mut r, &story));
            let Some(mut q) = compiled(&new) else { continue };
            let there: Vec<String> = p.kinds.iter().map(|k| k.name.to_string()).filter(|_| r.below(3) == 0).collect();
            let got = p.names.go_on(&q.names, &past, &|kind| there.iter().any(|t| t == kind));
            let want = story.who(&new).filter(|who| story.can_become(&new, who, &there));
            let both = || format!("{:#?}\n{:?}\n{:?}\n{got:?}\n{want:?}", story.0, now.files(), new.files());
            assert_eq!(got.is_ok(), want.is_some(), "{}", both());
            edits += 1;
            let (Ok((who, after)), Some(want)) = (&got, &want) else { continue };
            assert_eq!(*who, new.order().iter().map(|i| want[*i]).collect::<Vec<_>>(), "{}", both());
            q.names.who = who.clone();
            // it is the same program if everybody has their place, is called the same and has the same in them
            let (a, b, was) = (now.order(), new.order(), &story.0.last().unwrap().1);
            let is_same = |(i, j): (&usize, &usize)| {
                let (one, other) = (&now.all[*i], &new.all[*j]);
                now.looks(*i) == new.looks(*j)
                    && one.fields.values().map(|f| was[f.1]).eq(other.fields.values().map(|f| want[f.1]))
                    && (!one.is_object || now.called(*i) == new.called(*j))
            };
            let want_same = p.names.who == *who && a.iter().zip(&b).all(is_same);
            assert_eq!(p.names.is_same(&q.names), want_same, "{}", both());
            assert!(!want_same || p.id == q.id);
            same += want_same as u32;
            taken += 1;
            // the same game, and only other things are private
            hiding += (want_same && now.all.iter().zip(&new.all).any(|(a, b)| a.hides != b.hides)) as u32;
            for (j, k) in want.iter().enumerate() {
                match was.iter().position(|w| w == k) {
                    Some(i) => moved += (now.place(i) != new.place(j)) as u32,
                    None => back += (*k < story.count()) as u32,
                }
            }
            texts += (now.how != new.how) as u32;
            if ![now.how, new.how].contains(&How::OneText) {
                let undone = q.names.go_on(&p.names, after, &nobody);
                assert_eq!(undone.map(|u| u.0).as_ref(), Ok(&p.names.who), "taken back: {}", both());
            }
            story.0.push((new.clone(), want.clone()));
            past = after.clone();
            (now, p) = (new, q)
        }
    }
    println!(
        "{edits} edits, {taken} taken, {same} the same program, {moved} have moved, {back} are back, {texts} in another way, {hiding} only hide something else"
    );
    assert!(
        edits > 3000
            && taken > 1000
            && edits - taken > 1000
            && same > 100
            && moved > 100
            && back > 100
            && texts > 100
            && hiding > 100
    )
}

/// Every version that there has been, and who is who in there.
#[derive(Default)]
struct Truth {
    story: Vec<Drawn>,
    /// How many different people and texts there have been.
    next: usize,
    /// Otherwise no two of them ever have the same name.
    share_names: bool,
    /// Whether two of them can have the same written in them.
    look_alike: bool,
    /// How many names there are to choose from.
    names: usize,
    /// Whom the host has known first by which name.
    host: BTreeMap<String, usize>,
    /// Who has which number in the compiler.
    numbers: BTreeMap<usize, usize>,
}
impl Truth {
    fn new_one(&mut self) -> usize {
        self.next += 1;
        self.next - 1
    }
    fn new_text(&mut self, r: &mut Rng) -> usize {
        if self.look_alike { r.below(2) } else { self.new_one() }
    }
    /// The version in which this one was last, and where. Nothing if they are there now.
    fn gone(&self, who: usize) -> Option<(&Drawn, usize)> {
        let here = |d: &Drawn| d.all.iter().position(|o| o.truly == who);
        if here(self.story.last()?).is_some() {
            None
        } else {
            self.story.iter().rev().find_map(|d| Some((d, here(d)?)))
        }
    }
    /// The file that this one was in when that could be told for the last time.
    fn file(&self, who: usize) -> Option<String> {
        self.story.iter().rev().find_map(|d| d.place(d.all.iter().position(|o| o.truly == who)?))
    }
    /// One thing is done, and nothing else at the same time.
    fn edit(&mut self, d: &mut Drawn, r: &mut Rng) {
        let n = d.files.len();
        let i = r.below(d.all.len().max(1));
        match if d.all.is_empty() { 11 } else { r.below(15) } {
            0 => {
                let (f, name) = (r.below(n), format!("more/f{}", r.below(9)));
                if !d.files.contains(&name) {
                    d.files[f] = name
                }
            }
            1 | 2 => d.all[i].file = r.below(n),
            3 => d.all[i].text = self.new_text(r),
            // any name that the host has ever heard is tempting
            4 | 5 => {
                let heard = &self.story[r.below(self.story.len())];
                let k = r.below(heard.all.len().max(1));
                d.all[i].other = match r.below(3) {
                    0 => None,
                    1 => Some(format!("Host{}", r.below(4))),
                    _ => heard.all.get(k).map(|_| heard.called(k).to_string()).filter(|h| h != d.all[i].name),
                }
            }
            6 | 7 => d.take_out(i),
            8 => d.how = [How::Named, How::MainWithout, How::OneText][r.below(3)],
            // a field leads to somebody else
            9 => {
                let to: Vec<usize> = (0..d.all.len()).filter(|k| *k != i && d.all[*k].is_object).collect();
                if let (Some(f), false) = (d.all[i].fields.values_mut().next(), to.is_empty()) {
                    *f = (0, to[r.below(to.len())])
                }
            }
            13 | 14 => d.hide_or_show(i, r),
            // somebody comes back as they were, and maybe to another file
            10 => {
                let who = r.below(self.next);
                let Some((then, at)) = self.gone(who) else { return };
                let mut one = then.all[at].clone();
                for f in one.fields.values_mut() {
                    let Some(k) = d.all.iter().position(|o| o.truly == then.all[f.1].truly) else { return };
                    f.1 = k
                }
                let before = self.file(who);
                d.all.push(one);
                let k = d.all.len() - 1;
                let same = |d: &mut Drawn, f| {
                    d.all[k].file = f;
                    d.place(k).is_none() || before.is_none() || d.place(k) == before
                };
                // nobody can see that somebody has moved while they were gone, so then they count as new
                match (0..n).find(|f| same(d, *f)) {
                    Some(_) if !self.share_names || r.below(3) > 0 => {}
                    None if !self.share_names => _ = d.all.pop(),
                    _ => d.all[k].file = r.below(n),
                }
            }
            _ => {
                let mut one = d.one(r, self.names);
                (one.truly, one.text) = (self.new_one(), self.new_text(r));
                let named =
                    |d: &Drawn| d.all.iter().filter(|o| o.name == one.name).map(|o| o.truly).collect::<Vec<_>>();
                let had: BTreeSet<usize> = self.story.iter().flat_map(named).collect();
                d.all.push(one);
                // This is where the specification decides who somebody is: whoever has a name that only one has ever had, in the
                // file where that one was last, is that one again. A text without a name can be any file
                if let ([who], true) = (&had.iter().copied().collect::<Vec<_>>()[..], had.len() == 1)
                    && self.gone(*who).is_some()
                {
                    let (was, is) = (self.file(*who), d.place(d.all.len() - 1));
                    if was.is_none() || is.is_none() || was == is {
                        return d.all.last_mut().expect("the new one").truly = *who;
                    }
                }
                if !self.share_names && !had.is_empty() {
                    d.all.pop();
                }
            }
        }
    }
}
impl Truth {
    /// A new game with a few of them.
    fn begin(share_names: bool, look_alike: bool, names: usize, r: &mut Rng) -> (Truth, Drawn) {
        let mut truth = Truth { share_names, look_alike, names, ..Default::default() };
        let mut now = Drawn::new([How::Named, How::Named, How::OneText][r.below(3)]);
        for _ in 0..2 + r.below(4) {
            let one = now.one(r, names);
            if share_names || now.all.iter().all(|o| o.name != one.name) {
                now.all.push(One { truly: truth.new_one(), text: truth.new_text(r), ..one })
            }
        }
        (truth, now)
    }
    /// Whether somebody is in a file with a name where another one of the same name has been. If the two look alike, the file says
    /// that this is the other one, and nobody could tell a difference. So such games are not played. A text without a name says
    /// nothing like that.
    fn follows_another(&self, new: &Drawn) -> bool {
        let was_there = |d: &Drawn, j: usize| {
            let is_it = |i: usize| d.all[i].name == new.all[j].name && d.all[i].truly != new.all[j].truly;
            (0..d.all.len()).any(|i| is_it(i) && d.place(i) == new.place(j))
        };
        let another = |j: usize| new.place(j).is_some() && self.story.iter().any(|d| was_there(d, j));
        self.look_alike && (0..new.all.len()).any(another)
    }
    /// Whether nobody is taken for somebody else in this version: every name of the host still means the first one who had it, and
    /// no field leads to another one of the same name than before.
    fn is_right(&self, new: &Drawn) -> bool {
        let now = self.story.last().expect("a version");
        let object = |j: usize| {
            let one = &new.all[j];
            let before = now.all.iter().position(|o| o.truly == one.truly && o.is_object).map(|i| now.fields(i));
            let before: BTreeMap<String, usize> = before.into_iter().flatten().collect();
            let is_same = |(path, to): (String, usize)| {
                let is = &new.all[to];
                before.get(&path).is_none_or(|i| now.all[*i].name != is.name || now.all[*i].truly == is.truly)
            };
            self.host.get(new.called(j)).is_none_or(|first| *first == one.truly)
                && new.fields(j).into_iter().all(is_same)
        };
        (0..new.all.len()).filter(|j| new.all[*j].is_object).all(object)
    }
    /// This version was taken. A number may only stand for one of them. The other way round, somebody can get a new number, because
    /// the compiler could not be certain. Says how many that were.
    fn learn(&mut self, d: Drawn, who: &[usize]) -> usize {
        let mut new = 0;
        for (i, k) in d.order().into_iter().zip(who) {
            let one = &d.all[i];
            new += (!self.numbers.contains_key(k) && self.numbers.values().any(|w| *w == one.truly)) as usize;
            let is = *self.numbers.entry(*k).or_insert(one.truly);
            assert_eq!(is, one.truly, "{} is taken for another one: {:#?}\n{d:?}", one.name, self.story);
            if one.is_object {
                self.host.entry(d.called(i).into()).or_insert(one.truly);
            }
        }
        self.story.push(d);
        new
    }
}
/// Nobody is ever taken for somebody else. If names are shared, an edit can be refused to be on the safe side. If no two of them
/// ever have the same name, everybody stays who they are, and nothing is refused that would be right.
#[test]
fn whoever_makes_the_edits_knows_who_is_who() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    // without shared names, with them, and if those who share them can look alike as well
    for (share_names, look_alike, names) in [(false, false, 12), (true, false, 12), (true, true, 6)] {
        let (mut taken, mut refused, mut for_safety, mut new_numbers) = (0, 0, 0, 0);
        for _ in 0..games(250) {
            let (mut truth, now) = Truth::begin(share_names, look_alike, names, &mut r);
            let Some((mut p, mut past)) = first(&now) else { continue };
            truth.learn(now, &p.names.who);
            for _ in 0..80 {
                let now = truth.story.last().unwrap();
                let mut new = now.clone();
                truth.edit(&mut new, &mut r);
                if truth.follows_another(&new) {
                    continue;
                }
                let Some(mut q) = compiled(&new) else { continue };
                let (got, is_right) = (p.names.go_on(&q.names, &past, &nobody), truth.is_right(&new));
                assert!(got.is_err() || is_right, "{:#?}\n{new:?}", truth.story);
                let Ok((who, after)) = got else {
                    refused += 1;
                    for_safety += is_right as usize;
                    continue;
                };
                new_numbers += truth.learn(new, &who);
                taken += 1;
                q.names.who = who;
                (p, past) = (q, after)
            }
            assert!(share_names || for_safety + new_numbers == 0, "{:#?}", truth.story)
        }
        println!(
            "{taken} taken, {new_numbers} counted as somebody new. {refused} refused, {for_safety} of them would have been right"
        );
        assert!(taken > 5000 && refused > 100 && (!share_names || new_numbers > 50))
    }
}

/// The same edits in a world that runs. Its twin only hears of those that are taken, and nobody can tell the two apart. So a refused
/// edit leaves nothing behind, and nothing that counts for a later one either.
#[test]
fn a_refused_edit_leaves_nothing_behind() {
    fn state(w: &World) -> (u64, Vec<Event>, [usize; 3]) {
        (w.hash(), w.events(), [w.kept().versions, w.kept().kinds, w.kept().texts])
    }
    let mut r = Rng(0xd1b5_4a32_d192_ed03);
    let (mut taken, mut by_name, mut by_runtime) = (0, 0, 0);
    while taken < 20 || by_name < 8 || by_runtime < 8 {
        let (mut truth, now) = Truth::begin(true, false, 4, &mut r);
        let Some((mut p, mut past)) = first(&now) else { continue };
        let [mut w, mut twin] = [(); 2].map(|_| World::new(now.files(), Options::default()).unwrap());
        truth.learn(now, &p.names.who);
        for _ in 0..40 {
            for k in p.kinds.iter().filter(|_| r.below(3) == 0) {
                for w in [&mut w, &mut twin] {
                    match w.all(&k.name).first() {
                        Some(one) => assert!(w.despawn(*one)),
                        None => assert!(w.spawn(&k.name, "", 0).is_some()),
                    }
                }
            }
            assert!(w.tick(&[]) && twin.tick(&[]));
            assert_eq!(state(&w), state(&twin));
            let mut new = truth.story.last().unwrap().clone();
            truth.edit(&mut new, &mut r);
            let Some(mut q) = compiled(&new) else { continue };
            let fits = p.names.go_on(&q.names, &past, &|kind| !w.all(kind).is_empty());
            // compiling takes the time here, so most of those that nobody could mind are left out
            let stays = |k: &Kind| w.all(&k.name).is_empty() || q.kinds.iter().any(|o| o.name == k.name);
            if fits.is_ok() && p.kinds.iter().all(stays) && r.below(3) > 0 {
                continue;
            }
            match (w.reload(new.files()), fits) {
                (Ok(()), Ok((who, after))) => {
                    twin.reload(new.files()).expect("the other one has taken it");
                    truth.learn(new, &who);
                    q.names.who = who;
                    (p, past) = (q, after);
                    taken += 1
                }
                (Err(why), Err(names)) => {
                    assert_eq!((why.field, why.message), (names.field, names.message));
                    by_name += 1
                }
                // it has reasons of its own, such as a kind that is still in the level
                (Err(_), Ok(_)) => by_runtime += 1,
                (Ok(()), Err(why)) => panic!("{why:?}\n{:#?}\n{new:?}", truth.story),
            }
            assert_eq!(state(&w), state(&twin))
        }
    }
    println!("{taken} taken, {by_name} refused because of a name, and {by_runtime} for other reasons")
}
