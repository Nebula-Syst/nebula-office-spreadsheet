// Puente con el motor en Rust (crates/core) compilado a WebAssembly.
const enc = new TextEncoder(), dec = new TextDecoder();
let module, wasm;

const start = async () => { wasm = (await WebAssembly.instantiate(module, {})).exports; };
export async function init() {
  module = await WebAssembly.compile(await (await fetch("sheet_core.wasm")).arrayBuffer());
  await start();
}
/** El motor se ha detenido: los libros abiertos hay que volver a leerlos. */
export class Crash extends Error {}

const now = () => { const d = new Date(); return (d - d.getTimezoneOffset() * 60000) / 864e5 + 25569; };
function take(packed) {
  packed = BigInt.asUintN(64, packed);
  const ptr = Number(packed >> 32n), len = Number(packed & 0xffffffffn);
  const out = new Uint8Array(wasm.memory.buffer, ptr, len).slice();
  wasm.sheet_free(ptr, len);
  return out;
}
function put(bytes) {
  const ptr = wasm.sheet_alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  return ptr;
}
function run(bytes, fn) {
  let out;
  try {
    const ptr = put(bytes);
    out = take(fn(ptr));
    wasm.sheet_free(ptr, bytes.length);
  } catch (e) {
    console.error(e);
    // Un fallo interno deja la instancia inservible: se arranca otra limpia.
    const ready = start();
    throw Object.assign(new Crash("el motor de cálculo se ha detenido"), { ready });
  }
  return out;
}
const answer = (bytes) => { const v = JSON.parse(dec.decode(bytes)); if (v?.error && typeof v.error === "string") throw Error(v.error); return v; };
export function call(message) {
  const bytes = enc.encode(JSON.stringify({ now: now(), ...message }));
  return answer(run(bytes, (ptr) => wasm.sheet_call(ptr, bytes.length)));
}
export function openBook(doc, bytes, csv = false, name = "") {
  const extra = enc.encode(name), all = new Uint8Array(bytes.length + extra.length);
  all.set(bytes); all.set(extra, bytes.length);
  call({ op: "close", doc });
  return answer(run(all, (ptr) => wasm.sheet_open(doc, ptr, bytes.length, extra.length, csv ? 1 : 0)));
}
export function saveBook(doc) {
  const out = run(new Uint8Array(0), () => wasm.sheet_save(doc));
  if (!out.length) throw Error("no se ha podido escribir el libro");
  return out;
}
