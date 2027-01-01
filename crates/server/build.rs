// Pone el logo y los datos del programa en el .exe de Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../desktop/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("../../desktop/icons/icon.ico");
        res.set("ProductName", "Nebula Office Spreadsheet");
        res.set("FileDescription", "Nebula Office Spreadsheet Web");
        res.set("CompanyName", "Nebula Systems");
        res.compile().expect("no se pudo añadir el icono");
    }
}
