//! Valores de celda y sus conversiones.

use crate::{input, locale};
use std::{cmp::Ordering, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum E { Null, Div0, Value, Ref, Name, Num, Na, Spill, Calc, Cycle }

impl E {
    pub const ALL: [E; 10] = [E::Null, E::Div0, E::Value, E::Ref, E::Name, E::Num, E::Na, E::Spill, E::Calc, E::Cycle];
    pub fn text(self) -> &'static str {
        match self {
            E::Null => "#NULL!", E::Div0 => "#DIV/0!", E::Value => "#VALUE!", E::Ref => "#REF!", E::Name => "#NAME?",
            E::Num => "#NUM!", E::Na => "#N/A", E::Spill => "#SPILL!", E::Calc => "#CALC!", E::Cycle => "#CYCLE!",
        }
    }
    /// Los errores como los escribe Excel en español.
    pub fn local(self) -> &'static str {
        if !locale::is_es() { return self.text(); }
        match self {
            E::Null => "#¡NULO!", E::Div0 => "#¡DIV/0!", E::Value => "#¡VALOR!", E::Ref => "#¡REF!", E::Name => "#¿NOMBRE?",
            E::Num => "#¡NUM!", E::Na => "#N/D", E::Spill => "#¡DESBORDAMIENTO!", E::Calc => "#¡CALC!", E::Cycle => "#¡CICLO!",
        }
    }
    pub fn parse(s: &str) -> Option<E> {
        let up = s.to_uppercase();
        E::ALL.into_iter().find(|e| e.text() == up || (locale::is_es() && e.local() == up))
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Value { #[default] Empty, Num(f64), Str(Rc<str>), Bool(bool), Err(E) }

pub type Res<T> = Result<T, E>;

impl From<f64> for Value { fn from(n: f64) -> Self { num(n) } }
impl From<bool> for Value { fn from(b: bool) -> Self { Value::Bool(b) } }
impl From<&str> for Value { fn from(s: &str) -> Self { Value::Str(s.into()) } }
impl From<String> for Value { fn from(s: String) -> Self { Value::Str(s.into()) } }
impl From<E> for Value { fn from(e: E) -> Self { Value::Err(e) } }

/// Un número siempre finito: lo demás es `#NUM!`.
pub fn num(n: f64) -> Value {
    if n.is_finite() { Value::Num(if n == 0.0 { 0.0 } else { n }) } else { Value::Err(E::Num) }
}

impl Value {
    pub fn is_empty(&self) -> bool { matches!(self, Value::Empty) }
    pub fn to_num(&self) -> Res<f64> {
        match self {
            Value::Empty => Ok(0.0),
            Value::Num(n) => Ok(*n),
            Value::Bool(b) => Ok(*b as u8 as f64),
            Value::Err(e) => Err(*e),
            Value::Str(s) => input::number_in_text(s).ok_or(E::Value),
        }
    }
    pub fn to_int(&self) -> Res<i64> { self.to_num().map(|n| n.floor() as i64) }
    pub fn to_bool(&self) -> Res<bool> {
        match self {
            Value::Empty => Ok(false),
            Value::Num(n) => Ok(*n != 0.0),
            Value::Bool(b) => Ok(*b),
            Value::Err(e) => Err(*e),
            Value::Str(s) => input::bool_in_text(s).ok_or(E::Value),
        }
    }
    pub fn to_text(&self) -> Res<Rc<str>> {
        Ok(match self {
            Value::Empty => "".into(),
            Value::Num(n) => general(*n).into(),
            Value::Bool(b) => locale::bool_text(*b).into(),
            Value::Err(e) => return Err(*e),
            Value::Str(s) => s.clone(),
        })
    }
    fn rank(&self) -> u8 { match self { Value::Empty | Value::Num(_) => 0, Value::Str(_) => 1, Value::Bool(_) => 2, Value::Err(_) => 3 } }
}

/// Orden de Excel: números, textos, lógicos. Las celdas vacías toman el tipo de la otra.
pub fn compare(a: &Value, b: &Value) -> Ordering {
    use Value::*;
    match (a, b) {
        (Empty, Empty) => Ordering::Equal,
        (Empty, Str(s)) => if s.is_empty() { Ordering::Equal } else { Ordering::Less },
        (Str(s), Empty) => if s.is_empty() { Ordering::Equal } else { Ordering::Greater },
        (Empty, Bool(b)) => false.cmp(b),
        (Bool(a), Empty) => a.cmp(&false),
        (Num(a), Num(b)) => cmp_num(*a, *b),
        (Empty, Num(b)) => cmp_num(0.0, *b),
        (Num(a), Empty) => cmp_num(*a, 0.0),
        (Str(a), Str(b)) => cmp_text(a, b),
        (Bool(a), Bool(b)) => a.cmp(b),
        _ => a.rank().cmp(&b.rank()),
    }
}
/// Compara con 15 cifras, como Excel: `0,1+0,2=0,3` es verdadero.
pub fn cmp_num(a: f64, b: f64) -> Ordering {
    if a == b || (a - b).abs() <= a.abs().max(b.abs()) * 1e-15 { Ordering::Equal } else { a.total_cmp(&b) }
}
pub fn fold(s: &str) -> String { s.to_lowercase() }
/// Orden alfabético: primero sin tildes y, si empatan, con ellas.
pub fn cmp_text(a: &str, b: &str) -> Ordering {
    let (a, b) = (fold(a), fold(b));
    a.chars().map(plain).cmp(b.chars().map(plain)).then_with(|| a.cmp(&b))
}
fn plain(c: char) -> (char, bool) {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => ('a', false), 'é' | 'è' | 'ë' | 'ê' => ('e', false), 'í' | 'ì' | 'ï' | 'î' => ('i', false),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => ('o', false), 'ú' | 'ù' | 'ü' | 'û' => ('u', false), 'ç' => ('c', false),
        'ñ' => ('n', true),
        c => (c, false),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Array { pub rows: usize, pub cols: usize, pub data: Vec<Value> }

impl Array {
    pub fn new(rows: usize, cols: usize, data: Vec<Value>) -> Self { debug_assert_eq!(rows * cols, data.len()); Array { rows, cols, data } }
    pub fn one(v: Value) -> Self { Array { rows: 1, cols: 1, data: vec![v] } }
    pub fn column(data: Vec<Value>) -> Self { Array { rows: data.len(), cols: 1, data } }
    pub fn from_rows(rows: Vec<Vec<Value>>, fill: Value) -> Self {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        let n = rows.len();
        let mut data = Vec::with_capacity(n * cols);
        for mut row in rows { row.resize(cols, fill.clone()); data.extend(row); }
        Array { rows: n, cols, data }
    }
    pub fn at(&self, r: usize, c: usize) -> &Value { &self.data[r * self.cols + c] }
    /// Con las filas o columnas únicas repetidas, como al operar entre rangos.
    pub fn cast(&self, r: usize, c: usize) -> Value {
        let r = if self.rows == 1 { 0 } else { r };
        let c = if self.cols == 1 { 0 } else { c };
        if r < self.rows && c < self.cols { self.at(r, c).clone() } else { Value::Err(E::Na) }
    }
    pub fn row(&self, r: usize) -> Vec<Value> { self.data[r * self.cols..(r + 1) * self.cols].to_vec() }
    pub fn col(&self, c: usize) -> Vec<Value> { (0..self.rows).map(|r| self.at(r, c).clone()).collect() }
    pub fn transpose(&self) -> Array {
        Array { rows: self.cols, cols: self.rows, data: (0..self.cols).flat_map(|c| (0..self.rows).map(move |r| (r, c))).map(|(r, c)| self.at(r, c).clone()).collect() }
    }
}

/// Número en formato General sin límite de ancho: hasta 15 cifras.
pub fn general(n: f64) -> String { localize(&general_en(n)) }
pub fn localize(s: &str) -> String { if locale::is_es() { s.replace('.', ",") } else { s.into() } }
pub fn general_en(n: f64) -> String {
    if n == 0.0 { return "0".into(); }
    let sci = format!("{:.14e}", n);
    let (mant, exp) = sci.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let mant = if mant.contains('.') { mant.trim_end_matches('0').trim_end_matches('.') } else { mant };
    if !(-10..=20).contains(&exp) {
        return format!("{mant}E{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(char::is_ascii_digit).collect();
    let body = if exp < 0 {
        format!("0.{}{}", "0".repeat((-exp - 1) as usize), digits)
    } else {
        let point = exp as usize + 1;
        if digits.len() <= point { format!("{digits}{}", "0".repeat(point - digits.len())) } else { format!("{}.{}", &digits[..point], &digits[point..]) }
    };
    if neg { format!("-{body}") } else { body }
}
/// Redondeo decimal «como en papel»: 1,005 con dos decimales es 1,01.
pub fn round_to(n: f64, places: i32) -> f64 {
    if n == 0.0 || !n.is_finite() || places > 300 { return n; }
    if places < -300 { return 0.0; }
    let shift = |x: f64, p: i32| -> f64 {
        let s = format!("{:e}", x);
        let (m, e) = s.split_once('e').unwrap();
        format!("{m}e{}", e.parse::<i32>().unwrap() + p).parse().unwrap_or(x)
    };
    let near: f64 = format!("{:.14e}", n.abs()).parse().unwrap();
    let up = shift(near, places);
    if up >= 1e15 { return n; }
    shift((up + 0.5).floor(), -places) * n.signum()
}
