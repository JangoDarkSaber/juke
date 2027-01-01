//! Who everybody in a game is, and what others call them. Three things are kept apart here:
//!
//! - **Who somebody is:** the file that an object or a part is written in, and its name there. No alias changes that, and live
//!   edits go by it.
//! - **What a file calls them:** that name, or the one that this file gives them with `as`. Nobody else knows it.
//! - **What the host calls an object:** its name, or the one that the main file gives it. Before that, the `main.jk` of a library
//!   says what its objects are called outside.
//!
//! What is private in a file is nobody else's business, and what is inside of a library is that of the library alone. So other
//! files do not know it at all. The main file can still say what the host calls such an object, because the host has to tell
//! objects apart. Its code cannot use that name either.
//!
//! Here, everybody gets a name that is there once, such as `Health#3`, and nothing after this knows another one. Nobody can
//! write that. So nobody is taken for somebody else, and a message can use the names of the file that it is about.
//!
//! A world also remembers everybody who has ever been in it (`Past`), so that several edits cannot do what one may not.
use crate::check::is_taken;
use crate::files::Uses;
use crate::identity;
use crate::libraries::{Step, can_use, main_of, needs_this, of, opens, who_uses_whom};
use crate::syntax::{Alias, At, Ex, Expr, Name, Over, Res, St, Stmt, Thing, fail};
use crate::world::Refusal;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{Display, Formatter};
use std::sync::Arc;

mod advice;
mod reached;
use advice::{Game, code_says, then_it_means};
use reached::reached;

/// Who somebody is.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Id {
    /// As the host calls the file, as in `enemies/wolf.jk`. None if the whole game is one text without a name, because nobody
    /// knows which file that is, or whether it is one.
    pub file: Option<Arc<str>>,
    pub name: Name,
}
impl Id {
    /// Which file it is in, as a message says it.
    fn place(&self) -> &str {
        match self.file.as_deref() {
            None => "a file without a name",
            Some("") => "the main file",
            Some(file) => file,
        }
    }
}
impl Display for Id {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        write!(f, "{} in {}", self.name, self.place())
    }
}
/// An object or a part.
#[derive(Clone, PartialEq, Debug)]
pub struct Somebody {
    pub id: Id,
    pub is_object: bool,
    pub at: At,
    /// What the host calls an object, and where the game says so. The number of the program has this for parts as well.
    pub called: (Name, At),
    /// Everything that is written in there, as identity.rs writes it down, with a gap for everybody whom it names, and who
    /// they are.
    written: (Vec<u8>, Vec<usize>),
}
/// A field of an object that is a part, leads to somebody or keeps them.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    /// Whose it is, by the place among all, and which one, as in `health.by`.
    pub of: usize,
    pub path: String,
    /// Who is in there.
    pub who: usize,
    pub line: u32,
}
/// Everybody in a game, in the order of the game. Parts of a library that it does not reach come behind all of that.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Names {
    pub all: Vec<Somebody>,
    /// How many of them it reaches. Only they are in the number of the program.
    pub reached: usize,
    pub fields: Vec<Field>,
    /// The numbers that they have in the world that runs this. Nothing as long as none does.
    pub who: Vec<usize>,
}
/// Everybody who has ever been in a world. Each has a number there, which stays the same for as long as the game runs.
#[derive(Clone, Debug, Default)]
pub struct Past {
    /// Where each was last. A text without a name does not say that, so whoever has been in a file is still known by it.
    last: Vec<Id>,
    /// Who has been taken out. The last one is at the end.
    gone: Vec<Gone>,
    /// Whom the host has known by which name. No name ever comes to mean somebody else.
    host: BTreeMap<Name, usize>,
}
#[derive(Clone, Debug)]
struct Gone {
    who: usize,
    /// Where that was, also if it was in a text without a name.
    id: Id,
    /// What was written in there, and the numbers of everybody whom it named.
    written: (Vec<u8>, Vec<usize>),
}

/// A file of the game, as the parser has read it.
pub(crate) struct Read<'f> {
    /// Its name with and without `.jk`.
    pub file: &'f str,
    pub path: &'f str,
    /// Where it begins.
    pub first: At,
    pub named: Vec<(Name, At)>,
    pub aliases: Vec<Alias>,
    /// Files are known by their places among all of them.
    pub uses: Uses,
    pub steps: Vec<Step>,
}
/// Whom a name in a file can mean, by their places among all.
enum Found {
    One(usize),
    /// Several files that this one uses have that name. They are in the order in which it uses them.
    Several(Vec<usize>),
    /// What the main file calls an object of another file that its code cannot use. That is only for the host.
    Host(usize),
}
/// What somebody is called, and where that is said.
type Called = (Name, At);
/// What each file calls whom.
pub(crate) struct Scopes {
    ids: Vec<Id>,
    knows: Vec<BTreeMap<Name, Found>>,
    aliases: Vec<BTreeMap<usize, Called>>,
    /// What everybody is called outside of their library. That is their own name, unless the library says something else.
    outside: Vec<Called>,
    /// Who has which place in the end, and so which number behind their name. Here, everybody is where the files put them.
    order: Vec<usize>,
}

/// Finds out whom every name means. After that, everybody has the same name everywhere, and whoever the game does not reach is at
/// the end. `home` has the file of each. If this is no game yet, it can be a library by itself, and then the main file of a game
/// is still to come.
pub(crate) fn settle(read: &[Read], home: &[usize], tree: &mut Vec<Thing>, is_game: bool) -> Res<(Names, Scopes)> {
    let mut scopes = look_up(read, home, tree)?;
    every_name_is_clear(&Game { read, home, tree, scopes: &scopes })?;
    nobody_shares_a_name_outside(&Game { read, home, tree, scopes: &scopes })?;
    let reached = reached(read, home, tree, &scopes);
    let given = name_for_the_host(&Game { read, home, tree, scopes: &scopes }, &reached, is_game)?;
    let (first, last): (Vec<usize>, Vec<usize>) = (0..tree.len()).partition(|i| reached[*i]);
    scopes.order = [&first[..], &last].concat();
    rename(home, tree, &scopes, &reached);
    let mut all: Vec<Option<Thing>> = tree.drain(..).map(Some).collect();
    tree.extend(scopes.order.iter().map(|i| all[*i].take().expect("everybody has one place")));
    let mut names = Names { reached: first.len(), ..Default::default() };
    for (i, t) in scopes.order.iter().zip(tree) {
        let (id, called) = (scopes.ids[*i].clone(), given[*i].clone());
        t.called = called.0.clone();
        names.all.push(Somebody { id, is_object: !t.is_part, at: t.at, called, written: identity::apart(t) })
    }
    Ok((names, scopes))
}
/// Where in the list everybody with this name is.
fn by_name<'a>(all: impl Iterator<Item = &'a Id>) -> BTreeMap<&'a Name, Vec<usize>> {
    let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
    all.enumerate().for_each(|(i, id)| out.entry(&id.name).or_default().push(i));
    out
}
/// What is in each file by itself.
type Own = Vec<BTreeMap<Name, usize>>;
/// What each file calls whom.
fn look_up(read: &[Read], home: &[usize], tree: &[Thing]) -> Res<Scopes> {
    let has_files = read.len() > 1 || read.iter().any(|r| !r.file.is_empty());
    let file = |f: usize| has_files.then(|| read[f].file.into());
    let ids = tree.iter().zip(home).map(|(t, f)| Id { file: file(*f), name: t.name.clone() });
    let mut all = Scopes {
        ids: ids.collect(),
        knows: read.iter().map(|_| BTreeMap::new()).collect(),
        aliases: vec![BTreeMap::new(); read.len()],
        outside: tree.iter().map(|t| (t.name.clone(), t.at)).collect(),
        order: vec![],
    };
    let mut own: Own = vec![BTreeMap::new(); read.len()];
    for (i, t) in tree.iter().enumerate() {
        // if there are two in one file, both get the name of the first one, and the checker finds them
        own[home[i]].entry(t.name.clone()).or_insert(i);
    }
    // the main file of a game goes by what the `main.jk` of a library calls its objects, so libraries come first
    let (libraries, others): (Vec<usize>, Vec<usize>) = (0..read.len()).partition(|f| of(read[*f].file).is_some());
    for &f in &libraries {
        (all.knows[f], all.aliases[f]) = knows(&Game { read, home, tree, scopes: &all }, &own, f)?
    }
    for main in libraries.into_iter().filter(|f| opens(read[*f].file).is_some()) {
        let is_ours = |i: &usize| !tree[*i].is_part && of(read[home[*i]].file) == of(read[main].file);
        all.aliases[main].iter().filter(|a| is_ours(a.0)).for_each(|(i, called)| all.outside[*i] = called.clone())
    }
    for f in others {
        (all.knows[f], all.aliases[f]) = knows(&Game { read, home, tree, scopes: &all }, &own, f)?
    }
    Ok(all)
}
/// What this file calls whom: first what it says itself, and then what is public in the files that it uses.
fn knows(game: &Game, own: &Own, f: usize) -> Res<(BTreeMap<Name, Found>, BTreeMap<usize, Called>)> {
    let Game { read, home, tree, scopes } = *game;
    let (r, ids) = (&read[f], &scopes.ids);
    let (mut says, mut aliases): (_, BTreeMap<usize, Called>) = (own[f].clone(), BTreeMap::new());
    let file_of = |a: &Alias| read.iter().position(|o| *o.path == *a.of).expect("a file that was read");
    let is_for_code = |i: usize| home[i] == f || !tree[i].is_private && can_use(r.file, read[home[i]].file);
    for alias @ Alias { from: (from, from_at), to: (to, at), .. } in &r.aliases {
        let i = match game.whom(own, f, file_of(alias), from) {
            Ok(i) => i,
            Err(why) => return fail(why, *from_at),
        };
        if let Some((name, _)) = aliases.insert(i, (to.clone(), *at)) {
            return fail(format!("{} already has another name in this file: {name}", ids[i]), *at);
        }
        let (mut who, mut other, mut at) = (i, says.insert(to.clone(), i), *at);
        // If code here can only mean this one, and not the other one, that one gets another name
        if let Some(o) = other.filter(|o| !is_for_code(*o) && is_for_code(i)) {
            at = r.aliases.iter().find(|a| a.to.0 == *to).expect("where it got its name").to.1;
            (who, other) = (o, Some(i))
        }
        let why = match other {
            Some(o) if home[o] == f => {
                format!("there is {} {to} in this file", if tree[o].is_part { "a part" } else { "an object" })
            }
            Some(o) => format!("{to} is {} in this file", ids[o]),
            None if is_taken(to) => format!("{to} is something that Juke brings with it"),
            None => continue,
        };
        let (id, how) = (&ids[who], game.another(f, who));
        // If code here cannot use the one that gets another name, it cannot have meant that one. And if more than one is left after
        // that, the name still means nobody
        let given = r.aliases.iter().filter(|a| a.to.0 == *to).filter_map(|a| own[file_of(a)].get(&a.from.0));
        let left = given.chain(own[f].get(to)).filter(|i| **i != who && is_for_code(**i)).count();
        let then = match other {
            Some(o) if code_says(r, to) && is_for_code(who) && left == 1 => then_it_means(to, &ids[o]),
            _ => String::new(),
        };
        return fail(format!("{why}, so {id} needs another name here, such as {how}{then}"), at);
    }
    let mut open: BTreeMap<&Name, Vec<usize>> = BTreeMap::new();
    let is_open = |i: &usize| !tree[*i].is_private && !aliases.contains_key(i);
    for (name, i) in r.uses.iter().flat_map(|u| &own[u.0]).filter(|n| is_open(n.1)) {
        open.entry(name).or_default().push(*i)
    }
    let found = |all: Vec<usize>| if let [i] = all[..] { Found::One(i) } else { Found::Several(all) };
    let mut knows: BTreeMap<Name, Found> = open.into_iter().map(|(name, all)| (name.clone(), found(all))).collect();
    for (name, i) in says {
        knows.insert(name, if is_for_code(i) { Found::One(i) } else { Found::Host(i) });
    }
    Ok((knows, aliases))
}
/// Whoever names somebody has to know who that is. Files that decide the order come before those that they decide about. So a
/// message that proposes something for one of them can rely on the names in there.
fn every_name_is_clear(game: &Game) -> Res<()> {
    let Game { read, home, tree, scopes } = *game;
    let anywhere = by_name(scopes.ids.iter());
    for (f, r) in read.iter().enumerate() {
        let (knows, aliases) = (&scopes.knows[f], &scopes.aliases[f]);
        let file = |i: usize| read[home[i]].file;
        let hidden = |i: usize| only_for(&scopes.ids[i].name, r.file, file(i));
        for (name, at) in &r.named {
            let all = match (knows.get(name), anywhere.get(name)) {
                (Some(Found::One(_)), _) => continue,
                (_, all) => all.map_or(&[][..], |a| a),
            };
            let is_open = |i: &usize| !tree[*i].is_private && can_use(r.file, file(*i));
            let goes_round = |i: &usize| needs_this(read, r.file, file(*i));
            let (round, there): (Vec<usize>, Vec<usize>) =
                all.iter().copied().filter(is_open).partition(|i| goes_round(i).is_some());
            let why = match (knows.get(name), &there[..]) {
                (Some(Found::One(_)), _) => continue,
                (Some(Found::Host(i)), _) => format!("{name} is only a name for the host. {}", hidden(*i)),
                // one in a file that this one uses is more likely to be meant
                (None, []) => match (&round[..], all.iter().find(|i| game.uses(f, **i)).or(all.first())) {
                    ([i, ..], _) => {
                        let way = goes_round(i).map_or(String::new(), |way| who_uses_whom(&way));
                        format!("{name} is in {}, and {way}. Libraries cannot use each other in a circle", file(*i))
                    }
                    (_, Some(i)) => hidden(*i),
                    _ => continue,
                },
                (Some(Found::Several(here)), _) => {
                    let files: Vec<&str> = here.iter().map(|i| file(*i)).collect();
                    let how = game.with_another(f, *here.last().expect("there are several"));
                    let (who, then) = match here[..] {
                        [first, _] => ("one", then_it_means(name, &scopes.ids[first])),
                        // after this line, more than one is left, and the name still means nobody
                        _ => ("all but one", String::new()),
                    };
                    let all = files.join(" and in ");
                    format!("{name} is in {all}. Give {who} of them another name, as in {how}{then}")
                }
                (None, [i, ..]) if aliases.contains_key(i) => {
                    format!("{} is called {} in this file", scopes.ids[*i], aliases[i].0)
                }
                (None, [i, ..]) => {
                    let files: Vec<String> = there.iter().map(|i| format!("{}.jk", read[home[*i]].path)).collect();
                    let it = if there.len() > 1 { "the first one" } else { "it" };
                    format!("{name} is in {}. {}", files.join(" and in "), game.use_it(f, home[*i], name, it))
                }
            };
            return fail(why, *at);
        }
    }
    Ok(())
}
/// Why code in one file cannot use something in another one, as in "`water` is private in `crops.jk`, so only that file can use
/// it".
pub(crate) fn only_for(name: &str, from: &str, file: &str) -> String {
    let place = if file.is_empty() { "the main file" } else { file };
    match of(file) {
        _ if can_use(from, file) => format!("{name} is private in {place}, so only that file can use it"),
        Some(library) => format!("{name} is inside of the library {library}, so only that library can use it"),
        None => format!("{name} is in {place}, and a library cannot use files of the game"),
    }
}
/// A host hears of every object in a library, also of those that are inside, and it has to tell them apart. So each of them has a
/// name of its own, next to what others can use in `main.jk`. Then the main file of a game can name each of them. If a library
/// does not do that, it is wrong in every game.
fn nobody_shares_a_name_outside(game: &Game) -> Res<()> {
    let Game { read, home, tree, scopes } = *game;
    let mains: BTreeMap<&str, usize> = (0..read.len()).filter_map(|f| Some((opens(read[f].file)?, f))).collect();
    let is_open = |i: &usize| tree[*i].is_part && !tree[*i].is_private && opens(read[home[*i]].file).is_some();
    let name = |i: usize| (of(read[home[i]].file), &scopes.outside[i].0);
    let mut taken: BTreeMap<(Option<&str>, &Name), usize> =
        (0..tree.len()).filter(is_open).map(|i| (name(i), i)).collect();
    for i in (0..tree.len()).filter(|i| !tree[*i].is_part) {
        // whoever looks at another file of a library by itself can do so without its `main.jk`
        let Some(main) = name(i).0.and_then(|library| mains.get(library)) else { continue };
        let other = taken.insert(name(i), i);
        if let Some(other) = other.filter(|o| scopes.ids[*o] != scopes.ids[i]) {
            let (why, at) = game.both_would_be(*main, true, name(i).1, [other, i]);
            return fail(why, at);
        }
    }
    Ok(())
}
/// Finds out what the host calls everybody, and where the game says so. The host has to tell objects apart, so nobody can have the
/// name of another one. It never hears of parts. But the number of the program has to say which of them is meant, so one whose name
/// is taken gets a number behind it. Whoever is not in there takes no name away from whoever is.
fn name_for_the_host(game: &Game, reached: &[bool], is_game: bool) -> Res<Vec<Called>> {
    let Game { read, home, tree, scopes } = *game;
    let (mut all, mut taken): (_, BTreeMap<Name, usize>) = (scopes.outside.clone(), BTreeMap::new());
    let library = |i: usize| of(read[home[i]].file);
    // Nobody but the main file of a game can tell apart what comes from different libraries. So that is no mistake of a library
    let is_for_a_game = |i: usize, o: usize| !is_game && of(read[0].file).is_some() && library(i) != library(o);
    for i in (0..tree.len()).filter(|i| !tree[*i].is_part) {
        if let Some(called) = scopes.aliases.first().and_then(|main| main.get(&i)) {
            all[i] = called.clone()
        }
        let other = taken.insert(all[i].0.clone(), i);
        if let Some(other) = other.filter(|o| scopes.ids[*o] != scopes.ids[i] && !is_for_a_game(i, *o)) {
            let (why, at) = game.both_would_be(0, false, &all[i].0, [other, i]);
            return fail(why, at);
        }
    }
    let parts = |is: bool| (0..tree.len()).filter(move |i| tree[*i].is_part && reached[*i] == is);
    for i in parts(true).chain(parts(false)) {
        let (mut name, mut n) = (tree[i].name.clone(), 1);
        while taken.contains_key(&name) {
            n += 1;
            name = format!("{} {n}", tree[i].name).into()
        }
        taken.insert(name.clone(), i);
        all[i] = (name, tree[i].at)
    }
    Ok(all)
}
/// Gives everybody a name that is there once, wherever they are named.
fn rename(home: &[usize], tree: &mut [Thing], scopes: &Scopes, reached: &[bool]) {
    let mut once: Vec<Name> = scopes.ids.iter().map(|id| id.name.clone()).collect();
    scopes.order.iter().enumerate().for_each(|(n, i)| once[*i] = format!("{}#{n}", once[*i]).into());
    let who = |f: usize, n: &Name| match scopes.knows[f].get(n) {
        Some(Found::One(i)) => Some(*i),
        _ => None,
    };
    // the parts that somebody keeps in a list, and those that somebody does whom the game reaches
    let (mut kept, mut kept_by_reached) = (BTreeSet::new(), BTreeSet::new());
    for (i, t) in tree.iter().enumerate() {
        let lists = t.fields.iter().filter_map(|x| x.ty.as_ref()).filter(|t| t.list);
        for part in lists.filter_map(|t| who(home[i], &t.name)).filter(|i| tree[*i].is_part) {
            kept.insert(part);
            if reached[i] {
                kept_by_reached.insert(part);
            }
        }
    }
    for (i, t) in tree.iter_mut().enumerate() {
        let kept = if reached[i] { &kept_by_reached } else { &kept };
        named_in(t, &mut |n, can_be_a_call| {
            // `Coin()` is a new part if a list keeps those, and a call otherwise, as in the checker
            if let Some(i) = who(home[i], n).filter(|i| !can_be_a_call || kept.contains(i)) {
                *n = once[i].clone()
            }
        })
    }
}
/// Where somebody is among all, by a name that `rename` has given: 3 for `Health#3`.
pub(crate) fn place(name: &str) -> Option<usize> {
    name.split_once('#')?.1.parse().ok()
}
/// The same text with the names that everybody has in their own file: `Health` for `Health#3`.
pub(crate) fn plain(text: &str) -> String {
    let mut parts = text.split('#');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, p| out + p.trim_start_matches(|c: char| c.is_ascii_digit()))
}
/// Every place in an object or a part that names one, also itself, and whether it could be the call of a function as well.
fn named_in(t: &mut Thing, one: &mut dyn FnMut(&mut Name, bool)) {
    one(&mut t.name, false);
    t.fields.iter_mut().filter_map(|f| f.ty.as_mut()).for_each(|t| one(&mut t.name, false));
    for f in &mut t.funs {
        f.params.iter_mut().for_each(|p| one(&mut p.1.name, false));
        in_block(&mut f.body, one)
    }
}
fn in_block(b: &mut [Stmt], one: &mut dyn FnMut(&mut Name, bool)) {
    for s in b {
        match &mut s.kind {
            // whatever stands by itself or behind `start` is a call in any case
            St::Do(Expr { kind: Ex::Call(f, with), .. }) | St::Start(Expr { kind: Ex::Call(f, with), .. }) => {
                in_expr(f, one);
                with.iter_mut().for_each(|x| in_expr(x, one))
            }
            St::Let(_, x) | St::Wait(x) | St::Start(x) | St::Stop(x) | St::Needs(x) | St::Destroy(x) | St::Do(x) => {
                in_expr(x, one)
            }
            St::Return(x) => x.iter_mut().for_each(|x| in_expr(x, one)),
            St::Set(to, _, x) => [to, x].into_iter().for_each(|x| in_expr(x, one)),
            St::If(x, yes, no) => {
                in_expr(x, one);
                in_block(yes, one);
                in_block(no, one)
            }
            St::While(x, body) => {
                in_expr(x, one);
                in_block(body, one)
            }
            St::Each(_, over, body) => {
                match over {
                    Over::All(t) => one(&mut t.name, false),
                    Over::List(x) => in_expr(x, one),
                    Over::Count(from, to) => [from, to].into_iter().for_each(|x| in_expr(x, one)),
                }
                in_block(body, one)
            }
            St::Break | St::Continue => {}
        }
    }
}
fn in_expr(x: &mut Expr, one: &mut dyn FnMut(&mut Name, bool)) {
    match &mut x.kind {
        Ex::Num(..) | Ex::Text(_) | Ex::Name(_) => {}
        Ex::Dot(x, _) | Ex::Neg(x) | Ex::Not(x) => in_expr(x, one),
        Ex::Bin(_, a, b) | Ex::At(a, b) => [a, b].into_iter().for_each(|x| in_expr(x, one)),
        Ex::Call(f, with) => {
            match (&mut f.kind, with.first_mut().map(|x| &mut x.kind)) {
                (Ex::Name(n), None) => one(n, true),
                (Ex::Name(all), Some(Ex::Name(n))) if &**all == "all" => one(n, false),
                _ => in_expr(f, one),
            }
            with.iter_mut().for_each(|x| in_expr(x, one))
        }
        Ex::Make(n, given, place) => {
            one(n, false);
            given.iter_mut().map(|g| &mut g.1).chain(place.as_deref_mut()).for_each(|x| in_expr(x, one))
        }
        Ex::New(n, given) => {
            one(n, false);
            given.iter_mut().for_each(|g| in_expr(&mut g.1, one))
        }
    }
}
impl Scopes {
    /// A message about something in this file, with the names that everybody has there.
    pub(crate) fn say(&self, file: usize, message: &str) -> String {
        let mut parts = message.split('#');
        let mut out = parts.next().unwrap_or_default().to_string();
        for part in parts {
            let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
            let place = part[..digits].parse().ok().and_then(|n: usize| self.order.get(n).copied());
            let Some(i) = place.filter(|i| out.ends_with(&*self.ids[*i].name)) else {
                out = out + "#" + part;
                continue;
            };
            out.truncate(out.len() - self.ids[i].name.len());
            let name = self.calls(file, i);
            // "a Health" can become "an Energy"
            for a in ["a ", "an "] {
                if out.strip_suffix(a).is_some_and(|o| o.is_empty() || o.ends_with(' ')) {
                    out.truncate(out.len() - a.len());
                    out += crate::check::one(&name).strip_suffix(&*name).unwrap_or_default();
                    break;
                }
            }
            out = out + &name + &part[digits..]
        }
        out
    }
    fn calls(&self, file: usize, i: usize) -> String {
        let id = &self.ids[i];
        let has_it_alone = || self.ids.iter().filter(|o| o.name == id.name).count() == 1;
        match (self.aliases[file].get(&i), self.knows[file].get(&id.name)) {
            (Some((name, _)), _) => name.to_string(),
            (_, Some(Found::One(k))) if *k == i => id.name.to_string(),
            // this file does not know them, and nobody else could be meant
            (_, None) if has_it_alone() => id.name.to_string(),
            _ => id.to_string(),
        }
    }
}

impl Names {
    /// Notes who is in the fields of every object, and of its parts. Only for a tree that has been checked: no part contains
    /// itself there.
    pub(crate) fn and_fields(mut self, tree: &[Thing]) -> Names {
        // an object, or a part of it, and what the names of its fields begin with
        let mut open: VecDeque<(usize, usize, String)> =
            (0..tree.len()).filter(|i| !tree[*i].is_part).map(|i| (i, i, String::new())).collect();
        while let Some((of, holds, before)) = open.pop_front() {
            for f in &tree[holds].fields {
                let Some((is_link, who)) = f.ty.as_ref().and_then(|t| Some((t.maybe, place(&t.name)?))) else {
                    continue;
                };
                let path = format!("{before}{}", f.name);
                if !is_link && tree[who].is_part {
                    open.push_back((of, who, format!("{path}.")))
                }
                self.fields.push(Field { of, path, who, line: f.at.line })
            }
        }
        self
    }
    /// Every object, with its place among all.
    fn objects(&self) -> impl Iterator<Item = (usize, &Somebody)> {
        self.all.iter().enumerate().filter(|(_, s)| s.is_object)
    }
    /// Whom somebody names, by their numbers.
    fn whom(&self, i: usize) -> Vec<usize> {
        self.all[i].written.1.iter().map(|w| self.who[*w]).collect()
    }
    /// Who everybody in a newer version is. That has to be certain, and whoever could be another one is somebody new:
    ///
    /// - Whoever has the same name in the same file as before is the same one, whatever is written in there now.
    /// - If one had a name before, and one has it now, but in another file, that one has moved. Nothing else may have changed.
    /// - Whoever was taken out can come back to that file. If others have ever had the name, everything has to be as it was.
    /// - A text without a name does not say where anybody is, unless they were in one right before it. So the name has to do, and
    ///   nobody else may ever have had it. It does not help if everything is as it was: another one can look the same, and there
    ///   is no file to tell the two apart.
    ///
    /// Gives back whoever has moved and is not the same any more. If nobody can be certain of that, because of somebody whom that one
    /// names, that is the last one.
    fn who(&self, new: &Names, past: &Past) -> Result<Vec<usize>, (usize, usize, Option<usize>)> {
        let (before, now) = (by_name(self.all.iter().map(|s| &s.id)), by_name(new.all.iter().map(|s| &s.id)));
        let ever = by_name(past.last.iter());
        let (mut who, mut moved) = (vec![], vec![]);
        let mut back: Vec<(Option<usize>, usize, Vec<usize>)> = vec![];
        for (j, s) in new.all.iter().enumerate() {
            let [before, now, ever] = [&before, &now, &ever].map(|all| all.get(&s.id.name).map_or(&[][..], |a| a));
            let was_here = |k: usize, was: &Id| *was == s.id || past.last[k] == s.id;
            let have_files = |k: usize| s.id.file.is_some() && past.last[k].file.is_some();
            let from = match (before, now) {
                ([i], [_]) if have_files(self.who[*i]) => Some(*i),
                _ => None,
            };
            let is_as_it_was = |g: &Gone| s.id.file.is_some() && g.written.0 == s.written.0;
            let is_back = |g: &&Gone| was_here(g.who, &g.id) && (ever.len() == 1 || is_as_it_was(g));
            // nothing in the world has ever come from a part that the game did not reach, or goes on in one that it does not reach
            // now. So nobody has to know whether that is still the same one, and it can be somebody new
            let has_to_be = from.filter(|i| *i < self.reached && j < new.reached);
            who.push(if let Some(i) = before.iter().find(|i| was_here(self.who[**i], &self.all[**i].id)) {
                Some(self.who[*i])
            } else if let Some(i) = from.filter(|i| self.all[*i].written.0 == s.written.0) {
                match has_to_be {
                    Some(_) => moved.push((i, j)),
                    None => back.push((None, j, self.whom(i))),
                }
                Some(self.who[i])
            } else if let Some(g) = past.gone.iter().rfind(is_back) {
                if ever.len() > 1 {
                    back.push((has_to_be, j, g.written.1.clone()))
                }
                Some(g.who)
            } else if let ([_], [k]) = (now, ever)
                && !have_files(*k)
            {
                Some(*k)
            } else if let Some(i) = has_to_be {
                return Err((i, j, None));
            } else {
                None
            })
        }
        // If everything has to be as it was, the same ones have to be named as well, and only now it is known who they are. Whoever
        // names somebody else is not back, and then whoever names that one is not back either
        let names = |who: &[Option<usize>], j: usize, whom: &[usize]| {
            new.all[j].written.1.iter().map(|w| who[*w]).eq(whom.iter().map(|k| Some(*k)))
        };
        // Somebody of the same name, and nobody knows who that is, because several had this name before already. Then it does not
        // help to do one after the other
        let unclear = |who: &[Option<usize>], j: usize, whom: &[usize]| {
            let mut all = new.all[j].written.1.iter().zip(whom);
            let is_unclear = |(w, k): &(&usize, &usize)| {
                let name = &new.all[**w].id.name;
                let had_it = before.get(name).is_some_and(|all| all.len() > 1) && past.last[**k].name == *name;
                who[**w].is_none() && had_it && !who.contains(&Some(**k))
            };
            all.find(is_unclear).map(|(w, _)| *w)
        };
        while let Some(n) = back.iter().position(|(_, j, whom)| !names(&who, *j, whom)) {
            let (from, j, whom) = back.remove(n);
            if let Some(i) = from {
                return Err((i, j, unclear(&who, j, &whom)));
            }
            who[j] = None
        }
        if let Some((i, j)) = moved.into_iter().find(|(i, j)| !names(&who, *j, &self.whom(*i))) {
            return Err((i, j, unclear(&who, j, &self.whom(i))));
        }
        let mut next = past.last.len()..;
        Ok(who.into_iter().map(|k| k.or_else(|| next.next()).expect("there is no last number")).collect())
    }
    /// Whether this is the same program: the same everybody, in the same order, and with the same in them. That is about those who
    /// are reached, because nothing that runs has anything to do with the others.
    pub fn is_same(&self, new: &Names) -> bool {
        let [(a, who), (b, others)] = [self, new].map(|n| (&n.all[..n.reached], n.who.get(..n.reached)));
        let is_same = |(a, b): (&Somebody, &Somebody)| a.called.0 == b.called.0 && a.written == b.written;
        who == others && a.len() == b.len() && a.iter().zip(b).all(is_same)
    }
    /// Whether a game that runs can go on with this version, as far as names go, and who everybody in there is then. Neither
    /// a name that the host has once known nor a field may come to mean somebody else.
    pub fn go_on(
        &self,
        new: &Names,
        past: &Past,
        in_level: &dyn Fn(&str) -> bool,
    ) -> Result<(Vec<usize>, Past), Refusal> {
        let refuse = |field: &str, at: At, message: String| {
            Err(Refusal { line: at.line, col: at.col, field: field.into(), message, ..Default::default() })
        };
        let who = match self.who(new, past) {
            Ok(who) => who,
            Err((i, j, unclear)) => {
                let (was, s) = (&past.last[self.who[i]], &new.all[j]);
                let (why, how) = match unclear {
                    Some(w) => {
                        let how = "Several have had that name, so it is not certain that this is still the same one";
                        (format!("names {}", new.all[w].id.name), how)
                    }
                    None => {
                        let how = "Save the move by itself first, and the change after that";
                        ("is not the same any more".into(), how)
                    }
                };
                return refuse(&was.name, s.at, format!("{was} has become {}, and {why}. {how}", s.id));
            }
        };
        for (j, Somebody { id, called: (called, at), .. }) in new.objects() {
            let Some(first) = past.host.get(called).filter(|k| **k != who[j]) else { continue };
            let was = &past.last[*first];
            let (is, how) = if was == id && id.file.is_some() {
                let how = "Bring it back as it was first, and save the change after that. If this is another one, it needs another name";
                ("which was taken out, and it is not certain that this is the same one".to_string(), how)
            } else {
                let how = "A name cannot come to mean another object while the game runs. Use another one, or start the game again";
                let is = if was == id { "this could be another one".into() } else { format!("it would be {id}") };
                (format!("and {is} now"), how)
            };
            return refuse(called, *at, format!("for the host, {called} is {was}, {is}. {how}"));
        }
        let now: BTreeMap<usize, &Somebody> = who.iter().copied().zip(&new.all).collect();
        for (i, Somebody { id, called: (was, _), .. }) in self.objects() {
            // an object that is gone, or a part now, is up to the runtime
            let Some(there) = now.get(&self.who[i]).filter(|n| n.is_object) else { continue };
            let (called, at) = &there.called;
            if called != was && in_level(was) {
                let why = format!("for the host, {id} is {was}, and some of them are in the level");
                return refuse(was, *at, format!("{why}. It can only be called {called} when they are gone"));
            }
        }
        let fields: BTreeMap<(usize, &str), usize> =
            self.fields.iter().map(|f| ((self.who[f.of], &*f.path), f.who)).collect();
        for f in &new.fields {
            let Some(i) = fields.get(&(who[f.of], &*f.path)).copied() else { continue };
            let (was, is) = (&self.all[i].id, &new.all[f.who].id);
            // with another name as well, it is up to the runtime, as for every type
            if was.name == is.name && self.who[i] != who[f.who] {
                let field = format!("{}.{}", new.all[f.of].called.0, f.path);
                let mut why = format!("{field} changed from {was} to {is}, which needs a migration");
                if new.all.iter().all(|s| s.id != *was) {
                    why += ". Several have had this name, so it is not certain that this is still the same one"
                }
                return refuse(&field, At { line: f.line, col: 0 }, why);
            }
        }
        let past = past.and(self, new, &who);
        Ok((who, past))
    }
}
impl Past {
    /// The same after an edit: where everybody is now, who has gone, and whom the host knows.
    fn and(&self, old: &Names, new: &Names, who: &[usize]) -> Past {
        let mut past = self.clone();
        let here: BTreeSet<usize> = who.iter().copied().collect();
        past.gone.retain(|g| !here.contains(&g.who));
        for (i, Somebody { id, written, .. }) in
            old.all.iter().enumerate().filter(|(i, _)| !here.contains(&old.who[*i]))
        {
            past.gone.push(Gone { who: old.who[i], id: id.clone(), written: (written.0.clone(), old.whom(i)) })
        }
        for (k, Somebody { id, .. }) in who.iter().zip(&new.all) {
            if *k == past.last.len() {
                past.last.push(id.clone())
            } else if id.file.is_some() {
                past.last[*k] = id.clone()
            }
        }
        past.host.extend(new.objects().map(|(j, s)| (s.called.0.clone(), who[j])));
        past
    }
}
