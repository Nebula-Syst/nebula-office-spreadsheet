//! Funciones de texto.

use crate::{
    eval::{Ctx, V},
    functions::{chars, f, given, opt, opt_num, wildcard, Func, Run::*},
    input, locale, numfmt,
    value::{fold, num, Array, Res, Value, E},
};
use std::rc::Rc;

const MAX: usize = 32767;
fn text(a: &[Value], i: usize) -> Res<Rc<str>> { a.get(i).map_or(Ok("".into()), Value::to_text) }
fn count(a: &[Value], i: usize, d: f64) -> Res<usize> { let n = opt_num(a, i, d)?; if n < 0.0 { Err(E::Value) } else { Ok(n as usize) } }
fn fit(s: String) -> Res<Value> { if s.chars().count() > MAX { Err(E::Value) } else { Ok(s.into()) } }
fn proper(s: &str) -> String {
    let mut start = true;
    s.chars().flat_map(|c| { let up = start; start = !c.is_alphabetic(); if up { c.to_uppercase().collect::<Vec<_>>() } else { c.to_lowercase().collect() } }).collect()
}
fn find(a: &[Value], loose: bool) -> Res<Value> {
    let (needle, hay) = (text(a, 0)?, text(a, 1)?);
    let from = opt_num(a, 2, 1.0)?;
    let hay: Vec<char> = if loose { chars(&hay) } else { hay.chars().collect() };
    if from < 1.0 || from as usize > hay.len() + 1 { return Err(E::Value); }
    let from = from as usize - 1;
    let at = if loose {
        let mut p = chars(&needle);
        p.push('*');
        (from..=hay.len()).find(|i| wildcard(&p, &hay[*i..]))
    } else {
        let p: Vec<char> = needle.chars().collect();
        (from..=hay.len()).find(|i| hay[*i..].starts_with(&p))
    };
    at.map(|i| num(i as f64 + 1.0)).ok_or(E::Value)
}
fn substitute(a: &[Value]) -> Res<Value> {
    let (s, old, new) = (text(a, 0)?, text(a, 1)?, text(a, 2)?);
    if old.is_empty() { return Ok(Value::Str(s)); }
    match opt(a, 3) {
        None => fit(s.replace(&*old, &new)),
        Some(n) => {
            let n = n.to_num()?;
            if n < 1.0 { return Err(E::Value); }
            Ok(match s.match_indices(&*old).nth(n as usize - 1) { Some((i, _)) => format!("{}{new}{}", &s[..i], &s[i + old.len()..]).into(), None => Value::Str(s) })
        }
    }
}
/// TEXTBEFORE y TEXTAFTER.
fn around(c: &Ctx, a: &[V], before: bool) -> Res<V> {
    let marks: Vec<String> = c.array(&a[1])?.data.iter().map(|v| v.to_text().map(|s| s.to_string())).collect::<Res<_>>()?;
    let (n, loose, end) = (c.num(a, 2, 1.0)?.trunc() as i64, c.bool(a, 3, false)?, c.bool(a, 4, false)?);
    if n == 0 { return Err(E::Value); }
    c.map1(a[0].clone(), |v| {
        let s = v.to_text()?;
        if marks.iter().any(String::is_empty) { return Ok(if (n > 0) == before { "".into() } else { v.clone() }); }
        let hits = splits(&s, &marks, loose);
        let k = if n > 0 { n as usize - 1 } else { match hits.len().checked_sub(n.unsigned_abs() as usize) { Some(k) => k, None => usize::MAX } };
        if let Some((i, j)) = hits.get(k) { return Ok(if before { &s[..*i] } else { &s[*j..] }.into()); }
        if end && (k == hits.len() || (n < 0 && n.unsigned_abs() as usize == hits.len() + 1)) { return Ok(if (n > 0) == before { v.clone() } else { "".into() }); }
        given(a, 5).map_or(Err(E::Na), |v| Ok(c.scalar(v)))
    })
}
fn splits(s: &str, marks: &[String], loose: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let hit = marks.iter().filter(|m| !m.is_empty()).find_map(|m| {
            if !loose { return s[i..].starts_with(m.as_str()).then_some(m.len()); }
            let n = m.chars().count();
            let part: String = s[i..].chars().take(n).collect();
            (fold(&part) == fold(m)).then_some(part.len())
        });
        match hit { Some(n) => { out.push((i, i + n)); i += n; } None => i += s[i..].chars().next().unwrap().len_utf8() }
    }
    out
}
fn cut<'a>(s: &'a str, marks: &[String], loose: bool, skip: bool) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut at = 0;
    for (i, j) in splits(s, marks, loose) { out.push(&s[at..i]); at = j; }
    out.push(&s[at..]);
    if skip { out.retain(|s| !s.is_empty()); }
    out
}
fn text_split(c: &Ctx, a: &[V]) -> Res<V> {
    let marks = |i: usize| given(a, i).map_or(Ok(vec![]), |v| c.array(v)?.data.iter().map(|v| v.to_text().map(|s| s.to_string())).collect::<Res<Vec<_>>>());
    let s = c.scalar(&a[0]).to_text()?;
    let (cols, rows, skip, loose) = (marks(1)?, marks(2)?, c.bool(a, 3, false)?, c.bool(a, 4, false)?);
    if cols.is_empty() && rows.is_empty() { return Err(E::Value); }
    let pad = given(a, 5).map_or(Value::Err(E::Na), |v| c.scalar(v));
    let lines = if rows.is_empty() { vec![&*s] } else { cut(&s, &rows, loose, skip) };
    let grid = lines.into_iter().map(|l| if cols.is_empty() { vec![Value::from(l)] } else { cut(l, &cols, loose, skip).into_iter().map(Value::from).collect() }).collect();
    Ok(Array::from_rows(grid, pad).into())
}
fn join(c: &Ctx, a: &[V]) -> Res<V> {
    let marks: Vec<Rc<str>> = c.array(&a[0])?.data.iter().map(Value::to_text).collect::<Res<_>>()?;
    let skip = c.bool(a, 1, true)?;
    let mut out = String::new();
    let mut n = 0;
    c.each(&a[2..], |v, _| {
        let t = v.to_text()?;
        if skip && t.is_empty() { return Ok(()); }
        if n > 0 { out.push_str(&marks[(n - 1) % marks.len()]); }
        out.push_str(&t);
        n += 1;
        Ok(())
    })?;
    fit(out).map(V::S)
}
fn regex(p: &str, loose: bool) -> Res<regex_lite::Regex> { regex_lite::RegexBuilder::new(p).case_insensitive(loose).size_limit(1 << 20).build().map_err(|_| E::Value) }
fn fixed(a: &[Value], money: bool) -> Res<Value> {
    let (n, d) = (a[0].to_num()?, opt_num(a, 1, 2.0)?.trunc() as i32);
    let n = crate::value::round_to(n, d);
    let zeros = if d > 0 { format!(".{}", "0".repeat(d.min(30) as usize)) } else { String::new() };
    let body = if a.get(2).is_some_and(|v| v.to_bool().unwrap_or(false)) { format!("0{zeros}") } else { format!("#,##0{zeros}") };
    let code = if !money { body } else if locale::is_es() { format!("{body} \"€\"") } else { format!("\"$\"{body};(\"$\"{body})") };
    Ok(numfmt::format(&num(n), &code).text.into())
}

pub static LIST: &[Func] = &[
    f("LEN", 1, 1, Each(|a| Ok(num(text(a, 0)?.encode_utf16().count() as f64)))),
    f("LEFT", 1, 2, Each(|a| Ok(text(a, 0)?.chars().take(count(a, 1, 1.0)?).collect::<String>().into()))),
    f("RIGHT", 1, 2, Each(|a| { let s = text(a, 0)?; let n = s.chars().count(); Ok(s.chars().skip(n.saturating_sub(count(a, 1, 1.0)?)).collect::<String>().into()) })),
    f("MID", 3, 3, Each(|a| { let i = a[1].to_num()?; if i < 1.0 { return Err(E::Value); } Ok(text(a, 0)?.chars().skip(i as usize - 1).take(count(a, 2, 0.0)?).collect::<String>().into()) })),
    f("UPPER", 1, 1, Each(|a| Ok(text(a, 0)?.to_uppercase().into()))), f("LOWER", 1, 1, Each(|a| Ok(text(a, 0)?.to_lowercase().into()))), f("PROPER", 1, 1, Each(|a| Ok(proper(&text(a, 0)?).into()))),
    f("TRIM", 1, 1, Each(|a| Ok(text(a, 0)?.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ").into()))),
    f("CLEAN", 1, 1, Each(|a| Ok(text(a, 0)?.chars().filter(|c| *c >= ' ').collect::<String>().into()))),
    f("CONCAT", 1, 255, All(|c, a| { let mut s = String::new(); c.each(a, |v, _| { s.push_str(&v.to_text()?); Ok(()) })?; fit(s).map(V::S) })),
    f("CONCATENATE", 1, 255, Each(|a| { let mut s = String::new(); for v in a { s.push_str(&v.to_text()?); } fit(s) })),
    f("TEXTJOIN", 3, 255, All(join)), f("TEXTSPLIT", 2, 6, All(text_split)), f("TEXTBEFORE", 2, 6, All(|c, a| around(c, a, true))), f("TEXTAFTER", 2, 6, All(|c, a| around(c, a, false))),
    f("EXACT", 2, 2, Each(|a| Ok(Value::Bool(text(a, 0)? == text(a, 1)?)))),
    f("FIND", 2, 3, Each(|a| find(a, false))), f("SEARCH", 2, 3, Each(|a| find(a, true))),
    f("SUBSTITUTE", 3, 4, Each(substitute)),
    f("REPLACE", 4, 4, Each(|a| { let s: Vec<char> = text(a, 0)?.chars().collect(); let i = a[1].to_num()?; if i < 1.0 { return Err(E::Value); } let i = (i as usize - 1).min(s.len()); let j = (i + count(a, 2, 0.0)?).min(s.len()); Ok(format!("{}{}{}", s[..i].iter().collect::<String>(), text(a, 3)?, s[j..].iter().collect::<String>()).into()) })),
    f("REPT", 2, 2, Each(|a| { let (s, n) = (text(a, 0)?, count(a, 1, 0.0)?); if s.chars().count().saturating_mul(n) > MAX { return Err(E::Value); } Ok(s.repeat(n).into()) })),
    f("CHAR", 1, 1, Each(|a| { let n = a[0].to_num()?.trunc(); if !(1.0..=255.0).contains(&n) { return Err(E::Value); } let n = n as u8; Ok(win1252(n).to_string().into()) })),
    f("UNICHAR", 1, 1, Each(|a| { let n = a[0].to_num()?.trunc(); if n < 1.0 { return Err(E::Value); } char::from_u32(n as u32).map(|c| c.to_string().into()).ok_or(E::Value) })),
    f("CODE", 1, 1, Each(|a| { let c = text(a, 0)?.chars().next().ok_or(E::Value)?; Ok(num((1..=255u8).find(|b| win1252(*b) == c).map_or(63.0, |b| b as f64))) })),
    f("UNICODE", 1, 1, Each(|a| text(a, 0)?.chars().next().map(|c| num(c as u32 as f64)).ok_or(E::Value))),
    f("T", 1, 1, Each(|a| Ok(if let Value::Str(_) = &a[0] { a[0].clone() } else { "".into() }))),
    f("VALUE", 1, 1, Each(|a| a[0].to_num().map(num))),
    f("NUMBERVALUE", 1, 3, Each(|a| {
        let (d, g) = (opt(a, 1).map_or(Ok(locale::decimal().to_string().into()), Value::to_text)?, opt(a, 2).map_or(Ok(locale::thousands().to_string().into()), Value::to_text)?);
        let s: String = text(a, 0)?.chars().filter(|c| !c.is_whitespace()).collect();
        if s.is_empty() { return Ok(num(0.0)); }
        let n = s.trim_end_matches('%');
        let pct = s.len() - n.len();
        let (i, frac) = n.split_once(d.chars().next().ok_or(E::Value)?).unwrap_or((n, ""));
        let i: String = i.chars().filter(|c| !g.starts_with(*c)).collect();
        if frac.contains(|c: char| !c.is_ascii_digit()) { return Err(E::Value); }
        format!("{i}.{frac}0e-{}", pct * 2).parse().map(num).map_err(|_| E::Value)
    })),
    f("TEXT", 2, 2, Each(|a| if text(a, 1)?.is_empty() { Ok("".into()) } else { Ok(numfmt::format(&match &a[0] { Value::Empty => num(0.0), Value::Str(s) => input::number_in_text(s).map_or(a[0].clone(), num), v => v.clone() }, &numfmt::code_from_local(&text(a, 1)?)).text.into()) }.and_then(|v: Value| if matches!(&v, Value::Str(s) if &**s == "#####") { Err(E::Value) } else { Ok(v) }))),
    f("FIXED", 1, 3, Each(|a| fixed(a, false))), f("DOLLAR", 1, 2, Each(|a| fixed(a, true))),
    f("ENCODEURL", 1, 1, Each(|a| Ok(text(a, 0)?.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>().into()))),
    f("VALUETOTEXT", 1, 2, Raw(|a| shown(&a[0], opt_num(a, 1, 0.0)? == 1.0).map(Value::from))),
    f("ARRAYTOTEXT", 1, 2, All(|c, a| {
        let (t, strict) = (c.array(&a[0])?, c.num(a, 1, 0.0)? == 1.0);
        let rows: Vec<String> = (0..t.rows).map(|r| t.row(r).iter().map(|v| shown(v, strict)).collect::<Res<Vec<_>>>().map(|v| v.join(if strict { "," } else { ", " }))).collect::<Res<_>>()?;
        fit(if strict { format!("{{{}}}", rows.join(";")) } else { rows.join(", ") }).map(V::S)
    })),
    f("REGEXTEST", 2, 3, Each(|a| Ok(Value::Bool(regex(&text(a, 1)?, opt_num(a, 2, 0.0)? == 1.0)?.is_match(&text(a, 0)?))))),
    f("REGEXREPLACE", 3, 5, Each(|a| { let s = text(a, 0)?; let new = text(a, 2)?; let re = regex(&text(a, 1)?, opt_num(a, 4, 0.0)? == 1.0)?; let n = opt_num(a, 3, 0.0)? as usize; Ok(if n == 0 { re.replace_all(&s, &*new).into_owned().into() } else { let mut k = 0; re.replace_all(&s, |m: &regex_lite::Captures| { k += 1; if k == n { let mut o = String::new(); m.expand(&new, &mut o); o } else { m[0].to_string() } }).into_owned().into() }) })),
    f("REGEXEXTRACT", 2, 4, All(|c, a| {
        let (s, re, mode) = (c.scalar(&a[0]).to_text()?, regex(&c.scalar(&a[1]).to_text()?, c.num(a, 3, 0.0)? == 1.0)?, c.num(a, 2, 0.0)? as i64);
        Ok(match mode {
            1 => { let v: Vec<Value> = re.find_iter(&s).map(|m| m.as_str().into()).collect(); if v.is_empty() { return Err(E::Na); } Array::column(v).into() }
            2 => { let m = re.captures(&s).ok_or(E::Na)?; let v: Vec<Value> = m.iter().skip(1).map(|g| g.map_or("", |g| g.as_str()).into()).collect(); if v.is_empty() { return Err(E::Na); } Array::new(1, v.len(), v).into() }
            _ => V::S(re.find(&s).ok_or(E::Na)?.as_str().into()),
        })
    })),
];
fn shown(v: &Value, strict: bool) -> Res<String> { Ok(match v { Value::Str(s) if strict => format!("\"{}\"", s.replace('"', "\"\"")), Value::Err(e) => e.local().into(), v => v.to_text()?.to_string() }) }
fn win1252(b: u8) -> char {
    const HIGH: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    if (128..160).contains(&b) { HIGH[b as usize - 128] } else { b as char }
}
