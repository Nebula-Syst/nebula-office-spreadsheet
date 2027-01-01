//! Fechas como días desde el 30 de diciembre de 1899.

pub fn from_ymd(y: i64, m: i64, d: i64) -> f64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468 + 25569) as f64
}
pub fn to_ymd(serial: f64) -> (i64, i64, i64) {
    let z = serial.floor() as i64 - 25569 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
pub fn is_leap(y: i64) -> bool { y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) }
pub fn month_days(y: i64, m: i64) -> i64 {
    match m { 2 => 28 + is_leap(y) as i64, 4 | 6 | 9 | 11 => 30, _ => 31 }
}
/// Domingo = 0.
pub fn weekday(serial: f64) -> i64 { (serial.floor() as i64 + 6).rem_euclid(7) }
pub fn add_months(serial: f64, months: i64) -> f64 {
    let (y, m, d) = to_ymd(serial);
    let t = y * 12 + m - 1 + months;
    let (y, m) = (t.div_euclid(12), t.rem_euclid(12) + 1);
    from_ymd(y, m, d.min(month_days(y, m)))
}
/// Hora, minuto y segundo, redondeados al segundo más cercano.
pub fn hms(serial: f64) -> (i64, i64, i64) {
    let s = ((serial - serial.floor()) * 86400.0 + 1e-6).round() as i64 % 86400;
    (s / 3600, s / 60 % 60, s % 60)
}
pub fn valid(y: i64, m: i64, d: i64) -> Option<f64> {
    ((1900..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= month_days(y, m)).then(|| from_ymd(y, m, d))
}
/// Años entre dos fechas según la base de cálculo financiera.
pub fn year_frac(a: f64, b: f64, basis: i64) -> f64 {
    let (a, b) = if a <= b { (a.floor(), b.floor()) } else { (b.floor(), a.floor()) };
    match basis {
        1 => {
            let ((y1, m1, d1), (y2, m2, d2)) = (to_ymd(a), to_ymd(b));
            if a == b { return 0.0; }
            let within = y1 == y2 || (y2 == y1 + 1 && (m1 > m2 || (m1 == m2 && d1 >= d2)));
            let days = if within {
                let feb = |y| is_leap(y) && { let f = from_ymd(y, 2, 29); f >= a && f <= b };
                if (y1 == y2 && is_leap(y1)) || feb(y1) || feb(y2) { 366.0 } else { 365.0 }
            } else {
                (from_ymd(y2 + 1, 1, 1) - from_ymd(y1, 1, 1)) / (y2 - y1 + 1) as f64
            };
            (b - a) / days
        }
        2 => (b - a) / 360.0,
        3 => (b - a) / 365.0,
        4 => days360(a, b, true) / 360.0,
        _ => days360(a, b, false) / 360.0,
    }
}
pub fn days360(a: f64, b: f64, european: bool) -> f64 {
    let ((y1, m1, mut d1), (y2, m2, mut d2)) = (to_ymd(a), to_ymd(b));
    if european {
        d1 = d1.min(30);
        d2 = d2.min(30);
    } else {
        let last = |y, m, d| m == 2 && d == month_days(y, m);
        if last(y1, m1, d1) { if last(y2, m2, d2) { d2 = 30; } d1 = 30; }
        if d2 == 31 && d1 >= 30 { d2 = 30; }
        if d1 == 31 { d1 = 30; }
    }
    ((y2 - y1) * 360 + (m2 - m1) * 30 + d2 - d1) as f64
}
