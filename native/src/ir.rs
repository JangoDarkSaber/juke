//! What a checked program means, and nothing about how it is written or which machine runs it. The checker makes it
//! and a backend reads it. No names have to be looked up any more, no units are left, and every call that can change
//! something is a statement of its own, so the order of things is spelled out.
use crate::syntax::Name;

#[derive(Debug, Default)]
pub struct Program {
    pub kinds: Vec<Kind>,
    pub funs: Vec<Fun>,
    pub texts: Vec<Name>,
}
impl Program {
    /// A number for this program: the same on every machine, and another one if anything but a comment, a space or the
    /// name of the file changes. Lines count, because messages name them.
    pub fn id(&self) -> u64 {
        let mix = |h: u64, b: u8| (h ^ b as u64).wrapping_mul(0x100000001b3);
        format!("{self:?}").bytes().fold(0xcbf29ce484222325, mix)
    }
}
/// One kind of object, with the fields of its parts next to its own.
#[derive(Debug)]
pub struct Kind {
    pub name: Name,
    pub columns: Vec<Column>,
    pub update: Option<usize>,
    /// What it does when it begins to touch one of these kinds: the kinds, and the function.
    pub touches: Vec<(Vec<usize>, usize)>,
    pub tasks: Vec<Task>,
}
#[derive(Debug)]
pub struct Task {
    pub name: Name,
    pub fun: usize,
}
/// One single value that every object of a kind has. A place or a velocity takes three.
#[derive(Clone, Debug)]
pub struct Column {
    /// As in `health.amount`, or `mover.position.x`.
    pub name: String,
    pub store: Store,
    pub first: First,
    pub tuning: bool,
    /// The type as people know it. A live edit may not change it.
    pub shown: String,
    pub role: Role,
    pub line: u32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Store {
    Num,
    Bool,
    Link,
    /// The tick of a clock.
    Tick,
    /// Effects, or the tasks that hold a flag.
    Effects,
    /// A list of numbers, of places and the like, or of links.
    Nums,
    Vecs,
    Links,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum First {
    Num(f32),
    Bool(bool),
    Never,
    Empty,
}
/// Values that the world itself reads or writes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Own,
    Velocity,
    Gravity,
    Ground,
    Push,
    /// Whether gameplay code moves this body at all.
    Moves,
    Place,
    Radius,
    Direction,
    Jump,
    Dash,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ty {
    Num,
    Vec,
    Bool,
    Text,
    Link,
    /// Whole ticks.
    Count,
}
#[derive(Debug)]
pub struct Fun {
    pub kind: Option<usize>,
    /// Unique, as in `Mage.health.hurt`.
    pub name: String,
    /// As the messages say it.
    pub shown: Name,
    pub line: u32,
    pub is_task: bool,
    pub params: usize,
    pub gives: Option<Ty>,
    /// The parameters come first.
    pub locals: Vec<(Name, Ty)>,
    pub body: Vec<Stmt>,
    pub facts: Facts,
}
pub const ANY: usize = usize::MAX;
/// What the compiler has worked out about a function and everything that it calls.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// Every column that it may read or change, as (kind, column). `ANY` stands for the kind as a whole.
    pub uses: std::collections::BTreeSet<(usize, usize)>,
    pub changes: std::collections::BTreeSet<(usize, usize)>,
    /// The same as `uses`, with everything that is used by tasks that it starts. A live edit has to leave these alone,
    /// because an older task starts older tasks.
    pub reaches: std::collections::BTreeSet<(usize, usize)>,
    /// It can end in an error, so what it changes has to be written down first.
    pub can_fail: bool,
    /// Some step that can fail gets here.
    pub undo: bool,
    pub calls_itself: bool,
    /// It starts or stops tasks, and one of them may be the task that is running.
    pub ends: bool,
    /// It touches nothing but the object whose turn it is.
    pub alone: bool,
}
#[derive(Debug)]
pub struct Stmt {
    pub line: u32,
    pub kind: St,
}
#[derive(Debug)]
pub enum St {
    Let(usize, Expr),
    Set(Place, Expr),
    /// All three of a place or a velocity.
    SetVec(Place, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Return(Option<Expr>),
    /// Leaves the function, and keeps what it gives back in a local.
    Call(Option<usize>, Call),
    Do(Act),
    Wait(Expr),
    /// Moves the body along, a little in every tick, until the time is over. The locals are its counter, its length
    /// in ticks, the distance, the time, and how far it was.
    Slide {
        distance: Expr,
        time: Expr,
        body: usize,
        state: [usize; 5],
    },
    /// Ends the task unless this leads to one of these kinds of object, now and from now on.
    Needs(Expr, Vec<usize>),
    /// The condition can need statements of its own before it.
    While(Vec<Stmt>, Expr, Vec<Stmt>),
    /// Goes from one number to another, both included, in steps of one. The locals are the number that people see,
    /// where it began, where it ends, and how many there were.
    Count {
        from: Expr,
        to: Expr,
        state: [usize; 4],
        body: Vec<Stmt>,
    },
    /// Goes through a list as it was at the beginning, without those who are gone. For links, the kinds they can be.
    Each {
        item: usize,
        list: Place,
        kinds: Vec<usize>,
        body: Vec<Stmt>,
    },
    /// Everyone of these kinds who was there at the beginning.
    All {
        item: usize,
        kinds: Vec<usize>,
        body: Vec<Stmt>,
    },
    Break,
    Continue,
    /// A new object of this kind, with these columns set. The link to it goes into a local.
    Make {
        into: usize,
        kind: usize,
        /// The column, whether it is the first of three, and the value.
        given: Vec<(usize, bool, Expr)>,
    },
}
impl St {
    /// The statements inside of this one.
    pub fn inner(&self) -> Vec<&[Stmt]> {
        match self {
            St::If(_, a, b) | St::While(a, _, b) => vec![a, b],
            St::Count { body, .. } | St::Each { body, .. } | St::All { body, .. } => vec![body],
            _ => vec![],
        }
    }
}
#[derive(Debug)]
pub struct Call {
    pub who: Who,
    /// The same function for each kind of object that it can meet.
    pub funs: Vec<(Option<usize>, usize)>,
    pub args: Vec<Expr>,
}
#[derive(Debug)]
pub enum Act {
    Restart(Place),
    Clear(Place),
    Countdown(Place, Expr),
    AddBoost(Place, usize, Expr, Expr),
    HoldBoost(Place, usize, Expr),
    Hold(Place),
    Run(Place, Expr),
    Say(Expr),
    /// The kind, and the place of the task in it.
    Start(Who, Vec<(usize, usize)>, Vec<Expr>),
    Stop(Who, Vec<(usize, usize)>),
    Destroy(Expr),
    /// Tells the world outside, once the step is certain to stay.
    Cue(Expr),
    Add(Place, Expr),
    Remove(Place, Expr),
    Empty(Place),
}
#[derive(Clone, Debug)]
pub enum Who {
    /// The object whose turn it is.
    Me,
    Link(Box<Expr>),
}
/// Where a value is kept: for each kind of object that it can be, the column. The first of three for a vector.
#[derive(Clone, Debug)]
pub struct Place {
    pub who: Who,
    pub at: Vec<(usize, usize)>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}
#[derive(Clone, Debug)]
pub enum Expr {
    Num(f32),
    Bool(bool),
    Text(usize),
    Nobody,
    /// A link to the object whose turn it is.
    Me,
    Dt,
    Local(usize),
    Get(Place),
    GetVec(Place),
    Vec(Box<[Expr; 3]>),
    Axis(Box<Expr>, usize),
    /// Two numbers.
    Bin(Op, Box<Expr>, Box<Expr>),
    /// Two vectors.
    VecBin(Op, Box<Expr>, Box<Expr>),
    /// A vector and a number.
    Scale(Op, Box<Expr>, Box<Expr>),
    Same(Ty, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    NegVec(Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Lerp(Box<[Expr; 3]>),
    LerpVec(Box<[Expr; 3]>),
    IsZero(Box<Expr>),
    Normalized(Box<Expr>),
    /// How long a direction is, or how far a place is from the middle.
    Far(Box<Expr>),
    /// Whether this leads to one of these kinds of object.
    Exists(Box<Expr>, Vec<usize>),
    Within(Place, Box<Expr>),
    Finished(Place),
    IsOn(Place),
    /// How many are in a list, how many there are of these kinds, and whether something is in a list.
    Length(Place),
    HowMany(Vec<usize>),
    Has(Place, Box<Expr>),
    Amount(Place),
}
impl Expr {
    /// Asking for it again later gives the same answer, whatever happens in between.
    pub fn is_fixed(&self) -> bool {
        matches!(self, Expr::Num(_) | Expr::Bool(_) | Expr::Text(_) | Expr::Nobody | Expr::Me | Expr::Dt)
    }
}
