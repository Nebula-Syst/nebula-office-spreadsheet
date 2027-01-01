//! Idioma de números, fechas y fórmulas. El archivo se guarda siempre en la forma común (inglés).

use std::cell::Cell;

thread_local! {
    static ES: Cell<bool> = const { Cell::new(true) };
    static NOW: Cell<f64> = const { Cell::new(46000.0) };
    static SEED: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
}
pub fn set_es(on: bool) { ES.with(|c| c.set(on)) }
pub fn is_es() -> bool { ES.with(Cell::get) }
/// Fecha y hora locales, que pone la interfaz en cada llamada.
pub fn set_now(serial: f64) { NOW.with(|c| c.set(serial)) }
pub fn now() -> f64 { NOW.with(Cell::get) }
pub fn seed(n: u64) { SEED.with(|c| c.set(c.get() ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)) }
pub fn random() -> f64 {
    SEED.with(|c| {
        let s = c.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        c.set(s);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    })
}

pub fn decimal() -> char { if is_es() { ',' } else { '.' } }
pub fn thousands() -> char { if is_es() { '.' } else { ',' } }
pub fn bool_text(b: bool) -> &'static str {
    match (is_es(), b) { (true, true) => "VERDADERO", (true, false) => "FALSO", (false, true) => "TRUE", (false, false) => "FALSE" }
}
const MONTHS_ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS_ES: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const DAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub fn months() -> &'static [&'static str; 12] { if is_es() { &MONTHS_ES } else { &MONTHS_EN } }
pub fn days() -> &'static [&'static str; 7] { if is_es() { &DAYS_ES } else { &DAYS_EN } }
/// Mes por su nombre o abreviatura, en español o en inglés.
pub fn month_named(s: &str) -> Option<u32> {
    let s = s.trim_end_matches('.').to_lowercase();
    if s.chars().count() < 3 { return None; }
    let find = |list: &[&str; 12]| list.iter().position(|m| m.to_lowercase() == s || (s.len() <= 4 && m.to_lowercase().starts_with(&s)));
    find(&MONTHS_ES).or_else(|| find(&MONTHS_EN)).map(|i| i as u32 + 1)
}

/// Nombres de funciones en español, como en Excel. Las que no están se llaman igual.
pub const FUNCTIONS: &str = include_str!("funciones.txt");
pub fn function_en(name: &str) -> Option<&'static str> {
    pairs().find(|(_, es)| *es == name).map(|(en, _)| en)
}
pub fn function_es(name: &str) -> &str { pairs().find(|(en, _)| *en == name).map_or(name, |(_, es)| es) }
fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    FUNCTIONS.lines().filter_map(|l| l.split_once(' '))
}
/// El nombre con el que la persona conoce la función.
pub fn function_es_if(name: &str) -> &str { if is_es() { function_es(name) } else { name } }
