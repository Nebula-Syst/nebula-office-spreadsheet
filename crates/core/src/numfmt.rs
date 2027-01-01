//! Códigos de formato de número, como los de Excel (`#,##0.00;[Red]-0`).

use crate::{date, locale, value::{general, general_en, localize, num, round_to, Value}};

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Shown { pub text: String, pub color: Option<String> }

#[derive(Clone, Debug, PartialEq)]
enum P { Lit(String), Digit(char), Dot, Comma, Pct, Exp(bool), Slash, At, Date(char, usize), Elapsed(char, usize), Frac(usize), AmPm(bool), General }
#[derive(Default, Debug)]
struct Section { parts: Vec<P>, color: Option<String>, cond: Option<(String, f64)> }

fn sections(code: &str) -> Vec<Section> {
    let mut out = vec![Section::default()];
    let c: Vec<char> = code.chars().collect();
    let mut i = 0;
    let lit = |s: &mut Section, t: String| if let Some(P::Lit(l)) = s.parts.last_mut() { l.push_str(&t) } else { s.parts.push(P::Lit(t)) };
    let is_date = !strip(code).to_lowercase().contains("general") && strip(code).contains(|c: char| "ymdhsYMDHS".contains(c));
    while i < c.len() {
        let s = out.last_mut().unwrap();
        let low = c[i].to_ascii_lowercase();
        let run = c[i..].iter().take_while(|x| x.to_ascii_lowercase() == low).count();
        match c[i] {
            ';' => { out.push(Section::default()); }
            '"' => { let j = c[i + 1..].iter().position(|x| *x == '"').map_or(c.len(), |j| i + 1 + j); lit(s, c[i + 1..j].iter().collect()); i = j; }
            '\\' => { if let Some(x) = c.get(i + 1) { lit(s, x.to_string()); } i += 1; }
            '_' => { lit(s, " ".into()); i += 1; }
            '*' => i += 1,
            '[' => {
                let j = c[i..].iter().position(|x| *x == ']').map_or(c.len(), |j| i + j);
                let t: String = c[i + 1..j].iter().collect();
                let l = t.to_lowercase();
                if !l.is_empty() && (l.chars().all(|x| x == 'h') || l.chars().all(|x| x == 'm') || l.chars().all(|x| x == 's')) { s.parts.push(P::Elapsed(l.chars().next().unwrap(), l.len())); }
                else if let Some(cur) = t.strip_prefix('$') { let sym = cur.split('-').next().unwrap(); if !sym.is_empty() { lit(s, sym.into()); } }
                else if let Some(op) = ["<=", ">=", "<>", "=", "<", ">"].into_iter().find(|o| t.starts_with(o)) { s.cond = t[op.len()..].parse().ok().map(|n| (op.into(), n)); }
                else { s.color = color(&l); }
                i = j;
            }
            '0' | '#' | '?' => s.parts.push(P::Digit(c[i])),
            '.' if is_date && c.get(i + 1) == Some(&'0') => { let n = c[i + 1..].iter().take_while(|x| **x == '0').count(); s.parts.push(P::Frac(n)); i += n; }
            '.' if !is_date => s.parts.push(P::Dot),
            ',' if !is_date => s.parts.push(P::Comma),
            '%' => s.parts.push(P::Pct),
            '/' if !is_date => s.parts.push(P::Slash),
            '@' => s.parts.push(P::At),
            'E' | 'e' if !is_date && matches!(c.get(i + 1), Some('+' | '-')) => { s.parts.push(P::Exp(c[i + 1] == '+')); i += 1; }
            'G' | 'g' if c[i..].iter().take(7).collect::<String>().eq_ignore_ascii_case("general") => { s.parts.push(P::General); i += 6; }
            'A' | 'a' if c[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("AM/PM") => { s.parts.push(P::AmPm(true)); i += 4; }
            'A' | 'a' if c[i..].iter().take(3).collect::<String>().eq_ignore_ascii_case("A/P") => { s.parts.push(P::AmPm(false)); i += 2; }
            'y' | 'm' | 'd' | 'h' | 's' | 'Y' | 'M' | 'D' | 'H' | 'S' if is_date => { s.parts.push(P::Date(low, run)); i += run - 1; }
            x => lit(s, x.to_string()),
        }
        i += 1;
    }
    out
}
/// El código sin textos entre comillas, corchetes ni caracteres escapados.
fn strip(code: &str) -> String {
    let mut out = String::new();
    let mut it = code.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => { it.by_ref().find(|c| *c == '"'); }
            '[' => { let t: String = it.by_ref().take_while(|c| *c != ']').collect(); let l = t.to_lowercase(); if !l.is_empty() && (l.chars().all(|c| c == 'h') || l.chars().all(|c| c == 'm') || l.chars().all(|c| c == 's')) { out.push('h'); } }
            '\\' | '_' | '*' => { it.next(); }
            c => out.push(c),
        }
    }
    out
}
pub fn is_date(code: &str) -> bool { let s = strip(code).to_lowercase(); !s.contains("general") && s.replace("am/pm", "h").contains(|c: char| "ymdhs".contains(c)) }

fn color(name: &str) -> Option<String> {
    Some(match name { "red" | "rojo" => "#c0342b", "blue" | "azul" => "#1f4fd8", "green" | "verde" => "#197a4b", "yellow" | "amarillo" => "#b58900", "magenta" | "fucsia" => "#a626a4", "cyan" | "aguamarina" => "#0b7285", "black" | "negro" => "#171a21", "white" | "blanco" => "#ffffff", _ => return None }.into())
}

pub fn format(v: &Value, code: &str) -> Shown {
    let plain = |t: String| Shown { text: t, color: None };
    let n = match v {
        Value::Empty => return Shown::default(),
        Value::Bool(b) => return plain(locale::bool_text(*b).into()),
        Value::Err(e) => return plain(e.local().into()),
        Value::Str(s) => {
            if !code.contains('@') { return plain(s.to_string()); }
            let all = sections(code);
            let Some(sec) = all.get(3).or_else(|| all.iter().find(|s| s.parts.contains(&P::At))) else { return plain(s.to_string()) };
            let text = sec.parts.iter().map(|p| match p { P::At => s.to_string(), P::Lit(l) => l.clone(), _ => String::new() }).collect();
            return Shown { text, color: sec.color.clone() };
        }
        Value::Num(n) => *n,
    };
    if code.is_empty() || code.eq_ignore_ascii_case("general") { return plain(short(n)); }
    let all = sections(code);
    let k = all.len().min(3);
    let conds = all.iter().take(2).any(|s| s.cond.is_some());
    let pick = if conds {
        let hit = |s: &Section| s.cond.as_ref().is_none_or(|(op, x)| match op.as_str() { "<" => n < *x, "<=" => n <= *x, ">" => n > *x, ">=" => n >= *x, "=" => n == *x, _ => n != *x });
        (0..k).find(|i| hit(&all[*i])).unwrap_or(k - 1)
    } else if n < 0.0 && k > 1 { 1 } else if n == 0.0 && k > 2 { 2 } else { 0 };
    let s = &all[pick];
    let abs = if (pick == 1 && !conds) || (conds && pick > 0 && s.cond.as_ref().is_some_and(|c| c.0.starts_with('<') && c.1 <= 0.0)) { n.abs() } else { n };
    if s.parts.iter().any(|p| matches!(p, P::Date(..) | P::Elapsed(..) | P::AmPm(_))) {
        return match dated(s, abs) { Some(t) => Shown { text: t, color: s.color.clone() }, None => plain("#####".into()) };
    }
    Shown { text: number(s, abs), color: s.color.clone() }
}
/// General como en la celda: 10 cifras y notación científica si no cabe.
pub fn short(n: f64) -> String {
    if n == 0.0 { return "0".into(); }
    let e = n.abs().log10().floor() as i32;
    if !(-9..11).contains(&e) {
        let t = general_en(round_to(n, 5 - e));
        if t.contains('E') { return localize(&t); }
        let s = format!("{:.5e}", n);
        let (m, x) = s.split_once('e').unwrap();
        let x: i32 = x.parse().unwrap();
        return localize(&format!("{}E{}{:02}", m.trim_end_matches('0').trim_end_matches('.'), if x < 0 { '-' } else { '+' }, x.abs()));
    }
    general(round_to(n, if e < 0 { 9 } else { 9 - e }))
}

fn number(s: &Section, n: f64) -> String {
    let p = &s.parts;
    let neg = n < 0.0;
    let mut n = n.abs();
    if let Some(i) = p.iter().position(|x| *x == P::Slash) {
        let left = p[..i].iter().rev().take_while(|x| matches!(x, P::Digit(_))).count();
        let right = p[i + 1..].iter().take_while(|x| matches!(x, P::Digit(_)) || matches!(x, P::Lit(l) if l.chars().all(|c| c.is_ascii_digit()))).count();
        if left > 0 && right > 0 { return fraction(p, i, left, right, n, neg); }
    }
    for x in p { if *x == P::Pct { n = format!("{n:e}").split_once('e').and_then(|(m, e)| format!("{m}e{}", e.parse::<i32>().ok()? + 2).parse().ok()).unwrap_or(n * 100.0); } }
    if p.contains(&P::At) && !p.iter().any(|x| matches!(x, P::Digit(_))) { return p.iter().map(|x| match x { P::At => general(if neg { -n } else { n }), P::Lit(l) => l.clone(), _ => String::new() }).collect(); }
    if p.contains(&P::General) { let t: String = p.iter().map(|x| match x { P::General => short(n), P::Lit(l) => l.clone(), P::Pct => "%".into(), _ => String::new() }).collect(); return if neg { format!("-{t}") } else { t }; }
    let exp_at = p.iter().position(|x| matches!(x, P::Exp(_)));
    let body = &p[..exp_at.unwrap_or(p.len())];
    let dot = body.iter().position(|x| *x == P::Dot);
    let is_digit = |x: &P| matches!(x, P::Digit(_));
    let last = body.iter().rposition(is_digit);
    let ints: Vec<char> = body[..dot.unwrap_or(body.len())].iter().filter_map(|x| if let P::Digit(c) = x { Some(*c) } else { None }).collect();
    let decs: Vec<char> = dot.map_or(vec![], |d| body[d..].iter().filter_map(|x| if let P::Digit(c) = x { Some(*c) } else { None }).collect());
    let int_end = body[..dot.unwrap_or(body.len())].iter().rposition(is_digit);
    let first = body.iter().position(is_digit);
    let group = match (first, int_end) { (Some(a), Some(b)) => body[a..b].contains(&P::Comma), _ => false };
    // Las comas tras la última cifra dividen entre mil.
    if let Some(l) = int_end.max(last) { for x in &body[l + 1..] { if *x == P::Comma { n /= 1000.0; } else if *x != P::Dot { break; } } }
    if let (Some(d), Some(l)) = (dot, int_end) { if l < d { for x in &body[l + 1..d] { if *x == P::Comma { n /= 1000.0; } } } }
    let mut exp = 0i32;
    if exp_at.is_some() && n != 0.0 {
        let w = ints.len().max(1) as i32;
        exp = n.log10().floor() as i32;
        exp = if ints.contains(&'#') && w > 1 { exp.div_euclid(w) * w } else { exp - ints.iter().filter(|c| **c == '0').count().max(1) as i32 + 1 };
        let scale = |n: f64, e: i32| format!("{n:e}").split_once('e').and_then(|(m, x)| format!("{m}e{}", x.parse::<i32>().ok()? - e).parse::<f64>().ok()).unwrap_or(n);
        let m = scale(n, exp);
        if round_to(m, decs.len() as i32) >= 10f64.powi(if ints.contains(&'#') && w > 1 { w } else { w.max(1) }) { exp += if ints.contains(&'#') && w > 1 { w } else { 1 }; }
        n = scale(n, exp);
    }
    let text = format!("{:.*}", decs.len(), round_to(n, decs.len() as i32));
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let zero = text.bytes().all(|b| b == b'0' || b == b'.');
    let mut frac: Vec<char> = frac.chars().collect();
    for i in (0..decs.len()).rev() { if frac[i] != '0' || decs[i] == '0' { break; } frac[i] = if decs[i] == '?' { ' ' } else { '\0' }; }
    let int = if int == "0" { "" } else { int };
    let mut digits: Vec<char> = int.chars().collect();
    let mut out = String::new();
    let sign = neg && (!zero || exp_at.is_some());
    // Se reparte la parte entera entre las posiciones, de derecha a izquierda.
    let slots = ints.len();
    let extra = digits.len().saturating_sub(slots);
    let mut lead = digits.drain(..extra).collect::<Vec<_>>();
    let pad = slots - digits.len();
    let mut seen = 0;
    let total = |left: usize| group && left > 0 && left % 3 == 0;
    let (mut started, mut d_i) = (false, 0);
    for (i, x) in body.iter().enumerate() {
        match x {
            P::Digit(c) if dot.is_none_or(|d| i < d) => {
                let left_after = slots - seen - 1;
                if seen == 0 { for (q, ch) in lead.drain(..).enumerate() { out.push(ch); started = true; if total(extra - q - 1 + slots) { out.push(locale::thousands()); } } }
                let ch = if seen < pad { match c { '0' => Some('0'), '?' => Some(' '), _ => None } } else { Some(digits[seen - pad]) };
                if let Some(ch) = ch { out.push(ch); started |= ch != ' '; if total(left_after) && started { out.push(locale::thousands()); } }
                seen += 1;
            }
            P::Digit(_) => { if frac[d_i] != '\0' { out.push(frac[d_i]); } d_i += 1; }
            P::Dot => { if slots == 0 { out.push_str(int); } out.push(locale::decimal()); }
            P::Pct => out.push('%'),
            P::Lit(l) => out.push_str(l),
            _ => {}
        }
    }
    if let Some(e) = exp_at {
        let P::Exp(plus) = p[e] else { unreachable!() };
        let w = p[e + 1..].iter().filter(|x| is_digit(x)).count();
        out.push('E');
        if exp < 0 { out.push('-'); } else if plus { out.push('+'); }
        out.push_str(&format!("{:0>w$}", exp.abs()));
        for x in &p[e + 1..] { match x { P::Lit(l) => out.push_str(l), P::Pct => out.push('%'), _ => {} } }
    }
    if sign { format!("-{out}") } else { out }
}
fn fraction(p: &[P], i: usize, left: usize, right: usize, n: f64, neg: bool) -> String {
    let whole = p[..i - left].iter().any(|x| matches!(x, P::Digit(_)));
    let fixed: Option<u64> = p[i + 1..i + 1 + right].iter().map(|x| if let P::Lit(l) = x { l.clone() } else { "0".into() }).collect::<String>().parse().ok().filter(|n| *n > 0);
    let (w, f) = if whole { (n.trunc(), n.fract()) } else { (0.0, n) };
    let (mut a, b) = match fixed { Some(d) => ((f * d as f64).round() as u64, d), None => near(f, 10u64.pow(right.min(7) as u32) - 1) };
    let mut w = w as u64;
    if whole && a == b { w += 1; a = 0; }
    let mut out = String::new();
    if neg { out.push('-'); }
    if whole { if w > 0 || a == 0 { out.push_str(&w.to_string()); } out.push(' '); }
    if whole && a == 0 { return out + &" ".repeat(left + 1 + right); }
    out + &format!("{a:>left$}/{b:<right$}")
}
fn near(x: f64, max: u64) -> (u64, u64) {
    let (mut best, mut err) = ((x.round() as u64, 1), (x - x.round()).abs());
    for d in 2..=max.min(9999) { let a = (x * d as f64).round(); let e = (x - a / d as f64).abs(); if e < err - 1e-13 { best = (a as u64, d); err = e; if e < 1e-13 { break; } } }
    best
}

fn dated(s: &Section, n: f64) -> Option<String> {
    let elapsed = s.parts.iter().any(|p| matches!(p, P::Elapsed(..)));
    if (n < 0.0 && !elapsed) || n >= 2_958_466.0 { return None; }
    let neg = n < 0.0;
    let n = n.abs();
    let frac = s.parts.iter().find_map(|p| if let P::Frac(k) = p { Some(*k) } else { None }).unwrap_or(0);
    // Se redondea a lo más pequeño que se muestra.
    let unit = 86400.0 * 10f64.powi(frac as i32);
    let t = (n * unit + 1e-4).round() / unit;
    let secs = (t * 86400.0 + 1e-7).floor();
    let day = (secs / 86400.0).floor();
    // Los primeros días siguen el calendario de Excel, con su 29 de febrero de 1900.
    let (y, m, d) = if day == 0.0 { (1900, 1, 0) } else if day == 60.0 { (1900, 2, 29) } else { date::to_ymd(if day < 60.0 { day + 1.0 } else { day }) };
    let (h, mi, sec) = ((secs as i64 / 3600) % 24, (secs as i64 / 60) % 60, secs as i64 % 60);
    let half = s.parts.iter().any(|p| matches!(p, P::AmPm(_)));
    let mut out = if neg { "-".to_string() } else { String::new() };
    let time = |p: Option<&P>, c: char| matches!(p, Some(P::Date(x, _) | P::Elapsed(x, _)) if *x == c);
    let marks: Vec<&P> = s.parts.iter().filter(|p| !matches!(p, P::Lit(_))).collect();
    let mut k = 0;
    for p in &s.parts {
        let at = k;
        if !matches!(p, P::Lit(_)) { k += 1; }
        match p {
            P::Lit(l) => out.push_str(l),
            P::Date('y', w) => out.push_str(&if *w <= 2 { format!("{:02}", y % 100) } else { format!("{y:04}") }),
            P::Date('m', w) => {
                let minutes = *w <= 2 && ((at > 0 && time(Some(marks[at - 1]), 'h')) || time(marks.get(at + 1).copied(), 's'));
                let name = locale::months()[m as usize - 1];
                out.push_str(&match (minutes, w) { (true, 1) => mi.to_string(), (true, _) => format!("{mi:02}"), (_, 1) => m.to_string(), (_, 2) => format!("{m:02}"), (_, 3) => name.chars().take(3).collect(), (_, 5) => name.chars().take(1).flat_map(char::to_uppercase).collect(), _ => name.to_string() });
            }
            P::Date('d', w) => { let name = locale::days()[date::weekday(day) as usize]; out.push_str(&match w { 1 => d.to_string(), 2 => format!("{d:02}"), 3 => name.chars().take(3).collect(), _ => name.to_string() }) }
            P::Date('h', w) => { let h = if half { (h + 11) % 12 + 1 } else { h }; out.push_str(&if *w == 1 { h.to_string() } else { format!("{h:02}") }) }
            P::Date('s', w) => out.push_str(&if *w == 1 { sec.to_string() } else { format!("{sec:02}") }),
            P::Elapsed(c, w) => { let v = (secs / match c { 'h' => 3600.0, 'm' => 60.0, _ => 1.0 }).floor() as i64; out.push_str(&format!("{v:0>w$}")) }
            P::Frac(w) => { let f = ((t * 86400.0 - secs).max(0.0) * 10f64.powi(*w as i32)).round() as i64; out.push(locale::decimal()); out.push_str(&format!("{f:0>w$}")) }
            P::AmPm(long) => out.push_str(match (h < 12, long) { (true, true) => "AM", (false, true) => "PM", (true, false) => "A", (false, false) => "P" }),
            P::Digit(c) => out.push(*c),
            P::Dot => out.push('.'), P::Comma => out.push(','), P::Slash => out.push('/'),
            _ => {}
        }
    }
    Some(out)
}

/// Código escrito en español (`0,00`, `dd/mm/aaaa`) a la forma de los archivos.
const COLORS: [(&str, &str); 8] = [("Rojo", "Red"), ("Azul", "Blue"), ("Verde", "Green"), ("Amarillo", "Yellow"), ("Fucsia", "Magenta"), ("Aguamarina", "Cyan"), ("Negro", "Black"), ("Blanco", "White")];
pub fn code_from_local(code: &str) -> String {
    if !locale::is_es() { return code.into(); }
    COLORS.iter().fold(swap(code, true), |c, (es, en)| c.replace(&format!("[{es}]"), &format!("[{en}]")).replace(&format!("[{}]", es.to_uppercase()), &format!("[{en}]")).replace(&format!("[{}]", es.to_lowercase()), &format!("[{en}]")))
}
pub fn code_to_local(code: &str) -> String { if locale::is_es() { COLORS.iter().fold(swap(code, false), |c, (es, en)| c.replace(&format!("[{en}]"), &format!("[{es}]"))) } else { code.into() } }
fn swap(code: &str, input: bool) -> String {
    let mut quoted = false;
    let mut skip = false;
    let mut depth = 0;
    let (from, to) = if input { ('a', 'y') } else { ('y', 'a') };
    // En «AM/PM» la «a» no es un año.
    let code = code.replace("AM/PM", "\u{1}").replace("General", "\u{2}").replace("Estándar", "\u{2}");
    let digits = code.contains(['0', '#', '?']);
    code.chars().map(|c| {
        if skip { skip = false; return c; }
        match c {
            '"' => { quoted = !quoted; c }
            _ if quoted => c,
            '\\' | '_' => { skip = true; c }
            '[' => { depth += 1; c } ']' => { depth -= 1; c }
            _ if depth > 0 => c,
            ',' if digits => '.', '.' if digits => ',',
            c if c.to_ascii_lowercase() == from => to,
            c => c,
        }
    }).collect::<String>().replace('\u{1}', "AM/PM").replace('\u{2}', if input { "General" } else { "Estándar" })
}

/// Un decimal más o menos en el formato.
pub fn step_decimals(code: &str, up: bool, sample: f64) -> String {
    let base = if code.is_empty() || code.eq_ignore_ascii_case("general") {
        let d = general_en(sample).split_once('.').map_or(0, |(_, f)| f.split('E').next().unwrap().len()).min(9);
        if d == 0 { "0".to_string() } else { format!("0.{}", "0".repeat(d)) }
    } else { code.to_string() };
    if is_date(&base) { return base; }
    base.split(';').map(|s| {
        let c: Vec<char> = s.chars().collect();
        let Some(last) = c.iter().rposition(|x| matches!(x, '0' | '#' | '?')) else { return s.to_string() };
        let end = c[..last].iter().position(|x| *x == 'E').map_or(last, |e| c[..e].iter().rposition(|x| matches!(x, '0' | '#' | '?')).unwrap_or(last));
        let dot = c[..end].iter().rposition(|x| *x == '.');
        let mut o = c.clone();
        match (up, dot) {
            (true, Some(_)) => o.insert(end + 1, '0'),
            (true, None) => { o.insert(end + 1, '0'); o.insert(end + 1, '.'); }
            (false, Some(d)) => { o.remove(end); if end - 1 == d { o.remove(d); } }
            (false, None) => {}
        }
        o.into_iter().collect()
    }).collect::<Vec<String>>().join(";")
}
pub fn sample(code: &str, n: f64) -> String { format(&num(n), code).text }
