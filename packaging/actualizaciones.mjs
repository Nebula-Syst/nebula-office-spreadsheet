// Escribe latest.json, que leen las apps instaladas para saber si hay versión nueva.
// Uso: node packaging/actualizaciones.mjs <carpeta con los archivos> <tag>
import { readdirSync, readFileSync, writeFileSync } from "node:fs";

const [dir, tag] = process.argv.slice(2);
const base = process.env.UPDATE_BASE_URL ?? `https://github.com/${process.env.GITHUB_REPOSITORY}/releases/download/${tag}`;
function entry(end) {
  const found = readdirSync(dir).filter((f) => f.endsWith(end));
  if (found.length !== 1) throw Error(`Se esperaba un archivo *${end} y hay ${found.length}`);
  return { url: `${base}/${found[0]}`, signature: readFileSync(`${dir}/${found[0]}.sig`, "utf8").trim() };
}
writeFileSync(`${dir}/latest.json`, JSON.stringify({
  version: tag.replace(/^v/, ""),
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": entry("-setup.exe"),
    // Solo el AppImage: el .deb y el .rpm piden la contraseña de administrador.
    "linux-x86_64-appimage": entry(".AppImage"),
    // La app de Mac es universal: el mismo archivo para Intel y Apple Silicon.
    "darwin-x86_64": entry(".app.tar.gz"),
    "darwin-aarch64": entry(".app.tar.gz"),
  },
}, null, 2));
