// Dónde viven los libros. Misma interfaz en todas partes:
//  · apps (escritorio y móvil): archivos .xlsx reales, a través de Rust
//  · web: IndexedDB en el navegador
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";

export const native = "__TAURI_INTERNALS__" in window;
export const mobile = native && (/Android|iPhone|iPad/i.test(navigator.userAgent) || (navigator.maxTouchPoints > 1 && /Mac/.test(navigator.platform)));
const XLSX = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const stem = (path) => path.split(/[\\/]/).pop().replace(/\.[^.]*$/, "");
const bytesOf = (x) => x instanceof Uint8Array ? x : x instanceof ArrayBuffer ? new Uint8Array(x) : Uint8Array.from(x);
// Los bytes van en el cuerpo y los demás datos, en cabeceras.
const send = (command, bytes, data) => invoke(command, bytes, { headers: Object.fromEntries(Object.entries(data).filter(([, v]) => v != null).map(([k, v]) => [k, encodeURIComponent(v)])) });

/** El selector de archivos del navegador, que también sirve en el móvil. */
const pick = () => new Promise((ok) => {
  const input = Object.assign(document.createElement("input"), { type: "file", multiple: true });
  // Android no sabe filtrar por estas extensiones y ocultaría los archivos.
  if (!mobile) input.accept = `.xlsx,.xlsm,.csv,.tsv,.txt,${XLSX},text/csv`;
  input.onchange = async () => ok(await Promise.all([...input.files].map(fromFile)));
  input.oncancel = () => ok([]);
  input.click();
});
export const fromFile = async (file) => ({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) });

const nativeStore = {
  list: () => invoke("list_docs"),
  async read(key) {
    // Los ocho primeros bytes son la fecha del archivo.
    const all = bytesOf(await invoke("read_doc", { path: key }));
    return { name: stem(key), modified: new DataView(all.buffer, all.byteOffset, 8).getFloat64(0, true), bytes: all.subarray(8) };
  },
  modified: (key) => invoke("stat_doc", { path: key }),
  write: (key, bytes, expected) => send("write_doc", bytes, { path: key, expected }),
  create: (name, bytes) => send("create_doc", bytes, { name }),
  rename: (key, name) => invoke("rename_doc", { path: key, name }),
  remove: (key) => invoke("delete_doc", { path: key }),
  open: () => mobile ? pick() : invoke("open_file"),
  pickFolder: () => invoke("pick_folder"),
  exportFile: (name, bytes) => send("export_file", bytes, { name }),
  saveAs: (name, bytes) => send("save_as", bytes, { name }),
  initial: () => invoke("initial_file"),
  onOpen: (fn) => listen("open-file", (e) => fn([e.payload].flat())),
  openLink: (url) => openUrl(url),
  show: (dark) => mobile ? null : invoke("show_window", { dark }),
  // Actualización automática: solo en el escritorio.
  updates: mobile ? null : { download: () => invoke("update_download"), restart: () => invoke("update_restart"), discard: () => invoke("update_discard"), finish: () => invoke("finish") },
  get window() { return mobile ? null : getCurrentWindow(); },
};

let db;
const tx = (mode, run) => new Promise((ok, fail) => {
  const t = db.transaction("docs", mode), req = run(t.objectStore("docs"));
  t.oncomplete = () => ok(req?.result);
  t.onerror = t.onabort = () => fail(t.error);
});
const openDb = () => new Promise((ok, fail) => {
  const r = indexedDB.open("nebula-spreadsheet", 1);
  r.onupgradeneeded = () => r.result.createObjectStore("docs", { keyPath: "key" });
  r.onsuccess = () => ok(r.result);
  r.onerror = () => fail(r.error);
});
const webStore = {
  async list() {
    db ??= await openDb();
    const files = (await tx("readonly", (s) => s.getAll())).map(({ key, name, modified }) => ({ key, name, modified, dir: "" }));
    return { name: "Documentos", files: files.sort((a, b) => b.modified - a.modified) };
  },
  async read(key) {
    const d = await tx("readonly", (s) => s.get(key));
    if (!d) throw "El documento ya no existe";
    return d;
  },
  modified: async (key) => (await webStore.read(key)).modified,
  // Lectura y escritura en la misma transacción, por si hay dos pestañas.
  write: (key, bytes, expected) => new Promise((ok, fail) => {
    const t = db.transaction("docs", "readwrite"), s = t.objectStore("docs"), modified = Date.now();
    let error;
    s.get(key).onsuccess = (e) => {
      const d = e.target.result;
      if (!d) error = "missing";
      else if (expected != null && d.modified !== expected) error = "conflict";
      else s.put({ ...d, bytes, modified });
    };
    t.oncomplete = () => error ? fail(error) : ok(modified);
    t.onerror = t.onabort = () => fail(String(t.error));
  }),
  async create(name, bytes) {
    const key = crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
    const taken = new Set((await this.list()).files.map((f) => f.name));
    let free = name;
    for (let n = 2; taken.has(free); n++) free = `${name} ${n}`;
    await tx("readwrite", (s) => s.put({ key, name: free, bytes, modified: Date.now() }));
    return key;
  },
  async rename(key, name) {
    await tx("readwrite", (s) => { const r = s.get(key); r.onsuccess = () => r.result && s.put({ ...r.result, name }); return r; });
    return key;
  },
  remove: (key) => tx("readwrite", (s) => s.delete(key)),
  open: pick,
  async exportFile(name, bytes) {
    const url = URL.createObjectURL(new Blob([bytes], { type: name.endsWith(".xlsx") ? XLSX : "text/csv;charset=utf-8" }));
    Object.assign(document.createElement("a"), { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    return true;
  },
  initial: async () => null,
  onOpen() {},
  openLink: (url) => window.open(url, "_blank", "noopener"),
  window: null,
};

export const store = native ? nativeStore : webStore;
