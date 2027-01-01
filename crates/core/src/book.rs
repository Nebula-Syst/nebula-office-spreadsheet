//! El libro: hojas, celdas, estilos, deshacer y recálculo.

use crate::{
    eval::{Calc, Out},
    formula::{self, Area, Deps, Node, MAX_COLS, MAX_ROWS},
    hash::{Map, Set},
    input,
    value::Value,
};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap}, rc::Rc};

pub type Key = (u32, u32, u32);
pub type At = (u32, u32);

#[derive(Debug)]
pub struct Formula { pub src: String, pub node: Option<Node>, pub deps: Deps }
impl std::fmt::Debug for Deps { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "{:?}", self.areas) } }
impl Formula {
    /// Una fórmula que no se entiende conserva su texto y el último valor conocido.
    pub fn new(src: String) -> Self {
        let node = formula::parse(&src).ok();
        let deps = node.as_ref().map_or(Deps { areas: vec![], names: vec![], volatile: false, unknown: false }, formula::deps);
        Formula { src, node, deps }
    }
    /// Una fórmula del archivo que aquí no se sabe calcular.
    pub fn frozen(src: String) -> Self { Formula { src, node: None, deps: Deps { areas: vec![], names: vec![], volatile: false, unknown: true } } }
}
#[derive(Clone, Debug, Default)]
pub struct Cell { pub value: Value, pub formula: Option<Rc<Formula>>, pub style: u32 }
impl Cell { pub fn blank(&self) -> bool { self.value.is_empty() && self.formula.is_none() } }

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub strike: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub wrap: bool,
    /// Medios puntos; 0 es el tamaño normal (11 pt).
    #[serde(skip_serializing_if = "zero")] pub size: u16,
    #[serde(skip_serializing_if = "zero")] pub indent: u16,
    #[serde(skip_serializing_if = "String::is_empty")] pub font: String,
    #[serde(skip_serializing_if = "String::is_empty")] pub color: String,
    #[serde(skip_serializing_if = "String::is_empty")] pub fill: String,
    #[serde(skip_serializing_if = "String::is_empty")] pub align: String,
    #[serde(skip_serializing_if = "String::is_empty")] pub valign: String,
    #[serde(skip_serializing_if = "String::is_empty")] pub num: String,
    /// Arriba, derecha, abajo e izquierda: «thin #000000».
    #[serde(skip_serializing_if = "no_border")] pub border: [String; 4],
}
fn zero(n: &u16) -> bool { *n == 0 }
fn no_border(b: &[String; 4]) -> bool { b.iter().all(String::is_empty) }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(skip_serializing_if = "Option::is_none")] pub size: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub hidden: bool,
    /// Oculta por el filtro, no a mano.
    #[serde(skip_serializing_if = "std::ops::Not::not")] pub filtered: bool,
    #[serde(skip)] pub style: u32,
}
impl Line { fn plain(&self) -> bool { *self == Line::default() } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect(pub u32, pub u32, pub u32, pub u32);
impl Rect {
    pub fn has(&self, r: u32, c: u32) -> bool { (self.0..=self.2).contains(&r) && (self.1..=self.3).contains(&c) }
    pub fn meets(&self, o: &Rect) -> bool { self.0 <= o.2 && o.0 <= self.2 && self.1 <= o.3 && o.1 <= self.3 }
    fn within(&self, o: &Rect) -> bool { o.has(self.0, self.1) && o.has(self.2, self.3) }
    pub fn area(&self) -> Area { if self.0 == self.2 && self.1 == self.3 { Area::cell(self.0, self.1) } else { Area::range(self.0, self.1, self.2, self.3) } }
    pub fn parse(s: &str) -> Option<Rect> { Area::parse(s).map(|a| Rect(a.r0, a.c0, a.r1, a.c1)) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filter { pub range: Rect, #[serde(default)] pub allow: BTreeMap<u32, Vec<String>> }
/// Formato condicional. `kind`: «cell» (con `op`, `a`, `b`), «text», «dup», «unique», «formula», «top», «scale» y «bar».
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule { pub ranges: Vec<Rect>, pub kind: String, pub op: String, pub a: String, pub b: String, pub style: Style, pub colors: Vec<String> }
impl Default for Rect { fn default() -> Self { Rect(0, 0, 0, 0) } }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Valid { pub ranges: Vec<Rect>, /// Valores separados por comas, o `=rango`.
    pub list: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Series { pub name: String, pub values: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chart { pub id: u32, pub kind: String, pub title: String, pub stacked: bool, /// Fórmulas de rango: `Hoja1!$A$2:$A$9`.
    pub labels: String, pub series: Vec<Series>, pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

#[derive(Clone, Debug, Serialize)]
pub struct SheetMeta {
    pub id: u32,
    pub name: String,
    pub cols: BTreeMap<u32, Line>,
    pub rows: BTreeMap<u32, Line>,
    pub merges: Vec<Rect>,
    /// Filas y columnas inmovilizadas.
    pub freeze: (u32, u32),
    pub grid: bool,
    pub hidden: bool,
    pub color: String,
    pub filter: Option<Filter>,
    pub rules: Vec<Rule>,
    pub valid: Vec<Valid>,
    pub charts: Vec<Chart>,
    pub col_width: f64,
    pub row_height: f64,
    /// Márgenes y configuración de página, tal como venían.
    #[serde(skip)] pub page: Vec<String>,
}
impl SheetMeta {
    pub fn new(id: u32, name: &str) -> Self { SheetMeta { id, name: name.into(), cols: Default::default(), rows: Default::default(), merges: vec![], freeze: (0, 0), grid: true, hidden: false, color: String::new(), filter: None, rules: vec![], valid: vec![], charts: vec![], col_width: 88.0, row_height: 24.0, page: vec![] } }
    pub fn row_hidden(&self, r: u32) -> bool { self.rows.get(&r).is_some_and(|l| l.hidden || l.filtered) }
    pub fn row_filtered(&self, r: u32) -> bool { self.rows.get(&r).is_some_and(|l| l.filtered) }
    pub fn col_hidden(&self, c: u32) -> bool { self.cols.get(&c).is_some_and(|l| l.hidden) }
}
#[derive(Clone, Debug)]
pub struct Sheet {
    pub meta: SheetMeta,
    pub cells: Map<At, Cell>,
    /// Celdas ocupadas por el resultado de otra: su origen y su valor.
    pub spill: Map<At, (At, Value)>,
    pub anchors: Map<At, (u32, u32)>,
    pub blocked: Set<At>,
    pub used: (u32, u32),
}
impl Sheet {
    pub fn new(id: u32, name: &str) -> Self { Sheet { meta: SheetMeta::new(id, name), cells: Default::default(), spill: Default::default(), anchors: Default::default(), blocked: Default::default(), used: (0, 0) } }
    fn grow(&mut self, r: u32, c: u32) { self.used = (self.used.0.max(r + 1), self.used.1.max(c + 1)); }
    pub fn value(&self, r: u32, c: u32) -> Value {
        match self.cells.get(&(r, c)) { Some(x) if !x.blank() => x.value.clone(), _ => self.spill.get(&(r, c)).map_or(Value::Empty, |s| s.1.clone()) }
    }
    pub fn style_at(&self, r: u32, c: u32) -> u32 {
        if let Some(x) = self.cells.get(&(r, c)) { return x.style; }
        self.meta.rows.get(&r).map(|l| l.style).filter(|s| *s != 0).or_else(|| self.meta.cols.get(&c).map(|l| l.style)).unwrap_or(0)
    }
    /// Última fila y columna con contenido, sin contar celdas que solo tienen formato.
    pub fn extent(&self) -> (u32, u32) { self.cells.iter().filter(|(_, x)| !x.blank()).map(|(k, _)| k).chain(self.spill.keys()).fold((0, 0), |m, k| (m.0.max(k.0 + 1), m.1.max(k.1 + 1))) }
}
#[derive(Clone, Debug)]
pub struct Name { pub name: String, pub src: String, pub node: Option<Rc<Node>> }
impl Name { pub fn new(name: String, src: String) -> Self { let node = formula::parse(&src).ok().map(Rc::new); Name { name, src, node } } }

enum Change { Cell(usize, At, Option<Cell>), Meta(usize, SheetMeta), Names(Vec<Name>), All(Vec<Sheet>, Vec<Name>) }
#[derive(Default)]
struct Step { changes: Vec<Change>, cost: usize }

#[derive(Default)]
struct Index { single: Map<Key, Vec<Key>>, cols: Map<At, Vec<(u32, u32, Key)>>, wide: Vec<(u32, Rect, Key)>, volatile: Vec<Key>, formulas: Vec<Key> }

pub struct Book {
    pub sheets: Vec<Sheet>,
    pub names: Vec<Name>,
    pub styles: Vec<Style>,
    style_ids: HashMap<Style, u32>,
    pub active: usize,
    /// Partes del archivo original que no se conservarían al guardar.
    pub lost: Vec<String>,
    /// Título y autor del archivo original.
    pub props: Option<Vec<u8>>,
    pub base_font: String,
    undo: Vec<Step>,
    redo: Vec<Step>,
    step: Step,
    touched: Vec<Key>,
    touched_all: bool,
    index: Option<Index>,
    /// Cambia con cada edición; la interfaz lo usa para saber si hay algo que guardar.
    pub version: u32,
}

impl Default for Book { fn default() -> Self { Self::new() } }
impl Book {
    pub fn empty() -> Self { Book { sheets: vec![], names: vec![], styles: vec![Style::default()], style_ids: HashMap::from([(Style::default(), 0)]), active: 0, lost: vec![], props: None, base_font: String::new(), undo: vec![], redo: vec![], step: Step::default(), touched: vec![], touched_all: false, index: None, version: 0 } }
    pub fn new() -> Self { let mut b = Self::empty(); b.sheets.push(Sheet::new(1, if crate::locale::is_es() { "Hoja1" } else { "Sheet1" })); b }
    pub fn sheet_named(&self, name: &str) -> Option<usize> { self.sheets.iter().position(|s| s.meta.name.eq_ignore_ascii_case(name) || s.meta.name.to_lowercase() == name.to_lowercase()) }
    pub fn style_id(&mut self, s: Style) -> u32 {
        if let Some(i) = self.style_ids.get(&s) { return *i; }
        self.styles.push(s.clone());
        self.style_ids.insert(s, self.styles.len() as u32 - 1);
        self.styles.len() as u32 - 1
    }

    // ── Cambios con deshacer ─────────────────────────────────
    pub fn put(&mut self, s: usize, at: At, cell: Option<Cell>) {
        let cell = cell.filter(|c| !c.blank() || c.style != self.line_style(s, at));
        let sheet = &mut self.sheets[s];
        let new_f = cell.as_ref().and_then(|c| c.formula.clone());
        if cell.is_some() { sheet.grow(at.0, at.1); }
        let old = match cell { Some(c) => sheet.cells.insert(at, c), None => sheet.cells.remove(&at) };
        let old_f = old.as_ref().and_then(|c| c.formula.as_ref());
        if old_f.is_some() || new_f.is_some() { if !matches!((old_f, &new_f), (Some(a), Some(b)) if Rc::ptr_eq(a, b)) { self.index = None; } }
        self.step.changes.push(Change::Cell(s, at, old));
        self.step.cost += 1;
        self.touched.push((s as u32, at.0, at.1));
    }
    fn line_style(&self, s: usize, at: At) -> u32 { let m = &self.sheets[s].meta; m.rows.get(&at.0).map(|l| l.style).filter(|x| *x != 0).or_else(|| m.cols.get(&at.1).map(|l| l.style)).unwrap_or(0) }
    pub fn meta(&mut self, s: usize) -> &mut SheetMeta {
        if !self.step.changes.iter().any(|c| matches!(c, Change::Meta(i, _) if *i == s) || matches!(c, Change::All(..))) {
            let m = self.sheets[s].meta.clone();
            self.step.cost += m.rows.len() / 4 + 1;
            self.step.changes.push(Change::Meta(s, m));
        }
        &mut self.sheets[s].meta
    }
    /// Copia completa para los cambios de estructura.
    pub fn snapshot(&mut self) {
        if self.step.changes.iter().any(|c| matches!(c, Change::All(..))) { return; }
        self.step.cost += self.sheets.iter().map(|s| s.cells.len()).sum::<usize>() + 1;
        self.step.changes.push(Change::All(self.sheets.clone(), self.names.clone()));
        self.touched_all = true;
        self.index = None;
    }
    pub fn commit(&mut self) {
        if self.step.changes.is_empty() { return; }
        self.recalc();
        self.version += 1;
        self.redo.clear();
        self.undo.push(std::mem::take(&mut self.step));
        let mut cost = 0;
        let keep = self.undo.iter().rev().take_while(|s| { cost += s.cost; cost < 3_000_000 }).count().clamp(1, 200);
        self.undo.drain(..self.undo.len() - keep.min(self.undo.len()));
    }
    /// Deja el libro como estaba si algo falla a medias.
    pub fn rollback(&mut self) { let s = std::mem::take(&mut self.step); if !s.changes.is_empty() { self.apply(s); self.recalc(); } }
    fn apply(&mut self, step: Step) -> Step {
        let mut back = Step { changes: Vec::with_capacity(step.changes.len()), cost: step.cost };
        for c in step.changes.into_iter().rev() {
            back.changes.push(match c {
                Change::Cell(s, at, cell) => {
                    self.touched.push((s as u32, at.0, at.1));
                    self.index = None;
                    let sh = &mut self.sheets[s];
                    if cell.is_some() { sh.grow(at.0, at.1); }
                    Change::Cell(s, at, match cell { Some(c) => sh.cells.insert(at, c), None => sh.cells.remove(&at) })
                }
                Change::Meta(s, m) => { let renamed = m.name != self.sheets[s].meta.name; if renamed { self.touched_all = true; } Change::Meta(s, std::mem::replace(&mut self.sheets[s].meta, m)) }
                Change::Names(n) => { self.touched_all = true; self.index = None; Change::Names(std::mem::replace(&mut self.names, n)) }
                Change::All(s, n) => { self.touched_all = true; self.index = None; Change::All(std::mem::replace(&mut self.sheets, s), std::mem::replace(&mut self.names, n)) }
            });
        }
        back
    }
    pub fn undo(&mut self) -> bool { let Some(s) = self.undo.pop() else { return false }; let b = self.apply(s); self.redo.push(b); self.after(); true }
    pub fn redo(&mut self) -> bool { let Some(s) = self.redo.pop() else { return false }; let b = self.apply(s); self.undo.push(b); self.after(); true }
    fn after(&mut self) { self.recalc(); self.version += 1; self.active = self.active.min(self.sheets.len() - 1); }
    /// Olvida lo hecho hasta ahora: un libro recién abierto no tiene nada que deshacer.
    pub fn forget(&mut self) { self.undo.clear(); self.redo.clear(); }
    pub fn volatile(&self) -> bool { self.index.as_ref().is_some_and(|i| !i.volatile.is_empty()) }
    /// Une el último cambio con el anterior: se deshacen a la vez.
    pub fn join(&mut self) { if self.undo.len() > 1 { let last = self.undo.pop().unwrap(); let prev = self.undo.last_mut().unwrap(); prev.cost += last.cost; prev.changes.extend(last.changes); } }
    pub fn can(&self) -> (bool, bool) { (!self.undo.is_empty(), !self.redo.is_empty()) }
    pub fn set_names(&mut self, names: Vec<Name>) { self.step.changes.push(Change::Names(std::mem::replace(&mut self.names, names))); self.touched_all = true; self.index = None; }
    pub fn touch_all(&mut self) { self.touched_all = true; self.index = None; }

    /// Escribe lo tecleado. Las fórmulas mal escritas devuelven el motivo.
    pub fn enter(&mut self, s: usize, at: At, text: &str) -> Result<(), String> {
        let mut style = self.sheets[s].style_at(at.0, at.1);
        let code = self.styles[style as usize].num.clone();
        if code != "@" && text.len() > 1 && text.starts_with(['=', '+']) && !(text.starts_with('+') && input::number_in_text(text).is_some()) {
            let src = formula::from_local(text[1..].trim_end())?;
            if src.len() > 8192 { return Err("La fórmula es demasiado larga".into()); }
            formula::parse(&src)?;
            self.put(s, at, Some(Cell { value: Value::Empty, formula: Some(Rc::new(Formula::new(src))), style }));
            return Ok(());
        }
        if text.chars().count() > 32767 { return Err("El texto es demasiado largo".into()); }
        let (mut value, fmt) = if code == "@" && !text.is_empty() { (Value::from(text), None) } else { input::parse(text) };
        if let (Value::Num(n), "") = (&value, code.as_str()) { if n.is_finite() { if let Some(f) = fmt { let st = Style { num: f, ..self.styles[style as usize].clone() }; style = self.style_id(st); } } }
        // En una celda de porcentaje, «5» es 5 %.
        else if let Value::Num(n) = value { if code.ends_with('%') && !text.contains('%') && n.abs() >= 1.0 { value = crate::value::num(n / 100.0); } }
        self.put(s, at, Some(Cell { value, formula: None, style }));
        Ok(())
    }
    /// Lo que se ve al editar la celda.
    pub fn edit_text(&self, s: usize, r: u32, c: u32) -> String {
        let sh = &self.sheets[s];
        let Some(x) = sh.cells.get(&(r, c)).filter(|x| !x.blank()) else { return String::new() };
        if let Some(f) = &x.formula { return format!("={}", formula::to_local(&f.src)); }
        let code = &self.styles[x.style as usize].num;
        match &x.value {
            Value::Num(n) if crate::numfmt::is_date(code) && (0.0..2958466.0).contains(n) => {
                let day = if crate::locale::is_es() { "dd/mm/yyyy" } else { "m/d/yyyy" };
                crate::numfmt::sample(&if n.fract() == 0.0 { day.to_string() } else if *n < 1.0 { "h:mm:ss".into() } else if code.contains('[') { "[h]:mm:ss".into() } else { format!("{day} h:mm:ss") }, *n)
            }
            Value::Num(n) if code.contains('%') => format!("{}%", crate::value::general(crate::value::round_to(n * 100.0, 12))),
            Value::Str(t) if code != "@" && (t.starts_with(['=', '\'']) || !matches!(input::parse(t).0, Value::Str(_))) => format!("'{t}"),
            Value::Err(e) => e.local().into(),
            v => v.to_text().map(|t| t.to_string()).unwrap_or_default(),
        }
    }

    // ── Recálculo ────────────────────────────────────────────
    fn build_index(&self) -> Index {
        let mut ix = Index::default();
        for (s, sh) in self.sheets.iter().enumerate() {
            for (at, cell) in &sh.cells {
                let Some(f) = &cell.formula else { continue };
                if f.node.is_none() { continue; }
                let key = (s as u32, at.0, at.1);
                ix.formulas.push(key);
                let mut volatile = f.deps.volatile;
                for (sheet, a) in &self.areas(s, f, &mut volatile) {
                    if (a.r1 - a.r0) as u64 * ((a.c1 - a.c0) as u64 + 1) < 4 { for r in a.r0..=a.r1 { for c in a.c0..=a.c1 { ix.single.entry((*sheet, r, c)).or_default().push(key); } } }
                    else if a.c1 - a.c0 < 32 { for c in a.c0..=a.c1 { ix.cols.entry((*sheet, c)).or_default().push((a.r0, a.r1, key)); } }
                    else { ix.wide.push((*sheet, Rect(a.r0, a.c0, a.r1, a.c1), key)); }
                }
                if volatile { ix.volatile.push(key); }
            }
        }
        ix.formulas.sort_unstable();
        ix
    }
    /// Rangos de los que depende una fórmula, también a través de nombres.
    fn areas(&self, s: usize, f: &Formula, volatile: &mut bool) -> Vec<(u32, Area)> {
        let find = |n: &Option<Rc<str>>| match n { None => Some(s as u32), Some(n) => self.sheet_named(n).map(|i| i as u32) };
        let mut out: Vec<(u32, Area)> = f.deps.areas.iter().filter_map(|(n, a)| Some((find(n)?, *a))).collect();
        let mut queue: Vec<Rc<str>> = f.deps.names.clone();
        let mut seen = 0;
        while let Some(n) = queue.pop() {
            seen += 1;
            if seen > 200 { break; }
            let Some(node) = self.names.iter().find(|d| d.name.to_uppercase() == *n).and_then(|d| d.node.as_ref()) else { continue };
            let d = formula::deps(node);
            *volatile |= d.volatile;
            out.extend(d.areas.iter().filter_map(|(n, a)| Some((find(n)?, *a))));
            queue.extend(d.names);
        }
        out
    }

    pub fn recalc(&mut self) {
        let ix = self.index.take().unwrap_or_else(|| self.build_index());
        let mut seeds = std::mem::take(&mut self.touched);
        let mut all = std::mem::take(&mut self.touched_all);
        if all { for s in &mut self.sheets { s.spill.clear(); s.anchors.clear(); s.blocked.clear(); } }
        for round in 0..12 {
            let mut dirty: Set<Key> = Set::default();
            if all { dirty.extend(ix.formulas.iter().copied()); } else {
                let mut extra = Vec::new();
                for k in &seeds {
                    let sh = &mut self.sheets[k.0 as usize];
                    if let Some((from, _)) = sh.spill.get(&(k.1, k.2)) { extra.push((k.0, from.0, from.1)); }
                    // Una matriz que ya no existe libera sus celdas.
                    if sh.cells.get(&(k.1, k.2)).is_none_or(|c| c.formula.is_none()) { extra.extend(clear_spill(sh, (k.1, k.2)).into_iter().map(|a| (k.0, a.0, a.1))); sh.blocked.remove(&(k.1, k.2)); }
                }
                if round == 0 { extra.extend(ix.volatile.iter().copied()); }
                let mut hit: Vec<u32> = seeds.iter().map(|k| k.0).collect();
                hit.dedup();
                for s in hit { extra.extend(self.sheets[s as usize].blocked.iter().map(|a| (s, a.0, a.1))); }
                seeds.extend(extra);
                let is_formula = |k: &Key| self.sheets[k.0 as usize].cells.get(&(k.1, k.2)).is_some_and(|c| c.formula.as_ref().is_some_and(|f| f.node.is_some()));
                let mut seen: Set<Key> = Set::default();
                let mut queue = seeds.clone();
                while let Some(k) = queue.pop() {
                    if !seen.insert(k) { continue; }
                    if is_formula(&k) { dirty.insert(k); }
                    if let Some(v) = ix.single.get(&k) { queue.extend(v.iter().filter(|x| !seen.contains(x))); }
                    if let Some(v) = ix.cols.get(&(k.0, k.2)) { queue.extend(v.iter().filter(|x| x.0 <= k.1 && k.1 <= x.1).map(|x| x.2).filter(|x| !seen.contains(x))); }
                    queue.extend(ix.wide.iter().filter(|x| x.0 == k.0 && x.1.has(k.1, k.2)).map(|x| x.2).filter(|x| !seen.contains(x)));
                    // Quien depende de una matriz depende de todas sus celdas.
                    if let Some((h, w)) = self.sheets[k.0 as usize].anchors.get(&(k.1, k.2)) { if (*h as u64) * (*w as u64) < 100_000 { for i in 0..*h { for j in 0..*w { queue.push((k.0, k.1 + i, k.2 + j)); } } } }
                }
            }
            if dirty.is_empty() { break; }
            let done = { let calc = Calc::new(self, &dirty); self.order(&dirty, &calc); calc.out.into_inner() };
            seeds = self.store(done);
            all = false;
            if seeds.is_empty() { break; }
        }
        self.index = Some(ix);
    }
    /// Calcula primero aquello de lo que dependen las demás, sin recursión.
    fn order(&self, dirty: &Set<Key>, calc: &Calc) {
        let mut by_col: Map<At, Vec<u32>> = Map::default();
        for k in dirty { by_col.entry((k.0, k.2)).or_default().push(k.1); }
        by_col.values_mut().for_each(|v| v.sort_unstable());
        let mut state: Map<Key, bool> = Map::default();
        let mut keys: Vec<Key> = dirty.iter().copied().collect();
        keys.sort_unstable();
        for first in keys {
            if state.contains_key(&first) { continue; }
            let mut stack = vec![(first, None::<Vec<Key>>)];
            while let Some((k, wait)) = stack.last_mut() {
                let k = *k;
                if wait.is_none() {
                    if state.contains_key(&k) { stack.pop(); continue; }
                    state.insert(k, false);
                    let f = self.sheets[k.0 as usize].cells[&(k.1, k.2)].formula.as_ref().unwrap();
                    let mut need = Vec::new();
                    for (s, a) in self.areas(k.0 as usize, f, &mut false) {
                        let cols: Vec<u32> = if a.c1 - a.c0 < 64 { (a.c0..=a.c1).collect() } else { by_col.keys().filter(|x| x.0 == s && (a.c0..=a.c1).contains(&x.1)).map(|x| x.1).collect() };
                        for c in cols { if let Some(rows) = by_col.get(&(s, c)) { let i = rows.partition_point(|r| *r < a.r0); need.extend(rows[i..].iter().take_while(|r| **r <= a.r1).map(|r| (s, *r, c)).filter(|x| state.get(x) != Some(&true))); } }
                    }
                    *wait = Some(need);
                }
                match wait.as_mut().unwrap().pop() {
                    Some(n) => match state.get(&n) {
                        None => stack.push((n, None)),
                        Some(false) => { calc.out.borrow_mut().insert(n, Out::Done(Value::Err(crate::value::E::Cycle), None)); }
                        Some(true) => {}
                    },
                    None => { calc.ensure(k); state.insert(k, true); stack.pop(); }
                }
            }
        }
    }
    /// Guarda los resultados. Devuelve las celdas ocupadas o liberadas por matrices.
    fn store(&mut self, done: Map<Key, Out>) -> Vec<Key> {
        let mut changed = Vec::new();
        let mut done: Vec<_> = done.into_iter().collect();
        done.sort_unstable_by_key(|d| d.0);
        for ((s, r, c), out) in done {
            let Out::Done(v, a) = out else { continue };
            let sh = &mut self.sheets[s as usize];
            if v == Value::Err(crate::value::E::Spill) { sh.blocked.insert((r, c)); } else { sh.blocked.remove(&(r, c)); }
            if let Some(cell) = sh.cells.get_mut(&(r, c)) { cell.value = v; }
            if a.is_none() && !sh.anchors.contains_key(&(r, c)) { continue; }
            let old = clear_spill(sh, (r, c));
            let mut old: Map<At, Value> = old.into_iter().map(|a| (a, Value::Empty)).zip(std::iter::repeat(())).map(|(x, _)| x).collect();
            if let Some(a) = a {
                sh.anchors.insert((r, c), (a.rows as u32, a.cols as u32));
                sh.grow(r + a.rows as u32 - 1, c + a.cols as u32 - 1);
                for i in 0..a.rows as u32 { for j in 0..a.cols as u32 { if i + j > 0 {
                    let at = (r + i, c + j);
                    if old.remove(&at).is_none() { changed.push((s, at.0, at.1)); }
                    let v = a.at(i as usize, j as usize);
                    sh.spill.insert(at, ((r, c), if v.is_empty() { Value::Num(0.0) } else { v.clone() }));
                } } }
            }
            changed.extend(old.keys().map(|a| (s, a.0, a.1)));
        }
        changed
    }

    // ── Estructura ───────────────────────────────────────────
    /// Inserta (`n > 0`) o elimina (`n < 0`) filas o columnas desde `at`.
    pub fn shift_lines(&mut self, s: usize, rows: bool, at: u32, n: i64) -> Result<(), String> {
        let max = if rows { MAX_ROWS } else { MAX_COLS };
        let ext = self.sheets[s].extent();
        if n > 0 && (if rows { ext.0 } else { ext.1 }) as i64 + n > max as i64 { return Err("No caben más filas o columnas".into()); }
        self.snapshot();
        let mv = |x: u32| -> Option<u32> { if x < at { Some(x) } else if n > 0 { Some(x + n as u32).filter(|x| *x < max) } else if (x as i64) < at as i64 - n { None } else { Some((x as i64 + n) as u32) } };
        let span = |a: u32, b: u32| -> Option<(u32, u32)> {
            if n > 0 { return Some((mv(a)?, mv(b).unwrap_or(max - 1))); }
            let end = (at as i64 - n) as u32;
            let (a2, b2) = (if a >= at && a < end { at } else { mv(a)? }, if b >= at && b < end { at.checked_sub(1)? } else { mv(b)? });
            (a2 <= b2).then_some((a2, b2))
        };
        let rect = |q: &Rect| if rows { span(q.0, q.2).map(|(a, b)| Rect(a, q.1, b, q.3)) } else { span(q.1, q.3).map(|(a, b)| Rect(q.0, a, q.2, b)) };
        let area = |a: &Area| {
            use formula::Kind::*;
            if (rows && a.kind == Cols) || (!rows && a.kind == Rows) { return Some(*a); }
            let (x, y) = if rows { span(a.r0, a.r1)? } else { span(a.c0, a.c1)? };
            Some(if rows { Area { r0: x, r1: y, ..*a } } else { Area { c0: x, c1: y, ..*a } })
        };
        let name = self.sheets[s].meta.name.clone();
        self.rewrite(|i, sheet, a| { if sheet.as_ref().map_or(i == Some(s), |n| n.to_lowercase() == name.to_lowercase()) { area(a).map(|a| (sheet.clone(), a)) } else { Some((sheet.clone(), *a)) } });
        let sh = &mut self.sheets[s];
        let before: Map<u32, u32> = if n > 0 && at > 0 { sh.cells.iter().filter(|(k, _)| (if rows { k.0 } else { k.1 }) == at - 1).map(|(k, c)| (if rows { k.1 } else { k.0 }, c.style)).collect() } else { Map::default() };
        let old = std::mem::take(&mut sh.cells);
        sh.cells = old.into_iter().filter_map(|((r, c), x)| Some((if rows { (mv(r)?, c) } else { (r, mv(c)?) }, x))).collect();
        // Lo nuevo toma el formato de lo anterior.
        for (o, st) in before { if st != 0 { for i in 0..n.min(1000) as u32 { sh.cells.insert(if rows { (at + i, o) } else { (o, at + i) }, Cell { style: st, ..Cell::default() }); } } }
        let m = &mut sh.meta;
        let lines = if rows { &mut m.rows } else { &mut m.cols };
        *lines = std::mem::take(lines).into_iter().filter_map(|(k, l)| Some((mv(k)?, l))).collect();
        m.merges = m.merges.iter().filter_map(rect).filter(|q| q.0 != q.2 || q.1 != q.3).collect();
        if let Some(f) = &mut m.filter {
            let c0 = f.range.1;
            match rect(&f.range) { Some(q) => { if !rows { f.allow = std::mem::take(&mut f.allow).into_iter().filter_map(|(k, v)| Some((mv(c0 + k)? - q.1, v))).collect(); } f.range = q; } None => m.filter = None }
        }
        for r in &mut m.rules { r.ranges = r.ranges.iter().filter_map(rect).collect(); }
        m.rules.retain(|r| !r.ranges.is_empty());
        for v in &mut m.valid { v.ranges = v.ranges.iter().filter_map(rect).collect(); }
        m.valid.retain(|v| !v.ranges.is_empty());
        let fz = if rows { &mut m.freeze.0 } else { &mut m.freeze.1 };
        if at < *fz { *fz = (*fz as i64 + n).max(at as i64) as u32; }
        sh.used = (0, 0);
        let keys: Vec<At> = sh.cells.keys().copied().collect();
        for k in keys { sh.grow(k.0, k.1); }
        Ok(())
    }
    /// Reescribe las referencias de fórmulas, nombres y gráficos. El primer dato es la hoja de la fórmula.
    pub fn rewrite(&mut self, mut f: impl FnMut(Option<usize>, &Option<String>, &Area) -> Option<(Option<String>, Area)>) {
        for (i, sh) in self.sheets.iter_mut().enumerate() {
            for c in sh.cells.values_mut() {
                if let Some(x) = &c.formula { let src = formula::map_refs(&x.src, |s, a| f(Some(i), s, a)); if src != x.src { c.formula = Some(Rc::new(if x.node.is_none() { Formula::frozen(src) } else { Formula::new(src) })); } }
            }
            for ch in &mut sh.meta.charts {
                ch.labels = formula::map_refs(&ch.labels, |s, a| f(Some(i), s, a));
                for q in &mut ch.series { q.values = formula::map_refs(&q.values, |s, a| f(Some(i), s, a)); if let Some(n) = q.name.strip_prefix('=') { q.name = format!("={}", formula::map_refs(n, |s, a| f(Some(i), s, a))); } }
            }
            for v in &mut sh.meta.valid { if let Some(l) = v.list.strip_prefix('=') { v.list = format!("={}", formula::map_refs(l, |s, a| f(Some(i), s, a))); } }
        }
        for n in &mut self.names { let src = formula::map_refs(&n.src, |s, a| f(None, s, a)); if src != n.src { *n = Name::new(n.name.clone(), src); } }
    }
    pub fn check_sheet_name(&self, name: &str, except: Option<usize>) -> Result<(), String> {
        if name.is_empty() || name.chars().count() > 31 || name.contains(['\\', '/', '?', '*', '[', ']', ':']) || name.starts_with('\'') || name.ends_with('\'') { return Err("El nombre debe tener de 1 a 31 caracteres, sin \\ / ? * [ ] :".into()); }
        if self.sheet_named(name).is_some_and(|i| Some(i) != except) { return Err("Ya hay una hoja con ese nombre".into()); }
        Ok(())
    }
    pub fn rename_sheet(&mut self, s: usize, name: &str) -> Result<(), String> {
        self.check_sheet_name(name, Some(s))?;
        let old = self.sheets[s].meta.name.to_lowercase();
        self.snapshot();
        self.rewrite(|_, sheet, a| Some((sheet.as_ref().map(|n| if n.to_lowercase() == old { name.to_string() } else { n.clone() }), *a)));
        self.sheets[s].meta.name = name.into();
        Ok(())
    }
    pub fn free_name(&self, base: &str) -> String { (1..).map(|i| format!("{base}{i}")).find(|n| self.sheet_named(n).is_none()).unwrap() }
    pub fn remove_sheet(&mut self, s: usize) -> Result<(), String> {
        if self.sheets.iter().enumerate().filter(|(i, x)| *i != s && !x.meta.hidden).count() == 0 { return Err("Tiene que quedar al menos una hoja visible".into()); }
        self.snapshot();
        let name = self.sheets[s].meta.name.to_lowercase();
        self.rewrite(|_, sheet, a| if sheet.as_ref().is_some_and(|n| n.to_lowercase() == name) { None } else { Some((sheet.clone(), *a)) });
        self.sheets.remove(s);
        if self.active > s || self.active >= self.sheets.len() { self.active = self.active.saturating_sub(1); }
        Ok(())
    }
    pub fn set_line(&mut self, s: usize, rows: bool, from: u32, to: u32, f: impl Fn(&mut Line)) {
        let m = self.meta(s);
        let lines = if rows { &mut m.rows } else { &mut m.cols };
        for i in from..=to { let l = lines.entry(i).or_default(); f(l); if l.plain() { lines.remove(&i); } }
    }
    pub fn merged(&self, s: usize, r: u32, c: u32) -> Option<Rect> { self.sheets[s].meta.merges.iter().find(|m| m.has(r, c)).copied() }
    pub fn splits_merge(&self, s: usize, q: &Rect) -> bool { self.sheets[s].meta.merges.iter().any(|m| m.meets(q) && !m.within(q)) }
}
fn clear_spill(sh: &mut Sheet, at: At) -> Vec<At> {
    let Some((h, w)) = sh.anchors.remove(&at) else { return vec![] };
    let mut out = Vec::new();
    for i in 0..h { for j in 0..w { let k = (at.0 + i, at.1 + j); if k != at && sh.spill.get(&k).is_some_and(|s| s.0 == at) { sh.spill.remove(&k); out.push(k); } } }
    out
}
