//! What a value is: the types of the language with their units, how a message calls them, and what fits where.
use super::Checker;
use super::library::LIB;
use crate::ir;
use crate::libraries::can_use;
use crate::names::{only_for, plain};
use crate::syntax::{At, Name, Res, Type, fail};

/// A type as the language knows it. Numbers carry their unit as powers of metres and seconds.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Ty {
    Num(i8, i8),
    Vec(i8, i8),
    Bool,
    Text,
    /// To an object or a part, by name.
    Link(Name),
    /// The same, but it can be empty.
    Maybe(Name),
    Nobody,
    /// A part of its own, or something from the library.
    Part(Name),
    Lib(&'static str),
    List(Box<Ty>),
    /// A part that a list keeps. The name stands for its place in the list.
    Item(Name),
    /// A part that has just been written down, for a list to keep.
    New(Name),
}
const NAMED: [(&str, Ty); 9] = [
    ("number", Ty::Num(0, 0)),
    ("time", Ty::Num(0, 1)),
    ("distance", Ty::Num(1, 0)),
    ("speed", Ty::Num(1, -1)),
    ("acceleration", Ty::Num(1, -2)),
    ("bool", Ty::Bool),
    ("Place", Ty::Vec(1, 0)),
    ("Direction", Ty::Vec(0, 0)),
    ("Velocity", Ty::Vec(1, -1)),
];
/// "a Wolf" and "an Archer".
pub(crate) fn one(n: &str) -> String {
    format!("{} {n}", if n.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']) { "an" } else { "a" })
}
impl Ty {
    pub(super) fn show(&self) -> String {
        let unit = |m: &i8, s: &i8| {
            let one = |u: &str, p: i8| match p {
                0 => String::new(),
                1 => u.into(),
                p => format!("{u}^{p}"),
            };
            [one("m", *m), one("s", *s)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
        };
        match self {
            Ty::Bool => "yes or no".into(),
            Ty::Text => "text".into(),
            Ty::Num(0, 0) => "a plain number".into(),
            Ty::Vec(0, 0) => "a direction".into(),
            t if NAMED.iter().any(|n| n.1 == *t) => {
                one(&NAMED.iter().find(|n| n.1 == *t).expect("name").0.to_lowercase())
            }
            Ty::Num(m, s) => format!("a number in {}", unit(m, s)),
            Ty::Vec(m, s) => format!("a vector in {}", unit(m, s)),
            Ty::Link(n) => one(n),
            Ty::Maybe(n) => format!("{} that may be missing", one(n)),
            Ty::Nobody => "none".into(),
            Ty::Part(n) | Ty::Item(n) | Ty::New(n) => one(n),
            Ty::Lib(n) => one(n),
            Ty::List(t) => match &**t {
                Ty::Link(n) | Ty::Part(n) => format!("a list of {n}"),
                t => match NAMED.iter().find(|n| n.1 == *t) {
                    Some(n) => format!("a list of {}", n.0),
                    None => format!("a list of {}", t.show()),
                },
            },
        }
    }
    pub(super) fn ir(&self) -> ir::Ty {
        match self {
            Ty::Num(..) => ir::Ty::Num,
            Ty::Vec(..) => ir::Ty::Vec,
            Ty::Bool => ir::Ty::Bool,
            Ty::Text => ir::Ty::Text,
            Ty::Item(_) => ir::Ty::Count,
            _ => ir::Ty::Link,
        }
    }
    /// What a value is that is this in one place and that in another: someone here and nobody there is someone who may
    /// be missing.
    pub(super) fn or(&self, other: &Ty) -> Option<Ty> {
        use Ty::*;
        match (self, other) {
            (a, b) if a == b => Some(a.clone()),
            (Link(a) | Maybe(a), Link(b) | Maybe(b)) if a == b => Some(Maybe(a.clone())),
            (Link(a) | Maybe(a), Nobody) | (Nobody, Link(a) | Maybe(a)) => Some(Maybe(a.clone())),
            _ => None,
        }
    }
    pub(super) fn who(&self) -> Option<&Name> {
        if let Ty::Link(n) | Ty::Maybe(n) | Ty::Part(n) = self { Some(n) } else { None }
    }
    /// The object or the part whose fields and functions this has, also if it is in a list.
    pub(super) fn thing(&self) -> Option<&Name> {
        if let Ty::Item(n) = self { Some(n) } else { self.who() }
    }
}
fn named(n: &str) -> Option<Ty> {
    NAMED.iter().find(|x| x.0 == n).map(|x| x.1.clone())
}
/// Whether Juke itself has something of this name, so that nobody else can have it.
pub(crate) fn is_taken(n: &str) -> bool {
    named(n).is_some() || LIB.contains(&n)
}

impl<'a> Checker<'a> {
    pub(super) fn ty(&self, t: &Type) -> Res<Ty> {
        let ty = named(&t.name)
            .or_else(|| LIB.iter().find(|l| **l == &*t.name).map(|l| Ty::Lib(l)))
            .or_else(|| self.things.contains_key(&t.name).then(|| Ty::Link(t.name.clone())));
        match ty {
            None => fail(format!("there is no type called {}", t.name), t.at),
            Some(_) if t.maybe && t.list => {
                fail(format!("whoever is gone is no longer in a list, so write list of {}", t.name), t.at)
            }
            // a part is kept where it is written, and an object is only ever linked to
            Some(Ty::Link(n)) if t.list && self.things[&n].is_part => Ok(Ty::List(Box::new(Ty::Part(n)))),
            Some(ty @ (Ty::Num(..) | Ty::Vec(..) | Ty::Link(_))) if t.list => Ok(Ty::List(Box::new(ty))),
            Some(ty) if t.list => fail(format!("a list cannot hold {}", ty.show()), t.at),
            Some(Ty::Link(n)) if t.maybe => Ok(Ty::Maybe(n)),
            Some(_) if t.maybe => fail("only a link to an object or a part can be missing", t.at),
            Some(t) => Ok(t),
        }
    }
    /// Whether the code in this line may use something of an object or a part, or if it is in another file, why not. That is a
    /// field, a tuning value, a function or a task, or several behind each other, as in `foe.health`. Without any, it is about
    /// the whole thing: whether this code may make, change or destroy one.
    ///
    /// **This goes by what something is, and never by the way there.** Code can come to something private through a field that
    /// is public, a call, a list or a local. It may keep that, compare it and hand it back, and nothing else. So whoever
    /// writes a new way to use something of somebody else has to ask here.
    pub(super) fn may_use(&self, of: &Name, path: &str, at: At) -> Res<()> {
        let (mut t, here) = (self.things[of], self.lines.which(at.line));
        for name in path.split('.') {
            let field = t.tuning.iter().chain(&t.fields).find(|f| *f.name == *name);
            let fun = t.funs.iter().find(|f| *f.name == *name);
            let hides = field.is_some_and(|f| f.is_private) || fun.is_some_and(|f| f.is_private);
            let home = self.lines.which(t.at.line);
            if home != here {
                let [home, here] = [home, here].map(|f| &*self.lines.0[f].0);
                // what is inside of a library is for that library alone
                let is_hidden = t.is_private || !can_use(here, home);
                if is_hidden || hides {
                    let what = if is_hidden { plain(&t.name) } else { name.into() };
                    return fail(only_for(&what, here, home), at);
                }
            }
            let Some(next) = field.and_then(|f| self.things.get(&f.ty.as_ref()?.name)) else { break };
            t = next
        }
        Ok(())
    }
    pub(super) fn fits(&self, want: &Ty, got: &Ty, at: At, what: &str) -> Res<()> {
        let ok = want == got
            || match (want, got) {
                (Ty::Maybe(_), Ty::Nobody) => true,
                (Ty::Maybe(a), Ty::Link(b)) => a == b,
                _ => false,
            };
        if ok {
            return Ok(());
        }
        if let (Some(w), Some(g)) = (want.who(), got.who())
            && self.things[w].is_part
            && !self.things[g].is_part
        {
            let k = self.kinds.iter().position(|k| k == g).expect("kind");
            let both = format!("{what} needs {}, but this is {}", one(w), one(g));
            let Some((_, path)) = self.has.get(w).into_iter().flatten().find(|h| h.0 == k) else {
                return fail(format!("{both}, and that has none"), at);
            };
            let path = path.trim_end_matches('.');
            return match self.may_use(g, path, at) {
                Ok(()) => fail(format!("{both}. Hand over its {path}"), at),
                Err(e) => fail(format!("{both}, and {}", e.message), at),
            };
        }
        fail(format!("{what} needs {}, but this is {}", want.show(), got.show()), at)
    }
}
