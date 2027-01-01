//! Funciones de fecha y hora.

use crate::{
    date::*,
    eval::{Ctx, V},
    functions::{f, given, opt, opt_num, Func, Run::*},
    input, locale,
    value::{num, Res, Value, E},
};

fn day(v: &Value) -> Res<f64> { let n = v.to_num()?; if (0.0..2958466.0).contains(&n) { Ok(n.floor()) } else { Err(E::Num) } }
fn week(a: &[Value]) -> Res<Value> {
    let (d, k) = (day(&a[0])?, opt_num(a, 1, 1.0)? as i64);
    if k == 21 { return Ok(num(iso_week(d))); }
    let start = match k { 1 | 17 => 0, 2 | 11 => 1, 12..=16 => k - 10, _ => return Err(E::Num) };
    let first = from_ymd(to_ymd(d).0, 1, 1);
    Ok(num(((d - first + (weekday(first) - start).rem_euclid(7) as f64) / 7.0).floor() + 1.0))
}
fn iso_week(d: f64) -> f64 {
    let thursday = d - ((weekday(d) + 6) % 7) as f64 + 3.0;
    ((thursday - from_ymd(to_ymd(thursday).0, 1, 1)) / 7.0).floor() + 1.0
}
fn date_dif(a: &[Value]) -> Res<Value> {
    let (s, e) = (day(&a[0])?, day(&a[1])?);
    if s > e { return Err(E::Num); }
    let ((y1, m1, d1), (y2, m2, d2)) = (to_ymd(s), to_ymd(e));
    let months = (y2 - y1) * 12 + m2 - m1 - (d2 < d1) as i64;
    Ok(num(match a[2].to_text()?.to_uppercase().as_str() {
        "Y" => (months / 12) as f64,
        "M" => months as f64,
        "D" => e - s,
        "YM" => (months % 12) as f64,
        "MD" => if d2 >= d1 { (d2 - d1) as f64 } else { let (y, m) = if m2 == 1 { (y2 - 1, 12) } else { (y2, m2 - 1) }; (month_days(y, m) - d1 + d2).max(0) as f64 },
        "YD" => { let from = from_ymd(if (m2, d2) >= (m1, d1) { y2 } else { y2 - 1 }, m1, d1); e - from }
        _ => return Err(E::Num),
    }))
}
/// Días de descanso: por número (1 = sábado y domingo) o como «0000011» desde el lunes.
fn weekend(v: Option<Value>) -> Res<[bool; 7]> {
    let mut off = [false; 7]; // domingo = 0
    match v {
        None | Some(Value::Empty) => { off[0] = true; off[6] = true; }
        Some(Value::Str(s)) => {
            if s.len() != 7 || s.contains(|c| c != '0' && c != '1') { return Err(E::Value); }
            for (i, c) in s.chars().enumerate() { off[(i + 1) % 7] = c == '1'; }
        }
        Some(v) => match v.to_num()? as i64 { k @ 1..=7 => { off[((k + 5) % 7) as usize] = true; off[((k + 6) % 7) as usize] = true; } k @ 11..=17 => off[(k - 11) as usize] = true, _ => return Err(E::Num) },
    }
    Ok(off)
}
fn holidays(c: &Ctx, a: &[V], i: usize) -> Res<Vec<i64>> {
    let mut out = Vec::new();
    if let Some(v) = given(a, i) { c.each(std::slice::from_ref(v), |v, _| { if !v.is_empty() { out.push(day(v)? as i64); } Ok(()) })?; }
    Ok(out)
}
fn net_days(c: &Ctx, a: &[V], intl: bool) -> Res<V> {
    let off = weekend(if intl { given(a, 2).map(|v| c.scalar(v)) } else { None })?;
    let free = holidays(c, a, 2 + intl as usize)?;
    c.lift(&a[..2], |v| {
        let (x, y) = (day(&v[0])? as i64, day(&v[1])? as i64);
        let (lo, hi) = (x.min(y), x.max(y));
        let n = (lo..=hi).filter(|d| !off[weekday(*d as f64) as usize] && !free.contains(d)).count() as f64;
        Ok(num(if x > y { -n } else { n }))
    })
}
fn work_day(c: &Ctx, a: &[V], intl: bool) -> Res<V> {
    let off = weekend(if intl { given(a, 2).map(|v| c.scalar(v)) } else { None })?;
    if off.iter().all(|o| *o) { return Err(E::Value); }
    let free = holidays(c, a, 2 + intl as usize)?;
    c.lift(&a[..2], |v| {
        let (mut d, n) = (day(&v[0])? as i64, v[1].to_num()?.trunc() as i64);
        let mut left = n.abs();
        while left > 0 {
            d += n.signum();
            if !(0..2958466).contains(&d) { return Err(E::Num); }
            if !off[weekday(d as f64) as usize] && !free.contains(&d) { left -= 1; }
        }
        Ok(num(d as f64))
    })
}
fn part(a: &[Value], g: fn((i64, i64, i64)) -> i64) -> Res<Value> { Ok(num(g(to_ymd(day(&a[0])?)) as f64)) }
fn clock(a: &[Value], g: fn((i64, i64, i64)) -> i64) -> Res<Value> { let n = a[0].to_num()?; if n < 0.0 { Err(E::Num) } else { Ok(num(g(hms(n)) as f64)) } }

pub static LIST: &[Func] = &[
    f("TODAY", 0, 0, Each(|_| Ok(num(locale::now().floor())))), f("NOW", 0, 0, Each(|_| Ok(num(locale::now())))),
    f("DATE", 3, 3, Each(|a| { let y = a[0].to_num()?.trunc(); if !(0.0..10000.0).contains(&y) { return Err(E::Num); } let y = if y < 1900.0 { y + 1900.0 } else { y }; let d = from_ymd(y as i64, a[1].to_num()?.trunc() as i64, 1) + a[2].to_num()?.trunc() - 1.0; day(&num(d)).map(num) })),
    f("TIME", 3, 3, Each(|a| { let s = a[0].to_num()?.trunc() * 3600.0 + a[1].to_num()?.trunc() * 60.0 + a[2].to_num()?.trunc(); if s < 0.0 { Err(E::Num) } else { Ok(num(s / 86400.0 % 1.0)) } })),
    f("DATEVALUE", 1, 1, Each(|a| match &a[0] { Value::Str(s) => input::number_in_text(s).map(|n| num(n.floor())).ok_or(E::Value), v => day(v).map(num) })),
    f("TIMEVALUE", 1, 1, Each(|a| match &a[0] { Value::Str(s) => input::number_in_text(s).map(|n| num(n.fract())).ok_or(E::Value), v => Ok(num(v.to_num()?.fract())) })),
    f("YEAR", 1, 1, Each(|a| part(a, |d| d.0))), f("MONTH", 1, 1, Each(|a| part(a, |d| d.1))), f("DAY", 1, 1, Each(|a| part(a, |d| d.2))),
    f("HOUR", 1, 1, Each(|a| clock(a, |t| t.0))), f("MINUTE", 1, 1, Each(|a| clock(a, |t| t.1))), f("SECOND", 1, 1, Each(|a| clock(a, |t| t.2))),
    f("WEEKDAY", 1, 2, Each(|a| { let (d, k) = (weekday(day(&a[0])?), opt_num(a, 1, 1.0)? as i64); Ok(num(match k { 1 | 17 => d + 1, 2 | 11 => (d + 6) % 7 + 1, 3 => (d + 6) % 7, 12..=16 => (d - (k - 10)).rem_euclid(7) + 1, _ => return Err(E::Num) } as f64)) })),
    f("WEEKNUM", 1, 2, Each(week)), f("ISOWEEKNUM", 1, 1, Each(|a| Ok(num(iso_week(day(&a[0])?))))),
    f("EDATE", 2, 2, Each(|a| day(&num(add_months(day(&a[0])?, a[1].to_num()?.trunc() as i64))).map(num))),
    f("EOMONTH", 2, 2, Each(|a| { let (y, m, _) = to_ymd(add_months(day(&a[0])?, a[1].to_num()?.trunc() as i64)); day(&num(from_ymd(y, m, month_days(y, m)))).map(num) })),
    f("DAYS", 2, 2, Each(|a| Ok(num(day(&a[0])? - day(&a[1])?)))),
    f("DAYS360", 2, 3, Each(|a| { let (x, y, eu) = (day(&a[0])?, day(&a[1])?, opt(a, 2).map_or(Ok(false), Value::to_bool)?); Ok(num(days360(x, y, eu))) })),
    f("DATEDIF", 3, 3, Each(date_dif)),
    f("YEARFRAC", 2, 3, Each(|a| { let b = opt_num(a, 2, 0.0)?.trunc() as i64; if !(0..=4).contains(&b) { return Err(E::Num); } Ok(num(year_frac(day(&a[0])?, day(&a[1])?, b))) })),
    f("NETWORKDAYS", 2, 3, All(|c, a| net_days(c, a, false))), f("NETWORKDAYS.INTL", 2, 4, All(|c, a| net_days(c, a, true))),
    f("WORKDAY", 2, 3, All(|c, a| work_day(c, a, false))), f("WORKDAY.INTL", 2, 4, All(|c, a| work_day(c, a, true))),
];
