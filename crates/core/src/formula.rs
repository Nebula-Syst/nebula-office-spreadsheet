//! Lectura de fórmulas: piezas, árbol y reescritura de referencias.
//!
//! Se guardan en la forma común de los archivos (`=SUM(A1,1.5)`); la forma
//! local (`=SUMA(A1;1,5)`) solo existe al teclear y al mostrar.

use crate::{functions::{self, Func}, locale, value::{Array, Value, E}};
use std::rc::Rc;

pub const MAX_ROWS: u32 = 1_048_576;
pub const MAX_COLS: u32 = 16_384;

/// Rango con sus `$`. Las columnas enteras van de la fila 0 a la última.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Area { pub r0: u32, pub c0: u32, pub r1: u32, pub c1: u32, pub abs: [bool; 4], pub kind: Kind }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind { Cell, Range, Cols, Rows }

impl Area {
    pub fn cell(r: u32, c: u32) -> Self { Area { r0: r, c0: c, r1: r, c1: c, abs: [false; 4], kind: Kind::Cell } }
    pub fn range(r0: u32, c0: u32, r1: u32, c1: u32) -> Self { Area { r0, c0, r1, c1, abs: [false; 4], kind: Kind::Range } }
    pub fn text(&self) -> String {
        let d = |on: bool| if on { "$" } else { "" };
        let [ar0, ac0, ar1, ac1] = self.abs;
        match self.kind {
            Kind::Cell => format!("{}{}{}{}", d(ac0), col_name(self.c0), d(ar0), self.r0 + 1),
            Kind::Range => format!("{}{}{}{}:{}{}{}{}", d(ac0), col_name(self.c0), d(ar0), self.r0 + 1, d(ac1), col_name(self.c1), d(ar1), self.r1 + 1),
            Kind::Cols => format!("{}{}:{}{}", d(ac0), col_name(self.c0), d(ac1), col_name(self.c1)),
            Kind::Rows => format!("{}{}:{}{}", d(ar0), self.r0 + 1, d(ar1), self.r1 + 1),
        }
    }
    /// Desplaza lo relativo, como al copiar. Fuera de la hoja no hay referencia.
    pub fn shift(&self, dr: i64, dc: i64) -> Option<Area> {
        let mv = |v: u32, d: i64, abs: bool, max: u32| if abs { Some(v) } else { u32::try_from(v as i64 + d).ok().filter(|n| *n < max) };
        let mut a = *self;
        if self.kind != Kind::Cols { a.r0 = mv(self.r0, dr, self.abs[0], MAX_ROWS)?; a.r1 = mv(self.r1, dr, self.abs[2], MAX_ROWS)?; }
        if self.kind != Kind::Rows { a.c0 = mv(self.c0, dc, self.abs[1], MAX_COLS)?; a.c1 = mv(self.c1, dc, self.abs[3], MAX_COLS)?; }
        a.order();
        Some(a)
    }
    fn order(&mut self) {
        if self.r0 > self.r1 { std::mem::swap(&mut self.r0, &mut self.r1); self.abs.swap(0, 2); }
        if self.c0 > self.c1 { std::mem::swap(&mut self.c0, &mut self.c1); self.abs.swap(1, 3); }
    }
    pub fn parse(s: &str) -> Option<Area> {
        let (a, n) = lex_area(s)?;
        (n == s.len()).then_some(a)
    }
}

pub fn col_name(mut c: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 { break; }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}

/// Un extremo: `$A$1`, `$A` o `$1`. Devuelve fila, columna, sus `$` y la longitud.
type End = (Option<u32>, Option<u32>, bool, bool, usize);
fn lex_end(s: &str) -> Option<End> {
    let b = s.as_bytes();
    let mut i = 0;
    let dollar = |i: &mut usize| { let on = b.get(*i) == Some(&b'$'); *i += on as usize; on };
    let mut ac = dollar(&mut i);
    let from = i;
    let mut col = 0u32;
    while i < b.len() && b[i].is_ascii_alphabetic() && i - from < 4 { col = col * 26 + (b[i].to_ascii_uppercase() - b'A' + 1) as u32; i += 1; }
    let has_col = i > from;
    if i - from > 3 || col > MAX_COLS { return None; }
    let save = i;
    let mut ar = has_col && dollar(&mut i);
    let digits = i;
    while i < b.len() && b[i].is_ascii_digit() && i - digits < 8 { i += 1; }
    let mut row = None;
    if i > digits {
        let n: u32 = s[digits..i].parse().ok()?;
        if n == 0 || n > MAX_ROWS { return None; }
        row = Some(n - 1);
    } else { i = save; ar = false; }
    if !has_col && row.is_none() { return None; }
    if !has_col { ar = ac; ac = false; }
    Some((row, has_col.then(|| col - 1), ar, ac, i))
}
fn lex_area(s: &str) -> Option<(Area, usize)> {
    let (r0, c0, ar0, ac0, n) = lex_end(s)?;
    if s[n..].starts_with(':') {
        if let Some((r1, c1, ar1, ac1, m)) = lex_end(&s[n + 1..]) {
            let kind = match (r0, c0, r1, c1) {
                (Some(_), Some(_), Some(_), Some(_)) => Some(Kind::Range),
                (None, Some(_), None, Some(_)) => Some(Kind::Cols),
                (Some(_), None, Some(_), None) => Some(Kind::Rows),
                _ => None,
            };
            if let Some(kind) = kind.filter(|_| ends(s, n + 1 + m)) {
                let mut a = Area { r0: r0.unwrap_or(0), c0: c0.unwrap_or(0), r1: r1.unwrap_or(MAX_ROWS - 1), c1: c1.unwrap_or(MAX_COLS - 1), abs: [ar0, ac0, ar1, ac1], kind };
                a.order();
                return Some((a, n + 1 + m));
            }
        }
    }
    let (r, c) = (r0?, c0?);
    ends(s, n).then_some((Area { r0: r, c0: c, r1: r, c1: c, abs: [ar0, ac0, ar0, ac0], kind: Kind::Cell }, n))
}
/// Lo que sigue no puede prolongar un nombre: `LOG10(` y `T1.x` no son celdas.
fn ends(s: &str, n: usize) -> bool { !s[n..].starts_with(|c: char| is_ident(c) || c == '(' || c == '!') }
fn is_ident(c: char) -> bool { c.is_alphanumeric() || c == '_' || c == '.' || c == '\\' || c == '?' }

#[derive(Clone, Debug, PartialEq)]
pub enum Tok { Num(f64), Str(String), Bool(bool), Err(E), Ref(Option<String>, Area, bool), Name(Option<String>, String), Op(&'static str), Open, Close, Sep, RowSep, OpenBrace, CloseBrace, Colon }
#[derive(Clone, Debug)]
pub struct Token { pub tok: Tok, pub start: usize, pub end: usize }

pub fn lex(src: &str, local: bool) -> Result<Vec<Token>, String> {
    let es = local && locale::is_es();
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    let mut braces = 0;
    while let Some(ch) = src[i..].chars().next() {
        let rest = &src[i..];
        let start = i;
        if ch.is_whitespace() { i += ch.len_utf8(); continue; }
        let (tok, len) = if ch == '"' {
            let (s, n) = quoted(rest, '"').ok_or("Falta cerrar unas comillas")?;
            (Tok::Str(s), n)
        } else if ch == '#' {
            let found = E::ALL.into_iter().flat_map(|e| [(e, e.text()), (e, if es { e.local() } else { e.text() })])
                .find(|(_, t)| rest.get(..t.len()).is_some_and(|r| r.to_uppercase() == **t));
            let (e, t) = found.ok_or("«#» no va ahí")?;
            // `#REF!A1`: la hoja se eliminó.
            let extra = if e == E::Ref { lex_area(&rest[t.len()..]).map_or(0, |(_, n)| n) } else { 0 };
            (Tok::Err(e), t.len() + extra)
        } else if let Some((area, n)) = lex_area(rest) {
            let spill = rest[n..].starts_with('#') && !rest[n + 1..].starts_with(|c: char| c.is_alphabetic() || c == '¡' || c == '¿');
            (Tok::Ref(None, area, spill), n + spill as usize)
        } else if ch.is_ascii_digit() || (ch == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())) || (es && ch == ',' && rest[1..].starts_with(|c: char| c.is_ascii_digit()) && !matches!(out.last().map(|t| &t.tok), Some(Tok::Num(_) | Tok::Ref(..) | Tok::Close | Tok::Str(_) | Tok::Bool(_) | Tok::Name(..)))) {
            let (n, len) = lex_num(rest, es);
            if rest[len..].starts_with(|c: char| c.is_alphabetic() || c == '_') { return Err(format!("No se entiende «{}»", rest.chars().take(12).collect::<String>())); }
            (Tok::Num(n), len)
        } else if ch == '\'' || ch.is_alphabetic() || ch == '_' || (ch == '\\' && braces == 0) {
            let (word, n) = if ch == '\'' { quoted(rest, '\'').ok_or("Falta cerrar una comilla simple")? } else {
                let n = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
                (rest[..n].to_string(), n)
            };
            if let Some(after) = rest[n..].strip_prefix('!') {
                if let Some((area, m)) = lex_area(after) {
                    let spill = after[m..].starts_with('#');
                    (Tok::Ref(Some(word), area, spill), n + 1 + m + spill as usize)
                } else if after.to_uppercase().starts_with("#REF!") {
                    (Tok::Err(E::Ref), n + 6)
                } else {
                    let m = after.find(|c: char| !is_ident(c)).unwrap_or(after.len());
                    if m == 0 { return Err("Falta una celda después de «!»".into()); }
                    (Tok::Name(Some(word), after[..m].to_uppercase()), n + 1 + m)
                }
            } else if ch == '\'' { return Err("Falta «!» después del nombre de la hoja".into()); }
            else {
                let up = word.to_uppercase();
                let call = rest[n..].trim_start().starts_with('(');
                match up.as_str() {
                    "TRUE" if !call => (Tok::Bool(true), n),
                    "FALSE" if !call => (Tok::Bool(false), n),
                    "VERDADERO" if es && !call => (Tok::Bool(true), n),
                    "FALSO" if es && !call => (Tok::Bool(false), n),
                    _ => {
                        let up = up.strip_prefix("_XLFN.").map(|s| s.strip_prefix("_XLWS.").unwrap_or(s)).unwrap_or(&up);
                        let up = up.strip_prefix("_XLPM.").unwrap_or(up);
                        let name = if call && es { locale::function_en(up).unwrap_or(up) } else { up };
                        (Tok::Name(None, name.to_string()), n)
                    }
                }
            }
        } else {
            let two = ["<>", "<=", ">="].into_iter().find(|o| rest.starts_with(o));
            if let Some(op) = two { (Tok::Op(op), 2) } else {
                let one = ["+", "-", "*", "/", "^", "&", "=", "<", ">", "%", "@"].into_iter().find(|o| rest.starts_with(o));
                if let Some(op) = one { (Tok::Op(op), 1) } else {
                    let tok = match ch {
                        '(' => Tok::Open, ')' => Tok::Close, ':' => Tok::Colon,
                        '{' => { braces += 1; Tok::OpenBrace }
                        '}' => { braces -= 1; Tok::CloseBrace }
                        ';' if braces > 0 => Tok::RowSep,
                        ',' | ';' => Tok::Sep,
                        '\\' if braces > 0 => Tok::Sep,
                        c => return Err(format!("«{c}» no va ahí")),
                    };
                    (tok, ch.len_utf8())
                }
            }
        };
        i += len;
        out.push(Token { tok, start, end: i });
    }
    Ok(out)
}
fn quoted(s: &str, q: char) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut it = s.char_indices().skip(1).peekable();
    while let Some((i, c)) = it.next() {
        if c != q { out.push(c); continue; }
        if it.peek().is_some_and(|(_, c)| *c == q) { out.push(q); it.next(); } else { return Some((out, i + 1)); }
    }
    None
}
fn lex_num(s: &str, es: bool) -> (f64, usize) {
    let b = s.as_bytes();
    let run = |mut i: usize| { while i < b.len() && b[i].is_ascii_digit() { i += 1; } i };
    let mut i = run(0);
    let int = &s[..i];
    let mut frac = "";
    if i < b.len() && (b[i] == b'.' || (es && b[i] == b',' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) {
        let j = run(i + 1);
        frac = &s[i + 1..j];
        i = j;
    }
    let mut exp = String::new();
    if i < b.len() && (b[i] | 32) == b'e' {
        let j = i + 1 + matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
        let k = run(j);
        if k > j { exp = format!("e{}", &s[i + 1..k]); i = k; }
    }
    (format!("{int}.{frac}0{exp}").parse().unwrap_or(f64::NAN), i)
}

pub fn quote_sheet(name: &str) -> String {
    let simple = name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && lex_end(name).is_none_or(|e| e.4 != name.len()) && !["TRUE", "FALSE", "VERDADERO", "FALSO"].contains(&name.to_uppercase().as_str());
    if simple { name.into() } else { format!("'{}'", name.replace('\'', "''")) }
}
fn ref_text(sheet: &Option<String>, area: &Area, spill: bool) -> String {
    format!("{}{}{}", sheet.as_ref().map(|s| quote_sheet(s) + "!").unwrap_or_default(), area.text(), if spill { "#" } else { "" })
}

/// Cambia las referencias y deja el resto como estaba. `None` escribe `#REF!`.
pub fn map_refs(src: &str, mut f: impl FnMut(&Option<String>, &Area) -> Option<(Option<String>, Area)>) -> String {
    let Ok(tokens) = lex(src, false) else { return src.into() };
    rebuild(src, &tokens, |t| match &t.tok {
        Tok::Ref(sheet, area, spill) => match f(sheet, area) {
            Some((s, a)) if s == *sheet && a == *area => None,
            Some((s, a)) => Some(ref_text(&s, &a, *spill)),
            None => Some("#REF!".into()),
        },
        _ => None,
    })
}
fn rebuild(src: &str, tokens: &[Token], mut f: impl FnMut(&Token) -> Option<String>) -> String {
    let mut out = String::with_capacity(src.len() + 8);
    let mut at = 0;
    for t in tokens {
        out.push_str(&src[at..t.start]);
        match f(t) { Some(s) => out.push_str(&s), None => out.push_str(&src[t.start..t.end]) }
        at = t.end;
    }
    out + &src[at..]
}
pub fn shift(src: &str, dr: i64, dc: i64) -> String { map_refs(src, |s, a| a.shift(dr, dc).map(|a| (s.clone(), a))) }

/// De lo tecleado a la forma común, cerrando los paréntesis que falten.
pub fn from_local(src: &str) -> Result<String, String> {
    let tokens = lex(src, true)?;
    let mut depth = 0i32;
    let mut out = rebuild(src, &tokens, |t| {
        match t.tok { Tok::Open => depth += 1, Tok::Close => depth -= 1, _ => {} }
        Some(match &t.tok {
            Tok::Num(n) => {
                let raw = &src[t.start..t.end];
                if raw.contains(',') { raw.replace(',', ".") } else if n.is_finite() { raw.into() } else { "#NUM!".into() }
            }
            Tok::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
            Tok::Err(e) => e.text().into(),
            Tok::Ref(s, a, spill) => ref_text(s, a, *spill),
            Tok::Name(None, n) => if functions::find(n).is_some() { n.clone() } else {
                let raw = &src[t.start..t.end];
                if locale::function_en(&raw.to_uppercase()) == Some(n) { n.clone() } else { raw.into() }
            },
            Tok::Sep => ",".into(),
            Tok::RowSep => ";".into(),
            _ => return None,
        })
    });
    if depth > 0 { out.truncate(out.trim_end().len()); out.push_str(&")".repeat(depth as usize)); }
    Ok(out)
}
pub fn to_local(src: &str) -> String {
    if !locale::is_es() { return src.into(); }
    let Ok(tokens) = lex(src, false) else { return src.into() };
    let mut braces = 0;
    rebuild(src, &tokens, |t| {
        match t.tok { Tok::OpenBrace => braces += 1, Tok::CloseBrace => braces -= 1, _ => {} }
        Some(match &t.tok {
            Tok::Num(_) => src[t.start..t.end].replace('.', ","),
            Tok::Bool(b) => locale::bool_text(*b).into(),
            Tok::Err(e) => e.local().into(),
            Tok::Name(None, n) if src[t.end..].trim_start().starts_with('(') => locale::function_es(n).into(),
            Tok::Sep => if braces > 0 { "\\" } else { ";" }.into(),
            _ => return None,
        })
    })
}

#[derive(Debug, Clone)]
pub enum Node {
    Const(Value),
    Array(Rc<Array>),
    Missing,
    Ref(Option<Rc<str>>, Area),
    Spill(Option<Rc<str>>, Area),
    Name(Rc<str>),
    Call(Rc<str>, Option<&'static Func>, Vec<Node>),
    Apply(Box<Node>, Vec<Node>),
    Neg(Box<Node>),
    Percent(Box<Node>),
    At(Box<Node>),
    Bin(Op, Box<Node>, Box<Node>),
    Span(Box<Node>, Box<Node>),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op { Add, Sub, Mul, Div, Pow, Cat, Eq, Ne, Lt, Le, Gt, Ge }

struct Parser { tokens: Vec<Token>, at: usize, depth: u32 }

pub fn parse(src: &str) -> Result<Node, String> {
    let mut p = Parser { tokens: lex(src, false)?, at: 0, depth: 0 };
    if p.tokens.is_empty() { return Err("La fórmula está vacía".into()); }
    let node = p.compare()?;
    if p.at < p.tokens.len() { return Err(if p.tokens[p.at].tok == Tok::Close { "Sobra un paréntesis".into() } else { "Falta un operador entre dos valores".into() }); }
    Ok(node)
}

impl Parser {
    fn peek(&self) -> Option<&Tok> { self.tokens.get(self.at).map(|t| &t.tok) }
    fn next(&mut self) -> Option<Tok> { self.at += 1; self.tokens.get(self.at - 1).map(|t| t.tok.clone()) }
    fn eat(&mut self, t: &Tok) -> bool { let ok = self.peek() == Some(t); self.at += ok as usize; ok }
    fn op(&mut self, ops: &[(&'static str, Op)]) -> Option<Op> {
        let Some(Tok::Op(o)) = self.peek() else { return None };
        let found = ops.iter().find(|(t, _)| t == o)?.1;
        self.at += 1;
        Some(found)
    }
    fn binary(&mut self, ops: &[(&'static str, Op)], lower: fn(&mut Self) -> Result<Node, String>) -> Result<Node, String> {
        let mut a = lower(self)?;
        while let Some(op) = self.op(ops) { let b = lower(self)?; a = Node::Bin(op, a.into(), b.into()); }
        Ok(a)
    }
    fn compare(&mut self) -> Result<Node, String> {
        self.depth += 1;
        if self.depth > 100 { return Err("La fórmula tiene demasiados niveles".into()); }
        let n = self.binary(&[("=", Op::Eq), ("<>", Op::Ne), ("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)], Self::concat);
        self.depth -= 1;
        n
    }
    fn concat(&mut self) -> Result<Node, String> { self.binary(&[("&", Op::Cat)], Self::sum) }
    fn sum(&mut self) -> Result<Node, String> { self.binary(&[("+", Op::Add), ("-", Op::Sub)], Self::product) }
    fn product(&mut self) -> Result<Node, String> { self.binary(&[("*", Op::Mul), ("/", Op::Div)], Self::power) }
    fn power(&mut self) -> Result<Node, String> { self.binary(&[("^", Op::Pow)], Self::unary) }
    fn unary(&mut self) -> Result<Node, String> {
        let mut signs = Vec::new();
        while let Some(Tok::Op(o @ ("-" | "+" | "@"))) = self.peek() {
            signs.push(*o);
            self.at += 1;
            if signs.len() > 200 { return Err("La fórmula tiene demasiados niveles".into()); }
        }
        let mut n = self.postfix()?;
        for s in signs.into_iter().rev() { n = match s { "-" => Node::Neg(n.into()), "@" => Node::At(n.into()), _ => n }; }
        Ok(n)
    }
    fn postfix(&mut self) -> Result<Node, String> {
        let mut n = self.atom()?;
        loop {
            if self.eat(&Tok::Op("%")) { n = Node::Percent(n.into()); }
            else if self.eat(&Tok::Colon) { let b = self.atom()?; n = Node::Span(n.into(), b.into()); }
            else if matches!(n, Node::Call(..) | Node::Apply(..)) && self.eat(&Tok::Open) { let args = self.args()?; n = Node::Apply(n.into(), args); }
            else { return Ok(n); }
        }
    }
    fn args(&mut self) -> Result<Vec<Node>, String> {
        let mut out = Vec::new();
        if self.eat(&Tok::Close) { return Ok(out); }
        loop {
            if matches!(self.peek(), Some(Tok::Sep | Tok::Close)) { out.push(Node::Missing); } else { out.push(self.compare()?); }
            match self.next() {
                Some(Tok::Sep) => continue,
                Some(Tok::Close) => return Ok(out),
                None => return Err("Falta cerrar un paréntesis".into()),
                _ => return Err("Falta un separador entre argumentos".into()),
            }
        }
    }
    fn atom(&mut self) -> Result<Node, String> {
        Ok(match self.next().ok_or("La fórmula está incompleta")? {
            Tok::Num(n) if !n.is_finite() => return Err("Hay un número demasiado grande".into()),
            Tok::Num(n) => Node::Const(Value::Num(n)),
            Tok::Str(s) => Node::Const(s.into()),
            Tok::Bool(b) => Node::Const(Value::Bool(b)),
            Tok::Err(e) => Node::Const(Value::Err(e)),
            Tok::Ref(s, a, false) => Node::Ref(s.map(Into::into), a),
            Tok::Ref(s, a, true) => Node::Spill(s.map(Into::into), a),
            Tok::Name(scope, name) => {
                if self.eat(&Tok::Open) {
                    let args = self.args()?;
                    let func = functions::find(&name);
                    if let Some(f) = func {
                        let n = args.len();
                        if n < f.min as usize || n > f.max as usize { return Err(format!("{} {} argumentos", locale::function_es_if(&name), if n < f.min as usize { "necesita más" } else { "lleva menos" })); }
                    }
                    Node::Call(name.into(), func, args)
                } else { let _ = scope; Node::Name(name.into()) }
            }
            Tok::Open => { let n = self.compare()?; if !self.eat(&Tok::Close) { return Err("Falta cerrar un paréntesis".into()); } n }
            Tok::OpenBrace => {
                let mut rows = vec![Vec::new()];
                loop {
                    let neg = self.eat(&Tok::Op("-"));
                    let v = match self.next() {
                        Some(Tok::Num(n)) => Value::Num(if neg { -n } else { n }),
                        Some(Tok::Str(s)) => s.into(),
                        Some(Tok::Bool(b)) => Value::Bool(b),
                        Some(Tok::Err(e)) => Value::Err(e),
                        _ => return Err("Entre llaves solo caben valores".into()),
                    };
                    rows.last_mut().unwrap().push(v);
                    match self.next() { Some(Tok::Sep) => {} Some(Tok::RowSep) => rows.push(Vec::new()), Some(Tok::CloseBrace) => break, _ => return Err("Falta cerrar una llave".into()) }
                }
                if rows.iter().any(|r| r.len() != rows[0].len()) { return Err("Las filas entre llaves deben ser iguales".into()); }
                Node::Array(Rc::new(Array::from_rows(rows, Value::Empty)))
            }
            _ => return Err("La fórmula está incompleta".into()),
        })
    }
}

/// Referencias que hay que calcular antes. Sin las que solo miran la posición (`ROW(A1)`).
pub struct Deps { pub areas: Vec<(Option<Rc<str>>, Area)>, pub names: Vec<Rc<str>>, pub volatile: bool, pub unknown: bool }
pub fn deps(node: &Node) -> Deps {
    let mut d = Deps { areas: Vec::new(), names: Vec::new(), volatile: false, unknown: false };
    walk(node, &mut d);
    d
}
fn walk(node: &Node, d: &mut Deps) {
    match node {
        Node::Ref(s, a) | Node::Spill(s, a) => d.areas.push((s.clone(), *a)),
        Node::Name(n) => d.names.push(n.clone()),
        Node::Call(name, func, args) => {
            if func.is_none() { d.names.push(name.clone()); d.unknown = true; }
            d.volatile |= matches!(&**name, "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "OFFSET" | "INDIRECT");
            let place = matches!(&**name, "ROW" | "COLUMN" | "ROWS" | "COLUMNS" | "SHEET" | "OFFSET" | "ISREF");
            for (i, a) in args.iter().enumerate() { if !(place && i == 0 && matches!(a, Node::Ref(..))) { walk(a, d); } }
        }
        Node::Apply(f, args) => { walk(f, d); args.iter().for_each(|a| walk(a, d)); }
        Node::Neg(a) | Node::Percent(a) | Node::At(a) => walk(a, d),
        Node::Bin(_, a, b) => { walk(a, d); walk(b, d); }
        Node::Span(a, b) => {
            // El rango entre dos celdas calculadas no se conoce hasta evaluarlo.
            d.volatile = true;
            walk(a, d); walk(b, d);
        }
        Node::Const(_) | Node::Array(_) | Node::Missing => {}
    }
}
