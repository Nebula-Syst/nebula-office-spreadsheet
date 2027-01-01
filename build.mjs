// Compila el núcleo Rust a WASM y empaqueta la interfaz en dist/.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { cpSync, copyFileSync, mkdirSync, rmSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import { createHash } from "node:crypto";

const target = process.env.CARGO_TARGET_DIR ?? "target";
if (!process.argv.includes("--ui"))
  execFileSync("cargo", ["build", "--release", "-p", "sheet-core", "--target", "wasm32-unknown-unknown"], { stdio: "inherit" });

const version = /^version = "(.+)"$/m.exec(readFileSync("Cargo.toml", "utf8"))[1];
rmSync("dist", { recursive: true, force: true });
mkdirSync("dist");
await build({
  entryPoints: ["ui/src/main.js", "ui/src/main.css"],
  outdir: "dist", bundle: true, minify: true, format: "esm", splitting: true, target: "es2022",
  define: { APP_VERSION: JSON.stringify(version) },
  loader: { ".woff2": "file" }, assetNames: "fonts/[name]-[hash]", chunkNames: "chunks/[hash]", logLevel: "warning",
});
copyFileSync("ui/index.html", "dist/index.html");
cpSync("ui/public", "dist", { recursive: true });
copyFileSync(`${target}/wasm32-unknown-unknown/release/sheet_core.wasm`, "dist/sheet_core.wasm");

writeFileSync("dist/version.json", JSON.stringify({ version }));

// La versión de la caché sin conexión cambia solo si cambia el contenido.
const hash = createHash("sha256");
for (const f of ["index.html", "main.js", "main.css", "sheet_core.wasm"]) hash.update(readFileSync(`dist/${f}`));
writeFileSync("dist/sw.js", readFileSync("ui/public/sw.js", "utf8").replace("__VERSION__", hash.digest("hex").slice(0, 12)));
console.log(`dist/ listo (${readdirSync("dist", { recursive: true }).length} archivos)`);
