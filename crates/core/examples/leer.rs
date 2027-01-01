//! Abre un libro y enseña lo que contiene: `cargo run --example leer -- libro.xlsx [salida.xlsx]`.
use serde_json::{json, Value as J};
use sheet_core::api;
fn main() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let call = |v: J| -> J { serde_json::from_str(&api::call(&v.to_string())).unwrap() };
        let t = std::time::Instant::now();
        println!("{}", api::open(1, &std::fs::read(&a[0]).unwrap(), "xlsx", ""));
        let read = t.elapsed();
        let i = call(json!({"doc":1,"q":"info"}));
        for (n, s) in i["sheets"].as_array().unwrap_or(&vec![]).iter().enumerate() {
            println!("── {} {}", s["name"], s["extent"]);
            for k in ["cols", "rows", "merges", "freeze", "filter", "rules", "valid", "charts"] { let t = s[k].to_string(); if t.len() > 4 { println!("{k}: {}", t.chars().take(900).collect::<String>()); } }
            for c in call(json!({"doc":1,"q":"view","s":n,"rects":[[0,0,14,11]]})).as_array().unwrap_or(&vec![]) { println!("{c} {}", call(json!({"doc":1,"q":"cell","s":n,"at":[c[0],c[1]]}))["text"]); }
        }
        println!("nombres: {}", i["names"]);
        let t = std::time::Instant::now();
        let out = api::save(1).unwrap();
        println!("leer {read:?}, escribir {:?}, {} bytes", t.elapsed(), out.len());
        if let Some(p) = a.get(1) { std::fs::write(p, out).unwrap(); }
    }).unwrap().join().unwrap();
}
