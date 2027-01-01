//! Operaciones con archivos, sin depender de Tauri.

use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub type Result<T> = std::result::Result<T, String>;

const MAX_DEPTH: usize = 6;
const MAX_FILES: usize = 3000;

#[derive(Serialize)]
pub struct File {
    pub key: PathBuf,
    pub name: String,
    pub dir: String,
    pub modified: f64,
}

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| list.contains(&e.to_ascii_lowercase().as_str()))
}

/// Libros que se abren y se guardan en su sitio.
pub fn is_book(path: &Path) -> bool {
    has_ext(path, &["xlsx"])
}

/// Lo que se puede abrir: los libros, y las tablas que se convierten en uno.
pub const READABLE: [&str; 5] = ["xlsx", "xlsm", "csv", "tsv", "txt"];
pub fn is_readable(path: &Path) -> bool {
    has_ext(path, &READABLE)
}

pub fn name_of(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn explain(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "el archivo no existe".into(),
        io::ErrorKind::PermissionDenied => "no hay permiso para acceder al archivo".into(),
        _ => e.to_string(),
    }
}

fn date(path: &Path) -> io::Result<f64> {
    let time = fs::metadata(path)?.modified()?;
    Ok(time.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_micros() as f64 / 1000.0))
}

pub fn list(root: &Path) -> Vec<File> {
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<File>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with("~$") || out.len() >= MAX_FILES {
                continue;
            }
            // file_type no sigue enlaces: así no hay ciclos.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < MAX_DEPTH && name != "node_modules" && name != "target" {
                    walk(root, &path, depth + 1, out);
                }
            } else if is_book(&path) {
                let dir = dir.strip_prefix(root).unwrap_or(dir).to_string_lossy().replace('\\', "/");
                out.push(File { name: name_of(&path), dir, modified: date(&path).unwrap_or(0.0), key: path });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out.sort_by(|a, b| b.modified.total_cmp(&a.modified));
    out
}

pub fn modified(path: &Path) -> Result<f64> {
    date(path).map_err(explain)
}

pub fn read(path: &Path) -> Result<(f64, Vec<u8>)> {
    Ok((modified(path)?, fs::read(path).map_err(explain)?))
}

/// Guarda sin dejar nunca el archivo a medias. Devuelve la nueva fecha, o los
/// errores `conflict` y `missing` que la interfaz sabe resolver.
pub fn write(path: &Path, bytes: &[u8], expected: Option<f64>) -> Result<f64> {
    let current = match date(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err("missing".into()),
        Err(e) => return Err(explain(e)),
    };
    if expected.is_some_and(|e| (e - current).abs() > 0.01) {
        return Err("conflict".into());
    }
    let real = fs::canonicalize(path).map_err(explain)?; // respeta los enlaces simbólicos
    let meta = fs::metadata(&real).map_err(explain)?;
    if meta.permissions().readonly() {
        return Err("el archivo es de solo lectura".into());
    }
    let mut tmp = real.clone().into_os_string();
    tmp.push(".spreadsheet-tmp");
    let saved = fs::write(&tmp, bytes)
        .and_then(|_| fs::set_permissions(&tmp, meta.permissions()))
        .and_then(|_| fs::rename(&tmp, &real));
    if let Err(e) = saved {
        let _ = fs::remove_file(&tmp);
        return Err(explain(e));
    }
    date(&real).map_err(explain)
}

/// Quita lo que algún sistema de archivos no admite.
fn safe_name(name: &str) -> Result<String> {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
        .collect();
    let clean: String = clean.trim().trim_matches('.').trim().chars().take(120).collect();
    if clean.is_empty() {
        return Err("el nombre no es válido".into());
    }
    Ok(clean)
}

pub fn create(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    use std::io::Write;
    let name = safe_name(name)?;
    fs::create_dir_all(dir).map_err(explain)?;
    for n in 1.. {
        let file = if n == 1 { format!("{name}.xlsx") } else { format!("{name} {n}.xlsx") };
        let path = dir.join(file);
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(bytes).map_err(explain)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(explain(e)),
        }
    }
    unreachable!()
}

pub fn rename(path: &Path, name: &str) -> Result<PathBuf> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("xlsx");
    let to = path.with_file_name(format!("{}.{ext}", safe_name(name)?));
    // En Windows, cambiar solo mayúsculas apunta al mismo archivo.
    let same = fs::canonicalize(&to).ok().is_some_and(|t| fs::canonicalize(path).ok() == Some(t));
    if to.exists() && !same {
        return Err("ya hay un documento con ese nombre".into());
    }
    fs::rename(path, &to).map_err(explain)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crear_leer_guardar_renombrar() {
        let dir = tempfile::tempdir().unwrap();
        let a = create(dir.path(), "Cuentas: año?", b"uno").unwrap();
        assert_eq!(a.file_name().unwrap(), "Cuentas- año-.xlsx");
        let b = create(dir.path(), "Cuentas: año?", b"dos").unwrap();
        assert_eq!(name_of(&b), "Cuentas- año- 2");

        let (m, bytes) = read(&a).unwrap();
        assert_eq!(bytes, b"uno");
        let m = write(&a, &[0, 255, 1], Some(m)).unwrap();
        assert_eq!(fs::read(&a).unwrap(), [0, 255, 1]);
        assert_eq!(modified(&a).unwrap(), m);
        write(&a, b"otra vez", Some(m)).unwrap();

        assert!(rename(&a, &name_of(&b)).is_err());
        assert_eq!(read(&b).unwrap().1, b"dos");
        let c = rename(&a, "nueva").unwrap();
        assert!(!a.exists() && c.exists());
        let c = rename(&c, "NUEVA").unwrap();
        assert_eq!(name_of(&c), "NUEVA");
        // Un nombre con punto no pierde la extensión.
        let c = rename(&c, "v1.2").unwrap();
        assert_eq!(c.file_name().unwrap(), "v1.2.xlsx");
        assert_eq!(list(dir.path()).len(), 2); // sin temporales olvidados
    }

    #[test]
    fn detecta_cambios_externos_y_borrados() {
        let dir = tempfile::tempdir().unwrap();
        let a = create(dir.path(), "a", b"uno").unwrap();
        let m = modified(&a).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(&a, "externo").unwrap();
        assert_eq!(write(&a, b"mio", Some(m)).unwrap_err(), "conflict");
        assert_eq!(read(&a).unwrap().1, b"externo");
        fs::remove_file(&a).unwrap();
        assert_eq!(write(&a, b"mio", None).unwrap_err(), "missing");
    }

    #[test]
    fn nombres_que_no_salen_de_la_carpeta() {
        let dir = tempfile::tempdir().unwrap();
        let p = create(dir.path(), "../../fuera", b"").unwrap();
        assert_eq!(p.parent().unwrap(), dir.path());
        assert!(create(dir.path(), " .. ", b"").is_err());
    }

    #[test]
    fn lista_solo_libros() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub/.git")).unwrap();
        for f in ["sub/x.XLSX", "sub/.git/y.xlsx", "z.csv", "~$x.xlsx"] {
            fs::write(dir.path().join(f), "").unwrap();
        }
        let files = list(dir.path());
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].name.as_str(), files[0].dir.as_str()), ("x", "sub"));
        assert!(is_readable(Path::new("a/z.CSV")) && !is_readable(Path::new("z.exe")));
    }
}
