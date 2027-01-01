//! Números complejos, unidades, bonos, funciones antiguas y las de otras hojas de cálculo.

use crate::{
    date,
    eval::{Ctx, V},
    functions::{f, find, given, opt, opt_num, sum, Func, Run::{self, *}},
    value::{compare, general_en, localize, num, round_to, Array, Res, Value, E},
};

type C = (f64, f64);
fn complex(v: &Value) -> Res<(C, char)> {
    if let Value::Num(n) = v { return Ok(((*n, 0.0), 'i')); }
    if v.is_empty() { return Ok(((0.0, 0.0), 'i')); }
    let s = v.to_text()?.replace(',', ".");
    let unit = match s.chars().last() { Some(c @ ('i' | 'j')) => c, _ => return s.parse().map(|n| ((n, 0.0), 'i')).map_err(|_| E::Num) };
    let body = &s[..s.len() - 1];
    // El signo que separa las dos partes no es el del exponente.
    let cut = body.char_indices().rev().find(|(i, c)| matches!(c, '+' | '-') && !(*i > 0 && matches!(body.as_bytes()[i - 1], b'e' | b'E'))).map_or(0, |(i, _)| i);
    let part = |t: &str| match t { "" | "+" => Ok(1.0), "-" => Ok(-1.0), t => t.parse::<f64>().map_err(|_| E::Num) };
    Ok(((if cut == 0 { 0.0 } else { body[..cut].parse().map_err(|_| E::Num)? }, part(&body[cut..])?), unit))
}
fn write(z: C, unit: char) -> Res<Value> {
    if !z.0.is_finite() || !z.1.is_finite() { return Err(E::Num); }
    let t = |n: f64| localize(&general_en(n));
    let im = match z.1 { 1.0 => unit.to_string(), -1.0 => format!("-{unit}"), y => format!("{}{unit}", t(y)) };
    Ok(if z.1 == 0.0 { t(z.0) } else if z.0 == 0.0 { im } else { format!("{}{}{im}", t(z.0), if z.1 > 0.0 { "+" } else { "" }) }.into())
}
fn mul(a: C, b: C) -> C { (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0) }
fn div(a: C, b: C) -> Res<C> { let d = b.0 * b.0 + b.1 * b.1; if d == 0.0 { Err(E::Num) } else { Ok(((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)) } }
fn ln(z: C) -> Res<C> { if z == (0.0, 0.0) { Err(E::Num) } else { Ok((z.0.hypot(z.1).ln(), z.1.atan2(z.0))) } }
fn exp(z: C) -> C { let e = z.0.exp(); (e * z.1.cos(), e * z.1.sin()) }
fn sin(z: C) -> C { (z.0.sin() * z.1.cosh(), z.0.cos() * z.1.sinh()) }
fn cos(z: C) -> C { (z.0.cos() * z.1.cosh(), -z.0.sin() * z.1.sinh()) }
fn sinh(z: C) -> C { (z.0.sinh() * z.1.cos(), z.0.cosh() * z.1.sin()) }
fn cosh(z: C) -> C { (z.0.cosh() * z.1.cos(), z.0.sinh() * z.1.sin()) }
macro_rules! im { ($name:literal, $f:expr) => { f($name, 1, 1, Each(|a| { let (z, u) = complex(&a[0])?; let g: fn(C) -> Res<C> = $f; write(g(z)?, u) })) }; }
macro_rules! im_num { ($name:literal, $f:expr) => { f($name, 1, 1, Each(|a| { let z = complex(&a[0])?.0; let g: fn(C) -> Res<f64> = $f; g(z).map(num) })) }; }
fn im_all(c: &Ctx, a: &[V], start: C, g: fn(C, C) -> C) -> Res<V> {
    let (mut z, mut u) = (start, 'i');
    c.each(a, |v, _| { if v.is_empty() { return Ok(()); } let (w, x) = complex(v)?; if w.1 != 0.0 { u = x; } z = g(z, w); Ok(()) })?;
    write(z, u).map(V::S)
}

/// Unidad, magnitud, factor a la unidad base y si admite prefijos.
const UNITS: &[(&str, u8, f64, bool)] = &[
    ("g", 1, 1.0, true), ("sg", 1, 14593.902937206364, false), ("lbm", 1, 453.59237, false), ("u", 1, 1.660538782e-24, true), ("ozm", 1, 28.349523125, false), ("grain", 1, 0.06479891, false), ("cwt", 1, 45359.237, false), ("shweight", 1, 45359.237, false), ("uk_cwt", 1, 50802.34544, false), ("lcwt", 1, 50802.34544, false), ("hweight", 1, 50802.34544, false), ("stone", 1, 6350.29318, false), ("ton", 1, 907184.74, false), ("uk_ton", 1, 1016046.9088, false), ("LTON", 1, 1016046.9088, false), ("brton", 1, 1016046.9088, false),
    ("m", 2, 1.0, true), ("mi", 2, 1609.344, false), ("Nmi", 2, 1852.0, false), ("in", 2, 0.0254, false), ("ft", 2, 0.3048, false), ("yd", 2, 0.9144, false), ("ang", 2, 1e-10, true), ("ell", 2, 1.143, false), ("ly", 2, 9.46073047258e15, true), ("parsec", 2, 3.08567758128155e16, true), ("pc", 2, 3.08567758128155e16, true), ("Picapt", 2, 0.0254 / 72.0, false), ("Pica", 2, 0.0254 / 72.0, false), ("pica", 2, 0.0254 / 6.0, false), ("survey_mi", 2, 1609.347218694, false),
    ("yr", 3, 31557600.0, false), ("day", 3, 86400.0, false), ("d", 3, 86400.0, false), ("hr", 3, 3600.0, false), ("mn", 3, 60.0, false), ("min", 3, 60.0, false), ("sec", 3, 1.0, true), ("s", 3, 1.0, true),
    ("Pa", 4, 1.0, true), ("p", 4, 1.0, true), ("atm", 4, 101325.0, true), ("at", 4, 101325.0, true), ("mmHg", 4, 133.322, true), ("psi", 4, 6894.757293168361, false), ("Torr", 4, 133.32236842105263, false),
    ("N", 5, 1.0, true), ("dyn", 5, 1e-5, true), ("dy", 5, 1e-5, true), ("lbf", 5, 4.4482216152605, false), ("pond", 5, 0.00980665, true),
    ("J", 6, 1.0, true), ("e", 6, 1e-7, true), ("c", 6, 4.184, true), ("cal", 6, 4.1868, true), ("eV", 6, 1.602176487e-19, true), ("ev", 6, 1.602176487e-19, true), ("HPh", 6, 2684519.537696173, false), ("hh", 6, 2684519.537696173, false), ("Wh", 6, 3600.0, true), ("wh", 6, 3600.0, true), ("flb", 6, 1.3558179483314, false), ("BTU", 6, 1055.05585262, false), ("btu", 6, 1055.05585262, false),
    ("HP", 7, 745.6998715822702, false), ("h", 7, 745.6998715822702, false), ("PS", 7, 735.49875, false), ("W", 7, 1.0, true), ("w", 7, 1.0, true), ("T", 8, 1.0, true), ("ga", 8, 1e-4, true),
    ("tsp", 9, 4.92892159375e-6, false), ("tspm", 9, 5e-6, false), ("tbs", 9, 1.478676478125e-5, false), ("oz", 9, 2.95735295625e-5, false), ("cup", 9, 2.365882365e-4, false), ("pt", 9, 4.73176473e-4, false), ("us_pt", 9, 4.73176473e-4, false), ("uk_pt", 9, 5.6826125e-4, false), ("qt", 9, 9.46352946e-4, false), ("uk_qt", 9, 1.1365225e-3, false), ("gal", 9, 3.785411784e-3, false), ("uk_gal", 9, 4.54609e-3, false), ("l", 9, 1e-3, true), ("L", 9, 1e-3, true), ("lt", 9, 1e-3, true), ("m3", 9, 1.0, true), ("m^3", 9, 1.0, true), ("in3", 9, 1.6387064e-5, false), ("in^3", 9, 1.6387064e-5, false), ("ft3", 9, 0.028316846592, false), ("ft^3", 9, 0.028316846592, false), ("yd3", 9, 0.764554857984, false), ("yd^3", 9, 0.764554857984, false), ("mi3", 9, 4168181825.440579584, false), ("mi^3", 9, 4168181825.440579584, false), ("barrel", 9, 0.158987294928, false), ("bushel", 9, 0.03523907016688, false), ("regton", 9, 2.8316846592, false), ("GRT", 9, 2.8316846592, false),
    ("m2", 10, 1.0, true), ("m^2", 10, 1.0, true), ("ha", 10, 1e4, false), ("ar", 10, 100.0, true), ("us_acre", 10, 4046.872609874252, false), ("uk_acre", 10, 4046.8564224, false), ("ft2", 10, 0.09290304, false), ("ft^2", 10, 0.09290304, false), ("in2", 10, 0.00064516, false), ("in^2", 10, 0.00064516, false), ("yd2", 10, 0.83612736, false), ("yd^2", 10, 0.83612736, false), ("mi2", 10, 2589988.110336, false), ("mi^2", 10, 2589988.110336, false), ("Morgen", 10, 2500.0, false),
    ("bit", 11, 1.0, true), ("byte", 11, 8.0, true), ("m/s", 12, 1.0, true), ("m/sec", 12, 1.0, true), ("m/h", 12, 1.0 / 3600.0, true), ("m/hr", 12, 1.0 / 3600.0, true), ("mph", 12, 0.44704, false), ("kn", 12, 1852.0 / 3600.0, false), ("admkn", 12, 0.5147733333333333, false),
    ("C", 20, 1.0, false), ("cel", 20, 1.0, false), ("F", 20, 2.0, false), ("fah", 20, 2.0, false), ("K", 20, 3.0, false), ("kel", 20, 3.0, false), ("Rank", 20, 4.0, false), ("Reau", 20, 5.0, false),
];
const PREFIX: &[(&str, f64)] = &[("Ki", 1024.0), ("Mi", 1048576.0), ("Gi", 1073741824.0), ("Ti", 1099511627776.0), ("Pi", 1125899906842624.0), ("Ei", 1.152921504606847e18), ("Zi", 1.1805916207174113e21), ("Yi", 1.2089258196146292e24), ("Y", 1e24), ("Z", 1e21), ("E", 1e18), ("P", 1e15), ("T", 1e12), ("G", 1e9), ("M", 1e6), ("k", 1e3), ("h", 1e2), ("da", 10.0), ("e", 10.0), ("d", 0.1), ("c", 0.01), ("m", 1e-3), ("u", 1e-6), ("n", 1e-9), ("p", 1e-12), ("f", 1e-15), ("a", 1e-18), ("z", 1e-21), ("y", 1e-24)];
fn unit(s: &str) -> Res<(u8, f64)> {
    if let Some(u) = UNITS.iter().find(|u| u.0 == s) { return Ok((u.1, u.2)); }
    PREFIX.iter().filter_map(|(p, k)| Some((*p, *k, UNITS.iter().find(|u| u.3 && Some(u.0) == s.strip_prefix(p))?))).find(|(p, _, u)| !p.ends_with('i') || u.1 == 11)
        .map(|(_, k, u)| (u.1, u.2 * k.powi(if u.1 == 9 && u.0.ends_with('3') { 3 } else if u.1 == 10 && u.0.ends_with('2') { 2 } else { 1 }))).ok_or(E::Na)
}
fn convert(a: &[Value]) -> Res<Value> {
    let (n, (ka, x), (kb, y)) = (a[0].to_num()?, unit(&a[1].to_text()?)?, unit(&a[2].to_text()?)?);
    if ka != kb { return Err(E::Na); }
    if ka == 20 {
        let c = match x as u8 { 1 => n, 2 => (n - 32.0) / 1.8, 3 => n - 273.15, 4 => n / 1.8 - 273.15, _ => n * 1.25 };
        return Ok(num(round_to(match y as u8 { 1 => c, 2 => c * 1.8 + 32.0, 3 => c + 273.15, 4 => (c + 273.15) * 1.8, _ => c * 0.8 }, 10)));
    }
    Ok(num(if x == y { n } else { n * x / y }))
}

// ── Bonos ────────────────────────────────────────────────────
fn day(a: &[Value], i: usize) -> Res<f64> { let d = a[i].to_num()?.floor(); if d < 0.0 { Err(E::Num) } else { Ok(d) } }
fn basis(a: &[Value], i: usize) -> Res<i64> { let b = opt_num(a, i, 0.0)?.trunc() as i64; if (0..=4).contains(&b) { Ok(b) } else { Err(E::Num) } }
fn freq(a: &[Value], i: usize) -> Res<f64> { let f = a[i].to_num()?.trunc(); if [1.0, 2.0, 4.0].contains(&f) { Ok(f) } else { Err(E::Num) } }
fn between(a: f64, b: f64, basis: i64) -> f64 { match basis { 0 => date::days360(a, b, false), 4 => date::days360(a, b, true), _ => b - a } }
struct Coupon { prev: f64, next: f64, count: f64, a: f64, dsc: f64, e: f64 }
fn coupon(s: f64, m: f64, f: f64, b: i64) -> Res<Coupon> {
    if s >= m { return Err(E::Num); }
    let step = (12.0 / f) as i64;
    let (y, mo, d) = date::to_ymd(m);
    let end = d == date::month_days(y, mo);
    // Si el vencimiento es fin de mes, los cupones también.
    let at = |k: i64| { let t = date::add_months(m, -k * step); if end { let (y, mo, _) = date::to_ymd(t); date::from_ymd(y, mo, date::month_days(y, mo)) } else { t } };
    let mut k = 1;
    while at(k) > s { k += 1; if k > 40000 { return Err(E::Num); } }
    let (prev, next) = (at(k), at(k - 1));
    let e = match b { 1 => next - prev, 3 => 365.0 / f, _ => 360.0 / f };
    let a = between(prev, s, b);
    Ok(Coupon { prev, next, count: k as f64, a, dsc: if b == 0 || b == 4 { e - a } else { next - s }, e })
}
fn price(c: &Coupon, rate: f64, y: f64, redemption: f64, f: f64) -> f64 {
    let (cp, w) = (100.0 * rate / f, c.dsc / c.e);
    if c.count == 1.0 { return (redemption + cp) / (1.0 + w * y / f) - cp * c.a / c.e; }
    let v = 1.0 + y / f;
    redemption / v.powf(c.count - 1.0 + w) + (0..c.count as i64).map(|k| cp / v.powf(k as f64 + w)).sum::<f64>() - cp * c.a / c.e
}
fn bond_price(a: &[Value]) -> Res<Value> {
    let (r, y, red, f) = (a[2].to_num()?, a[3].to_num()?, a[4].to_num()?, freq(a, 5)?);
    if r < 0.0 || y < 0.0 || red <= 0.0 { return Err(E::Num); }
    Ok(num(price(&coupon(day(a, 0)?, day(a, 1)?, f, basis(a, 6)?)?, r, y, red, f)))
}
fn bond_yield(a: &[Value]) -> Res<Value> {
    let (r, pr, red, f) = (a[2].to_num()?, a[3].to_num()?, a[4].to_num()?, freq(a, 5)?);
    if r < 0.0 || pr <= 0.0 || red <= 0.0 { return Err(E::Num); }
    let c = coupon(day(a, 0)?, day(a, 1)?, f, basis(a, 6)?)?;
    let (mut lo, mut hi) = (-0.99 * f, 1.0);
    while price(&c, r, hi, red, f) > pr { hi *= 2.0; if hi > 1e6 { return Err(E::Num); } }
    for _ in 0..200 { let m = (lo + hi) / 2.0; if price(&c, r, m, red, f) > pr { lo = m; } else { hi = m; } }
    Ok(num((lo + hi) / 2.0))
}
fn duration(a: &[Value], modified: bool) -> Res<Value> {
    let (cp, y, f) = (a[2].to_num()?, a[3].to_num()?, freq(a, 4)?);
    if cp < 0.0 || y < 0.0 { return Err(E::Num); }
    let c = coupon(day(a, 0)?, day(a, 1)?, f, basis(a, 5)?)?;
    let (v, w) = (1.0 + y / f, c.dsc / c.e);
    let (mut top, mut all) = (0.0, 0.0);
    for k in 0..c.count as i64 { let t = k as f64 + w; let p = (100.0 * cp / f + if k as f64 == c.count - 1.0 { 100.0 } else { 0.0 }) / v.powf(t); top += p * t; all += p; }
    Ok(num(top / all / f / if modified { v } else { 1.0 }))
}
fn coup(a: &[Value], g: fn(&Coupon) -> f64) -> Res<Value> { Ok(num(g(&coupon(day(a, 0)?, day(a, 1)?, freq(a, 2)?, basis(a, 3)?)?))) }
/// Letras y títulos a descuento: fracción de año, dos importes y la cuenta.
fn plain_bond(a: &[Value], g: fn(f64, f64, f64) -> f64) -> Res<Value> {
    let (s, m, x, y) = (day(a, 0)?, day(a, 1)?, a[2].to_num()?, a[3].to_num()?);
    if s >= m || x <= 0.0 || y <= 0.0 { return Err(E::Num); }
    Ok(num(g(date::year_frac(s, m, basis(a, 4)?), x, y)))
}
fn tbill(a: &[Value], g: fn(f64, f64) -> f64) -> Res<Value> {
    let (s, m, x) = (day(a, 0)?, day(a, 1)?, a[2].to_num()?);
    if s >= m || x <= 0.0 || m > date::add_months(s, 12) { return Err(E::Num); }
    Ok(num(g(m - s, x)))
}

/// Llama a la función moderna con los argumentos de la antigua.
fn modern(name: &str, a: &[Value]) -> Res<Value> { match find(name).map(|f| &f.run) { Some(Run::Each(g) | Run::Raw(g)) => g(a), _ => Err(E::Name) } }
fn modern_all(c: &Ctx, name: &str, a: &[V]) -> Res<V> { match find(name).map(|f| &f.run) { Some(Run::All(g)) => g(c, a), _ => Err(E::Name) } }
fn yes() -> Value { Value::Bool(true) }
fn no() -> Value { Value::Bool(false) }
fn cmp(a: &[Value], g: fn(std::cmp::Ordering) -> bool) -> Res<Value> { Ok(Value::Bool(g(compare(&a[0], &a[1])))) }
fn distinct(c: &Ctx, a: &[V]) -> Res<V> {
    let mut seen: Vec<Value> = vec![];
    let mut keys = std::collections::HashSet::new();
    c.each(a, |v, _| { if !v.is_empty() && keys.insert(format!("{v:?}").to_lowercase()) { seen.push(v.clone()); } Ok(()) })?;
    Ok((seen.len() as f64).into())
}
fn split(c: &Ctx, a: &[V]) -> Res<V> {
    let (s, d) = (c.scalar(&a[0]).to_text()?, c.scalar(&a[1]).to_text()?);
    if d.is_empty() { return Err(E::Value); }
    let (each, skip) = (c.bool(a, 2, true)?, c.bool(a, 3, true)?);
    let parts: Vec<&str> = if each { s.split(|x| d.contains(x)).collect() } else { s.split(&*d).collect() };
    let v: Vec<Value> = parts.into_iter().filter(|p| !skip || !p.is_empty()).map(|p| crate::input::number_in_text(p).map_or(p.into(), num)).collect();
    if v.is_empty() { return Err(E::Value); }
    Ok(Array::new(1, v.len(), v).into())
}
/// Quita las filas y columnas vacías de los bordes.
fn trim_range(c: &Ctx, a: &[V]) -> Res<V> {
    let (t, r, k) = (c.array(&a[0])?, c.num(a, 1, 3.0)? as i64, c.num(a, 2, 3.0)? as i64);
    let row = |i: &usize| (0..t.cols).any(|j| !t.at(*i, j).is_empty());
    let col = |j: &usize| (0..t.rows).any(|i| !t.at(i, *j).is_empty());
    let r0 = if r & 1 != 0 { (0..t.rows).find(row).ok_or(E::Ref)? } else { 0 };
    let r1 = if r & 2 != 0 { (0..t.rows).rev().find(row).ok_or(E::Ref)? } else { t.rows - 1 };
    let c0 = if k & 1 != 0 { (0..t.cols).find(col).ok_or(E::Ref)? } else { 0 };
    let c1 = if k & 2 != 0 { (0..t.cols).rev().find(col).ok_or(E::Ref)? } else { t.cols - 1 };
    Ok(Array::from_rows((r0..=r1).map(|i| (c0..=c1).map(|j| t.at(i, j).clone()).collect()).collect(), Value::Empty).into())
}
fn cell_info(c: &Ctx, a: &[V]) -> Res<V> {
    let what = c.scalar(&a[0]).to_text()?.to_lowercase();
    let (s, r, k) = match given(a, 1) { Some(V::R(r)) => (r.sheet, r.r0, r.c0), None => (c.sheet, c.row, c.col), _ => return Err(E::Value) };
    let v = || c.calc.get(s, r, k);
    let col = crate::formula::col_name(k);
    Ok(V::S(match what.as_str() {
        "address" | "dirección" | "direccion" => format!("${col}${}", r + 1).into(),
        "row" | "fila" => num(r as f64 + 1.0), "col" | "columna" => num(k as f64 + 1.0),
        "contents" | "contenido" => v(),
        "type" | "tipo" => match v() { Value::Empty => "b", Value::Str(_) => "l", _ => "v" }.into(),
        _ => return Err(E::Value),
    }))
}

macro_rules! old { ($name:literal, $n:literal, $new:literal) => { f($name, $n, $n, Each(|a| modern($new, a))) }; ($name:literal, $n:literal, $new:literal, $extra:expr) => { f($name, $n, $n, Each(|a| { let mut v = a.to_vec(); v.push($extra); modern($new, &v) })) }; }
macro_rules! op { ($name:literal, $f:expr) => { f($name, 2, 2, Each(|a| { let g: fn(f64, f64) -> Res<f64> = $f; g(a[0].to_num()?, a[1].to_num()?).map(num) })) }; }
pub static LIST: &[Func] = &[
    f("COMPLEX", 2, 3, Each(|a| { let u = opt(a, 2).map_or(Ok("i".into()), Value::to_text)?; if &*u != "i" && &*u != "j" { return Err(E::Value); } write((a[0].to_num()?, a[1].to_num()?), u.chars().next().unwrap()) })),
    im_num!("IMABS", |z| Ok(z.0.hypot(z.1))), im_num!("IMREAL", |z| Ok(z.0)), im_num!("IMAGINARY", |z| Ok(z.1)), im_num!("IMARGUMENT", |z| if z == (0.0, 0.0) { Err(E::Div0) } else { Ok(z.1.atan2(z.0)) }),
    im!("IMCONJUGATE", |z| Ok((z.0, -z.1))), im!("IMEXP", |z| Ok(exp(z))), im!("IMLN", ln), im!("IMLOG10", |z| ln(z).map(|w| (w.0 / 10f64.ln(), w.1 / 10f64.ln()))), im!("IMLOG2", |z| ln(z).map(|w| (w.0 / 2f64.ln(), w.1 / 2f64.ln()))),
    im!("IMSQRT", |z| { let (r, t) = (z.0.hypot(z.1).sqrt(), z.1.atan2(z.0) / 2.0); Ok((r * t.cos(), r * t.sin())) }),
    im!("IMSIN", |z| Ok(sin(z))), im!("IMCOS", |z| Ok(cos(z))), im!("IMTAN", |z| div(sin(z), cos(z))), im!("IMSEC", |z| div((1.0, 0.0), cos(z))), im!("IMCSC", |z| div((1.0, 0.0), sin(z))), im!("IMCOT", |z| div(cos(z), sin(z))),
    im!("IMSINH", |z| Ok(sinh(z))), im!("IMCOSH", |z| Ok(cosh(z))), im!("IMSECH", |z| div((1.0, 0.0), cosh(z))), im!("IMCSCH", |z| div((1.0, 0.0), sinh(z))),
    f("IMPOWER", 2, 2, Each(|a| { let ((z, u), n) = (complex(&a[0])?, a[1].to_num()?); if z == (0.0, 0.0) { return if n > 0.0 { Ok(num(0.0)) } else { Err(E::Num) }; } let l = ln(z)?; write(exp((l.0 * n, l.1 * n)), u) })),
    f("IMSUB", 2, 2, Each(|a| { let ((x, u), (y, _)) = (complex(&a[0])?, complex(&a[1])?); write((x.0 - y.0, x.1 - y.1), u) })), f("IMDIV", 2, 2, Each(|a| { let ((x, u), (y, _)) = (complex(&a[0])?, complex(&a[1])?); write(div(x, y)?, u) })),
    f("IMSUM", 1, 255, All(|c, a| im_all(c, a, (0.0, 0.0), |x, y| (x.0 + y.0, x.1 + y.1)))), f("IMPRODUCT", 1, 255, All(|c, a| im_all(c, a, (1.0, 0.0), mul))),
    f("CONVERT", 3, 3, Each(convert)),

    f("PRICE", 6, 7, Each(bond_price)), f("YIELD", 6, 7, Each(bond_yield)), f("DURATION", 5, 6, Each(|a| duration(a, false))), f("MDURATION", 5, 6, Each(|a| duration(a, true))),
    f("COUPNUM", 3, 4, Each(|a| coup(a, |c| c.count))), f("COUPPCD", 3, 4, Each(|a| coup(a, |c| c.prev))), f("COUPNCD", 3, 4, Each(|a| coup(a, |c| c.next))), f("COUPDAYS", 3, 4, Each(|a| coup(a, |c| c.e))), f("COUPDAYBS", 3, 4, Each(|a| coup(a, |c| c.a))), f("COUPDAYSNC", 3, 4, Each(|a| coup(a, |c| c.dsc))),
    f("DISC", 4, 5, Each(|a| plain_bond(a, |t, pr, red| (red - pr) / red / t))), f("INTRATE", 4, 5, Each(|a| plain_bond(a, |t, inv, red| (red - inv) / inv / t))), f("RECEIVED", 4, 5, Each(|a| plain_bond(a, |t, inv, d| inv / (1.0 - d * t)))),
    f("PRICEDISC", 4, 5, Each(|a| plain_bond(a, |t, d, red| red - d * red * t))), f("YIELDDISC", 4, 5, Each(|a| plain_bond(a, |t, pr, red| (red - pr) / pr / t))),
    f("TBILLPRICE", 3, 3, Each(|a| tbill(a, |d, x| 100.0 * (1.0 - x * d / 360.0)))), f("TBILLYIELD", 3, 3, Each(|a| tbill(a, |d, x| (100.0 - x) / x * 360.0 / d))), f("TBILLEQ", 3, 3, Each(|a| tbill(a, |d, x| if d <= 182.0 { 365.0 * x / (360.0 - x * d) } else { let p = 1.0 - x * d / 360.0; let t = d / if d == 366.0 { 366.0 } else { 365.0 }; (-2.0 * t + 2.0 * (t * t - (2.0 * t - 1.0) * (1.0 - 1.0 / p)).sqrt()) / (2.0 * t - 1.0) }))),
    f("ACCRINTM", 4, 5, Each(|a| { let (s, m) = (day(a, 0)?, day(a, 1)?); if s >= m { return Err(E::Num); } Ok(num(a[3].to_num()? * a[2].to_num()? * date::year_frac(s, m, basis(a, 4)?))) })),

    f("BETADIST", 3, 5, Each(|a| { let mut v = a[..3].to_vec(); v.push(yes()); v.extend_from_slice(&a[3..]); modern("BETA.DIST", &v) })), f("BETAINV", 3, 5, Each(|a| modern("BETA.INV", a))), old!("LOGINV", 3, "LOGNORM.INV"),
    old!("LOGNORMDIST", 3, "LOGNORM.DIST", yes()), old!("HYPGEOMDIST", 4, "HYPGEOM.DIST", no()), old!("NEGBINOMDIST", 3, "NEGBINOM.DIST", no()),
    f("CHITEST", 2, 2, All(|c, a| modern_all(c, "CHISQ.TEST", a))), f("FTEST", 2, 2, All(|c, a| modern_all(c, "F.TEST", a))), f("ZTEST", 2, 3, All(|c, a| modern_all(c, "Z.TEST", a))),
    f("BINOM.DIST.RANGE", 3, 4, Each(|a| { let (n, p, lo) = (a[0].to_num()?.trunc(), a[1].to_num()?, a[2].to_num()?.trunc()); let hi = opt_num(a, 3, lo)?.trunc(); if n < 0.0 || !(0.0..=1.0).contains(&p) || lo < 0.0 || lo > n || hi < lo || hi > n { return Err(E::Num); } let up = |k: f64| if k < 0.0 { Ok(0.0) } else { modern("BINOM.DIST", &[num(k), num(n), num(p), yes()])?.to_num() }; Ok(num(up(hi)? - up(lo - 1.0)?)) })),
    f("PROB", 3, 4, All(|c, a| { let v = c.pairs(&a[0], &a[1])?; let lo = c.num(a, 2, 0.0)?; let hi = c.num(a, 3, lo)?; if v.iter().any(|x| x.1 <= 0.0 || x.1 > 1.0) || (v.iter().map(|x| x.1).sum::<f64>() - 1.0).abs() > 1e-9 { return Err(E::Num); } Ok(v.iter().filter(|x| x.0 >= lo && x.0 <= hi).map(|x| x.1).sum::<f64>().into()) })),
    f("PERCENTOF", 2, 2, All(|c, a| { let all = sum(&c.nums(&a[1..])?); if all == 0.0 { return Err(E::Div0); } Ok((sum(&c.nums(&a[..1])?) / all).into()) })),
    f("TRIMRANGE", 1, 3, All(trim_range)), f("SINGLE", 1, 1, All(|c, a| Ok(V::S(match &a[0] { V::A(t) => t.at(0, 0).clone(), v => c.scalar(v) })))), f("CELL", 1, 2, All(cell_info)),
    f("LENB", 1, 1, Each(|a| modern("LEN", a))), f("LEFTB", 1, 2, Each(|a| modern("LEFT", a))), f("RIGHTB", 1, 2, Each(|a| modern("RIGHT", a))), f("MIDB", 3, 3, Each(|a| modern("MID", a))), f("FINDB", 2, 3, Each(|a| modern("FIND", a))), f("SEARCHB", 2, 3, Each(|a| modern("SEARCH", a))), f("REPLACEB", 4, 4, Each(|a| modern("REPLACE", a))),

    f("COUNTUNIQUE", 1, 255, All(distinct)), f("FLATTEN", 1, 1, All(|c, a| modern_all(c, "TOCOL", a))), f("SPLIT", 2, 4, All(split)), f("JOIN", 2, 255, All(|c, a| { let mut v = vec![a[0].clone(), V::S(no())]; v.extend_from_slice(&a[1..]); modern_all(c, "TEXTJOIN", &v) })),
    f("REGEXMATCH", 2, 2, Each(|a| modern("REGEXTEST", a))), f("ISBETWEEN", 3, 5, Each(|a| { let (l, h) = (compare(&a[0], &a[1]), compare(&a[0], &a[2])); let inc = |i: usize| opt(a, i).map_or(Ok(true), Value::to_bool); Ok(Value::Bool((l.is_gt() || (l.is_eq() && inc(3)?)) && (h.is_lt() || (h.is_eq() && inc(4)?)))) })),
    op!("ADD", |a, b| Ok(a + b)), op!("MINUS", |a, b| Ok(a - b)), op!("MULTIPLY", |a, b| Ok(a * b)), op!("DIVIDE", |a, b| if b == 0.0 { Err(E::Div0) } else { Ok(a / b) }), op!("POW", crate::eval::power),
    f("EQ", 2, 2, Each(|a| cmp(a, |o| o.is_eq()))), f("NE", 2, 2, Each(|a| cmp(a, |o| o.is_ne()))), f("GT", 2, 2, Each(|a| cmp(a, |o| o.is_gt()))), f("GTE", 2, 2, Each(|a| cmp(a, |o| o.is_ge()))), f("LT", 2, 2, Each(|a| cmp(a, |o| o.is_lt()))), f("LTE", 2, 2, Each(|a| cmp(a, |o| o.is_le()))),
];
