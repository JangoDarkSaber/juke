//! The intermediate form to C. Everything that knows about C is in here, in ../runtime and in toolchain.rs, so another
//! backend can stand next to it without touching the language.
use crate::facts;
use crate::files::place;
use crate::ir::*;
use crate::libraries;
use crate::room::with_room;
use crate::shortcuts;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

pub const HEADER: &str = include_str!("../runtime/juke_rt.h");
pub const RUNTIME: &str = include_str!("../runtime/juke_rt.c");

struct C<'a> {
    p: &'a Program,
    /// How many lines there are before each file, and what a debugger should call it.
    files: Vec<(u32, String)>,
    /// The first task of each kind, in the list of all of them.
    tasks: Vec<usize>,
    /// Functions that find a value or look at a link, by what they have to do.
    reach: BTreeMap<Reach, usize>,
    helpers: String,
    out: String,
    f: usize,
    states: u32,
    /// For each loop around: the label behind it, if it is two loops in C.
    out_of: Vec<Option<u32>>,
    /// Inside of a loop that does many objects at once, where the start of every column is already at hand.
    many: bool,
    /// While that is done in groups, which is only for GCC.
    in_groups: bool,
    /// While something is worked out there that may not be needed: what says in C whether it is. If not, every number in there
    /// is 0, so that the processor has nothing to take a note of.
    needed: Option<String>,
    /// Lists of the object whose turn it is that stay as long as they are around here, and what they are called in C.
    held: Vec<((usize, usize), String)>,
    /// Which functions are called in a loop.
    in_loop: Vec<bool>,
    /// For those, the fields of the object that the loop tells them the place of. Nothing if there are too many.
    lent: Vec<Option<BTreeSet<usize>>>,
    /// While the places of the object's fields are known: those that have been asked for.
    fields: Option<BTreeSet<usize>>,
    /// The loops over everyone around here, by the local for the link.
    rows: BTreeMap<usize, Rows>,
    /// How the loop that comes next asks its question.
    sifts: Option<Sifts>,
    /// While a question is worked out for many at once.
    asks: Option<Asks>,
    /// Names from the loops around here, with their types in C. Such a question is a function of its own, and gets those
    /// that it needs.
    names: BTreeMap<String, String>,
    /// Functions that a question calls. Each of them only looks at something and works something out, and is there a second
    /// time, without jumps, so that a processor can do many at once.
    smooth: BTreeSet<usize>,
    is_smooth: bool,
    /// Locals that are certain to be whole numbers here: how C can work them out without fractions, and how far from
    /// zero they can be at most.
    whole: BTreeMap<usize, (String, i64)>,
}
/// So many at once, whether they are asked again after every turn, and what they are asked before.
type Sifts = (usize, bool, Option<Quick>);
/// A loop over everyone, as C knows it.
#[derive(Clone)]
struct Rows {
    n: u32,
    kinds: Vec<usize>,
    /// The kind and the row that it is at.
    kind: String,
    row: String,
    /// Where the fields are that it asks for, by their columns in all these kinds, and what that is called. This is only
    /// asked for once, if nothing in the loop can move them.
    held: Option<BTreeMap<Vec<(usize, usize)>, String>>,
}
/// A loop that asks many at once, as C knows it.
struct Sifted {
    n: u32,
    /// The local for whoever the loop is at, if it goes over everyone.
    item: usize,
    /// How many there are, how far one can look, and which of them the loop is at.
    rows: String,
    room: String,
    index: String,
    /// Whether this one is there, if it could also be gone, and what else is set for its turn.
    there: Option<String>,
    is: String,
    /// How each of those who are asked at once is known, and the locals that say so.
    shadow: String,
    own: Vec<usize>,
}
/// What a question needs is asked for once, before it is worked out for many.
struct Asks {
    /// The local for whoever the loop is at.
    item: usize,
    /// How C knows what is needed, and what it is called from then on.
    known: BTreeMap<String, usize>,
    /// The lines that ask for it.
    before: String,
}
/// More fields than this are not handed over.
const FEW: usize = 8;
/// The columns that a value can be in, whether that is a vector, and whether the row is known or has to be looked up through
/// a link. If it is only about where a link leads to, there are no columns.
type Reach = (Vec<(usize, usize)>, bool, bool);

/// Writes the whole game as one C file. `file` is where a debugger finds the main file, and the others are found from there. If it
/// is empty, they are called as the game calls them.
pub fn write(p: &Program, file: &str) -> String {
    with_room(|| whole(p, file))
}
fn whole(p: &Program, file: &str) -> String {
    let mut tasks = vec![];
    let mut n = 0;
    for k in &p.kinds {
        tasks.push(n);
        n += k.tasks.len()
    }
    let own = p.lines.0.first().map_or("", |f| f.0.as_str());
    let main = Path::new([file, own, "game.jk"].into_iter().find(|f| !f.is_empty()).expect("a name"));
    let mut files = vec![(0, Quoted(&main.to_string_lossy()).to_string())];
    // a main file that is in a library is not next to the others
    let folder = match libraries::of(own) {
        Some(_) if file.is_empty() => Default::default(),
        Some(_) => place(main).0,
        None => main.parent().unwrap_or(Path::new("")).into(),
    };
    let others = p.lines.0.iter().skip(1);
    files.extend(others.map(|f| (f.1, Quoted(&folder.join(&f.0).to_string_lossy()).to_string())));
    let mut c = C {
        p,
        files,
        tasks,
        reach: BTreeMap::new(),
        helpers: String::new(),
        out: String::new(),
        f: 0,
        states: 0,
        out_of: vec![],
        many: false,
        in_groups: false,
        needed: None,
        held: vec![],
        in_loop: vec![false; p.funs.len()],
        lent: vec![Some(BTreeSet::new()); p.funs.len()],
        fields: None,
        rows: BTreeMap::new(),
        sifts: None,
        asks: None,
        names: BTreeMap::new(),
        smooth: BTreeSet::new(),
        is_smooth: false,
        whole: BTreeMap::new(),
    };
    loop {
        let before = c.in_loop.clone();
        for f in 0..p.funs.len() {
            c.mark_loops(&p.funs[f].body, before[f])
        }
        if c.in_loop == before {
            break;
        }
    }
    // which fields a function asks for is known once it is written, and then whoever calls it has to be written again
    loop {
        (c.out, c.helpers, c.reach) = (String::new(), String::new(), BTreeMap::new());
        let before = (c.lent.clone(), c.smooth.clone());
        for f in 0..p.funs.len() {
            c.f = f;
            if !p.at_once.contains(&f) {
                c.function()
            }
            if c.smooth.contains(&f) {
                c.is_smooth = true;
                c.function();
                c.is_smooth = false
            }
        }
        if (&c.lent, &c.smooth) == (&before.0, &before.1) {
            break;
        }
    }
    for (k, kind) in p.kinds.iter().enumerate() {
        if let Some(f) = kind.update {
            c.f = f;
            c.update(k)
        }
    }
    c.table();
    let mut top = String::from("#include \"juke_rt.h\"\n\n");
    for (i, r) in p.rows.iter().enumerate() {
        let first = |f: &Field| match f.first {
            First::Num(v) => number(v),
            First::Bool(v) => format!("{}", v as u8),
            _ => "0".into(),
        };
        let one = |(i, f): (usize, &Field)| {
            format!(
                "{{ {}, {}, {}, {}, {} }}, ",
                Quoted(&f.name),
                Quoted(&f.shown),
                code(f.store),
                first(f),
                r.offset(i)
            )
        };
        let all: String = r.fields.iter().enumerate().map(one).collect();
        let (n, size) = (r.fields.len(), r.offset(r.fields.len()));
        let _ = writeln!(top, "static const VFieldInfo fields{i}[] = {{ {all}}};");
        let _ = writeln!(top, "static const VRows rows{i} = {{ {n}, {size}, fields{i} }};");
    }
    for (i, f) in p.funs.iter().enumerate() {
        if f.is_task {
            let _ = writeln!(top, "typedef struct L{i} {{");
            for l in 0..f.locals.len() {
                let _ = writeln!(top, "    {} {};", c_type(f.locals[l].1), local(f, l));
            }
            let _ = writeln!(top, "    char none;\n}} L{i};");
        }
    }
    for i in (0..p.funs.len()).filter(|i| !p.at_once.contains(i)) {
        let _ = writeln!(top, "{};", c.head(i, ""));
    }
    c.is_smooth = true;
    for i in c.smooth.clone() {
        let _ = writeln!(top, "{};", c.head(i, ""));
    }
    top + "\n" + &c.helpers + &c.out
}

struct Quoted<'a>(&'a str);
impl std::fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("\"")?;
        for b in self.0.bytes() {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b' ' | b'_' | b'-' | b'.' | b',' | b'/' | b'(' | b')' => {
                    write!(f, "{}", b as char)?
                }
                b => write!(f, "\\{b:03o}")?,
            }
        }
        f.write_str("\"")
    }
}
fn c_type(t: Ty) -> &'static str {
    match t {
        Ty::Num => "float",
        Ty::Vec => "VVec",
        Ty::Bool => "_Bool",
        Ty::Text => "const char *",
        Ty::Link => "VLink",
        Ty::Count => "int64_t",
    }
}
fn zero(t: Ty) -> &'static str {
    if t == Ty::Vec { "{ 0, 0, 0 }" } else { "0" }
}
fn stored(s: Store) -> &'static str {
    match s {
        Store::Num => "float",
        Store::Bool => "_Bool",
        Store::Link => "VLink",
        Store::Tick => "int64_t",
        Store::Effects => "VList",
        Store::Nums | Store::Vecs | Store::Links | Store::Parts(_) => "VItems",
    }
}
/// What the runtime calls it.
fn code(s: Store) -> &'static str {
    match s {
        Store::Num => "V_NUM",
        Store::Bool => "V_BOOL",
        Store::Link => "V_LINK",
        Store::Tick => "V_TICK",
        Store::Effects => "V_LIST",
        Store::Nums => "V_NUMS",
        Store::Vecs => "V_VECS",
        Store::Links => "V_LINKS",
        Store::Parts(_) => "V_PARTS",
    }
}
fn role(r: Role) -> &'static str {
    match r {
        Role::Own => "V_OWN",
        Role::Velocity => "V_VELOCITY",
        Role::Gravity => "V_GRAVITY",
        Role::Ground => "V_GROUND",
        Role::Push => "V_PUSH",
        Role::Moves => "V_MOVES",
        Role::Place => "V_PLACE",
        Role::Radius => "V_RADIUS",
        Role::Direction => "V_DIRECTION",
        Role::Jump => "V_JUMP",
        Role::Dash => "V_DASH",
    }
}
/// Up to here, every whole number is a number of its own.
const MOST_WHOLE: i64 = 1 << 24;
/// In how many places this local gets a value.
fn set_in(b: &[Stmt], i: usize) -> usize {
    let one = |s: &Stmt| s.kind.sets().contains(&i) as usize;
    b.iter().map(|s| one(s) + s.kind.inner().into_iter().map(|b| set_in(b, i)).sum::<usize>()).sum()
}
fn local(f: &Fun, i: usize) -> String {
    format!("{}_{i}", f.locals[i].0)
}
fn number(v: f32) -> String {
    if v.is_finite() {
        format!("{v:?}f")
    } else if v.is_nan() {
        "NAN".into()
    } else if v > 0.0 {
        "INFINITY".into()
    } else {
        "(-INFINITY)".into()
    }
}
impl C<'_> {
    fn fun(&self) -> &Fun {
        &self.p.funs[self.f]
    }
    /// Whether what is written now may not have a jump, so that a processor can do it for several at once. Then both sides
    /// of every choice are worked out, and shortcuts.rs has made sure that nothing in there can fail or be noticed.
    fn has_no_jumps(&self) -> bool {
        self.in_groups || self.is_smooth || self.asks.is_some()
    }
    /// What C takes a value in memory for there, and how it asks for it. juke_rt.h says what a `VYes` is. In groups, every
    /// yes or no has been asked for at the beginning of the turn.
    fn kept(&self, s: Store) -> &'static str {
        if s == Store::Bool && self.has_no_jumps() { "VYes" } else { stored(s) }
    }
    fn seen(&self, s: Store, it: String) -> String {
        if s == Store::Bool && self.has_no_jumps() && !self.in_groups { format!("V_YES({it})") } else { it }
    }
    /// Something that the runtime works out, in the way that fits here.
    fn way(&self, name: &str) -> String {
        format!("v_{}{name}", if self.has_no_jumps() { "smooth_" } else { "" })
    }
    fn name(&self, i: usize) -> String {
        format!("{}{}", self.usual_name(i), if self.is_smooth || self.asks.is_some() { "s" } else { "" })
    }
    fn usual_name(&self, i: usize) -> String {
        format!("{}_{i}", self.p.funs[i].name.replace("[]", "").replace('.', "_"))
    }
    fn head(&self, i: usize, inner: &str) -> String {
        let f = &self.p.funs[i];
        if f.is_task {
            return format!("static int {}(VWorld *w, const VBound *b, VTask *t)", self.name(i));
        }
        let mut s = format!(
            "static inline {} {}{inner}(VWorld *w, const VBound *b, int row_",
            f.gives.map_or("void", c_type),
            self.name(i)
        );
        if self.list_of(i).is_some() {
            s += ", const VHeld *l_"
        }
        for c in self.lent_to(i) {
            let _ = write!(s, ", {} *const f{c}_", self.kept(self.p.kinds[f.kind.expect("kind")].columns[c].store));
        }
        for l in 0..f.params {
            let _ = write!(s, ", {} {}", c_type(f.locals[l].1), local(f, l));
        }
        s + ")"
    }
    fn line(&mut self, line: u32, s: &str) {
        let (before, file) =
            self.files.iter().rfind(|f| f.0 < line.max(1)).expect("the first one has no lines before it");
        let _ = writeln!(self.out, "#line {} {file}\n{s}", line.max(1) - before);
    }
    fn put(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n')
    }

    fn function(&mut self) {
        let f = self.fun();
        let (line, is_task, itself) = (f.line, f.is_task, f.facts.calls_itself);
        self.states = 0;
        let nothing = if is_task { "return V_DONE;" } else { "" };
        let head = self.head(self.f, if itself { "_inner" } else { "" });
        self.line(line, &format!("{head} {{"));
        if is_task {
            let i = self.f;
            self.put(&format!("L{i} *const s = t->locals;\nconst int row_ = v_row(w, t->owner);\n(void)s; (void)row_;\nswitch (t->state) {{\ncase 0:;"))
        } else {
            let f = self.fun();
            let mine: Vec<String> = (f.params..f.locals.len())
                .map(|l| format!("{} {} = {};", c_type(f.locals[l].1), local(f, l), zero(f.locals[l].1)))
                .collect();
            self.put(&mine.join("\n"))
        }
        let p = self.p;
        let mine = self.list_of(self.f).filter(|l| p.funs[self.f].facts.list_stays(l));
        self.held = mine.into_iter().map(|l| (l, "(*l_)".to_string())).collect();
        self.fields = self.takes_fields(self.f).then(BTreeSet::new);
        self.whole.clear();
        self.names.clear();
        self.block(&p.funs[self.f].body);
        if let Some(all) = self.fields.take() {
            self.lent[self.f] = (all.len() <= FEW).then_some(all)
        }
        if is_task {
            self.put("}")
        }
        self.put(&format!("{nothing}\n}}"));
        if itself {
            let f = self.fun();
            let args: String = (0..f.params).map(|l| format!(", {}", local(f, l))).collect();
            let args = if self.list_of(self.f).is_some() { format!(", l_{args}") } else { args };
            let call = format!("{}_inner(w, b, row_{args})", self.name(self.f));
            let (keep, give) = match f.gives {
                Some(t) => (format!("{} r_ = ", c_type(t)), "return r_;"),
                None => (String::new(), ""),
            };
            let head = self.head(self.f, "");
            self.put(&format!("{head} {{\nv_enter(w, {line});\n{keep}{call};\nw->depth--;\n{give}\n}}"))
        }
    }
    /// The turns of all objects of one kind.
    fn update(&mut self, k: usize) {
        let p = self.p;
        let f = &p.funs[self.f];
        self.line(f.line, &format!("static void update{k}(VWorld *w, const VBound *b, int from) {{\nconst int n = w->kinds[b->rows[{k}]].acting;"));
        if p.at_once.contains(&self.f) {
            self.put("#ifdef V_IN_GROUPS\n{");
            self.at_once(k, true);
            self.put("}\n#endif");
            self.at_once(k, false)
        } else {
            let begin = if f.facts.can_fail { "v_begin(w, row_); " } else { "" };
            self.put(&format!(
                "for (int row_ = from; row_ < n; row_++) {{\n{begin}if (v_left(w, b, {k}, row_)) continue;\n{}(w, b, row_);\n}}",
                self.name(self.f)
            ))
        }
        self.put("}")
    }
    /// Everybody has this turn at once. GCC only does that if it is written for it, so it first gets as many whole groups as
    /// there are, and then whoever is left over in the usual way.
    fn at_once(&mut self, k: usize, in_groups: bool) {
        let p = self.p;
        let f = &p.funs[self.f];
        (self.many, self.in_groups, self.states) = (true, in_groups, 0);
        for (_, c) in &f.facts.uses {
            let t = self.kept(p.kinds[k].columns[*c].store);
            self.put(&format!("{t} *restrict const c{c}_ = V_AT({t}, {k}, {c});"))
        }
        self.put("const float dt_ = w->dt; (void)dt_;");
        // GCC stops at a yes or no that changes and is asked for again. So each of them is looked at once, and written down once
        let yes_or_no = |all: &Columns| -> Vec<usize> {
            all.iter().map(|c| c.1).filter(|c| in_groups && p.kinds[k].columns[*c].store == Store::Bool).collect()
        };
        let (looked_at, changed) = (yes_or_no(&f.facts.uses), yes_or_no(&f.facts.changes));
        if in_groups {
            // so many fit into 16 bytes, which is as much as a processor does at once
            let group = if looked_at.is_empty() { 4 } else { 16 };
            self.put(&format!("const int whole_ = from + ((n - from) & -{group});\nV_IN_GROUPS\nfor (int row_ = from; row_ < whole_; row_++) {{"))
        } else {
            self.put("V_MANY_AT_ONCE\nfor (V_EVERY_ROW(row_, from, n)) {")
        }
        for c in looked_at {
            self.put(&format!("_Bool y{c}_ = V_YES(c{c}_[row_]);"))
        }
        for l in 0..f.locals.len() {
            self.put(&format!("{} {} = {};", c_type(f.locals[l].1), local(f, l), zero(f.locals[l].1)))
        }
        self.choices(&f.body, "1");
        for c in changed {
            self.put(&format!("c{c}_[row_] = y{c}_;"))
        }
        self.put(if in_groups { "}\nfrom = whole_;" } else { "}" });
        (self.many, self.in_groups) = (false, false)
    }
    /// For code of a part that a list keeps: which list that is.
    fn list_of(&self, i: usize) -> Option<(usize, usize)> {
        let kind = self.p.funs[i].kind?;
        let (list, _) = self.p.funs[i].name.split_once("[].")?;
        let list = list.strip_prefix(&*self.p.kinds[kind].name)?.strip_prefix('.')?;
        Some((kind, self.p.kinds[kind].columns.iter().position(|c| c.name == list)?))
    }
    /// Whether whoever calls this tells it where the object's fields are, and which.
    fn takes_fields(&self, i: usize) -> bool {
        let f = &self.p.funs[i];
        let stay = f.kind.is_some_and(|k| f.facts.fields_stay(k));
        self.in_loop[i] && stay && !f.is_task && !f.facts.calls_itself && self.lent[i].is_some()
    }
    fn lent_to(&self, i: usize) -> Vec<usize> {
        let all = if self.takes_fields(i) { self.lent[i].as_ref() } else { None };
        all.into_iter().flatten().copied().collect()
    }
    fn mark_loops(&mut self, b: &[Stmt], inside: bool) {
        for s in b {
            if let St::Call(_, c) = &s.kind {
                c.funs.iter().for_each(|f| self.in_loop[f.1] |= inside)
            }
            let inside = inside || !matches!(s.kind, St::If(..));
            s.kind.inner().into_iter().for_each(|b| self.mark_loops(b, inside))
        }
    }
    /// The object's own lists that are looked into in here.
    fn looked_into(&self, b: &[Stmt], out: &mut Columns) {
        for s in b {
            match &s.kind {
                St::Find { list, .. }
                | St::Look(_, Item { list, .. })
                | St::SetItem(Item { list, .. }, _)
                | St::SetItemVec(Item { list, .. }, _)
                | St::PutItem { list, at: Some(_), .. }
                | St::Items { list, .. }
                    if matches!(list.who, Who::Me) =>
                {
                    out.insert(list.at[0]);
                }
                St::Call(_, c) if matches!(c.who, Who::Me) => {
                    out.extend(c.funs.iter().filter_map(|f| self.list_of(f.1)))
                }
                _ => {}
            }
            s.kind.inner().into_iter().for_each(|b| self.looked_into(b, out))
        }
    }
    /// Asks once where the lists are that a loop looks into, and how long they are, if that stays the same.
    fn hold(&mut self, s: &Stmt, does: &Facts) {
        let mut lists = Columns::new();
        self.looked_into(std::slice::from_ref(s), &mut lists);
        for l in lists.into_iter().filter(|l| does.list_stays(l)) {
            if !self.held.iter().any(|h| h.0 == l) {
                self.states += 1;
                let name = format!("h{}_", self.states);
                self.put(&format!("const VHeld {name} = v_hold(w, &V_AT(VItems, {}, {})[row_]);", l.0, l.1));
                self.names.insert(name.clone(), "VHeld ".into());
                self.held.push((l, name))
            }
        }
    }
    /// A list, to look into: what it is called, and whether changes have to be written down.
    fn list(&mut self, p: &Place, line: u32) -> (String, String) {
        match self.held.iter().find(|h| matches!(p.who, Who::Me) && h.0 == p.at[0]) {
            Some((_, name)) => (name.clone(), format!("{name}.keeps")),
            None => {
                let l = self.place(p, 0, line);
                (l.clone(), format!("v_keeps(w, &{l})"))
            }
        }
    }
    /// Works this out in whole numbers, if all of it is certain to be whole and small enough to come out the same.
    fn whole(&self, x: &Expr) -> Option<(String, i64)> {
        let fits = |x: (String, i64)| (x.1 <= MOST_WHOLE).then_some(x);
        match x {
            Expr::Num(v) if v.fract() == 0.0 && v.abs() <= MOST_WHOLE as f32 => {
                Some((format!("{}", *v as i64), v.abs() as i64))
            }
            Expr::Local(i) => self.whole.get(i).cloned(),
            Expr::Bin(op @ (Op::Add | Op::Sub | Op::Mul), a, b) => {
                let ((a, m), (b, n)) = (self.whole(a)?, self.whole(b)?);
                fits(match op {
                    Op::Add => (format!("({a} + {b})"), m + n),
                    Op::Sub => (format!("({a} - {b})"), m + n),
                    _ => (format!("({a} * {b})"), m * n),
                })
            }
            _ => None,
        }
    }
    /// The inside of something that is one loop in C as well.
    fn inside(&mut self, b: &[Stmt]) {
        self.out_of.push(None);
        self.block(b);
        self.out_of.pop();
    }
    fn block(&mut self, b: &[Stmt]) {
        for s in b {
            if s.kind.inner().is_empty() || matches!(s.kind, St::If(..)) {
                self.stmt(s);
                continue;
            }
            // a loop. One that waits begins again somewhere else, and knows nothing from before
            let Some(does) = facts::during(self.p, self.f, s) else {
                self.stmt(s);
                continue;
            };
            let kind = self.fun().kind.expect("kind");
            let find_fields = self.fields.is_none() && does.fields_stay(kind);
            if find_fields {
                self.fields = Some(BTreeSet::new())
            }
            let before = self.held.len();
            self.put("{");
            let start = self.out.len();
            self.hold(s, &does);
            self.stmt(s);
            self.put("}");
            self.held.truncate(before);
            if find_fields {
                let one = |c: usize| {
                    let t = stored(self.p.kinds[kind].columns[c].store);
                    format!("{t} *const f{c}_ = &V_AT({t}, {kind}, {c})[row_];\n")
                };
                let all: String = self.fields.take().into_iter().flatten().map(one).collect();
                self.out.insert_str(start, &all)
            }
        }
    }
    /// A loop that asks many at once who has a turn. It is there twice: one by one, as every loop is, and with only those
    /// who pass. The compiled code goes from one to the other, and back.
    fn sift(&mut self, (many, again, quick): Sifts, each: &Stmt, body: &[Stmt], l: &Sifted) {
        let (before, question, turn) = each.kind.question().expect("shortcuts.rs only takes loops that ask something");
        let (Sifted { n, item, rows, room, index, there, is, .. }, line) = (l, each.line);
        let there = there.iter().map(|t| format!("if (!{t}) continue;\n")).collect::<String>();
        // whether the quick question is all that has to be asked in advance
        let nearly = quick.as_ref().is_some_and(|q| q.nearly);
        let can_ask = if nearly { "v_can_ask_quickly" } else { "v_can_ask" };
        self.out_of.push(Some(*n));
        self.line(
            line,
            &format!(
                "VAsked a{n}_ = {{ 0 }};\nfor (;;) {{\n\
                 if ({can_ask}(w, &a{n}_, (int){index}, {rows}, {room}, {many})) {{\n\
                 const int from_ = v_least((int){index}, {room} - {many});\n\
                 const uint64_t here_ = v_here((int){index}, from_, {rows}, {room}, {many});"
            ),
        );
        self.asks = Some(Asks { item: *item, known: BTreeMap::new(), before: String::new() });
        // there is no link to anybody yet, only rows
        let row = self.rows.get_mut(item).map(|r| std::mem::replace(&mut r.row, "from_".into()));
        let half = quick.map(|q| self.answers(&q.before, &q.question, many, line, l));
        let all = if nearly { String::new() } else { self.answers(before, question, many, line, l) };
        if let Some(row) = row {
            self.rows.get_mut(item).expect("a loop over everyone").row = row
        }
        let asks = self.asks.take().expect("a question");
        self.put(&asks.before);
        self.put(&match &half {
            Some(near) if nearly => format!("const uint64_t in_ = {near};\na{n}_.half = 1;"),
            Some(half) => format!("uint64_t in_ = {half};\nif (!v_few(&a{n}_, in_, {many})) in_ = {all};"),
            None => format!("const uint64_t in_ = {all};"),
        });
        self.put(&format!(
            "v_answers(&a{n}_, in_, (int){index}, from_, v_least(from_ + {many}, {rows}), {many}, {});\nfor (;; {index}++) {{\n\
             {index} = v_next(w, &a{n}_, (int){index}, {line});\nif ({index} == a{n}_.to) break;\n{there}{is}",
            again as u8
        ));
        // whoever is known to pass is not asked, and needs only some of what is worked out for the question
        if !nearly {
            self.put(if half.is_some() { "" } else { "#ifdef V_CHECK" });
            self.put(&format!("if (!v_known(&a{n}_)) {{"))
        }
        self.block(before);
        let question = self.expr(question, line);
        self.line(line, &format!("if (!v_passes(&a{n}_, (int){index}, {question}, {line})) continue;"));
        if !nearly {
            self.put("} else");
            self.put(if half.is_some() { "" } else { "#endif" });
            self.put("{");
            for s in shortcuts::needed(self.p, self.f, before, turn) {
                self.stmt(s)
            }
            self.put("}")
        }
        if again {
            self.put(&format!("v_ask_again(&a{n}_, (int){index}, {many});"))
        }
        self.block(turn);
        self.put(&format!(
            "}}\ncontinue;\n}}\nfor (; {index} < {rows} && {index} < a{n}_.then; {index}++) {{\nv_spend(w, {line});\n{there}{is}"
        ));
        self.block(body);
        self.put(&format!("}}\nif ({index} >= {rows}) break;\n}}"));
        self.out_of.pop();
    }
    /// The question, worked out for so many, as a function of its own (`V_APART` says why). Gives back the call.
    fn answers(&mut self, before: &[Stmt], question: &Expr, many: usize, line: u32, l: &Sifted) -> String {
        let out = std::mem::take(&mut self.out);
        // 32 answers fit into what a processor puts together at once
        let some = if many <= 32 { many.to_string() } else { format!("v_least({many} - j_, 32)") };
        self.put(&format!(
            "for (int j_ = 0; j_ < {many}; j_ += 32) {{\nuint32_t some_ = 0;\n\
             V_TOGETHER for (int h_ = 0; h_ < {some}; h_++) {{\nconst int k_ = j_ + h_;\n{}",
            l.shadow
        ));
        // whatever is worked out on the way is only known in here
        let mut own = set_by(before);
        for l in &own {
            let t = self.fun().locals[*l].1;
            self.put(&format!("{} {} = {};", c_type(t), self.local(*l), zero(t)))
        }
        self.choices(before, "1");
        let question = self.expr(question, line);
        self.line(line, &format!("some_ |= {question} ? V_BIT[h_] : 0;\n}}\nin_ |= (uint64_t)some_ << j_;\n}}"));
        let body = std::mem::replace(&mut self.out, out);
        own.extend(&l.own);
        // whatever else it mentions is handed over. The lines that name the file are not about names
        let (f, mut heads, mut args) = (self.fun(), String::new(), String::new());
        let code = body.lines().filter(|l| !l.starts_with('#'));
        let words = code.flat_map(|l| l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'));
        for word in words.collect::<BTreeSet<&str>>() {
            let is = |l: &usize| !own.contains(l) && local(f, *l) == word;
            let mine = || (0..f.locals.len()).find(is).map(|l| format!("{} ", c_type(f.locals[l].1)));
            if let Some(t) = self.names.get(word).cloned().or_else(mine) {
                let _ = write!(heads, ", {t}{word}");
                let _ = write!(args, ", {word}");
            }
        }
        self.states += 1;
        let name = format!("{}_asks_{}", self.usual_name(self.f), self.states);
        let _ = write!(
            self.helpers,
            "V_APART uint64_t {name}(VWorld *w, const VBound *b, int row_, int from_{heads}) {{\n\
             uint64_t in_ = 0;\n{body}return in_;\n}}\n"
        );
        format!("{name}(w, b, row_, from_{args}) & here_")
    }
    /// Something that is asked for once, before a question is worked out for many: one value, or where many of them are.
    fn known(&mut self, t: &str, what: String, are_many: bool) -> String {
        let asks = self.asks.as_mut().expect("a question");
        let n = asks.known.len();
        let n = *asks.known.entry(what.clone()).or_insert_with(|| {
            let t = format!("const {t} {}", if are_many { "*" } else { "" });
            let _ = writeln!(asks.before, "{t}q{n}_ = {what};");
            self.names.insert(format!("q{n}_"), t);
            n
        });
        format!("q{n}_")
    }
    /// An `if` that only decides which value is kept becomes just that, so that a processor can do many at once.
    fn choices(&mut self, b: &[Stmt], when: &str) {
        for s in b {
            let pick = |t: &str, new: String, old: &str| match t {
                _ if when == "1" => new,
                "float" => format!("v_pick({when}, {new}, {old})"),
                "_Bool" => format!("({when} & {new}) | (!{when} & {old})"),
                "const char *" => format!("{when} ? {new} : {old}"),
                t => format!("({t})v_pick_whole({when}, (int64_t){new}, (int64_t){old})"),
            };
            match &s.kind {
                // where something is in a list only matters to whoever looks there
                St::Find { .. } => self.stmt(s),
                St::Call(..) if when == "1" => self.stmt(s),
                St::Call(..) => {
                    self.put(&format!("if ({when}) {{"));
                    self.stmt(s);
                    self.put("}")
                }
                St::Let(i, _) | St::Look(i, _) => {
                    let x = match &s.kind {
                        St::Let(_, x) => self.expr(x, s.line),
                        St::Look(_, item) => self.look(*i, item, s.line),
                        _ => unreachable!(),
                    };
                    let (to, t) = (self.local(*i), c_type(self.fun().locals[*i].1));
                    let new = if t == "VVec" && when != "1" {
                        let all = ["x", "y", "z"].map(|a| pick("float", format!("n_.{a}"), &format!("{to}.{a}")));
                        format!("v_vec({})", all.join(", "))
                    } else {
                        pick(t, "n_".into(), &to)
                    };
                    self.line(s.line, &format!("{{ {t} n_ = {x}; {to} = {new}; }}"))
                }
                St::Set(p, x) => {
                    let (to, x) = (self.place(p, 0, s.line), self.expr(x, s.line));
                    let t = stored(self.p.kinds[p.at[0].0].columns[p.at[0].1].store);
                    let new = pick(t, "n_".into(), &to);
                    self.line(s.line, &format!("{{ {t} n_ = {x}; {to} = {new}; }}"))
                }
                St::SetVec(p, x) => {
                    let x = self.expr(x, s.line);
                    let all: String = (0..3)
                        .map(|i| {
                            let to = self.place(p, i, s.line);
                            format!(" {to} = {};", pick("float", format!("n_.{}", ["x", "y", "z"][i]), &to))
                        })
                        .collect();
                    self.line(s.line, &format!("{{ VVec n_ = {x};{all} }}"))
                }
                St::If(c, yes, no) => {
                    self.states += 1;
                    let (c, name) = (self.expr(c, s.line), format!("if{}_", self.states));
                    self.line(s.line, &format!("const _Bool {name} = {c};"));
                    let and = |x: String| if when == "1" { x } else { format!("({when} & {x})") };
                    self.choices(yes, &and(name.clone()));
                    self.choices(no, &and(format!("!{name}")))
                }
                _ => unreachable!("a simple function"),
            }
        }
    }
    fn local(&self, i: usize) -> String {
        format!("{}{}", if self.fun().is_task { "s->" } else { "" }, local(self.fun(), i))
    }
    /// Leaves at once if the task that is running has just been ended.
    fn over(&mut self) {
        let f = self.fun();
        let give = match f.gives {
            _ if f.is_task => "V_OVER".to_string(),
            None => String::new(),
            Some(Ty::Vec) => "v_vec(0, 0, 0)".into(),
            Some(_) => "0".into(),
        };
        self.put(&format!("if (v_over(w)) return {give};"))
    }
    /// Changes a value, and writes down what it was if this can be part of a step that fails.
    fn set(&self, store: Store, to: &str, v: &str) -> String {
        if !self.fun().facts.undo {
            return format!("{to} = {v};");
        }
        let kind = match store {
            Store::Num => "num",
            Store::Bool => "bool",
            Store::Link => "link",
            Store::Tick => "tick",
            _ => unreachable!("the runtime changes lists"),
        };
        format!("v_set_{kind}(w, &{to}, {v});")
    }
    fn stmt(&mut self, s: &Stmt) {
        let line = s.line;
        match &s.kind {
            St::Let(i, x) => {
                if self.fun().locals[*i].1 == Ty::Num
                    && *i >= self.fun().params
                    && set_in(&self.fun().body, *i) == 1
                    && let Some(whole) = self.whole(x)
                {
                    self.whole.insert(*i, whole);
                }
                let x = self.expr(x, line);
                self.line(line, &format!("{} = {x};", self.local(*i)))
            }
            St::Set(p, x) => {
                let x = self.expr(x, line);
                let to = self.place(p, 0, line);
                let store = self.p.kinds[p.at[0].0].columns[p.at[0].1].store;
                self.line(line, &self.set(store, &to, &x))
            }
            St::SetVec(p, x) => {
                let x = self.expr(x, line);
                let all: Vec<_> = (0..3).map(|i| self.place(p, i, line)).collect();
                let sets: String =
                    (0..3).map(|i| self.set(Store::Num, &all[i], ["n_.x", "n_.y", "n_.z"][i]) + " ").collect();
                self.line(line, &format!("{{ VVec n_ = {x}; {sets}}}"))
            }
            St::If(c, yes, no) => {
                let c = self.expr(c, line);
                self.line(line, &format!("if ({c}) {{"));
                self.block(yes);
                if !no.is_empty() {
                    self.put("} else {");
                    self.block(no)
                }
                self.put("}")
            }
            St::Return(x) => {
                let x = x.as_ref().map(|x| self.expr(x, line));
                let give = if self.fun().is_task { "V_DONE".into() } else { x.unwrap_or_default() };
                self.line(line, &format!("return {give};"))
            }
            St::Call(into, c) => {
                let args: String = c.args.iter().map(|a| format!(", {}", self.expr(a, line))).collect();
                // code of a part in a list is told which list it is
                let list = |c: &Self, f: usize, row: &str| match c.list_of(f) {
                    Some(l) => match c.held.iter().find(|h| h.0 == l && row == "row_") {
                        Some(h) => format!(", &{}", h.1),
                        None => format!(", (const VHeld[1]){{ v_hold(w, &V_AT(VItems, {}, {})[{row}]) }}", l.0, l.1),
                    },
                    None => String::new(),
                };
                // and code that is called in a loop, where the fields are that it asks for
                let fields = |c: &mut Self, f: usize, row: &str| -> String {
                    let k = c.p.funs[f].kind.expect("kind");
                    let all = c.lent_to(f);
                    let one = |i: usize| match &mut c.fields {
                        Some(known) if row == "row_" => {
                            known.insert(i);
                            c.names.insert(format!("f{i}_"), format!("{} *", c.kept(c.p.kinds[k].columns[i].store)));
                            format!(", f{i}_")
                        }
                        _ => format!(", &V_AT({}, {k}, {i})[{row}]", c.kept(c.p.kinds[k].columns[i].store)),
                    };
                    all.into_iter().map(one).collect()
                };
                let into = into.map(|i| format!("{} = ", self.local(i))).unwrap_or_default();
                let one = |c: &mut Self, f: usize, row: &str| {
                    if c.is_smooth || c.asks.is_some() {
                        c.smooth.insert(f);
                    }
                    let more = list(c, f, row) + &fields(c, f, row);
                    format!("{into}{}(w, b, {row}{more}{args});", c.name(f))
                };
                let call = match &c.who {
                    Who::Me => one(self, c.funs[0].1, "row_"),
                    who => {
                        let (_, kind, mut row) = self.find(who, line);
                        if matches!((who, &self.asks), (Who::Row(i), Some(asks)) if *i == asks.item) {
                            row = format!("({row} + k_)")
                        }
                        let funs = c.funs.iter().map(|(k, f)| (k.expect("kind"), *f)).collect();
                        self.by_kind(who, funs, &kind, line, |c, _, f| one(c, f, &row))
                    }
                };
                self.line(line, &call);
                if c.funs.iter().any(|f| self.p.funs[f.1].facts.ends) {
                    self.over()
                }
            }
            St::Do(a) => self.act(a, line),
            St::Wait(d) => {
                let d = self.expr(d, line);
                self.states += 1;
                let n = self.states;
                self.line(
                    line,
                    &format!(
                        "t->wake = w->tick + v_ticks(w, {d}, {line}); t->state = {n}; return V_LATER;\ncase {n}:;"
                    ),
                )
            }
            St::Slide { distance, time, body, state } => {
                let (d, time) = (self.expr(distance, line), self.expr(time, line));
                self.states += 1;
                let n = self.states;
                let [k, count, by, long, was] = state.map(|i| self.local(i));
                let kind = self.fun().kind.expect("kind");
                let column = |role| self.p.kinds[kind].columns.iter().position(|c| c.role == role).expect("body");
                debug_assert_eq!(*body, column(Role::Velocity));
                let (push, moves) = (column(Role::Push), column(Role::Moves));
                let move_it = self.set(Store::Bool, &format!("V_AT(_Bool, {kind}, {moves})[row_]"), "1");
                let steps: String = ["x", "y", "z"]
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let to = format!("V_AT(float, {kind}, {})[row_]", push + i);
                        self.set(Store::Num, &to, &format!("{to} + ({by}.{a} * new_ - {by}.{a} * old_)")) + "\n"
                    })
                    .collect();
                self.line(
                    line,
                    &format!(
                        "{by} = {d}; {long} = {time}; {count} = v_ticks(w, {long}, {line}); {k} = 0; {was} = 0;\ncase {n}:;\n\
                         while ({k} < {count}) {{\n\
                         if (t->stepped == w->tick) {{ t->wake = w->tick + 1; t->state = {n}; return V_LATER; }}\n\
                         t->stepped = w->tick; {k}++;\n\
                         {{ float to_ = {k} == {count} ? 1.0f : (float)((double){k} * (double)w->dt) / {long};\n\
                         float new_ = v_eased(to_), old_ = v_eased({was});\n\
                         {move_it}\n{steps}{was} = to_; }}\n}}"
                    ),
                )
            }
            St::While(before, c, body) => {
                self.line(line, "for (;;) {");
                self.block(before);
                let c = self.expr(c, line);
                self.line(line, &format!("if (!({c})) break;\nv_spend(w, {line});"));
                self.inside(body);
                self.put("}")
            }
            St::Sift { many, again, quick, each } => {
                self.sifts = Some((*many, *again, quick.clone()));
                self.stmt(each)
            }
            St::Count { from, to, state, body } => {
                if let (Expr::Num(v), 0) = (from, set_in(body, state[0]))
                    && v.fract() == 0.0
                    && v.abs() < facts::MOST_TURNS as f32
                {
                    // most loops say themselves how far they go
                    let most = facts::MOST_TURNS;
                    let most = if let Expr::Num(to) = to { to.abs().min(most as f32) as i64 + 1 } else { most };
                    let how = format!("({} + {})", *v as i64, self.local(state[3]));
                    self.whole.insert(state[0], (how, v.abs() as i64 + most));
                }
                // a loop that asks many at once goes through a list to its end, from a whole number on
                let sifted = match (self.sifts.take(), from, to) {
                    (Some(sifts), Expr::Num(begins), Expr::Bin(_, all, _)) => {
                        let Expr::Length(list) = &**all else { unreachable!() };
                        self.states += 1;
                        Some((sifts, self.states, format!("({}.count - {})", self.list(list, line).0, *begins as i64)))
                    }
                    _ => None,
                };
                let (from, to) = (self.expr(from, line), self.expr(to, line));
                let [i, first, last, index] = state.map(|i| self.local(i));
                self.line(line, &format!("{first} = {from}; {last} = {to};"));
                let is = format!("{i} = {first} + (float){index};");
                if let Some((sifts, n, rows)) = sifted {
                    let shadow =
                        format!("int64_t {index} = from_ + k_; float {i} = {first} + (float){index}; (void){i};\n");
                    let own = vec![state[0], state[3]];
                    self.put(&format!("{{\n{index} = 0;"));
                    let (room, item, there) = (rows.clone(), usize::MAX, None);
                    self.sift(sifts, s, body, &Sifted { n, item, rows, room, index, there, is, shadow, own });
                    return self.put(&format!("out{n}_:; }}"));
                }
                self.put(&format!(
                    "for ({index} = 0;; {index}++) {{\n{is}\nif (!({i} <= {last})) break;\nv_spend(w, {line});"
                ));
                self.inside(body);
                self.put("}")
            }
            St::Each { item, list, kinds, body } => {
                let store = self.p.kinds[list.at[0].0].columns[list.at[0].1].store;
                // the loop goes through the list as it is now, and needs a copy only if that can change
                let changed = facts::of(self.p, self.f, body).changes;
                let copy = list.at.iter().any(|l| changed.contains(l));
                let (mut list, item) = (self.place(list, 0, line), self.local(*item));
                self.states += 1;
                let n = self.states;
                let (t, skip) = match store {
                    Store::Nums => ("float", String::new()),
                    Store::Vecs => ("VVec", String::new()),
                    _ => ("VLink", format!("\nif (!{}) continue;", self.is_one(kinds, &item))),
                };
                if store == Store::Links {
                    self.line(line, &format!("{{ VItems *const p{n}_ = &{list}; v_tidy(w, p{n}_);"));
                    list = format!("*p{n}_")
                } else {
                    self.put("{")
                }
                self.line(
                    line,
                    &format!(
                        "const VItems l{n}_ = {list}; const {t} *const at{n}_ = {};\n\
                         for (int i{n}_ = 0; i{n}_ < l{n}_.count; i{n}_++) {{\nv_spend(w, {line});\n{item} = at{n}_[i{n}_];{skip}",
                        if copy { format!("w->rt->copy(w, &l{n}_, sizeof({t}))") } else { format!("l{n}_.at") }
                    ),
                );
                self.inside(body);
                self.put("} }")
            }
            St::All { item, kinds, body } => {
                self.states += 1;
                let (n, id, item) = (self.states, *item, self.local(*item));
                let all: String = kinds.iter().map(|k| format!("{k}, ")).collect();
                let (index, sifts) = (format!("i{n}_"), self.sifts.take());
                let this = if sifts.is_some() { format!("kind{n}_") } else { format!("k{n}_[j{n}_]") };
                let kind = if let [k] = kinds[..] { k.to_string() } else { this.clone() };
                let is = format!("{item} = v_me(w, b, {this}, {index});");
                // a loop that asks many at once is so long in C that no compiler finds out by itself what stays the same in
                // it. So it asks where the fields are before it begins
                let stays = sifts.is_some() && {
                    let does = facts::of(self.p, self.f, body);
                    kinds.iter().all(|k| does.fields_stay(*k))
                };
                let row = format!("V_ROW({item}, {kind}, {index})");
                self.rows.insert(id, Rows { n, kinds: kinds.clone(), kind, row, held: stays.then(BTreeMap::new) });
                let types = [("i", "int "), ("j", "int "), ("k", "const int *"), ("kind", "int ")];
                self.names.extend(types.map(|(name, t)| (format!("{name}{n}_"), t.into())));
                self.line(
                    line,
                    &format!(
                        "{{ static const int k{n}_[] = {{ {all}-1 }}; const uint64_t born{n}_ = w->born;\n\
                         for (int j{n}_ = 0; k{n}_[j{n}_] >= 0; j{n}_++)"
                    ),
                );
                if let Some(sifts) = sifts.clone() {
                    // no kind moves during a step
                    self.put(&format!(
                        "{{\nconst int kind{n}_ = k{n}_[j{n}_];\n\
                         const VKind *const all{n}_ = &w->kinds[b->rows[kind{n}_]];\nint {index} = 0;"
                    ));
                    let (rows, room) = (format!("all{n}_->rows"), format!("v_room(all{n}_->rows)"));
                    let there = Some(format!("v_is_in(w, all{n}_, {index}, born{n}_)"));
                    let (shadow, own, start) = (String::new(), vec![], self.out.len());
                    self.sift(sifts, s, body, &Sifted { n, item: id, rows, room, index, there, is, shadow, own });
                    let Rows { kind, held, .. } = self.rows[&id].clone();
                    for (at, name) in held.into_iter().flatten() {
                        let (k, c) = at[0];
                        let t = stored(self.p.kinds[k].columns[c].store);
                        let first = match at[..] {
                            [_] => format!("V_AT({t}, {k}, {c})"),
                            _ => format!("{}(b, {kind}, 0)", self.reach(at, false, true)),
                        };
                        self.out.insert_str(start, &format!("{t} *const {name} = {first};\n"))
                    }
                } else {
                    self.put(&format!(
                        "for (int {index} = 0; {index} < w->kinds[b->rows[{this}]].rows; {index}++) {{\nv_spend(w, {line});\n\
                         if (!v_is_there(w, b, {this}, {index}, born{n}_)) continue;\n{is}"
                    ));
                    // two loops in C if there are several kinds, and then leaving them has to leave both
                    self.out_of.push((kinds.len() > 1).then_some(n));
                    self.block(body);
                    self.out_of.pop();
                }
                self.rows.remove(&id);
                self.put("}");
                if sifts.is_some() || kinds.len() > 1 {
                    self.put(&format!("out{n}_:;"))
                }
                self.put("}")
            }
            St::Items { item, list, body } => {
                let (list, id, item) = (self.list(list, line).0, *item, self.local(*item));
                self.states += 1;
                let (n, index) = (self.states, format!("i{}_", self.states));
                // it can become shorter on the way, and never longer than it was
                let rows = format!("v_least(n{n}_, {list}.count)");
                self.line(line, &format!("{{ const int n{n}_ = {list}.count;"));
                let is = format!("{item} = {index};");
                if let Some(sifts) = self.sifts.take() {
                    let (shadow, own) = (format!("int64_t {item} = from_ + k_; (void){item};\n"), vec![id]);
                    self.put(&format!("int {index} = 0;"));
                    let (room, item, there) = (rows.clone(), usize::MAX, None);
                    self.sift(sifts, s, body, &Sifted { n, item, rows, room, index, there, is, shadow, own });
                    return self.put(&format!("out{n}_:; }}"));
                }
                self.put(&format!(
                    "for (int {index} = 0; {index} < n{n}_ && {index} < {list}.count; {index}++) {{\nv_spend(w, {line});\n{is}"
                ));
                self.inside(body);
                self.put("} }")
            }
            St::Find { into, list, index } => {
                if self.asks.is_some() {
                    let (index, _) = self.whole(index).expect("the number of a loop through a list");
                    return self.line(line, &format!("{} = {index};", self.local(*into)));
                }
                let list = self.list(list, line).0;
                let (how, index) = match self.whole(index) {
                    Some((index, _)) => ("v_at", index),
                    None => ("v_find", self.expr(index, line)),
                };
                self.line(line, &format!("{} = {how}(w, {list}.count, {index}, {line});", self.local(*into)))
            }
            St::Look(i, item) => {
                let what = self.look(*i, item, line);
                self.line(line, &format!("{} = {what};", self.local(*i)))
            }
            St::SetItem(item, x) => {
                let (x, to) = (self.expr(x, line), self.item_at(item, 0, line));
                let (t, keeps) = (stored(self.item_store(item)), self.list(&item.list, line).1);
                self.line(line, &format!("{{ const {t} n_ = {x}; {} }}", self.set_in(&keeps, &to, "n_")))
            }
            St::SetItemVec(item, x) => {
                let x = self.expr(x, line);
                let all = [0, 1, 2].map(|a| self.item_at(item, a, line));
                let keeps = self.list(&item.list, line).1;
                let sets: String =
                    (0..3).map(|i| self.set_in(&keeps, &all[i], ["n_.x", "n_.y", "n_.z"][i]) + " ").collect();
                self.line(line, &format!("{{ const VVec n_ = {x}; {sets}}}"))
            }
            St::PutItem { list, at, values } => {
                let Store::Parts(r) = self.p.kinds[list.at[0].0].columns[list.at[0].1].store else { unreachable!() };
                let rows = &self.p.rows[r];
                let (mut first, mut then) = (String::new(), String::new());
                for (i, (f, vec, x)) in values.iter().enumerate() {
                    let (x, t) = (self.expr(x, line), stored(rows.fields[*f].store));
                    let _ = write!(first, "const {} a{i}_ = {x}; ", if *vec { "VVec" } else { t });
                    for (j, axis) in ["x", "y", "z"].iter().enumerate().take(if *vec { 3 } else { 1 }) {
                        let to = format!("V_FIELD({t}, l_, {})[i_]", rows.offset(f + j));
                        let v = if *vec { format!("a{i}_.{axis}") } else { format!("a{i}_") };
                        // nobody has seen what is new, so there is nothing to put back
                        let set = if at.is_some() { self.set_in("keeps_", &to, &v) } else { format!("{to} = {v};") };
                        let _ = write!(then, " {set}");
                    }
                }
                let s = match at {
                    Some(at) => {
                        let ((list, keeps), at) = (self.list(list, line), self.expr(at, line));
                        let then = then.replace(" l_,", &format!(" &{list},"));
                        format!(
                            "{{ {first}const int64_t i_ = v_at(w, {list}.count, {at}, {line}); VBlock *const keeps_ = {keeps}; (void)keeps_;{then} }}"
                        )
                    }
                    None => {
                        let list = self.place(list, 0, line);
                        format!(
                            "{{ {first}VItems *const l_ = &{list}; const int i_ = v_one_more(w, l_, &rows{r}, {line});{then} }}"
                        )
                    }
                };
                self.line(line, &s)
            }
            St::Break => match self.out_of.last() {
                Some(Some(n)) => self.line(line, &format!("goto out{n}_;")),
                _ => self.line(line, "break;"),
            },
            St::Continue => self.line(line, "continue;"),
            St::Make { into, kind, given } => {
                let into = self.local(*into);
                let (mut first, mut then) = (String::new(), String::new());
                for (i, (at, vec, x)) in given.iter().enumerate() {
                    let x = self.expr(x, line);
                    let c = &self.p.kinds[*kind].columns[*at];
                    let t = if *vec { "VVec" } else { stored(c.store) };
                    let _ = write!(first, "const {t} a{i}_ = {x}; ");
                    if *vec {
                        for (j, a) in ["x", "y", "z"].iter().enumerate() {
                            let _ = write!(then, " V_AT(float, {kind}, {})[r_] = a{i}_.{a};", at + j);
                        }
                    } else {
                        let _ = write!(then, " V_AT({t}, {kind}, {at})[r_] = a{i}_;");
                    }
                    if c.tuning {
                        let _ = write!(then, " b->at[{kind}][{at}]->own[r_] = 1;");
                    }
                }
                self.line(
                    line,
                    &format!(
                        "{{ {first}{into} = w->rt->make(w, b, {kind}, {line}); const int r_ = v_row(w, {into}); (void)r_;{then} }}"
                    ),
                )
            }
            St::Needs(x, kinds) => {
                let x = self.expr(x, line);
                let is = self.is_one(kinds, &x);
                let x = format!("{is} ? {x} : 0");
                self.line(line, &format!("w->rt->need(w, {x}, {line});"));
                self.over()
            }
        }
    }
    fn act(&mut self, a: &Act, line: u32) {
        let s = match a {
            Act::Restart(p) => {
                let p = self.place(p, 0, line);
                self.set(Store::Tick, &p, "w->tick")
            }
            Act::Clear(p) => {
                let p = self.place(p, 0, line);
                self.set(Store::Tick, &p, "-1")
            }
            Act::Countdown(p, d) => {
                let d = self.expr(d, line);
                let p = self.place(p, 0, line);
                self.set(Store::Tick, &p, &format!("w->tick + v_ticks(w, {d}, {line})"))
            }
            Act::AddBoost(p, name, by, d) => {
                let (by, d) = (self.expr(by, line), self.expr(d, line));
                let p = self.place(p, 0, line);
                format!(
                    "{{ VEffect e_ = {{ b->texts[{name}], (uint64_t)(w->tick + v_ticks(w, {d}, {line})), {by}, 0 }}; w->rt->add_effect(w, &{p}, e_); }}"
                )
            }
            Act::HoldBoost(p, name, by) => {
                let (by, p) = (self.expr(by, line), self.place(p, 0, line));
                format!(
                    "{{ VEffect e_ = {{ b->texts[{name}], w->running, {by}, 1 }}; w->rt->add_effect(w, &{p}, e_); }}"
                )
            }
            Act::Hold(p) => {
                format!(
                    "{{ VEffect e_ = {{ -1, w->running, 1.0f, 1 }}; w->rt->add_effect(w, &{}, e_); }}",
                    self.place(p, 0, line)
                )
            }
            Act::Run(p, v) => {
                let v = self.expr(v, line);
                let (x, z) = (self.place(p, 0, line), self.place(p, 2, line));
                format!(
                    "{{ VVec n_ = {v}; {} {} }}",
                    self.set(Store::Num, &x, "n_.x"),
                    self.set(Store::Num, &z, "n_.z")
                )
            }
            Act::Say(t) => format!("w->rt->say(w, {});", self.expr(t, line)),
            Act::Cue(t) => {
                let me = self.expr(&Expr::Me, line);
                format!("w->rt->cue(w, {me}, {});", self.expr(t, line))
            }
            Act::Destroy(x) => format!("w->rt->destroy(w, {});", self.expr(x, line)),
            Act::Add(p, x) => {
                let (t, rows) = (self.item(p).0, self.rows(p));
                let (p, x) = (self.place(p, 0, line), self.expr(x, line));
                format!(
                    "{{ const {t} n_ = {x}; VItems *const l_ = &{p}; const int i_ = v_one_more(w, l_, &{rows}, {line}); (({t} *)l_->at)[i_] = n_; }}"
                )
            }
            Act::Remove(p, x) => {
                let (t, kind) = self.item(p);
                let (p, x) = (self.place(p, 0, line), self.expr(x, line));
                format!("{{ const {t} n_ = {x}; w->rt->remove(w, &{p}, &n_, {kind}); }}")
            }
            Act::Empty(p) => format!("w->rt->empty(w, &{});", self.place(p, 0, line)),
            Act::Resize(p, n) => {
                let rows = self.rows(p);
                let (n, p) = (self.expr(n, line), self.place(p, 0, line));
                format!("w->rt->resize(w, &{p}, {n}, &{rows}, {line});")
            }
            Act::Start(who, to, args) => {
                let args: Vec<String> = args.iter().map(|a| self.expr(a, line)).collect();
                let one = |c: &Self, k: usize, i: usize, owner: &str| {
                    let id = c.p.kinds[k].tasks[i].fun;
                    let f = &c.p.funs[id];
                    let (mut first, mut then) = (String::new(), String::new());
                    for (l, a) in args.iter().enumerate() {
                        let _ = write!(first, "{} a{l}_ = {a}; ", c_type(f.locals[l].1));
                        let _ = write!(then, " n_->{} = a{l}_;", local(f, l));
                    }
                    let keep = if args.is_empty() { String::new() } else { format!("L{id} *n_ = ") };
                    format!("{{ {first}{keep}w->rt->start(w, b, {}, {owner}, {line});{then} }}", c.tasks[k] + i)
                };
                self.each_who(who, to, line, one)
            }
            Act::Stop(who, to) => {
                let one = |c: &Self, k: usize, i: usize, owner: &str| {
                    format!("w->rt->stop(w, b, {}, {owner});", c.tasks[k] + i)
                };
                self.each_who(who, to, line, one)
            }
        };
        self.line(line, &s);
        if matches!(a, Act::Start(..) | Act::Stop(..)) {
            self.over()
        }
    }
    fn each_who(
        &mut self,
        who: &Who,
        to: &[(usize, usize)],
        line: u32,
        one: impl Fn(&Self, usize, usize, &str) -> String,
    ) -> String {
        if let Who::Me = who {
            return one(self, to[0].0, to[0].1, &format!("v_me(w, b, {}, row_)", to[0].0));
        }
        let (link, kind, _) = self.find(who, line);
        self.by_kind(who, to.to_vec(), &kind, line, |c, k, i| one(c, k, i, &link))
    }
    /// Somebody else, in C: the link, the kind and the row. If nobody knows better, the last two have to be looked up.
    fn find(&mut self, who: &Who, line: u32) -> (String, String, String) {
        match who {
            Who::Me => unreachable!("this one is always at hand"),
            Who::Link(l) => {
                let l = self.expr(l, line);
                (l.clone(), format!("v_kind(w, b, {l})"), format!("v_row(w, {l})"))
            }
            Who::Row(i) => {
                let Rows { kind, row, .. } = self.rows[i].clone();
                (self.local(*i), kind, row)
            }
        }
    }
    /// Where a value is, for each kind that this loop goes through.
    fn among(&self, i: usize, p: &Place, axis: usize) -> Vec<(usize, usize)> {
        p.at.iter().filter(|a| self.rows[&i].kinds.contains(&a.0)).map(|a| (a.0, a.1 + axis)).collect()
    }
    /// Does one thing for each kind that somebody can be. Without a choice, there is nothing to ask.
    fn by_kind(
        &mut self,
        who: &Who,
        mut all: Vec<(usize, usize)>,
        kind: &str,
        line: u32,
        mut one: impl FnMut(&mut Self, usize, usize) -> String,
    ) -> String {
        if let Who::Row(i) = who {
            all.retain(|a| self.rows[i].kinds.contains(&a.0));
            if let [(k, what)] = all[..] {
                return one(self, k, what);
            }
        }
        let all: String =
            all.into_iter().map(|(k, what)| format!("case {k}: {} break; ", one(self, k, what))).collect();
        format!("switch ({kind}) {{ {all}default: {} }}", gone(line))
    }
    /// What a list holds, in C and for the runtime.
    fn item(&self, p: &Place) -> (&'static str, &'static str) {
        match self.p.kinds[p.at[0].0].columns[p.at[0].1].store {
            Store::Nums => ("float", "V_NUMS"),
            Store::Vecs => ("VVec", "V_VECS"),
            _ => ("VLink", "V_LINKS"),
        }
    }
    fn rows(&self, p: &Place) -> String {
        match self.p.kinds[p.at[0].0].columns[p.at[0].1].store {
            Store::Parts(r) => format!("rows{r}"),
            Store::Nums => "V_ROWS_OF_NUMBERS".into(),
            Store::Vecs => "V_ROWS_OF_VECTORS".into(),
            _ => "V_ROWS_OF_LINKS".into(),
        }
    }
    /// Changes something in a list, and writes down what it was if this can be part of a step that fails, and if the
    /// step has not got the memory for this list itself.
    fn set_in(&self, keeps: &str, to: &str, v: &str) -> String {
        if self.fun().facts.undo { format!("V_PUT(w, {keeps}, {to}, {v});") } else { format!("{to} = {v};") }
    }
    fn item_store(&self, i: &Item) -> Store {
        match (self.p.kinds[i.list.at[0].0].columns[i.list.at[0].1].store, i.field) {
            (Store::Parts(r), Some(f)) => self.p.rows[r].fields[f].store,
            _ => Store::Num,
        }
    }
    /// What is in a list, for this local.
    fn look(&mut self, i: usize, item: &Item, line: u32) -> String {
        if self.fun().locals[i].1 != Ty::Vec {
            return self.item_at(item, 0, line);
        }
        let all = [0, 1, 2].map(|a| self.item_at(item, a, line));
        format!("v_vec({})", all.join(", "))
    }
    /// One single value in a list, or one of the three of a vector.
    fn item_at(&mut self, i: &Item, axis: usize, line: u32) -> String {
        let store = self.p.kinds[i.list.at[0].0].columns[i.list.at[0].1].store;
        let (list, field) = (self.list(&i.list, line).0, i.field.unwrap_or(0) + axis);
        let (t, all, at) = (self.kept(self.item_store(i)), format!("((float *){list}.at)"), self.expr(&i.at, line));
        let (t, all) = match store {
            Store::Parts(r) => (t, format!("V_FIELD({t}, &{list}, {})", self.p.rows[r].offset(field))),
            _ => ("float", all),
        };
        // a question is only asked of what is there
        let (all, at) = match self.asks {
            Some(_) => (self.known(t, all, true), at),
            None => (all, format!("v_at(w, {list}.count, {at}, {line})")),
        };
        match store {
            Store::Vecs => format!("{all}[{at} * 3 + {field}]"),
            _ => self.seen(self.item_store(i), format!("{all}[{at}]")),
        }
    }
    /// One single value, or one of the three of a vector.
    fn place(&mut self, p: &Place, axis: usize, line: u32) -> String {
        if let Some(asks) = self.asks.take() {
            // nothing changes while a question is worked out
            let (it, store) = (self.place(p, axis, line), self.p.kinds[p.at[0].0].columns[p.at[0].1].store);
            let is_all = matches!(p.who, Who::Row(i) if i == asks.item);
            self.asks = Some(asks);
            return if is_all {
                let t = self.kept(store);
                let at = if t == stored(store) { format!("&{it}") } else { format!("(const {t} *)&{it}") };
                format!("{}[k_]", self.known(t, at, true))
            } else {
                self.known(stored(store), it, false)
            };
        }
        match &p.who {
            Who::Me => {
                let (k, c) = p.at[0];
                if self.in_groups && self.p.kinds[k].columns[c].store == Store::Bool {
                    return format!("y{c}_");
                }
                if self.many {
                    return format!("c{}_[row_]", c + axis);
                }
                if let Some(known) = &mut self.fields {
                    known.insert(c + axis);
                    return format!("(*f{}_)", c + axis);
                }
                format!("V_AT({}, {k}, {})[row_]", stored(self.p.kinds[k].columns[c].store), c + axis)
            }
            Who::Link(l) => {
                let l = self.expr(l, line);
                let at = p.at.iter().map(|a| (a.0, a.1 + axis)).collect();
                format!("(*{}(w, b, {l}, {line}))", self.reach(at, false, false))
            }
            Who::Row(i) => {
                let (at, (_, kind, row)) = (self.among(*i, p, axis), self.find(&p.who, line));
                let Rows { n, held, .. } = self.rows.get_mut(i).expect("a loop over everyone");
                if let Some(held) = held {
                    let name = format!("r{n}_{}_", held.len());
                    return format!("{}[{row}]", held.entry(at).or_insert(name));
                }
                match at[..] {
                    [(k, c)] => format!("V_AT({}, {k}, {c})[{row}]", stored(self.p.kinds[k].columns[c].store)),
                    _ => format!("(*{}(b, {kind}, {row}))", self.reach(at, false, true)),
                }
            }
        }
    }
    /// Whether a link leads to one of these kinds. After a live edit it can lead to an object that has lost the part.
    fn is_one(&mut self, kinds: &[usize], l: &str) -> String {
        if let [k] = kinds {
            return format!("(v_kind(w, b, {l}) == {k})");
        }
        let n = self.reach.len();
        let id = *self.reach.entry((kinds.iter().map(|k| (*k, usize::MAX)).collect(), false, false)).or_insert(n);
        if id == n {
            let all: String = kinds.iter().map(|k| format!("case {k}: ")).collect();
            let _ = writeln!(
                self.helpers,
                "static inline _Bool is{id}(VWorld *w, const VBound *b, VLink l) {{\n    switch (v_kind(w, b, l)) {{ {all}return 1; default: return 0; }}\n}}"
            );
        }
        format!("is{id}(w, b, {l})")
    }
    /// A function that finds a value of somebody who can be of these kinds, through a link or in a row that is known.
    fn reach(&mut self, at: Vec<(usize, usize)>, vec: bool, by_row: bool) -> String {
        let n = self.reach.len();
        let id = *self.reach.entry((at.clone(), vec, by_row)).or_insert(n);
        if id == n {
            let store = stored(self.p.kinds[at[0].0].columns[at[0].1].store);
            let row = if by_row { "row" } else { "v_row(w, l)" };
            let get = |k: usize, c: usize| format!("V_AT({store}, {k}, {c})[{row}]");
            let give = |k: usize, c: usize| match vec {
                false => format!("return &{};", get(k, c)),
                true => format!("return v_vec({}, {}, {});", get(k, c), get(k, c + 1), get(k, c + 2)),
            };
            let gives = if vec { "VVec ".to_string() } else { format!("{store} *") };
            let whole = if by_row {
                // it is certain to be one of them, so nobody has to ask whether it is the last one
                let (last, others) = at.split_last().expect("a kind");
                let others: String =
                    others.iter().map(|(k, c)| format!("    if (kind == {k}) {}\n", give(*k, *c))).collect();
                format!("(const VBound *b, int kind, int row) {{\n{others}    {}\n}}", give(last.0, last.1))
            } else {
                let all: String = at.iter().map(|(k, c)| format!("    case {k}: {}\n", give(*k, *c))).collect();
                format!(
                    "(VWorld *w, const VBound *b, VLink l, int line) {{\n    switch (v_kind(w, b, l)) {{\n{all}    default: \
                     w->rt->fault(w, line, V_GONE);\n    }}\n}}"
                )
            };
            let _ = writeln!(self.helpers, "static inline {gives}at{id}{whole}");
        }
        format!("at{id}")
    }
    fn expr(&mut self, x: &Expr, line: u32) -> String {
        let it = self.plain(x, line);
        let Some(needed) = &self.needed else { return it };
        let t = match x {
            Expr::Num(_) | Expr::Dt | Expr::Length(_) | Expr::HowMany(_) | Expr::Amount(_) => "float",
            Expr::Local(i) => c_type(self.fun().locals[*i].1),
            Expr::Get(p) => stored(self.p.kinds[p.at[0].0].columns[p.at[0].1].store),
            Expr::GetVec(_) => "VVec",
            // the rest is worked out from these
            _ => return it,
        };
        match t {
            "float" => format!("v_if({needed}, {it})"),
            "VVec" => format!("v_if_vec({needed}, {it})"),
            _ => it,
        }
    }
    /// The second half of a multiplication, a division or a comparison. If it is not needed, the first half is 0. Then a
    /// number that is written there can stay, and nothing is divided by 0.
    fn second(&mut self, op: Op, x: &Expr, line: u32) -> String {
        let (Some(needed), false) = (self.needed.clone(), matches!(op, Op::Add | Op::Sub)) else {
            return self.expr(x, line);
        };
        match x {
            Expr::Dt => self.plain(x, line),
            Expr::Num(v) if v.is_finite() && (op != Op::Div || *v != 0.0) => number(*v),
            _ if op == Op::Div => format!("v_pick({needed}, {}, 1)", self.expr(x, line)),
            _ => self.expr(x, line),
        }
    }
    fn plain(&mut self, x: &Expr, line: u32) -> String {
        macro_rules! e {
            ($x:expr) => {
                self.expr($x, line)
            };
        }
        match x {
            Expr::Num(v) => number(*v),
            Expr::Bool(b) => format!("{}", *b as u8),
            Expr::Text(t) => format!("{}", Quoted(&self.p.texts[*t])),
            Expr::Nobody => "(VLink)0".into(),
            Expr::Me => format!("v_me(w, b, {}, row_)", self.fun().kind.expect("kind")),
            Expr::Dt if self.many => "dt_".into(),
            Expr::Dt => "w->dt".into(),
            Expr::Local(i) => self.local(*i),
            Expr::Get(p) => {
                let it = self.place(p, 0, line);
                self.seen(self.p.kinds[p.at[0].0].columns[p.at[0].1].store, it)
            }
            Expr::GetVec(p) => match &p.who {
                Who::Link(l) => {
                    let l = e!(l);
                    format!("{}(w, b, {l}, {line})", self.reach(p.at.clone(), true, false))
                }
                Who::Row(i) if self.rows[i].held.is_none() && self.asks.is_none() && self.among(*i, p, 0).len() > 1 => {
                    let (at, (_, kind, row)) = (self.among(*i, p, 0), self.find(&p.who, line));
                    format!("{}(b, {kind}, {row})", self.reach(at, true, true))
                }
                _ => {
                    format!("v_vec({}, {}, {})", self.place(p, 0, line), self.place(p, 1, line), self.place(p, 2, line))
                }
            },
            Expr::Vec(v) => format!("v_vec({}, {}, {})", e!(&v[0]), e!(&v[1]), e!(&v[2])),
            Expr::Axis(v, i) => format!("v_axis({}, {i})", e!(v)),
            Expr::Bin(op, a, b) => {
                let (a, b) = (e!(a), self.second(*op, b, line));
                let op = match op {
                    Op::Add => "+",
                    Op::Sub => "-",
                    Op::Mul => "*",
                    Op::Div => "/",
                    Op::Eq => "==",
                    Op::Ne => "!=",
                    Op::Lt => "<",
                    Op::Gt => ">",
                    Op::Le => "<=",
                    Op::Ge => ">=",
                };
                format!("({a} {op} {b})")
            }
            Expr::VecBin(op, a, b) => {
                format!("{}({}, {})", if *op == Op::Add { "v_add" } else { "v_sub" }, e!(a), e!(b))
            }
            Expr::Scale(op, a, b) => {
                format!("{}({}, {})", if *op == Op::Mul { "v_mul" } else { "v_div" }, e!(a), self.second(*op, b, line))
            }
            Expr::Same(Ty::Link, a, b) if self.asks.is_some() => {
                // one of the two is the object itself, and the other one is whoever is asked
                let item = if let Expr::Local(i) = &**a {
                    i
                } else if let Expr::Local(i) = &**b {
                    i
                } else {
                    unreachable!()
                };
                let Rows { kind, row, .. } = &self.rows[item];
                format!("(({kind} == {}) & ({row} + k_ == row_))", self.fun().kind.expect("kind"))
            }
            Expr::Same(t, a, b) => match t {
                Ty::Vec => format!("{}({}, {})", self.way("vec_same"), e!(a), e!(b)),
                Ty::Text => format!("(strcmp({}, {}) == 0)", e!(a), e!(b)),
                Ty::Link => format!("v_same(w, {}, {})", e!(a), e!(b)),
                _ => format!("({} == {})", e!(a), e!(b)),
            },
            // both halves are worked out in any case. If the first one has settled it, the second one is only about zeros
            Expr::And(a, b) | Expr::Or(a, b) if self.in_groups => {
                let is_and = matches!(x, Expr::And(..));
                let first = e!(a);
                self.states += 1;
                let name = format!("is{}_", self.states);
                self.line(line, &format!("const _Bool {name} = {first};"));
                let goes_on = if is_and { name.clone() } else { format!("!{name}") };
                let around = self.needed.clone();
                self.needed = Some(if let Some(a) = &around { format!("({a} & {goes_on})") } else { goes_on });
                let second = e!(b);
                self.needed = around;
                format!("({name} {} {second})", if is_and { "&" } else { "|" })
            }
            Expr::And(a, b) if self.has_no_jumps() => format!("({} & {})", e!(a), e!(b)),
            Expr::Or(a, b) if self.has_no_jumps() => format!("({} | {})", e!(a), e!(b)),
            Expr::And(a, b) => format!("({} && {})", e!(a), e!(b)),
            Expr::Or(a, b) => format!("({} || {})", e!(a), e!(b)),
            Expr::Not(a) => format!("(!{})", e!(a)),
            Expr::Neg(a) => format!("(-{})", e!(a)),
            Expr::NegVec(a) => format!("v_neg({})", e!(a)),
            Expr::Min(a, b) => format!("{}({}, {})", self.way("min"), e!(a), e!(b)),
            Expr::Max(a, b) => format!("{}({}, {})", self.way("max"), e!(a), e!(b)),
            Expr::Lerp(v) => format!("v_lerp({}, {}, {})", e!(&v[0]), e!(&v[1]), e!(&v[2])),
            Expr::LerpVec(v) => format!("v_lerp_vec({}, {}, {})", e!(&v[0]), e!(&v[1]), e!(&v[2])),
            Expr::IsZero(v) => format!("{}({})", self.way("is_zero"), e!(v)),
            Expr::Normalized(v) => format!("{}({})", self.way("normalized"), e!(v)),
            Expr::Far(v) => format!("v_length({})", e!(v)),
            Expr::Near(_, v, than) => format!("v_near({}, {})", e!(v), e!(than)),
            Expr::Exists(l, kinds) => {
                let l = e!(l);
                self.is_one(kinds, &l)
            }
            // whoever is gone does not count
            Expr::Length(p) if self.p.kinds[p.at[0].0].columns[p.at[0].1].store == Store::Links => {
                format!("w->rt->length(w, &{})", self.place(p, 0, line))
            }
            Expr::Length(p) => format!("(float){}.count", self.place(p, 0, line)),
            Expr::HowMany(kinds) => {
                let all: Vec<_> = kinds.iter().map(|k| format!("w->kinds[b->rows[{k}]].alive")).collect();
                format!("(float)({})", all.join(" + "))
            }
            Expr::Has(p, x) => {
                let (t, kind) = self.item(p);
                let (p, x) = (self.place(p, 0, line), e!(x));
                format!("w->rt->has(w, &{p}, (const {t}[]){{ {x} }}, {kind})")
            }
            Expr::Within(p, d) => format!("{}(w, {}, {})", self.way("within"), self.place(p, 0, line), e!(d)),
            Expr::Finished(p) if self.has_no_jumps() => format!("v_smooth_finished(w, {})", self.place(p, 0, line)),
            Expr::Finished(p) => format!("(w->tick >= {})", self.place(p, 0, line)),
            Expr::IsOn(p) => format!("v_is_on(w, &{})", self.place(p, 0, line)),
            Expr::Amount(p) => format!("w->rt->amount(w, &{})", self.place(p, 0, line)),
        }
    }

    /// What the world wants to know about this version of the game.
    fn table(&mut self) {
        let p = self.p;
        let mut o = String::from("\n#line 1 \"juke\"\n");
        for (k, kind) in p.kinds.iter().enumerate() {
            let _ = writeln!(o, "static const VColumnInfo columns{k}[] = {{");
            for c in &kind.columns {
                let (first, tick) = match c.first {
                    First::Num(v) => (number(v), 0),
                    First::Bool(b) => (format!("{}", b as u8), 0),
                    First::Never => ("0".into(), -1),
                    First::Empty => ("0".into(), 0),
                };
                let (name, shown) = (Quoted(&c.name), Quoted(&c.shown));
                let _ = writeln!(
                    o,
                    "    {{ {name}, {shown}, {}, {}, {}, {}, {first}, {tick}{} }},",
                    code(c.store),
                    role(c.role),
                    c.tuning as u8,
                    c.line,
                    if let Store::Parts(r) = c.store { format!(", &rows{r}") } else { String::new() }
                );
            }
            o += "    { 0 }\n};\n"
        }
        for (k, kind) in p.kinds.iter().enumerate() {
            for (i, (kinds, _)) in kind.touches.iter().enumerate() {
                let all: String = kinds.iter().map(|k| format!("{k}, ")).collect();
                let _ = writeln!(o, "static const int touched{k}_{i}[] = {{ {all}-1 }};");
            }
            let one = |(i, (_, f)): (usize, &(Vec<usize>, usize))| {
                format!("{{ {}, touched{k}_{i}, {} }}, ", p.funs[*f].facts.can_fail as u8, self.name(*f))
            };
            let all: String = kind.touches.iter().enumerate().map(one).collect();
            let _ = writeln!(o, "static const VTouchInfo touches{k}[] = {{ {all}{{ 0 }} }};");
        }
        o += "static const VKindInfo kinds[] = {\n";
        for (k, kind) in p.kinds.iter().enumerate() {
            let fails = kind.update.is_some_and(|u| p.funs[u].facts.can_fail) as u8;
            let update = if kind.update.is_some() { format!("update{k}") } else { "0".into() };
            let (name, columns, touches) = (Quoted(&kind.name), kind.columns.len(), kind.touches.len());
            let _ = writeln!(o, "    {{ {name}, columns{k}, {columns}, {touches}, {fails}, {update}, touches{k} }},");
        }
        o += "    { 0 }\n};\n";
        for t in p.kinds.iter().flat_map(|k| &k.tasks) {
            let f = &p.funs[t.fun];
            let one =
                |u: &(usize, usize)| if u.1 == ANY { format!("{}, -1, ", u.0) } else { format!("{}, {}, ", u.0, u.1) };
            let uses: String = f.facts.reaches.iter().map(one).collect();
            let _ = writeln!(o, "static const int uses{}[] = {{ {uses}0 }};", t.fun);
            let kind = |t: Ty| match t {
                Ty::Num => "V_L_NUM",
                Ty::Vec => "V_L_VEC",
                Ty::Bool => "V_L_BOOL",
                Ty::Text => "V_L_TEXT",
                Ty::Link => "V_L_LINK",
                Ty::Count => "V_L_COUNT",
            };
            let i = t.fun;
            let all: String = (0..f.locals.len())
                .map(|l| format!("{{ offsetof(L{i}, {}), {} }}, ", local(f, l), kind(f.locals[l].1)))
                .collect();
            let _ = writeln!(o, "static const VLocalInfo locals{i}[] = {{ {all}{{ 0 }} }};");
        }
        o += "static const VTaskInfo tasks[] = {\n";
        for (k, kind) in p.kinds.iter().enumerate() {
            for t in &kind.tasks {
                let f = &p.funs[t.fun];
                let (i, n) = (t.fun, f.facts.reaches.len());
                let (name, turn, locals) = (Quoted(&f.shown), self.name(i), f.locals.len());
                let _ = writeln!(o, "    {{ {name}, {k}, sizeof(L{i}), {n}, {locals}, {turn}, uses{i}, locals{i} }},");
            }
        }
        o += "    { 0 }\n};\nstatic const char *const texts[] = { ";
        for t in &p.texts {
            let _ = write!(o, "{}, ", Quoted(t));
        }
        o += "0 };\nstatic const VFile files[] = { ";
        // whoever has only one file knows which one a message means
        let files = if p.lines.0.len() > 1 { &p.lines.0[..] } else { &[] };
        for (name, before) in files {
            let _ = write!(o, "{{ {}, {before} }}, ", Quoted(name));
        }
        let count: usize = p.kinds.iter().map(|k| k.tasks.len()).sum();
        let _ = writeln!(
            o,
            "{{ 0 }} }};\nstatic const VGame game = {{ JUKE_RT_ABI, {}, {count}, {}, {}, {:#x}u, kinds, tasks, texts, files }};\n\
             V_EXPORT const VGame *juke_game(void) {{ return &game; }}",
            p.kinds.len(),
            p.texts.len(),
            files.len(),
            p.id
        );
        self.out += &o
    }
}
fn gone(line: u32) -> String {
    format!("w->rt->fault(w, {line}, V_GONE);")
}
