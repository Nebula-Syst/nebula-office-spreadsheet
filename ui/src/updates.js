import { native } from "./store.js";

export const version = APP_VERSION;
export const downloads = "https://github.com/Nebula-Syst/nebula-office-spreadsheet/releases/latest";

// En la app se pregunta a GitHub por la última versión publicada (no cuenta borradores ni betas).
// En la web basta con mirar qué versión sirve ahora el propio sitio.
const source = native ? "https://api.github.com/repos/Nebula-Syst/nebula-office-spreadsheet/releases/latest" : "version.json";

export function isNewer(a, b) {
  const parts = (v) => v.split("-")[0].split(".").map(Number), x = parts(a), y = parts(b);
  const i = x.findIndex((n, i) => n !== y[i]);
  return i < 0 ? b.includes("-") && !a.includes("-") : x[i] > y[i];
}

// Devuelve la versión nueva, o null si ya está al día.
export async function findUpdate() {
  const r = await fetch(source, { cache: "no-store", signal: AbortSignal.timeout(15000) });
  if (r.status === 404) return null;
  if (!r.ok) throw Error(`respuesta ${r.status}`);
  const data = await r.json(), found = String(data.tag_name ?? data.version).replace(/^v/, "");
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(found)) throw Error("versión desconocida");
  return isNewer(found, version) ? found : null;
}
