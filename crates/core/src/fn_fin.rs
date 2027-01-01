//! Funciones financieras.

use crate::{
    eval::{Ctx, V},
    functions::{f, given, opt_num, Func, Run::*},
    value::{num, Res, Value, E},
};

/// Factor acumulado `(1+r)^n` y anualidad `((1+r)^n - 1) / r`.
fn growth(r: f64, n: f64) -> (f64, f64) { if r == 0.0 { (1.0, n) } else { let g = (1.0 + r).powf(n); (g, (g - 1.0) / r) } }
fn fv(r: f64, n: f64, p: f64, v: f64, t: f64) -> f64 { let (g, s) = growth(r, n); -(v * g + p * (1.0 + r * t) * s) }
fn pmt(r: f64, n: f64, v: f64, end: f64, t: f64) -> Res<f64> { if n == 0.0 { return Err(E::Num); } let (g, s) = growth(r, n); Ok(-(v * g + end) / ((1.0 + r * t) * s)) }
fn ipmt(r: f64, k: f64, n: f64, v: f64, end: f64, t: f64) -> Res<f64> {
    if k < 1.0 || k > n { return Err(E::Num); }
    if t != 0.0 && k == 1.0 { return Ok(0.0); }
    let p = pmt(r, n, v, end, t)?;
    let i = fv(r, k - 1.0, p, v, t) * r;
    Ok(if t != 0.0 { i / (1.0 + r) } else { i })
}
fn args<const N: usize>(a: &[Value]) -> Res<[f64; N]> { let mut o = [0.0; N]; for (i, x) in o.iter_mut().enumerate() { *x = opt_num(a, i, 0.0)?; } Ok(o) }
/// Raíz por Newton y, si no converge, por bisección en tramos.
fn root(g: impl Fn(f64) -> f64, guess: f64) -> Res<f64> {
    let mut x = guess;
    for _ in 0..60 {
        let y = g(x);
        let h = 1e-6 * x.abs().max(1e-2);
        let d = (g(x + h) - g(x - h)) / (2.0 * h);
        let n = x - y / d;
        if !n.is_finite() || n <= -1.0 { break; }
        if (n - x).abs() < 1e-13 * n.abs().max(1.0) { return Ok(n); }
        x = n;
    }
    let marks = [-0.9999, -0.99, -0.9, -0.7, -0.5, -0.3, -0.1, -0.01, 0.0, 0.01, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 100.0, 1000.0];
    for w in marks.windows(2) {
        let (mut lo, mut hi) = (w[0], w[1]);
        let (a, b) = (g(lo), g(hi));
        if !a.is_finite() || !b.is_finite() || a * b > 0.0 { continue; }
        for _ in 0..200 { let m = (lo + hi) / 2.0; if g(m) * a > 0.0 { lo = m; } else { hi = m; } }
        return Ok((lo + hi) / 2.0);
    }
    Err(E::Num)
}
fn npv(r: f64, v: &[f64]) -> f64 { v.iter().enumerate().map(|(i, x)| x / (1.0 + r).powi(i as i32)).sum() }
fn mixed(v: &[f64]) -> Res<()> { if v.iter().any(|x| *x > 0.0) && v.iter().any(|x| *x < 0.0) { Ok(()) } else { Err(E::Num) } }
fn dated(c: &Ctx, v: &V, d: &V) -> Res<Vec<(f64, f64)>> {
    let p = c.pairs(v, d)?;
    let first = p.first().ok_or(E::Na)?.1.floor();
    if p.iter().any(|x| x.1.floor() < first) { return Err(E::Num); }
    Ok(p.into_iter().map(|(v, d)| (v, (d.floor() - first) / 365.0)).collect())
}
fn cumulative(a: &[Value], interest: bool) -> Res<Value> {
    let [r, n, v, s, e, t] = args(a)?;
    if r <= 0.0 || n <= 0.0 || v <= 0.0 || s < 1.0 || e < s || e > n || (t != 0.0 && t != 1.0) { return Err(E::Num); }
    let p = pmt(r, n, v, 0.0, t)?;
    let mut sum = 0.0;
    let mut k = s.ceil();
    while k <= e { let i = ipmt(r, k, n, v, 0.0, t)?; sum += if interest { i } else { p - i }; k += 1.0; }
    Ok(num(sum))
}
fn ddb(cost: f64, salvage: f64, life: f64, k: f64, factor: f64) -> f64 {
    let r = (factor / life).min(1.0);
    let before = if r >= 1.0 { if k == 1.0 { cost } else { 0.0 } } else { cost * (1.0 - r).powf(k - 1.0) };
    let after = cost * (1.0 - r).powf(k);
    (before - after.max(salvage)).max(0.0)
}
fn vdb(a: &[Value]) -> Res<Value> {
    let [cost, salvage, life, from, to, _, _] = args(a)?;
    let factor = opt_num(a, 5, 2.0)?;
    let stay = opt_num(a, 6, 0.0)? != 0.0;
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || from < 0.0 || to < from || to > life || factor <= 0.0 { return Err(E::Num); }
    let (mut book, mut sum, mut linear) = (cost, 0.0, false);
    let mut k = 0.0;
    while k < to.ceil() {
        let fast = (book * (factor / life).min(1.0)).min((book - salvage).max(0.0));
        let left = life - k;
        let line = (book - salvage).max(0.0) / left;
        if !stay && (linear || line > fast) { linear = true; }
        let d = if linear { line } else { fast };
        let share = ((k + 1.0).min(to) - k.max(from)).clamp(0.0, 1.0);
        sum += d * share;
        book -= d;
        k += 1.0;
    }
    Ok(num(sum))
}
fn db(a: &[Value]) -> Res<Value> {
    let [cost, salvage, life, k, _] = args(a)?;
    let m = opt_num(a, 4, 12.0)?.trunc();
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || k < 1.0 || !(1.0..=12.0).contains(&m) || k > life + (m < 12.0) as u8 as f64 { return Err(E::Num); }
    if cost == 0.0 { return Ok(num(0.0)); }
    let r = ((1.0 - (salvage / cost).powf(1.0 / life)) * 1000.0).round() / 1000.0;
    let mut total = cost * r * m / 12.0;
    if k == 1.0 { return Ok(num(total)); }
    let mut d = 0.0;
    let mut i = 2.0;
    while i <= k { d = (cost - total) * r * if i > life { (12.0 - m) / 12.0 } else { 1.0 }; total += d; i += 1.0; }
    Ok(num(d))
}
fn frac(a: &[Value], to_dec: bool) -> Res<Value> {
    let (x, d) = (a[0].to_num()?, a[1].to_num()?.trunc());
    if d < 0.0 { return Err(E::Num); }
    if d < 1.0 { return Err(E::Div0); }
    let k = 10f64.powf(d.log10().ceil());
    Ok(num(x.trunc() + if to_dec { x.fract() * k / d } else { x.fract() * d / k }))
}

pub static LIST: &[Func] = &[
    f("PMT", 3, 5, Each(|a| { let [r, n, v, e, t] = args(a)?; pmt(r, n, v, e, t).map(num) })),
    f("FV", 3, 5, Each(|a| { let [r, n, p, v, t] = args(a)?; Ok(num(fv(r, n, p, v, t))) })),
    f("PV", 3, 5, Each(|a| { let [r, n, p, e, t] = args(a)?; let (g, s) = growth(r, n); Ok(num(-(e + p * (1.0 + r * t) * s) / g)) })),
    f("NPER", 3, 5, Each(|a| { let [r, p, v, e, t] = args(a)?; if r == 0.0 { return if p == 0.0 { Err(E::Num) } else { Ok(num(-(v + e) / p)) }; } let k = p * (1.0 + r * t) / r; Ok(num(((k - e) / (k + v)).ln() / (1.0 + r).ln())) })),
    f("RATE", 3, 6, Each(|a| { let [n, p, v, e, t, _] = args(a)?; if n <= 0.0 { return Err(E::Num); } root(|r| { let (g, s) = growth(r, n); v * g + p * (1.0 + r * t) * s + e }, opt_num(a, 5, 0.1)?).map(num) })),
    f("IPMT", 4, 6, Each(|a| { let [r, k, n, v, e, t] = args(a)?; ipmt(r, k, n, v, e, t).map(num) })),
    f("PPMT", 4, 6, Each(|a| { let [r, k, n, v, e, t] = args(a)?; Ok(num(pmt(r, n, v, e, t)? - ipmt(r, k, n, v, e, t)?)) })),
    f("CUMIPMT", 6, 6, Each(|a| cumulative(a, true))), f("CUMPRINC", 6, 6, Each(|a| cumulative(a, false))),
    f("ISPMT", 4, 4, Each(|a| { let [r, k, n, v] = args(a)?; if n == 0.0 { Err(E::Div0) } else { Ok(num(v * r * (k / n - 1.0))) } })),
    f("NPV", 2, 255, All(|c, a| { let r = c.num(a, 0, 0.0)?; if r == -1.0 { return Err(E::Div0); } Ok((npv(r, &c.nums(&a[1..])?) / (1.0 + r)).into()) })),
    f("IRR", 1, 2, All(|c, a| { let v = c.nums(&a[..1])?; mixed(&v)?; Ok(root(|r| npv(r, &v), c.num(a, 1, 0.1)?)?.into()) })),
    f("XNPV", 3, 3, All(|c, a| { let r = c.num(a, 0, 0.0)?; if r <= -1.0 { return Err(E::Num); } Ok(dated(c, &a[1], &a[2])?.iter().map(|(v, t)| v / (1.0 + r).powf(*t)).sum::<f64>().into()) })),
    f("XIRR", 2, 3, All(|c, a| { let p = dated(c, &a[0], &a[1])?; mixed(&p.iter().map(|x| x.0).collect::<Vec<_>>())?; Ok(root(|r| p.iter().map(|(v, t)| v / (1.0 + r).powf(*t)).sum(), c.num(a, 2, 0.1)?)?.into()) })),
    f("MIRR", 3, 3, All(|c, a| {
        let (v, fin, re) = (c.nums(&a[..1])?, c.num(a, 1, 0.0)?, c.num(a, 2, 0.0)?);
        let n = v.len() as f64;
        let pick = |up: bool| v.iter().map(|x| if (*x > 0.0) == up { *x } else { 0.0 }).collect::<Vec<_>>();
        let (pos, neg) = (npv(re, &pick(true)), npv(fin, &pick(false)));
        if pos == 0.0 || neg == 0.0 { return Err(E::Div0); }
        Ok(((-pos * (1.0 + re).powf(n - 1.0) / neg).powf(1.0 / (n - 1.0)) - 1.0).into())
    })),
    f("SLN", 3, 3, Each(|a| { let [c, s, l] = args(a)?; if l == 0.0 { Err(E::Div0) } else { Ok(num((c - s) / l)) } })),
    f("SYD", 4, 4, Each(|a| { let [c, s, l, k] = args(a)?; if l <= 0.0 || k < 1.0 || k > l { Err(E::Num) } else { Ok(num((c - s) * (l - k + 1.0) * 2.0 / (l * (l + 1.0)))) } })),
    f("DB", 4, 5, Each(db)), f("VDB", 5, 7, Each(vdb)),
    f("DDB", 4, 5, Each(|a| { let [c, s, l, k, _] = args(a)?; let q = opt_num(a, 4, 2.0)?; if c < 0.0 || s < 0.0 || l <= 0.0 || k < 1.0 || k > l || q <= 0.0 { Err(E::Num) } else { Ok(num(ddb(c, s, l, k, q))) } })),
    f("EFFECT", 2, 2, Each(|a| { let (r, n) = (a[0].to_num()?, a[1].to_num()?.trunc()); if r <= 0.0 || n < 1.0 { Err(E::Num) } else { Ok(num((1.0 + r / n).powf(n) - 1.0)) } })),
    f("NOMINAL", 2, 2, Each(|a| { let (r, n) = (a[0].to_num()?, a[1].to_num()?.trunc()); if r <= 0.0 || n < 1.0 { Err(E::Num) } else { Ok(num(((1.0 + r).powf(1.0 / n) - 1.0) * n)) } })),
    f("RRI", 3, 3, Each(|a| { let [n, v, e] = args(a)?; if n <= 0.0 || v == 0.0 { Err(E::Num) } else { Ok(num((e / v).powf(1.0 / n) - 1.0)) } })),
    f("PDURATION", 3, 3, Each(|a| { let [r, v, e] = args(a)?; if r <= 0.0 || v <= 0.0 || e <= 0.0 { Err(E::Num) } else { Ok(num((e / v).ln() / (1.0 + r).ln())) } })),
    f("FVSCHEDULE", 2, 2, All(|c, a| { let v = c.num(a, 0, 0.0)?; Ok(c.nums(given(a, 1).map_or(&[], std::slice::from_ref))?.iter().fold(v, |v, r| v * (1.0 + r)).into()) })),
    f("DOLLARDE", 2, 2, Each(|a| frac(a, true))), f("DOLLARFR", 2, 2, Each(|a| frac(a, false))),
];
