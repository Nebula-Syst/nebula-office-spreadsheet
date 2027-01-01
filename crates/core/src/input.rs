//! Lo que se teclea en una celda: números, fechas, porcentajes, importes…

use crate::{date, locale, value::{Value, E}};

/// Valor y, si la forma de escribirlo lo indica, su formato.
pub fn parse(text: &str) -> (Value, Option<String>) {
    if let Some(rest) = text.strip_prefix('\'') { return (Value::from(rest), None); }
    let t = text.trim();
    if t.is_empty() { return (if text.is_empty() { Value::Empty } else { text.into() }, None); }
    if let Some(b) = bool_in_text(t) { return (Value::Bool(b), None); }
    if t.starts_with('#') { if let Some(e) = E::parse(t) { return (Value::Err(e), None); } }
    match number(t) { Some((n, fmt)) => (Value::Num(n), fmt), None => (text.into(), None) }
}
pub fn bool_in_text(s: &str) -> Option<bool> {
    match s.trim().to_uppercase().as_str() {
        "TRUE" => Some(true),
        "FALSE" => Some(false),
        "VERDADERO" if locale::is_es() => Some(true),
        "FALSO" if locale::is_es() => Some(false),
        _ => None,
    }
}
pub fn number_in_text(s: &str) -> Option<f64> { number(s.trim()).map(|(n, _)| n) }

fn number(t: &str) -> Option<(f64, Option<String>)> {
    if !t.bytes().any(|b| b.is_ascii_digit()) || t.len() > 60 { return None; }
    let (body, neg) = match t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) { Some(s) => (s.trim(), true), None => (t, false) };
    let sign = |n: f64| if neg { -n } else { n };
    if let Some((n, dec, group)) = plain(body) {
        let fmt = (group).then(|| if dec > 0 { "#,##0.00".to_string() } else { "#,##0".into() });
        return Some((sign(n), fmt));
    }
    if let Some(p) = body.strip_suffix('%') {
        let (n, dec, _) = plain(p.trim_end())?;
        let n: f64 = format!("{n}e-2").parse().unwrap_or(n / 100.0);
        return Some((sign(n), Some(if dec > 0 { "0.00%" } else { "0%" }.into())));
    }
    for (sym, code) in [('€', "#,##0.00 \"€\""), ('$', "\"$\"#,##0.00"), ('£', "\"£\"#,##0.00")] {
        if body.contains(sym) {
            let rest = body.replacen(sym, "", 1);
            let (n, _, _) = plain(&rest.replace('\u{a0}', " ").replacen("- ", "-", 1).trim().to_string())?;
            return Some((sign(n), Some(code.into())));
        }
    }
    if neg { return None; }
    date_time(t)
}

/// Número, decimales escritos y si llevaba separador de miles.
fn plain(t: &str) -> Option<(f64, usize, bool)> {
    let (dec, mil) = (locale::decimal(), locale::thousands());
    let (sign, body) = match t.as_bytes().first()? { b'-' => ("-", &t[1..]), b'+' => ("", &t[1..]), _ => ("", t) };
    let (mant, exp) = match body.find(['e', 'E']) { Some(i) => (&body[..i], Some(&body[i + 1..])), None => (body, None) };
    if let Some(e) = exp { e.parse::<i32>().ok()?; }
    let (int, frac) = match mant.split_once(dec) { Some((i, f)) => (i, f), None => (mant, "") };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mut group = false;
    let whole = if int.contains(mil) {
        let parts: Vec<&str> = int.split(mil).collect();
        // «12.5» en español no es un número con miles; se admite como decimal si no hay duda.
        if !(1..=3).contains(&parts[0].len()) || parts[1..].iter().any(|p| p.len() != 3) {
            if locale::is_es() && parts.len() == 2 && !mant.contains(dec) && digits(parts[0]) && digits(parts[1]) && !parts[1].is_empty() {
                let n: f64 = format!("{sign}{}.{}{}", parts[0], parts[1], exp.map(|e| format!("e{e}")).unwrap_or_default()).parse().ok()?;
                return n.is_finite().then_some((n, parts[1].len(), false));
            }
            return None;
        }
        group = true;
        parts.concat()
    } else { int.to_string() };
    if !digits(&whole) || !digits(frac) || (whole.is_empty() && frac.is_empty()) { return None; }
    let n: f64 = format!("{sign}{}.{}{}", if whole.is_empty() { "0" } else { &whole }, if frac.is_empty() { "0" } else { frac }, exp.map(|e| format!("e{e}")).unwrap_or_default()).parse().ok()?;
    n.is_finite().then_some((n, frac.len(), group))
}

fn date_time(t: &str) -> Option<(f64, Option<String>)> {
    let day_fmt = || if locale::is_es() { "dd/mm/yyyy" } else { "m/d/yyyy" };
    if let Some((n, secs)) = time(t) {
        return Some((n, Some(if n >= 1.0 { "[h]:mm:ss" } else if secs { "h:mm:ss" } else { "h:mm" }.into())));
    }
    if let Some(d) = day(t) { return Some((d, Some(day_fmt().into()))); }
    let cut = t.find('T').filter(|i| *i == 10).or_else(|| {
        let i = t.rfind(' ')?;
        // «10:30 PM»: el espacio bueno es el anterior.
        if ["AM", "PM"].contains(&t[i + 1..].to_uppercase().as_str()) { t[..i].rfind(' ') } else { Some(i) }
    })?;
    let (n, _) = time(&t[cut + 1..])?;
    (n < 1.0).then_some(())?;
    Some((day(&t[..cut])? + n, Some(format!("{} h:mm", day_fmt()))))
}
fn time(t: &str) -> Option<(f64, bool)> {
    let up = t.trim().to_uppercase();
    let (body, half) = if let Some(b) = up.strip_suffix("AM") { (b.trim_end(), Some(0.0)) } else if let Some(b) = up.strip_suffix("PM") { (b.trim_end(), Some(12.0)) } else { (up.as_str(), None) };
    let parts: Vec<&str> = body.split(':').collect();
    if !(if half.is_some() { 1..=3 } else { 2..=3 }).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || !p.starts_with(|c: char| c.is_ascii_digit())) { return None; }
    let h: f64 = parts[0].parse::<u32>().ok()? as f64;
    let m: f64 = parts.get(1).map_or(Some(0), |m| m.parse::<u32>().ok().filter(|m| *m < 60))? as f64;
    let s: f64 = match parts.get(2) { Some(s) => s.replace(',', ".").parse::<f64>().ok().filter(|s| *s < 60.0)?, None => 0.0 };
    let h = match half { Some(add) => { if !(1.0..=12.0).contains(&h) { return None; } h % 12.0 + add } None => h };
    Some(((h * 3600.0 + m * 60.0 + s) / 86400.0, parts.len() == 3))
}
fn day(t: &str) -> Option<f64> {
    let t = t.trim().trim_end_matches(',');
    let words: Vec<&str> = t.split(|c: char| c == '/' || c == '-' || c == '.' || c == ' ' || c == ',').filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("de")).collect();
    if !(2..=3).contains(&words.len()) || t.starts_with('-') { return None; }
    let this_year = date::to_ymd(locale::now()).0;
    let int = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<i64>().ok()).flatten();
    let year = |s: Option<&&str>| match s {
        None => Some(this_year),
        Some(s) => int(s).filter(|_| s.len() == 2 || s.len() == 4).map(|y| if s.len() == 2 { if y < 30 { 2000 + y } else { 1900 + y } } else { y }),
    };
    if let Some(m) = locale::month_named(words[1]) { return date::valid(year(words.get(2))?, m as i64, int(words[0])?); }
    if let Some(m) = locale::month_named(words[0]) { return date::valid(year(words.get(2))?, m as i64, int(words[1])?); }
    // Con números hacen falta separadores de fecha: «1.5» o «1 2» no lo son.
    if !t.contains(['/', '-']) || t.contains([' ', ',']) { return None; }
    let (a, b) = (int(words[0])?, int(words[1])?);
    if words[0].len() == 4 { return date::valid(a, b, int(words.get(2)?)?); }
    let y = year(words.get(2))?;
    if locale::is_es() { date::valid(y, b, a) } else { date::valid(y, a, b).or_else(|| date::valid(y, b, a)) }
}
