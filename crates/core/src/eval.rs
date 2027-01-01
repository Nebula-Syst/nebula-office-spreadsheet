//! Evaluación de fórmulas y recálculo de lo que cambia.

use crate::{
    book::{Book, Key},
    formula::{Area, Node, Op, MAX_COLS, MAX_ROWS},
    functions::Run,
    hash::{Map, Set},
    value::{cmp_num, compare, num, Array, Res, Value, E},
};
use std::{cell::{Cell, RefCell}, cmp::Ordering, rc::Rc};

pub const MAX_ARRAY: usize = 2_000_000;

/// Rango ya resuelto en una hoja.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range { pub sheet: usize, pub r0: u32, pub c0: u32, pub r1: u32, pub c1: u32 }
impl Range {
    pub fn rows(&self) -> usize { (self.r1 - self.r0 + 1) as usize }
    pub fn cols(&self) -> usize { (self.c1 - self.c0 + 1) as usize }
    pub fn single(&self) -> bool { self.r0 == self.r1 && self.c0 == self.c1 }
}

#[derive(Clone, Debug)]
pub enum V { S(Value), A(Rc<Array>), R(Range), L(Rc<Lambda>), Missing }
#[derive(Debug)]
pub struct Lambda { pub params: Vec<Rc<str>>, pub body: Node, pub scope: Vec<(Rc<str>, V)>, pub native: Option<&'static crate::functions::Func> }

impl From<Value> for V { fn from(v: Value) -> Self { V::S(v) } }
impl From<Array> for V {
    fn from(a: Array) -> Self {
        if a.data.is_empty() { V::S(Value::Err(E::Calc)) } else if a.data.len() == 1 { V::S(a.data.into_iter().next().unwrap()) } else { V::A(a.into()) }
    }
}
impl From<f64> for V { fn from(n: f64) -> Self { V::S(num(n)) } }

#[derive(Clone)]
pub enum Out { Busy, Done(Value, Option<Rc<Array>>) }

/// Un recálculo: lee del libro y guarda aparte lo calculado.
pub struct Calc<'a> { pub book: &'a Book, pub dirty: &'a Set<Key>, pub out: RefCell<Map<Key, Out>>, depth: Cell<u32> }

impl<'a> Calc<'a> {
    pub fn new(book: &'a Book, dirty: &'a Set<Key>) -> Self { Calc { book, dirty, out: Default::default(), depth: Cell::new(0) } }

    pub fn get(&self, sheet: usize, r: u32, c: u32) -> Value {
        let s = &self.book.sheets[sheet];
        if let Some(cell) = s.cells.get(&(r, c)) {
            if cell.formula.is_some() && self.dirty.contains(&(sheet as u32, r, c)) { return self.ensure((sheet as u32, r, c)).0; }
            if cell.formula.is_some() || !cell.value.is_empty() { return cell.value.clone(); }
        }
        if s.spill.is_empty() { return Value::Empty; }
        let Some(((ar, ac), v)) = s.spill.get(&(r, c)) else { return Value::Empty };
        let key = (sheet as u32, *ar, *ac);
        if !self.dirty.contains(&key) { return v.clone(); }
        match self.ensure(key).1 {
            Some(a) if (r - ar) < a.rows as u32 && (c - ac) < a.cols as u32 => a.at((r - ar) as usize, (c - ac) as usize).clone(),
            _ => Value::Empty,
        }
    }

    pub fn ensure(&self, key: Key) -> (Value, Option<Rc<Array>>) {
        match self.out.borrow().get(&key) {
            Some(Out::Done(v, a)) => return (v.clone(), a.clone()),
            Some(Out::Busy) => return (Value::Err(E::Cycle), None),
            None => {}
        }
        let (sheet, r, c) = (key.0 as usize, key.1, key.2);
        let cell = &self.book.sheets[sheet].cells[&(r, c)];
        let Some(node) = cell.formula.as_ref().and_then(|f| f.node.as_ref()) else { return (cell.value.clone(), None) };
        if self.depth.get() > 60 { return (Value::Err(E::Calc), None); }
        self.depth.set(self.depth.get() + 1);
        self.out.borrow_mut().insert(key, Out::Busy);
        let ctx = Ctx { calc: self, sheet, row: r, col: c, scope: Vec::new(), depth: 0 };
        let done = self.settle(key, ctx.finish(ctx.eval(node)));
        self.depth.set(self.depth.get() - 1);
        self.out.borrow_mut().insert(key, Out::Done(done.0.clone(), done.1.clone()));
        done
    }

    /// Una matriz se desborda en las celdas vecinas si están libres.
    fn settle(&self, (si, r, c): Key, v: V) -> (Value, Option<Rc<Array>>) {
        let a = match v { V::A(a) => a, V::S(Value::Empty) => return (Value::Num(0.0), None), V::S(v) => return (v, None), _ => return (Value::Err(E::Calc), None) };
        let s = &self.book.sheets[si as usize];
        let blocked = (r as usize + a.rows > MAX_ROWS as usize) || (c as usize + a.cols > MAX_COLS as usize)
            || (0..a.rows as u32).any(|i| (0..a.cols as u32).any(|j| {
                if i == 0 && j == 0 { return false; }
                let at = (r + i, c + j);
                s.cells.get(&at).is_some_and(|x| x.formula.is_some() || !x.value.is_empty())
                    || s.spill.get(&at).is_some_and(|(from, _)| *from != (r, c) && !self.dirty.contains(&(si, from.0, from.1)))
            }));
        if blocked { return (Value::Err(E::Spill), None); }
        let first = match a.at(0, 0) { Value::Empty => Value::Num(0.0), v => v.clone() };
        (first, Some(a))
    }
}

#[derive(Clone)]
pub struct Ctx<'a> { pub calc: &'a Calc<'a>, pub sheet: usize, pub row: u32, pub col: u32, pub scope: Vec<(Rc<str>, V)>, pub depth: u32 }

impl<'a> Ctx<'a> {
    pub fn book(&self) -> &'a Book { self.calc.book }
    pub fn range(&self, sheet: &Option<Rc<str>>, a: &Area) -> Res<Range> {
        let sheet = match sheet { None => self.sheet, Some(n) => self.book().sheet_named(n).ok_or(E::Ref)? };
        Ok(Range { sheet, r0: a.r0, c0: a.c0, r1: a.r1, c1: a.c1 })
    }
    /// El rango sin las filas y columnas vacías del final de la hoja.
    pub fn clip(&self, r: Range) -> Range {
        let (rows, cols) = self.book().sheets[r.sheet].used;
        Range { r1: r.r1.min(rows.max(r.r0 + 1) - 1), c1: r.c1.min(cols.max(r.c0 + 1) - 1), ..r }
    }
    pub fn cell(&self, r: &Range, i: usize, j: usize) -> Value { self.calc.get(r.sheet, r.r0 + i as u32, r.c0 + j as u32) }

    pub fn array(&self, v: &V) -> Res<Rc<Array>> {
        Ok(match v {
            V::A(a) => a.clone(),
            V::S(v) => Array::one(v.clone()).into(),
            V::Missing => Array::one(Value::Empty).into(),
            V::L(_) => return Err(E::Calc),
            V::R(r) => {
                let r = self.clip(*r);
                if r.rows() * r.cols() > MAX_ARRAY { return Err(E::Num); }
                let data = (r.r0..=r.r1).flat_map(|i| (r.c0..=r.c1).map(move |j| (i, j))).map(|(i, j)| self.calc.get(r.sheet, i, j)).collect();
                Array::new(r.rows(), r.cols(), data).into()
            }
        })
    }
    pub fn scalar(&self, v: &V) -> Value {
        match v {
            V::S(v) => v.clone(),
            V::Missing => Value::Empty,
            V::A(a) => a.data.first().cloned().unwrap_or_default(),
            V::R(r) if r.single() => self.calc.get(r.sheet, r.r0, r.c0),
            V::R(r) => self.intersect(r),
            V::L(_) => Value::Err(E::Calc),
        }
    }
    fn intersect(&self, r: &Range) -> Value {
        if r.c0 == r.c1 && (r.r0..=r.r1).contains(&self.row) { self.calc.get(r.sheet, self.row, r.c0) }
        else if r.r0 == r.r1 && (r.c0..=r.c1).contains(&self.col) { self.calc.get(r.sheet, r.r0, self.col) }
        else { Value::Err(E::Value) }
    }
    pub fn is_multi(&self, v: &V) -> bool { match v { V::A(_) => true, V::R(r) => !r.single(), _ => false } }

    pub fn finish(&self, v: Res<V>) -> V {
        match v {
            Err(e) => V::S(e.into()),
            Ok(V::R(r)) if r.single() => V::S(self.calc.get(r.sheet, r.r0, r.c0)),
            Ok(v @ V::R(_)) => match self.array(&v) { Ok(a) => Rc::unwrap_or_clone(a).into(), Err(e) => V::S(e.into()) },
            Ok(V::A(a)) if a.data.len() < 2 => Rc::unwrap_or_clone(a).into(),
            Ok(v) => v,
        }
    }
    /// Como `eval`, con los errores como valores.
    pub fn value(&self, n: &Node) -> V { self.eval(n).unwrap_or_else(|e| V::S(e.into())) }

    pub fn eval(&self, node: &Node) -> Res<V> {
        match node {
            Node::Const(v) => Ok(V::S(v.clone())),
            Node::Array(a) => Ok(V::A(a.clone())),
            Node::Missing => Ok(V::Missing),
            Node::Ref(s, a) => self.range(s, a).map(V::R),
            Node::Spill(s, a) => {
                let r = self.range(s, a)?;
                if self.calc.dirty.contains(&(r.sheet as u32, r.r0, r.c0)) {
                    let (v, a) = self.calc.ensure((r.sheet as u32, r.r0, r.c0));
                    return Ok(match a { Some(a) => V::A(a), None => V::S(v) });
                }
                let (rows, cols) = self.book().sheets[r.sheet].anchors.get(&(r.r0, r.c0)).copied().unwrap_or((1, 1));
                Ok(V::R(Range { r1: r.r0 + rows - 1, c1: r.c0 + cols - 1, ..r }))
            }
            Node::Name(n) => self.name(n),
            Node::Neg(a) => self.map1(self.eval(a)?, |v| Ok(num(-v.to_num()?))),
            Node::Percent(a) => self.map1(self.eval(a)?, |v| Ok(num(v.to_num()? / 100.0))),
            Node::At(a) => Ok(V::S(self.scalar(&self.eval(a)?))),
            Node::Bin(op, a, b) => { let (a, b) = (self.eval(a)?, self.eval(b)?); self.binary(*op, &a, &b) }
            Node::Span(a, b) => match (self.eval(a)?, self.eval(b)?) {
                (V::R(a), V::R(b)) if a.sheet == b.sheet => Ok(V::R(Range { sheet: a.sheet, r0: a.r0.min(b.r0), c0: a.c0.min(b.c0), r1: a.r1.max(b.r1), c1: a.c1.max(b.c1) })),
                _ => Err(E::Value),
            },
            Node::Apply(f, args) => {
                let V::L(f) = self.eval(f)? else { return Err(E::Value) };
                let args: Vec<V> = args.iter().map(|a| self.value(a)).collect();
                self.call(&f, args)
            }
            Node::Call(name, None, args) => match self.name(name)? {
                V::L(f) => { let args = args.iter().map(|a| self.value(a)).collect(); self.call(&f, args) }
                _ => Err(E::Name),
            },
            Node::Call(_, Some(f), args) => {
                if self.depth > 180 { return Err(E::Calc); }
                match f.run {
                    Run::Lazy(run) => run(self, args),
                    Run::All(run) => { let args: Vec<V> = args.iter().map(|a| self.value(a)).collect(); run(self, &args) }
                    Run::Each(run) => {
                        let args: Vec<V> = args.iter().map(|a| self.value(a)).collect();
                        self.lift(&args, |v| { if let Some(e) = first_err(v) { return Err(e); } run(v) })
                    }
                    Run::Raw(run) => { let args: Vec<V> = args.iter().map(|a| self.value(a)).collect(); self.lift(&args, run) }
                }
            }
        }
    }

    fn name(&self, n: &str) -> Res<V> {
        if let Some((_, v)) = self.scope.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case(n)) { return Ok(v.clone()); }
        if let Some(d) = self.book().names.iter().find(|d| d.name.to_uppercase() == n) {
            if self.depth > 60 { return Err(E::Cycle); }
            let Some(node) = &d.node else { return Err(E::Name) };
            return Ctx { scope: Vec::new(), depth: self.depth + 8, ..self.clone() }.eval(node);
        }
        // `BYROW(A1:C3, SUM)`: una función sin paréntesis se pasa como tal.
        crate::functions::find(n).map(|f| V::L(Rc::new(Lambda { params: vec![], body: Node::Missing, scope: vec![], native: Some(f) }))).ok_or(E::Name)
    }

    pub fn call(&self, f: &Rc<Lambda>, args: Vec<V>) -> Res<V> {
        if self.depth > 120 { return Err(E::Calc); }
        if let Some(func) = f.native {
            return match func.run {
                Run::All(run) => run(self, &args),
                Run::Each(run) => self.lift(&args, |v| match first_err(v) { Some(e) => Err(e), None => run(v) }),
                Run::Raw(run) => self.lift(&args, run),
                Run::Lazy(_) => Err(E::Value),
            };
        }
        if args.len() != f.params.len() { return Err(E::Value); }
        let mut scope = f.scope.clone();
        let mut args = args.into_iter();
        for p in &f.params { scope.push((p.clone(), args.next().unwrap_or(V::Missing))); }
        Ctx { scope, depth: self.depth + 1, ..self.clone() }.eval(&f.body)
    }

    pub fn map1(&self, v: V, f: impl Fn(&Value) -> Res<Value>) -> Res<V> {
        if !self.is_multi(&v) { return f(&self.scalar(&v)).map(V::S); }
        let a = self.array(&v)?;
        Ok(Array::new(a.rows, a.cols, a.data.iter().map(|v| f(v).unwrap_or_else(Value::Err)).collect()).into())
    }

    /// Aplica una función de valores sueltos a cada elemento si recibe rangos.
    pub fn lift(&self, args: &[V], f: impl Fn(&[Value]) -> Res<Value>) -> Res<V> {
        if !args.iter().any(|a| self.is_multi(a)) {
            let vals: Vec<Value> = args.iter().map(|a| self.scalar(a)).collect();
            return f(&vals).map(V::S);
        }
        let arrays: Vec<Rc<Array>> = args.iter().map(|a| self.array(a)).collect::<Res<_>>()?;
        let rows = arrays.iter().map(|a| a.rows).max().unwrap_or(1);
        let cols = arrays.iter().map(|a| a.cols).max().unwrap_or(1);
        if rows * cols > MAX_ARRAY { return Err(E::Num); }
        let mut data = Vec::with_capacity(rows * cols);
        let mut vals = Vec::with_capacity(args.len());
        for r in 0..rows { for c in 0..cols {
            vals.clear();
            vals.extend(arrays.iter().map(|a| a.cast(r, c)));
            data.push(f(&vals).unwrap_or_else(Value::Err));
        } }
        Ok(Array::new(rows, cols, data).into())
    }

    pub fn binary(&self, op: Op, a: &V, b: &V) -> Res<V> {
        if !self.is_multi(a) && !self.is_multi(b) { return operate(op, &self.scalar(a), &self.scalar(b)).map(V::S); }
        self.lift(&[a.clone(), b.clone()], |v| operate(op, &v[0], &v[1]))
    }
}

pub fn first_err(v: &[Value]) -> Option<E> { v.iter().find_map(|v| if let Value::Err(e) = v { Some(*e) } else { None }) }

pub fn operate(op: Op, a: &Value, b: &Value) -> Res<Value> {
    if let Value::Err(e) = a { return Err(*e); }
    if let Value::Err(e) = b { return Err(*e); }
    let order = |test: fn(Ordering) -> bool| Ok(Value::Bool(test(compare(a, b))));
    match op {
        Op::Cat => Ok(format!("{}{}", a.to_text()?, b.to_text()?).into()),
        Op::Eq => order(Ordering::is_eq),
        Op::Ne => order(Ordering::is_ne),
        Op::Lt => order(Ordering::is_lt),
        Op::Le => order(Ordering::is_le),
        Op::Gt => order(Ordering::is_gt),
        Op::Ge => order(Ordering::is_ge),
        _ => {
            let (x, y) = (a.to_num()?, b.to_num()?);
            Ok(num(match op {
                // Una resta de números casi iguales es cero, como en Excel: `0,3-0,1-0,2`.
                Op::Add => if y != 0.0 && x != 0.0 && x + y != 0.0 && cmp_num(x, -y).is_eq() { 0.0 } else { x + y },
                Op::Sub => if x != y && x != 0.0 && y != 0.0 && cmp_num(x, y).is_eq() { 0.0 } else { x - y },
                Op::Mul => x * y,
                Op::Div => { if y == 0.0 { return Err(E::Div0); } x / y }
                _ => return power(x, y).map(num),
            }))
        }
    }
}
pub fn power(x: f64, y: f64) -> Res<f64> {
    if x == 0.0 && y == 0.0 { return Err(E::Num); }
    if x == 0.0 && y < 0.0 { return Err(E::Div0); }
    let p = x.powf(y);
    if p.is_nan() {
        // Raíces impares de negativos: (-8)^(1/3) = -2.
        let n = (1.0 / y).round();
        if (1.0 / y - n).abs() < 1e-9 && n % 2.0 != 0.0 { return Ok(-(-x).powf(y)); }
        return Err(E::Num);
    }
    if p.is_finite() { Ok(p) } else { Err(E::Num) }
}
