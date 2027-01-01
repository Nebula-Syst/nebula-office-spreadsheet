//! Actualización automática en el escritorio. Solo se instala lo que está
//! firmado con la clave de Nebula Office Spreadsheet (`plugins.updater.pubkey`).

use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Una versión nueva, ya descargada, que espera a que se cierre la app.
#[derive(Default)]
pub struct Next(Mutex<Option<(Update, Vec<u8>)>>);

impl Next {
    fn get(&self) -> MutexGuard<'_, Option<(Update, Vec<u8>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// En Windows termina la app: el instalador la sustituye y, con `restart`, la vuelve a abrir.
    fn install(&self, restart: bool) -> tauri_plugin_updater::Result<()> {
        let Some((update, bytes)) = self.get().take() else { return Ok(()) };
        update.restart_after_install(restart).install(bytes)
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Descarga la última versión y devuelve su número, o nada si ya es esta.
/// Falla en los paquetes que no se actualizan solos (.deb y .rpm piden contraseña).
#[tauri::command]
pub async fn update_download(app: AppHandle, next: State<'_, Next>) -> Result<Option<String>, String> {
    let Some(update) = app.updater().map_err(text)?.check().await.map_err(text)? else { return Ok(None) };
    let version = update.version.clone();
    let ready = next.get().as_ref().is_some_and(|(ready, _)| ready.version == version);
    if !ready {
        let bytes = update.download(|_, _| {}, || {}).await.map_err(text)?;
        *next.get() = Some((update, bytes));
    }
    Ok(Some(version))
}

#[tauri::command(async)]
pub fn update_restart(app: AppHandle, next: State<'_, Next>) -> Result<(), String> {
    next.install(true).map_err(text)?;
    app.restart()
}

#[tauri::command]
pub fn update_discard(next: State<'_, Next>) {
    next.get().take();
}

/// La interfaz ya ha guardado: se instala lo pendiente y se cierra la ventana.
#[tauri::command(async)]
pub fn finish(window: WebviewWindow, next: State<'_, Next>) -> Result<(), String> {
    if next.get().is_some() {
        window.hide().map_err(text)?;
        if let Err(e) = next.install(false) {
            eprintln!("no se pudo instalar la actualización: {e}");
        }
    }
    window.destroy().map_err(text)
}
