//! Estadística y distribuciones.

use crate::{
    eval::{Ctx, V},
    functions::{combin, f, given, matrix, mean, opt_num, solve, sum, Func, Run::*},
    value::{num, round_to, Array, Res, Value, E},
};
use std::f64::consts::PI;

pub fn var(v: &[f64], ddof: f64) -> Res<f64> { let n = v.len() as f64; if n <= ddof { return Err(E::Div0); } Ok(dev2(v)? / (n - ddof)) }
fn dev2(v: &[f64]) -> Res<f64> { let m = mean(v)?; Ok(sum(&v.iter().map(|x| (x - m) * (x - m)).collect::<Vec<_>>())) }
pub fn median(v: Vec<f64>) -> Res<f64> { percentile(v, 0.5, false) }
fn ordered(mut v: Vec<f64>) -> Vec<f64> { v.sort_by(f64::total_cmp); v }
fn percentile(v: Vec<f64>, p: f64, exc: bool) -> Res<f64> {
    let v = ordered(v);
    let n = v.len() as f64;
    if v.is_empty() || !(0.0..=1.0).contains(&p) { return Err(E::Num); }
    let k = if exc { p * (n + 1.0) - 1.0 } else { p * (n - 1.0) };
    if k < 0.0 || k > n - 1.0 { return Err(E::Num); }
    let i = k.floor() as usize;
    Ok(if k.fract() == 0.0 { v[i] } else { v[i] + (v[i + 1] - v[i]) * k.fract() })
}
fn quantile(c: &Ctx, a: &[V], exc: bool, quarter: bool) -> Res<V> {
    let v = c.nums(&a[..1])?;
    c.map1(a[1].clone(), |k| { let k = k.to_num()?; let k = if quarter { k.trunc() / 4.0 } else { k }; if exc && (k <= 0.0 || k >= 1.0) { return Err(E::Num); } percentile(v.clone(), k, exc).map(num) })
}
fn nth(c: &Ctx, a: &[V], big: bool) -> Res<V> {
    let v = ordered(c.nums(&a[..1])?);
    c.map1(a[1].clone(), |k| { let k = k.to_num()?.ceil(); if k < 1.0 || k as usize > v.len() { return Err(E::Num); } let k = k as usize; Ok(num(if big { v[v.len() - k] } else { v[k - 1] })) })
}
fn rank(c: &Ctx, a: &[V], avg: bool) -> Res<V> {
    let v = c.nums(&a[1..2])?;
    let up = c.num(a, 2, 0.0)? != 0.0;
    c.map1(a[0].clone(), |x| { let x = x.to_num()?; let same = v.iter().filter(|y| **y == x).count() as f64; if same == 0.0 { return Err(E::Na); } let r = v.iter().filter(|y| if up { **y < x } else { **y > x }).count() as f64 + 1.0; Ok(num(if avg { r + (same - 1.0) / 2.0 } else { r })) })
}
fn percent_rank(c: &Ctx, a: &[V], exc: bool) -> Res<V> {
    let v = ordered(c.nums(&a[..1])?);
    let (x, s) = (c.num(a, 1, 0.0)?, c.num(a, 2, 3.0)?.trunc());
    if v.is_empty() || s < 1.0 { return Err(E::Num); }
    let n = v.len() as f64;
    let lo = v.iter().rposition(|y| *y <= x).ok_or(E::Na)?;
    if x > v[v.len() - 1] { return Err(E::Na); }
    let first = v.iter().position(|y| *y == x);
    let at = first.map_or_else(|| lo as f64 + (x - v[lo]) / (v[lo + 1] - v[lo]), |i| i as f64);
    let p = if exc { (at + 1.0) / (n + 1.0) } else if n == 1.0 { 1.0 } else { at / (n - 1.0) };
    let k = 10f64.powf(s);
    Ok(((p * k + 1e-9).floor() / k).into())
}
fn modes(v: Vec<f64>) -> Res<Vec<f64>> {
    let mut seen: Vec<(f64, usize)> = Vec::new();
    let mut at = std::collections::HashMap::new();
    for x in v { let i = *at.entry(x.to_bits()).or_insert_with(|| { seen.push((x, 0)); seen.len() - 1 }); seen[i].1 += 1; }
    let top = seen.iter().map(|s| s.1).max().unwrap_or(0);
    if top < 2 { return Err(E::Na); }
    Ok(seen.into_iter().filter(|s| s.1 == top).map(|s| s.0).collect())
}
fn skew(v: &[f64], pop: bool) -> Res<f64> {
    let n = v.len() as f64;
    if n < 3.0 { return Err(E::Div0); }
    let (m, s) = (mean(v)?, var(v, if pop { 0.0 } else { 1.0 })?.sqrt());
    if s == 0.0 { return Err(E::Div0); }
    let t: f64 = v.iter().map(|x| ((x - m) / s).powi(3)).sum();
    Ok(if pop { t / n } else { t * n / ((n - 1.0) * (n - 2.0)) })
}
struct Fit { n: f64, mx: f64, my: f64, sxx: f64, syy: f64, sxy: f64 }
fn fit(p: &[(f64, f64)]) -> Res<Fit> {
    if p.is_empty() { return Err(E::Div0); }
    let n = p.len() as f64;
    let (mx, my) = (p.iter().map(|p| p.0).sum::<f64>() / n, p.iter().map(|p| p.1).sum::<f64>() / n);
    let s = |g: &dyn Fn(f64, f64) -> f64| p.iter().map(|(x, y)| g(x - mx, y - my)).sum::<f64>();
    Ok(Fit { n, mx, my, sxx: s(&|x, _| x * x), syy: s(&|_, y| y * y), sxy: s(&|x, y| x * y) })
}
impl Fit {
    fn slope(&self) -> Res<f64> { if self.sxx == 0.0 { Err(E::Div0) } else { Ok(self.sxy / self.sxx) } }
    fn r(&self) -> Res<f64> { let d = (self.sxx * self.syy).sqrt(); if d == 0.0 { Err(E::Div0) } else { Ok(self.sxy / d) } }
}
/// Regresión con y en el primer argumento y x en el segundo.
fn regress(c: &Ctx, a: &[V], g: fn(Fit) -> Res<f64>) -> Res<V> { let p: Vec<_> = c.pairs(&a[0], &a[1])?.into_iter().map(|(y, x)| (x, y)).collect(); Ok(g(fit(&p)?)?.into()) }

struct Lin { coef: Vec<f64>, vars: usize, rows: usize, across: bool, x: Vec<f64>, y: Vec<f64>, k: bool }
/// Mínimos cuadrados con varias x. Los coeficientes van en el orden de las x, y al final el término constante.
fn linear(c: &Ctx, a: &[V], log: bool, konst: bool) -> Res<Lin> {
    let (yr, yc, mut y) = matrix(c, &a[0])?;
    let n = y.len();
    if log { if y.iter().any(|v| *v <= 0.0) { return Err(E::Num); } y.iter_mut().for_each(|v| *v = v.ln()); }
    let across = yr == 1 && yc > 1;
    let (vars, x) = match given(a, 1) {
        None => (1, (1..=n).map(|i| i as f64).collect()),
        Some(v) => { let (r, k, x) = matrix(c, v)?; if across { if k != n { return Err(E::Ref); } (r, (0..n).flat_map(|i| (0..r).map(move |j| (i, j))).map(|(i, j)| x[j * k + i]).collect()) } else if r * k == n { (1, x) } else if r == n { (k, x) } else { return Err(E::Ref) } }
    };
    let p = vars + konst as usize;
    // Se centran las x para no perder precisión.
    let mx: Vec<f64> = (0..vars).map(|j| if konst { (0..n).map(|i| x[i * vars + j]).sum::<f64>() / n as f64 } else { 0.0 }).collect();
    let at = |i: usize, j: usize| if j < vars { x[i * vars + j] - mx[j] } else { 1.0 };
    let ata = (0..p * p).map(|q| (0..n).map(|i| at(i, q / p) * at(i, q % p)).sum()).collect();
    let atb = (0..p).map(|j| (0..n).map(|i| at(i, j) * y[i]).sum()).collect();
    let (mut coef, det) = solve(p, ata, 1, atb);
    if det == 0.0 { return Err(E::Num); }
    if konst { let b = coef[vars] - (0..vars).map(|j| coef[j] * mx[j]).sum::<f64>(); coef[vars] = b; } else { coef.push(0.0); }
    Ok(Lin { coef, vars, rows: n, across, x, y, k: konst })
}
fn trend(c: &Ctx, a: &[V], log: bool) -> Res<V> {
    let m = linear(c, a, log, c.bool(a, 3, true)?)?;
    let (r, k, x) = match given(a, 2).or(given(a, 1)) { Some(v) => matrix(c, v)?, None => if m.across { (1, m.rows, m.x.clone()) } else { (m.rows, 1, m.x.clone()) } };
    let guess = |row: &[f64]| { let y = m.coef[m.vars] + row.iter().zip(&m.coef).map(|(x, b)| x * b).sum::<f64>(); num(if log { y.exp() } else { y }) };
    Ok(if m.vars == 1 { Array::new(r, k, x.iter().map(|x| guess(&[*x])).collect()) } else if m.across { Array::new(1, k, (0..k).map(|i| guess(&(0..m.vars).map(|j| x[j * k + i]).collect::<Vec<_>>())).collect()) } else { if k != m.vars { return Err(E::Ref); } Array::column(x.chunks(k).map(guess).collect()) }.into())
}
fn linest(c: &Ctx, a: &[V], log: bool) -> Res<V> {
    let m = linear(c, a, log, c.bool(a, 2, true)?)?;
    let show = |v: f64| num(if log { v.exp() } else { v });
    let mut top: Vec<Value> = m.coef[..m.vars].iter().rev().map(|b| show(*b)).collect();
    top.push(show(m.coef[m.vars]));
    if !c.bool(a, 3, false)? { return Ok(Array::new(1, top.len(), top).into()); }
    let (n, p) = (m.rows, m.vars + m.k as usize);
    let at = |i: usize, j: usize| if j < m.vars { m.x[i * m.vars + j] } else { 1.0 };
    let my = if m.k { sum(&m.y) / n as f64 } else { 0.0 };
    let sse: f64 = (0..n).map(|i| { let e = m.y[i] - m.coef[m.vars] - (0..m.vars).map(|j| at(i, j) * m.coef[j]).sum::<f64>(); e * e }).sum();
    let sst: f64 = m.y.iter().map(|y| (y - my) * (y - my)).sum();
    let df = n as f64 - p as f64;
    let ata: Vec<f64> = (0..p * p).map(|q| (0..n).map(|i| at(i, q / p) * at(i, q % p)).sum()).collect();
    let inv = solve(p, ata, p, (0..p * p).map(|i| (i % (p + 1) == 0) as u8 as f64).collect()).0;
    let s2 = sse / df;
    let mut se: Vec<Value> = (0..m.vars).rev().map(|j| num((s2 * inv[j * p + j]).sqrt())).collect();
    se.push(if m.k { num((s2 * inv[p * p - 1]).sqrt()) } else { E::Na.into() });
    let pair = |a: f64, b: f64| vec![num(a), num(b)];
    Ok(Array::from_rows(vec![top, se, pair(1.0 - sse / sst, s2.sqrt()), pair((sst - sse) / m.vars as f64 / s2, df), pair(sst - sse, sse)], E::Na.into()).into())
}

// ── Funciones especiales ─────────────────────────────────────
pub fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7];
    if x < 0.5 { return (PI / (PI * x).sin().abs()).ln() - ln_gamma(1.0 - x); }
    let x = x - 1.0;
    let t = x + 7.5;
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + G[1..].iter().enumerate().fold(G[0], |s, (i, g)| s + g / (x + i as f64 + 1.0)).ln()
}
/// Gamma incompleta regularizada: parte inferior y superior.
fn gamma_pq(a: f64, x: f64) -> (f64, f64) {
    if x <= 0.0 { return (0.0, 1.0); }
    let k = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1.0 {
        let (mut t, mut s, mut n) = (1.0 / a, 1.0 / a, a);
        for _ in 0..10000 { n += 1.0; t *= x / n; s += t; if t < s * 1e-17 { break; } }
        let p = s * k;
        (p, 1.0 - p)
    } else {
        let mut b = x + 1.0 - a;
        let mut c = 1e300;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..10000 {
            let an = -(i as f64) * (i as f64 - a);
            b += 2.0;
            d = 1.0 / nz(an * d + b);
            c = nz(b + an / c);
            h *= d * c;
            if (d * c - 1.0).abs() < 1e-16 { break; }
        }
        let q = h * k;
        (1.0 - q, q)
    }
}
fn nz(x: f64) -> f64 { if x.abs() < 1e-300 { 1e-300 } else { x } }
/// Beta incompleta regularizada.
fn beta_i(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 { return 0.0; }
    if x >= 1.0 { return 1.0; }
    let k = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x > (a + 1.0) / (a + b + 2.0) { return 1.0 - k * beta_cf(1.0 - x, b, a) / b; }
    k * beta_cf(x, a, b) / a
}
fn beta_cf(x: f64, a: f64, b: f64) -> f64 {
    let mut c = 1.0;
    let mut d = 1.0 / nz(1.0 - (a + b) * x / (a + 1.0));
    let mut h = d;
    for m in 1..10000 {
        let m = m as f64;
        for q in [m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m)), -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0))] {
            d = 1.0 / nz(1.0 + q * d);
            c = nz(1.0 + q / c);
            h *= d * c;
        }
        if (d * c - 1.0).abs() < 1e-16 { break; }
    }
    h
}
fn erf(x: f64) -> f64 { gamma_pq(0.5, x * x).0 * x.signum() }
fn erfc(x: f64) -> f64 { let (p, q) = gamma_pq(0.5, x * x); if x < 0.0 { 1.0 + p } else { q } }
pub fn phi(z: f64) -> f64 { 0.5 * erfc(-z / 2f64.sqrt()) }
fn pdf(z: f64) -> f64 { (-z * z / 2.0).exp() / (2.0 * PI).sqrt() }
/// Inversa de una función creciente, por bisección hasta agotar la precisión.
fn invert(g: impl Fn(f64) -> f64, p: f64, mut lo: f64, mut hi: f64) -> f64 {
    if hi.is_infinite() { hi = lo.max(1.0) + 1.0; while g(hi) < p && hi < 1e300 { hi *= 2.0; } }
    if lo.is_infinite() { lo = -1.0; while g(lo) > p && lo > -1e300 { lo *= 2.0; } }
    for _ in 0..1100 { let m = lo + (hi - lo) / 2.0; if m <= lo || m >= hi { break; } if g(m) < p { lo = m; } else { hi = m; } }
    round_to((lo + hi) / 2.0, 15 - (lo.abs().max(1e-300).log10().floor() as i32 + 1).max(-300))
}
fn norm_inv(p: f64) -> Res<f64> { if p <= 0.0 || p >= 1.0 { return Err(E::Num); } Ok(if p == 0.5 { 0.0 } else if p > 0.5 { -invert(phi, 1.0 - p, -40.0, 0.0) } else { invert(phi, p, -40.0, 0.0) }) }
fn t_cdf(x: f64, n: f64) -> f64 { let q = 0.5 * beta_i(n / (n + x * x), n / 2.0, 0.5); if x > 0.0 { 1.0 - q } else { q } }
fn t_tail(x: f64, n: f64) -> f64 { beta_i(n / (n + x * x), n / 2.0, 0.5) }
fn t_inv2(p: f64, n: f64) -> f64 { if p >= 1.0 { return 0.0; } invert(|x| 1.0 - t_tail(x, n), 1.0 - p, 0.0, f64::INFINITY) }
fn f_cdf(x: f64, a: f64, b: f64) -> f64 { if x <= 0.0 { 0.0 } else { beta_i(a * x / (a * x + b), a / 2.0, b / 2.0) } }
fn f_tail(x: f64, a: f64, b: f64) -> f64 { if x <= 0.0 { 1.0 } else { beta_i(b / (a * x + b), b / 2.0, a / 2.0) } }
fn ln_combin(n: f64, k: f64) -> f64 { ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0) }
fn binom(k: f64, n: f64, p: f64) -> f64 { if p == 0.0 { return (k == 0.0) as u8 as f64; } if p == 1.0 { return (k == n) as u8 as f64; } (ln_combin(n, k) + k * p.ln() + (n - k) * (1.0 - p).ln()).exp() }
fn poisson(k: f64, m: f64) -> f64 { if m == 0.0 { return (k == 0.0) as u8 as f64; } (k * m.ln() - m - ln_gamma(k + 1.0)).exp() }
fn hyper(k: f64, n: f64, s: f64, t: f64) -> f64 { if k < (n + s - t).max(0.0) || k > n.min(s) { 0.0 } else { (ln_combin(s, k) + ln_combin(t - s, n - k) - ln_combin(t, n)).exp() } }
fn upto(k: f64, g: impl Fn(f64) -> f64) -> f64 { (0..=k as u64).map(|i| g(i as f64)).sum::<f64>().min(1.0) }

fn nums<const N: usize>(a: &[Value]) -> Res<[f64; N]> { let mut o = [0.0; N]; for (i, x) in o.iter_mut().enumerate() { *x = a.get(i).map_or(Ok(0.0), Value::to_num)?; } Ok(o) }
fn need(ok: bool) -> Res<()> { if ok { Ok(()) } else { Err(E::Num) } }
fn prob(p: f64) -> Res<()> { need(p > 0.0 && p < 1.0) }

fn norm_dist(a: &[Value]) -> Res<Value> { let [x, m, s, k] = nums(a)?; need(s > 0.0)?; let z = (x - m) / s; Ok(num(if k != 0.0 { phi(z) } else { pdf(z) / s })) }
fn norm_inverse(a: &[Value]) -> Res<Value> { let [p, m, s] = nums(a)?; need(s > 0.0)?; Ok(num(m + s * norm_inv(p)?)) }
fn chi_tail(a: &[Value]) -> Res<Value> { let [x, n] = nums(a)?; need(x >= 0.0 && n >= 1.0)?; Ok(num(gamma_pq(n.trunc() / 2.0, x / 2.0).1)) }
fn chi_inv_tail(a: &[Value]) -> Res<Value> { let [p, n] = nums(a)?; need(p > 0.0 && p <= 1.0 && n >= 1.0)?; Ok(num(invert(|x| 1.0 - gamma_pq(n.trunc() / 2.0, x / 2.0).1, 1.0 - p, 0.0, f64::INFINITY))) }
fn f_right(a: &[Value]) -> Res<Value> { let [x, m, n] = nums(a)?; need(x >= 0.0 && m >= 1.0 && n >= 1.0)?; Ok(num(f_tail(x, m.trunc(), n.trunc()))) }
fn f_inv_right(a: &[Value]) -> Res<Value> { let [p, m, n] = nums(a)?; need(p > 0.0 && p <= 1.0 && m >= 1.0 && n >= 1.0)?; Ok(num(invert(|x| 1.0 - f_tail(x, m.trunc(), n.trunc()), 1.0 - p, 0.0, f64::INFINITY))) }
fn gamma_dist(a: &[Value]) -> Res<Value> { let [x, k, b, c] = nums(a)?; need(x >= 0.0 && k > 0.0 && b > 0.0)?; Ok(num(if c != 0.0 { gamma_pq(k, x / b).0 } else { ((k - 1.0) * x.ln() - x / b - k * b.ln() - ln_gamma(k)).exp() })) }
fn gamma_inv(a: &[Value]) -> Res<Value> { let [p, k, b] = nums(a)?; need((0.0..1.0).contains(&p) && k > 0.0 && b > 0.0)?; Ok(num(if p == 0.0 { 0.0 } else { b * invert(|x| gamma_pq(k, x).0, p, 0.0, f64::INFINITY) })) }
fn binom_dist(a: &[Value]) -> Res<Value> { let [k, n, p, c] = nums(a)?; let (k, n) = (k.trunc(), n.trunc()); need(k >= 0.0 && k <= n && (0.0..=1.0).contains(&p))?; Ok(num(if c != 0.0 { upto(k, |i| binom(i, n, p)) } else { binom(k, n, p) })) }
fn binom_inv(a: &[Value]) -> Res<Value> { let [n, p, q] = nums(a)?; let n = n.trunc(); need(n >= 0.0 && (0.0..=1.0).contains(&p) && q > 0.0 && q < 1.0)?; let (mut s, mut k) = (0.0, 0.0); while k < n { s += binom(k, n, p); if s >= q - 1e-15 { break; } k += 1.0; } Ok(num(k)) }
fn poisson_dist(a: &[Value]) -> Res<Value> { let [k, m, c] = nums(a)?; let k = k.trunc(); need(k >= 0.0 && m >= 0.0)?; Ok(num(if c != 0.0 { gamma_pq(k + 1.0, m).1 } else { poisson(k, m) })) }
fn expon(a: &[Value]) -> Res<Value> { let [x, l, c] = nums(a)?; need(x >= 0.0 && l > 0.0)?; Ok(num(if c != 0.0 { -(-l * x).exp_m1() } else { l * (-l * x).exp() })) }
fn weibull(a: &[Value]) -> Res<Value> { let [x, k, b, c] = nums(a)?; need(x >= 0.0 && k > 0.0 && b > 0.0)?; let e = (-(x / b).powf(k)).exp(); Ok(num(if c != 0.0 { 1.0 - e } else { k / b * (x / b).powf(k - 1.0) * e })) }
fn beta_dist(a: &[Value]) -> Res<Value> { let [x, p, q, c] = nums(a)?; let (lo, hi) = (opt_num(a, 4, 0.0)?, opt_num(a, 5, 1.0)?); need(p > 0.0 && q > 0.0 && x >= lo && x <= hi && lo < hi)?; let z = (x - lo) / (hi - lo); Ok(num(if c != 0.0 { beta_i(z, p, q) } else { (ln_gamma(p + q) - ln_gamma(p) - ln_gamma(q) + (p - 1.0) * z.ln() + (q - 1.0) * (1.0 - z).ln()).exp() / (hi - lo) })) }
fn beta_inv(a: &[Value]) -> Res<Value> { let [p, m, n] = nums(a)?; let (lo, hi) = (opt_num(a, 3, 0.0)?, opt_num(a, 4, 1.0)?); prob(p)?; need(m > 0.0 && n > 0.0)?; Ok(num(lo + (hi - lo) * invert(|x| beta_i(x, m, n), p, 0.0, 1.0))) }
fn conf(a: &[Value]) -> Res<Value> { let [p, s, n] = nums(a)?; prob(p)?; need(s > 0.0 && n >= 1.0)?; Ok(num(-norm_inv(p / 2.0)? * s / n.trunc().sqrt())) }
fn sample(c: &Ctx, a: &[V], ddof: f64, all: bool) -> Res<f64> { var(&if all { c.nums_a(a)? } else { c.nums(a)? }, ddof) }
fn corr(c: &Ctx, a: &[V]) -> Res<V> { regress(c, a, |f| f.r()) }
fn forecast(c: &Ctx, a: &[V]) -> Res<V> { let p: Vec<_> = c.pairs(&a[1], &a[2])?.into_iter().map(|(y, x)| (x, y)).collect(); let m = fit(&p)?; let b = m.slope()?; c.map1(a[0].clone(), |x| Ok(num(m.my + b * (x.to_num()? - m.mx)))) }
fn t_test(c: &Ctx, a: &[V]) -> Res<V> {
    let (tails, kind) = (c.num(a, 2, 1.0)?, c.num(a, 3, 1.0)? as i64);
    let (t, df) = if kind == 1 {
        let d: Vec<f64> = c.pairs(&a[0], &a[1])?.iter().map(|(x, y)| x - y).collect();
        let n = d.len() as f64;
        (mean(&d)? / (var(&d, 1.0)? / n).sqrt(), n - 1.0)
    } else {
        let (x, y) = (c.nums(&a[..1])?, c.nums(&a[1..2])?);
        let (n, m, vx, vy) = (x.len() as f64, y.len() as f64, var(&x, 1.0)?, var(&y, 1.0)?);
        let d = mean(&x)? - mean(&y)?;
        if kind == 2 { let s = ((n - 1.0) * vx + (m - 1.0) * vy) / (n + m - 2.0); (d / (s * (1.0 / n + 1.0 / m)).sqrt(), n + m - 2.0) } else { let (p, q) = (vx / n, vy / m); (d / (p + q).sqrt(), (p + q).powi(2) / (p * p / (n - 1.0) + q * q / (m - 1.0))) }
    };
    Ok((t_tail(t, df) * tails / 2.0).into())
}
fn frequency(c: &Ctx, a: &[V]) -> Res<V> {
    let (v, bins) = (c.nums(&a[..1])?, c.nums(&a[1..2])?);
    let order = ordered(bins.clone());
    let mut n = vec![0.0; bins.len() + 1];
    for x in v { match order.iter().find(|b| x <= **b) { Some(b) => n[bins.iter().position(|q| q == b).unwrap()] += 1.0, None => n[bins.len()] += 1.0 } }
    Ok(Array::column(n.into_iter().map(num).collect()).into())
}

macro_rules! st { ($n:literal, $g:expr) => { f($n, 1, 255, All(|c, a| { let g: fn(Vec<f64>) -> Res<f64> = $g; Ok(g(c.nums(a)?)?.into()) })) } }
macro_rules! sd { ($n:literal, $d:expr, $all:expr, $root:expr) => { f($n, 1, 255, All(|c, a| { let v = sample(c, a, $d, $all)?; Ok(if $root { v.sqrt() } else { v }.into()) })) } }

pub static LIST: &[Func] = &[
    st!("AVERAGE", |v| mean(&v)), st!("MAX", |v| Ok(v.into_iter().reduce(f64::max).unwrap_or(0.0))), st!("MIN", |v| Ok(v.into_iter().reduce(f64::min).unwrap_or(0.0))),
    f("COUNT", 1, 255, All(|c, a| { let mut n = 0.0; c.each(a, |v, d| { if matches!(v, Value::Num(_)) || (d && v.to_num().is_ok() && !v.is_empty()) { n += 1.0; } Ok(()) })?; Ok(f64::into(n)) })),
    f("COUNTA", 1, 255, All(|c, a| { let mut n = 0.0; c.each(a, |v, d| { if d || !v.is_empty() { n += 1.0; } Ok(()) })?; Ok(f64::into(n)) })),
    f("COUNTBLANK", 1, 1, All(|c, a| { let total = match &a[0] { V::R(r) => r.rows() * r.cols(), v => c.array(v)?.data.len() } as f64; let mut n = 0.0; c.each(a, |v, _| { if !(v.is_empty() || matches!(v, Value::Str(s) if s.is_empty())) { n += 1.0; } Ok(()) })?; Ok((total - n).into()) })),
    f("AVERAGEA", 1, 255, All(|c, a| Ok(mean(&c.nums_a(a)?)?.into()))), f("MAXA", 1, 255, All(|c, a| Ok(c.nums_a(a)?.into_iter().reduce(f64::max).unwrap_or(0.0).into()))), f("MINA", 1, 255, All(|c, a| Ok(c.nums_a(a)?.into_iter().reduce(f64::min).unwrap_or(0.0).into()))),
    st!("MEDIAN", median), st!("MODE", |v| modes(v).map(|m| m[0])), st!("MODE.SNGL", |v| modes(v).map(|m| m[0])), f("MODE.MULT", 1, 255, All(|c, a| Ok(Array::column(modes(c.nums(a)?)?.into_iter().map(num).collect()).into()))),
    sd!("STDEV", 1.0, false, true), sd!("STDEV.S", 1.0, false, true), sd!("STDEVP", 0.0, false, true), sd!("STDEV.P", 0.0, false, true), sd!("STDEVA", 1.0, true, true), sd!("STDEVPA", 0.0, true, true),
    sd!("VAR", 1.0, false, false), sd!("VAR.S", 1.0, false, false), sd!("VARP", 0.0, false, false), sd!("VAR.P", 0.0, false, false), sd!("VARA", 1.0, true, false), sd!("VARPA", 0.0, true, false),
    st!("DEVSQ", |v| dev2(&v)), st!("AVEDEV", |v| { let m = mean(&v)?; Ok(v.iter().map(|x| (x - m).abs()).sum::<f64>() / v.len() as f64) }),
    st!("GEOMEAN", |v| if v.is_empty() || v.iter().any(|x| *x <= 0.0) { Err(E::Num) } else { Ok((v.iter().map(|x| x.ln()).sum::<f64>() / v.len() as f64).exp()) }), st!("HARMEAN", |v| if v.is_empty() || v.iter().any(|x| *x <= 0.0) { Err(E::Num) } else { Ok(v.len() as f64 / v.iter().map(|x| 1.0 / x).sum::<f64>()) }),
    st!("SKEW", |v| skew(&v, false)), st!("SKEW.P", |v| skew(&v, true)),
    st!("KURT", |v| { let n = v.len() as f64; if n < 4.0 { return Err(E::Div0); } let (m, s) = (mean(&v)?, var(&v, 1.0)?.sqrt()); if s == 0.0 { return Err(E::Div0); } let t: f64 = v.iter().map(|x| ((x - m) / s).powi(4)).sum(); Ok(n * (n + 1.0) / ((n - 1.0) * (n - 2.0) * (n - 3.0)) * t - 3.0 * (n - 1.0) * (n - 1.0) / ((n - 2.0) * (n - 3.0))) }),
    f("TRIMMEAN", 2, 2, All(|c, a| { let (v, p) = (ordered(c.nums(&a[..1])?), c.num(a, 1, 0.0)?); if !(0.0..1.0).contains(&p) { return Err(E::Num); } let k = (v.len() as f64 * p / 2.0 + 1e-9).floor() as usize; Ok(mean(&v[k..v.len() - k])?.into()) })),
    f("LARGE", 2, 2, All(|c, a| nth(c, a, true))), f("SMALL", 2, 2, All(|c, a| nth(c, a, false))),
    f("PERCENTILE", 2, 2, All(|c, a| quantile(c, a, false, false))), f("PERCENTILE.INC", 2, 2, All(|c, a| quantile(c, a, false, false))), f("PERCENTILE.EXC", 2, 2, All(|c, a| quantile(c, a, true, false))),
    f("QUARTILE", 2, 2, All(|c, a| quantile(c, a, false, true))), f("QUARTILE.INC", 2, 2, All(|c, a| quantile(c, a, false, true))), f("QUARTILE.EXC", 2, 2, All(|c, a| quantile(c, a, true, true))),
    f("RANK", 2, 3, All(|c, a| rank(c, a, false))), f("RANK.EQ", 2, 3, All(|c, a| rank(c, a, false))), f("RANK.AVG", 2, 3, All(|c, a| rank(c, a, true))),
    f("PERCENTRANK", 2, 3, All(|c, a| percent_rank(c, a, false))), f("PERCENTRANK.INC", 2, 3, All(|c, a| percent_rank(c, a, false))), f("PERCENTRANK.EXC", 2, 3, All(|c, a| percent_rank(c, a, true))),
    f("CORREL", 2, 2, All(corr)), f("PEARSON", 2, 2, All(corr)), f("RSQ", 2, 2, All(|c, a| regress(c, a, |f| f.r().map(|r| r * r)))),
    f("SLOPE", 2, 2, All(|c, a| regress(c, a, |f| f.slope()))), f("INTERCEPT", 2, 2, All(|c, a| regress(c, a, |f| Ok(f.my - f.slope()? * f.mx)))),
    f("STEYX", 2, 2, All(|c, a| regress(c, a, |f| if f.n < 3.0 { Err(E::Div0) } else { Ok(((f.syy - f.sxy * f.slope()?) / (f.n - 2.0)).sqrt()) }))),
    f("COVAR", 2, 2, All(|c, a| regress(c, a, |f| Ok(f.sxy / f.n)))), f("COVARIANCE.P", 2, 2, All(|c, a| regress(c, a, |f| Ok(f.sxy / f.n)))), f("COVARIANCE.S", 2, 2, All(|c, a| regress(c, a, |f| if f.n < 2.0 { Err(E::Div0) } else { Ok(f.sxy / (f.n - 1.0)) }))),
    f("FORECAST", 3, 3, All(forecast)), f("FORECAST.LINEAR", 3, 3, All(forecast)),
    f("TREND", 1, 4, All(|c, a| trend(c, a, false))), f("GROWTH", 1, 4, All(|c, a| trend(c, a, true))), f("LINEST", 1, 4, All(|c, a| linest(c, a, false))), f("LOGEST", 1, 4, All(|c, a| linest(c, a, true))),
    f("FREQUENCY", 2, 2, All(frequency)),
    f("STANDARDIZE", 3, 3, Each(|a| { let [x, m, s] = nums(a)?; need(s > 0.0)?; Ok(num((x - m) / s)) })),
    f("FISHER", 1, 1, Each(|a| Ok(num(a[0].to_num()?.atanh())))), f("FISHERINV", 1, 1, Each(|a| Ok(num(a[0].to_num()?.tanh())))),
    f("ERF", 1, 2, Each(|a| { let x = a[0].to_num()?; Ok(num(match a.get(1) { Some(y) => erf(y.to_num()?) - erf(x), None => erf(x) })) })), f("ERF.PRECISE", 1, 1, Each(|a| Ok(num(erf(a[0].to_num()?))))),
    f("ERFC", 1, 1, Each(|a| Ok(num(erfc(a[0].to_num()?))))), f("ERFC.PRECISE", 1, 1, Each(|a| Ok(num(erfc(a[0].to_num()?))))),
    f("GAMMALN", 1, 1, Each(|a| { let x = a[0].to_num()?; need(x > 0.0)?; Ok(num(ln_gamma(x))) })), f("GAMMALN.PRECISE", 1, 1, Each(|a| { let x = a[0].to_num()?; need(x > 0.0)?; Ok(num(ln_gamma(x))) })),
    f("GAMMA", 1, 1, Each(|a| { let x = a[0].to_num()?; need(x > 0.0 || x.fract() != 0.0)?; let g = ln_gamma(x).exp(); let g = if x.fract() == 0.0 { g.round() } else { g }; Ok(num(if x < 0.0 && x.floor() % 2.0 != 0.0 { -g } else { g })) })),
    f("PHI", 1, 1, Each(|a| Ok(num(pdf(a[0].to_num()?))))), f("GAUSS", 1, 1, Each(|a| Ok(num(phi(a[0].to_num()?) - 0.5)))),
    f("NORM.DIST", 4, 4, Each(norm_dist)), f("NORMDIST", 4, 4, Each(norm_dist)), f("NORM.INV", 3, 3, Each(norm_inverse)), f("NORMINV", 3, 3, Each(norm_inverse)),
    f("NORM.S.DIST", 2, 2, Each(|a| { let [z, c] = nums(a)?; Ok(num(if c != 0.0 { phi(z) } else { pdf(z) })) })), f("NORMSDIST", 1, 1, Each(|a| Ok(num(phi(a[0].to_num()?))))), f("NORM.S.INV", 1, 1, Each(|a| norm_inv(a[0].to_num()?).map(num))), f("NORMSINV", 1, 1, Each(|a| norm_inv(a[0].to_num()?).map(num))),
    f("LOGNORM.DIST", 4, 4, Each(|a| { let [x, m, s, c] = nums(a)?; need(x > 0.0 && s > 0.0)?; let z = (x.ln() - m) / s; Ok(num(if c != 0.0 { phi(z) } else { pdf(z) / (s * x) })) })), f("LOGNORM.INV", 3, 3, Each(|a| { let [p, m, s] = nums(a)?; need(s > 0.0)?; Ok(num((m + s * norm_inv(p)?).exp())) })),
    f("T.DIST", 3, 3, Each(|a| { let [x, n, c] = nums(a)?; need(n >= 1.0)?; let n = n.trunc(); Ok(num(if c != 0.0 { t_cdf(x, n) } else { (ln_gamma((n + 1.0) / 2.0) - ln_gamma(n / 2.0)).exp() / (n * PI).sqrt() * (1.0 + x * x / n).powf(-(n + 1.0) / 2.0) })) })),
    f("T.DIST.2T", 2, 2, Each(|a| { let [x, n] = nums(a)?; need(x >= 0.0 && n >= 1.0)?; Ok(num(t_tail(x, n.trunc()))) })), f("T.DIST.RT", 2, 2, Each(|a| { let [x, n] = nums(a)?; need(n >= 1.0)?; Ok(num(t_cdf(-x, n.trunc()))) })), f("TDIST", 3, 3, Each(|a| { let [x, n, t] = nums(a)?; need(x >= 0.0 && n >= 1.0 && (t == 1.0 || t == 2.0))?; Ok(num(t_tail(x, n.trunc()) * t / 2.0)) })),
    f("T.INV", 2, 2, Each(|a| { let [p, n] = nums(a)?; prob(p)?; need(n >= 1.0)?; let n = n.trunc(); Ok(num(if p < 0.5 { -t_inv2(2.0 * p, n) } else { t_inv2(2.0 * (1.0 - p), n) })) })), f("T.INV.2T", 2, 2, Each(|a| { let [p, n] = nums(a)?; need(p > 0.0 && p <= 1.0 && n >= 1.0)?; Ok(num(t_inv2(p, n.trunc()))) })), f("TINV", 2, 2, Each(|a| { let [p, n] = nums(a)?; need(p > 0.0 && p <= 1.0 && n >= 1.0)?; Ok(num(t_inv2(p, n.trunc()))) })),
    f("T.TEST", 4, 4, All(t_test)), f("TTEST", 4, 4, All(t_test)),
    f("CHISQ.DIST", 3, 3, Each(|a| { let [x, n, c] = nums(a)?; need(x >= 0.0 && n >= 1.0)?; let k = n.trunc() / 2.0; Ok(num(if c != 0.0 { gamma_pq(k, x / 2.0).0 } else { ((k - 1.0) * x.ln() - x / 2.0 - k * 2f64.ln() - ln_gamma(k)).exp() })) })),
    f("CHISQ.DIST.RT", 2, 2, Each(chi_tail)), f("CHIDIST", 2, 2, Each(chi_tail)), f("CHISQ.INV.RT", 2, 2, Each(chi_inv_tail)), f("CHIINV", 2, 2, Each(chi_inv_tail)), f("CHISQ.INV", 2, 2, Each(|a| { let [p, n] = nums(a)?; need((0.0..1.0).contains(&p) && n >= 1.0)?; Ok(num(if p == 0.0 { 0.0 } else { invert(|x| gamma_pq(n.trunc() / 2.0, x / 2.0).0, p, 0.0, f64::INFINITY) })) })),
    f("CHISQ.TEST", 2, 2, All(|c, a| { let (r, k, x) = matrix(c, &a[0])?; let (r2, k2, y) = matrix(c, &a[1])?; if (r, k) != (r2, k2) { return Err(E::Na); } let s: f64 = x.iter().zip(&y).map(|(o, e)| (o - e) * (o - e) / e).sum(); let df = if r == 1 || k == 1 { r * k - 1 } else { (r - 1) * (k - 1) }; Ok(gamma_pq(df as f64 / 2.0, s / 2.0).1.into()) })),
    f("F.DIST", 4, 4, Each(|a| { let [x, m, n, c] = nums(a)?; need(x >= 0.0 && m >= 1.0 && n >= 1.0)?; let (m, n) = (m.trunc(), n.trunc()); Ok(num(if c != 0.0 { f_cdf(x, m, n) } else { (ln_gamma((m + n) / 2.0) - ln_gamma(m / 2.0) - ln_gamma(n / 2.0) + m / 2.0 * (m / n).ln() + (m / 2.0 - 1.0) * x.ln() - (m + n) / 2.0 * (1.0 + m * x / n).ln()).exp() })) })),
    f("F.DIST.RT", 3, 3, Each(f_right)), f("FDIST", 3, 3, Each(f_right)), f("F.INV.RT", 3, 3, Each(f_inv_right)), f("FINV", 3, 3, Each(f_inv_right)), f("F.INV", 3, 3, Each(|a| { let [p, m, n] = nums(a)?; need((0.0..1.0).contains(&p) && m >= 1.0 && n >= 1.0)?; Ok(num(if p == 0.0 { 0.0 } else { invert(|x| f_cdf(x, m.trunc(), n.trunc()), p, 0.0, f64::INFINITY) })) })),
    f("F.TEST", 2, 2, All(|c, a| { let (x, y) = (c.nums(&a[..1])?, c.nums(&a[1..2])?); let (p, q) = (var(&x, 1.0)?, var(&y, 1.0)?); if p == 0.0 || q == 0.0 { return Err(E::Div0); } let t = f_tail(p / q, x.len() as f64 - 1.0, y.len() as f64 - 1.0); Ok((2.0 * t.min(1.0 - t)).into()) })),
    f("GAMMA.DIST", 4, 4, Each(gamma_dist)), f("GAMMADIST", 4, 4, Each(gamma_dist)), f("GAMMA.INV", 3, 3, Each(gamma_inv)), f("GAMMAINV", 3, 3, Each(gamma_inv)),
    f("BETA.DIST", 4, 6, Each(beta_dist)), f("BETA.INV", 3, 5, Each(beta_inv)),
    f("BINOM.DIST", 4, 4, Each(binom_dist)), f("BINOMDIST", 4, 4, Each(binom_dist)), f("BINOM.INV", 3, 3, Each(binom_inv)), f("CRITBINOM", 3, 3, Each(binom_inv)),
    f("POISSON.DIST", 3, 3, Each(poisson_dist)), f("POISSON", 3, 3, Each(poisson_dist)), f("EXPON.DIST", 3, 3, Each(expon)), f("EXPONDIST", 3, 3, Each(expon)), f("WEIBULL.DIST", 4, 4, Each(weibull)), f("WEIBULL", 4, 4, Each(weibull)),
    f("HYPGEOM.DIST", 5, 5, Each(|a| { let [k, n, s, t, c] = nums(a)?; let [k, n, s, t] = [k, n, s, t].map(f64::trunc); need(k >= 0.0 && k <= n && n <= t && s <= t && s >= 0.0)?; Ok(num(if c != 0.0 { upto(k, |i| hyper(i, n, s, t)) } else { hyper(k, n, s, t) })) })),
    f("NEGBINOM.DIST", 4, 4, Each(|a| { let [x, r, p, c] = nums(a)?; let (x, r) = (x.trunc(), r.trunc()); need(x >= 0.0 && r >= 1.0 && (0.0..=1.0).contains(&p))?; let g = |k: f64| combin(k + r - 1.0, r - 1.0).unwrap_or(0.0) * p.powf(r) * (1.0 - p).powf(k); Ok(num(if c != 0.0 { upto(x, g) } else { g(x) })) })),
    f("CONFIDENCE", 3, 3, Each(conf)), f("CONFIDENCE.NORM", 3, 3, Each(conf)), f("CONFIDENCE.T", 3, 3, Each(|a| { let [p, s, n] = nums(a)?; prob(p)?; need(s > 0.0)?; let n = n.trunc(); if n < 2.0 { return Err(E::Div0); } Ok(num(t_inv2(p, n - 1.0) * s / n.sqrt())) })),
    f("Z.TEST", 2, 3, All(|c, a| { let v = c.nums(&a[..1])?; let m = c.num(a, 1, 0.0)?; let s = match given(a, 2) { Some(x) => c.scalar(x).to_num()?, None => var(&v, 1.0)?.sqrt() }; if s == 0.0 { return Err(E::Div0); } Ok(phi(-(mean(&v)? - m) / (s / (v.len() as f64).sqrt())).into()) })),
];
