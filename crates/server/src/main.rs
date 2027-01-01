//! Sirve la versión web de Nebula Office Spreadsheet. La interfaz va incrustada en el ejecutable.
//!
//! Uso: `nebula-spreadsheet-web [puerto] [--lan]`

use rust_embed::RustEmbed;
use std::{net::Ipv4Addr, sync::Arc, thread};
use tiny_http::{Header, Method, Request, Response, Server};

#[derive(RustEmbed)]
#[folder = "../../dist"]
struct Ui;

const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' https: http: data: blob:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port: u16 = args.iter().find_map(|a| a.parse().ok()).unwrap_or(4323);
    let lan = args.iter().any(|a| a == "--lan");
    let ip = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };

    let server = match Server::http((ip, port)) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("No se pudo usar el puerto {port}: {e}\nPrueba con otro: nebula-spreadsheet-web 5000");
            std::process::exit(1);
        }
    };
    println!("Spreadsheet está en http://localhost:{port}  (Ctrl+C para salir)");

    let workers: Vec<_> = (0..4)
        .map(|_| {
            let server = server.clone();
            thread::spawn(move || {
                while let Ok(request) = server.recv() {
                    serve(request);
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
}

fn serve(request: Request) {
    let path = request.url().split('?').next().unwrap_or("/").trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let file = matches!(request.method(), Method::Get | Method::Head).then(|| Ui::get(path)).flatten();
    let _ = match file {
        Some(file) => {
            let cache = if path.starts_with("chunks/") || path.starts_with("fonts/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let mut response = Response::from_data(file.data.into_owned());
            for (name, value) in [
                ("Content-Type", mime(path)),
                ("Cache-Control", cache),
                ("Content-Security-Policy", CSP),
                ("X-Content-Type-Options", "nosniff"),
            ] {
                response.add_header(Header::from_bytes(name, value).unwrap());
            }
            request.respond(response)
        }
        None => request.respond(Response::from_string("No encontrado").with_status_code(404)),
    };
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "woff2" => "font/woff2",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}
