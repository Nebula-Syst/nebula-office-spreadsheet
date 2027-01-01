//! Lectura y escritura de libros `.xlsx`.

use crate::{
    book::{Book, Cell, Chart, Filter, Formula, Line, Name, Rect, Rule, Series, Sheet, Style, Valid},
    formula::{self, col_name, Area, Kind, Node, Tok},
    functions::{self, Run},
    hash::Set,
    numfmt,
    value::{Value, E},
    xml::{esc, esc_cell, stream, tree, unescape, Tree},
};
use std::{collections::{BTreeMap, HashMap}, io::{Cursor, Read, Write}, rc::Rc};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;
/// Tope de cada parte descomprimida, por si el archivo está preparado para agotar la memoria.
const MAX_PART: u64 = 600 << 20;
const PX_EMU: f64 = 9525.0;
const DAYS_1904: f64 = 1462.0;

fn part(z: &mut Zip, path: &str) -> Result<Option<Vec<u8>>, String> {
    let name = match z.file_names().find(|n| n.trim_start_matches('/').eq_ignore_ascii_case(path)) { Some(n) => n.to_string(), None => return Ok(None) };
    let f = z.by_name(&name).map_err(|e| format!("El archivo está dañado ({e})"))?;
    let mut out = Vec::new();
    f.take(MAX_PART + 1).read_to_end(&mut out).map_err(|e| format!("El archivo está dañado ({e})"))?;
    if out.len() as u64 > MAX_PART { return Err("El archivo es demasiado grande".into()); }
    if out.starts_with(&[0xFF, 0xFE]) || out.starts_with(&[0xFE, 0xFF]) {
        let be = out[0] == 0xFE;
        out = String::from_utf16_lossy(&out[2..].chunks_exact(2).map(|b| if be { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect::<Vec<_>>()).into_bytes();
    }
    Ok(Some(out))
}
fn join(base: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') { return t.into(); }
    let mut dir: Vec<&str> = base.split('/').collect();
    dir.pop();
    for p in target.split('/') { match p { ".." => { dir.pop(); } "." | "" => {} p => dir.push(p) } }
    dir.join("/")
}
/// Relaciones de una parte: id → (tipo, ruta).
fn rels(z: &mut Zip, path: &str) -> Result<HashMap<String, (String, String)>, String> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let Some(xml) = part(z, format!("{dir}/_rels/{file}.rels").trim_start_matches('/'))? else { return Ok(HashMap::new()) };
    Ok(tree(&xml)?.kids.iter().filter_map(|r| Some((r.attr("Id")?.to_string(), (r.attr("Type")?.rsplit('/').next()?.to_string(), if r.attr("TargetMode") == Some("External") { String::new() } else { join(path, r.attr("Target")?) })))).collect())
}

const INDEXED: &str = "000000FFFFFFFF000000FF000000FFFFFF00FF00FF00FFFF000000FFFFFFFF000000FF000000FFFFFF00FF00FF00FFFF8000000080000000808080008000800080 80C0C0C08080809999FF993366FFFFCCCCFFFF660066FF80800066CCCCCCFF000080FF00FFFFFF0000FFFF8000808000000080800000FF00CCFFCCFFFFCCFFCCFFFF9999CCFFFF99CCCC99FFFFCC993366FF33CCCC99CC00FFCC00FF9900FF6600666699969696003366339966003300333300993300993366333399333333";
struct Colors { theme: Vec<[u8; 3]>, indexed: Vec<[u8; 3]> }
fn hex(s: &str) -> Option<[u8; 3]> { let s = if s.len() == 8 { s.get(2..)? } else { s }; if s.len() != 6 { return None; } let n = u32::from_str_radix(s, 16).ok()?; Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]) }
fn css(c: [u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
impl Colors {
    fn new(theme: Option<&Tree>, styles: &Tree) -> Self {
        let mut t: Vec<[u8; 3]> = theme.and_then(|t| t.at("themeElements/clrScheme")).map_or(vec![], |s| s.kids.iter().map(|c| c.kids.first().and_then(|k| hex(k.attr("lastClr").or(k.attr("val"))?)).unwrap_or_default()).collect());
        if t.len() < 12 { t = ["000000", "FFFFFF", "44546A", "E7E6E6", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47", "0563C1", "954F72"].iter().filter_map(|s| hex(s)).collect(); }
        // En las celdas, los dos primeros pares van al revés que en el tema.
        t.swap(0, 1);
        t.swap(2, 3);
        let own: Vec<[u8; 3]> = styles.at("colors/indexedColors").map_or(vec![], |c| c.kids.iter().map(|k| k.attr("rgb").and_then(hex).unwrap_or_default()).collect());
        let base = INDEXED.replace(' ', "");
        Colors { theme: t, indexed: if own.is_empty() { (0..base.len() / 6).filter_map(|i| hex(&base[i * 6..i * 6 + 6])).collect() } else { own } }
    }
    fn get(&self, c: Option<&Tree>) -> String {
        let Some(c) = c else { return String::new() };
        let tint = c.num("tint").unwrap_or(0.0);
        let base = if let Some(t) = c.num("theme") { self.theme.get(t as usize).copied() } else if let Some(s) = c.attr("rgb") { hex(s) } else if let Some(i) = c.num("indexed") { self.indexed.get(i as usize).copied() } else { None };
        base.map_or(String::new(), |b| css(tinted(b, tint)))
    }
    /// Color de texto: el negro del tema es el automático.
    fn ink(&self, c: Option<&Tree>) -> String { if c.is_some_and(|c| (c.attr("theme") == Some("1") && c.num("tint").unwrap_or(0.0) == 0.0) || c.on("auto") || c.num("indexed").is_some_and(|i| i >= 64.0 || i == 8.0)) { String::new() } else { self.get(c) } }
}
fn tinted(c: [u8; 3], tint: f64) -> [u8; 3] {
    if tint == 0.0 { return c; }
    let [r, g, b] = c.map(|x| x as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    let s = if d == 0.0 { 0.0 } else if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } / 6.0;
    let l = if tint < 0.0 { l * (1.0 + tint) } else { l * (1.0 - tint) + tint };
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |t: f64| { let t = t.rem_euclid(1.0); if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p } };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)].map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn builtin(id: u32) -> &'static str {
    let es = crate::locale::is_es();
    match id {
        1 => "0", 2 => "0.00", 3 => "#,##0", 4 => "#,##0.00", 5 | 6 => if es { "#,##0 \"€\"" } else { "\"$\"#,##0" }, 7 | 8 => if es { "#,##0.00 \"€\"" } else { "\"$\"#,##0.00" },
        9 => "0%", 10 => "0.00%", 11 => "0.00E+00", 12 => "# ?/?", 13 => "# ??/??", 14 => if es { "dd/mm/yyyy" } else { "m/d/yyyy" }, 15 => "d-mmm-yy", 16 => "d-mmm", 17 => "mmm-yy",
        18 => "h:mm AM/PM", 19 => "h:mm:ss AM/PM", 20 => "h:mm", 21 => "h:mm:ss", 22 => if es { "dd/mm/yyyy h:mm" } else { "m/d/yyyy h:mm" }, 37 | 38 => "#,##0;-#,##0", 39 | 40 => "#,##0.00;-#,##0.00",
        41 => "#,##0;-#,##0;\"-\"", 42 => if es { "#,##0 \"€\";-#,##0 \"€\";\"-\" \"€\"" } else { "\"$\"#,##0;-\"$\"#,##0;\"$\"\"-\"" }, 43 => "#,##0.00;-#,##0.00;\"-\"??", 44 => if es { "#,##0.00 \"€\";-#,##0.00 \"€\";\"-\"?? \"€\"" } else { "\"$\"#,##0.00;-\"$\"#,##0.00;\"$\"\"-\"??" },
        45 => "mm:ss", 46 => "[h]:mm:ss", 47 => "mm:ss.0", 48 => "##0.0E+0", 49 => "@", _ => "",
    }
}
fn font(t: &Tree, c: &Colors, s: &mut Style, base: &str) {
    let on = |n: &str| t.kid(n).is_some_and(|k| !matches!(k.attr("val"), Some("0" | "false" | "none")));
    s.bold = on("b"); s.italic = on("i"); s.underline = on("u"); s.strike = on("strike");
    if let Some(z) = t.kid("sz").and_then(|k| k.num("val")) { s.size = if z == 11.0 { 0 } else { (z * 2.0).round() as u16 }; }
    if let Some(n) = t.kid("name").and_then(|k| k.attr("val")) { if n != base { s.font = n.into(); } }
    s.color = c.ink(t.kid("color"));
}
fn border(t: &Tree, c: &Colors) -> [String; 4] {
    [["top", "top"], ["right", "end"], ["bottom", "bottom"], ["left", "start"]].map(|n| {
        let Some(k) = n.iter().find_map(|n| t.kid(n)) else { return String::new() };
        let Some(st) = k.attr("style").filter(|s| *s != "none") else { return String::new() };
        let col = c.get(k.kid("color"));
        format!("{st} {}", if col.is_empty() { "#000000" } else { &col })
    })
}
fn align(t: &Tree, s: &mut Style, lost: &mut Lost) {
    s.align = match t.attr("horizontal").unwrap_or("") { "general" => "", "centerContinuous" | "distributed" => "center", x => x }.into();
    s.valign = match t.attr("vertical").unwrap_or("") { "bottom" => "", "justify" | "distributed" => "center", x => x }.into();
    s.wrap = t.on("wrapText");
    s.indent = t.num("indent").unwrap_or(0.0) as u16;
    if t.num("textRotation").is_some_and(|r| r != 0.0) { lost.add("texto girado"); }
}
#[derive(Default)]
struct Lost(Vec<String>);
impl Lost { fn add(&mut self, s: &str) { if !self.0.iter().any(|x| x == s) { self.0.push(s.into()); } } }

/// Fórmula del archivo a la forma común.
fn clean(f: &str) -> String {
    let mut s = f.trim().trim_start_matches('=').replace("_xlfn._xlws.", "").replace("_xlfn.", "").replace("_xlws.", "").replace("_xlpm.", "").replace("_xludf.", "");
    while let Some(i) = s.find("ANCHORARRAY(") { let Some(j) = s[i..].find(')') else { break }; s = format!("{}{}#{}", &s[..i], &s[i + 12..i + j], &s[i + j + 1..]); }
    s
}

pub fn read(bytes: &[u8]) -> Result<Book, String> {
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { return Err("Es un libro antiguo (.xls) o está protegido con contraseña. Guárdalo como .xlsx sin contraseña".into()); }
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "No es un libro de Excel (.xlsx)")?;
    let root = rels(&mut z, "")?;
    let wb_path = root.values().find(|r| r.0 == "officeDocument").map_or("xl/workbook.xml".to_string(), |r| r.1.clone());
    let wb = tree(&part(&mut z, &wb_path)?.ok_or("No es un libro de Excel (.xlsx)")?)?;
    let wr = rels(&mut z, &wb_path)?;
    let mut lost = Lost::default();
    for n in z.file_names() {
        let n = n.to_lowercase();
        for (k, t) in [("vbaproject", "macros"), ("pivottable", "tablas dinámicas"), ("/comments", "comentarios"), ("threadedcomment", "comentarios"), ("externallink", "vínculos a otros libros"), ("/slicer", "segmentaciones"), ("/ctrlprops", "controles"), ("querytable", "consultas"), ("/timeline", "escalas de tiempo"), ("/richdata/", "tipos de datos enriquecidos"), ("chartsheets/", "hojas de gráfico")] { if n.contains(k) { lost.add(t); } }
    }
    let find = |t: &str| wr.values().find(|r| r.0 == t).map(|r| r.1.clone());
    let mut get = |p: Option<String>| -> Result<Option<Tree>, String> { match p { Some(p) => part(&mut z, &p)?.map(|x| tree(&x)).transpose(), None => Ok(None) } };
    let theme = get(find("theme"))?;
    let st = get(find("styles"))?.unwrap_or_default();
    let shared_path = find("sharedStrings");
    let colors = Colors::new(theme.as_ref(), &st);
    let mut book = Book::empty();
    if let Some(p) = root.values().find(|r| r.0 == "core-properties") { if let Some(b) = part(&mut z, &p.1)? { book.props = Some(b); } }

    // Estilos
    let list = |n: &str| st.kid(n).map_or(&[][..], |t| &t.kids[..]);
    let codes: HashMap<u32, &str> = list("numFmts").iter().filter_map(|n| Some((n.num("numFmtId")? as u32, n.attr("formatCode")?))).collect();
    let base = list("fonts").first().and_then(|f| f.kid("name")?.attr("val")).unwrap_or("").to_string();
    book.base_font = base.clone();
    let mut xfs = Vec::new();
    for x in list("cellXfs") {
        let id = |k: &str| x.num(k).unwrap_or(0.0) as usize;
        let mut s = Style::default();
        if let Some(f) = list("fonts").get(id("fontId")) { font(f, &colors, &mut s, &base); }
        if let Some(f) = list("fills").get(id("fillId")) {
            if f.kid("gradientFill").is_some() { lost.add("rellenos degradados"); }
            if let Some(p) = f.kid("patternFill").filter(|p| !matches!(p.attr("patternType"), None | Some("none"))) {
                if p.attr("patternType") == Some("solid") { s.fill = colors.get(p.kid("fgColor")); } else if id("fillId") != 1 { s.fill = colors.get(p.kid("bgColor")); lost.add("rellenos con trama"); }
            }
        }
        if let Some(b) = list("borders").get(id("borderId")) { s.border = border(b, &colors); if b.on("diagonalUp") || b.on("diagonalDown") { lost.add("bordes en diagonal"); } }
        let n = id("numFmtId") as u32;
        let code = codes.get(&n).copied().unwrap_or(builtin(n));
        s.num = if code.eq_ignore_ascii_case("general") { String::new() } else { code.into() };
        if let Some(a) = x.kid("alignment") { align(a, &mut s, &mut lost); }
        xfs.push(book.style_id(s));
    }
    let dxfs: Vec<Style> = list("dxfs").iter().map(|d| {
        let mut s = Style::default();
        if let Some(f) = d.kid("font") { font(f, &colors, &mut s, &base); }
        if let Some(p) = d.at("fill/patternFill") { let c = colors.get(p.kid("bgColor")); s.fill = if c.is_empty() { colors.get(p.kid("fgColor")) } else { c }; }
        if let Some(b) = d.kid("border") { s.border = border(b, &colors); }
        s
    }).collect();
    let dates: Vec<bool> = book.styles.iter().map(|s| numfmt::is_date(&s.num)).collect();
    let old_days = wb.kid("workbookPr").is_some_and(|p| p.on("date1904"));

    let mut strings: Vec<Rc<str>> = Vec::new();
    if let Some(p) = shared_path { if let Some(x) = part(&mut z, &p)? {
        stream(&x, |t| t.name == "sst", |t| if t.name == "si" { if t.all("r").any(|r| r.kid("rPr").is_some_and(|p| p.kids.iter().any(|k| !matches!(k.name.as_str(), "rFont" | "family" | "charset" | "scheme" | "sz")))) && t.all("r").count() > 1 { lost.add("texto con varios formatos en una celda"); } strings.push(plain_text(&t).into()); })?;
    } }

    // Hojas
    let entries: Vec<(String, String, String)> = wb.kid("sheets").map_or(vec![], |s| s.kids.iter().filter_map(|s| Some((s.attr("name")?.to_string(), s.attr("state").unwrap_or("").to_string(), s.rel()?.to_string()))).collect());
    let mut frozen: Vec<(usize, (u32, u32), Value)> = Vec::new();
    let mut next_chart = 1;
    for (name, state, id) in entries {
        let Some((kind, path)) = wr.get(&id) else { continue };
        if kind != "worksheet" { continue; }
        let Some(xml) = part(&mut z, path)? else { continue };
        let mut sh = Sheet::new(book.sheets.len() as u32 + 1, &name);
        sh.meta.hidden = !state.is_empty() && state != "visible";
        sh.meta.col_width = 64.0;
        sh.meta.row_height = 20.0;
        let mut shared: HashMap<String, (String, u32, u32)> = HashMap::new();
        let mut arrays: Vec<(Rect, (u32, u32))> = Vec::new();
        let mut parts: Vec<Tree> = Vec::new();
        let (mut row, mut col) = (0u32, 0u32);
        let mut first = true;
        let style = |n: Option<f64>| n.and_then(|i| xfs.get(i as usize)).copied().unwrap_or(0);
        stream(&xml, |t| matches!(t.name.as_str(), "worksheet" | "sheetData" | "row"), |t| match t.name.as_str() {
            "row" => {
                row = t.num("r").map_or(if first { 0 } else { row + 1 }, |r| (r as u32).saturating_sub(1));
                first = false;
                col = 0;
                let line = Line { size: t.num("ht").map(|h| (h * 4.0 / 3.0 * 100.0).round() / 100.0), hidden: t.on("hidden"), filtered: false, style: if t.on("customFormat") { style(t.num("s")) } else { 0 } };
                if line != Line::default() && row < formula::MAX_ROWS { sh.meta.rows.insert(row, line); }
            }
            "c" => {
                let at = t.attr("r").and_then(Area::parse).map_or((row, col), |a| (a.r0, a.c0));
                col = at.1 + 1;
                if at.0 >= formula::MAX_ROWS || at.1 >= formula::MAX_COLS { return; }
                let v = t.kid("v").map(|v| v.text.as_str());
                let st = style(t.num("s"));
                let mut value = match t.attr("t") {
                    Some("s") => v.and_then(|v| strings.get(v.trim().parse::<usize>().ok()?)).map_or(Value::Empty, |s| Value::Str(s.clone())),
                    Some("str") => v.map_or("".into(), |v| Value::from(unescape(v))),
                    Some("inlineStr") => t.kid("is").map_or(Value::Empty, |i| Value::from(plain_text(i))),
                    Some("b") => Value::Bool(v == Some("1") || v == Some("true")),
                    Some("e") => Value::Err(v.and_then(E::parse).unwrap_or(E::Value)),
                    Some("d") => v.and_then(iso).map_or(Value::Empty, Value::Num),
                    _ => v.and_then(|v| v.trim().parse().ok()).map_or(Value::Empty, Value::Num),
                };
                if old_days && dates[st as usize] { if let Value::Num(n) = &mut value { *n += DAYS_1904; } }
                let mut f = None;
                if let Some(x) = t.kid("f") {
                    match x.attr("t") {
                        Some("shared") => {
                            let id = x.attr("si").unwrap_or("").to_string();
                            if !x.text.trim().is_empty() { let s = clean(&x.text); shared.insert(id, (s.clone(), at.0, at.1)); f = Some(s); }
                            else if let Some((s, r, c)) = shared.get(&id) { f = Some(formula::shift(s, at.0 as i64 - *r as i64, at.1 as i64 - *c as i64)); }
                        }
                        Some("dataTable") => lost.add("tablas de datos"),
                        kind => {
                            if !x.text.trim().is_empty() { f = Some(clean(&x.text)); }
                            if kind == Some("array") { if let Some(q) = x.attr("ref").and_then(Rect::parse) { if q.0 != q.2 || q.1 != q.3 { arrays.push((q, at)); } } }
                        }
                    }
                }
                let formula = f.map(|s| Rc::new(Formula::new(s)));
                if formula.is_none() && value.is_empty() && st == 0 { return; }
                sh.used = (sh.used.0.max(at.0 + 1), sh.used.1.max(at.1 + 1));
                if let Some(f) = &formula { if f.deps.unknown || f.node.is_none() { frozen.push((book.sheets.len(), at, value.clone())); } }
                sh.cells.insert(at, Cell { value, formula, style: st });
            }
            "worksheet" | "sheetData" => {}
            _ => parts.push(t),
        })?;
        // El resto de una matriz lo vuelve a rellenar su fórmula.
        for (q, at) in arrays { if (q.2 - q.0) as u64 * ((q.3 - q.1) as u64 + 1) > 2_000_000 { continue; } for r in q.0..=q.2 { for c in q.1..=q.3 { if (r, c) != at { if let Some(x) = sh.cells.get_mut(&(r, c)) { if x.formula.is_none() { x.value = Value::Empty; } } } } } }
        let sr = rels(&mut z, path)?;
        let base_row = parts.iter().find(|t| t.name == "sheetFormatPr").cloned().unwrap_or_default();
        if let Some(h) = base_row.num("defaultRowHeight") { sh.meta.row_height = (h * 4.0 / 3.0).round().max(1.0); }
        if let Some(w) = base_row.num("defaultColWidth") { sh.meta.col_width = (w * 7.0).round(); }
        let mut drawing = None;
        for t in &parts {
            let ranges = |t: &Tree| t.attr("sqref").map_or(vec![], |s| s.split_whitespace().filter_map(Rect::parse).collect::<Vec<_>>());
            match t.name.as_str() {
                "sheetPr" => sh.meta.color = colors.get(t.kid("tabColor")),
                "sheetViews" => if let Some(v) = t.kids.first() {
                    sh.meta.grid = !matches!(v.attr("showGridLines"), Some("0" | "false"));
                    if v.on("rightToLeft") { lost.add("hojas de derecha a izquierda"); }
                    if let Some(p) = v.kid("pane") { if matches!(p.attr("state"), Some("frozen" | "frozenSplit")) { sh.meta.freeze = (p.num("ySplit").unwrap_or(0.0) as u32, p.num("xSplit").unwrap_or(0.0) as u32); } }
                },
                "cols" => for c in &t.kids {
                    let (Some(a), Some(b)) = (c.num("min"), c.num("max")) else { continue };
                    let (a, b) = ((a as u32).max(1) - 1, (b as u32).clamp(1, formula::MAX_COLS) - 1);
                    let line = Line { size: c.num("width").map(|w| (w * 7.0).round().max(0.0)), hidden: c.on("hidden"), filtered: false, style: style(c.num("style")) };
                    // Un bloque hasta el final de la hoja cambia el ancho de base, no 16 000 columnas.
                    if b - a > 2000 && !line.hidden { if let Some(w) = line.size { sh.meta.col_width = w; } if line.style != 0 { for i in a..(a + 200).min(b) { sh.meta.cols.insert(i, line.clone()); } } continue; }
                    for i in a..=b { sh.meta.cols.insert(i, line.clone()); }
                },
                "mergeCells" => sh.meta.merges = t.kids.iter().filter_map(|m| Rect::parse(m.attr("ref")?)).filter(|q| q.0 != q.2 || q.1 != q.3).collect(),
                "autoFilter" => if let Some(q) = t.attr("ref").and_then(Rect::parse) {
                    let mut allow = BTreeMap::new();
                    for c in t.all("filterColumn") {
                        let Some(i) = c.num("colId") else { continue };
                        match c.kid("filters") {
                            Some(f) if f.kid("dateGroupItem").is_none() => { let mut v: Vec<String> = f.all("filter").filter_map(|x| x.attr("val").map(String::from)).collect(); if f.on("blank") { v.push(String::new()); } allow.insert(i as u32, v); }
                            _ => lost.add("filtros por condición"),
                        }
                    }
                    if !allow.is_empty() { for (r, l) in sh.meta.rows.range_mut(q.0 + 1..=q.2) { let _ = r; if l.hidden { l.hidden = false; l.filtered = true; } } }
                    sh.meta.filter = Some(Filter { range: q, allow });
                },
                "conditionalFormatting" => for r in t.all("cfRule") { match rule(r, &dxfs, &colors) { Some(mut x) => { x.ranges = ranges(t); sh.meta.rules.push(x); } None => lost.add("algunos formatos condicionales") } },
                "dataValidations" => for v in &t.kids {
                    if v.attr("type") == Some("list") { let f = v.kid("formula1").map(|f| clean(&f.text)).unwrap_or_default(); sh.meta.valid.push(Valid { ranges: ranges(v), list: match f.strip_prefix('"').and_then(|f| f.strip_suffix('"')) { Some(l) => l.replace("\"\"", "\""), None => format!("={f}") } }); }
                    else if v.attr("type").is_some() { lost.add("reglas de validación que no son listas"); }
                },
                "printOptions" | "pageMargins" | "pageSetup" | "headerFooter" => sh.meta.page.push(t.write()),
                "hyperlinks" => lost.add("enlaces"),
                "sheetProtection" => lost.add("protección de hojas"),
                "tableParts" => if !t.kids.is_empty() { lost.add("tablas con nombre"); },
                "rowBreaks" | "colBreaks" => lost.add("saltos de página"),
                "drawing" => drawing = t.rel().and_then(|i| sr.get(i)).map(|r| r.1.clone()),
                "extLst" => { if t.has("sparklineGroups") { lost.add("minigráficos"); } if t.has("dataValidations") { lost.add("listas de validación de otras hojas"); } if t.has("iconSet") { lost.add("algunos formatos condicionales"); } }
                _ => {}
            }
        }
        // La misma regla repetida en varias zonas se queda en una.
        let rules = std::mem::take(&mut sh.meta.rules);
        for r in rules { match sh.meta.rules.last_mut() { Some(l) if Rule { ranges: vec![], ..l.clone() } == (Rule { ranges: vec![], ..r.clone() }) && r.kind != "formula" => l.ranges.extend(r.ranges), _ => sh.meta.rules.push(r) } }
        if let Some(p) = drawing { if let Some(x) = part(&mut z, &p)? {
            let dr = rels(&mut z, &p)?;
            for a in &tree(&x)?.kids {
                let frame = a.kid("graphicFrame").and_then(|g| { let mut v = vec![]; g.deep("chart", &mut v); v.first().and_then(|c| c.rel()).map(String::from) });
                let Some((_, target)) = frame.and_then(|id| dr.get(&id)) else { lost.add(if a.has("pic") { "imágenes" } else { "dibujos" }); continue };
                let Some(x) = part(&mut z, target)? else { continue };
                let Some(mut c) = chart(&tree(&x)?, &mut lost) else { lost.add("algunos tipos de gráfico"); continue };
                (c.x, c.y, c.w, c.h) = place(a, &sh);
                c.id = next_chart;
                next_chart += 1;
                sh.meta.charts.push(c);
            }
        } }
        book.sheets.push(sh);
    }
    if book.sheets.is_empty() { return Err("El libro no tiene hojas".into()); }
    if book.sheets.iter().all(|s| s.meta.hidden) { book.sheets[0].meta.hidden = false; }
    for d in wb.kid("definedNames").map_or(&[][..], |d| &d.kids[..]) {
        let Some(n) = d.attr("name") else { continue };
        if n.starts_with("_xlnm.") { if !n.contains("_FilterDatabase") { lost.add("áreas de impresión"); } continue; }
        if n.starts_with("_xl") || book.names.iter().any(|x| x.name.eq_ignore_ascii_case(n)) { continue; }
        if d.on("hidden") { continue; }
        book.names.push(Name::new(n.into(), clean(&d.text)));
    }
    book.active = wb.at("bookViews/workbookView").and_then(|v| v.num("activeTab")).map_or(0, |n| n as usize).min(book.sheets.len() - 1);
    if book.sheets[book.active].meta.hidden { book.active = book.sheets.iter().position(|s| !s.meta.hidden).unwrap(); }
    book.touch_all();
    book.recalc();
    // Lo que aquí no se sabe calcular conserva el último resultado guardado.
    let mut again = false;
    for (s, at, v) in frozen {
        let c = book.sheets[s].cells.get_mut(&at).unwrap();
        if c.value != Value::Err(E::Name) && c.formula.as_ref().unwrap().node.is_some() { continue; }
        if v != Value::Err(E::Name) { let src = c.formula.as_ref().unwrap().src.clone(); c.formula = Some(Rc::new(Formula::frozen(src))); c.value = v; again = true; }
    }
    if again { book.touch_all(); book.recalc(); }
    book.lost = lost.0;
    Ok(book)
}
fn plain_text(t: &Tree) -> String { unescape(&t.kids.iter().map(|k| match k.name.as_str() { "t" => k.text.clone(), "r" => k.kid("t").map(|t| t.text.clone()).unwrap_or_default(), _ => String::new() }).collect::<String>()) }
fn iso(s: &str) -> Option<f64> {
    let (d, t) = s.trim_end_matches('Z').split_once('T').unwrap_or((s, "0:0:0"));
    let d: Vec<i64> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<f64> = t.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    Some(crate::date::valid(*d.first()?, *d.get(1)?, *d.get(2)?)? + (t.first()? * 3600.0 + t.get(1)? * 60.0 + t.get(2).unwrap_or(&0.0)) / 86400.0)
}
const OPS: [(&str, &str); 8] = [("greaterThan", ">"), ("lessThan", "<"), ("greaterThanOrEqual", ">="), ("lessThanOrEqual", "<="), ("equal", "="), ("notEqual", "<>"), ("between", "between"), ("notBetween", "outside")];
fn rule(r: &Tree, dxfs: &[Style], colors: &Colors) -> Option<Rule> {
    let f: Vec<String> = r.all("formula").map(|f| clean(&f.text)).collect();
    let arg = |i: usize| f.get(i).cloned().unwrap_or_default();
    let mut out = Rule { style: r.num("dxfId").and_then(|i| dxfs.get(i as usize)).cloned().unwrap_or_default(), ..Rule::default() };
    let set = |o: &mut Rule, k: &str, op: &str, a: String, b: String| { o.kind = k.into(); o.op = op.into(); o.a = a; o.b = b; };
    match r.attr("type")? {
        "cellIs" => { let op = r.attr("operator")?; set(&mut out, "cell", OPS.iter().find(|o| o.0 == op)?.1, arg(0), arg(1)); }
        "expression" => set(&mut out, "formula", "", arg(0), String::new()),
        t @ ("containsText" | "notContainsText" | "beginsWith" | "endsWith") => set(&mut out, "text", match t { "containsText" => "contains", "notContainsText" => "without", "beginsWith" => "begins", _ => "ends" }, r.attr("text")?.into(), String::new()),
        "duplicateValues" => out.kind = "dup".into(), "uniqueValues" => out.kind = "unique".into(),
        "top10" => set(&mut out, "top", if r.on("bottom") { "bottom" } else { "top" }, r.attr("rank").unwrap_or("10").into(), if r.on("percent") { "%".into() } else { String::new() }),
        "colorScale" => { out.kind = "scale".into(); out.colors = r.kid("colorScale")?.all("color").map(|c| colors.get(Some(c))).collect(); }
        "dataBar" => { out.kind = "bar".into(); out.colors = vec![colors.get(r.at("dataBar/color"))]; }
        _ => return None,
    }
    Some(out)
}
fn place(a: &Tree, sh: &Sheet) -> (f64, f64, f64, f64) {
    let at = |t: Option<&Tree>| {
        let g = |n: &str| t.and_then(|t| t.kid(n)).and_then(|k| k.text.trim().parse::<f64>().ok()).unwrap_or(0.0);
        (offset(sh, false, g("col") as u32) + g("colOff") / PX_EMU, offset(sh, true, g("row") as u32) + g("rowOff") / PX_EMU)
    };
    let size = |t: Option<&Tree>, x: &str, y: &str| (t.and_then(|t| t.num(x)).unwrap_or(0.0) / PX_EMU, t.and_then(|t| t.num(y)).unwrap_or(0.0) / PX_EMU);
    let (x, y) = if a.name == "absoluteAnchor" { size(a.kid("pos"), "x", "y") } else { at(a.kid("from")) };
    let (w, h) = if a.name == "twoCellAnchor" { let (x2, y2) = at(a.kid("to")); (x2 - x, y2 - y) } else { size(a.kid("ext"), "cx", "cy") };
    (x.round(), y.round(), w.round().max(120.0), h.round().max(80.0))
}
/// Distancia en píxeles hasta el comienzo de una fila o columna.
pub fn offset(sh: &Sheet, rows: bool, n: u32) -> f64 {
    let (lines, base) = if rows { (&sh.meta.rows, sh.meta.row_height) } else { (&sh.meta.cols, sh.meta.col_width) };
    lines.range(..n).fold(n as f64 * base, |t, (_, l)| t - base + if l.hidden || l.filtered { 0.0 } else { l.size.unwrap_or(base) })
}
const CHARTS: [(&str, &str); 6] = [("barChart", "column"), ("lineChart", "line"), ("areaChart", "area"), ("pieChart", "pie"), ("doughnutChart", "doughnut"), ("scatterChart", "scatter")];
fn chart(x: &Tree, lost: &mut Lost) -> Option<Chart> {
    let c = x.kid("chart")?;
    let plot = c.kid("plotArea")?;
    let groups: Vec<&Tree> = plot.kids.iter().filter(|k| k.name.ends_with("Chart")).collect();
    let g = *groups.first()?;
    if groups.len() > 1 { lost.add("gráficos combinados"); }
    let mut kind = CHARTS.iter().find(|k| k.0 == g.name)?.1.to_string();
    if g.kid("barDir").and_then(|b| b.attr("val")) == Some("bar") { kind = "bar".into(); }
    let source = |t: Option<&Tree>| t.and_then(|t| { let mut v = vec![]; t.deep("f", &mut v); v.first().map(|f| clean(&f.text)) });
    let mut out = Chart { kind, stacked: matches!(g.kid("grouping").and_then(|b| b.attr("val")), Some("stacked" | "percentStacked")), ..Chart::default() };
    for s in g.all("ser") {
        let name = s.kid("tx").map(|t| source(Some(t)).map_or_else(|| t.words(), |f| format!("={f}"))).unwrap_or_default();
        if out.labels.is_empty() { out.labels = source(s.kid("cat").or(s.kid("xVal"))).unwrap_or_default(); }
        out.series.push(Series { name, values: source(s.kid("val").or(s.kid("yVal")))? });
    }
    if let Some(t) = c.kid("title") { let mut v = vec![]; t.deep("t", &mut v); out.title = v.iter().map(|t| t.text.as_str()).collect(); }
    Some(out)
}

// ── Escritura ────────────────────────────────────────────────

/// Funciones posteriores a Excel 2007: en el archivo llevan un prefijo.
const NEW: &str = " ACOT ACOTH AGGREGATE ARABIC ARRAYTOTEXT BASE BETA.DIST BETA.INV BINOM.DIST BINOM.DIST.RANGE BINOM.INV BITAND BITLSHIFT BITOR BITRSHIFT BITXOR BYCOL BYROW CEILING.MATH CEILING.PRECISE CHISQ.DIST CHISQ.DIST.RT CHISQ.INV CHISQ.INV.RT CHISQ.TEST CHOOSECOLS CHOOSEROWS COMBINA CONCAT CONFIDENCE.NORM CONFIDENCE.T COT COTH COVARIANCE.P COVARIANCE.S CSC CSCH DAYS DECIMAL DROP ENCODEURL ERF.PRECISE ERFC.PRECISE EXPAND EXPON.DIST F.DIST F.DIST.RT F.INV F.INV.RT F.TEST FLOOR.MATH FLOOR.PRECISE FORECAST.LINEAR FORMULATEXT GAMMA GAMMA.DIST GAMMA.INV GAMMALN.PRECISE GAUSS HSTACK HYPGEOM.DIST IFNA IFS IMCOSH IMCOT IMCSC IMCSCH IMSEC IMSECH IMSINH IMTAN ISFORMULA ISO.CEILING ISOMITTED ISOWEEKNUM LAMBDA LET LOGNORM.DIST LOGNORM.INV MAKEARRAY MAP MAXIFS MINIFS MODE.MULT MODE.SNGL MUNIT NEGBINOM.DIST NETWORKDAYS.INTL NORM.DIST NORM.INV NORM.S.DIST NORM.S.INV NUMBERVALUE PDURATION PERCENTILE.EXC PERCENTILE.INC PERCENTOF PERCENTRANK.EXC PERCENTRANK.INC PERMUTATIONA PHI POISSON.DIST QUARTILE.EXC QUARTILE.INC RANDARRAY RANK.AVG RANK.EQ REDUCE REGEXEXTRACT REGEXREPLACE REGEXTEST RRI SCAN SEC SECH SEQUENCE SHEET SHEETS SINGLE SKEW.P SORTBY STDEV.P STDEV.S SWITCH T.DIST T.DIST.2T T.DIST.RT T.INV T.INV.2T T.TEST TAKE TEXTAFTER TEXTBEFORE TEXTJOIN TEXTSPLIT TOCOL TOROW TRIMRANGE UNICHAR UNICODE UNIQUE VALUETOTEXT VAR.P VAR.S VSTACK WEIBULL.DIST WORKDAY.INTL WRAPCOLS WRAPROWS XLOOKUP XMATCH XOR Z.TEST ";
const ARRAYS: &str = " UNIQUE SORT SORTBY FILTER SEQUENCE RANDARRAY TRANSPOSE MMULT MINVERSE MUNIT FREQUENCY TREND GROWTH LINEST LOGEST TEXTSPLIT VSTACK HSTACK TOCOL TOROW WRAPROWS WRAPCOLS TAKE DROP CHOOSECOLS CHOOSEROWS EXPAND MAP SCAN REDUCE BYROW BYCOL MAKEARRAY LET LAMBDA MODE.MULT TRIMRANGE SPLIT FLATTEN ";
fn listed(list: &str, n: &str) -> bool { list.contains(&format!(" {n} ")) }
/// Fórmula común a la del archivo.
fn stored(src: &str, names: &Set<String>) -> String {
    let Ok(tokens) = formula::lex(src, false) else { return src.into() };
    let scoped = tokens.iter().any(|t| matches!(&t.tok, Tok::Name(None, n) if n == "LET" || n == "LAMBDA"));
    let mut out = String::new();
    let mut at = 0;
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        out.push_str(&src[at..t.start]);
        let raw = &src[t.start..t.end];
        at = t.end;
        match &t.tok {
            Tok::Ref(_, _, true) => out.push_str(&format!("_xlfn.ANCHORARRAY({})", raw.trim_end_matches('#'))),
            Tok::Op("@") => if let Some(n) = tokens.get(i + 1).filter(|n| matches!(n.tok, Tok::Ref(..))) { out.push_str(&format!("_xlfn.SINGLE({})", &src[n.start..n.end])); at = n.end; i += 1; },
            Tok::Name(None, n) => {
                if matches!(n.as_str(), "FILTER" | "SORT") { out.push_str("_xlfn._xlws."); }
                else if listed(NEW, n) { out.push_str("_xlfn."); }
                else if scoped && functions::find(n).is_none() && !names.contains(&n.to_uppercase()) { out.push_str("_xlpm."); }
                out.push_str(raw);
            }
            _ => out.push_str(raw),
        }
        i += 1;
    }
    out + &src[at..]
}
fn multi(n: &Node) -> bool { match n { Node::Ref(_, a) => a.kind != Kind::Cell, Node::Array(_) | Node::Spill(..) | Node::Span(..) => true, _ => false } }
/// Si la fórmula trabaja con matrices y hay que decírselo a Excel.
fn arrayish(n: &Node) -> bool {
    match n {
        Node::Bin(_, a, b) => multi(a) || multi(b) || arrayish(a) || arrayish(b),
        Node::Neg(a) | Node::Percent(a) => multi(a) || arrayish(a),
        Node::Call(name, f, args) => listed(ARRAYS, name) || args.iter().any(arrayish) || (args.iter().any(multi) && match f.map(|f| &f.run) { Some(Run::Each(_) | Run::Raw(_)) => true, Some(Run::Lazy(_)) => args.first().is_some_and(multi), _ => false }),
        Node::Apply(..) | Node::Spill(..) => true,
        _ => false,
    }
}
fn number(n: f64) -> String { if n != 0.0 && !(1e-5..1e15).contains(&n.abs()) { format!("{n:E}") } else { n.to_string() } }
fn sqref(v: &[Rect]) -> String { v.iter().map(|q| q.area().text()).collect::<Vec<_>>().join(" ") }
fn rgb(c: &str) -> String { format!("rgb=\"FF{}\"", c.trim_start_matches('#').to_uppercase()) }
fn cell_ref(r: u32, c: u32) -> String { format!("{}{}", col_name(c), r + 1) }

#[derive(Default)]
struct Table { ids: HashMap<String, usize>, items: Vec<String> }
impl Table { fn id(&mut self, s: String) -> usize { if let Some(i) = self.ids.get(&s) { return *i; } self.items.push(s.clone()); self.ids.insert(s, self.items.len() - 1); self.items.len() - 1 } }
fn font_xml(s: &Style, base: &str, dxf: bool) -> String {
    let mut o = String::from("<font>");
    for (on, t) in [(s.bold, "<b/>"), (s.italic, "<i/>"), (s.strike, "<strike/>"), (s.underline, "<u/>")] { if on { o.push_str(t); } }
    if !dxf || s.size > 0 { o.push_str(&format!("<sz val=\"{}\"/>", if s.size == 0 { 11.0 } else { s.size as f64 / 2.0 })); }
    if !s.color.is_empty() { o.push_str(&format!("<color {}/>", rgb(&s.color))); } else if !dxf { o.push_str("<color theme=\"1\"/>"); }
    if !dxf || !s.font.is_empty() { o.push_str(&format!("<name val=\"{}\"/><family val=\"2\"/>", esc(if s.font.is_empty() { base } else { &s.font }))); }
    o + "</font>"
}
fn border_xml(b: &[String; 4]) -> String {
    let side = |n: &str, v: &str| match v.split_once(' ') { Some((st, c)) => format!("<{n} style=\"{st}\"><color {}/></{n}>", rgb(c)), None => format!("<{n}/>") };
    format!("<border>{}{}{}{}</border>", side("left", &b[3]), side("right", &b[1]), side("top", &b[0]), side("bottom", &b[2]))
}
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

pub fn write(book: &Book) -> Result<Vec<u8>, String> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut types = String::new();
    let mut add = |path: &str, body: String, kind: &str| -> Result<(), String> {
        z.start_file(path, opt).and_then(|_| z.write_all(body.as_bytes()).map_err(Into::into)).map_err(|e| e.to_string())?;
        if !kind.is_empty() { types.push_str(&format!("<Override PartName=\"/{path}\" ContentType=\"application/vnd.openxmlformats-{kind}+xml\"/>")); }
        Ok(())
    };
    let names: Set<String> = book.names.iter().map(|n| n.name.to_uppercase()).collect();
    let base = if book.base_font.is_empty() { "Calibri" } else { &book.base_font };

    // Estilos
    let (mut fonts, mut fills, mut borders, mut codes) = (Table::default(), Table::default(), Table::default(), Table::default());
    fonts.id(font_xml(&Style::default(), base, false));
    fills.id("<fill><patternFill patternType=\"none\"/></fill>".into());
    fills.id("<fill><patternFill patternType=\"gray125\"/></fill>".into());
    let mut xfs = String::new();
    for s in &book.styles {
        let f = fonts.id(font_xml(s, base, false));
        let l = if s.fill.is_empty() { 0 } else { fills.id(format!("<fill><patternFill patternType=\"solid\"><fgColor {}/><bgColor indexed=\"64\"/></patternFill></fill>", rgb(&s.fill))) };
        let b = borders.id(border_xml(&s.border));
        let n = if s.num.is_empty() { 0 } else { (1..50).find(|i| *i != 14 && *i != 22 && !(5..=8).contains(i) && !(37..=44).contains(i) && builtin(*i) == s.num).unwrap_or_else(|| 164 + codes.id(s.num.clone()) as u32) };
        let mut al = String::new();
        if !s.align.is_empty() { al.push_str(&format!(" horizontal=\"{}\"", esc(&s.align))); }
        if !s.valign.is_empty() { al.push_str(&format!(" vertical=\"{}\"", esc(&s.valign))); }
        if s.wrap { al.push_str(" wrapText=\"1\""); }
        if s.indent > 0 { al.push_str(&format!(" indent=\"{}\"", s.indent)); }
        xfs.push_str(&format!("<xf numFmtId=\"{n}\" fontId=\"{f}\" fillId=\"{l}\" borderId=\"{b}\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"{}", if al.is_empty() { "/>".into() } else { format!(" applyAlignment=\"1\"><alignment{al}/></xf>") }));
    }
    let mut dxfs = Table::default();

    // Hojas
    let mut strings = Table::default();
    let mut uses = 0usize;
    let mut dynamic = false;
    let mut charts = 0;
    let mut wb_rels = String::new();
    let mut wb_sheets = String::new();
    for (i, sh) in book.sheets.iter().enumerate() {
        let m = &sh.meta;
        let n = i + 1;
        let mut x = format!("{HEAD}<worksheet xmlns=\"{MAIN}\" xmlns:r=\"{REL}\">");
        if !m.color.is_empty() { x.push_str(&format!("<sheetPr><tabColor {}/></sheetPr>", rgb(&m.color))); }
        x.push_str(&format!("<sheetViews><sheetView{}{} workbookViewId=\"0\">", if m.grid { "" } else { " showGridLines=\"0\"" }, if i == book.active { " tabSelected=\"1\"" } else { "" }));
        if m.freeze != (0, 0) {
            let (r, c) = m.freeze;
            x.push_str(&format!("<pane{}{} topLeftCell=\"{}\" activePane=\"{}\" state=\"frozen\"/>", if c > 0 { format!(" xSplit=\"{c}\"") } else { String::new() }, if r > 0 { format!(" ySplit=\"{r}\"") } else { String::new() }, cell_ref(r, c), match (r > 0, c > 0) { (true, true) => "bottomRight", (true, _) => "bottomLeft", _ => "topRight" }));
        }
        x.push_str(&format!("</sheetView></sheetViews><sheetFormatPr defaultColWidth=\"{}\" defaultRowHeight=\"{}\" customHeight=\"1\"/>", m.col_width / 7.0, m.row_height * 0.75));
        if !m.cols.is_empty() {
            x.push_str("<cols>");
            for (c, l) in &m.cols { x.push_str(&format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\"{2}{3}{4}/>", c + 1, l.size.unwrap_or(m.col_width) / 7.0, if l.size.is_some() { " customWidth=\"1\"" } else { "" }, if l.hidden { " hidden=\"1\"" } else { "" }, if l.style > 0 { format!(" style=\"{}\"", l.style) } else { String::new() })); }
            x.push_str("</cols>");
        }
        x.push_str("<sheetData>");
        let mut rows: BTreeMap<u32, Vec<u32>> = m.rows.keys().map(|r| (*r, vec![])).collect();
        for (r, c) in sh.cells.keys() { rows.entry(*r).or_default().push(*c); }
        for (r, c) in sh.spill.keys() { if !sh.cells.contains_key(&(*r, *c)) { rows.entry(*r).or_default().push(*c); } }
        for (r, mut cs) in rows {
            cs.sort_unstable();
            let l = m.rows.get(&r).cloned().unwrap_or_default();
            x.push_str(&format!("<row r=\"{}\"{}{}{}>", r + 1, l.size.map_or(String::new(), |h| format!(" ht=\"{}\" customHeight=\"1\"", h * 0.75)), if l.hidden || l.filtered { " hidden=\"1\"" } else { "" }, if l.style > 0 { format!(" s=\"{}\" customFormat=\"1\"", l.style) } else { String::new() }));
            for c in cs {
                let cell = sh.cells.get(&(r, c));
                let v = sh.value(r, c);
                let f = cell.and_then(|c| c.formula.as_ref());
                let st = cell.map_or(0, |c| c.style);
                x.push_str(&format!("<c r=\"{}\"", cell_ref(r, c)));
                if st > 0 { x.push_str(&format!(" s=\"{st}\"")); }
                let (kind, body) = match &v {
                    Value::Empty => ("", String::new()),
                    Value::Num(n) => ("", format!("<v>{}</v>", number(*n))),
                    Value::Bool(b) => (" t=\"b\"", format!("<v>{}</v>", *b as u8)),
                    Value::Err(e) => (" t=\"e\"", format!("<v>{}</v>", if *e == E::Cycle { "#REF!" } else { e.text() })),
                    Value::Str(s) if f.is_some() => (" t=\"str\"", format!("<v>{}</v>", esc_cell(s))),
                    Value::Str(s) => { uses += 1; (" t=\"s\"", format!("<v>{}</v>", strings.id(s.to_string()))) }
                };
                let mut ftext = String::new();
                if let Some(f) = f {
                    let src = esc(&stored(&f.src, &names));
                    let anchor = sh.anchors.get(&(r, c));
                    if anchor.is_some() || f.node.as_ref().is_some_and(arrayish) {
                        dynamic = true;
                        x.push_str(" cm=\"1\"");
                        let (h, w) = anchor.copied().unwrap_or((1, 1));
                        ftext = format!("<f t=\"array\" ref=\"{}\">{src}</f>", Rect(r, c, r + h - 1, c + w - 1).area().text());
                    } else { ftext = format!("<f>{src}</f>"); }
                }
                x.push_str(kind);
                if ftext.is_empty() && body.is_empty() { x.push_str("/>"); } else { x.push('>'); x.push_str(&ftext); x.push_str(&body); x.push_str("</c>"); }
            }
            x.push_str("</row>");
        }
        x.push_str("</sheetData>");
        if let Some(f) = &m.filter {
            x.push_str(&format!("<autoFilter ref=\"{}\">", f.range.area().text()));
            for (c, v) in &f.allow { x.push_str(&format!("<filterColumn colId=\"{c}\"><filters{}>{}</filters></filterColumn>", if v.iter().any(String::is_empty) { " blank=\"1\"" } else { "" }, v.iter().filter(|s| !s.is_empty()).map(|s| format!("<filter val=\"{}\"/>", esc(s))).collect::<String>())); }
            x.push_str("</autoFilter>");
        }
        if !m.merges.is_empty() { x.push_str(&format!("<mergeCells count=\"{}\">{}</mergeCells>", m.merges.len(), m.merges.iter().map(|q| format!("<mergeCell ref=\"{}\"/>", q.area().text())).collect::<String>())); }
        for (k, r) in m.rules.iter().enumerate() { x.push_str(&format!("<conditionalFormatting sqref=\"{}\">{}</conditionalFormatting>", sqref(&r.ranges), rule_xml(r, k + 1, &mut dxfs, base, &names))); }
        if !m.valid.is_empty() {
            x.push_str(&format!("<dataValidations count=\"{}\">", m.valid.len()));
            for v in &m.valid { x.push_str(&format!("<dataValidation type=\"list\" allowBlank=\"1\" showErrorMessage=\"1\" sqref=\"{}\"><formula1>{}</formula1></dataValidation>", sqref(&v.ranges), esc(&match v.list.strip_prefix('=') { Some(f) => stored(f, &names), None => format!("\"{}\"", v.list.replace('"', "\"\"")) }))); }
            x.push_str("</dataValidations>");
        }
        for t in ["<printOptions", "<pageMargins", "<pageSetup", "<headerFooter"] { for p in m.page.iter().filter(|p| p.starts_with(t)) { x.push_str(p); } }
        if !m.charts.is_empty() {
            x.push_str("<drawing r:id=\"rId1\"/>");
            let mut d = format!("{HEAD}<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">");
            let mut dr = String::new();
            for (k, c) in m.charts.iter().enumerate() {
                charts += 1;
                let find = |rows: bool, px: f64| { let max = if rows { formula::MAX_ROWS } else { formula::MAX_COLS }; let (mut lo, mut hi) = (0, max - 1); while lo < hi { let mid = (lo + hi).div_ceil(2); if offset(sh, rows, mid) <= px { lo = mid; } else { hi = mid - 1; } } (lo, ((px - offset(sh, rows, lo)) * PX_EMU).max(0.0) as i64) };
                let ((col, co), (row, ro)) = (find(false, c.x), find(true, c.y));
                d.push_str(&format!("<xdr:oneCellAnchor><xdr:from><xdr:col>{col}</xdr:col><xdr:colOff>{co}</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>{ro}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"Gráfico {}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"{REL}\" r:id=\"rId{}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>", (c.w * PX_EMU) as i64, (c.h * PX_EMU) as i64, k + 2, k + 1, k + 1));
                dr.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{REL}/chart\" Target=\"../charts/chart{charts}.xml\"/>", k + 1));
                add(&format!("xl/charts/chart{charts}.xml"), chart_xml(book, i, c), "officedocument.drawingml.chart")?;
            }
            add(&format!("xl/drawings/drawing{n}.xml"), d + "</xdr:wsDr>", "officedocument.drawing")?;
            add(&format!("xl/drawings/_rels/drawing{n}.xml.rels"), relations(&dr), "")?;
            add(&format!("xl/worksheets/_rels/sheet{n}.xml.rels"), relations(&format!("<Relationship Id=\"rId1\" Type=\"{REL}/drawing\" Target=\"../drawings/drawing{n}.xml\"/>")), "")?;
        }
        x.push_str("</worksheet>");
        add(&format!("xl/worksheets/sheet{n}.xml"), x, "officedocument.spreadsheetml.worksheet")?;
        wb_rels.push_str(&format!("<Relationship Id=\"rId{n}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"));
        wb_sheets.push_str(&format!("<sheet name=\"{}\" sheetId=\"{n}\"{} r:id=\"rId{n}\"/>", esc(&m.name), if m.hidden { " state=\"hidden\"" } else { "" }));
    }
    let list = |tag: &str, v: &[String]| format!("<{tag} count=\"{}\">{}</{tag}>", v.len(), v.concat());
    let fmts = if codes.items.is_empty() { String::new() } else { format!("<numFmts count=\"{}\">{}</numFmts>", codes.items.len(), codes.items.iter().enumerate().map(|(i, c)| format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", 164 + i, esc(c))).collect::<String>()) };
    add("xl/styles.xml", format!("{HEAD}<styleSheet xmlns=\"{MAIN}\">{fmts}{}{}{}<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{xfs}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>{}</styleSheet>", list("fonts", &fonts.items), list("fills", &fills.items), list("borders", &borders.items), book.styles.len(), list("dxfs", &dxfs.items)), "officedocument.spreadsheetml.styles")?;
    add("xl/sharedStrings.xml", format!("{HEAD}<sst xmlns=\"{MAIN}\" count=\"{uses}\" uniqueCount=\"{}\">{}</sst>", strings.items.len(), strings.items.iter().map(|s| format!("<si><t xml:space=\"preserve\">{}</t></si>", esc_cell(s))).collect::<String>()), "officedocument.spreadsheetml.sharedStrings")?;
    let k = book.sheets.len();
    wb_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"{REL}/sharedStrings\" Target=\"sharedStrings.xml\"/>", k + 1, k + 2));
    if dynamic {
        // Marca de Excel para las matrices que se desbordan solas.
        add("xl/metadata.xml", format!("{HEAD}<metadata xmlns=\"{MAIN}\" xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\"><metadataTypes count=\"1\"><metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/></metadataTypes><futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}}\"><xda:dynamicArrayProperties fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>"), "officedocument.spreadsheetml.sheetMetadata")?;
        wb_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{REL}/sheetMetadata\" Target=\"metadata.xml\"/>", k + 3));
    }
    let mut defined: String = book.names.iter().map(|n| format!("<definedName name=\"{}\">{}</definedName>", esc(&n.name), esc(&stored(&n.src, &names)))).collect();
    for (i, s) in book.sheets.iter().enumerate() { if let Some(f) = &s.meta.filter { let mut a = f.range.area(); a.abs = [true; 4]; defined.push_str(&format!("<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{i}\" hidden=\"1\">{}!{}</definedName>", esc(&formula::quote_sheet(&s.meta.name)), a.text())); } }
    if !defined.is_empty() { defined = format!("<definedNames>{defined}</definedNames>"); }
    add("xl/workbook.xml", format!("{HEAD}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><bookViews><workbookView activeTab=\"{}\"/></bookViews><sheets>{wb_sheets}</sheets>{defined}<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>", book.active), "officedocument.spreadsheetml.sheet.main")?;
    add("xl/_rels/workbook.xml.rels", relations(&wb_rels), "")?;
    let mut top = format!("<Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/>");
    if let Some(p) = book.props.as_ref().and_then(|p| String::from_utf8(p.clone()).ok()) {
        add("docProps/core.xml", p, "package.core-properties")?;
        top.push_str("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>");
    }
    add("_rels/.rels", relations(&top), "")?;
    let types = format!("{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{types}</Types>");
    z.start_file("[Content_Types].xml", opt).and_then(|_| z.write_all(types.as_bytes()).map_err(Into::into)).map_err(|e| e.to_string())?;
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
fn relations(body: &str) -> String { format!("{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>") }
fn rule_xml(r: &Rule, priority: usize, dxfs: &mut Table, base: &str, names: &Set<String>) -> String {
    let first = r.ranges.first().map_or("A1".into(), |q| cell_ref(q.0, q.1));
    let fx = |s: &str| format!("<formula>{}</formula>", esc(&stored(s, names)));
    let mut dxf = || {
        let s = &r.style;
        let mut x = String::from("<dxf>");
        if s.bold || s.italic || s.strike || s.underline || !s.color.is_empty() { x.push_str(&font_xml(&Style { size: 0, font: String::new(), ..s.clone() }, base, true)); }
        if !s.fill.is_empty() { x.push_str(&format!("<fill><patternFill patternType=\"solid\"><bgColor {}/></patternFill></fill>", rgb(&s.fill))); }
        dxfs.id(x + "</dxf>")
    };
    let quoted = format!("\"{}\"", r.a.replace('"', "\"\""));
    match r.kind.as_str() {
        "cell" => { let two = matches!(r.op.as_str(), "between" | "outside"); format!("<cfRule type=\"cellIs\" dxfId=\"{}\" priority=\"{priority}\" operator=\"{}\">{}{}</cfRule>", dxf(), OPS.iter().find(|o| o.1 == r.op).map_or("equal", |o| o.0), fx(&r.a), if two { fx(&r.b) } else { String::new() }) }
        "text" => {
            let n = r.a.chars().count();
            let (t, op, f) = match r.op.as_str() {
                "without" => ("notContainsText", "notContains", format!("ISERROR(SEARCH({quoted},{first}))")), "begins" => ("beginsWith", "beginsWith", format!("LEFT({first},{n})={quoted}")),
                "ends" => ("endsWith", "endsWith", format!("RIGHT({first},{n})={quoted}")), _ => ("containsText", "containsText", format!("NOT(ISERROR(SEARCH({quoted},{first})))")),
            };
            format!("<cfRule type=\"{t}\" dxfId=\"{}\" priority=\"{priority}\" operator=\"{op}\" text=\"{}\">{}</cfRule>", dxf(), esc(&r.a), fx(&f))
        }
        "dup" => format!("<cfRule type=\"duplicateValues\" dxfId=\"{}\" priority=\"{priority}\"/>", dxf()),
        "unique" => format!("<cfRule type=\"uniqueValues\" dxfId=\"{}\" priority=\"{priority}\"/>", dxf()),
        "top" => format!("<cfRule type=\"top10\" dxfId=\"{}\" priority=\"{priority}\"{}{} rank=\"{}\"/>", dxf(), if r.b == "%" { " percent=\"1\"" } else { "" }, if r.op == "bottom" { " bottom=\"1\"" } else { "" }, esc(&r.a)),
        "scale" => { let mid = r.colors.len() > 2; format!("<cfRule type=\"colorScale\" priority=\"{priority}\"><colorScale><cfvo type=\"min\"/>{}<cfvo type=\"max\"/>{}</colorScale></cfRule>", if mid { "<cfvo type=\"percentile\" val=\"50\"/>" } else { "" }, r.colors.iter().take(3).map(|c| format!("<color {}/>", rgb(c))).collect::<String>()) }
        "bar" => format!("<cfRule type=\"dataBar\" priority=\"{priority}\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color {}/></dataBar></cfRule>", rgb(r.colors.first().map_or("#0f9bb5", |c| c))),
        _ => format!("<cfRule type=\"expression\" dxfId=\"{}\" priority=\"{priority}\">{}</cfRule>", dxf(), fx(&r.a)),
    }
}
/// Valores de un rango escrito como en los gráficos: `Hoja1!$A$2:$A$9`.
pub fn range_values(book: &Book, sheet: usize, src: &str) -> Vec<(Value, u32)> {
    let Ok(tokens) = formula::lex(src, false) else { return vec![] };
    let mut out = vec![];
    for t in tokens { if let Tok::Ref(s, a, _) = t.tok {
        let Some(si) = s.map_or(Some(sheet), |n| book.sheet_named(&n)) else { continue };
        let sh = &book.sheets[si];
        let (r1, c1) = (a.r1.min(sh.used.0.max(a.r0 + 1) - 1), a.c1.min(sh.used.1.max(a.c0 + 1) - 1));
        for r in a.r0..=r1 { for c in a.c0..=c1 { if out.len() >= 20_000 { return out; } if sh.meta.row_filtered(r) { continue; } out.push((sh.value(r, c), sh.style_at(r, c))); } }
    } }
    out
}
pub const PALETTE: [&str; 8] = ["#0b8aa3", "#f47230", "#6a4ce2", "#f2a600", "#ee7fac", "#008a17", "#257de0", "#ec4647"];
fn chart_xml(book: &Book, sheet: usize, c: &Chart) -> String {
    let cache = |src: &str, text: bool| {
        let v = range_values(book, sheet, src);
        let pts: String = v.iter().enumerate().filter_map(|(i, (v, st))| { let t = if text { numfmt::format(v, &book.styles[*st as usize].num).text } else { match v { Value::Num(n) => number(*n), _ => return None } }; Some(format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", esc(&t))) }).collect();
        if text { format!("<c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val=\"{}\"/>{pts}</c:strCache></c:strRef>", esc(src), v.len()) }
        else { format!("<c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>{pts}</c:numCache></c:numRef>", esc(src), v.len()) }
    };
    let round = matches!(c.kind.as_str(), "pie" | "doughnut");
    let scatter = c.kind == "scatter";
    let mut ser = String::new();
    for (i, s) in c.series.iter().enumerate() {
        let color = PALETTE[i % PALETTE.len()].trim_start_matches('#').to_uppercase();
        let fill = format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>");
        let tx = match s.name.strip_prefix('=') { Some(f) => format!("<c:tx>{}</c:tx>", cache(f, true)), None if s.name.is_empty() => String::new(), None => format!("<c:tx><c:v>{}</c:v></c:tx>", esc(&s.name)) };
        let look = match c.kind.as_str() {
            "pie" | "doughnut" => { let n = range_values(book, sheet, &s.values).len().min(100); (0..n).map(|k| format!("<c:dPt><c:idx val=\"{k}\"/><c:bubble3D val=\"0\"/><c:spPr><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></c:spPr></c:dPt>", PALETTE[k % 8].trim_start_matches('#').to_uppercase())).collect() }
            "line" => format!("<c:spPr><a:ln w=\"28575\">{fill}</a:ln></c:spPr><c:marker><c:symbol val=\"none\"/></c:marker>"),
            "scatter" => format!("<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr><c:marker><c:symbol val=\"circle\"/><c:size val=\"7\"/><c:spPr>{fill}</c:spPr></c:marker>"),
            "area" => format!("<c:spPr>{fill}</c:spPr>"), _ => format!("<c:spPr>{fill}</c:spPr><c:invertIfNegative val=\"0\"/>"),
        };
        let cat = if c.labels.is_empty() { String::new() } else if scatter { format!("<c:xVal>{}</c:xVal>", cache(&c.labels, false)) } else { format!("<c:cat>{}</c:cat>", cache(&c.labels, true)) };
        let (v, tail) = if scatter { ("yVal", "<c:smooth val=\"0\"/>") } else { ("val", if c.kind == "line" { "<c:smooth val=\"0\"/>" } else { "" }) };
        ser.push_str(&format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>{tx}{look}{cat}<c:{v}>{}</c:{v}>{tail}</c:ser>", cache(&s.values, false)));
    }
    let group = if c.stacked { "stacked" } else { "standard" };
    let ax = "<c:axId val=\"111\"/><c:axId val=\"222\"/>";
    let plot = match c.kind.as_str() {
        "pie" => format!("<c:pieChart><c:varyColors val=\"1\"/>{ser}<c:firstSliceAng val=\"0\"/></c:pieChart>"),
        "doughnut" => format!("<c:doughnutChart><c:varyColors val=\"1\"/>{ser}<c:firstSliceAng val=\"0\"/><c:holeSize val=\"60\"/></c:doughnutChart>"),
        "scatter" => format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{ser}{ax}</c:scatterChart>"),
        "line" => format!("<c:lineChart><c:grouping val=\"{group}\"/><c:varyColors val=\"0\"/>{ser}<c:marker val=\"1\"/>{ax}</c:lineChart>"),
        "area" => format!("<c:areaChart><c:grouping val=\"{group}\"/><c:varyColors val=\"0\"/>{ser}{ax}</c:areaChart>"),
        k => format!("<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>{ser}<c:gapWidth val=\"60\"/>{}{ax}</c:barChart>", if k == "bar" { "bar" } else { "col" }, if c.stacked { "stacked" } else { "clustered" }, if c.stacked { "<c:overlap val=\"100\"/>" } else { "" }),
    };
    let (p1, p2) = if c.kind == "bar" { ("l", "b") } else { ("b", "l") };
    let axis = |tag: &str, id: u32, cross: u32, pos: &str, grid: bool| format!("<c:{tag}><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"{}\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{pos}\"/>{}<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{cross}\"/>{}</c:{tag}>", if c.kind == "bar" && id == 111 { "maxMin" } else { "minMax" }, if grid { "<c:majorGridlines><c:spPr><a:ln w=\"6350\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>" } else { "" }, if tag == "valAx" { format!("<c:crossBetween val=\"{}\"/>", if scatter { "midCat" } else { "between" }) } else { String::new() });
    let axes = if round { String::new() } else { axis(if scatter { "valAx" } else { "catAx" }, 111, 222, p1, false) + &axis("valAx", 222, 111, p2, true) };
    let title = if c.title.is_empty() { "<c:autoTitleDeleted val=\"1\"/>".to_string() } else { format!("<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:rPr lang=\"es\" sz=\"1400\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>", esc(&c.title)) };
    let legend = if round || c.series.len() > 1 { "<c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend>" } else { "" };
    format!("{HEAD}<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{REL}\"><c:roundedCorners val=\"0\"/><c:chart>{title}<c:plotArea><c:layout/>{plot}{axes}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>")
}
