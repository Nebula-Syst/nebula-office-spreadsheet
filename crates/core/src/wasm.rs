//! Interfaz mínima con WebAssembly: memoria lineal y JSON, sin wasm-bindgen.
#![cfg(target_arch = "wasm32")]

use crate::api;
use std::alloc::{alloc, dealloc, Layout};

#[no_mangle]
pub extern "C" fn sheet_alloc(len: usize) -> *mut u8 {
    // SAFETY: el tamaño nunca es cero.
    unsafe { alloc(Layout::array::<u8>(len.max(1)).unwrap()) }
}
/// # Safety
/// `ptr` y `len` deben venir de `sheet_alloc` o de una respuesta.
#[no_mangle]
pub unsafe extern "C" fn sheet_free(ptr: *mut u8, len: usize) { dealloc(ptr, Layout::array::<u8>(len.max(1)).unwrap()); }

/// `(puntero << 32) | longitud`, que hay que liberar.
fn give(v: Vec<u8>) -> u64 {
    let v = v.into_boxed_slice();
    let len = v.len();
    ((Box::into_raw(v) as *mut u8 as u64) << 32) | len as u64
}
/// # Safety
/// `ptr` debe apuntar a `len` bytes de UTF-8 válido.
#[no_mangle]
pub unsafe extern "C" fn sheet_call(ptr: *const u8, len: usize) -> u64 { give(api::call(std::str::from_utf8_unchecked(std::slice::from_raw_parts(ptr, len))).into_bytes()) }
/// # Safety
/// `ptr` debe apuntar a los `len` bytes del archivo, seguidos de `extra` bytes con el nombre.
#[no_mangle]
pub unsafe extern "C" fn sheet_open(doc: u32, ptr: *const u8, len: usize, extra: usize, csv: u32) -> u64 {
    let all = std::slice::from_raw_parts(ptr, len + extra);
    give(api::open(doc, &all[..len], if csv != 0 { "csv" } else { "xlsx" }, &String::from_utf8_lossy(&all[len..])).into_bytes())
}
/// El libro en `.xlsx`. Vacío si no se ha podido escribir.
#[no_mangle]
pub extern "C" fn sheet_save(doc: u32) -> u64 { give(api::save(doc).unwrap_or_default()) }
