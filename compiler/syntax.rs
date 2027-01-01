//! Text to a syntax tree. Nothing here knows about types, and nothing about C.
use crate::libraries::FOLDER;
use std::sync::Arc;

pub type Name = Arc<str>;
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct At {
    pub line: u32,
    pub col: u32,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Error {
    /// Nothing if the game is in one file.
    pub file: String,
    pub at: At,
    pub message: String,
}
pub type Res<T> = Result<T, Error>;
pub fn fail<T>(message: impl Into<String>, at: At) -> Res<T> {
    Err(Error { file: String::new(), at, message: message.into() })
}

#[derive(Clone, PartialEq, Debug)]
pub enum Tok {
    /// The digits, and the unit written against them.
    Num(f64, &'static str),
    Text(Name),
    Name(Name),
    Op(&'static str),
    Line,
    End,
}
/// Every unit, what one of it is worth in metres and seconds, and to which power each of them is.
const UNITS: [(&str, f64, i8, i8); 5] =
    [("m/s^2", 1.0, 1, -2), ("m/s", 1.0, 1, -1), ("ms", 0.001, 0, 1), ("s", 1.0, 0, 1), ("m", 1.0, 1, 0)];
/// The same for a number that has this unit, or none.
pub fn worth(v: f64, unit: &str) -> (f32, i8, i8) {
    let (_, one, metres, seconds) = UNITS.into_iter().find(|u| u.0 == unit).unwrap_or(("", 1.0, 0, 0));
    ((v * one) as f32, metres, seconds)
}
const OPS: [&str; 26] = [
    "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "+", "-", "*", "/", "<", ">", "=", ".", ",", ":", "?", "(", ")",
    "{", "}", "[", "]", "^",
];
/// `before` is how many lines there are in the files before this one.
fn lex(src: &str, before: u32) -> Res<Vec<(Tok, At)>> {
    let mut out = vec![];
    for (n, text) in src.lines().enumerate() {
        let mut i = 0;
        while let Some(c) = text[i..].chars().next() {
            let (rest, at) =
                (&text[i..], At { line: before + n as u32 + 1, col: text[..i].chars().count() as u32 + 1 });
            let word = |s: &str| s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
            if c.is_whitespace() {
                i += c.len_utf8()
            } else if rest.starts_with("//") {
                break;
            } else if c.is_ascii_digit() {
                let whole = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                let more = rest[whole..]
                    .strip_prefix('.')
                    .map_or(0, |f| f.find(|c: char| !c.is_ascii_digit()).unwrap_or(f.len()));
                let len = if more > 0 { whole + 1 + more } else { whole };
                let after = &rest[len..];
                let unit = UNITS.into_iter().map(|u| u.0).find(|u| {
                    after
                        .strip_prefix(u)
                        .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
                });
                if unit.is_none() && word(after) > 0 {
                    return fail(
                        format!(
                            "there is no unit called {}. Juke knows m, s, ms, m/s and m/s^2",
                            &after[..word(after)]
                        ),
                        at,
                    );
                }
                out.push((Tok::Num(rest[..len].parse().expect("digits"), unit.unwrap_or("")), at));
                i += len + unit.map_or(0, str::len)
            } else if word(rest) > 0 {
                if word(rest) > 40 {
                    return fail("a name can have 40 letters at most", at);
                }
                out.push((Tok::Name(rest[..word(rest)].into()), at));
                i += word(rest)
            } else if let Some(t) = rest.strip_prefix('"') {
                let Some(end) = t.find('"') else { return fail("this text has no end", at) };
                out.push((Tok::Text(t[..end].into()), at));
                i += end + 2
            } else if let Some(op) = OPS.into_iter().find(|o| rest.starts_with(o)) {
                out.push((Tok::Op(op), at));
                i += op.len()
            } else {
                return fail(format!("{c} does not belong here"), at);
            }
        }
        out.push((Tok::Line, At { line: before + n as u32 + 1, col: text.chars().count() as u32 + 1 }))
    }
    let at = At { line: before + src.lines().count().max(1) as u32, col: 1 };
    out.push((Tok::End, at));
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub at: At,
    pub kind: Ex,
}
#[derive(Clone, Debug)]
pub enum Ex {
    Num(f64, &'static str),
    Text(Name),
    Name(Name),
    Dot(Box<Expr>, Name),
    Call(Box<Expr>, Vec<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    /// `make Gem(worth: 5) at place`: what, its first values, and where.
    Make(Name, Vec<(Name, Expr)>, Option<Box<Expr>>),
    /// `sprites[3]`
    At(Box<Expr>, Box<Expr>),
    /// `Sprite(image: 3)`: a part for a list, and its first values.
    New(Name, Vec<(Name, Expr)>),
}
/// What a `for each` goes through.
#[derive(Clone, Debug)]
pub enum Over {
    /// `1 to 5`, with both ends.
    Count(Expr, Expr),
    /// `all(Gem)`
    All(Type),
    List(Expr),
}
#[derive(Clone, Debug)]
pub struct Stmt {
    pub at: At,
    pub kind: St,
}
#[derive(Clone, Debug)]
pub enum St {
    Let(Name, Expr),
    Set(Expr, &'static str, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Return(Option<Expr>),
    Wait(Expr),
    Start(Expr),
    Stop(Expr),
    Needs(Expr),
    While(Expr, Vec<Stmt>),
    Each(Name, Over, Vec<Stmt>),
    Break,
    Continue,
    Destroy(Expr),
    Do(Expr),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Type {
    pub name: Name,
    pub maybe: bool,
    /// `list of Gem`
    pub list: bool,
    pub at: At,
}
#[derive(Clone, Debug)]
pub struct Field {
    pub name: Name,
    /// Only the file that it is in can use it. The same goes for functions, tasks, objects and parts. This decides which code
    /// compiles, and never what a game does, as long as every name means who it did.
    pub is_private: bool,
    pub ty: Option<Type>,
    pub value: Option<Expr>,
    /// Tuning values for this one use of a part, as in `Health(max: 60)`.
    pub given: Vec<(Name, Expr)>,
    pub at: At,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FunKind {
    On,
    Task,
    Function,
}
#[derive(Clone, Debug)]
pub struct Fun {
    pub kind: FunKind,
    pub name: Name,
    pub is_private: bool,
    pub params: Vec<(Name, Type)>,
    pub body: Vec<Stmt>,
    pub at: At,
}
/// An object or a part. They are written the same way.
#[derive(Clone, Debug)]
pub struct Thing {
    pub name: Name,
    /// What the host calls an object, and what the number of the program has for both. That is the name, unless several have it
    /// or the main file gives another one. See names.rs.
    pub called: Name,
    pub is_part: bool,
    pub is_private: bool,
    pub tuning: Vec<Field>,
    pub fields: Vec<Field>,
    pub funs: Vec<Fun>,
    pub at: At,
}

/// What stands in one file.
pub struct Text {
    pub all: Vec<Top>,
    /// Every type that it names, and where. Some of these are in other files.
    pub named: Vec<(Name, At)>,
    pub aliases: Vec<Alias>,
}
/// `Health as PlantHealth`, behind `use crops with`.
pub struct Alias {
    /// The file, as `use` names it.
    pub of: Name,
    pub from: (Name, At),
    pub to: (Name, At),
}
pub enum Top {
    /// `use enemies`, or `use enemies/wolf`. For `use library weather`, this is `libraries/weather/main`.
    Use(Name, At),
    Thing(Thing),
}

struct Parser {
    toks: Vec<(Tok, At)>,
    i: usize,
    depth: u32,
    /// How many things have been strung together since the last statement or field, with `+`, a dot or anything else.
    terms: u32,
    named: Vec<(Name, At)>,
    /// `Coin()` in the object or part that we are in: a new part for a list, or a call of a function of its own.
    either: Vec<(Name, At)>,
    aliases: Vec<Alias>,
}
const MAX_DEPTH: u32 = 100;
const MAX_TERMS: u32 = 1000;

/// The objects and parts of a game in one file.
pub fn parse(src: &str) -> Res<Vec<Thing>> {
    crate::files::together(&src.into()).map(|(tree, _)| tree)
}
/// One file of a game. Its lines go on counting from the files before it.
pub fn file(src: &str, before: u32) -> Res<Text> {
    let mut p = Parser::new(lex(src, before)?);
    let mut all = vec![];
    loop {
        p.lines();
        if *p.tok() == Tok::End {
            p.named.sort_by_key(|n| (n.1.line, n.1.col));
            return Ok(Text { all, named: p.named, aliases: p.aliases });
        }
        let at = p.at();
        // it only means something here, so everywhere else it is a name like any other. The same goes for `library`, `with`,
        // `as` and `private`
        all.push(if p.take("use") { Top::Use(p.uses()?, at) } else { Top::Thing(p.thing()?) })
    }
}
/// The file that a line names with `use`, if it does.
pub fn used(line: &str) -> Option<Name> {
    let mut p = Parser::new(lex(line, 0).ok()?);
    let path = p.take("use").then(|| p.path().ok())?;
    path.filter(|_| p.is("with") || *p.tok() == Tok::Line)
}
impl Parser {
    fn new(toks: Vec<(Tok, At)>) -> Parser {
        Parser { toks, i: 0, depth: 0, terms: 0, named: vec![], either: vec![], aliases: vec![] }
    }
    fn tok(&self) -> &Tok {
        &self.toks[self.i].0
    }
    fn at(&self) -> At {
        self.toks[self.i].1
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.i].0.clone();
        self.i = (self.i + 1).min(self.toks.len() - 1);
        t
    }
    fn lines(&mut self) {
        while *self.tok() == Tok::Line {
            self.i += 1
        }
    }
    fn is(&self, w: &str) -> bool {
        match self.tok() {
            Tok::Op(o) => *o == w,
            Tok::Name(n) => &**n == w,
            _ => false,
        }
    }
    fn take(&mut self, w: &str) -> bool {
        let yes = self.is(w);
        if yes {
            self.i += 1
        }
        yes
    }
    fn found(&self) -> String {
        match self.tok() {
            Tok::Num(..) => "a number".into(),
            Tok::Text(t) => format!("\"{t}\""),
            Tok::Name(n) => n.to_string(),
            Tok::Op(o) => o.to_string(),
            Tok::Line => "the end of the line".into(),
            Tok::End => "the end of the file".into(),
        }
    }
    fn want(&mut self, w: &'static str) -> Res<()> {
        if self.take(w) { Ok(()) } else { fail(format!("expected {w}, but found {}", self.found()), self.at()) }
    }
    fn name(&mut self) -> Res<Name> {
        let (at, found) = (self.at(), self.found());
        match self.next() {
            Tok::Name(n) if !WORDS.contains(&&*n) => Ok(n),
            _ => fail(format!("expected a name, but found {found}"), at),
        }
    }
    /// After a dot every word is only a name, as in `pause.start(1s)`.
    fn any_name(&mut self) -> Res<Name> {
        if let Tok::Name(n) = self.tok().clone() {
            self.next();
            return Ok(n);
        }
        self.name()
    }
    /// The file that somebody names behind `use`.
    fn path(&mut self) -> Res<Name> {
        let at = self.at();
        // `library` is a name like any other, so a file or a folder can be called that. It only means one with a name behind it
        if self.is("library") {
            let one_word = "a library is named with one word, as in use library weather";
            match self.toks[self.i + 1].0.clone() {
                Tok::Name(name) if &*name != "with" => {
                    (self.next(), self.next());
                    if self.is("/") || self.is(".") {
                        return fail(one_word, at);
                    }
                    return Ok(format!("{FOLDER}{name}/main").into());
                }
                Tok::Text(_) => return fail(one_word, at),
                _ => {}
            }
        }
        let how = "a file is named without quotes and without .jk, as in use enemies";
        if let Tok::Text(_) = self.tok() {
            return fail(how, at);
        }
        let mut path = self.any_name()?.to_string();
        while self.take("/") {
            path = format!("{path}/{}", self.any_name()?)
        }
        if self.is(".") {
            return fail(how, at);
        }
        if let Some(rest) = path.strip_prefix(FOLDER) {
            let name = rest.split('/').next().unwrap_or_default();
            let why = "what is in the folder libraries can only be used as a library";
            return fail(format!("{why}, as in use library {name}"), at);
        }
        Ok(path.into())
    }
    /// `enemies/wolf with Fur as Coat, Bite as Sting`, or the same with `library weather` in front: what follows `use`.
    fn uses(&mut self) -> Res<Name> {
        let of = self.path()?;
        let mut more = self.take("with");
        while more {
            let at = self.at();
            let from = (self.name()?, at);
            self.want("as")?;
            let at = self.at();
            let to = (self.name()?, at);
            self.aliases.push(Alias { of: of.clone(), from, to });
            more = self.take(",")
        }
        self.end_of_line()?;
        Ok(of)
    }
    /// A comma or a new line between the things in brackets.
    fn list<T>(&mut self, end: &'static str, mut one: impl FnMut(&mut Self) -> Res<T>) -> Res<Vec<T>> {
        let mut out = vec![];
        loop {
            self.lines();
            if self.take(end) {
                return Ok(out);
            }
            out.push(one(self)?);
            let new_line = *self.tok() == Tok::Line;
            self.lines();
            if !self.take(",") && !self.is(end) && !new_line {
                return fail(format!("expected {end}, but found {}", self.found()), self.at());
            }
        }
    }
    fn ty(&mut self) -> Res<Type> {
        let at = self.at();
        let list = self.is("list") && matches!(&self.toks[self.i + 1].0, Tok::Name(n) if &**n == "of");
        if list {
            self.i += 2
        }
        let name = self.name()?;
        self.named.push((name.clone(), at));
        Ok(Type { name, maybe: self.take("?"), list, at })
    }
    /// Whether `private` stands in front of a name here. It is no reserved word, so something can be called that as well: then
    /// `:`, `=` or a bracket follows.
    fn private(&mut self) -> bool {
        self.is("private") && matches!(self.toks[self.i + 1].0, Tok::Name(_)) && self.take("private")
    }
    fn thing(&mut self) -> Res<Thing> {
        let is_private = self.take("private");
        let at = self.at();
        let is_part = self.take("part");
        if !is_part && !self.take("object") {
            let what = if is_private { "private belongs in front of" } else { "a file holds" };
            let and = if is_private { "an object or a part" } else { "objects and parts" };
            return fail(format!("{what} {and}, but this is {}", self.found()), at);
        }
        let name = self.name()?;
        let (called, tuning, fields, funs) = (name.clone(), vec![], vec![], vec![]);
        let mut t = Thing { name, called, is_part, is_private, tuning, fields, funs, at };
        self.want("{")?;
        loop {
            self.lines();
            let is_private = self.private();
            let at = self.at();
            if self.take("}") {
                let is_part = |n: &Name| t.funs.iter().all(|f| f.name != *n);
                self.named.extend(self.either.drain(..).filter(|n| is_part(&n.0)));
                return Ok(t);
            }
            if self.is("tuning") && is_private {
                return fail("private belongs in front of each value in tuning that is to be private", at);
            }
            if self.take("tuning") {
                self.want("{")?;
                loop {
                    self.lines();
                    if self.take("}") {
                        break;
                    }
                    let is_private = self.private();
                    let at = self.at();
                    let name = self.name()?;
                    self.want("=")?;
                    t.tuning.push(Field { name, is_private, ty: None, value: Some(self.expr()?), given: vec![], at });
                    self.end_of_line()?
                }
                continue;
            }
            let kind = [("on", FunKind::On), ("task", FunKind::Task), ("function", FunKind::Function)]
                .into_iter()
                .find(|k| self.is(k.0) && matches!(self.toks[self.i + 1].0, Tok::Name(_)));
            if let Some((_, kind)) = kind {
                self.i += 1;
                if kind == FunKind::On && is_private {
                    return fail("nobody calls an event by its name, so it cannot be private", at);
                }
                let name = self.name()?;
                let params = if self.take("(") {
                    self.list(")", |p| {
                        let n = p.name()?;
                        p.want(":")?;
                        Ok((n, p.ty()?))
                    })?
                } else {
                    vec![]
                };
                t.funs.push(Fun { kind, name, is_private, params, body: self.block()?, at });
                self.end_of_line()?;
                continue;
            }
            let mut f = Field { name: self.name()?, is_private, ty: None, value: None, given: vec![], at };
            if self.take(":") {
                f.ty = Some(self.ty()?);
                f.given = self.given()?;
                if self.take("=") {
                    f.value = Some(self.expr()?)
                }
            } else {
                self.want("=")?;
                f.value = Some(self.expr()?)
            }
            t.fields.push(f);
            self.end_of_line()?
        }
    }
    /// Whether this is `(max: 60` or the like, and not `(60`.
    fn names_values(&self) -> bool {
        let mut next = self.toks[self.i + 1..].iter().map(|t| &t.0).skip_while(|t| **t == Tok::Line);
        self.is("(") && matches!(next.next(), Some(Tok::Name(_))) && next.next() == Some(&Tok::Op(":"))
    }
    /// `(max: 60, speed: 3m/s)`, or nothing.
    fn given(&mut self) -> Res<Vec<(Name, Expr)>> {
        if !self.take("(") {
            return Ok(vec![]);
        }
        self.list(")", |p| {
            let n = p.name()?;
            p.want(":")?;
            Ok((n, p.expr()?))
        })
    }
    fn end_of_line(&mut self) -> Res<()> {
        self.terms = 0;
        if matches!(self.tok(), Tok::Line | Tok::End) || self.is("}") {
            Ok(())
        } else {
            fail(format!("this line should end here, but there is more: {}", self.found()), self.at())
        }
    }
    fn block(&mut self) -> Res<Vec<Stmt>> {
        self.deeper()?;
        self.want("{")?;
        let mut out = vec![];
        loop {
            self.lines();
            if self.take("}") {
                self.depth -= 1;
                return Ok(out);
            }
            out.push(self.stmt()?);
            self.end_of_line()?
        }
    }
    fn deeper(&mut self) -> Res<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { fail("this is nested too deeply", self.at()) } else { Ok(()) }
    }
    /// Each one is inside of the next: `a.b.c` is a dot behind another dot.
    fn term(&mut self, at: At) -> Res<()> {
        self.terms += 1;
        if self.terms > MAX_TERMS { fail("this has too many terms", at) } else { Ok(()) }
    }
    fn stmt(&mut self) -> Res<Stmt> {
        let at = self.at();
        let kind = if self.take("let") {
            let n = self.name()?;
            self.want("=")?;
            St::Let(n, self.expr()?)
        } else if self.take("if") {
            let c = self.expr()?;
            let a = self.block()?;
            // "else" may be on the line below
            let i = self.i;
            self.lines();
            let b = if !self.take("else") {
                self.i = i;
                vec![]
            } else if self.is("if") {
                self.deeper()?;
                let s = self.stmt()?;
                self.depth -= 1;
                vec![s]
            } else {
                self.block()?
            };
            St::If(c, a, b)
        } else if self.take("return") {
            St::Return(if matches!(self.tok(), Tok::Line) || self.is("}") { None } else { Some(self.expr()?) })
        } else if self.take("wait") {
            St::Wait(self.expr()?)
        } else if self.take("start") {
            St::Start(self.expr()?)
        } else if self.take("stop") {
            St::Stop(self.expr()?)
        } else if self.take("needs") {
            St::Needs(self.expr()?)
        } else if self.take("destroy") {
            St::Destroy(self.expr()?)
        } else if self.take("break") {
            St::Break
        } else if self.take("continue") {
            St::Continue
        } else if self.take("while") {
            let c = self.expr()?;
            St::While(c, self.block()?)
        } else if self.take("for") {
            self.want("each")?;
            let n = self.name()?;
            self.want("in")?;
            let x = self.expr()?;
            let over = if self.take("to") {
                Over::Count(x, self.expr()?)
            } else {
                match &x.kind {
                    Ex::Call(f, a) if matches!(&f.kind, Ex::Name(n) if &**n == "all") => {
                        let [Expr { kind: Ex::Name(n), at }] = &a[..] else {
                            return fail("all takes an object or a part, as in all(Gem)", x.at);
                        };
                        Over::All(Type { name: n.clone(), maybe: false, list: false, at: *at })
                    }
                    _ => Over::List(x),
                }
            };
            St::Each(n, over, self.block()?)
        } else {
            let a = self.expr()?;
            match ["=", "+=", "-=", "*=", "/="].into_iter().find(|o| self.take(o)) {
                Some(op) => St::Set(a, op, self.expr()?),
                None => St::Do(a),
            }
        };
        Ok(Stmt { at, kind })
    }
    fn expr(&mut self) -> Res<Expr> {
        self.binary(0)
    }
    fn binary(&mut self, level: usize) -> Res<Expr> {
        const LEVELS: [&[&str]; 5] = [&["or"], &["and"], &["==", "!=", "<", ">", "<=", ">="], &["+", "-"], &["*", "/"]];
        if level == 2 && self.is("not") {
            let at = self.at();
            self.i += 1;
            self.deeper()?;
            let x = self.binary(2)?;
            self.depth -= 1;
            return Ok(Expr { at, kind: Ex::Not(Box::new(x)) });
        }
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut a = self.binary(level + 1)?;
        let mut terms = 0;
        loop {
            // a long condition may go on with "and" or "or" on the next line
            let i = self.i;
            if level < 2 {
                self.lines()
            }
            let at = self.at();
            let Some(op) = LEVELS[level].iter().find(|o| self.take(o)) else {
                self.i = i;
                return Ok(a);
            };
            self.lines();
            if level == 2 && terms > 0 {
                return fail("compare two things at a time, with \"and\" between them", at);
            }
            terms += 1;
            if terms > 100 {
                return fail("this has too many terms", at);
            }
            self.term(at)?;
            let b = self.binary(level + 1)?;
            a = Expr { at, kind: Ex::Bin(op, Box::new(a), Box::new(b)) }
        }
    }
    fn unary(&mut self) -> Res<Expr> {
        self.deeper()?;
        let (at, found) = (self.at(), self.found());
        let kind = match self.next() {
            Tok::Op("-") => Ex::Neg(Box::new(self.unary()?)),
            Tok::Num(v, u) => Ex::Num(v, u),
            Tok::Text(t) => Ex::Text(t),
            Tok::Op("(") => {
                self.lines();
                let x = self.expr()?;
                self.lines();
                self.want(")")?;
                x.kind
            }
            Tok::Name(n) if &*n == "make" => {
                let of = self.at();
                let (what, given) = (self.name()?, self.given()?);
                self.named.push((what.clone(), of));
                let place = if self.take("at") { Some(Box::new(self.expr()?)) } else { None };
                self.depth -= 1;
                return Ok(Expr { at, kind: Ex::Make(what, given, place) });
            }
            Tok::Name(n) if !WORDS.contains(&&*n) => Ex::Name(n),
            _ => return fail(format!("{found} does not belong here"), at),
        };
        let mut x = Expr { at, kind };
        loop {
            let at = self.at();
            if self.take(".") {
                x = Expr { at, kind: Ex::Dot(Box::new(x), self.any_name()?) }
            } else if self.take("[") {
                x = Expr { at, kind: Ex::At(Box::new(x), Box::new(self.expr()?)) };
                self.want("]")?
            } else if self.names_values()
                && let Ex::Name(n) = &x.kind
            {
                self.named.push((n.clone(), x.at));
                x = Expr { at: x.at, kind: Ex::New(n.clone(), self.given()?) }
            } else if self.take("(") {
                let with = self.list(")", |p| p.expr())?;
                if let Ex::Name(f) = &x.kind {
                    match with.first() {
                        None => self.either.push((f.clone(), x.at)),
                        Some(Expr { kind: Ex::Name(n), at }) if &**f == "all" => self.named.push((n.clone(), *at)),
                        _ => {}
                    }
                }
                x = Expr { at, kind: Ex::Call(Box::new(x), with) }
            } else {
                self.depth -= 1;
                return Ok(x);
            }
            self.term(at)?
        }
    }
}
const WORDS: [&str; 23] = [
    "part", "object", "tuning", "task", "function", "let", "if", "else", "return", "wait", "start", "stop", "needs",
    "and", "or", "not", "while", "for", "in", "break", "continue", "make", "destroy",
];
