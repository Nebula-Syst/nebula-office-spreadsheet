//! Lista las funciones a las que les falta la ayuda en `ayuda.txt`.
fn main() {
    let list = |es: bool| -> Vec<serde_json::Value> { serde_json::from_str(&sheet_core::api::call(&format!(r#"{{"op":"functions","es":{es}}}"#))).unwrap() };
    let missing: Vec<String> = list(true).iter().filter(|f| f[2] == "").map(|f| f[0].as_str().unwrap().to_string()).collect();
    println!("{} sin ayuda: {}", missing.len(), missing.join(" "));
}
