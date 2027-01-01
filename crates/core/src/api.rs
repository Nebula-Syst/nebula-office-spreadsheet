//! Órdenes de la interfaz: JSON que entra, JSON que sale.

use crate::{
    book::{At, Book, Cell, Chart, Filter, Formula, Line, Rect, Rule, Series, Sheet, Style, Valid},
    eval::{Calc, Ctx},
    formula::{self, Area, Tok, MAX_COLS, MAX_ROWS},
    functions, input, locale, numfmt,
    value::{compare, general_en, num, Value},
    xlsx,
};
use serde::Deserialize;
use serde_json::{json, Value as J};
use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, rc::Rc};

/// Celdas que una sola orden puede tocar una a una.
const MAX_TOUCH: u64 = 2_000_000;
type Res<T> = Result<T, String>;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Cmd {
    Batch { list: Vec<Cmd> },
    Enter { s: usize, at: At, text: String, #[serde(default)] fill: Vec<Rect>, #[serde(default)] force: bool },
    Clear { s: usize, rects: Vec<Rect>, what: String },
    Style { s: usize, rects: Vec<Rect>, set: serde_json::Map<String, J> },
    Decimals { s: usize, rects: Vec<Rect>, up: bool },
    Border { s: usize, rects: Vec<Rect>, sides: String, line: String },
    Insert { s: usize, rows: bool, at: u32, n: u32 },
    Delete { s: usize, rows: bool, at: u32, n: u32 },
    Size { s: usize, rows: bool, spans: Vec<(u32, u32)>, size: Option<f64> },
    Sizes { s: usize, rows: bool, sizes: Vec<(u32, f64)> },
    Hide { s: usize, rows: bool, spans: Vec<(u32, u32)>, on: bool },
    Merge { s: usize, rect: Rect, on: bool },
    Freeze { s: usize, rows: u32, cols: u32 },
    Grid { s: usize, on: bool },
    TabColor { s: usize, color: String },
    Sort { s: usize, rect: Rect, keys: Vec<(u32, bool)>, header: Option<bool> },
    Filter { s: usize, rect: Option<Rect> },
    FilterSet { s: usize, col: u32, allow: Option<Vec<String>> },
    Fill { s: usize, from: Rect, to: Rect, #[serde(default)] copy: bool },
    Paste { s: usize, at: Rect, mode: String },
    PasteText { s: usize, at: At, text: String },
    SheetAdd { at: usize },
    SheetRemove { s: usize },
    SheetRename { s: usize, name: String },
    SheetCopy { s: usize },
    SheetMove { s: usize, to: usize },
    SheetHide { s: usize, on: bool },
    NameSet { #[serde(default)] old: String, name: String, src: String },
    NameRemove { name: String },
    ChartAdd { s: usize, rect: Rect, kind: String, x: f64, y: f64 },
    ChartSet { s: usize, id: u32, set: serde_json::Map<String, J> },
    ChartRemove { s: usize, id: u32 },
    RuleSet { s: usize, i: Option<usize>, rule: Rule },
    RuleRemove { s: usize, i: usize },
    RuleClear { s: usize, rects: Vec<Rect> },
    ValidSet { s: usize, rects: Vec<Rect>, list: String },
    Replace { s: Option<usize>, find: String, with: String, #[serde(default)] case: bool, #[serde(default)] whole: bool, at: Option<At> },
}
#[derive(Deserialize)]
#[serde(tag = "q", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Query {
    Info,
    View { s: usize, rects: Vec<Rect> },
    Styles { from: usize },
    Cell { s: usize, at: At },
    Stats { s: usize, rects: Vec<Rect> },
    Find { s: Option<usize>, find: String, #[serde(default)] case: bool, #[serde(default)] whole: bool },
    Jump { s: usize, at: At, dr: i32, dc: i32 },
    Region { s: usize, at: At, #[serde(default)] table: bool },
    FilterValues { s: usize, col: u32 },
    Charts { s: usize },
    Longest { s: usize, cols: Vec<u32> },
    Autosum { s: usize, rect: Rect },
    Copy { s: usize, rect: Rect, #[serde(default)] cut: bool },
    Csv { s: usize },
    Table { s: usize },
    Refs { s: usize, text: String },
    Sample { code: String, n: f64, #[serde(default)] local: bool },
}

struct Clip { doc: u32, sheet: u32, rect: Rect, cells: Vec<(u32, u32, Cell, Style)>, merges: Vec<Rect>, cut: bool, version: u32 }
#[derive(Default)]
struct Doc { book: Book, stats: Option<(u32, usize, Rc<Vec<Stat>>)> }
#[derive(Default)]
struct State { docs: HashMap<u32, Doc>, clip: Option<Clip> }
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

/// Una llamada: `{doc, now, …}` con `cmd`, `q` o `op`.
pub fn call(text: &str) -> String {
    let out = (|| -> Res<J> {
        let v: J = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if let Some(n) = v["now"].as_f64() { locale::set_now(n); locale::seed((n * 1e9) as u64); }
        if let Some(l) = v["es"].as_bool() { locale::set_es(l); }
        let id = v["doc"].as_u64().unwrap_or(0) as u32;
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let State { docs, clip } = &mut *s;
            match v["op"].as_str() {
                Some("new") => { docs.insert(id, Doc::default()); return Ok(json!({})); }
                Some("close") => { docs.remove(&id); return Ok(json!({})); }
                Some("functions") => return Ok(function_list()),
                _ => {}
            }
            let doc = docs.get_mut(&id).ok_or("El libro no está abierto")?;
            match v["op"].as_str() {
                Some("undo") => { let s = shape(&doc.book); doc.book.undo(); return Ok(changed(&doc.book, s)); }
                Some("redo") => { let s = shape(&doc.book); doc.book.redo(); return Ok(changed(&doc.book, s)); }
                Some("active") => { doc.book.active = (v["s"].as_u64().unwrap_or(0) as usize).min(doc.book.sheets.len() - 1); return Ok(json!({})); }
                Some("tick") => { doc.book.recalc(); doc.stats = None; return Ok(json!({})); }
                _ => {}
            }
            if v.get("q").is_some() { return query(doc, id, clip, serde_json::from_value(v).map_err(|e| e.to_string())?); }
            let v_join = v["join"].as_bool().unwrap_or(false);
            let cmd: Cmd = serde_json::from_value(v).map_err(|e| e.to_string())?;
            let join = v_join;
            let before = shape(&doc.book);
            match run(&mut doc.book, id, clip, cmd) {
                Ok(extra) => { doc.book.commit(); if join { doc.book.join(); } let mut c = changed(&doc.book, before); if !extra.is_null() { c["result"] = extra; } Ok(c) }
                Err(e) => { doc.book.rollback(); Err(e) }
            }
        })
    })();
    match out { Ok(v) => v.to_string(), Err(e) => json!({ "error": e }).to_string() }
}
fn shape(b: &Book) -> usize { b.sheets.len() }
fn changed(b: &Book, before: usize) -> J { json!({ "version": b.version, "sheets": b.sheets.len() != before, "active": b.active }) }
/// Abre un archivo. `kind`: «xlsx» o «csv».
pub fn open(id: u32, bytes: &[u8], kind: &str, name: &str) -> String {
    let book = if kind == "xlsx" { xlsx::read(bytes) } else { Ok(from_csv(bytes, name)) };
    match book {
        Ok(b) => { let lost = b.lost.clone(); STATE.with(|s| s.borrow_mut().docs.insert(id, Doc { book: b, stats: None })); json!({ "lost": lost }).to_string() }
        Err(e) => json!({ "error": e }).to_string(),
    }
}
pub fn save(id: u32) -> Res<Vec<u8>> { STATE.with(|s| xlsx::write(&s.borrow().docs.get(&id).ok_or("El libro no está abierto")?.book)) }

fn size(q: &Rect) -> u64 { (q.2 - q.0 + 1) as u64 * (q.3 - q.1 + 1) as u64 }
fn sheet(b: &Book, s: usize) -> Res<&Sheet> { b.sheets.get(s).ok_or_else(|| "Esa hoja ya no existe".into()) }
fn valid_rects(v: &[Rect]) -> Res<()> { if v.iter().all(|q| q.0 <= q.2 && q.1 <= q.3 && q.2 < MAX_ROWS && q.3 < MAX_COLS) { Ok(()) } else { Err("La selección no es válida".into()) } }
fn full_cols(q: &Rect) -> bool { q.0 == 0 && q.2 == MAX_ROWS - 1 }
fn full_rows(q: &Rect) -> bool { q.1 == 0 && q.3 == MAX_COLS - 1 }
/// Celdas existentes dentro de los rangos, en orden.
fn present(b: &Book, s: usize, rects: &[Rect]) -> Vec<At> {
    let sh = &b.sheets[s];
    let total: u64 = rects.iter().map(size).sum();
    let mut v: Vec<At> = if total < sh.cells.len() as u64 { rects.iter().flat_map(|q| (q.0..=q.2).flat_map(move |r| (q.1..=q.3).map(move |c| (r, c)))).filter(|k| sh.cells.contains_key(k)).collect() }
        else { sh.cells.keys().filter(|k| rects.iter().any(|q| q.has(k.0, k.1))).copied().collect() };
    v.sort_unstable();
    v.dedup();
    v
}
/// Cambia el estilo de todas las celdas; en filas y columnas enteras, también el de la línea.
fn restyle(b: &mut Book, s: usize, rects: &[Rect], f: impl Fn(&Style, u32, u32) -> Style) -> Res<()> {
    valid_rects(rects)?;
    let mut done: HashMap<u32, u32> = HashMap::new();
    for q in rects {
        if full_cols(q) || full_rows(q) {
            let rows = !full_cols(q);
            let (a, z) = if rows { (q.0, q.2) } else { (q.1, q.3) };
            if z - a > 20_000 { return Err("Son demasiadas filas a la vez".into()); }
            for i in a..=z {
                let old = { let m = &b.sheets[s].meta; if rows { m.rows.get(&i) } else { m.cols.get(&i) }.map_or(0, |l| l.style) };
                let st = f(&b.styles[old as usize].clone(), 0, 0);
                let id = b.style_id(st);
                b.set_line(s, rows, i, i, |l| l.style = id);
            }
            for at in present(b, s, &[*q]) { let cell = b.sheets[s].cells[&at].clone(); let st = f(&b.styles[cell.style as usize].clone(), at.0, at.1); let id = b.style_id(st); b.put(s, at, Some(Cell { style: id, ..cell })); }
            continue;
        }
        if size(q) > MAX_TOUCH { return Err("La selección es demasiado grande".into()); }
        for r in q.0..=q.2 { for c in q.1..=q.3 {
            let old = b.sheets[s].style_at(r, c);
            let st = f(&b.styles[old as usize], r, c);
            // La mayoría de celdas comparten estilo.
            let id = if size(q) > 64 && st == f(&b.styles[old as usize], q.0, q.1) { match done.get(&old) { Some(i) => *i, None => { let i = b.style_id(st); done.insert(old, i); i } } } else { b.style_id(st) };
            if id == old { continue; }
            let cell = b.sheets[s].cells.get(&(r, c)).cloned().unwrap_or_default();
            b.put(s, (r, c), Some(Cell { style: id, ..cell }));
        } }
        done.clear();
    }
    Ok(())
}
fn blank_out(b: &mut Book, s: usize, rects: &[Rect], what: &str) -> Res<()> {
    valid_rects(rects)?;
    let at = present(b, s, rects);
    // Borrar parte de una matriz desbordada no tiene efecto: se avisa.
    if what != "format" && at.iter().all(|k| b.sheets[s].cells[k].blank()) && rects.len() == 1 && size(&rects[0]) == 1 {
        if let Some((from, _)) = b.sheets[s].spill.get(&(rects[0].0, rects[0].1)) { return Err(format!("Este valor viene de la fórmula de {}", Area::cell(from.0, from.1).text())); }
    }
    for k in at {
        let c = b.sheets[s].cells[&k].clone();
        b.put(s, k, match what { "all" => None, "format" => Some(Cell { style: 0, ..c }), _ => Some(Cell { value: Value::Empty, formula: None, style: c.style }) });
    }
    if what != "values" {
        for q in rects { if full_cols(q) || full_rows(q) { let rows = !full_cols(q); let (a, z) = if rows { (q.0, q.2) } else { (q.1, q.3) }; let keys: Vec<u32> = { let m = &b.sheets[s].meta; if rows { &m.rows } else { &m.cols } }.range(a..=z).map(|x| *x.0).collect(); for i in keys { b.set_line(s, rows, i, i, |l| l.style = 0); } } }
        let hit = |q: &Rect| rects.iter().any(|x| x.meets(q));
        if b.sheets[s].meta.merges.iter().any(hit) { b.meta(s).merges.retain(|m| !hit(m)); }
    }
    Ok(())
}
fn arg_in(t: &str) -> Res<String> {
    let t = t.trim();
    if t.is_empty() { return Err("Falta un valor".into()); }
    if let Some(f) = t.strip_prefix('=') { let f = formula::from_local(f)?; formula::parse(&f)?; return Ok(f); }
    Ok(match input::parse(t).0 { Value::Num(n) => general_en(n), Value::Bool(b) => if b { "TRUE" } else { "FALSE" }.into(), _ => format!("\"{}\"", t.replace('"', "\"\"")) })
}
fn arg_out(f: &str) -> String {
    if f.is_empty() { return String::new(); }
    if let Ok(t) = formula::lex(f, false) { if let [one] = &t[..] { match &one.tok { Tok::Str(s) => return s.clone(), Tok::Num(_) | Tok::Bool(_) => return formula::to_local(f), _ => {} } } }
    format!("={}", formula::to_local(f))
}
fn merge_json<T: serde::Serialize + serde::de::DeserializeOwned>(old: &T, set: &serde_json::Map<String, J>) -> Res<T> {
    let mut v = serde_json::to_value(old).map_err(|e| e.to_string())?;
    for (k, x) in set { v[k] = x.clone(); }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

fn run(b: &mut Book, id: u32, clip: &mut Option<Clip>, cmd: Cmd) -> Res<J> {
    use Cmd::*;
    if let Enter { s, .. } | Clear { s, .. } | Style { s, .. } | Decimals { s, .. } | Border { s, .. } | Insert { s, .. } | Delete { s, .. } | Size { s, .. } | Sizes { s, .. } | Hide { s, .. } | Merge { s, .. } | Freeze { s, .. } | Grid { s, .. } | TabColor { s, .. } | Sort { s, .. } | Filter { s, .. } | FilterSet { s, .. } | Fill { s, .. } | Paste { s, .. } | PasteText { s, .. } | SheetRemove { s } | SheetRename { s, .. } | SheetCopy { s } | SheetMove { s, .. } | SheetHide { s, .. } | ChartAdd { s, .. } | ChartSet { s, .. } | ChartRemove { s, .. } | RuleSet { s, .. } | RuleRemove { s, .. } | RuleClear { s, .. } | ValidSet { s, .. } = &cmd { sheet(b, *s)?; }
    match cmd {
        Batch { list } => { let mut last = J::Null; for c in list { last = run(b, id, clip, c)?; } return Ok(last); }
        Enter { s, at, text, fill, force } => {
            valid_rects(&[Rect(at.0, at.1, at.0, at.1)])?;
            valid_rects(&fill)?;
            if !force && !text.is_empty() && !text.starts_with('=') {
                if let Some(l) = allowed(b, s, at) { if !l.iter().any(|x| x.to_lowercase() == text.trim().to_lowercase()) { return Err(format!("«{text}» no está en la lista de esta celda")); } }
            }
            b.enter(s, at, &text)?;
            if fill.iter().map(size).sum::<u64>() > MAX_TOUCH { return Err("La selección es demasiado grande".into()); }
            let src = b.sheets[s].cells.get(&at).cloned().unwrap_or_default();
            for q in fill { for r in q.0..=q.2 { for c in q.1..=q.3 { if (r, c) != at && !covered(b, s, r, c) { let style = b.sheets[s].style_at(r, c); b.put(s, (r, c), Some(Cell { formula: moved(&src, r as i64 - at.0 as i64, c as i64 - at.1 as i64), value: src.value.clone(), style: if style == 0 { src.style } else { style } })); } } } }
        }
        Clear { s, rects, what } => blank_out(b, s, &rects, &what)?,
        Style { s, rects, set } => {
            let mut set = set;
            if let Some(J::String(c)) = set.remove("numLocal") { set.insert("num".into(), J::String(numfmt::code_from_local(&c))); }
            // Se comprueba una vez y luego se aplica campo a campo.
            merge_json(&crate::book::Style::default(), &set)?;
            let cache: RefCell<HashMap<crate::book::Style, crate::book::Style>> = RefCell::default();
            restyle(b, s, &rects, |st, _, _| cache.borrow_mut().entry(st.clone()).or_insert_with(|| merge_json(st, &set).unwrap_or_default()).clone())?;
        }
        Decimals { s, rects, up } => {
            let first = rects.first().ok_or("No hay nada seleccionado")?;
            let sample = b.sheets[s].value(first.0, first.1).to_num().unwrap_or(0.0);
            restyle(b, s, &rects, |st, _, _| crate::book::Style { num: numfmt::step_decimals(&st.num, up, sample), ..st.clone() })?;
        }
        Border { s, rects, sides, line } => {
            for q in &rects { if !full_cols(q) && !full_rows(q) { continue; } if sides != "all" && sides != "none" { return Err("En filas o columnas enteras solo se pueden poner todos los bordes o quitarlos".into()); } }
            for q in &rects {
                restyle(b, s, &[*q], |st, r, c| {
                    let mut st = st.clone();
                    let edge = [r == q.0, c == q.3, r == q.2, c == q.1];
                    for i in 0..4 {
                        let on = match sides.as_str() { "all" => true, "outer" => edge[i], "inner" => !edge[i], "top" => i == 0 && edge[0], "right" => i == 1 && edge[1], "bottom" => i == 2 && edge[2], "left" => i == 3 && edge[3], "none" => { st.border[i].clear(); false } _ => false };
                        if on { st.border[i] = line.clone(); }
                    }
                    st
                })?;
                // El borde compartido con la celda vecina se quita también en ella.
                if sides == "none" && !full_cols(q) && !full_rows(q) {
                    for (z, i) in [((q.0 > 0).then(|| Rect(q.0 - 1, q.1, q.0 - 1, q.3)), 2), ((q.2 + 1 < MAX_ROWS).then(|| Rect(q.2 + 1, q.1, q.2 + 1, q.3)), 0), ((q.1 > 0).then(|| Rect(q.0, q.1 - 1, q.2, q.1 - 1)), 1), ((q.3 + 1 < MAX_COLS).then(|| Rect(q.0, q.3 + 1, q.2, q.3 + 1)), 3)] {
                        if let Some(z) = z { for at in present(b, s, &[z]) { let cell = b.sheets[s].cells[&at].clone(); let mut st = b.styles[cell.style as usize].clone(); if !st.border[i].is_empty() { st.border[i].clear(); let id = b.style_id(st); b.put(s, at, Some(Cell { style: id, ..cell })); } } }
                    }
                }
            }
        }
        Insert { s, rows, at, n } => b.shift_lines(s, rows, at, n.max(1) as i64)?,
        Delete { s, rows, at, n } => b.shift_lines(s, rows, at, -(n.max(1) as i64))?,
        Size { s, rows, spans, size } => for (a, z) in spans { lines_ok(rows, a, z)?; b.set_line(s, rows, a, z, |l| l.size = size.map(|x| x.clamp(2.0, 2000.0))); },
        Sizes { s, rows, sizes } => for (i, x) in sizes { lines_ok(rows, i, i)?; b.set_line(s, rows, i, i, |l| l.size = Some(x.clamp(2.0, 2000.0))); },
        Hide { s, rows, spans, on } => for (a, z) in spans { lines_ok(rows, a, z)?; b.set_line(s, rows, a, z, |l| { l.hidden = on; if !on { l.filtered = false; if l.size.is_some_and(|x| x < 3.0) { l.size = None; } } }); },
        Merge { s, rect, on } => {
            valid_rects(&[rect])?;
            if !on { b.meta(s).merges.retain(|m| !m.meets(&rect)); }
            else {
                if size(&rect) < 2 { return Err("Selecciona varias celdas para combinarlas".into()); }
                if size(&rect) > 100_000 { return Err("La selección es demasiado grande".into()); }
                if b.splits_merge(s, &rect) { return Err("La selección corta otra celda combinada".into()); }
                b.meta(s).merges.retain(|m| !m.meets(&rect));
                b.meta(s).merges.push(rect);
                // Se queda el primer valor; los demás se pierden, como en Excel.
                let at = present(b, s, &[rect]);
                let keep = at.iter().find(|k| !b.sheets[s].cells[k].blank()).copied();
                if let Some(k) = keep { if k != (rect.0, rect.1) { let c = b.sheets[s].cells[&k].clone(); b.put(s, (rect.0, rect.1), Some(c)); } }
                for k in at { if k != (rect.0, rect.1) { let st = b.sheets[s].cells[&k].style; b.put(s, k, Some(Cell { style: st, ..Cell::default() })); } }
            }
        }
        Freeze { s, rows, cols } => b.meta(s).freeze = (rows.min(200), cols.min(50)),
        Grid { s, on } => b.meta(s).grid = on,
        TabColor { s, color } => b.meta(s).color = color,
        Sort { s, rect, keys, header } => sort(b, s, rect, &keys, header)?,
        Filter { s, rect } => {
            let old = b.sheets[s].meta.filter.clone();
            if old.is_some() { unfilter(b, s); b.meta(s).filter = None; }
            if let Some(q) = rect {
                valid_rects(&[q])?;
                let q = if size(&q) == 1 { region(&b.sheets[s], (q.0, q.1)) } else { q };
                let e = b.sheets[s].extent();
                let q = Rect(q.0, q.1, q.2.min(e.0.max(q.0 + 1) - 1), q.3.min(e.1.max(q.1 + 1) - 1));
                if q.0 == q.2 { return Err("Hace falta una fila de títulos y al menos una de datos".into()); }
                b.meta(s).filter = Some(crate::book::Filter { range: q, allow: BTreeMap::new() });
            }
        }
        FilterSet { s, col, allow } => {
            let mut f = b.sheets[s].meta.filter.clone().ok_or("La hoja no tiene filtro")?;
            match allow { Some(a) => { f.allow.insert(col, a); } None => { f.allow.remove(&col); } }
            // Las filas añadidas debajo entran en el filtro.
            while f.range.2 + 1 < b.sheets[s].used.0 && !total_row(&b.sheets[s], &f.range, f.range.2 + 1) && (f.range.1..=f.range.3).any(|c| !b.sheets[s].value(f.range.2 + 1, c).is_empty()) { f.range.2 += 1; }
            unfilter(b, s);
            let hide: Vec<u32> = (f.range.0 + 1..=f.range.2).filter(|r| !passes(b, s, &f, *r, None)).collect();
            b.meta(s).filter = Some(f);
            for r in hide { b.set_line(s, true, r, r, |l| l.filtered = true); }
            b.touch_all();
        }
        Fill { s, from, to, copy } => { valid_rects(&[from, to])?; if size(&to) > MAX_TOUCH { return Err("La selección es demasiado grande".into()); } fill_series(b, s, from, to, copy)? }
        Paste { s, at, mode } => return paste(b, id, clip, s, at, &mode),
        PasteText { s, at, text } => {
            let rows = split_text(&text, '\t');
            let w = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
            if at.0 as u64 + rows.len() as u64 > MAX_ROWS as u64 || at.1 + w > MAX_COLS { return Err("No cabe en la hoja desde esa celda".into()); }
            let n = rows.len() as u32;
            for (i, row) in rows.into_iter().enumerate() { for (j, t) in row.into_iter().enumerate() {
                let k = (at.0 + i as u32, at.1 + j as u32);
                if b.enter(s, k, &t).is_err() { b.enter(s, k, &format!("'{t}"))?; }
            } }
            return Ok(json!([at.0, at.1, at.0 + n.max(1) - 1, at.1 + w.max(1) - 1]));
        }
        SheetAdd { at } => {
            if b.sheets.len() >= 255 { return Err("No caben más hojas".into()); }
            b.snapshot();
            let name = b.free_name(if locale::is_es() { "Hoja" } else { "Sheet" });
            let at = at.min(b.sheets.len());
            let sh = Sheet::new(next_id(b), &name);
            b.sheets.insert(at, sh);
            b.active = at;
        }
        SheetRemove { s } => b.remove_sheet(s)?,
        SheetRename { s, name } => b.rename_sheet(s, name.trim())?,
        SheetCopy { s } => {
            b.snapshot();
            let mut sh = b.sheets[s].clone();
            let name: String = format!("{} (2)", sh.meta.name.chars().take(26).collect::<String>());
            sh.meta.name = if b.sheet_named(&name).is_some() { b.free_name(&format!("{} ", sh.meta.name.chars().take(26).collect::<String>())) } else { name };
            sh.meta.id = next_id(b);
            sh.meta.hidden = false;
            // Los gráficos de la copia miran a la copia.
            let (old, new) = (b.sheets[s].meta.name.to_lowercase(), sh.meta.name.clone());
            let fix = |t: &str| formula::map_refs(t, |n, a| Some((n.as_ref().map(|n| if n.to_lowercase() == old { new.clone() } else { n.clone() }), *a)));
            for c in &mut sh.meta.charts { c.labels = fix(&c.labels); for q in &mut c.series { q.values = fix(&q.values); if let Some(n) = q.name.strip_prefix('=') { q.name = format!("={}", fix(n)); } } }
            b.sheets.insert(s + 1, sh);
            b.active = s + 1;
        }
        SheetMove { s, to } => { b.snapshot(); let sh = b.sheets.remove(s); let to = to.min(b.sheets.len()); b.sheets.insert(to, sh); b.active = to; }
        SheetHide { s, on } => {
            if on && b.sheets.iter().filter(|x| !x.meta.hidden).count() < 2 { return Err("Tiene que quedar al menos una hoja visible".into()); }
            b.meta(s).hidden = on;
            b.active = if on { (0..b.sheets.len()).filter(|i| !b.sheets[*i].meta.hidden).min_by_key(|i| i.abs_diff(s)).unwrap() } else { s };
        }
        NameSet { old, name, src } => {
            let name = name.trim().to_string();
            let fine = name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && name.chars().count() < 256;
            if !fine || !matches!(formula::lex(&name, false).as_deref(), Ok([t]) if matches!(t.tok, Tok::Name(None, _))) { return Err("El nombre empieza por una letra y solo lleva letras, números, puntos y guiones bajos. No puede parecer una celda".into()); }
            if functions::find(&name.to_uppercase()).is_some() { return Err("Ya hay una función con ese nombre".into()); }
            if name.to_lowercase() != old.to_lowercase() && b.names.iter().any(|n| n.name.to_lowercase() == name.to_lowercase()) { return Err("Ese nombre ya existe".into()); }
            let src = formula::from_local(src.trim().trim_start_matches('='))?;
            formula::parse(&src)?;
            let mut names = b.names.clone();
            let n = crate::book::Name::new(name, src);
            match names.iter_mut().find(|n| !old.is_empty() && n.name.to_lowercase() == old.to_lowercase()) { Some(x) => *x = n, None => names.push(n) }
            b.set_names(names);
        }
        NameRemove { name } => { let mut names = b.names.clone(); names.retain(|n| n.name != name); b.set_names(names); }
        ChartAdd { s, rect, kind, x, y } => {
            let mut c = infer_chart(b, s, rect)?;
            c.id = b.sheets.iter().flat_map(|s| &s.meta.charts).map(|c| c.id).max().unwrap_or(0) + 1;
            c.kind = kind;
            (c.x, c.y, c.w, c.h) = (x.max(0.0), y.max(0.0), 480.0, 300.0);
            if c.kind == "pie" || c.kind == "doughnut" { c.series.truncate(1); }
            let id = c.id;
            b.meta(s).charts.push(c);
            return Ok(json!(id));
        }
        ChartSet { s, id, set } => {
            let c = b.meta(s).charts.iter_mut().find(|c| c.id == id).ok_or("El gráfico ya no existe")?;
            let mut n: Chart = merge_json(c, &set)?;
            for t in std::iter::once(&mut n.labels).chain(n.series.iter_mut().map(|s| &mut s.values)) { *t = t.trim().trim_start_matches('=').to_string(); if !t.is_empty() && !matches!(formula::lex(t, false).as_deref(), Ok([x]) if matches!(x.tok, Tok::Ref(..))) { return Err(format!("«{t}» no es un rango, como Hoja1!A2:A9")); } }
            *c = n;
        }
        ChartRemove { s, id } => b.meta(s).charts.retain(|c| c.id != id),
        RuleSet { s, i, mut rule } => {
            valid_rects(&rule.ranges)?;
            match rule.kind.as_str() {
                "cell" => { rule.a = arg_in(&rule.a)?; rule.b = if matches!(rule.op.as_str(), "between" | "outside") { arg_in(&rule.b)? } else { String::new() }; }
                "formula" => rule.a = arg_in(&format!("={}", rule.a.trim().trim_start_matches('=')))?,
                "text" if rule.a.is_empty() => return Err("Falta el texto".into()),
                "top" => { rule.a.trim().parse::<u32>().ok().filter(|n| (1..=1000).contains(n)).ok_or("Escribe un número entre 1 y 1000")?; }
                _ => {}
            }
            let list = &mut b.meta(s).rules;
            match i.and_then(|i| list.get_mut(i)) { Some(r) => *r = rule, None => list.push(rule) }
        }
        RuleRemove { s, i } => { let l = &mut b.meta(s).rules; if i < l.len() { l.remove(i); } }
        RuleClear { s, rects } => { let l = &mut b.meta(s).rules; for r in l.iter_mut() { r.ranges = subtract(&r.ranges, &rects); } l.retain(|r| !r.ranges.is_empty()); }
        ValidSet { s, rects, list } => {
            valid_rects(&rects)?;
            let list = list.trim();
            let list = if let Some(f) = list.strip_prefix('=') { let f = formula::from_local(f)?; formula::parse(&f)?; format!("={f}") } else { split_list(list).join(",") };
            if list.len() > 255 && !list.starts_with('=') { return Err("La lista es demasiado larga: escribe los valores en celdas y usa =A1:A20".into()); }
            let l = &mut b.meta(s).valid;
            for v in l.iter_mut() { v.ranges = subtract(&v.ranges, &rects); }
            l.retain(|v| !v.ranges.is_empty());
            if !list.is_empty() { l.push(Valid { ranges: rects, list }); }
        }
        Replace { s, find, with, case, whole, at } => {
            let hits = matches(b, s, &find, case, whole);
            let mut n = 0;
            for (i, r, c) in hits {
                if at.is_some_and(|a| a != (r, c)) { continue; }
                let old = b.edit_text(i, r, c);
                if old.is_empty() { continue; }
                let new = if whole { with.clone() } else { swap_text(&old, &find, &with, case) };
                if new == old { continue; }
                b.enter(i, (r, c), &new).map_err(|e| format!("{}: {e}", Area::cell(r, c).text()))?;
                n += 1;
            }
            return Ok(json!(n));
        }
    }
    Ok(J::Null)
}
fn next_id(b: &Book) -> u32 { b.sheets.iter().map(|s| s.meta.id).max().unwrap_or(0) + 1 }
fn lines_ok(rows: bool, a: u32, z: u32) -> Res<()> { if a <= z && z < if rows { MAX_ROWS } else { MAX_COLS } && z - a <= 100_000 { Ok(()) } else { Err("Son demasiadas a la vez".into()) } }
fn covered(b: &Book, s: usize, r: u32, c: u32) -> bool { b.merged(s, r, c).is_some_and(|m| (m.0, m.1) != (r, c)) }
fn moved(c: &Cell, dr: i64, dc: i64) -> Option<Rc<Formula>> { c.formula.as_ref().map(|f| if dr == 0 && dc == 0 { f.clone() } else { let src = formula::shift(&f.src, dr, dc); Rc::new(if f.node.is_none() { Formula::frozen(src) } else { Formula::new(src) }) }) }
fn unfilter(b: &mut Book, s: usize) {
    let rows: Vec<u32> = b.sheets[s].meta.rows.iter().filter(|(_, l)| l.filtered).map(|x| *x.0).collect();
    for r in rows { b.set_line(s, true, r, r, |l| l.filtered = false); }
    b.touch_all();
}
fn shown(b: &Book, s: usize, r: u32, c: u32) -> String { let sh = &b.sheets[s]; numfmt::format(&sh.value(r, c), &b.styles[sh.style_at(r, c) as usize].num).text.trim().to_string() }
fn passes(b: &Book, s: usize, f: &Filter, r: u32, skip: Option<u32>) -> bool { f.allow.iter().all(|(c, v)| Some(*c) == skip || { let t = shown(b, s, r, f.range.1 + c).to_lowercase(); v.iter().any(|x| x.to_lowercase() == t) }) }
/// Los rangos sin la parte que tapan otros.
fn subtract(from: &[Rect], cut: &[Rect]) -> Vec<Rect> {
    let mut out = from.to_vec();
    for k in cut {
        out = out.into_iter().flat_map(|q| {
            if !q.meets(k) { return vec![q]; }
            let mut v = vec![];
            if q.0 < k.0 { v.push(Rect(q.0, q.1, k.0 - 1, q.3)); }
            if q.2 > k.2 { v.push(Rect(k.2 + 1, q.1, q.2, q.3)); }
            let (a, z) = (q.0.max(k.0), q.2.min(k.2));
            if q.1 < k.1 { v.push(Rect(a, q.1, z, k.1 - 1)); }
            if q.3 > k.3 { v.push(Rect(a, k.3 + 1, z, q.3)); }
            v
        }).collect();
    }
    out
}

fn sort(b: &mut Book, s: usize, q: Rect, keys: &[(u32, bool)], header: Option<bool>) -> Res<()> {
    valid_rects(&[q])?;
    let e = b.sheets[s].extent();
    let mut q = Rect(q.0, q.1, q.2.min(e.0.max(q.0 + 1) - 1), q.3.min(e.1.max(q.1 + 1) - 1));
    if b.sheets[s].meta.merges.iter().any(|m| m.meets(&q)) { return Err("No se puede ordenar con celdas combinadas".into()); }
    if b.sheets[s].anchors.iter().any(|(k, (h, w))| Rect(k.0, k.1, k.0 + h - 1, k.1 + w - 1).meets(&q) && (*h > 1 || *w > 1)) { return Err("No se puede ordenar un resultado que ocupa varias celdas".into()); }
    // Al elegir solo una celda, la fila de totales se queda donde está.
    if header.is_none() && q.2 > q.0 + 1 && total_row(&b.sheets[s], &q, q.2) { q.2 -= 1; }
    if header.unwrap_or_else(|| has_header(&b.sheets[s], &q)) { q.0 += 1; }
    if q.0 >= q.2 { return Ok(()); }
    let sh = &b.sheets[s];
    let mut rows: Vec<u32> = (q.0..=q.2).filter(|r| !sh.meta.row_filtered(*r)).collect();
    let spots = rows.clone();
    rows.sort_by(|x, y| keys.iter().map(|(c, desc)| functions::sort_cmp(&sh.value(*x, *c), &sh.value(*y, *c), *desc)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
    let cells: Vec<Vec<Option<Cell>>> = rows.iter().map(|r| (q.1..=q.3).map(|c| sh.cells.get(&(*r, c)).cloned()).collect()).collect();
    for ((to, from), line) in spots.iter().zip(&rows).zip(cells) {
        if to == from { continue; }
        for (c, cell) in (q.1..=q.3).zip(line) { let cell = cell.map(|x| Cell { formula: moved(&x, *to as i64 - *from as i64, 0), ..x }); b.put(s, (*to, c), cell); }
    }
    Ok(())
}
/// Fila de totales: alguna fórmula suya mira a varias filas de encima.
fn total_row(sh: &Sheet, q: &Rect, r: u32) -> bool {
    (q.1..=q.3).any(|c| sh.cells.get(&(r, c)).and_then(|x| x.formula.as_ref()).is_some_and(|f| f.deps.areas.iter().any(|(n, a)| n.is_none() && a.r1 > a.r0 && a.r0 >= q.0 && a.r1 + 1 >= r && a.r1 <= r && a.c0 <= c && c <= a.c1)))
}
/// Títulos: textos arriba y, debajo, algo que no lo es.
fn has_header(sh: &Sheet, q: &Rect) -> bool {
    let text = |r: u32, c: u32| matches!(sh.value(r, c), Value::Str(_));
    let bold = |r: u32| (q.1..=q.3).map(|c| sh.style_at(r, c)).collect::<Vec<_>>();
    q.0 < q.2 && (q.1..=q.3).all(|c| text(q.0, c) || sh.value(q.0, c).is_empty()) && (q.1..=q.3).any(|c| text(q.0, c)) && ((q.1..=q.3).any(|c| !text(q.0 + 1, c) && !sh.value(q.0 + 1, c).is_empty()) || bold(q.0) != bold(q.0 + 1))
}

fn split_num(s: &str) -> Option<(&str, u64, usize)> { let i = s.len() - s.bytes().rev().take_while(u8::is_ascii_digit).count(); if i == s.len() || s.len() - i > 15 { return None; } Some((&s[..i], s[i..].parse().ok()?, s.len() - i)) }
fn fill_series(b: &mut Book, s: usize, from: Rect, to: Rect, copy: bool) -> Res<()> {
    let down = to.1 == from.1 && to.3 == from.3;
    let (n, lanes) = if down { (from.2 - from.0 + 1, from.1..=from.3) } else { (from.3 - from.1 + 1, from.0..=from.2) };
    let at = |lane: u32, i: i64| if down { ((from.0 as i64 + i) as u32, lane) } else { (lane, (from.1 as i64 + i) as u32) };
    let (lo, hi) = if down { (to.0 as i64 - from.0 as i64, to.2 as i64 - from.0 as i64) } else { (to.1 as i64 - from.1 as i64, to.3 as i64 - from.1 as i64) };
    for lane in lanes {
        let src: Vec<Cell> = (0..n).map(|i| { let k = at(lane, i as i64); b.sheets[s].cells.get(&k).cloned().unwrap_or_else(|| Cell { style: b.sheets[s].style_at(k.0, k.1), ..Cell::default() }) }).collect();
        let plain: Vec<Option<f64>> = src.iter().map(|c| match c.value { Value::Num(n) if c.formula.is_none() => Some(n), _ => None }).collect();
        let dated = numfmt::is_date(&b.styles[src[0].style as usize].num);
        // Una recta por mínimos cuadrados: con dos valores o más, o con una fecha sola.
        let line = if copy || plain.iter().any(Option::is_none) { None } else if n == 1 { (dated && plain[0].unwrap().fract() == 0.0).then(|| (plain[0].unwrap(), 1.0)) } else {
            let y: Vec<f64> = plain.iter().map(|x| x.unwrap()).collect();
            let (mx, my) = ((n - 1) as f64 / 2.0, y.iter().sum::<f64>() / n as f64);
            let k = y.iter().enumerate().map(|(i, v)| (i as f64 - mx) * (v - my)).sum::<f64>() / (0..n).map(|i| (i as f64 - mx).powi(2)).sum::<f64>();
            Some((my - k * mx, k))
        };
        for i in (lo..=hi).filter(|i| !(0..n as i64).contains(i)) {
            let k = at(lane, i);
            if covered(b, s, k.0, k.1) { continue; }
            let j = i.rem_euclid(n as i64);
            let x = &src[j as usize];
            let laps = i.div_euclid(n as i64);
            let value = match (&x.value, line) {
                (_, Some((a, m))) => num(crate::value::round_to(a + m * i as f64, 12)),
                (Value::Str(t), _) if !copy && x.formula.is_none() => next_text(t, laps, n as i64, &src, j as usize).map_or(x.value.clone(), Value::from),
                (v, _) => v.clone(),
            };
            let d = i - j;
            b.put(s, k, Some(Cell { value, formula: moved(x, if down { d } else { 0 }, if down { 0 } else { d }), style: x.style }));
        }
    }
    Ok(())
}
/// «Lunes» → «Martes», «Tarea 1» → «Tarea 2».
fn next_text(t: &str, laps: i64, n: i64, src: &[Cell], j: usize) -> Option<String> {
    let texts: Vec<&str> = src.iter().map(|c| if let Value::Str(s) = &c.value { &**s } else { "" }).collect();
    for list in [&locale::months()[..], &locale::days()[..]] {
        let find = |s: &str| list.iter().position(|m| { let (m, s) = (m.to_lowercase(), s.to_lowercase()); m == s || (s.chars().count() == 3 && m.starts_with(&s)) });
        let Some(i) = find(t) else { continue };
        let step = if n == 1 { 1 } else { let (a, z) = (find(texts[0])?, find(texts[1])?); (z as i64 - a as i64).rem_euclid(list.len() as i64) };
        let k = (i as i64 + step * n * laps).rem_euclid(list.len() as i64) as usize;
        let full = list[k];
        let mut out: String = if t.chars().count() == 3 && list[i].chars().count() != 3 { full.chars().take(3).collect() } else { full.into() };
        if t.chars().all(|c| !c.is_lowercase()) { out = out.to_uppercase(); } else if t.starts_with(char::is_uppercase) { out = out.chars().take(1).flat_map(char::to_uppercase).chain(out.chars().skip(1)).collect(); } else { out = out.to_lowercase(); }
        return Some(out);
    }
    let (head, v, w) = split_num(t)?;
    let step = if n == 1 { 1 } else {
        let v: Vec<_> = texts.iter().map(|t| split_num(t)).collect::<Option<_>>()?;
        if v.iter().any(|x| x.0 != head) { return Some(format!("{head}{:0w$}", v[j].1 as i64 + laps)); }
        v[1].1 as i64 - v[0].1 as i64
    };
    Some(format!("{head}{:0w$}", (v as i64 + step * n * laps).max(0)))
}

fn take_clip(b: &Book, doc: u32, s: usize, q: Rect, cut: bool) -> Clip {
    let sh = &b.sheets[s];
    let cells = present(b, s, &[q]).into_iter().map(|k| { let c = sh.cells[&k].clone(); let st = b.styles[c.style as usize].clone(); (k.0 - q.0, k.1 - q.1, c, st) })
        // Lo desbordado se copia como valor si su fórmula queda fuera.
        .chain(sh.spill.iter().filter(|(k, (from, _))| q.has(k.0, k.1) && !q.has(from.0, from.1)).map(|(k, (_, v))| (k.0 - q.0, k.1 - q.1, Cell { value: v.clone(), formula: None, style: 0 }, crate::book::Style::default()))).collect();
    Clip { doc, sheet: sh.meta.id, rect: q, cells, merges: sh.meta.merges.iter().filter(|m| q.meets(m)).map(|m| Rect(m.0.saturating_sub(q.0), m.1.saturating_sub(q.1), m.2.saturating_sub(q.0), m.3.saturating_sub(q.1))).collect(), cut, version: b.version }
}
fn paste(b: &mut Book, id: u32, clip: &mut Option<Clip>, s: usize, at: Rect, mode: &str) -> Res<J> {
    let c = clip.as_ref().ok_or("No hay nada copiado")?;
    let flip = mode == "transpose";
    let (h, w) = { let q = c.rect; let e = c.cells.iter().fold((1, 1), |m, x| (m.0.max(x.0 + 1), m.1.max(x.1 + 1))); let (h, w) = (if full_cols(&q) { e.0 } else { q.2 - q.0 + 1 }, if full_rows(&q) { e.1 } else { q.3 - q.1 + 1 }); if flip { (w, h) } else { (h, w) } };
    let src = b.sheets.iter().position(|x| x.meta.id == c.sheet).filter(|_| c.doc == id);
    let moving = c.cut && src.is_some() && c.version == b.version && mode == "all";
    // Si la selección es un múltiplo de lo copiado, se repite.
    let (tr, tc) = if moving { (1, 1) } else { let (sh, sw) = (at.2 - at.0 + 1, at.3 - at.1 + 1); (if sh % h == 0 { sh / h } else { 1 }, if sw % w == 0 { sw / w } else { 1 }) };
    if at.0 as u64 + h as u64 * tr as u64 > MAX_ROWS as u64 || at.1 as u64 + w as u64 * tc as u64 > MAX_COLS as u64 { return Err("No cabe en la hoja desde esa celda".into()); }
    if h as u64 * w as u64 * tr as u64 * tc as u64 > MAX_TOUCH { return Err("La selección es demasiado grande".into()); }
    let dest = Rect(at.0, at.1, at.0 + h * tr - 1, at.1 + w * tc - 1);
    if b.splits_merge(s, &dest) { return Err("Lo que pegas corta una celda combinada".into()); }
    if moving {
        let (from, q) = (src.unwrap(), c.rect);
        let (dr, dc) = (at.0 as i64 - q.0 as i64, at.1 as i64 - q.1 as i64);
        b.snapshot();
        let (a, z) = (b.sheets[from].meta.name.clone(), b.sheets[s].meta.name.clone());
        // Quien miraba a las celdas movidas las sigue a su nuevo sitio.
        b.rewrite(|i, n, x| {
            let on = n.as_ref().map_or(i == Some(from), |n| n.to_lowercase() == a.to_lowercase());
            let inside = on && q.has(x.r0, x.c0) && q.has(x.r1, x.c1);
            if !inside { return Some((n.clone(), *x)); }
            Some((if n.is_none() && from == s { None } else { Some(z.clone()) }, Area { r0: (x.r0 as i64 + dr) as u32, r1: (x.r1 as i64 + dr) as u32, c0: (x.c0 as i64 + dc) as u32, c1: (x.c1 as i64 + dc) as u32, ..*x }))
        });
        let keys = present(b, from, &[q]);
        let cells: Vec<(At, Cell)> = keys.into_iter().map(|k| (k, b.sheets[from].cells.remove(&k).unwrap())).collect();
        for k in present(b, s, &[dest]) { b.sheets[s].cells.remove(&k); }
        for (k, mut x) in cells {
            if from != s { if let Some(f) = &x.formula { let src = formula::map_refs(&f.src, |n, r| Some((Some(n.clone().unwrap_or(a.clone())), *r))); x.formula = Some(Rc::new(Formula::new(src))); } }
            b.put(s, ((k.0 as i64 + dr) as u32, (k.1 as i64 + dc) as u32), Some(x));
        }
        let m = std::mem::take(&mut b.meta(from).merges);
        let (go, stay): (Vec<Rect>, Vec<Rect>) = m.into_iter().partition(|m| q.has(m.0, m.1) && q.has(m.2, m.3));
        b.meta(from).merges = stay;
        b.meta(s).merges.retain(|m| !m.meets(&dest));
        b.meta(s).merges.extend(go.iter().map(|m| Rect((m.0 as i64 + dr) as u32, (m.1 as i64 + dc) as u32, (m.2 as i64 + dr) as u32, (m.3 as i64 + dc) as u32)));
        *clip = None;
        return Ok(json!([dest.0, dest.1, dest.2, dest.3]));
    }
    let (values, formats) = (mode != "formats", mode != "values");
    let mut sources: HashMap<(u32, u32), (Cell, u32)> = HashMap::new();
    for (r, k, x, st) in &c.cells { let st = b.style_id(st.clone()); sources.insert(if flip { (*k, *r) } else { (*r, *k) }, (x.clone(), st)); }
    let origin = (c.rect.0 as i64, c.rect.1 as i64);
    let merges = c.merges.clone();
    for r in dest.0..=dest.2 { for k in dest.1..=dest.3 {
        let (i, j) = ((r - dest.0) % h, (k - dest.1) % w);
        let old = b.sheets[s].cells.get(&(r, k)).cloned().unwrap_or_else(|| Cell { style: b.sheets[s].style_at(r, k), ..Cell::default() });
        let new = match sources.get(&(i, j)) {
            Some((x, st)) => {
                let formula = if mode == "values" || flip { None } else { moved(x, r as i64 - origin.0 - i as i64, k as i64 - origin.1 - j as i64) };
                Cell { value: if values { x.value.clone() } else { old.value.clone() }, formula: if values { formula } else { old.formula.clone() }, style: if formats { *st } else { old.style } }
            }
            None => Cell { value: if values { Value::Empty } else { old.value.clone() }, formula: if values { None } else { old.formula.clone() }, style: if formats { 0 } else { old.style } },
        };
        b.put(s, (r, k), Some(new));
    } }
    if formats && !flip {
        if b.sheets[s].meta.merges.iter().any(|m| m.meets(&dest)) || !merges.is_empty() {
            let m = &mut b.meta(s).merges;
            m.retain(|m| !m.meets(&dest));
            for y in 0..tr { for x in 0..tc { m.extend(merges.iter().filter(|q| q.2 < h && q.3 < w).map(|q| Rect(q.0 + dest.0 + y * h, q.1 + dest.1 + x * w, q.2 + dest.0 + y * h, q.3 + dest.1 + x * w))); } }
        }
    }
    Ok(json!([dest.0, dest.1, dest.2, dest.3]))
}

/// Un trozo de tabla en texto, con comillas como en CSV.
pub fn split_text(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = vec![vec![]];
    let mut cur = String::new();
    let mut it = text.chars().peekable();
    let mut quoted = false;
    let mut start = true;
    while let Some(c) = it.next() {
        if quoted { if c == '"' { if it.peek() == Some(&'"') { cur.push('"'); it.next(); } else { quoted = false; } } else { cur.push(c); } continue; }
        match c {
            '"' if start => { quoted = true; start = false; }
            '\r' => {}
            '\n' => { rows.last_mut().unwrap().push(std::mem::take(&mut cur)); rows.push(vec![]); start = true; }
            c if c == sep => { rows.last_mut().unwrap().push(std::mem::take(&mut cur)); start = true; }
            c => { cur.push(c); start = false; }
        }
    }
    let last = rows.last_mut().unwrap();
    if !cur.is_empty() || !last.is_empty() { last.push(cur); } else { rows.pop(); }
    rows
}
fn from_csv(bytes: &[u8], name: &str) -> Book {
    let text = match std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)) {
        Ok(t) => t.to_string(),
        Err(_) if bytes.starts_with(&[0xFF, 0xFE]) => String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()),
        Err(_) => bytes.iter().map(|b| if *b == 0x80 { '€' } else { *b as char }).collect(),
    };
    let head: String = text.lines().take(10).collect::<Vec<_>>().join("\n");
    let sep = ['\t', ';', ',', '|'].into_iter().max_by_key(|s| { let n: Vec<usize> = split_text(&head, *s).iter().map(Vec::len).collect(); let min = n.iter().min().copied().unwrap_or(0); (min > 1) as usize * 1000 + min * 10 + n.iter().max().copied().unwrap_or(0) }).unwrap();
    // Con comas entre columnas, los decimales van con punto.
    let es = locale::is_es();
    let rows = split_text(&text, sep);
    let comma = rows.iter().take(200).flatten().any(|t| { let t = t.trim(); t.contains(',') && t.bytes().all(|b| b.is_ascii_digit() || b",.-".contains(&b)) });
    let mut b = Book::new();
    let title: String = name.chars().filter(|c| !"\\/?*[]:'".contains(*c)).take(31).collect();
    if !title.trim().is_empty() { b.sheets[0].meta.name = title.trim().into(); }
    if sep == ',' || !comma { locale::set_es(false); }
    let mut widths: BTreeMap<u32, usize> = BTreeMap::new();
    for (r, row) in rows.into_iter().enumerate().take(MAX_ROWS as usize) { for (c, t) in row.into_iter().enumerate().take(MAX_COLS as usize) {
        if t.is_empty() { continue; }
        let w = widths.entry(c as u32).or_default();
        *w = (*w).max(t.chars().count().min(45));
        // Un código con ceros delante es texto, no un número.
        let zeros = t.len() > 1 && t.starts_with('0') && t.bytes().all(|b| b.is_ascii_digit());
        let (value, fmt) = if zeros || t.starts_with(['=', '\'']) { (Value::from(t.as_str()), None) } else { input::parse(&t) };
        let style = fmt.filter(|_| !matches!(value, Value::Str(_))).map_or(0, |f| { let f = if es && f == "m/d/yyyy" { "dd/mm/yyyy".into() } else if es && f == "m/d/yyyy h:mm" { "dd/mm/yyyy h:mm".into() } else { f }; b.style_id(crate::book::Style { num: f, ..Default::default() }) });
        b.put(0, (r as u32, c as u32), Some(Cell { value, formula: None, style }));
    } }
    locale::set_es(es);
    for (c, w) in widths { if w > 10 { b.sheets[0].meta.cols.insert(c, Line { size: Some(w as f64 * 7.5 + 16.0), ..Line::default() }); } }
    b.commit();
    b.forget();
    b
}
fn to_csv(b: &Book, s: usize) -> String {
    let sep = if locale::is_es() { ';' } else { ',' };
    let e = b.sheets[s].extent();
    let mut out = String::from("\u{feff}");
    for r in 0..e.0 {
        for c in 0..e.1 { if c > 0 { out.push(sep); } let t = shown(b, s, r, c); if t.contains([sep, '"', '\n']) { out.push_str(&format!("\"{}\"", t.replace('"', "\"\""))); } else { out.push_str(&t); } }
        out.push_str("\r\n");
    }
    out
}

fn split_list(l: &str) -> Vec<String> { l.split([',', ';', '\n']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() }
/// Valores que admite una celda con lista.
fn allowed(b: &Book, s: usize, at: At) -> Option<Vec<String>> {
    let v = b.sheets[s].meta.valid.iter().rev().find(|v| v.ranges.iter().any(|q| q.has(at.0, at.1)))?;
    match v.list.strip_prefix('=') {
        None => Some(split_list(&v.list)),
        Some(f) => {
            let o = v.ranges[0];
            let f = formula::shift(f, at.0 as i64 - o.0 as i64, at.1 as i64 - o.1 as i64);
            let node = formula::parse(&f).ok()?;
            let none = Default::default();
            let calc = Calc::new(b, &none);
            let c = Ctx { calc: &calc, sheet: s, row: at.0, col: at.1, scope: vec![], depth: 0 };
            let a = c.eval(&node).and_then(|v| c.array(&v)).ok()?;
            Some(a.data.iter().filter(|v| !v.is_empty()).take(5000).map(|v| v.to_text().map(|t| t.to_string()).unwrap_or_default()).collect())
        }
    }
}
fn evaluate(b: &Book, s: usize, at: At, src: &str) -> Value {
    let Ok(node) = formula::parse(src) else { return Value::Empty };
    let none = Default::default();
    let calc = Calc::new(b, &none);
    let c = Ctx { calc: &calc, sheet: s, row: at.0, col: at.1, scope: vec![], depth: 0 };
    match c.eval(&node) { Ok(v) => c.scalar(&v), Err(e) => Value::Err(e) }
}

// ── Formato condicional ──────────────────────────────────────
enum Stat { None, Counts(HashMap<String, u32>), Cut(f64), Span(f64, f64, f64), Fixed(Value, Value) }
fn key(v: &Value) -> String { v.to_text().map(|t| t.to_lowercase()).unwrap_or_default() }
fn rule_stats(b: &Book, s: usize) -> Vec<Stat> {
    let sh = &b.sheets[s];
    sh.meta.rules.iter().map(|r| {
        let clip = || r.ranges.iter().flat_map(|q| { let q = Rect(q.0, q.1, q.2.min(sh.used.0.saturating_sub(1)), q.3.min(sh.used.1.saturating_sub(1))); (q.0..q.2 + 1).flat_map(move |i| (q.1..q.3 + 1).map(move |j| (i, j))) }).map(|(i, j)| sh.value(i, j));
        let nums = || { let mut v: Vec<f64> = clip().filter_map(|v| if let Value::Num(n) = v { Some(n) } else { None }).collect(); v.sort_by(f64::total_cmp); v };
        match r.kind.as_str() {
            "dup" | "unique" => { let mut m = HashMap::new(); for v in clip() { if !v.is_empty() { *m.entry(key(&v)).or_default() += 1; } } Stat::Counts(m) }
            "top" => { let v = nums(); let n: usize = r.a.parse().unwrap_or(10); let n = if r.b == "%" { (v.len() * n / 100).max(1) } else { n }.min(v.len()); if n == 0 { Stat::None } else { Stat::Cut(if r.op == "bottom" { v[n - 1] } else { v[v.len() - n] }) } }
            "scale" | "bar" => { let v = nums(); if v.is_empty() { Stat::None } else { Stat::Span(if r.kind == "bar" { v[0].min(0.0) } else { v[0] }, v[(v.len() - 1) / 2], v[v.len() - 1]) } }
            "cell" => { let fixed = |t: &str| formula::lex(t, false).is_ok_and(|t| !t.iter().any(|t| matches!(t.tok, Tok::Ref(..)))); if fixed(&r.a) && fixed(&r.b) { Stat::Fixed(evaluate(b, s, (0, 0), &r.a), evaluate(b, s, (0, 0), &r.b)) } else { Stat::None } }
            _ => Stat::None,
        }
    }).collect()
}
fn blend(a: &str, z: &str, t: f64) -> String {
    let c = |s: &str| u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    let (a, z) = (c(a), c(z));
    let m = |i: u32| { let (x, y) = ((a >> i & 255) as f64, (z >> i & 255) as f64); (x + (y - x) * t).round() as u8 };
    format!("#{:02x}{:02x}{:02x}", m(16), m(8), m(0))
}
/// Lo que cambian las reglas en una celda.
fn dressed(b: &Book, s: usize, r: u32, c: u32, v: &Value, stats: &[Stat]) -> Option<J> {
    let mut out = serde_json::Map::new();
    for (rule, stat) in b.sheets[s].meta.rules.iter().zip(stats) {
        if !rule.ranges.iter().any(|q| q.has(r, c)) { continue; }
        let o = rule.ranges[0];
        let at = |f: &str| evaluate(b, s, (r, c), &formula::shift(f, r as i64 - o.0 as i64, c as i64 - o.1 as i64));
        let hit = match (rule.kind.as_str(), stat, v) {
            ("cell", _, _) => {
                let (x, y) = match stat { Stat::Fixed(x, y) => (x.clone(), y.clone()), _ => (at(&rule.a), if rule.b.is_empty() { Value::Empty } else { at(&rule.b) }) };
                if v.is_empty() && rule.op != "=" { false } else { let k = compare(v, &x); match rule.op.as_str() { ">" => k.is_gt(), "<" => k.is_lt(), ">=" => k.is_ge(), "<=" => k.is_le(), "=" => k.is_eq(), "<>" => k.is_ne(), op => { let (x, y) = if compare(&x, &y).is_gt() { (y, x) } else { (x, y) }; (compare(v, &x).is_ge() && compare(v, &y).is_le()) == (op == "between") } } }
            }
            ("text", ..) => { let (t, a) = (key(v), rule.a.to_lowercase()); match rule.op.as_str() { "without" => !t.contains(&a), "begins" => t.starts_with(&a), "ends" => t.ends_with(&a), _ => t.contains(&a) } }
            (k @ ("dup" | "unique"), Stat::Counts(m), v) => !v.is_empty() && (m.get(&key(v)).is_some_and(|n| *n > 1)) == (k == "dup"),
            ("top", Stat::Cut(x), Value::Num(n)) => if rule.op == "bottom" { n <= x } else { n >= x },
            ("scale", Stat::Span(lo, mid, hi), Value::Num(n)) => {
                let t = |a: f64, z: f64| if z > a { ((n - a) / (z - a)).clamp(0.0, 1.0) } else { 0.5 };
                let f = match &rule.colors[..] { [a, z] => blend(a, z, t(*lo, *hi)), [a, m, z, ..] => if n <= mid { blend(a, m, if mid > lo { t(*lo, *mid) } else { 1.0 }) } else { blend(m, z, t(*mid, *hi)) }, _ => continue };
                out.entry("fill").or_insert(json!(f));
                false
            }
            ("bar", Stat::Span(lo, _, hi), Value::Num(n)) => { out.entry("bar").or_insert(json!([if hi > lo { (n - lo) / (hi - lo) } else { 0.0 }, rule.colors.first().cloned().unwrap_or_default()])); false }
            ("formula", ..) => at(&rule.a).to_bool().unwrap_or(false),
            _ => false,
        };
        if hit { let st = serde_json::to_value(&rule.style).unwrap_or_default(); for (k, x) in st.as_object().into_iter().flatten() { out.entry(k.clone()).or_insert(x.clone()); } }
    }
    (!out.is_empty()).then_some(J::Object(out))
}

// ── Consultas ────────────────────────────────────────────────
fn query(doc: &mut Doc, id: u32, clip: &mut Option<Clip>, q: Query) -> Res<J> {
    use Query::*;
    let b = &doc.book;
    if let View { s, .. } | Cell { s, .. } | Stats { s, .. } | Jump { s, .. } | Region { s, .. } | FilterValues { s, .. } | Charts { s } | Longest { s, .. } | Autosum { s, .. } | Copy { s, .. } | Csv { s } | Table { s } | Refs { s, .. } = &q { sheet(b, *s)?; }
    Ok(match q {
        Info => {
            let sheets: Vec<J> = b.sheets.iter().map(|x| {
                let mut m = serde_json::to_value(&x.meta).unwrap_or_default();
                for (r, src) in m["rules"].as_array_mut().into_iter().flatten().zip(&x.meta.rules) { if matches!(src.kind.as_str(), "cell" | "formula") { r["a"] = arg_out(&src.a).into(); r["b"] = arg_out(&src.b).into(); } }
                for (r, src) in m["valid"].as_array_mut().into_iter().flatten().zip(&x.meta.valid) { if let Some(f) = src.list.strip_prefix('=') { r["list"] = format!("={}", formula::to_local(f)).into(); } }
                let e = x.extent();
                m["extent"] = json!([e.0, e.1]);
                m
            }).collect();
            let names: Vec<J> = b.names.iter().map(|n| json!({ "name": n.name, "src": formula::to_local(&n.src), "value": n.node.as_ref().map(|_| evaluate(b, 0, (0, 0), &n.src)).and_then(|v| v.to_text().ok()).map(|t| t.to_string()) })).collect();
            let (undo, redo) = b.can();
            json!({ "sheets": sheets, "names": names, "active": b.active, "undo": undo, "redo": redo, "version": b.version, "lost": b.lost, "styles": b.styles.len(), "volatile": b.volatile() })
        }
        Styles { from } => json!(b.styles.iter().skip(from).collect::<Vec<_>>()),
        View { s, rects } => {
            let sh = &b.sheets[s];
            let stats = if sh.meta.rules.is_empty() { Rc::new(vec![]) } else {
                match &doc.stats { Some((v, i, x)) if *v == b.version && *i == s => x.clone(), _ => { let x = Rc::new(rule_stats(b, s)); doc.stats = Some((b.version, s, x.clone())); x } }
            };
            let mut out: Vec<J> = Vec::new();
            for q in rects {
                let shown_rows = (q.0..=q.2.min(MAX_ROWS - 1)).filter(|r| !sh.meta.row_hidden(*r)).count() as u64;
                if shown_rows * (q.3 - q.1 + 1) as u64 > 200_000 { return Err("Vista demasiado grande".into()); }
                for r in q.0..=q.2.min(MAX_ROWS - 1) {
                    if sh.meta.row_hidden(r) { continue; }
                    for c in q.1..=q.3.min(MAX_COLS - 1) {
                        let (v, st) = (sh.value(r, c), sh.style_at(r, c));
                        let extra = if stats.is_empty() { None } else { dressed(b, s, r, c, &v, &stats) };
                        if v.is_empty() && st == 0 && extra.is_none() { continue; }
                        let t = numfmt::format(&v, &b.styles[st as usize].num);
                        let kind = match v { Value::Num(_) => "n", Value::Bool(_) => "b", Value::Err(_) => "e", _ => "t" };
                        let mut cell = vec![json!(r), json!(c), json!(t.text), json!(st), json!(kind)];
                        let extra = match (extra, t.color) { (None, None) => None, (Some(mut e), Some(c)) => { if e.get("color").is_none() { e["color"] = c.into(); } Some(e) } (Some(e), None) => Some(e), (None, Some(c)) => Some(json!({ "color": c })) };
                        if let Some(e) = extra { cell.push(e); }
                        out.push(J::Array(cell));
                    }
                }
            }
            J::Array(out)
        }
        Cell { s, at: (r, c) } => {
            let sh = &b.sheets[s];
            let f = sh.cells.get(&(r, c)).and_then(|x| x.formula.as_ref());
            let mut o = json!({ "text": b.edit_text(s, r, c), "shown": shown(b, s, r, c), "style": sh.style_at(r, c), "num": numfmt::code_to_local(&b.styles[sh.style_at(r, c) as usize].num), "formula": f.is_some(), "frozen": f.is_some_and(|f| f.node.is_none()) });
            if let Some(m) = b.merged(s, r, c) { o["merged"] = json!(m); }
            if let Some(l) = allowed(b, s, (r, c)) { o["list"] = json!(l); }
            if let Value::Err(e) = sh.value(r, c) { o["why"] = explain(e).into(); }
            let from = if sh.cells.get(&(r, c)).is_some_and(|x| !x.blank()) { sh.anchors.get(&(r, c)).map(|_| (r, c)) } else { sh.spill.get(&(r, c)).map(|x| x.0) };
            if let Some(k) = from { let (h, w) = sh.anchors.get(&k).copied().unwrap_or((1, 1)); if h * w > 1 { o["spill"] = json!([k.0, k.1, k.0 + h - 1, k.1 + w - 1]); if k != (r, c) { o["text"] = b.edit_text(s, k.0, k.1).into(); o["ghost"] = true.into(); } } }
            o
        }
        Stats { s, rects } => {
            let sh = &b.sheets[s];
            let (mut sum, mut n, mut all, mut min, mut max) = (vec![], 0u64, 0u64, f64::INFINITY, f64::NEG_INFINITY);
            let mut seen = HashSet::new();
            let mut add = |k: At, v: &Value| {
                if v.is_empty() || sh.meta.row_hidden(k.0) || (rects.len() > 1 && !seen.insert(k)) { return; }
                all += 1;
                if let Value::Num(x) = v { sum.push(*x); n += 1; min = min.min(*x); max = max.max(*x); }
            };
            if rects.iter().map(size).sum::<u64>() < 5000 { for q in &rects { for r in q.0..=q.2 { for c in q.1..=q.3 { add((r, c), &sh.value(r, c)); } } } }
            else { let mut v: Vec<(At, Value)> = sh.cells.iter().filter(|(_, x)| !x.blank()).map(|(k, x)| (*k, x.value.clone())).chain(sh.spill.iter().map(|(k, x)| (*k, x.1.clone()))).filter(|(k, _)| rects.iter().any(|q| q.has(k.0, k.1))).collect(); v.sort_unstable_by_key(|x| x.0); for (k, v) in v { add(k, &v); } }
            let total = functions::sum(&sum);
            let first = rects.first().map_or(0, |q| sh.style_at(q.0, q.1));
            let code = &b.styles[first as usize].num;
            let f = |x: f64| if numfmt::is_date(code) { numfmt::short(x) } else { numfmt::sample(code, x) };
            if n > 0 { json!({ "count": all, "nums": n, "sum": f(total), "avg": f(total / n as f64), "min": f(min), "max": f(max) }) } else { json!({ "count": all, "nums": 0 }) }
        }
        Find { s, find, case, whole } => json!(matches(b, s, &find, case, whole).into_iter().take(5000).collect::<Vec<_>>()),
        Jump { s, at, dr, dc } => { let k = jump(&b.sheets[s], at, dr, dc); json!([k.0, k.1]) }
        Region { s, at, table } => { let sh = &b.sheets[s]; let mut q = region(sh, at); if table && q.2 > q.0 + 1 && total_row(sh, &q, q.2) { q.2 -= 1; } json!(q) }
        FilterValues { s, col } => {
            let f = b.sheets[s].meta.filter.as_ref().ok_or("La hoja no tiene filtro")?;
            let mut m: HashMap<String, (Value, u32)> = HashMap::new();
            for r in f.range.0 + 1..=f.range.2 { if passes(b, s, f, r, Some(col)) { m.entry(shown(b, s, r, f.range.1 + col)).or_insert_with(|| (b.sheets[s].value(r, f.range.1 + col), 0)).1 += 1; } }
            let mut v: Vec<_> = m.into_iter().collect();
            v.sort_by(|a, z| functions::sort_cmp(&a.1.0, &z.1.0, false));
            let allow = f.allow.get(&col).map(|l| l.iter().map(|x| x.to_lowercase()).collect::<HashSet<_>>());
            json!(v.into_iter().take(10_000).map(|(t, (_, n))| { let on = allow.as_ref().is_none_or(|a| a.contains(&t.to_lowercase())); json!([t, n, on]) }).collect::<Vec<_>>())
        }
        Charts { s } => json!(b.sheets[s].meta.charts.iter().map(|c| {
            let text = |src: &str| xlsx::range_values(b, s, src).iter().map(|(v, st)| numfmt::format(v, &b.styles[*st as usize].num).text).collect::<Vec<_>>();
            let mut labels = text(&c.labels);
            let series: Vec<J> = c.series.iter().map(|q| {
                let v = xlsx::range_values(b, s, &q.values);
                let code = v.first().map_or("", |x| b.styles[x.1 as usize].num.as_str()).to_string();
                json!({ "name": match q.name.strip_prefix('=') { Some(f) => text(f).join(" "), None => q.name.clone() }, "values": v.iter().map(|(v, _)| if let Value::Num(n) = v { Some(*n) } else { None }).collect::<Vec<_>>(), "text": v.iter().map(|(v, st)| numfmt::format(v, &b.styles[*st as usize].num).text).collect::<Vec<_>>(), "code": code })
            }).collect();
            let n = series.iter().map(|q| q["values"].as_array().map_or(0, Vec::len)).max().unwrap_or(0);
            while labels.len() < n { labels.push((labels.len() + 1).to_string()); }
            let x: Vec<Option<f64>> = if c.labels.is_empty() { vec![] } else { xlsx::range_values(b, s, &c.labels).iter().map(|(v, _)| if let Value::Num(n) = v { Some(*n) } else { None }).collect() };
            json!({ "id": c.id, "labels": labels, "x": x, "series": series })
        }).collect::<Vec<_>>()),
        Longest { s, cols } => json!(cols.iter().map(|c| {
            let sh = &b.sheets[s];
            let mut v: Vec<(String, u32)> = sh.cells.iter().filter(|(k, x)| k.1 == *c && !x.blank()).map(|(k, x)| (k.0, x.style)).chain(sh.spill.keys().filter(|k| k.1 == *c).map(|k| (k.0, sh.style_at(k.0, k.1)))).filter(|(r, _)| b.merged(s, *r, *c).is_none()).map(|(r, st)| (shown(b, s, r, *c), st)).collect();
            v.sort_unstable_by_key(|x| std::cmp::Reverse(x.0.chars().count()));
            v.truncate(60);
            v
        }).collect::<Vec<_>>()),
        Autosum { s, rect } => {
            let sh = &b.sheets[s];
            let n = |r: u32, c: u32| matches!(sh.value(r, c), Value::Num(_));
            let (r, c) = (rect.0, rect.1);
            let text = |q: Rect| q.area().text();
            if r > 0 && n(r - 1, c) { let mut a = r - 1; while a > 0 && n(a - 1, c) { a -= 1; } json!(text(Rect(a, c, r - 1, c))) }
            else if c > 0 && n(r, c - 1) { let mut a = c - 1; while a > 0 && n(r, a - 1) { a -= 1; } json!(text(Rect(r, a, r, c - 1))) }
            else { J::Null }
        }
        Copy { s, rect, cut } => {
            valid_rects(&[rect])?;
            let sh = &b.sheets[s];
            let e = (sh.used.0.max(rect.0 + 1), sh.used.1.max(rect.1 + 1));
            let q = Rect(rect.0, rect.1, rect.2.min(e.0 - 1), rect.3.min(e.1 - 1));
            if size(&q) > MAX_TOUCH { return Err("La selección es demasiado grande".into()); }
            let quote = |t: String| if t.contains(['\t', '\n', '"']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t };
            let rows: Vec<u32> = (q.0..=q.2).filter(|r| !sh.meta.row_filtered(*r)).collect();
            let tsv = rows.iter().map(|r| (q.1..=q.3).map(|c| quote(shown(b, s, *r, c))).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
            let html = if size(&q) > 50_000 { String::new() } else { html(b, s, &rows, q.1, q.3) };
            // Copiar con el filtro puesto copia solo lo que se ve.
            let mut k = take_clip(b, id, s, if full_cols(&rect) || full_rows(&rect) { rect } else { q }, cut);
            if rows.len() < (q.2 - q.0 + 1) as usize { let at: HashMap<u32, u32> = rows.iter().enumerate().map(|(i, r)| (*r - q.0, i as u32)).collect(); k.cells = k.cells.into_iter().filter_map(|(r, c, x, st)| Some((*at.get(&r)?, c, x, st))).collect(); k.rect.2 = k.rect.0 + rows.len().max(1) as u32 - 1; k.cut = false; k.merges.clear(); }
            *clip = Some(k);
            json!({ "text": tsv, "html": html })
        }
        Csv { s } => json!(to_csv(b, s)),
        Table { s } => { let sh = &b.sheets[s]; let e = sh.extent(); let e = (e.0.min(5000), e.1.min(200)); json!(html(b, s, &(0..e.0).filter(|r| !sh.meta.row_hidden(*r)).collect::<Vec<_>>(), 0, e.1.max(1) - 1)) }
        Refs { s, text } => {
            let Some(body) = text.strip_prefix('=') else { return Ok(json!([])) };
            let Ok(t) = formula::lex(body, true) else { return Ok(json!([])) };
            let wide = |i: usize| body[..i].encode_utf16().count() + 1;
            json!(t.iter().filter_map(|t| match &t.tok { Tok::Ref(n, a, _) => Some(json!({ "a": wide(t.start), "b": wide(t.end), "s": n.as_ref().map_or(Some(s), |n| b.sheet_named(n)), "rect": Rect(a.r0, a.c0, a.r1, a.c1) })), _ => None }).collect::<Vec<_>>())
        }
        Sample { code, n, local } => json!(numfmt::sample(&if local { numfmt::code_from_local(&code) } else { code }, n)),
    })
}
fn explain(e: crate::value::E) -> &'static str {
    use crate::value::E::*;
    match e {
        Null => "Los dos rangos no tienen ninguna celda en común", Div0 => "Se está dividiendo entre cero o entre una celda vacía", Value => "Algún dato no es del tipo que la fórmula necesita",
        Ref => "La fórmula mira a una celda o una hoja que ya no existe", Name => "No existe ninguna función ni nombre que se llame así", Num => "El número no es válido para esa función o es demasiado grande",
        Na => "No se ha encontrado el valor buscado", Spill => "El resultado ocupa varias celdas y alguna no está vacía", Calc => "La fórmula no se puede calcular o no devuelve nada", Cycle => "La fórmula depende de sí misma",
    }
}
fn matches(b: &Book, s: Option<usize>, find: &str, case: bool, whole: bool) -> Vec<(usize, u32, u32)> {
    if find.is_empty() { return vec![]; }
    let low = |t: String| if case { t } else { t.to_lowercase() };
    let want = low(find.into());
    let hit = |t: String| { let t = low(t); if whole { t == want } else { t.contains(&want) } };
    let mut out = vec![];
    for (i, sh) in b.sheets.iter().enumerate() {
        if s.is_some_and(|s| s != i) || (s.is_none() && sh.meta.hidden) { continue; }
        let mut v: Vec<(usize, u32, u32)> = sh.cells.iter().filter(|(k, c)| !c.blank() && (hit(b.edit_text(i, k.0, k.1)) || hit(shown(b, i, k.0, k.1)))).map(|(k, _)| (i, k.0, k.1)).collect();
        v.sort_unstable();
        out.extend(v);
    }
    out
}
fn swap_text(s: &str, find: &str, with: &str, case: bool) -> String {
    if case { return s.replace(find, with); }
    let re = regex_lite::RegexBuilder::new(&regex_lite::escape(find)).case_insensitive(true).build();
    re.map_or_else(|_| s.replace(find, with), |r| r.replace_all(s, regex_lite::NoExpand(with)).into_owned())
}
fn jump(sh: &Sheet, at: At, dr: i32, dc: i32) -> At {
    let full = |k: At| !sh.value(k.0, k.1).is_empty();
    let skip = |k: At| sh.meta.row_hidden(k.0) || sh.meta.col_hidden(k.1);
    let step = |mut k: At| loop { let (r, c) = (k.0 as i64 + dr as i64, k.1 as i64 + dc as i64); if r < 0 || c < 0 || r >= MAX_ROWS as i64 || c >= MAX_COLS as i64 { return None; } k = (r as u32, c as u32); if !skip(k) { return Some(k); } };
    let Some(mut k) = step(at) else { return at };
    let past = |k: At| (dr > 0 && k.0 >= sh.used.0) || (dc > 0 && k.1 >= sh.used.1);
    if full(at) && full(k) { while let Some(n) = step(k) { if !full(n) { break; } k = n; } return k; }
    while !full(k) {
        if past(k) { return if dr > 0 { (MAX_ROWS - 1, k.1) } else { (k.0, MAX_COLS - 1) }; }
        match step(k) { Some(n) => k = n, None => break }
    }
    k
}
fn region(sh: &Sheet, at: At) -> Rect {
    let mut q = Rect(at.0, at.1, at.0, at.1);
    let any = |r0: u32, c0: u32, r1: u32, c1: u32| (r0..=r1).any(|r| (c0..=c1).any(|c| !sh.value(r, c).is_empty()));
    loop {
        let old = q;
        let (l, t) = (q.1.saturating_sub(1), q.0.saturating_sub(1));
        if q.0 > 0 && any(q.0 - 1, l, q.0 - 1, q.3 + 1) { q.0 -= 1; }
        if q.2 + 1 < sh.used.0 && any(q.2 + 1, l, q.2 + 1, q.3 + 1) { q.2 += 1; }
        if q.1 > 0 && any(t, q.1 - 1, q.2 + 1, q.1 - 1) { q.1 -= 1; }
        if q.3 + 1 < sh.used.1 && any(t, q.3 + 1, q.2 + 1, q.3 + 1) { q.3 += 1; }
        if q == old { return q; }
    }
}
/// Rango absoluto con el nombre de la hoja, para los gráficos.
fn abs_ref(sh: &Sheet, q: Rect) -> String { let mut a = q.area(); a.abs = [true; 4]; format!("{}!{}", formula::quote_sheet(&sh.meta.name), a.text()) }
fn infer_chart(b: &Book, s: usize, q: Rect) -> Res<Chart> {
    let sh = &b.sheets[s];
    let q = if size(&q) == 1 { region(sh, (q.0, q.1)) } else { q };
    let e = sh.extent();
    let q = Rect(q.0, q.1, q.2.min(e.0.max(q.0 + 1) - 1), q.3.min(e.1.max(q.1 + 1) - 1));
    let n = |r: u32, c: u32| matches!(sh.value(r, c), Value::Num(_));
    if !(q.0..=q.2).any(|r| (q.1..=q.3).any(|c| n(r, c))) { return Err("Selecciona celdas con números para hacer un gráfico".into()); }
    let date = |r: u32, c: u32| numfmt::is_date(&b.styles[sh.style_at(r, c) as usize].num);
    let head = q.2 > q.0 && (q.1..=q.3).all(|c| !n(q.0, c)) && (q.1..=q.3).any(|c| !sh.value(q.0, c).is_empty());
    let top = q.0 + head as u32;
    let blank_corner = q.3 > q.1 && q.2 > q.0 && sh.value(q.0, q.1).is_empty() && (q.1 + 1..=q.3).all(|c| !sh.value(q.0, c).is_empty());
    let side = q.3 > q.1 && (blank_corner || (top..=q.2).any(|r| !n(r, q.1) || date(r, q.1)));
    let (head, top) = if blank_corner { (true, q.0 + 1) } else { (head, top) };
    let left = q.1 + side as u32;
    // Las series son las que menos hay: columnas, o filas si la tabla es más ancha que alta.
    let by_col = q.2 - top >= q.3 - left || q.2 == top && !side;
    let title = |q: Rect| format!("={}", abs_ref(sh, q));
    // Una fila de totales al final no es un dato más.
    let end = if by_col && side && q.2 > top + 1 && (sh.value(q.2, q.1).is_empty() || total_row(sh, &Rect(top, q.1, q.2, q.3), q.2)) { q.2 - 1 } else { q.2 };
    let q = Rect(q.0, q.1, end, q.3);
    // Las fechas no se dibujan como cantidades si hay otra cosa que dibujar.
    let plain = |r: u32, c: u32| n(r, c) && !date(r, c);
    let any = if by_col { (left..=q.3).any(|c| (top..=q.2).any(|r| plain(r, c))) } else { (top..=q.2).any(|r| (left..=q.3).any(|c| plain(r, c))) };
    let n = |r: u32, c: u32| if any { plain(r, c) } else { n(r, c) };
    let mut out = Chart::default();
    if by_col {
        if side { out.labels = abs_ref(sh, Rect(top, q.1, q.2, q.1)); }
        for c in (left..=q.3).filter(|c| (top..=q.2).any(|r| n(r, *c))).take(30) { out.series.push(Series { name: if head { title(Rect(q.0, c, q.0, c)) } else { String::new() }, values: abs_ref(sh, Rect(top, c, q.2, c)) }); }
    } else {
        if head { out.labels = abs_ref(sh, Rect(q.0, left, q.0, q.3)); }
        for r in (top..=q.2).filter(|r| (left..=q.3).any(|c| n(*r, c))).take(30) { out.series.push(Series { name: if side { title(Rect(r, q.1, r, q.1)) } else { String::new() }, values: abs_ref(sh, Rect(r, left, r, q.3)) }); }
    }
    Ok(out)
}
/// Tabla HTML para pegar en otros programas, imprimir y exportar.
fn html(b: &Book, s: usize, rows: &[u32], c0: u32, c1: u32) -> String {
    let sh = &b.sheets[s];
    let mut o = String::from("<table style=\"border-collapse:collapse\">");
    let cols: Vec<u32> = (c0..=c1).filter(|c| !sh.meta.col_hidden(*c)).collect();
    for c in &cols { o.push_str(&format!("<col style=\"width:{}px\">", sh.meta.cols.get(c).and_then(|l| l.size).unwrap_or(sh.meta.col_width))); }
    let stats = rule_stats(b, s);
    for r in rows {
        o.push_str(&format!("<tr style=\"height:{}px\">", sh.meta.rows.get(r).and_then(|l| l.size).unwrap_or(sh.meta.row_height)));
        for c in &cols {
            let m = b.merged(s, *r, *c);
            if m.is_some_and(|m| (m.0, m.1) != (*r, *c)) { continue; }
            let v = sh.value(*r, *c);
            let st = &b.styles[sh.style_at(*r, *c) as usize];
            let x = dressed(b, s, *r, *c, &v, &stats);
            let st: Style = x.as_ref().and_then(|x| x.as_object()).map_or(Ok(st.clone()), |x| merge_json(st, x)).unwrap_or_default();
            let f = numfmt::format(&v, &st.num);
            let mut css = String::new();
            if st.bold { css.push_str("font-weight:bold;"); }
            if st.italic { css.push_str("font-style:italic;"); }
            if st.underline || st.strike { css.push_str(&format!("text-decoration:{}{};", if st.underline { "underline " } else { "" }, if st.strike { "line-through" } else { "" })); }
            if st.size > 0 { css.push_str(&format!("font-size:{}pt;", st.size as f64 / 2.0)); }
            if !st.font.is_empty() { css.push_str(&format!("font-family:{};", st.font.replace(['"', ';', '<'], ""))); }
            let hex = |c: &str| c.starts_with('#') && c.len() == 7;
            if let Some(c) = f.color.as_ref().or(Some(&st.color)).filter(|c| hex(c)) { css.push_str(&format!("color:{c};")); }
            if hex(&st.fill) { css.push_str(&format!("background:{};", st.fill)); }
            let al = if !st.align.is_empty() { st.align.as_str() } else { match v { Value::Num(_) => "right", Value::Bool(_) | Value::Err(_) => "center", _ => "" } };
            if ["left", "right", "center"].contains(&al) { css.push_str(&format!("text-align:{al};")); }
            css.push_str(if st.valign == "top" { "vertical-align:top;" } else if st.valign == "center" { "vertical-align:middle;" } else { "vertical-align:bottom;" });
            css.push_str(if st.wrap { "white-space:pre-wrap;" } else { "white-space:pre;" });
            for (n, w) in ["top", "right", "bottom", "left"].iter().zip(&st.border) { if let Some((k, c)) = w.split_once(' ').filter(|w| hex(w.1)) { css.push_str(&format!("border-{n}:{} {c};", match k { "medium" => "2px solid", "thick" => "3px solid", "double" => "3px double", "dashed" | "mediumDashed" => "1px dashed", "dotted" | "hair" => "1px dotted", _ => "1px solid" })); } }
            let span = m.map_or(String::new(), |m| format!(" rowspan=\"{}\" colspan=\"{}\"", rows.iter().filter(|x| (m.0..=m.2).contains(x)).count(), cols.iter().filter(|x| (m.1..=m.3).contains(x)).count()));
            o.push_str(&format!("<td{span} style=\"{}\">{}</td>", crate::xml::esc(&css), crate::xml::esc(&f.text)));
        }
        o.push_str("</tr>");
    }
    o + "</table>"
}
const HELP: &str = include_str!("ayuda.txt");
/// Funciones con su nombre local, sus argumentos y para qué sirven.
fn function_list() -> J {
    let help: HashMap<&str, (&str, &str)> = HELP.lines().filter_map(|l| { let mut p = l.splitn(3, '|'); Some((p.next()?, (p.next()?, p.next()?))) }).collect();
    let mut v: Vec<(String, J)> = functions::all().map(|f| { let n = locale::function_es_if(f.name).to_string(); let (args, text) = help.get(f.name).copied().unwrap_or(("", "")); (n.clone(), json!([n, args, text, f.max])) }).collect();
    v.sort_by(|a, z| a.0.cmp(&z.0));
    v.dedup_by(|a, z| a.0 == z.0);
    J::Array(v.into_iter().map(|x| x.1).collect())
}
