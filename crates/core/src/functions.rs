//! Catálogo de funciones y las de cálculo, lógica, búsqueda y matrices.

use crate::{
    book::Book,
    eval::{first_err, power, Ctx, Lambda, Range, V, MAX_ARRAY},
    fn_date, fn_fin, fn_more, fn_stat, fn_text,
    formula::{Area, Node, MAX_COLS, MAX_ROWS},
    locale,
    value::{cmp_num, compare, fold, num, round_to, Array, Res, Value, E},
};
use std::{cell::OnceCell, cmp::Ordering, collections::HashMap, rc::Rc};

pub enum Run {
    /// Valores sueltos; se aplica a cada celda si recibe un rango.
    Each(fn(&[Value]) -> Res<Value>),
    /// Igual, pero recibe también los errores.
    Raw(fn(&[Value]) -> Res<Value>),
    All(fn(&Ctx, &[V]) -> Res<V>),
    Lazy(fn(&Ctx, &[Node]) -> Res<V>),
}
pub struct Func { pub name: &'static str, pub min: u8, pub max: u8, pub run: Run }
impl std::fmt::Debug for Func { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(self.name) } }

pub const fn f(name: &'static str, min: u8, max: u8, run: Run) -> Func { Func { name, min, max, run } }
use Run::*;

pub fn find(name: &str) -> Option<&'static Func> {
    thread_local! { static INDEX: OnceCell<HashMap<&'static str, &'static Func>> = const { OnceCell::new() }; }
    INDEX.with(|c| c.get_or_init(|| all().map(|f| (f.name, f)).collect()).get(name).copied())
}
pub fn all() -> impl Iterator<Item = &'static Func> { [BASE, fn_text::LIST, fn_date::LIST, fn_fin::LIST, fn_stat::LIST, fn_more::LIST].into_iter().flatten() }

pub fn opt(a: &[Value], i: usize) -> Option<&Value> { a.get(i).filter(|v| !v.is_empty()) }
pub fn opt_num(a: &[Value], i: usize, d: f64) -> Res<f64> { opt(a, i).map_or(Ok(d), Value::to_num) }
pub fn given(a: &[V], i: usize) -> Option<&V> { a.get(i).filter(|v| !matches!(v, V::Missing)) }
impl Ctx<'_> {
    pub fn num(&self, a: &[V], i: usize, d: f64) -> Res<f64> { given(a, i).map_or(Ok(d), |v| self.scalar(v).to_num()) }
    pub fn bool(&self, a: &[V], i: usize, d: bool) -> Res<bool> { given(a, i).map_or(Ok(d), |v| self.scalar(v).to_bool()) }
    /// Recorre los valores. El segundo dato dice si venían escritos en la fórmula.
    pub fn each(&self, args: &[V], mut f: impl FnMut(&Value, bool) -> Res<()>) -> Res<()> {
        for a in args {
            match a {
                V::S(v) => f(v, true)?,
                V::Missing => f(&Value::Num(0.0), true)?,
                V::L(_) => return Err(E::Calc),
                V::A(a) => for v in &a.data { f(v, false)?; },
                V::R(r) => {
                    let r = self.clip(*r);
                    for i in r.r0..=r.r1 { for j in r.c0..=r.c1 { f(&self.calc.get(r.sheet, i, j), false)?; } }
                }
            }
        }
        Ok(())
    }
    /// Números de los argumentos: en rangos solo cuentan los números; escritos, todo se convierte.
    pub fn nums(&self, args: &[V]) -> Res<Vec<f64>> {
        let mut out = Vec::new();
        self.each(args, |v, direct| {
            match v {
                Value::Num(n) => out.push(*n),
                Value::Err(e) => return Err(*e),
                v if direct => out.push(v.to_num()?),
                _ => {}
            }
            Ok(())
        })?;
        Ok(out)
    }
    /// Variante «A»: el texto vale 0 y los lógicos, 0 o 1.
    pub fn nums_a(&self, args: &[V]) -> Res<Vec<f64>> {
        let mut out = Vec::new();
        self.each(args, |v, direct| {
            match v {
                Value::Empty => {}
                Value::Str(_) if !direct => out.push(0.0),
                v => out.push(v.to_num()?),
            }
            Ok(())
        })?;
        Ok(out)
    }
    /// Pares numéricos de dos rangos iguales.
    pub fn pairs(&self, a: &V, b: &V) -> Res<Vec<(f64, f64)>> {
        let (a, b) = (self.array(a)?, self.array(b)?);
        if a.data.len() != b.data.len() { return Err(E::Na); }
        let mut out = Vec::new();
        for (x, y) in a.data.iter().zip(&b.data) {
            match (x, y) { (Value::Err(e), _) | (_, Value::Err(e)) => return Err(*e), (Value::Num(x), Value::Num(y)) => out.push((*x, *y)), _ => {} }
        }
        Ok(out)
    }
}

macro_rules! math { ($name:literal, $f:expr) => { f($name, 1, 1, Each(|a| { let g: fn(f64) -> f64 = $f; Ok(num(g(a[0].to_num()?))) })) } }
macro_rules! fold_nums { ($name:literal, $f:expr) => { f($name, 1, 255, All(|c, a| { let g: fn(Vec<f64>) -> Res<f64> = $f; Ok(g(c.nums(a)?)?.into()) })) } }
macro_rules! is { ($name:literal, $f:expr) => { f($name, 1, 1, Raw(|a| { let g: fn(&Value) -> bool = $f; Ok(Value::Bool(g(&a[0]))) })) } }

pub fn sum(v: &[f64]) -> f64 {
    // Suma compensada: 0,1 diez veces da 1.
    let (mut s, mut c) = (0.0, 0.0);
    for &x in v { let t = s + x; c += if f64::abs(s) >= f64::abs(x) { (s - t) + x } else { (x - t) + s }; s = t; }
    s + c
}
pub fn mean(v: &[f64]) -> Res<f64> { if v.is_empty() { Err(E::Div0) } else { Ok(sum(v) / v.len() as f64) } }
fn ceil_to(n: f64, s: f64, up: bool) -> f64 { if s == 0.0 { return 0.0; } let q = n / s; let r = q.round(); let q = if (q - r).abs() < 1e-10 * q.abs().max(1.0) { r } else if up { q.ceil() } else { q.floor() }; round_to(q * s, 14 - s.abs().log10().ceil().max(0.0) as i32) }
fn gcd(a: f64, b: f64) -> f64 { if b == 0.0 { a } else { gcd(b, a % b) } }
pub fn combin(n: f64, k: f64) -> Res<f64> {
    let (n, k) = (n.trunc(), k.trunc());
    if n < 0.0 || k < 0.0 || k > n { return Err(E::Num); }
    let k = k.min(n - k);
    let mut r = 1.0;
    let mut i = 1.0;
    while i <= k { r = r * (n - k + i) / i; if !f64::is_finite(r) { return Err(E::Num); } i += 1.0; }
    Ok(r.round())
}
fn fact(n: f64) -> Res<f64> { let n = n.trunc(); if !(0.0..=170.0).contains(&n) { return Err(E::Num); } Ok((1..=n as u32).fold(1.0, |a, b| a * b as f64)) }
fn rounding(a: &[Value], mode: Option<fn(f64) -> f64>) -> Res<Value> {
    let (n, p) = (a[0].to_num()?, opt_num(a, 1, 0.0)?.trunc() as i32);
    let Some(mode) = mode else { return Ok(num(round_to(n, p))) };
    let near = round_to(n, p);
    // Si ya está redondeado, el ruido binario no debe moverlo.
    if (near - n).abs() <= n.abs() * 1e-15 { return Ok(num(near)); }
    let k = 10f64.powi(p.abs());
    let x = if p >= 0 { n.abs() * k } else { n.abs() / k };
    let y = mode(x);
    Ok(num(round_to(if p >= 0 { y / k } else { y * k }, p) * n.signum()))
}
fn bits(a: &[Value], g: fn(u64, u64) -> u64) -> Res<Value> {
    let p = |v: &Value| v.to_num().and_then(|n| if n < 0.0 || n.fract() != 0.0 || n >= 281474976710656.0 { Err(E::Num) } else { Ok(n as u64) });
    Ok(num(g(p(&a[0])?, p(&a[1])?) as f64))
}
fn bit_shift(a: &[Value], dir: f64) -> Res<Value> {
    let (n, s) = (a[0].to_num()?, a[1].to_num()?.trunc() * dir);
    if n < 0.0 || n.fract() != 0.0 || s.abs() > 53.0 { return Err(E::Num); }
    let r = (n * 2f64.powi(s as i32)).floor();
    if r >= 281474976710656.0 { Err(E::Num) } else { Ok(num(r)) }
}
/// Cambio de base con 10 dígitos en complemento a dos, como Excel.
fn rebase(a: &[Value], from: u32, to: u32) -> Res<Value> {
    let n = if from == 10 { a[0].to_num()?.trunc() } else {
        let t = match &a[0] { Value::Num(n) => format!("{n}"), v => v.to_text()?.to_string() };
        if t.len() > 10 { return Err(E::Num); }
        let raw = if t.is_empty() { 0 } else { i64::from_str_radix(&t, from).map_err(|_| E::Num)? };
        let full = (from as i64).pow(10);
        (if raw >= full / 2 { raw - full } else { raw }) as f64
    };
    if to == 10 { return Ok(num(n)); }
    let full = (to as i64).pow(10);
    if n < -(full as f64) / 2.0 || n >= full as f64 / 2.0 { return Err(E::Num); }
    let n = n as i64;
    let s = radix(if n < 0 { n + full } else { n } as u64, to as u64);
    match opt(a, 1) {
        Some(p) if n >= 0 => { let p = p.to_num()?.trunc(); if p < s.len() as f64 || p > 10.0 { return Err(E::Num); } Ok(format!("{s:0>w$}", w = p as usize).into()) }
        _ => Ok(s.into()),
    }
}
fn radix(mut n: u64, b: u64) -> String {
    let mut s = Vec::new();
    loop { s.push(char::from_digit((n % b) as u32, b as u32).unwrap().to_ascii_uppercase()); n /= b; if n == 0 { break; } }
    s.iter().rev().collect()
}
fn roman(n: f64) -> Res<String> {
    let mut n = n.trunc() as i64;
    if !(0..4000).contains(&n) { return Err(E::Value); }
    let mut s = String::new();
    for (v, t) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] { while n >= v { s += t; n -= v; } }
    Ok(s)
}
fn arabic(t: &str) -> Res<f64> {
    let t = t.trim().to_uppercase();
    let (neg, t) = t.strip_prefix('-').map_or((false, t.as_str()), |r| (true, r));
    let v: Vec<i64> = t.chars().map(|c| Ok(match c { 'M' => 1000, 'D' => 500, 'C' => 100, 'L' => 50, 'X' => 10, 'V' => 5, 'I' => 1, _ => return Err(E::Value) })).collect::<Res<_>>()?;
    let s: i64 = v.iter().enumerate().map(|(i, x)| if v.get(i + 1).is_some_and(|n| n > x) { -x } else { *x }).sum();
    Ok(if neg { -s } else { s } as f64)
}

// ── Criterios de SUMIF y compañía ────────────────────────────
pub fn wildcard(p: &[char], t: &[char]) -> bool {
    let (mut pi, mut ti, mut star) = (0, 0, None);
    while ti < t.len() {
        let lit = p.get(pi) == Some(&'~') && matches!(p.get(pi + 1), Some('*' | '?' | '~'));
        if !lit && p.get(pi) == Some(&'*') { star = Some((pi, ti)); pi += 1; continue; }
        let want = p.get(pi + lit as usize);
        if want.is_some_and(|c| (!lit && *c == '?') || *c == t[ti]) { pi += 1 + lit as usize; ti += 1; continue; }
        match star { Some((sp, st)) => { pi = sp + 1; ti = st + 1; star = Some((sp, st + 1)); } None => return false }
    }
    p[pi..].iter().all(|c| *c == '*')
}
pub fn chars(s: &str) -> Vec<char> { fold(s).chars().collect() }
pub enum Criterion { Cmp(&'static str, Value), Like(Vec<char>, bool), Blank(bool) }
pub fn criterion(v: &Value) -> Criterion {
    let Value::Str(s) = v else { return if v.is_empty() { Criterion::Cmp("=", Value::Num(0.0)) } else { Criterion::Cmp("=", v.clone()) } };
    let (op, rest) = ["<>", "<=", ">=", "=", "<", ">"].into_iter().find_map(|o| s.strip_prefix(o).map(|r| (o, r))).unwrap_or(("", s));
    if rest.is_empty() && op != "<" && op != ">" && op != "<=" && op != ">=" { return Criterion::Blank(op != "<>"); }
    let parsed = crate::input::parse(rest).0;
    if let Value::Str(t) = &parsed { if matches!(op, "" | "=" | "<>") { return Criterion::Like(chars(t), op != "<>"); } }
    Criterion::Cmp(if op.is_empty() { "=" } else { op }, parsed)
}
impl Criterion {
    pub fn test(&self, v: &Value) -> bool {
        match self {
            Criterion::Blank(want) => (v.is_empty() || matches!(v, Value::Str(s) if s.is_empty())) == *want,
            Criterion::Like(p, want) => matches!(v, Value::Str(s) if wildcard(p, &chars(s))) == *want,
            Criterion::Cmp(op, w) => {
                let same = match (v, w) {
                    (Value::Num(_), Value::Num(_)) | (Value::Bool(_), Value::Bool(_)) | (Value::Str(_), Value::Str(_)) => true,
                    (Value::Err(a), Value::Err(b)) => return (a == b) == (*op == "="),
                    // Un número guardado como texto cuenta al buscar igualdad.
                    (Value::Str(s), Value::Num(n)) if *op == "=" => return crate::input::number_in_text(s) == Some(*n),
                    _ => false,
                };
                if !same { return *op == "<>"; }
                let o = compare(v, w);
                match *op { "=" => o.is_eq(), "<>" => o.is_ne(), "<" => o.is_lt(), "<=" => o.is_le(), ">" => o.is_gt(), _ => o.is_ge() }
            }
        }
    }
}
/// Posiciones que cumplen todas las parejas rango-criterio.
fn matching(c: &Ctx, pairs: &[V]) -> Res<(usize, usize, Vec<bool>)> {
    let mut shape: Option<(usize, usize, Vec<bool>)> = None;
    if pairs.len() % 2 != 0 { return Err(E::Na); }
    let dims = |v: &V| match v { V::R(r) => (r.rows(), r.cols()), V::A(a) => (a.rows, a.cols), _ => (1, 1) };
    let full = dims(&pairs[0]);
    // Todos los rangos se recortan al mayor de los usados.
    let mut rows = 1;
    let mut cols = 1;
    for p in pairs.iter().step_by(2) {
        if dims(p) != full { return Err(E::Value); }
        let a = c.array(p)?;
        rows = rows.max(a.rows);
        cols = cols.max(a.cols);
    }
    for p in pairs.chunks(2) {
        let (a, k) = (c.array(&p[0])?, criterion(&c.scalar(&p[1])));
        let hits = shape.get_or_insert_with(|| (rows, cols, vec![true; rows * cols]));
        for i in 0..rows { for j in 0..cols {
            let at = i * cols + j;
            if hits.2[at] { hits.2[at] = k.test(if i < a.rows && j < a.cols { a.at(i, j) } else { &Value::Empty }); }
        } }
    }
    shape.ok_or(E::Value)
}
fn picked(c: &Ctx, values: &V, pairs: &[V]) -> Res<Vec<f64>> {
    let (rows, cols, hits) = matching(c, pairs)?;
    // El rango que se suma toma la forma del rango de criterios.
    let get: Box<dyn Fn(usize, usize) -> Value> = match values {
        V::R(r) => { let r = *r; Box::new(move |i, j| if r.r0 as usize + i < MAX_ROWS as usize { c.cell(&r, i, j) } else { Value::Empty }) }
        v => { let a = c.array(v)?; Box::new(move |i, j| if i < a.rows && j < a.cols { a.at(i, j).clone() } else { Value::Empty }) }
    };
    let mut out = Vec::new();
    for i in 0..rows { for j in 0..cols { if hits[i * cols + j] { match get(i, j) { Value::Num(n) => out.push(n), Value::Err(e) => return Err(e), _ => {} } } } }
    Ok(out)
}
fn count_if(c: &Ctx, a: &[V]) -> Res<f64> {
    let dims = |v: &V| match v { V::R(r) => r.rows() * r.cols(), V::A(a) => a.data.len(), _ => 1 };
    let (_, _, hits) = matching(c, a)?;
    let n = hits.iter().filter(|h| **h).count();
    // Las celdas fuera de lo usado están vacías: cuentan si el criterio las admite.
    let outside = dims(&a[0]) - hits.len();
    let blank = outside > 0 && a.chunks(2).all(|p| criterion(&c.scalar(&p[1])).test(&Value::Empty));
    Ok((n + if blank { outside } else { 0 }) as f64)
}
/// Criterio con varias celdas: un resultado por cada una.
fn over_criteria(c: &Ctx, a: &[V], first: usize, run: fn(&Ctx, &[V]) -> Res<f64>) -> Res<V> {
    let slots: Vec<usize> = (first..a.len()).step_by(2).filter(|i| c.is_multi(&a[*i])).collect();
    if slots.is_empty() { return Ok(run(c, a)?.into()); }
    let keys: Vec<V> = slots.iter().map(|i| a[*i].clone()).collect();
    c.lift(&keys, |vals| {
        let mut args = a.to_vec();
        for (i, v) in slots.iter().zip(vals) { args[*i] = V::S(v.clone()); }
        run(c, &args).map(num)
    })
}

// ── Búsqueda ─────────────────────────────────────────────────
/// `mode`: 0 exacta, -1 exacta o anterior, 1 exacta o siguiente, 2 comodines.
fn search(list: &[Value], key: &Value, mode: i64, order: i64) -> Option<usize> {
    let same_kind = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(key) || (key.is_empty() && matches!(v, Value::Num(_)));
    let pattern = if let (2, Value::Str(s)) = (mode, key) { Some(chars(s)) } else { None };
    let mut best: Option<usize> = None;
    let idx: Box<dyn Iterator<Item = usize>> = if order == -1 || order == -2 { Box::new((0..list.len()).rev()) } else { Box::new(0..list.len()) };
    for i in idx {
        let v = &list[i];
        if !same_kind(v) { continue; }
        if let Some(p) = &pattern { if matches!(v, Value::Str(s) if wildcard(p, &chars(s))) { return Some(i); } continue; }
        let o = compare(v, key);
        if o.is_eq() { return Some(i); }
        let fits = (mode == -1 && o.is_lt()) || (mode == 1 && o.is_gt());
        if fits && best.is_none_or(|b| { let c = compare(v, &list[b]); if mode == -1 { c.is_gt() } else { c.is_lt() } }) { best = Some(i); }
    }
    best
}
/// Búsqueda binaria en una lista ordenada: la última posición que no se pasa.
fn sorted(list: &[Value], key: &Value) -> Option<usize> {
    let kind = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(key) || (key.is_empty() && matches!(v, Value::Num(_)));
    let (mut lo, mut hi) = (0, list.len());
    while lo < hi {
        let mut mid = (lo + hi) / 2;
        while mid < hi && !kind(&list[mid]) { mid += 1; }
        if mid == hi { hi = (lo + hi) / 2; continue; }
        if compare(&list[mid], key).is_le() { lo = mid + 1; } else { hi = mid.min((lo + hi) / 2); }
    }
    (0..lo).rev().find(|i| kind(&list[*i]))
}
fn table_lookup(c: &Ctx, a: &[V], rows: bool) -> Res<V> {
    let t = c.array(&a[1])?;
    let near = c.bool(a, 3, true)?;
    let list = if rows { t.row(0) } else { t.col(0) };
    c.lift(&[a[0].clone(), a[2].clone()], |v| {
        if let Some(e) = first_err(v) { return Err(e); }
        let k = v[1].to_int()?;
        if k < 1 { return Err(E::Value); }
        if k as usize > if rows { t.rows } else { t.cols } { return Err(E::Ref); }
        let i = if near { sorted(&list, &v[0]) } else { search(&list, &v[0], 2, 1) }.ok_or(E::Na)?;
        Ok(if rows { t.at(k as usize - 1, i) } else { t.at(i, k as usize - 1) }.clone()).map(zero)
    })
}
fn zero(v: Value) -> Value { if v.is_empty() { Value::Num(0.0) } else { v } }
fn vector(c: &Ctx, v: &V) -> Res<Vec<Value>> { let a = c.array(v)?; if a.rows > 1 && a.cols > 1 { return Err(E::Na); } Ok(a.data.clone()) }
fn xlookup(c: &Ctx, a: &[V]) -> Res<V> {
    let (list, ret) = (c.array(&a[1])?, c.array(&a[2])?);
    let (mode, order) = (c.num(a, 4, 0.0)? as i64, c.num(a, 5, 1.0)? as i64);
    let down = list.cols == 1;
    if !down && list.rows != 1 { return Err(E::Value); }
    let find = |k: &Value| -> Res<Option<usize>> { if let Value::Err(e) = k { return Err(*e); } Ok(search(&list.data, k, mode, order)) };
    let missing = || given(a, 3).map_or(Err(E::Na), |v| Ok(v.clone()));
    // En rangos abiertos (A:A) el resultado puede venir recortado de otra forma.
    let cell = |i: usize, j: usize| if i < ret.rows && j < ret.cols { zero(ret.at(i, j).clone()) } else { Value::Num(0.0) };
    if !c.is_multi(&a[0]) {
        let Some(i) = find(&c.scalar(&a[0]))? else { return missing() };
        if let V::R(r) = &a[2] {
            let (i, r) = (i as u32, *r);
            return Ok(V::R(if down { Range { r0: r.r0 + i, r1: r.r0 + i, ..r } } else { Range { c0: r.c0 + i, c1: r.c0 + i, ..r } }));
        }
        return Ok(if down { Array::new(1, ret.cols, (0..ret.cols).map(|j| cell(i, j)).collect()) } else { Array::column((0..ret.rows).map(|j| cell(j, i)).collect()) }.into());
    }
    c.map1(a[0].clone(), |k| match find(k)? { Some(i) => Ok(if down { cell(i, 0) } else { cell(0, i) }), None => missing().map(|v| c.scalar(&v)) })
}
fn index(c: &Ctx, a: &[V]) -> Res<V> {
    let (rows, cols) = match &a[0] { V::R(r) => (r.rows(), r.cols()), v => { let a = c.array(v)?; (a.rows, a.cols) } };
    if a[1..].iter().any(|v| c.is_multi(v)) {
        let t = c.array(&a[0])?;
        return c.lift(&a[1..], |v| {
            let (mut i, mut j) = (v[0].to_int()?, opt_num(v, 1, 0.0)? as i64);
            if t.rows == 1 && v.len() < 2 { (i, j) = (1, i); }
            if i < 1 && t.rows > 1 || j < 1 && t.cols > 1 { return Err(E::Value); }
            let (i, j) = (i.max(1) as usize, j.max(1) as usize);
            if i > t.rows || j > t.cols { Err(E::Ref) } else { Ok(zero(t.at(i - 1, j - 1).clone())) }
        });
    }
    let (mut i, mut j) = (c.num(a, 1, 0.0)?.floor(), c.num(a, 2, 0.0)?.floor());
    if rows == 1 && given(a, 2).is_none() && cols > 1 { (i, j) = (0.0, i); }
    if i < 0.0 || j < 0.0 { return Err(E::Value); }
    if i > rows as f64 || j > cols as f64 { return Err(E::Ref); }
    let (i, j) = (i as u32, j as u32);
    match &a[0] {
        V::R(r) => Ok(V::R(Range { sheet: r.sheet, r0: r.r0 + i.max(1) - 1, r1: if i == 0 { r.r1 } else { r.r0 + i - 1 }, c0: r.c0 + j.max(1) - 1, c1: if j == 0 { r.c1 } else { r.c0 + j - 1 } })),
        v => {
            let t = c.array(v)?;
            let rs: Vec<usize> = if i == 0 { (0..t.rows).collect() } else { vec![i as usize - 1] };
            let cs: Vec<usize> = if j == 0 { (0..t.cols).collect() } else { vec![j as usize - 1] };
            Ok(pick(&t, &rs, &cs).into())
        }
    }
}
fn pick(a: &Array, rs: &[usize], cs: &[usize]) -> Array { Array::new(rs.len(), cs.len(), rs.iter().flat_map(|r| cs.iter().map(move |c| (r, c))).map(|(r, c)| a.at(*r, *c).clone()).collect()) }
fn offset(c: &Ctx, a: &[V]) -> Res<V> {
    let V::R(r) = &a[0] else { return Err(E::Value) };
    let (dr, dc) = (c.num(a, 1, 0.0)?.trunc() as i64, c.num(a, 2, 0.0)?.trunc() as i64);
    let (h, w) = (c.num(a, 3, r.rows() as f64)?.trunc() as i64, c.num(a, 4, r.cols() as f64)?.trunc() as i64);
    if h == 0 || w == 0 { return Err(E::Ref); }
    let span = |from: i64, n: i64, max: u32| { let (a, b) = if n > 0 { (from, from + n - 1) } else { (from + n + 1, from) }; if a < 0 || b >= max as i64 { Err(E::Ref) } else { Ok((a as u32, b as u32)) } };
    let (r0, r1) = span(r.r0 as i64 + dr, h, MAX_ROWS)?;
    let (c0, c1) = span(r.c0 as i64 + dc, w, MAX_COLS)?;
    Ok(V::R(Range { sheet: r.sheet, r0, c0, r1, c1 }))
}
fn indirect(c: &Ctx, a: &[V]) -> Res<V> {
    let t = c.scalar(&a[0]).to_text()?;
    match crate::formula::parse(&t).map_err(|_| E::Ref)? { n @ (Node::Ref(..) | Node::Name(_) | Node::Spill(..)) => match c.eval(&n) { Ok(v @ V::R(_)) => Ok(v), _ => Err(E::Ref) }, _ => Err(E::Ref) }
}

// ── Matrices ─────────────────────────────────────────────────
fn unique(c: &Ctx, a: &[V]) -> Res<V> {
    let (by_col, once) = (c.bool(a, 1, false)?, c.bool(a, 2, false)?);
    let src = c.array(&a[0])?;
    let t = if by_col { src.transpose() } else { Rc::unwrap_or_clone(src) };
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut order: Vec<(usize, usize)> = Vec::new();
    for r in 0..t.rows {
        let key = t.data[r * t.cols..(r + 1) * t.cols].iter().map(|v| match v { Value::Str(s) => format!("s{}\u{1}", fold(s)), v => format!("{v:?}\u{1}") }).collect();
        let i = *seen.entry(key).or_insert_with(|| { order.push((r, 0)); order.len() - 1 });
        order[i].1 += 1;
    }
    let rows: Vec<usize> = order.into_iter().filter(|(_, n)| !once || *n == 1).map(|(r, _)| r).collect();
    let out = pick(&t, &rows, &(0..t.cols).collect::<Vec<_>>());
    Ok(blanks(if by_col { out.transpose() } else { out }).into())
}
fn blanks(mut a: Array) -> Array { for v in &mut a.data { if v.is_empty() { *v = Value::Num(0.0); } } a }
fn filter(c: &Ctx, a: &[V]) -> Res<V> {
    let (t, keep) = (c.array(&a[0])?, c.array(&a[1])?);
    let on: Vec<bool> = keep.data.iter().map(Value::to_bool).collect::<Res<_>>()?;
    let idx = |n: usize| (0..n).filter(|i| on.get(*i).copied().unwrap_or(false)).collect::<Vec<_>>();
    let out = if keep.cols == 1 && (keep.rows == t.rows || t.cols != keep.rows) {
        if keep.rows != t.rows { return Err(E::Value); }
        pick(&t, &idx(t.rows), &(0..t.cols).collect::<Vec<_>>())
    } else if keep.rows == 1 && keep.cols == t.cols { pick(&t, &(0..t.rows).collect::<Vec<_>>(), &idx(t.cols)) } else { return Err(E::Value) };
    if out.data.is_empty() { return given(a, 2).cloned().ok_or(E::Calc); }
    Ok(blanks(out).into())
}
/// Orden de listas: los vacíos siempre al final.
pub fn sort_cmp(a: &Value, b: &Value, desc: bool) -> Ordering {
    match (a.is_empty(), b.is_empty()) { (true, true) => Ordering::Equal, (true, _) => Ordering::Greater, (_, true) => Ordering::Less, _ => if desc { compare(b, a) } else { compare(a, b) } }
}
fn sort(c: &Ctx, a: &[V]) -> Res<V> {
    let by_col = c.bool(a, 3, false)?;
    let src = c.array(&a[0])?;
    let t = if by_col { src.transpose() } else { Rc::unwrap_or_clone(src) };
    let keys = match given(a, 1) { Some(v) => c.array(v)?.data.iter().map(Value::to_int).collect::<Res<Vec<_>>>()?, None => vec![1] };
    let dirs = match given(a, 2) { Some(v) => c.array(v)?.data.iter().map(Value::to_int).collect::<Res<Vec<_>>>()?, None => vec![1] };
    if keys.iter().any(|k| *k < 1 || *k as usize > t.cols) || dirs.iter().any(|d| d.abs() != 1) { return Err(E::Value); }
    let mut rows: Vec<usize> = (0..t.rows).collect();
    rows.sort_by(|x, y| keys.iter().enumerate().map(|(i, k)| sort_cmp(t.at(*x, *k as usize - 1), t.at(*y, *k as usize - 1), *dirs.get(i).unwrap_or(&dirs[0]) < 0)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
    let out = pick(&t, &rows, &(0..t.cols).collect::<Vec<_>>());
    Ok(blanks(if by_col { out.transpose() } else { out }).into())
}
fn sort_by(c: &Ctx, a: &[V]) -> Res<V> {
    let t = c.array(&a[0])?;
    let mut keys = Vec::new();
    for p in a[1..].chunks(2) {
        let k = c.array(&p[0])?;
        let d = p.get(1).map_or(Ok(1), |v| if matches!(v, V::Missing) { Ok(1) } else { c.scalar(v).to_int() })?;
        if d.abs() != 1 { return Err(E::Value); }
        keys.push((k, d < 0));
    }
    let by_col = keys[0].0.rows == 1 && t.rows != 1;
    let n = if by_col { t.cols } else { t.rows };
    if keys.iter().any(|(k, _)| k.data.len() != n) { return Err(E::Value); }
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|x, y| keys.iter().map(|(k, d)| sort_cmp(&k.data[*x], &k.data[*y], *d)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
    let all = |n: usize| (0..n).collect::<Vec<_>>();
    Ok(blanks(if by_col { pick(&t, &all(t.rows), &idx) } else { pick(&t, &idx, &all(t.cols)) }).into())
}
fn choose_lines(c: &Ctx, a: &[V], cols: bool) -> Res<V> {
    let t = c.array(&a[0])?;
    let n = if cols { t.cols } else { t.rows } as i64;
    let mut idx = Vec::new();
    c.each(&a[1..], |v, _| { let k = v.to_num()?.trunc() as i64; if k == 0 || k.abs() > n { return Err(E::Value); } idx.push(if k > 0 { k - 1 } else { n + k } as usize); Ok(()) })?;
    Ok(if cols { pick(&t, &(0..t.rows).collect::<Vec<_>>(), &idx) } else { pick(&t, &idx, &(0..t.cols).collect::<Vec<_>>()) }.into())
}
fn stack(c: &Ctx, a: &[V], across: bool) -> Res<V> {
    let mut rows = Vec::new();
    for v in a { let t = c.array(v)?; let t = if across { t.transpose() } else { (*t).clone() }; for r in 0..t.rows { rows.push(t.row(r)); } }
    let out = blanks(Array::from_rows(rows, Value::Err(E::Na)));
    Ok(if across { out.transpose() } else { out }.into())
}
fn take(c: &Ctx, a: &[V], keep: bool) -> Res<V> {
    let t = c.array(&a[0])?;
    let cut = |i: usize, n: usize| -> Res<Vec<usize>> {
        let Some(v) = given(a, i) else { return Ok((0..n).collect()) };
        let k = c.scalar(v).to_num()?.trunc() as i64;
        let m = (k.unsigned_abs() as usize).min(n);
        let r = match (keep, k >= 0) { (true, true) => 0..m, (true, false) => n - m..n, (false, true) => m..n, (false, false) => 0..n - m };
        if r.is_empty() { Err(E::Calc) } else { Ok(r.collect()) }
    };
    Ok(pick(&t, &cut(1, t.rows)?, &cut(2, t.cols)?).into())
}
fn wrap(c: &Ctx, a: &[V], rows: bool) -> Res<V> {
    let t = c.array(&a[0])?;
    let n = c.num(a, 1, 1.0)?.trunc();
    if t.rows > 1 && t.cols > 1 { return Err(E::Value); }
    if n < 1.0 { return Err(E::Num); }
    let pad = given(a, 2).map_or(Value::Err(E::Na), |v| c.scalar(v));
    let mut lines: Vec<Vec<Value>> = t.data.chunks(n as usize).map(<[Value]>::to_vec).collect();
    if lines.len() > 1 { lines.last_mut().unwrap().resize(n as usize, pad.clone()); }
    let out = Array::from_rows(lines, pad);
    Ok(if rows { out } else { out.transpose() }.into())
}
fn flat(c: &Ctx, a: &[V]) -> Res<Vec<Value>> {
    let (t, skip, by_col) = (c.array(&a[0])?, c.num(a, 1, 0.0)? as i64, c.bool(a, 2, false)?);
    let t = if by_col { t.transpose() } else { (*t).clone() };
    let v: Vec<Value> = t.data.into_iter().filter(|v| !((skip & 1 == 1 && v.is_empty()) || (skip & 2 == 2 && matches!(v, Value::Err(_))))).map(zero).collect();
    if v.is_empty() { Err(E::Calc) } else { Ok(v) }
}
pub fn matrix(c: &Ctx, v: &V) -> Res<(usize, usize, Vec<f64>)> {
    let a = c.array(v)?;
    let d = a.data.iter().map(|v| match v { Value::Num(n) => Ok(*n), Value::Err(e) => Err(*e), _ => Err(E::Value) }).collect::<Res<_>>()?;
    Ok((a.rows, a.cols, d))
}
/// Resuelve A·X = B por Gauss-Jordan; devuelve X y el determinante.
pub fn solve(n: usize, mut a: Vec<f64>, m: usize, mut b: Vec<f64>) -> (Vec<f64>, f64) {
    let mut det = 1.0;
    let scale = a.iter().fold(0.0f64, |s, x| s.max(x.abs()));
    for i in 0..n {
        let p = (i..n).max_by(|x, y| a[x * n + i].abs().total_cmp(&a[y * n + i].abs())).unwrap();
        if a[p * n + i].abs() <= scale * 1e-14 { return (b, 0.0); }
        if p != i { det = -det; for k in 0..n { a.swap(i * n + k, p * n + k); } for k in 0..m { b.swap(i * m + k, p * m + k); } }
        let d = a[i * n + i];
        det *= d;
        for k in 0..n { a[i * n + k] /= d; }
        for k in 0..m { b[i * m + k] /= d; }
        for r in 0..n { if r != i { let q = a[r * n + i]; if q != 0.0 { for k in 0..n { a[r * n + k] -= q * a[i * n + k]; } for k in 0..m { b[r * m + k] -= q * b[i * m + k]; } } } }
    }
    (b, det)
}
fn from_nums(rows: usize, cols: usize, d: Vec<f64>) -> V { Array::new(rows, cols, d.into_iter().map(num).collect()).into() }

// ── LAMBDA ───────────────────────────────────────────────────
fn lambda(c: &Ctx, a: &[Node]) -> Res<V> {
    let (body, params) = a.split_last().ok_or(E::Value)?;
    let params = params.iter().map(|p| if let Node::Name(n) = p { Ok(n.clone()) } else { Err(E::Value) }).collect::<Res<_>>()?;
    Ok(V::L(Rc::new(Lambda { params, body: body.clone(), scope: c.scope.clone(), native: None })))
}
fn let_(c: &Ctx, a: &[Node]) -> Res<V> {
    if a.len() % 2 == 0 { return Err(E::Value); }
    let mut c = c.clone();
    for p in a[..a.len() - 1].chunks(2) {
        let Node::Name(n) = &p[0] else { return Err(E::Value) };
        let v = c.value(&p[1]);
        c.scope.push((n.clone(), v));
    }
    c.eval(&a[a.len() - 1])
}
fn func_arg(v: &V) -> Res<&Rc<Lambda>> { if let V::L(f) = v { Ok(f) } else { Err(E::Value) } }
fn one(c: &Ctx, v: Res<V>) -> Value { match v { Ok(v) if c.is_multi(&v) => Value::Err(E::Calc), Ok(v) => zero(c.scalar(&v)), Err(e) => e.into() } }
fn map_(c: &Ctx, a: &[V]) -> Res<V> { let (f, xs) = a.split_last().unwrap(); let f = func_arg(f)?; c.lift(xs, |v| Ok(one(c, c.call(f, v.iter().cloned().map(V::S).collect())))) }
fn reduce(c: &Ctx, a: &[V], all: bool) -> Res<V> {
    let (t, f) = (c.array(&a[1])?, func_arg(&a[2])?);
    let mut acc = a[0].clone();
    let mut out = Vec::new();
    for v in &t.data { acc = c.call(f, vec![acc, V::S(v.clone())])?; if all { out.push(one(c, Ok(acc.clone()))); } }
    Ok(if all { Array::new(t.rows, t.cols, out).into() } else { acc })
}
fn by_line(c: &Ctx, a: &[V], rows: bool) -> Res<V> {
    let (t, f) = (c.array(&a[0])?, func_arg(&a[1])?);
    let out: Vec<Value> = if rows { (0..t.rows).map(|r| one(c, c.call(f, vec![Array::new(1, t.cols, t.row(r)).into()]))).collect() } else { (0..t.cols).map(|k| one(c, c.call(f, vec![Array::column(t.col(k)).into()]))).collect() };
    Ok(if rows { Array::column(out) } else { Array::new(1, out.len(), out) }.into())
}

fn logic(c: &Ctx, a: &[V], g: fn(usize, usize) -> bool) -> Res<V> {
    let (mut yes, mut n) = (0, 0);
    c.each(a, |v, direct| { match v { Value::Empty => {} Value::Str(_) if !direct => {} v => { n += 1; yes += v.to_bool()? as usize; } } Ok(()) })?;
    if n == 0 { Err(E::Value) } else { Ok(V::S(Value::Bool(g(yes, n)))) }
}
fn subtotal(c: &Ctx, kind: i64, a: &[V], skip_err: bool, skip_hidden: bool, skip_nested: bool) -> Res<V> {
    let mut out = Vec::new();
    let mut filled = 0.0;
    for v in a {
        let mut add = |v: Value| { match v { Value::Num(n) => { out.push(n); filled += 1.0; } Value::Err(e) => if !skip_err { return Err(e); }, Value::Empty => {} _ => filled += 1.0 } Ok(()) };
        match v {
            V::R(r) => {
                let r = c.clip(*r);
                let s = &c.book().sheets[r.sheet];
                for i in r.r0..=r.r1 {
                    let hidden = s.meta.row_hidden(i);
                    if hidden && (skip_hidden || s.meta.row_filtered(i)) { continue; }
                    for j in r.c0..=r.c1 {
                        if skip_nested && s.cells.get(&(i, j)).and_then(|x| x.formula.as_ref()).is_some_and(|f| f.src.contains("SUBTOTAL(") || f.src.contains("AGGREGATE(")) { continue; }
                        add(c.calc.get(r.sheet, i, j))?;
                    }
                }
            }
            v => for v in &c.array(v)?.data { add(v.clone())?; },
        }
    }
    let n = out.len() as f64;
    Ok(match kind {
        1 => mean(&out)?,
        2 => n,
        3 => filled,
        4 => out.iter().copied().reduce(f64::max).unwrap_or(0.0),
        5 => out.iter().copied().reduce(f64::min).unwrap_or(0.0),
        6 => if out.is_empty() { 0.0 } else { out.iter().product() },
        7 => fn_stat::var(&out, 1.0)?.sqrt(),
        8 => fn_stat::var(&out, 0.0)?.sqrt(),
        9 => sum(&out),
        10 => fn_stat::var(&out, 1.0)?,
        11 => fn_stat::var(&out, 0.0)?,
        12 => fn_stat::median(out)?,
        _ => return Err(E::Value),
    }.into())
}
fn aggregate(c: &Ctx, a: &[V]) -> Res<V> {
    let (k, o) = (c.num(a, 0, 0.0)? as i64, c.num(a, 1, 0.0)? as i64);
    if !(0..=7).contains(&o) { return Err(E::Value); }
    let (hide, errs, nested) = (matches!(o, 1 | 3 | 5 | 7), matches!(o, 2 | 3 | 6 | 7), o <= 3);
    if k <= 13 { return subtotal(c, k, &a[2..], errs, hide, nested); }
    let data = c.array(&a[2])?;
    let clean: Vec<Value> = data.data.iter().filter(|v| !(errs && matches!(v, Value::Err(_)))).cloned().collect();
    let name = match k { 14 => "LARGE", 15 => "SMALL", 16 => "PERCENTILE.INC", 17 => "QUARTILE.INC", 18 => "PERCENTILE.EXC", 19 => "QUARTILE.EXC", _ => return Err(E::Value) };
    let All(run) = find(name).unwrap().run else { return Err(E::Value) };
    run(c, &[V::A(Array::column(clean).into()), given(a, 3).cloned().ok_or(E::Value)?])
}
fn database(c: &Ctx, a: &[V], g: fn(Vec<Value>) -> Res<Value>) -> Res<V> {
    let (t, k) = (c.array(&a[0])?, c.array(&a[2])?);
    let head = |name: &Value| (0..t.cols).find(|j| compare(t.at(0, *j), name).is_eq());
    let field = match given(a, 1).map(|v| c.scalar(v)) { None => None, Some(Value::Num(n)) => Some((n as usize).checked_sub(1).filter(|n| *n < t.cols).ok_or(E::Value)?), Some(v) => Some(head(&v).ok_or(E::Value)?) };
    let rules: Vec<Vec<(usize, Criterion)>> = (1..k.rows).map(|r| (0..k.cols).filter(|j| !k.at(r, *j).is_empty()).filter_map(|j| Some((head(k.at(0, j))?, criterion(k.at(r, j))))).collect()).collect();
    let out = (1..t.rows).filter(|r| rules.iter().any(|rule| rule.iter().all(|(j, k)| k.test(t.at(*r, *j))))).map(|r| field.map_or(Value::Num(1.0), |j| t.at(r, j).clone())).collect();
    g(out).map(V::S)
}
fn only_nums(v: Vec<Value>) -> Vec<f64> { v.into_iter().filter_map(|v| if let Value::Num(n) = v { Some(n) } else { None }).collect() }
macro_rules! db { ($n:literal, $g:expr) => { f($n, 3, 3, All(|c, a| database(c, a, $g))) } }

fn address(a: &[Value]) -> Res<Value> {
    let (r, c, k) = (a[0].to_int()?, a[1].to_int()?, opt_num(a, 2, 1.0)? as i64);
    if r < 1 || r > MAX_ROWS as i64 || c < 1 || c > MAX_COLS as i64 || !(1..=4).contains(&k) { return Err(E::Value); }
    let (ar, ac) = (k <= 2, k == 1 || k == 3);
    let t = if a.get(3).is_none_or(|v| v.is_empty() || v.to_bool().unwrap_or(true)) { Area { abs: [ar, ac, ar, ac], ..Area::cell(r as u32 - 1, c as u32 - 1) }.text() }
        else { format!("{}{}", if ar { format!("R{r}") } else { format!("R[{r}]") }, if ac { format!("C{c}") } else { format!("C[{c}]") }) };
    Ok(match opt(a, 4) { Some(s) => format!("{}!{t}", crate::formula::quote_sheet(&s.to_text()?)), None => t }.into())
}
fn position(c: &Ctx, a: &[V], row: bool) -> Res<V> {
    match given(a, 0) {
        None => Ok(((if row { c.row } else { c.col }) as f64 + 1.0).into()),
        Some(V::R(r)) => {
            let r = c.clip(*r);
            Ok(if row { Array::column((r.r0..=r.r1).map(|i| Value::Num(i as f64 + 1.0)).collect()) } else { Array::new(1, r.cols(), (r.c0..=r.c1).map(|i| Value::Num(i as f64 + 1.0)).collect()) }.into())
        }
        _ => Err(E::Value),
    }
}
fn formula_at<'a>(b: &'a Book, v: &V) -> Res<Option<&'a str>> { let V::R(r) = v else { return Err(E::Value) }; Ok(b.sheets[r.sheet].cells.get(&(r.r0, r.c0)).and_then(|x| x.formula.as_ref()).map(|f| f.src.as_str())) }

pub static BASE: &[Func] = &[
    fold_nums!("SUM", |v| Ok(sum(&v))),
    fold_nums!("PRODUCT", |v| Ok(if v.is_empty() { 0.0 } else { v.iter().product() })),
    fold_nums!("SUMSQ", |v| Ok(v.iter().map(|x| x * x).sum())),
    fold_nums!("GCD", |v| if v.iter().any(|x| *x < 0.0) { Err(E::Num) } else { Ok(v.iter().fold(0.0, |a, b| gcd(a, b.trunc()))) }),
    fold_nums!("LCM", |v| if v.iter().any(|x| *x < 0.0) { Err(E::Num) } else { Ok(v.iter().map(|x| x.trunc()).fold(1.0, |a, b| if a == 0.0 || b == 0.0 { 0.0 } else { a / gcd(a, b) * b })) }),
    fold_nums!("MULTINOMIAL", |v| { let mut n = 0.0; let mut r = 1.0; for x in v { let x = x.trunc(); if x < 0.0 { return Err(E::Num); } n += x; r *= combin(n, x)?; } Ok(r) }),
    math!("ABS", f64::abs), math!("SIGN", |x| if x == 0.0 { 0.0 } else { x.signum() }), math!("INT", f64::floor), math!("EXP", f64::exp),
    math!("SIN", f64::sin), math!("COS", f64::cos), math!("TAN", f64::tan), math!("ATAN", f64::atan), math!("SINH", f64::sinh), math!("COSH", f64::cosh), math!("TANH", f64::tanh),
    math!("ASIN", f64::asin), math!("ACOS", f64::acos), math!("ASINH", f64::asinh), math!("ACOSH", f64::acosh), math!("ATANH", f64::atanh),
    math!("SEC", |x| 1.0 / x.cos()), math!("SECH", |x| 1.0 / x.cosh()), math!("ACOT", |x| std::f64::consts::FRAC_PI_2 - x.atan()), math!("ACOTH", |x| (1.0 / x).atanh()),
    math!("DEGREES", f64::to_degrees), math!("RADIANS", f64::to_radians), math!("SQRT", f64::sqrt), math!("SQRTPI", |x| (x * std::f64::consts::PI).sqrt()),
    math!("LN", f64::ln), math!("LOG10", f64::log10),
    math!("EVEN", |x| (x.abs() / 2.0).ceil() * 2.0 * x.signum()), math!("ODD", |x| { let a = x.abs().ceil(); (if a % 2.0 == 0.0 { a + 1.0 } else { a }) * x.signum() }),
    f("CSC", 1, 1, Each(|a| recip(a[0].to_num()?.sin()))), f("COT", 1, 1, Each(|a| recip(a[0].to_num()?.tan()))), f("CSCH", 1, 1, Each(|a| recip(a[0].to_num()?.sinh()))), f("COTH", 1, 1, Each(|a| recip(a[0].to_num()?.tanh()))),
    f("PI", 0, 0, Each(|_| Ok(num(std::f64::consts::PI)))),
    f("ATAN2", 2, 2, Each(|a| { let (x, y) = (a[0].to_num()?, a[1].to_num()?); if x == 0.0 && y == 0.0 { Err(E::Div0) } else { Ok(num(y.atan2(x))) } })),
    f("LOG", 1, 2, Each(|a| { let (x, b) = (a[0].to_num()?, opt_num(a, 1, 10.0)?); if x <= 0.0 || b <= 0.0 { Err(E::Num) } else if b == 1.0 { Err(E::Div0) } else if b == 10.0 { Ok(num(x.log10())) } else if b == 2.0 { Ok(num(x.log2())) } else { Ok(num(x.ln() / b.ln())) } })),
    f("POWER", 2, 2, Each(|a| power(a[0].to_num()?, a[1].to_num()?).map(num))),
    f("MOD", 2, 2, Each(|a| { let (n, d) = (a[0].to_num()?, a[1].to_num()?); if d == 0.0 { return Err(E::Div0); } let r = n - d * (n / d).floor(); Ok(num(if cmp_num(r.abs(), d.abs()).is_ge() || r.abs() < n.abs() * 1e-15 { 0.0 } else { r })) })),
    f("QUOTIENT", 2, 2, Each(|a| { let d = a[1].to_num()?; if d == 0.0 { Err(E::Div0) } else { Ok(num((a[0].to_num()? / d).trunc())) } })),
    f("ROUND", 1, 2, Each(|a| rounding(a, None))), f("ROUNDUP", 1, 2, Each(|a| rounding(a, Some(f64::ceil)))), f("ROUNDDOWN", 1, 2, Each(|a| rounding(a, Some(f64::floor)))), f("TRUNC", 1, 2, Each(|a| rounding(a, Some(f64::floor)))),
    f("MROUND", 2, 2, Each(|a| { let (n, m) = (a[0].to_num()?, a[1].to_num()?); if n * m < 0.0 { return Err(E::Num); } if m == 0.0 { return Ok(num(0.0)); } Ok(num(round_to((n / m + 1e-12 * (n / m).signum()).round() * m, 12))) })),
    f("CEILING", 1, 2, Each(|a| { let (n, s) = (a[0].to_num()?, opt_num(a, 1, 1.0)?); if n > 0.0 && s < 0.0 { return Err(E::Num); } Ok(num(ceil_to(n, s, true))) })),
    f("FLOOR", 1, 2, Each(|a| { let (n, s) = (a[0].to_num()?, opt_num(a, 1, 1.0)?); if n > 0.0 && s < 0.0 { return Err(E::Num); } if s == 0.0 && n != 0.0 { return Err(E::Div0); } Ok(num(ceil_to(n, s, false))) })),
    f("CEILING.MATH", 1, 3, Each(|a| { let (n, s) = (a[0].to_num()?, opt_num(a, 1, 1.0)?.abs()); let away = opt_num(a, 2, 0.0)? != 0.0 && n < 0.0; Ok(num(ceil_to(n, s, !away))) })),
    f("FLOOR.MATH", 1, 3, Each(|a| { let (n, s) = (a[0].to_num()?, opt_num(a, 1, 1.0)?.abs()); let near = opt_num(a, 2, 0.0)? != 0.0 && n < 0.0; Ok(num(ceil_to(n, s, near))) })),
    f("CEILING.PRECISE", 1, 2, Each(|a| Ok(num(ceil_to(a[0].to_num()?, opt_num(a, 1, 1.0)?.abs(), true))))), f("ISO.CEILING", 1, 2, Each(|a| Ok(num(ceil_to(a[0].to_num()?, opt_num(a, 1, 1.0)?.abs(), true))))),
    f("FLOOR.PRECISE", 1, 2, Each(|a| Ok(num(ceil_to(a[0].to_num()?, opt_num(a, 1, 1.0)?.abs(), false))))),
    f("RAND", 0, 0, Each(|_| Ok(num(locale::random())))),
    f("RANDBETWEEN", 2, 2, Each(|a| { let (lo, hi) = (a[0].to_num()?.ceil(), a[1].to_num()?.floor()); if lo > hi { Err(E::Num) } else { Ok(num(lo + (locale::random() * (hi - lo + 1.0)).floor())) } })),
    f("RANDARRAY", 0, 5, All(|c, a| {
        let (r, k, lo, hi, int) = (c.num(a, 0, 1.0)?, c.num(a, 1, 1.0)?, c.num(a, 2, 0.0)?, c.num(a, 3, 1.0)?, c.bool(a, 4, false)?);
        if r < 1.0 || k < 1.0 || lo > hi || r * k > MAX_ARRAY as f64 { return Err(E::Value); }
        Ok(from_nums(r as usize, k as usize, (0..r as usize * k as usize).map(|_| if int { lo + (locale::random() * (hi - lo + 1.0)).floor() } else { lo + locale::random() * (hi - lo) }).collect()))
    })),
    f("COMBIN", 2, 2, Each(|a| combin(a[0].to_num()?, a[1].to_num()?).map(num))),
    f("COMBINA", 2, 2, Each(|a| { let (n, k) = (a[0].to_num()?.trunc(), a[1].to_num()?.trunc()); if k == 0.0 { return Ok(num(1.0)); } combin(n + k - 1.0, k).map(num) })),
    f("PERMUT", 2, 2, Each(|a| { let (n, k) = (a[0].to_num()?.trunc(), a[1].to_num()?.trunc()); if n < 0.0 || k < 0.0 || k > n { return Err(E::Num); } let mut r = 1.0; let mut i = 0.0; while i < k { r *= n - i; i += 1.0; } Ok(num(r)) })),
    f("PERMUTATIONA", 2, 2, Each(|a| { let (n, k) = (a[0].to_num()?.trunc(), a[1].to_num()?.trunc()); if n < 0.0 || k < 0.0 { Err(E::Num) } else { Ok(num(n.powf(k))) } })),
    f("FACT", 1, 1, Each(|a| fact(a[0].to_num()?).map(num))),
    f("FACTDOUBLE", 1, 1, Each(|a| { let mut n = a[0].to_num()?.trunc(); if n < -1.0 { return Err(E::Num); } let mut r = 1.0; while n > 1.0 { r *= n; n -= 2.0; } Ok(num(r)) })),
    f("ROMAN", 1, 2, Each(|a| roman(a[0].to_num()?).map(Value::from))), f("ARABIC", 1, 1, Each(|a| arabic(&a[0].to_text()?).map(num))),
    f("BASE", 2, 3, Each(|a| { let (n, b, w) = (a[0].to_num()?.trunc(), a[1].to_num()?.trunc(), opt_num(a, 2, 0.0)?); if !(0.0..9007199254740992.0).contains(&n) || !(2.0..=36.0).contains(&b) || !(0.0..=255.0).contains(&w) { return Err(E::Num); } Ok(format!("{:0>w$}", radix(n as u64, b as u64), w = w as usize).into()) })),
    f("DECIMAL", 2, 2, Each(|a| { let b = a[1].to_num()?.trunc(); if !(2.0..=36.0).contains(&b) { return Err(E::Num); } u64::from_str_radix(a[0].to_text()?.trim(), b as u32).map(|n| num(n as f64)).map_err(|_| E::Num) })),
    f("BIN2DEC", 1, 1, Each(|a| rebase(a, 2, 10))), f("BIN2HEX", 1, 2, Each(|a| rebase(a, 2, 16))), f("BIN2OCT", 1, 2, Each(|a| rebase(a, 2, 8))),
    f("DEC2BIN", 1, 2, Each(|a| rebase(a, 10, 2))), f("DEC2HEX", 1, 2, Each(|a| rebase(a, 10, 16))), f("DEC2OCT", 1, 2, Each(|a| rebase(a, 10, 8))),
    f("HEX2DEC", 1, 1, Each(|a| rebase(a, 16, 10))), f("HEX2BIN", 1, 2, Each(|a| rebase(a, 16, 2))), f("HEX2OCT", 1, 2, Each(|a| rebase(a, 16, 8))),
    f("OCT2DEC", 1, 1, Each(|a| rebase(a, 8, 10))), f("OCT2BIN", 1, 2, Each(|a| rebase(a, 8, 2))), f("OCT2HEX", 1, 2, Each(|a| rebase(a, 8, 16))),
    f("BITAND", 2, 2, Each(|a| bits(a, |x, y| x & y))), f("BITOR", 2, 2, Each(|a| bits(a, |x, y| x | y))), f("BITXOR", 2, 2, Each(|a| bits(a, |x, y| x ^ y))),
    f("BITLSHIFT", 2, 2, Each(|a| bit_shift(a, 1.0))), f("BITRSHIFT", 2, 2, Each(|a| bit_shift(a, -1.0))),
    f("DELTA", 1, 2, Each(|a| Ok(num((a[0].to_num()? == opt_num(a, 1, 0.0)?) as u8 as f64)))), f("GESTEP", 1, 2, Each(|a| Ok(num((a[0].to_num()? >= opt_num(a, 1, 0.0)?) as u8 as f64)))),
    f("SERIESSUM", 4, 4, All(|c, a| { let (x, n, m) = (c.num(a, 0, 0.0)?, c.num(a, 1, 0.0)?, c.num(a, 2, 0.0)?); Ok(c.nums(&a[3..])?.iter().enumerate().map(|(i, k)| k * x.powf(n + i as f64 * m)).sum::<f64>().into()) })),
    f("SUMPRODUCT", 1, 255, All(|c, a| {
        let t: Vec<_> = a.iter().map(|v| c.array(v)).collect::<Res<_>>()?;
        let full = |v: &V| match v { V::R(r) => (r.rows(), r.cols()), V::A(a) => (a.rows, a.cols), _ => (1, 1) };
        if a.iter().any(|v| full(v) != full(&a[0])) { return Err(E::Value); }
        let rows = t.iter().map(|t| t.rows).min().unwrap();
        let cols = t.iter().map(|t| t.cols).min().unwrap();
        let mut out = Vec::with_capacity(rows * cols);
        for i in 0..rows { for j in 0..cols { let mut p = 1.0; for t in &t { p *= match t.at(i, j) { Value::Num(n) => *n, Value::Err(e) => return Err(*e), _ => 0.0 }; } out.push(p); } }
        Ok(sum(&out).into())
    })),
    f("SUMX2MY2", 2, 2, All(|c, a| Ok(c.pairs(&a[0], &a[1])?.iter().map(|(x, y)| x * x - y * y).sum::<f64>().into()))),
    f("SUMX2PY2", 2, 2, All(|c, a| Ok(c.pairs(&a[0], &a[1])?.iter().map(|(x, y)| x * x + y * y).sum::<f64>().into()))),
    f("SUMXMY2", 2, 2, All(|c, a| Ok(c.pairs(&a[0], &a[1])?.iter().map(|(x, y)| (x - y) * (x - y)).sum::<f64>().into()))),
    f("SUMIF", 2, 3, All(|c, a| over_criteria(c, a, 1, |c, a| Ok(sum(&picked(c, given(a, 2).unwrap_or(&a[0]), &a[..2])?))))),
    f("AVERAGEIF", 2, 3, All(|c, a| over_criteria(c, a, 1, |c, a| mean(&picked(c, given(a, 2).unwrap_or(&a[0]), &a[..2])?)))),
    f("COUNTIF", 2, 2, All(|c, a| over_criteria(c, a, 1, count_if))), f("COUNTIFS", 2, 254, All(|c, a| over_criteria(c, a, 1, count_if))),
    f("SUMIFS", 3, 255, All(|c, a| over_criteria(c, a, 2, |c, a| Ok(sum(&picked(c, &a[0], &a[1..])?))))),
    f("AVERAGEIFS", 3, 255, All(|c, a| over_criteria(c, a, 2, |c, a| mean(&picked(c, &a[0], &a[1..])?)))),
    f("MAXIFS", 3, 255, All(|c, a| over_criteria(c, a, 2, |c, a| Ok(picked(c, &a[0], &a[1..])?.into_iter().reduce(f64::max).unwrap_or(0.0))))),
    f("MINIFS", 3, 255, All(|c, a| over_criteria(c, a, 2, |c, a| Ok(picked(c, &a[0], &a[1..])?.into_iter().reduce(f64::min).unwrap_or(0.0))))),
    f("SUBTOTAL", 2, 255, All(|c, a| { let k = c.num(a, 0, 0.0)? as i64; if !(1..=11).contains(&(k % 100)) { return Err(E::Value); } subtotal(c, k % 100, &a[1..], false, k > 100, true) })),
    f("AGGREGATE", 3, 255, All(aggregate)),
    f("MMULT", 2, 2, All(|c, a| { let ((r, n, x), (m, k, y)) = (matrix(c, &a[0])?, matrix(c, &a[1])?); if n != m { return Err(E::Value); } Ok(from_nums(r, k, (0..r).flat_map(|i| (0..k).map(move |j| (i, j))).map(|(i, j)| (0..n).map(|q| x[i * n + q] * y[q * k + j]).sum()).collect())) })),
    f("MDETERM", 1, 1, All(|c, a| { let (r, k, x) = matrix(c, &a[0])?; if r != k { return Err(E::Value); } Ok(round_to(solve(r, x, 0, vec![]).1, 12).into()) })),
    f("MINVERSE", 1, 1, All(|c, a| { let (r, k, x) = matrix(c, &a[0])?; if r != k { return Err(E::Value); } let id = (0..r * r).map(|i| (i % (r + 1) == 0) as u8 as f64).collect(); let (m, d) = solve(r, x, r, id); if d == 0.0 { Err(E::Num) } else { Ok(from_nums(r, r, m)) } })),
    f("MUNIT", 1, 1, All(|c, a| { let n = c.num(a, 0, 0.0)?.trunc(); if !(1.0..=1000.0).contains(&n) { return Err(E::Value); } let n = n as usize; Ok(from_nums(n, n, (0..n * n).map(|i| (i % (n + 1) == 0) as u8 as f64).collect())) })),
    f("SEQUENCE", 1, 4, All(|c, a| { let (r, k, s, d) = (c.num(a, 0, 1.0)?.trunc(), c.num(a, 1, 1.0)?.trunc(), c.num(a, 2, 1.0)?, c.num(a, 3, 1.0)?); if r < 1.0 || k < 1.0 { return Err(E::Value); } if r * k > MAX_ARRAY as f64 { return Err(E::Num); } Ok(from_nums(r as usize, k as usize, (0..(r * k) as usize).map(|i| s + d * i as f64).collect())) })),

    f("IF", 2, 3, Lazy(|c, a| {
        let t = c.eval(&a[0])?;
        if c.is_multi(&t) {
            let (y, n) = (c.value(&a[1]), a.get(2).map_or(V::S(Value::Bool(false)), |n| c.value(n)));
            return c.lift(&[t, y, n], |v| Ok(zero(if v[0].to_bool()? { v[1].clone() } else { v[2].clone() })));
        }
        if c.scalar(&t).to_bool()? { c.eval(&a[1]) } else { a.get(2).map_or(Ok(V::S(Value::Bool(false))), |n| c.eval(n)) }
    })),
    f("IFS", 2, 254, Lazy(|c, a| {
        if a.len() % 2 != 0 { return Err(E::Na); }
        for p in a.chunks(2) {
            let t = c.eval(&p[0])?;
            if c.is_multi(&t) {
                let all: Vec<V> = a.iter().map(|n| c.value(n)).collect();
                return c.lift(&all, |v| { for p in v.chunks(2) { if p[0].to_bool()? { return Ok(zero(p[1].clone())); } } Err(E::Na) });
            }
            if c.scalar(&t).to_bool()? { return c.eval(&p[1]); }
        }
        Err(E::Na)
    })),
    f("IFERROR", 1, 2, Lazy(|c, a| or_else(c, a, |_| true))), f("IFNA", 1, 2, Lazy(|c, a| or_else(c, a, |e| e == E::Na))),
    f("SWITCH", 3, 255, Lazy(|c, a| { let v = c.scalar(&c.eval(&a[0])?); if let Value::Err(e) = v { return Err(e); } for p in a[1..].chunks(2) { if p.len() == 1 { return c.eval(&p[0]); } let k = c.scalar(&c.eval(&p[0])?); if std::mem::discriminant(&k) == std::mem::discriminant(&v) && compare(&k, &v).is_eq() { return c.eval(&p[1]); } } Err(E::Na) })),
    f("CHOOSE", 2, 255, Lazy(|c, a| { let k = c.eval(&a[0])?; if c.is_multi(&k) { let all: Vec<V> = a[1..].iter().map(|n| c.value(n)).collect(); let mut args = vec![k]; args.extend(all); return c.lift(&args, |v| { let i = v[0].to_int()?; if i < 1 || i as usize >= v.len() { Err(E::Value) } else { Ok(v[i as usize].clone()) } }); } let i = c.scalar(&k).to_int()?; if i < 1 || i as usize >= a.len() { Err(E::Value) } else { c.eval(&a[i as usize]) } })),
    f("AND", 1, 255, All(|c, a| logic(c, a, |y, n| y == n))), f("OR", 1, 255, All(|c, a| logic(c, a, |y, _| y > 0))), f("XOR", 1, 255, All(|c, a| logic(c, a, |y, _| y % 2 == 1))),
    f("NOT", 1, 1, Each(|a| Ok(Value::Bool(!a[0].to_bool()?)))), f("TRUE", 0, 0, Each(|_| Ok(Value::Bool(true)))), f("FALSE", 0, 0, Each(|_| Ok(Value::Bool(false)))),
    f("LET", 3, 253, Lazy(let_)), f("LAMBDA", 1, 254, Lazy(lambda)),
    f("MAP", 2, 255, All(map_)), f("REDUCE", 3, 3, All(|c, a| reduce(c, a, false))), f("SCAN", 3, 3, All(|c, a| reduce(c, a, true))),
    f("BYROW", 2, 2, All(|c, a| by_line(c, a, true))), f("BYCOL", 2, 2, All(|c, a| by_line(c, a, false))),
    f("MAKEARRAY", 3, 3, All(|c, a| { let (r, k, g) = (c.num(a, 0, 0.0)? as usize, c.num(a, 1, 0.0)? as usize, func_arg(&a[2])?); if r < 1 || k < 1 || r * k > MAX_ARRAY { return Err(E::Value); } Ok(Array::new(r, k, (0..r * k).map(|i| one(c, c.call(g, vec![((i / k + 1) as f64).into(), ((i % k + 1) as f64).into()]))).collect()).into()) })),
    f("ISOMITTED", 1, 1, All(|_, a| Ok(V::S(Value::Bool(matches!(a[0], V::Missing)))))),

    f("VLOOKUP", 3, 4, All(|c, a| table_lookup(c, a, false))), f("HLOOKUP", 3, 4, All(|c, a| table_lookup(c, a, true))),
    f("XLOOKUP", 3, 6, All(xlookup)),
    f("LOOKUP", 2, 3, All(|c, a| {
        let t = c.array(&a[1])?;
        let wide = t.cols > t.rows;
        let (keys, ret) = match given(a, 2) { Some(r) => (t.data.clone(), vector(c, r)?), None => if wide { (t.row(0), t.row(t.rows - 1)) } else { (t.col(0), t.col(t.cols - 1)) } };
        c.map1(a[0].clone(), |k| { if let Value::Err(e) = k { return Err(*e); } sorted(&keys, k).and_then(|i| ret.get(i).cloned()).map(zero).ok_or(E::Na) })
    })),
    f("MATCH", 2, 3, All(|c, a| { let (list, k) = (vector(c, &a[1])?, c.num(a, 2, 1.0)?); c.map1(a[0].clone(), |v| { if let Value::Err(e) = v { return Err(*e); } (if k == 0.0 { search(&list, v, 2, 1) } else if k > 0.0 { sorted(&list, v) } else { list.iter().take_while(|x| compare(x, v).is_ge()).count().checked_sub(1) }).map(|i| Value::Num(i as f64 + 1.0)).ok_or(E::Na) }) })),
    f("XMATCH", 2, 4, All(|c, a| { let (list, m, o) = (vector(c, &a[1])?, c.num(a, 2, 0.0)? as i64, c.num(a, 3, 1.0)? as i64); c.map1(a[0].clone(), |v| search(&list, v, m, o).map(|i| Value::Num(i as f64 + 1.0)).ok_or(E::Na)) })),
    f("INDEX", 2, 3, All(index)), f("OFFSET", 3, 5, All(offset)), f("INDIRECT", 1, 2, All(indirect)), f("ADDRESS", 2, 5, Each(address)),
    f("ROW", 0, 1, All(|c, a| position(c, a, true))), f("COLUMN", 0, 1, All(|c, a| position(c, a, false))),
    f("ROWS", 1, 1, All(|c, a| Ok((match &a[0] { V::R(r) => r.rows(), v => c.array(v)?.rows } as f64).into()))), f("COLUMNS", 1, 1, All(|c, a| Ok((match &a[0] { V::R(r) => r.cols(), v => c.array(v)?.cols } as f64).into()))),
    f("TRANSPOSE", 1, 1, All(|c, a| Ok(blanks(c.array(&a[0])?.transpose()).into()))), f("UNIQUE", 1, 3, All(unique)), f("FILTER", 2, 3, All(filter)), f("SORT", 1, 4, All(sort)), f("SORTBY", 2, 255, All(sort_by)),
    f("CHOOSECOLS", 2, 255, All(|c, a| choose_lines(c, a, true))), f("CHOOSEROWS", 2, 255, All(|c, a| choose_lines(c, a, false))),
    f("VSTACK", 1, 255, All(|c, a| stack(c, a, false))), f("HSTACK", 1, 255, All(|c, a| stack(c, a, true))),
    f("TAKE", 2, 3, All(|c, a| take(c, a, true))), f("DROP", 2, 3, All(|c, a| take(c, a, false))),
    f("EXPAND", 2, 4, All(|c, a| { let t = c.array(&a[0])?; let (r, k) = (c.num(a, 1, t.rows as f64)? as usize, c.num(a, 2, t.cols as f64)? as usize); if r < t.rows || k < t.cols || r * k > MAX_ARRAY { return Err(E::Value); } let pad = given(a, 3).map_or(Value::Err(E::Na), |v| c.scalar(v)); Ok(Array::new(r, k, (0..r * k).map(|i| if i / k < t.rows && i % k < t.cols { t.at(i / k, i % k).clone() } else { pad.clone() }).collect()).into()) })),
    f("WRAPROWS", 2, 3, All(|c, a| wrap(c, a, true))), f("WRAPCOLS", 2, 3, All(|c, a| wrap(c, a, false))),
    f("TOCOL", 1, 3, All(|c, a| Ok(Array::column(flat(c, a)?).into()))), f("TOROW", 1, 3, All(|c, a| { let v = flat(c, a)?; Ok(Array::new(1, v.len(), v).into()) })),
    f("AREAS", 1, 1, All(|_, _| Ok(1.0.into()))),
    f("HYPERLINK", 1, 2, Each(|a| Ok(opt(a, 1).unwrap_or(&a[0]).clone()))),
    f("FORMULATEXT", 1, 1, All(|c, a| Ok(V::S(format!("={}", crate::formula::to_local(formula_at(c.book(), &a[0])?.ok_or(E::Na)?)).into())))),
    f("SHEET", 0, 1, All(|c, a| Ok((match given(a, 0) { None => c.sheet, Some(V::R(r)) => r.sheet, Some(v) => c.book().sheet_named(&c.scalar(v).to_text()?).ok_or(E::Na)? } as f64 + 1.0).into()))),
    f("SHEETS", 0, 1, All(|c, a| Ok((if a.is_empty() { c.book().sheets.len() } else { 1 } as f64).into()))),

    is!("ISBLANK", Value::is_empty), is!("ISNUMBER", |v| matches!(v, Value::Num(_))), is!("ISTEXT", |v| matches!(v, Value::Str(_))), is!("ISNONTEXT", |v| !matches!(v, Value::Str(_))),
    is!("ISLOGICAL", |v| matches!(v, Value::Bool(_))), is!("ISERROR", |v| matches!(v, Value::Err(_))), is!("ISERR", |v| matches!(v, Value::Err(e) if *e != E::Na)), is!("ISNA", |v| matches!(v, Value::Err(E::Na))),
    f("ISREF", 1, 1, All(|_, a| Ok(V::S(Value::Bool(matches!(a[0], V::R(_))))))),
    f("ISFORMULA", 1, 1, All(|c, a| Ok(V::S(Value::Bool(formula_at(c.book(), &a[0])?.is_some()))))),
    f("ISEVEN", 1, 1, Each(|a| Ok(Value::Bool(a[0].to_num()?.trunc() % 2.0 == 0.0)))), f("ISODD", 1, 1, Each(|a| Ok(Value::Bool(a[0].to_num()?.trunc() % 2.0 != 0.0)))),
    f("NA", 0, 0, Each(|_| Err(E::Na))),
    f("N", 1, 1, Each(|a| Ok(match &a[0] { Value::Num(n) => num(*n), Value::Bool(b) => num(*b as u8 as f64), _ => num(0.0) }))),
    f("TYPE", 1, 1, All(|c, a| Ok(if c.is_multi(&a[0]) { 64.0 } else { match c.scalar(&a[0]) { Value::Num(_) | Value::Empty => 1.0, Value::Str(_) => 2.0, Value::Bool(_) => 4.0, Value::Err(_) => 16.0 } }.into()))),
    f("ERROR.TYPE", 1, 1, Raw(|a| match a[0] { Value::Err(e) => Ok(num(match e { E::Null => 1, E::Div0 => 2, E::Value => 3, E::Ref | E::Cycle => 4, E::Name => 5, E::Num => 6, E::Na => 7, E::Spill => 9, E::Calc => 14 } as f64)), _ => Err(E::Na) })),
    db!("DSUM", |v| Ok(num(sum(&only_nums(v))))), db!("DAVERAGE", |v| mean(&only_nums(v)).map(num)), db!("DCOUNT", |v| Ok(num(only_nums(v).len() as f64))), db!("DCOUNTA", |v| Ok(num(v.iter().filter(|v| !v.is_empty()).count() as f64))),
    db!("DMAX", |v| Ok(num(only_nums(v).into_iter().reduce(f64::max).unwrap_or(0.0)))), db!("DMIN", |v| Ok(num(only_nums(v).into_iter().reduce(f64::min).unwrap_or(0.0)))), db!("DPRODUCT", |v| { let v = only_nums(v); Ok(num(if v.is_empty() { 0.0 } else { v.iter().product() })) }),
    db!("DGET", |v| match v.len() { 0 => Err(E::Value), 1 => Ok(v[0].clone()), _ => Err(E::Num) }), db!("DSTDEV", |v| fn_stat::var(&only_nums(v), 1.0).map(|x| num(x.sqrt()))), db!("DSTDEVP", |v| fn_stat::var(&only_nums(v), 0.0).map(|x| num(x.sqrt()))), db!("DVAR", |v| fn_stat::var(&only_nums(v), 1.0).map(num)), db!("DVARP", |v| fn_stat::var(&only_nums(v), 0.0).map(num)),
];
fn recip(x: f64) -> Res<Value> { if x == 0.0 { Err(E::Div0) } else { Ok(num(1.0 / x)) } }
fn or_else(c: &Ctx, a: &[Node], when: fn(E) -> bool) -> Res<V> {
    let v = c.finish(c.eval(&a[0]));
    let other = || a.get(1).map_or(Ok(V::S(Value::Empty)), |n| c.eval(n));
    match &v {
        V::S(Value::Err(e)) if when(*e) => other(),
        V::A(_) => { let o = other().unwrap_or_else(|e| V::S(e.into())); c.lift(&[v, o], |v| Ok(match &v[0] { Value::Err(e) if when(*e) => v[1].clone(), x => zero(x.clone()) })) }
        _ => Ok(v),
    }
}
