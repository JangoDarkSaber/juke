//! What a checked program means, and nothing about how it is written or which machine runs it. The checker makes it
//! and a backend reads it. No names have to be looked up any more, no units are left, and every call that can change
//! something is a statement of its own, so the order of things is spelled out.
use crate::syntax::Name;
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub struct Program {
    pub kinds: Vec<Kind>,
    pub funs: Vec<Fun>,
    pub texts: Vec<Name>,
    /// How every part is laid out that is kept in a list.
    pub rows: Vec<Rows>,
    /// Every place, velocity and the like, by its first column. The three of them are one field.
    pub vectors: Columns,
    /// Functions that say something like `goal = foe.health`. That names a part of somebody else, and only the link to `foe`
    /// is left of it in here. It has always counted as something that can fail, and as the facts are in the number of a
    /// program, it still does.
    pub names_parts: BTreeSet<usize>,
    /// Updates that everybody of the kind can have at once, because no two of these turns touch the same value. Only
    /// shortcuts.rs says so, and it says why that is certain.
    pub at_once: BTreeSet<usize>,
    /// The number from before anybody took a shortcut. It still is the same program.
    pub was: Option<u64>,
}
impl Program {
    /// A number for this program: the same on every machine, and another one if anything but a comment, a space or the
    /// name of the file changes. Lines count, because messages name them.
    pub fn id(&self) -> u64 {
        let mix = |h: u64, b: u8| (h ^ b as u64).wrapping_mul(0x100000001b3);
        // the last three say nothing that is not in the others
        let Program { kinds, funs, texts, rows, was, vectors: _, names_parts: _, at_once: _ } = self;
        if let Some(id) = was {
            return *id;
        }
        // a program without lists of parts keeps the number that it had before there were any
        let mut all = format!("Program {{ kinds: {kinds:?}, funs: {funs:?}, texts: {texts:?} }}");
        if !rows.is_empty() {
            all += &format!("{rows:?}")
        }
        all.bytes().fold(0xcbf29ce484222325, mix)
    }
}
/// A part as a list keeps it: every field in an array of its own, one array after the other. The widest come first, so
/// that all of them begin where a processor wants them to.
#[derive(Debug)]
pub struct Rows {
    pub name: Name,
    pub fields: Vec<Field>,
}
#[derive(Clone, Debug)]
pub struct Field {
    /// As in `tint`, or `place.x`.
    pub name: String,
    /// A number, a yes or no, or a link.
    pub store: Store,
    pub first: First,
    /// The type as people know it.
    pub shown: String,
}
impl Rows {
    /// Where the array of a field begins, for each item that there is room for. Behind the last one: how wide an item is.
    pub fn offset(&self, field: usize) -> usize {
        self.fields[..field].iter().map(|f| f.store.width()).sum()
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
    /// A list of parts, and which of them.
    Parts(usize),
}
impl Store {
    /// How many bytes one value takes in a list of parts.
    pub fn width(self) -> usize {
        match self {
            Store::Link => 8,
            Store::Bool => 1,
            _ => 4,
        }
    }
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
/// By kind and column.
pub type Columns = BTreeSet<(usize, usize)>;
/// What the compiler is certain about: what a function does, itself and through everything that it calls. facts.rs finds
/// all of it.
///
/// **Each of these may say too much, and never too little.** A function that is said to change what it leaves alone costs
/// some speed. One that changes what it is not said to change would go wrong without a word. Two of them also decide what
/// counts towards the limit of a step, so they must not change by themselves: `calls_itself`, and `changes` for a list that
/// a loop goes through.
#[derive(Clone, PartialEq)]
pub struct Facts {
    /// Every column that it may read or change, as (kind, column). `ANY` stands for the kind as a whole.
    pub uses: Columns,
    pub changes: Columns,
    /// The same as `uses`, with everything that is used by tasks that it starts. A live edit has to leave these alone,
    /// because an older task starts older tasks.
    pub reaches: Columns,
    /// It can end in an error, so what it changes has to be written down first.
    pub can_fail: bool,
    /// Some step that can fail gets here.
    pub undo: bool,
    pub calls_itself: bool,
    /// It starts or stops tasks, and one of them may be the task that is running.
    pub ends: bool,
    /// It touches nothing but the object whose turn it is.
    pub alone: bool,
    /// The kinds of objects that it can make. That can move the fields of everyone of that kind in memory.
    pub makes: BTreeSet<usize>,
    /// The lists that it can make longer or shorter, whoever has them.
    pub reshapes: Columns,
    /// Every single column whose value it can look at. `uses` says more than that: a whole place for one of its numbers, for
    /// example. A live edit needs that, and a shortcut does not.
    pub reads: Columns,
}
/// The number of a program is made from this text, so it has to stay as it is. Facts that came later are not in here. They
/// follow from the code, and that is.
impl std::fmt::Debug for Facts {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Facts { uses, changes, reaches, can_fail, undo, calls_itself, ends, alone, .. } = self;
        f.debug_struct("Facts")
            .field("uses", uses)
            .field("changes", changes)
            .field("reaches", reaches)
            .field("can_fail", can_fail)
            .field("undo", undo)
            .field("calls_itself", calls_itself)
            .field("ends", ends)
            .field("alone", alone)
            .finish()
    }
}
#[derive(Clone, Debug)]
pub struct Stmt {
    pub line: u32,
    pub kind: St,
}
#[derive(Clone, Debug)]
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
    /// Goes through a list of parts, as long as it was at the beginning, or as long as it still is. The local is where in
    /// the list it has got to.
    Items {
        item: usize,
        list: Place,
        body: Vec<Stmt>,
    },
    /// Finds the item with this number, or fails if there is none. Where it is goes into a local.
    Find {
        into: usize,
        list: Place,
        index: Expr,
    },
    /// Reads one item or field into a local, or fails if it is not there any more.
    Look(usize, Item),
    SetItem(Item, Expr),
    /// All three of a place or the like.
    SetItemVec(Item, Expr),
    /// A whole part, at this place in the list or, without one, at its end: each field, whether it is the first of
    /// three, and its value.
    PutItem {
        list: Place,
        at: Option<Expr>,
        values: Vec<(usize, bool, Expr)>,
    },
    /// Everyone of these kinds who was there at the beginning.
    All {
        item: usize,
        kinds: Vec<usize>,
        body: Vec<Stmt>,
    },
    /// A loop that begins with a question, and does nothing for whoever does not pass (see `St::question`). It is asked for
    /// so many at once, and only those who pass have a turn. If a turn can change what was asked, then whoever comes after
    /// it is asked again. Only shortcuts.rs writes this.
    Sift {
        many: usize,
        again: bool,
        /// What they are asked before the question itself.
        quick: Option<Quick>,
        /// The loop as it was.
        each: Box<Stmt>,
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
/// A question that everybody passes who passes the one of the loop, for much less work. Whoever does not pass this one has
/// nothing more to do with it.
#[derive(Clone, Debug)]
pub struct Quick {
    /// What it works out before it asks. The loop works all of that out as well.
    pub before: Vec<Stmt>,
    pub question: Expr,
    /// Whether this is all of the loop's question, but for what rounding can do. Then nearly nobody passes this one alone.
    pub nearly: bool,
}
/// What the compiler finds out about a program rests on these three, and on the tables in facts.rs. So each of them names
/// every statement that there is, and a new one does not compile until somebody has said what it does.
impl St {
    /// The statements inside of this one.
    pub fn inner(&self) -> Vec<&[Stmt]> {
        match self {
            St::If(_, a, b) | St::While(a, _, b) => vec![a, b],
            St::Count { body, .. } | St::Each { body, .. } | St::All { body, .. } | St::Items { body, .. } => {
                vec![body]
            }
            St::Sift { each, .. } => vec![std::slice::from_ref(&**each)],
            St::Let(..) | St::Set(..) | St::SetVec(..) | St::Return(_) | St::Call(..) | St::Do(_) => vec![],
            St::Wait(_) | St::Slide { .. } | St::Needs(..) | St::Break | St::Continue | St::Make { .. } => vec![],
            St::Find { .. } | St::Look(..) | St::SetItem(..) | St::SetItemVec(..) | St::PutItem { .. } => vec![],
        }
    }
    /// The locals that get a value from this statement itself, and not from what is inside of it.
    pub fn sets(&self) -> &[usize] {
        use std::slice::from_ref;
        match self {
            St::Let(i, _) | St::Look(i, _) | St::Call(Some(i), _) => from_ref(i),
            St::Find { into: i, .. } | St::Make { into: i, .. } => from_ref(i),
            St::Each { item: i, .. } | St::All { item: i, .. } | St::Items { item: i, .. } => from_ref(i),
            St::Count { state, .. } => state,
            St::Slide { state, .. } => state,
            St::Set(..) | St::SetVec(..) | St::If(..) | St::Return(_) | St::Call(None, _) | St::Do(_) => &[],
            St::Wait(_) | St::Needs(..) | St::While(..) | St::Sift { .. } | St::Break | St::Continue => &[],
            St::SetItem(..) | St::SetItemVec(..) | St::PutItem { .. } => &[],
        }
    }
    /// Whether a task leaves from here, and goes on in a later step. A function always comes back in the same one.
    pub fn waits(&self) -> bool {
        match self {
            St::Wait(_) | St::Slide { .. } => true,
            St::Let(..) | St::Set(..) | St::SetVec(..) | St::If(..) | St::Return(_) | St::Call(..) => false,
            St::Do(_) | St::Needs(..) | St::Break | St::Continue | St::Make { .. } => false,
            St::While(..) | St::Count { .. } | St::Each { .. } | St::All { .. } | St::Items { .. } => false,
            St::Sift { .. } => false,
            St::Find { .. } | St::Look(..) | St::SetItem(..) | St::SetItemVec(..) | St::PutItem { .. } => false,
        }
    }
    /// For a loop that asks something first and does nothing for whoever does not pass: what it works out before it asks,
    /// the question, and what it does for the others.
    pub fn question(&self) -> Option<(&[Stmt], &Expr, &[Stmt])> {
        let (St::Count { body, .. } | St::Each { body, .. } | St::All { body, .. } | St::Items { body, .. }) = self
        else {
            return None;
        };
        match body.split_last()? {
            (Stmt { kind: St::If(question, yes, no), .. }, before) if no.is_empty() => Some((before, question, yes)),
            _ => None,
        }
    }
}
/// Every local that gets a value in here, however deep inside.
pub fn set_by(b: &[Stmt]) -> BTreeSet<usize> {
    let inside = |s: &Stmt| s.kind.inner().into_iter().flat_map(set_by).collect::<BTreeSet<_>>();
    b.iter().flat_map(|s| s.kind.sets().iter().copied().chain(inside(s))).collect()
}
/// Whether this holds for some statement in here, however deep inside.
pub fn any(b: &[Stmt], is: &dyn Fn(&St) -> bool) -> bool {
    b.iter().any(|s| is(&s.kind) || s.kind.inner().into_iter().any(|b| any(b, is)))
}
#[derive(Clone, Debug)]
pub struct Call {
    pub who: Who,
    /// The same function for each kind of object that it can meet.
    pub funs: Vec<(Option<usize>, usize)>,
    pub args: Vec<Expr>,
}
#[derive(Clone, Debug)]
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
    /// Makes a list so long. What is new begins with its first values.
    Resize(Place, Expr),
}
#[derive(Clone, Debug)]
pub enum Who {
    /// The object whose turn it is.
    Me,
    Link(Box<Expr>),
    /// The one that a loop over everyone is at, by the local that the loop keeps the link in. It is certain that this
    /// still leads to the row where the loop is, so nobody has to look. Only shortcuts.rs writes this.
    Row(usize),
}
/// Where a value is kept: for each kind of object that it can be, the column. The first of three for a vector.
#[derive(Clone, Debug)]
pub struct Place {
    pub who: Who,
    pub at: Vec<(usize, usize)>,
}
/// Something in a list. For a list of parts, the field is one of its fields. For a list of places, it is one of the three.
#[derive(Clone, Debug)]
pub struct Item {
    pub list: Place,
    /// A local that says where in the list.
    pub at: Expr,
    pub field: Option<usize>,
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
    /// Whether that can be less than this number at all (`Lt`), or not more (`Le`), which takes no root to find out. A no is
    /// certain, and after a yes somebody has to look. Only shortcuts.rs writes this.
    Near(Op, Box<Expr>, Box<Expr>),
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
