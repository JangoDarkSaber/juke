//! What a program is called: a number of 64 bits. Every recorded game rests on it, and a world tells the tasks that began in
//! an older version of its code by it.
//!
//! It is made from what somebody has written, as syntax.rs reads it, and from nothing that the compiler thinks of it later.
//! identity.md says what makes another program of it, what does not, and how it is written down here, byte for byte.
//!
//! **It is a promise.** Who recorded a game with one compiler wants to play it with the next one. So:
//!
//! 1. Everything in the tree is taken apart here with all of its names, and never with a `..`. What is new in there does not
//!    compile until somebody has said how it is written down.
//! 2. What is new gets a number of its own, and what was there before keeps its bytes.
//! 3. If that is not possible, or if the same text comes to mean something else, `VERSION` goes up. Then every program is
//!    called something else, and every game has to be recorded again. That is for a person to decide.
use crate::names::place;
use crate::syntax::{Ex, Expr, Field, Fun, FunKind, Name, Over, St, Stmt, Thing, Type, worth};

pub const VERSION: u32 = 1;

/// The number of this program. Parts of a library that the game does not reach are not in there, so they are not among these.
pub fn id(tree: &[Thing]) -> u64 {
    hash(&bytes(tree))
}
/// FNV-1a with 64 bits. The runtime makes the number of a world's state in the same way.
pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}
/// The program as it is written down.
pub fn bytes(tree: &[Thing]) -> Vec<u8> {
    let mut to = Bytes(b"juke".to_vec(), Who::Called(tree));
    to.whole(VERSION);
    to.list(tree, Bytes::thing);
    to.0
}
/// One object or part of it by itself. There is a gap wherever it names one, and they come behind it, one for each gap, by their
/// places in the tree. So this stays the same as long as nobody writes something else in there, whatever happens to the others.
pub fn apart(t: &Thing) -> (Vec<u8>, Vec<usize>) {
    let mut to = Bytes(vec![], Who::Gaps(vec![]));
    to.thing(t);
    let Bytes(bytes, Who::Gaps(gaps)) = to else { unreachable!() };
    (bytes, gaps)
}
/// How many there are, or how long something is. This takes four bytes on every machine. More than fit in there are refused,
/// and never cut off.
pub fn count(n: usize) -> [u8; 4] {
    u32::try_from(n).expect("no program has more than 4 billion of anything").to_le_bytes()
}
/// One of the many ways to say "not a number" stands for all of them. Everything else keeps its bits, so 0 and -0 differ.
pub fn number(v: f32) -> [u8; 4] {
    if v.is_nan() { 0x7fc0_0000u32 } else { v.to_bits() }.to_le_bytes()
}

/// Everything in the tree also knows its line and column (`at`). Messages and debuggers need them, and they are in the compiled
/// code. But they say nothing about the program, so they are the one thing that is left out here.
struct Bytes<'t>(Vec<u8>, Who<'t>);
/// How the name of an object or a part is written down.
enum Who<'t> {
    /// As the program calls them. This is the tree.
    Called(&'t [Thing]),
    Gaps(Vec<usize>),
}
impl Bytes<'_> {
    fn whole(&mut self, n: u32) {
        self.0.extend(n.to_le_bytes())
    }
    /// Which of several things this is. The numbers are in identity.md, and none of them may ever change.
    fn which(&mut self, n: u8) {
        self.0.push(n)
    }
    fn text(&mut self, s: &str) {
        self.0.extend(count(s.len()));
        self.0.extend(s.as_bytes())
    }
    /// The name of an object or a part, if names.rs has found out who that is, and otherwise a name like any other.
    fn somebody(&mut self, name: &str) {
        match (place(name), &mut self.1) {
            (None, _) => self.text(name),
            (Some(i), Who::Called(tree)) => {
                let tree = *tree;
                self.text(&tree[i].called)
            }
            (Some(i), Who::Gaps(gaps)) => {
                gaps.push(i);
                // no text is as long as this
                self.whole(u32::MAX)
            }
        }
    }
    fn list<T>(&mut self, all: &[T], one: impl Fn(&mut Self, &T)) {
        self.0.extend(count(all.len()));
        all.iter().for_each(|x| one(self, x))
    }
    fn maybe<T>(&mut self, x: &Option<T>, one: impl Fn(&mut Self, &T)) {
        self.which(x.is_some() as u8);
        x.iter().for_each(|x| one(self, x))
    }
    // Whether something is private only decides which code compiles. If a name comes to mean somebody else because of it, that
    // is in here: names.rs has settled who everybody is before
    fn thing(&mut self, Thing { name, called: _, is_part, is_private: _, tuning, fields, funs, at: _ }: &Thing) {
        self.which(if *is_part { 2 } else { 1 });
        self.somebody(name);
        self.list(tuning, Self::field);
        self.list(fields, Self::field);
        self.list(funs, Self::fun)
    }
    fn field(&mut self, Field { name, is_private: _, ty, value, given, at: _ }: &Field) {
        self.text(name);
        self.maybe(ty, Self::ty);
        self.maybe(value, Self::expr);
        self.list(given, Self::given)
    }
    fn given(&mut self, (name, value): &(Name, Expr)) {
        self.text(name);
        self.expr(value)
    }
    fn ty(&mut self, Type { name, maybe, list, at: _ }: &Type) {
        self.somebody(name);
        self.which(*maybe as u8);
        self.which(*list as u8)
    }
    fn fun(&mut self, Fun { kind, name, is_private: _, params, body, at: _ }: &Fun) {
        self.which(match kind {
            FunKind::On => 1,
            FunKind::Task => 2,
            FunKind::Function => 3,
        });
        self.text(name);
        self.list(params, |to, (name, ty)| {
            to.text(name);
            to.ty(ty)
        });
        self.list(body, Self::stmt)
    }
    fn stmt(&mut self, Stmt { kind, at: _ }: &Stmt) {
        match kind {
            St::Let(name, x) => {
                self.which(1);
                self.text(name);
                self.expr(x)
            }
            St::Set(to, how, x) => {
                self.which(2);
                self.expr(to);
                self.text(how);
                self.expr(x)
            }
            St::If(x, yes, no) => {
                self.which(3);
                self.expr(x);
                self.list(yes, Self::stmt);
                self.list(no, Self::stmt)
            }
            St::Return(x) => {
                self.which(4);
                self.maybe(x, Self::expr)
            }
            St::Wait(x) => {
                self.which(5);
                self.expr(x)
            }
            St::Start(x) => {
                self.which(6);
                self.expr(x)
            }
            St::Stop(x) => {
                self.which(7);
                self.expr(x)
            }
            St::Needs(x) => {
                self.which(8);
                self.expr(x)
            }
            St::While(x, body) => {
                self.which(9);
                self.expr(x);
                self.list(body, Self::stmt)
            }
            St::Each(name, over, body) => {
                self.which(10);
                self.text(name);
                self.over(over);
                self.list(body, Self::stmt)
            }
            St::Break => self.which(11),
            St::Continue => self.which(12),
            St::Destroy(x) => {
                self.which(13);
                self.expr(x)
            }
            St::Do(x) => {
                self.which(14);
                self.expr(x)
            }
        }
    }
    fn over(&mut self, over: &Over) {
        match over {
            Over::Count(from, to) => {
                self.which(1);
                self.expr(from);
                self.expr(to)
            }
            Over::All(ty) => {
                self.which(2);
                self.ty(ty)
            }
            Over::List(x) => {
                self.which(3);
                self.expr(x)
            }
        }
    }
    fn expr(&mut self, Expr { kind, at: _ }: &Expr) {
        match kind {
            // what it is worth, so that it makes no difference how it is spelled
            Ex::Num(v, unit) => {
                let (v, metres, seconds) = worth(*v, unit);
                self.which(1);
                self.0.extend(number(v));
                self.0.extend(metres.to_le_bytes());
                self.0.extend(seconds.to_le_bytes())
            }
            Ex::Text(text) => {
                self.which(2);
                self.text(text)
            }
            Ex::Name(name) => {
                self.which(3);
                self.somebody(name)
            }
            Ex::Dot(on, name) => {
                self.which(4);
                self.expr(on);
                self.text(name)
            }
            Ex::Call(what, with) => {
                self.which(5);
                self.expr(what);
                self.list(with, Self::expr)
            }
            Ex::Neg(x) => {
                self.which(6);
                self.expr(x)
            }
            Ex::Not(x) => {
                self.which(7);
                self.expr(x)
            }
            // the operator as it is written, so that there is no table of them that could miss one
            Ex::Bin(op, a, b) => {
                self.which(8);
                self.text(op);
                self.expr(a);
                self.expr(b)
            }
            Ex::Make(name, given, place) => {
                self.which(9);
                self.somebody(name);
                self.list(given, Self::given);
                self.maybe(place, |to, x| to.expr(x))
            }
            Ex::At(list, i) => {
                self.which(10);
                self.expr(list);
                self.expr(i)
            }
            Ex::New(name, given) => {
                self.which(11);
                self.somebody(name);
                self.list(given, Self::given)
            }
        }
    }
}
