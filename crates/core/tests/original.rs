//! Las mismas fórmulas en el programa original y aquí. `original.json` sale de sus propios tests, pasados por su motor.
//! Las diferencias que quedan son funciones que no se han traído y rarezas de Excel; `cargo test --test original -- --nocapture` las enseña.
use serde_json::Value as J;
use sheet_core::{book::Book, functions, locale, numfmt, value::{num, Value, E}};

#[test]
fn como_el_original() {
    // Pila amplia, como la del WebAssembly.
    std::thread::Builder::new().stack_size(64 << 20).spawn(run).unwrap().join().unwrap();
}
fn run() {
    locale::set_es(false);
    let data: J = serde_json::from_slice(include_bytes!("original.json")).unwrap();
    let cells = [["Fruit", "Qty", "Price"], ["Apple", "10", "1.5"], ["Banana", "5", "0.25"], ["Cherry", "20", "4"], ["apple", "3", "1.5"], ["", "n/a", "TRUE"]];
    let (mut ok, mut bad, mut skip) = (0, 0, 0);
    for case in data["formulas"].as_array().unwrap() {
        let f = case["f"].as_str().unwrap();
        let mut b = Book::new();
        for (r, row) in cells.iter().enumerate() { for (c, t) in row.iter().enumerate() { b.enter(0, (r as u32, c as u32), t).unwrap(); } }
        if b.enter(0, (99, 25), &format!("={f}")).is_err() { skip += 1; continue; }
        b.commit();
        let got = [b.sheets[0].value(99, 25), b.sheets[0].value(99, 26), b.sheets[0].value(100, 25)];
        let want: Vec<&J> = case["v"].as_array().unwrap().iter().collect();
        if b.sheets[0].cells[&(99, 25)].formula.as_ref().unwrap().deps.unknown && got[0] == Value::Err(E::Name) && !same(&got[0], want[0]) { skip += 1; continue; }
        if got.iter().zip(&want).all(|(g, w)| same(g, w)) { ok += 1; } else { bad += 1; println!("{f}\n    aquí {got:?}\n    allí {}", case["v"]); }
    }
    println!("fórmulas: {ok} iguales, {bad} distintas, {skip} sin implementar");
    // En macOS sale una menos: su seno y coseno cambian el último decimal de IMCOT("4+3i").
    let expected = if cfg!(target_os = "macos") { 1159 } else { 1160 };
    assert!(ok >= expected, "solo coinciden {ok} fórmulas");
    let (mut ok, mut bad) = (0, 0);
    for c in data["formats"].as_array().unwrap() {
        let (code, n, want) = (c[0].as_str().unwrap(), c[1].as_f64().unwrap(), c[2].as_str().unwrap_or(""));
        let got = numfmt::format(&num(n), code).text;
        if got.trim() == want.trim() { ok += 1; } else { bad += 1; println!("{code} {n}: aquí «{got}» allí «{want}»"); }
    }
    let formats = ok;
    println!("formatos: {ok} iguales, {bad} distintos");
    let missing: Vec<&str> = data["names"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).filter(|n| functions::find(n).is_none()).collect();
    println!("funciones: {} aquí; faltan {}: {}", functions::all().count(), missing.len(), missing.join(" "));
    assert!(formats >= 392, "solo coinciden {formats} formatos");
}
fn same(g: &Value, w: &J) -> bool {
    match (g, w) {
        (Value::Num(a), J::Number(b)) => { let b = b.as_f64().unwrap(); a == &b || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-6) }
        (Value::Str(a), J::String(b)) => **a == *b.as_str(),
        (Value::Bool(a), J::Bool(b)) => a == b,
        (Value::Empty, J::Null) => true, (Value::Empty, J::String(s)) => s.is_empty(), (Value::Str(s), J::Null) => s.is_empty(),
        (Value::Err(a), J::Object(o)) => o.get("e").and_then(J::as_str) == Some(a.text()),
        _ => false,
    }
}
