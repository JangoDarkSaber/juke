//! Lexer and parser.
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
pub struct Error {
    pub message: String,
    pub at: At,
}
pub type Res<T> = Result<T, Error>;
pub fn fail<T>(message: impl Into<String>, at: At) -> Res<T> {
    Err(Error { message: message.into(), at })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Num,
    Id,
    Str,
    Op,
    End,
}
#[derive(Clone, Debug)]
struct Tok {
    kind: Kind,
    text: String,
    num: f64,
    unit: Option<String>,
    at: At,
    nl: bool,
}

fn lex(src: &str) -> Res<Vec<Tok>> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut start, mut nl) = (0, 1u32, 0, true);
    let word = |x: char| x.is_ascii_alphanumeric() || x == '_';
    let mut out = vec![];
    while i < c.len() {
        let at = At { line, col: (i - start + 1) as u32 };
        let next = c.get(i + 1).copied().unwrap_or('\0');
        match c[i] {
            ' ' | '\t' | '\r' => {
                i += 1;
                continue;
            }
            '\n' => {
                i += 1;
                line += 1;
                start = i;
                nl = true;
                continue;
            }
            '/' if next == '/' => {
                while i < c.len() && c[i] != '\n' {
                    i += 1
                }
                continue;
            }
            _ => {}
        }
        let from = i;
        let mut tok = Tok { kind: Kind::Op, text: String::new(), num: 0.0, unit: None, at, nl };
        if c[i].is_ascii_digit() {
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1
            }
            if i + 1 < c.len() && c[i] == '.' && c[i + 1].is_ascii_digit() {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1
                }
            }
            tok.kind = Kind::Num;
            tok.num = c[from..i].iter().collect::<String>().parse().unwrap_or(f64::INFINITY);
            tok.text = tok.num.to_string();
            if i < c.len() && word(c[i]) {
                let u = i;
                while i < c.len() && word(c[i]) {
                    i += 1
                }
                tok.unit = Some(c[u..i].iter().collect());
            }
        } else if word(c[i]) {
            while i < c.len() && word(c[i]) {
                i += 1
            }
            tok.kind = Kind::Id;
            tok.text = c[from..i].iter().collect();
        } else if let Some(end) = (c[i] == '"')
            .then(|| c[i + 1..].iter().position(|x| matches!(x, '"' | '\n')).filter(|n| c[i + 1 + n] == '"'))
            .flatten()
        {
            tok.kind = Kind::Str;
            tok.text = c[i + 1..i + 1 + end].iter().collect();
            i += end + 2;
        } else {
            let two: String = [c[i], next].iter().collect();
            if ["->", "&&", "||", "<=", ">=", "==", "!=", "-=", "+=", "*=", "/="].contains(&two.as_str()) {
                tok.text = two;
                i += 2
            } else if "-+*/=<>!(){}:,.?@".contains(c[i]) {
                tok.text = c[i].to_string();
                i += 1
            } else {
                return fail(
                    format!(
                        "Unexpected character \"{}\"",
                        match c[i] {
                            '"' => "\\\"".into(),
                            '\\' => "\\\\".into(),
                            x => x.to_string(),
                        }
                    ),
                    at,
                );
            }
        }
        out.push(tok);
        nl = false;
    }
    out.push(Tok {
        kind: Kind::End,
        text: "the end of the file".into(),
        num: 0.0,
        unit: None,
        at: At { line, col: 1 },
        nl: true,
    });
    Ok(out)
}

#[derive(Debug)]
pub struct Expr {
    pub k: Ex,
    pub at: At,
}
#[derive(Debug)]
pub enum Ex {
    Num(f64, Option<String>),
    Str(Rc<str>),
    Name(String),
    Dot(Box<Expr>, String),
    Un(char, Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
}
#[derive(Debug)]
pub struct Stmt {
    pub k: St,
    pub at: At,
}
#[derive(Debug)]
pub enum St {
    Let { mutable: bool, name: String, ty: Option<TypeName>, value: Expr, other: Option<Vec<Stmt>> },
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    For(String, Expr, Vec<Stmt>),
    Return(Option<Expr>),
    Await(Expr),
    Set(Expr, Option<char>, Expr),
    Do(Expr),
}
#[derive(Debug, Clone)]
pub struct TypeName {
    pub name: String,
    pub arg: Option<Box<TypeName>>,
    pub at: At,
}
pub struct Const {
    pub name: String,
    pub value: Expr,
    pub at: At,
}
pub struct Field {
    pub name: String,
    pub ty: TypeName,
    pub default: Option<Expr>,
    pub from: Option<String>,
    pub at: At,
}
pub struct Struct {
    pub name: String,
    pub tuning: bool,
    pub fields: Vec<Field>,
}
pub struct Param {
    pub name: String,
    pub ty: TypeName,
    pub at: At,
}
pub struct Func {
    pub name: String,
    pub is_async: bool,
    pub on: Option<String>,
    pub params: Vec<Param>,
    pub ret: Option<TypeName>,
    pub body: Vec<Stmt>,
    pub at: At,
}
#[derive(Default)]
pub struct Module {
    pub consts: Vec<Const>,
    pub structs: Vec<Struct>,
    pub fns: Vec<Func>,
}

const LEVELS: [&[&str]; 5] = [&["||"], &["&&"], &["==", "!=", "<", "<=", ">", ">="], &["+", "-"], &["*", "/"]];
const MAX_NESTING: u32 = 60;

struct Parser {
    toks: Vec<Tok>,
    i: usize,
    depth: u32,
    nested: u32,
}
impl Parser {
    fn cur(&self) -> &Tok {
        &self.toks[self.i]
    }
    fn at(&self) -> At {
        self.cur().at
    }
    fn peek(&self, v: &str) -> bool {
        let t = self.cur();
        matches!(t.kind, Kind::Id | Kind::Op) && t.text == v
    }
    fn next(&mut self) -> Tok {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1
        }
        t
    }
    fn eat(&mut self, v: &str) -> Option<Tok> {
        self.peek(v).then(|| self.next())
    }
    fn need(&mut self, v: &str) -> Res<Tok> {
        match self.eat(v) {
            Some(t) => Ok(t),
            None => fail(format!("Expected \"{v}\" but found \"{}\"", self.cur().text), self.at()),
        }
    }
    fn name(&mut self, what: &str) -> Res<Tok> {
        if self.cur().kind == Kind::Id {
            Ok(self.next())
        } else {
            fail(format!("Expected {what} but found \"{}\"", self.cur().text), self.at())
        }
    }
    fn nest<T>(&mut self, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        if self.nested >= MAX_NESTING {
            return fail("This is nested too deeply", self.at());
        }
        self.nested += 1;
        let r = f(self);
        self.nested -= 1;
        r
    }
    fn ty(&mut self) -> Res<TypeName> {
        self.nest(|p| {
            let n = p.name("a type")?;
            let mut t = TypeName { name: n.text, arg: None, at: n.at };
            if p.eat("<").is_some() {
                t.arg = Some(Box::new(p.ty()?));
                p.need(">")?;
            }
            Ok(t)
        })
    }
    fn block(&mut self) -> Res<Vec<Stmt>> {
        self.nest(|p| {
            p.need("{")?;
            let d = std::mem::take(&mut p.depth);
            let mut b = vec![];
            while !p.peek("}") {
                if p.cur().kind == Kind::End {
                    return fail("A \"{\" is never closed", p.at());
                }
                b.push(p.stmt()?);
            }
            p.next();
            p.depth = d;
            Ok(b)
        })
    }
    fn args(&mut self) -> Res<Vec<Expr>> {
        self.need("(")?;
        self.depth += 1;
        let mut a = vec![];
        while !self.peek(")") {
            a.push(self.expr()?);
            if self.eat(",").is_none() {
                break;
            }
        }
        self.depth -= 1;
        self.need(")")?;
        Ok(a)
    }
    fn expr(&mut self) -> Res<Expr> {
        self.nest(|p| p.level(0))
    }
    fn level(&mut self, l: usize) -> Res<Expr> {
        if l == LEVELS.len() {
            return self.unary();
        }
        let mut a = self.level(l + 1)?;
        while self.cur().kind == Kind::Op
            && LEVELS[l].contains(&self.cur().text.as_str())
            && (self.depth > 0 || !self.cur().nl)
        {
            let o = self.next();
            let b = self.level(l + 1)?;
            a = Expr { at: o.at, k: Ex::Bin(o.text, Box::new(a), Box::new(b)) };
        }
        Ok(a)
    }
    fn unary(&mut self) -> Res<Expr> {
        for op in ['-', '!'] {
            if let Some(o) = self.eat(op.encode_utf8(&mut [0; 4])) {
                let a = self.nest(|p| p.unary())?;
                return Ok(Expr { at: o.at, k: Ex::Un(op, Box::new(a)) });
            }
        }
        self.postfix()
    }
    fn postfix(&mut self) -> Res<Expr> {
        let k = self.next();
        let at = k.at;
        let mut a = match k.kind {
            Kind::Num => Expr { at, k: Ex::Num(k.num, k.unit) },
            Kind::Str => Expr { at, k: Ex::Str(k.text.into()) },
            Kind::Op if k.text == "(" => {
                self.depth += 1;
                let a = self.expr()?;
                self.depth -= 1;
                self.need(")")?;
                a
            }
            Kind::Id if k.text == "if" => {
                let c = self.expr()?;
                self.need("{")?;
                let x = self.expr()?;
                self.need("}")?;
                self.need("else")?;
                let y = if self.peek("if") {
                    self.nest(|p| p.postfix())?
                } else {
                    self.need("{")?;
                    let y = self.expr()?;
                    self.need("}")?;
                    y
                };
                return Ok(Expr { at, k: Ex::If(Box::new(c), Box::new(x), Box::new(y)) });
            }
            Kind::Id => Expr { at, k: Ex::Name(k.text) },
            _ => return fail(format!("Expected a value but found \"{}\"", k.text), at),
        };
        let mut links = 0;
        loop {
            links += 1;
            if links > MAX_NESTING {
                return fail("This is nested too deeply", self.at());
            }
            if self.peek("(") && !self.cur().nl {
                let at = a.at;
                let args = self.args()?;
                a = Expr { at, k: Ex::Call(Box::new(a), args) }
            } else if self.eat(".").is_some() {
                let n = self.name("a field name")?;
                a = Expr { at: n.at, k: Ex::Dot(Box::new(a), n.text) }
            } else {
                return Ok(a);
            }
        }
    }
    fn stmt(&mut self) -> Res<Stmt> {
        self.nest(|p| p.stmt_inner())
    }
    fn stmt_inner(&mut self) -> Res<Stmt> {
        let at = self.at();
        let mutable = self.peek("var");
        let k = if self.eat("let").is_some() || self.eat("var").is_some() {
            let name = self.name("a name")?.text;
            let ty = if self.eat(":").is_some() { Some(self.ty()?) } else { None };
            self.need("=")?;
            let value = self.expr()?;
            let other = if self.eat("else").is_some() { Some(self.block()?) } else { None };
            St::Let { mutable, name, ty, value, other }
        } else if self.eat("if").is_some() {
            let c = self.expr()?;
            let a = self.block()?;
            let b = if self.eat("else").is_some() {
                Some(if self.peek("if") { vec![self.stmt()?] } else { self.block()? })
            } else {
                None
            };
            St::If(c, a, b)
        } else if self.eat("for").is_some() {
            self.need("await")?;
            let n = self.name("a name")?.text;
            self.need("in")?;
            let v = self.expr()?;
            St::For(n, v, self.block()?)
        } else if self.eat("return").is_some() {
            St::Return(if self.peek("}") || self.cur().nl { None } else { Some(self.expr()?) })
        } else if self.eat("await").is_some() {
            St::Await(self.expr()?)
        } else {
            let a = self.expr()?;
            let t = self.cur();
            if t.kind == Kind::Op && ["=", "+=", "-=", "*=", "/="].contains(&t.text.as_str()) {
                let op = self.next().text.chars().next().filter(|c| *c != '=');
                St::Set(a, op, self.expr()?)
            } else {
                St::Do(a)
            }
        };
        Ok(Stmt { k, at })
    }
}

pub fn parse(src: &str) -> Res<Module> {
    let mut p = Parser { toks: lex(src)?, i: 0, depth: 0, nested: 0 };
    p.need("play")?;
    p.need("module")?;
    p.name("a module name")?;
    let mut m = Module::default();
    while p.cur().kind != Kind::End {
        let first = p.cur().text.clone();
        let (mut tuning, mut on) = (false, None);
        while p.eat("@").is_some() {
            let n = p.name("an attribute")?;
            let v = if p.peek("(") {
                p.next();
                let v = p.next();
                p.need(")")?;
                let empty = v.text.is_empty() || v.kind == Kind::Num && v.num == 0.0;
                (!empty).then_some(v.text)
            } else {
                Some("true".into())
            };
            match n.text.as_str() {
                "tuning" => tuning = v.is_some(),
                "on" => on = v,
                _ => return fail(format!("Unknown attribute @{}", n.text), n.at),
            }
        }
        if p.eat("const").is_some() {
            let n = p.name("a name")?;
            p.need("=")?;
            m.consts.push(Const { name: n.text, value: p.expr()?, at: n.at });
            continue;
        }
        if p.eat("struct").is_some() {
            let n = p.name("a name")?;
            let mut fields = vec![];
            p.need("{")?;
            while !p.peek("}") {
                let mut from = None;
                if p.eat("@").is_some() {
                    let a = p.name("an attribute")?;
                    if a.text != "renamed_from" {
                        return fail(format!("Unknown field attribute @{}", a.text), a.at);
                    }
                    p.need("(")?;
                    from = Some(p.next().text).filter(|s| !s.is_empty());
                    p.need(")")?;
                }
                let f = p.name("a field name")?;
                p.need(":")?;
                let ty = p.ty()?;
                let default = if p.eat("=").is_some() { Some(p.expr()?) } else { None };
                p.eat(",");
                fields.push(Field { name: f.text, ty, default, from, at: f.at });
            }
            p.next();
            if m.structs.iter().any(|s| s.name == n.text) {
                return fail(format!("{} is defined twice", n.text), n.at);
            }
            m.structs.push(Struct { name: n.text, tuning, fields });
            continue;
        }
        let is_async = p.eat("async").is_some();
        if p.eat("fn").is_some() {
            let n = p.name("a function name")?;
            let mut params = vec![];
            p.need("(")?;
            while !p.peek(")") {
                let q = p.name("a parameter name")?;
                p.need(":")?;
                params.push(Param { name: q.text, ty: p.ty()?, at: q.at });
                if p.eat(",").is_none() {
                    break;
                }
            }
            p.need(")")?;
            let ret = if p.eat("->").is_some() { Some(p.ty()?) } else { None };
            if m.fns.iter().any(|f| f.name == n.text) {
                return fail(format!("{} is defined twice", n.text), n.at);
            }
            let body = p.block()?;
            m.fns.push(Func { name: n.text, is_async, on, params, ret, body, at: n.at });
            continue;
        }
        return fail(format!("Expected const, struct or fn but found \"{first}\""), p.at());
    }
    Ok(m)
}
