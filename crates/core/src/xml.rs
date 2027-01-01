//! Lectura de XML en un árbol pequeño y escritura con caracteres escapados.

use quick_xml::{events::{BytesStart, Event}, Reader};

#[derive(Clone, Debug, Default)]
pub struct Tree { pub name: String, pub attrs: Vec<(String, String)>, pub kids: Vec<Tree>, pub text: String }
impl Tree {
    pub fn attr(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str()) }
    /// Atributo de relación (`r:id`), con cualquier prefijo.
    pub fn rel(&self) -> Option<&str> { self.attrs.iter().find(|a| a.0.ends_with(":id") || a.0.ends_with(":embed")).map(|a| a.1.as_str()) }
    pub fn num(&self, k: &str) -> Option<f64> { self.attr(k)?.parse().ok() }
    pub fn on(&self, k: &str) -> bool { matches!(self.attr(k), Some("1" | "true")) }
    pub fn kid(&self, n: &str) -> Option<&Tree> { self.kids.iter().find(|k| k.name == n) }
    pub fn all<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Tree> { self.kids.iter().filter(move |k| k.name == n) }
    pub fn at(&self, path: &str) -> Option<&Tree> { path.split('/').try_fold(self, |t, n| t.kid(n)) }
    pub fn deep<'a>(&'a self, n: &str, out: &mut Vec<&'a Tree>) { for k in &self.kids { if k.name == n { out.push(k); } k.deep(n, out); } }
    pub fn has(&self, n: &str) -> bool { self.kids.iter().any(|k| k.name == n || k.has(n)) }
    pub fn words(&self) -> String { self.text.clone() + &self.kids.iter().map(Tree::words).collect::<String>() }
    /// Lo vuelve a escribir, sin relaciones con otros archivos.
    pub fn write(&self) -> String {
        let attrs: String = self.attrs.iter().filter(|a| !a.0.contains(':')).map(|a| format!(" {}=\"{}\"", a.0, esc(&a.1))).collect();
        format!("<{}{attrs}>{}{}</{}>", self.name, esc(&self.text), self.kids.iter().map(Tree::write).collect::<String>(), self.name)
    }
}
pub type Xml<'a> = Reader<&'a [u8]>;
fn bad(e: impl std::fmt::Display) -> String { format!("El archivo está dañado ({e})") }
fn open(e: &BytesStart) -> Result<Tree, String> {
    let mut t = Tree { name: String::from_utf8_lossy(e.local_name().as_ref()).into_owned(), ..Tree::default() };
    for a in e.attributes().with_checks(false) {
        let a = a.map_err(bad)?;
        t.attrs.push((String::from_utf8_lossy(a.key.as_ref()).into_owned(), a.unescape_value().map_err(bad)?.into_owned()));
    }
    Ok(t)
}
/// Recorre un documento. `f` recibe cada elemento que empieza y decide si se lee entero (`Some`) o se entra en él.
pub fn stream(xml: &[u8], enter: impl Fn(&Tree) -> bool, mut f: impl FnMut(Tree)) -> Result<(), String> {
    let mut r: Xml = Reader::from_reader(xml);
    loop {
        match r.read_event().map_err(bad)? {
            Event::Start(e) => { let mut t = open(&e)?; if !enter(&t) { fill(&mut r, &mut t, 0)?; } f(t); }
            Event::Empty(e) => f(open(&e)?),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}
fn fill(r: &mut Xml, t: &mut Tree, depth: u32) -> Result<(), String> {
    if depth > 200 { return Err(bad("demasiados niveles")); }
    loop {
        match r.read_event().map_err(bad)? {
            Event::Start(e) => { let mut k = open(&e)?; fill(r, &mut k, depth + 1)?; t.kids.push(k); }
            Event::Empty(e) => t.kids.push(open(&e)?),
            Event::Text(e) => t.text.push_str(&e.decode().map_err(bad)?),
            Event::CData(e) => t.text.push_str(&String::from_utf8_lossy(&e)),
            Event::GeneralRef(e) => match e.resolve_char_ref() { Ok(Some(c)) => t.text.push(c), _ => t.text.push_str(match &*e.decode().map_err(bad)? { "lt" => "<", "gt" => ">", "amp" => "&", "quot" => "\"", "apos" => "'", _ => "" }) },
            Event::End(_) => return Ok(()),
            Event::Eof => return Err(bad("se corta antes de terminar")),
            _ => {}
        }
    }
}
pub fn tree(xml: &[u8]) -> Result<Tree, String> {
    let mut out = None;
    stream(xml, |_| false, |t| { out.get_or_insert(t); })?;
    out.ok_or_else(|| bad("vacío"))
}
/// `_x000D_` es un carácter que XML no admite.
pub fn unescape(s: &str) -> String {
    if s.contains('\r') { return unescape(&s.replace("\r\n", "\n").replace('\r', "\n")); }
    if !s.contains("_x") { return s.into(); }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("_x") {
        out.push_str(&rest[..i]);
        match rest.get(i + 2..i + 6).filter(|_| rest[i..].as_bytes().get(6) == Some(&b'_')).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
            Some(c) => { out.push(c); rest = &rest[i + 7..]; }
            None => { out.push_str("_x"); rest = &rest[i + 2..]; }
        }
    }
    out.push_str(rest);
    if out.contains('\r') { out.replace("\r\n", "\n").replace('\r', "\n") } else { out }
}
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '&' => out.push_str("&amp;"), '"' => out.push_str("&quot;"),
            '\n' | '\t' => out.push(c),
            c if (c as u32) < 32 || c == '\u{fffe}' || c == '\u{ffff}' => out.push_str(&format!("_x{:04X}_", c as u32)),
            c => out.push(c),
        }
    }
    out
}
/// Texto de celda: también protege lo que parece un escape.
pub fn esc_cell(s: &str) -> String {
    if !s.contains("_x") { return esc(s); }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("_x") {
        out.push_str(&esc(&rest[..i]));
        let code = rest.as_bytes().get(i + 6) == Some(&b'_') && rest.get(i + 2..i + 6).is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        out.push_str(if code { "_x005F_x" } else { "_x" });
        rest = &rest[i + 2..];
    }
    out + &esc(rest)
}
