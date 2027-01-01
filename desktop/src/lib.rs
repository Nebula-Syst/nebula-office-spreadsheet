//! App nativa de Nebula Office Spreadsheet (Windows, Linux, macOS, Android e iOS).
//!
//! La interfaz solo puede tocar archivos de la carpeta de documentos o los que
//! la persona haya abierto expresamente; esa comprobación se hace aquí.

mod files;
#[cfg(desktop)]
mod update;

use files::{File, Result};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
#[cfg(desktop)]
use tauri::Emitter;
#[cfg(desktop)]
use tauri_plugin_window_state::StateFlags;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    library: Option<PathBuf>,
    /// Archivos abiertos fuera de la carpeta, los más recientes al final.
    opened: Vec<PathBuf>,
}

struct App {
    config: Mutex<Config>,
    config_path: PathBuf,
    default_library: PathBuf,
    initial: Mutex<Option<PathBuf>>,
    /// La interfaz ya ha preguntado por `initial`: los siguientes le llegan como evento.
    ready: AtomicBool,
}

impl App {
    fn library(&self) -> PathBuf {
        let chosen = self.config.lock().unwrap().library.clone();
        chosen.filter(|p| p.is_dir()).unwrap_or_else(|| self.default_library.clone())
    }

    fn check(&self, path: &Path) -> Result<()> {
        let plain = path.is_absolute() && !path.components().any(|c| c == Component::ParentDir);
        let known = path.starts_with(self.library())
            || self.config.lock().unwrap().opened.iter().any(|p| p == path);
        if plain && known && files::is_readable(path) {
            Ok(())
        } else {
            Err("Spreadsheet no tiene acceso a ese archivo".into())
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&*self.config.lock().unwrap()) {
            if let Some(dir) = self.config_path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(&self.config_path, json);
        }
    }
}

/// Da acceso a un archivo que la persona ha elegido.
fn grant(app: &AppHandle, path: PathBuf) -> PathBuf {
    let state = app.state::<App>();
    {
        let mut config = state.config.lock().unwrap();
        config.opened.retain(|p| *p != path);
        config.opened.push(path.clone());
        let extra = config.opened.len().saturating_sub(30);
        config.opened.drain(..extra);
    }
    state.save();
    path
}

#[derive(Serialize)]
struct Library {
    name: String,
    files: Vec<File>,
}

#[tauri::command(async)]
fn list_docs(app: State<App>) -> Library {
    let root = app.library();
    let name = if cfg!(mobile) { "Documentos".into() } else { root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().into_owned() };
    Library { name, files: files::list(&root) }
}

/// La fecha del archivo en los ocho primeros bytes y, detrás, su contenido.
#[tauri::command(async)]
fn read_doc(app: State<App>, path: PathBuf) -> Result<tauri::ipc::Response> {
    app.check(&path)?;
    let (modified, mut bytes) = files::read(&path)?;
    bytes.splice(0..0, modified.to_le_bytes());
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command(async)]
fn stat_doc(app: State<App>, path: PathBuf) -> Result<f64> {
    app.check(&path)?;
    files::modified(&path)
}

/// Un libro que envía la interfaz: los bytes en el cuerpo y el resto en cabeceras.
struct Sent<'a>(&'a tauri::ipc::Request<'a>);

impl Sent<'_> {
    fn header(&self, key: &str) -> Result<String> {
        let value = self.0.headers().get(key).and_then(|v| v.to_str().ok()).ok_or("faltan datos")?;
        percent_encoding::percent_decode_str(value).decode_utf8().map(|s| s.into_owned()).map_err(|e| e.to_string())
    }

    fn bytes(&self) -> Result<Cow<'_, [u8]>> {
        match self.0.body() {
            tauri::ipc::InvokeBody::Raw(bytes) => Ok(Cow::Borrowed(bytes)),
            // Android no deja enviar binarios: llegan como una lista de números.
            tauri::ipc::InvokeBody::Json(v) => serde_json::from_value(v.clone()).map(Cow::Owned).map_err(|_| "faltan datos".into()),
        }
    }
}

#[tauri::command(async)]
fn write_doc(app: State<App>, request: tauri::ipc::Request) -> Result<f64> {
    let sent = Sent(&request);
    let path = PathBuf::from(sent.header("path")?);
    app.check(&path)?;
    if !files::is_book(&path) {
        return Err("solo se puede guardar en un archivo .xlsx".into());
    }
    let expected = sent.header("expected").ok().map(|v| v.parse().map_err(|_| "faltan datos")).transpose()?;
    files::write(&path, &sent.bytes()?, expected)
}

#[tauri::command(async)]
fn create_doc(app: State<App>, request: tauri::ipc::Request) -> Result<PathBuf> {
    let sent = Sent(&request);
    files::create(&app.library(), &sent.header("name")?, &sent.bytes()?)
}

#[tauri::command(async)]
fn rename_doc(app: AppHandle, state: State<App>, path: PathBuf, name: String) -> Result<PathBuf> {
    state.check(&path)?;
    let to = files::rename(&path, &name)?;
    if !to.starts_with(state.library()) {
        grant(&app, to.clone());
    }
    Ok(to)
}

#[tauri::command(async)]
fn delete_doc(app: State<App>, path: PathBuf) -> Result<()> {
    app.check(&path)?;
    #[cfg(desktop)]
    return trash::delete(&path).map_err(|e| e.to_string());
    #[cfg(mobile)]
    return fs::remove_file(&path).map_err(|e| e.to_string());
}

/// Solo en el escritorio: en el móvil se usa el selector del navegador, porque
/// el archivo pertenece a otra app y hay que importar una copia.
#[tauri::command(async)]
fn open_file(app: AppHandle) -> Vec<PathBuf> {
    #[cfg(desktop)]
    {
        let picked = app.dialog().file().add_filter("Hojas de cálculo", &files::READABLE).blocking_pick_files().unwrap_or_default();
        picked.into_iter().filter_map(|p| p.into_path().ok()).map(|p| grant(&app, p)).collect()
    }
    #[cfg(mobile)]
    {
        let _ = app;
        vec![]
    }
}

#[tauri::command(async)]
fn pick_folder(app: AppHandle) -> Result<bool> {
    #[cfg(desktop)]
    if let Some(picked) = app.dialog().file().blocking_pick_folder() {
        let dir = picked.into_path().map_err(|e| e.to_string())?;
        let state = app.state::<App>();
        state.config.lock().unwrap().library = Some(dir);
        state.save();
        return Ok(true);
    }
    let _ = app;
    Ok(false)
}

#[tauri::command(async)]
fn export_file(app: AppHandle, request: tauri::ipc::Request) -> Result<bool> {
    use std::io::Write;
    use tauri_plugin_fs::{FsExt, OpenOptions};
    let sent = Sent(&request);
    let bytes = sent.bytes()?;
    let Some(target) = app.dialog().file().set_file_name(sent.header("name")?).blocking_save_file() else {
        return Ok(false);
    };
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    let mut file = app.fs().open(target, options).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Guarda el libro en otro sitio y da acceso al archivo nuevo.
#[tauri::command(async)]
fn save_as(app: AppHandle, request: tauri::ipc::Request) -> Result<Option<PathBuf>> {
    #[cfg(desktop)]
    {
        let sent = Sent(&request);
        let bytes = sent.bytes()?;
        let dialog = app.dialog().file().add_filter("Libro de Excel", &["xlsx"]).set_file_name(sent.header("name")?);
        let Some(picked) = dialog.blocking_save_file() else { return Ok(None) };
        let mut path = picked.into_path().map_err(|e| e.to_string())?;
        if !files::is_book(&path) {
            path.as_mut_os_string().push(".xlsx");
            if path.exists() {
                return Err("ya hay un archivo con ese nombre".into());
            }
        }
        fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        Ok(Some(grant(&app, path)))
    }
    #[cfg(mobile)]
    {
        let _ = (app, request);
        Ok(None)
    }
}

#[tauri::command]
fn initial_file(app: State<App>) -> Option<PathBuf> {
    app.ready.store(true, Ordering::SeqCst);
    app.initial.lock().unwrap().take()
}

/// La interfaz ya está dibujada. Hasta entonces la ventana está oculta, porque
/// se vería en blanco. Los colores son `--desk` en tokens.css.
#[cfg(desktop)]
#[tauri::command]
fn show_window(window: tauri::WebviewWindow, dark: bool) -> Result<()> {
    use tauri::window::Color;
    let desk = if dark { Color(0x08, 0x0b, 0x0d, 0xff) } else { Color(0xdb, 0xe6, 0xea, 0xff) };
    window.set_background_color(Some(desk)).map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

/// Archivo indicado al abrir la app («Abrir con…»).
#[cfg(desktop)]
fn file_in_args(args: &[String], cwd: &Path) -> Option<PathBuf> {
    args.iter()
        .skip(1)
        .map(|a| cwd.join(a))
        .find(|p| files::is_readable(p) && p.is_file())
        .and_then(|p| std::path::absolute(p).ok())
}

#[cfg(target_os = "macos")]
fn open_urls(app: &AppHandle, urls: Vec<tauri::Url>) {
    let paths = urls.iter().filter_map(|u| u.to_file_path().ok()).filter(|p| files::is_readable(p));
    let docs: Vec<_> = paths.map(|p| grant(app, p)).collect();
    let state = app.state::<App>();
    if state.ready.load(Ordering::SeqCst) {
        let _ = app.emit("open-file", docs);
    } else {
        *state.initial.lock().unwrap() = docs.into_iter().next();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg_attr(mobile, allow(unused_mut))]
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
                if let Some(path) = file_in_args(&args, Path::new(&cwd)) {
                    let _ = app.emit("open-file", grant(app, path));
                }
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }))
            .plugin(
                // La ventana no se muestra al recuperar su tamaño, sino en `show_window`.
                tauri_plugin_window_state::Builder::default()
                    .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE)
                    .build(),
            )
            .plugin(tauri_plugin_updater::Builder::new().build())
            .manage(update::Next::default())
            .on_window_event(|window, event| {
                if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                    let app = window.app_handle();
                    let docs: Vec<_> = paths.iter().filter(|p| files::is_readable(p)).map(|p| grant(app, p.clone())).collect();
                    if !docs.is_empty() {
                        let _ = app.emit("open-file", docs);
                    }
                }
            });
    }

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = app.path();
            // En iOS y Android es la carpeta privada de la app.
            let documents = if cfg!(target_os = "android") { paths.app_data_dir()? } else { paths.document_dir().or_else(|_| paths.home_dir())? };
            let config_path = paths.app_config_dir()?.join("config.json");
            let config: Config = fs::read(&config_path)
                .ok()
                .and_then(|json| serde_json::from_slice(&json).ok())
                .unwrap_or_default();
            let state = App {
                config: Mutex::new(config),
                config_path,
                default_library: documents.join("Nebula Office").join("Spreadsheet"),
                initial: Mutex::new(None),
                ready: AtomicBool::new(false),
            };
            app.manage(state);
            #[cfg(desktop)]
            {
                let args: Vec<String> = std::env::args().collect();
                if let Some(path) = std::env::current_dir().ok().and_then(|cwd| file_in_args(&args, &cwd)) {
                    let path = grant(app.handle(), path);
                    *app.state::<App>().initial.lock().unwrap() = Some(path);
                }
                // Si la interfaz no llegara a cargar, la ventana aparece igualmente.
                if let Some(window) = app.get_webview_window("main") {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        if !window.is_visible().unwrap_or(true) {
                            let _ = window.show();
                        }
                    });
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_docs, read_doc, stat_doc, write_doc, create_doc, rename_doc, delete_doc, open_file,
            pick_folder, export_file, save_as, initial_file,
            #[cfg(desktop)] show_window,
            #[cfg(desktop)] update::update_download,
            #[cfg(desktop)] update::update_restart,
            #[cfg(desktop)] update::update_discard,
            #[cfg(desktop)] update::finish
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar Spreadsheet")
        .run(|_app, _event| {
            // macOS no pasa los archivos como argumentos: los entrega con este evento.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                open_urls(_app, urls);
            }
        });
}
