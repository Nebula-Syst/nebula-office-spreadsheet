import { init, call, openBook, saveBook, Crash } from "./engine.js";
import { createGrid, colName, rectName } from "./grid.js";
import { createPanels, FORMATS } from "./panels.js";
import { drawChart } from "./charts.js";
import { icon } from "./icons.js";
import { store, native, mobile, fromFile } from "./store.js";
import { welcome } from "./welcome.js";
import { version, downloads, findUpdate } from "./updates.js";
import { $, root, small, isMac, element, button, keyLabel, toast, failed, confirm, menu, closeMenu, colorMenu, ask } from "./ui.js";

const systemDark = matchMedia("(prefers-color-scheme: dark)");
const ui = { name: $("#doc-name"), state: $("#save-state"), where: $("#where"), formula: $("#formula"), cell: $("#cell-input"), charts: $("#charts") };
const NEW = "Sin título";

// ── Preferencias ─────────────────────────────────────────────
const prefs = { theme: "auto", sidebar: "open", last: null, tabs: [], toolbar: "on", zoom: 1, updates: true, skipped: null };
try { Object.assign(prefs, JSON.parse(localStorage.nebulaSpreadsheet ?? "{}")); } catch {}
const save = () => { try { localStorage.nebulaSpreadsheet = JSON.stringify(prefs); } catch {} };
const setTheme = (theme) => { prefs.theme = theme; save(); applyTheme(); };
function applyTheme() {
  root.dataset.theme = prefs.theme === "auto" ? (systemDark.matches ? "dark" : "light") : prefs.theme;
  const css = getComputedStyle(root), v = (n) => css.getPropertyValue(`--${n}`).trim();
  $("meta[name=theme-color]").content = v("desk");
  window.NebulaScreen?.dark(root.dataset.theme === "dark");
  grid.setTheme({ dark: root.dataset.theme === "dark", sheet: v("paper"), paper: v("paper"), head: v("head"), headOn: v("head-on"), grid: v("grid"), line: v("line"), ink: v("ink"), soft: v("soft"), muted: v("muted"), accent: v("accent"), wash: v("wash"), amber: v("amber"), red: v("red"), sans: v("sans") });
  if (current) drawCharts();
}
const setSidebar = (s) => { root.dataset.sidebar = s; if (!small.matches) { prefs.sidebar = s; save(); } };
const toggleSidebar = () => setSidebar(root.dataset.sidebar === "open" ? "closed" : "open");
const closeDrawer = () => { if (small.matches) setSidebar("closed"); };
const toggleToolbar = () => { prefs.toolbar = root.dataset.toolbar = prefs.toolbar === "on" ? "off" : "on"; save(); };
const setZoom = (z) => { prefs.zoom = Math.round(Math.min(3, Math.max(0.4, z)) * 10) / 10; $("#btn-zoom").textContent = `${Math.round(prefs.zoom * 100)} %`; grid.setZoom(prefs.zoom); save(); };

// ── Órdenes al motor ─────────────────────────────────────────
let current = null; // { id, key, name, modified, dirty, guarded, edits, views }
let library = { name: "Documentos", files: [] };
const q = (question) => { try { return call({ doc: current.id, ...question }); } catch (e) { if (e instanceof Crash) recover(e); throw e; } };
/** Ejecuta una orden y actualiza la pantalla. Lanza el error si no se puede. */
function must(command) {
  const out = q(command);
  if (command.cmd !== "paste") grid.setCut(null);
  sync_(out);
  touched();
  return out;
}
/** Igual, pero enseña el error y devuelve `false`. */
function act(command) {
  try { return must(command); } catch (e) { if (!(e instanceof Crash)) toast(e.message); return false; }
}
function sync_(out) {
  const info = q({ q: "info" });
  grid.setBook(info, out?.active ?? grid.sheet);
  drawSheets(); drawCharts(); showCell();
}
function touched() {
  const doc = current;
  doc.dirty = true; doc.edits++;
  if (doc.guarded) { showNotice(); return showState("Sin guardar", true); }
  showState("Editado");
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, Math.min(8000, 700 + saveCost * 5));
}
const history = (op) => { if (grid.editing) return; const can = grid.info[op]; if (!can) return toast(op === "undo" ? "No hay nada que deshacer" : "No hay nada que rehacer"); act({ op }); };
function tick() { try { q({ op: "tick" }); grid.refresh(); drawCharts(); showCell(); } catch (e) { console.error(e); } }

// ── La cuadrícula ────────────────────────────────────────────
const grid = createGrid($("#grid"), {
  mac: isMac, q, act, complete, failed: (e) => console.error("Cuadrícula:", e),
  enter(s, at, text, fill) {
    const out = act({ cmd: "enter", s, at, text, fill });
    if (out && s === grid.sheet) growRows(at[0], fill.length ? Math.min(fill[0][2], at[0] + 200) : at[0]);
    return out;
  },
  goSheet, nextSheet,
  onSelect() { closeSuggest(); if (current) showCell(); },
  onEditing(on) { root.dataset.editing = on ? "on" : "off"; if (!on) { closeSuggest(); fitFormula(); } },
  onType(edit, f) { fitFormula(); suggest(edit, f); },
  onFilter: (col, x, y) => panels.filterMenu(col, [x, y]),
  onMenu: contextMenu,
  onEscape() { closeSuggest(); if (!$("#find").hidden) closeFind(); },
  onScroll() { if (!small.matches) closeMenu(); if (grid.editing) placeSuggest(); },
  autofit, zoom: (d) => setZoom(prefs.zoom + d), place: placeCharts,
});
const panels = createPanels({ q, act, must, grid, focus: () => grid.focus() });
const S = () => grid.sheet, sel = () => grid.sel.rects;
const [LAST_R, LAST_C] = grid.limits.map((x) => x - 1);
const fullCols = (r) => r[0] === 0 && r[2] === LAST_R, fullRows = (r) => r[1] === 0 && r[3] === LAST_C;

/** Las filas crecen para que quepa el texto en varias líneas, dentro del mismo «deshacer». */
function growRows(a, z) {
  const sizes = grid.heights(a, z);
  if (sizes.length) try { must({ cmd: "sizes", s: S(), rows: true, sizes, join: true }); } catch (e) { console.error(e); }
}
function autofit(cols) {
  const at = sel().find((r) => fullCols(r) && cols[0] >= r[1] && cols[0] <= r[3]), end = Math.max(0, grid.meta.extent[1] - 1);
  if (at) cols = Array.from({ length: Math.max(0, Math.min(at[3], end) - at[1] + 1) }, (_, i) => at[1] + i);
  const sizes = grid.widths(cols);
  if (sizes.length) act({ cmd: "sizes", s: S(), rows: false, sizes });
}
function style(set, key) {
  if (!act({ cmd: "style", s: S(), rects: sel(), set })) return;
  if (key === "wrap" || key === "size") growRows(sel()[0][0], Math.min(sel()[0][2], sel()[0][0] + 500, Math.max(0, grid.meta.extent[0] - 1)));
}
const now = () => grid.styles[cellInfo?.style ?? 0] ?? {};
const toggle = (k) => style({ [k]: !now()[k] }, k);

// ── Celda activa ─────────────────────────────────────────────
let cellInfo = null;
function showCell() {
  const { a, rects } = grid.sel;
  cellInfo = q({ q: "cell", s: S(), at: a });
  if (document.activeElement !== ui.where) ui.where.value = where();
  if (!grid.editing) { ui.formula.value = cellInfo.text; ui.formula.style.color = cellInfo.ghost ? "var(--muted)" : ""; fitFormula(); }
  const st = now();
  for (const b of document.querySelectorAll("[data-on]")) b.setAttribute("aria-pressed", b.dataset.on === "merge" ? !!cellInfo.merged : b.dataset.on === "filter" ? !!grid.meta.filter : b.dataset.on === "paint" ? !!painter : b.dataset.on.includes(":") ? (st[b.dataset.on.split(":")[0]] ?? "") === b.dataset.on.split(":")[1] : !!st[b.dataset.on]);
  for (const b of document.querySelectorAll("[data-ink]")) b.style.setProperty("--now", st[b.dataset.ink] || "transparent");
  const num = $("#num-name"); if (num) num.textContent = FORMATS.find((f) => f[0] === (st.num ?? ""))?.[1] ?? "Personalizado";
  const size = $("#size-name"); if (size) size.textContent = (st.size ? st.size / 2 : 11).toLocaleString("es");
  // Suma y recuento de lo seleccionado, o el motivo de un error.
  const box = $("#stats"), item = (n, v) => element("span", {}, `${n} `, element("b", {}, v));
  if (cellInfo.why) return box.replaceChildren(element("span", { title: cellInfo.why }, cellInfo.why));
  if (cellInfo.frozen) return box.replaceChildren(element("span", {}, "Fórmula no compatible: se conserva su último valor"));
  const many = rects.length > 1 || rects[0][0] !== rects[0][2] || rects[0][1] !== rects[0][3], t = many ? q({ q: "stats", s: S(), rects }) : null;
  box.replaceChildren(...(!t || t.count < 2 ? [] : t.nums ? [item("Suma", t.sum), item("Media", t.avg), item("Recuento", t.count.toLocaleString("es")), item("Mín.", t.min), item("Máx.", t.max)] : [item("Recuento", t.count.toLocaleString("es"))]));
}
function where() {
  const r = sel()[0], me = grid.info.names.find((n) => { const t = `${n.src}`.replaceAll("$", "").replace(/^'?(.*?)'?!/, (_, s) => s.toLowerCase() === grid.meta.name.toLowerCase() ? "" : "!"); return t === rectName(r); });
  const cell = rectName([...grid.sel.a, ...grid.sel.a]), m = cellInfo?.merged;
  return me ? me.name : r[0] === r[2] && r[1] === r[3] || m && m.join() === r.join() ? cell : rectName(r);
}
function fitFormula() { const f = ui.formula; f.style.height = ""; if (grid.editing || f.value.includes("\n")) f.style.height = `${Math.max(small.matches ? 38 : 31, Math.min(116, f.scrollHeight))}px`; }
/** Ir a una celda o un nombre; si no existe y es válido, se le pone a la selección. */
function goTo(text) {
  text = text.trim();
  if (!text) return;
  const name = grid.info.names.find((n) => n.name.toLowerCase() === text.toLowerCase()), ref = q({ q: "refs", s: S(), text: `=${name?.src ?? text.toUpperCase().replace(/^.*!/, (m) => text.slice(0, m.length))}` })[0];
  if (ref && ref.s != null) { if (ref.s !== S()) goSheet(ref.s); return grid.selectRect(ref.rect); }
  const src = `'${grid.meta.name.replaceAll("'", "''")}'!${rectName(sel()[0]).replace(/([A-Z]+)?(\d+)?/g, (m, c, r) => m && `${c ? `$${c}` : ""}${r ? `$${r}` : ""}`)}`;
  if (act({ cmd: "nameSet", name: text, src })) toast(`${rectName(sel()[0])} se llama ahora «${text}»`);
}

// ── Ayuda al escribir fórmulas ───────────────────────────────
let functions = [], options = [], picked = 0, typed = null;
const box = $("#suggest");
const closeSuggest = () => { box.hidden = true; options = []; typed = null; };
function placeSuggest() {
  if (box.hidden || !grid.editing) return;
  const r = grid.editing.field.getBoundingClientRect(), h = box.offsetHeight, H = visualViewport?.height ?? innerHeight;
  box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - box.offsetWidth - 8))}px`;
  box.style.top = `${r.bottom + 5 + h < H ? r.bottom + 5 : Math.max(4, r.top - h - 5)}px`;
}
function suggest(edit, f) {
  closeSuggest();
  const at = f.selectionStart, before = f.value.slice(0, at);
  if (!f.value.startsWith("=")) {
    // Una lista desplegable enseña sus valores mientras se escribe.
    if (!edit.list) return;
    const t = before.toLowerCase(); options = edit.list.filter((v) => edit.mode === "edit" && f.value === edit.old || v.toLowerCase().includes(t)).slice(0, 60).map((v) => ({ name: v, value: v }));
    typed = [0, f.value.length];
  } else {
    const clean = before.replace(/"[^"]*("|$)/g, (m) => "_".repeat(m.length));
    if (clean.length && /"[^"]*$/.test(before.replace(/"[^"]*"/g, ""))) return;
    const word = /(?:^|[^\p{L}\d_.$!'])([\p{L}_][\p{L}\d_.]*)$/u.exec(clean)?.[1];
    if (word) {
      const w = word.toUpperCase(), hits = functions.filter((x) => x[0].startsWith(w)), more = w.length > 2 ? functions.filter((x) => !x[0].startsWith(w) && x[0].includes(w)) : [];
      options = [...grid.info.names.filter((n) => n.name.toUpperCase().startsWith(w)).map((n) => ({ name: n.name, value: n.name, help: `=${n.src}` })), ...[...hits, ...more].slice(0, 40).map((x) => ({ name: x[0], value: `${x[0]}(`, help: x[2] }))];
      typed = [at - word.length, at];
    }
    if (!options.length) return hint(clean);
  }
  if (!options.length) return;
  picked = 0;
  box.replaceChildren(...options.map((o, i) => { const d = element("div", { className: "opt" }, element("b", {}, o.name), o.help ? element("small", {}, o.help) : null); d.onpointerdown = (e) => { e.preventDefault(); accept(i); }; return d; }));
  mark(); box.hidden = false; box.scrollTop = 0; placeSuggest();
}
const mark = () => [...box.children].forEach((d, i) => { d.setAttribute("aria-selected", i === picked); if (i === picked) d.scrollIntoView({ block: "nearest" }); });
/** Los argumentos de la función en la que está el cursor. */
function hint(t) {
  let depth = 0, arg = 0;
  for (let i = t.length - 1; i > 0; i--) {
    const c = t[i];
    if (c === ")" || c === "}") depth++;
    else if (c === "{") depth--;
    else if (c === ";" && !depth) arg++;
    else if (c === "(") {
      if (depth) { depth--; continue; }
      const name = /([\p{L}\d_.]+)$/u.exec(t.slice(0, i))?.[1]?.toUpperCase(), f = functions.find((x) => x[0] === name);
      if (!f) return;
      const args = f[1].split(";").map((x) => x.trim()), n = arg < args.length ? arg : /…|\.\.\./.test(f[1]) ? args.length - 1 : -1;
      box.replaceChildren(element("div", { className: "hint" }, `${f[0]}(`, ...args.flatMap((a, k) => [k ? "; " : "", k === n ? element("mark", {}, a) : a]), ")", element("small", {}, f[2])));
      box.hidden = false; return placeSuggest();
    }
  }
}
function accept(i) {
  const o = options[i], e = grid.editing, f = e.field;
  f.setRangeText(o.value, typed[0], typed[1], "end");
  if (!f.value.startsWith("=")) { closeSuggest(); f.focus(); grid.commit(() => grid.select([Math.min(LAST_R, e.at[0] + 1), e.at[1]])); return; }
  f.focus(); grid.changed();
}
function complete(e) {
  if (box.hidden || !options.length) return false;
  const list = !grid.editing.field.value.startsWith("=");
  if (e.key === "ArrowDown" || e.key === "ArrowUp") { picked = (picked + (e.key === "ArrowDown" ? 1 : -1) + options.length) % options.length; mark(); return true; }
  if (e.key === "Tab" || (e.key === "Enter" && list && !e.altKey)) { accept(picked); return true; }
  if (e.key === "Escape") { closeSuggest(); return true; }
  return false;
}

// ── Hojas ────────────────────────────────────────────────────
function goSheet(s) { grid.setBook(grid.info, s); q({ op: "active", s }); drawSheets(); drawCharts(); showCell(); }
function nextSheet(d) { const n = grid.info.sheets.length; for (let i = S() + d; i >= 0 && i < n; i += d) if (!grid.info.sheets[i].hidden) return goSheet(i); }
function drawSheets() {
  const tabs = $("#sheet-tabs");
  tabs.replaceChildren(...grid.info.sheets.map((m, i) => {
    if (m.hidden && i !== S()) return "";
    const b = element("button", { className: "sheet", title: m.name, onclick: () => { if (i === S()) { if (small.matches) sheetMenu(i, b); return; } if (grid.editing) { if (/^=/.test(grid.editing.field.value)) { grid.setBook(grid.info, i); drawSheets(); drawCharts(); grid.editing.field.focus(); return; } if (!grid.commit()) return; } goSheet(i); }, ondblclick: () => renameSheet(i), oncontextmenu: (e) => { e.preventDefault(); if (i !== S()) goSheet(i); sheetMenu(i, tabs.children[[...grid.info.sheets].slice(0, i).filter((x, k) => !x.hidden || k === S()).length] ?? tabs); } }, m.name);
    b.onpointerdown = (e) => { if (grid.editing) e.preventDefault(); };
    b.setAttribute("role", "tab"); b.setAttribute("aria-selected", i === S());
    if (m.color) b.style.setProperty("--tint", m.color);
    return b;
  }).filter(Boolean));
  tabs.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
const focusGrid = () => grid.focus();
const renameSheet = (s) => ask("Cambiar nombre", "Nombre de la hoja", grid.info.sheets[s].name, (name) => { must({ cmd: "sheetRename", s, name }); }, focusGrid);
const addSheet = () => act({ cmd: "sheetAdd", at: S() + 1 });
async function removeSheet(s) { const m = grid.info.sheets[s]; if (m.extent[0] && !await confirm(`¿Eliminar la hoja «${m.name}» con todo lo que contiene?`, "Eliminar")) return; act({ cmd: "sheetRemove", s }); }
function sheetMenu(s, at) {
  const all = grid.info.sheets, hidden = all.map((m, i) => [m, i]).filter(([m]) => m.hidden);
  menu(at, [{ name: "Cambiar nombre", icon: "Pencil", run: () => renameSheet(s) }, { name: "Duplicar", icon: "Copy", run: () => act({ cmd: "sheetCopy", s }) }, { name: "Color de la pestaña…", icon: "PaintBucket", run: () => colorMenu(at.isConnected ? at : $("#sheet-tabs"), all[s].color, "Sin color", (color) => act({ cmd: "tabColor", s, color }), focusGrid) },
    { name: "Mover a la izquierda", icon: "ArrowLeft", off: !s, run: () => act({ cmd: "sheetMove", s, to: s - 1 }) }, { name: "Mover a la derecha", icon: "ArrowRight", off: s === all.length - 1, run: () => act({ cmd: "sheetMove", s, to: s + 1 }) }, "|",
    { name: "Ocultar", icon: "EyeOff", off: all.length - hidden.length < 2, run: () => act({ cmd: "sheetHide", s, on: true }) }, ...hidden.map(([m, i]) => ({ name: `Mostrar «${m.name}»`, icon: "Eye", run: () => act({ cmd: "sheetHide", s: i, on: false }) })), "|",
    { name: "Eliminar", icon: "Trash2", off: all.length < 2, run: () => removeSheet(s) }], { back: focusGrid });
}
const sheetList = (at) => menu(at, grid.info.sheets.map((m, i) => ({ name: m.name, on: i === S(), icon: m.hidden ? "EyeOff" : "Sheet", note: m.hidden ? "oculta" : "", run: () => m.hidden ? act({ cmd: "sheetHide", s: i, on: false }) : goSheet(i) })), { back: focusGrid });

// ── Filas, columnas y celdas ─────────────────────────────────
const lines = (rows) => sel().map((r) => rows ? [r[0], r[2]] : [r[1], r[3]]);
function insert(rows, after) { const [a, z] = lines(rows)[0], n = Math.min(1000, z - a + 1); act({ cmd: "insert", s: S(), rows, at: after ? z + 1 : a, n }); }
function removeLines(rows) {
  const spans = lines(rows).sort((a, b) => b[0] - a[0]), list = []; let low = Infinity;
  for (let [a, z] of spans) { z = Math.min(z, low - 1); if (z < a) continue; if (z - a + 1 > (rows ? LAST_R : LAST_C)) return toast("Tiene que quedar alguna"); list.push({ cmd: "delete", s: S(), rows, at: a, n: z - a + 1 }); low = a; }
  act({ cmd: "batch", list });
}
const hide = (rows, on) => act({ cmd: "hide", s: S(), rows, spans: lines(rows).map(([a, z]) => on ? [a, z] : [Math.max(0, a - 1), Math.min(rows ? LAST_R : LAST_C, z + 1)]), on });
const clear = (what) => act({ cmd: "clear", s: S(), rects: sel(), what });
function freeze(rows, cols) { act({ cmd: "freeze", s: S(), rows, cols }); }
const frozen = () => grid.meta.freeze[0] || grid.meta.freeze[1];
const freezeHere = () => { const [r, c] = grid.sel.a; if (!r && !c) return toast("Elige la celda a partir de la cual se mueve la hoja"); freeze(r, c); };
function freezeMenu(at) { menu(at, [{ name: "Primera fila", run: () => freeze(1, 0) }, { name: "Primera columna", run: () => freeze(0, 1) }, { name: `Hasta ${rectName([...grid.sel.a, ...grid.sel.a])}`, run: freezeHere }, "|", { name: "No inmovilizar nada", off: !frozen(), run: () => freeze(0, 0) }], { back: focusGrid }); }
async function merge() {
  const rect = sel()[0];
  if (cellInfo.merged) return act({ cmd: "merge", s: S(), rect, on: false });
  if (q({ q: "stats", s: S(), rects: [rect] }).count > 1 && !await confirm("Al combinar solo se conserva el primer valor. Los demás se borrarán.", "Combinar")) return;
  act({ cmd: "merge", s: S(), rect, on: true });
}
function region() { const r = sel()[0]; return r[0] === r[2] && r[1] === r[3] ? q({ q: "region", s: S(), at: grid.sel.a }) : r; }
const quickSort = (desc) => act({ cmd: "sort", s: S(), rect: region(), keys: [[grid.sel.a[1], desc]], header: null });
const toggleFilter = () => act({ cmd: "filter", s: S(), rect: grid.meta.filter ? null : sel()[0] });
function autosum() {
  const r = sel()[0], one = r[0] === r[2] && r[1] === r[3];
  if (one) { const range = q({ q: "autosum", s: S(), rect: r }), text = `=SUMA(${range ?? ""})`; grid.start("enter", text); const f = grid.editing.field; f.setSelectionRange(6, text.length - 1); if (!range) f.setSelectionRange(6, 6); return; }
  // Con un rango elegido, el total va en la primera celda libre de debajo.
  const col = (c, a, z) => `=SUMA(${rectName([a, c, z, c])})`, list = [], z = Math.min(r[2], grid.meta.extent[0]);
  const empty = r[2] > r[0] && q({ q: "stats", s: S(), rects: [[r[2], r[1], r[2], r[3]]] }).count === 0, at = empty ? r[2] : z + 1;
  for (let c = r[1]; c <= Math.min(r[3], grid.meta.extent[1]); c++) if (q({ q: "stats", s: S(), rects: [[r[0], c, at - 1, c]] }).nums) list.push({ cmd: "enter", s: S(), at: [at, c], text: col(c, r[0], at - 1) });
  if (list.length && act({ cmd: "batch", list })) grid.selectRect([r[0], r[1], at, r[3]]);
}
const stamp = (time) => { const d = new Date(), two = (n) => String(n).padStart(2, "0"); act({ cmd: "enter", s: S(), at: grid.sel.a, text: time ? `${two(d.getHours())}:${two(d.getMinutes())}` : `${two(d.getDate())}/${two(d.getMonth() + 1)}/${d.getFullYear()}` }); };
const borders = (sides, line = `${bold ? "medium" : "thin"} ${ink}`) => act({ cmd: "border", s: S(), rects: sel(), sides, line });
let ink = "#161c20", bold = false;
function borderMenu(at) {
  menu(at, [...[["all", "Todos"], ["outer", "Exteriores"], ["inner", "Interiores"], ["top", "Superior"], ["bottom", "Inferior"], ["left", "Izquierdo"], ["right", "Derecho"]].map(([k, name]) => ({ name, run: () => borders(k) })), "|", { name: "Quitar bordes", run: () => borders("none", "") }, "|", { name: "Línea gruesa", icon: bold ? "Check" : "Minus", on: bold, run: () => { bold = !bold; borderMenu(at); } }, { name: "Color de la línea…", icon: "PaintBucket", run: () => colorMenu(at, ink, "Automático", (c) => { ink = c || "#161c20"; borderMenu(at); }) }], { back: focusGrid });
}
const alignMenu = (at) => menu(at, [["align", "left", "Izquierda", "AlignLeft"], ["align", "center", "Centro", "AlignCenter"], ["align", "right", "Derecha", "AlignRight"], "|", ["valign", "top", "Arriba"], ["valign", "center", "En medio"], ["valign", "", "Abajo"], "|"].map((x) => x === "|" ? x : { name: x[2], icon: x[3], on: (now()[x[0]] ?? "") === x[1], run: () => style({ [x[0]]: now()[x[0]] === x[1] ? "" : x[1] }) }).concat([{ name: "Ajustar el texto", icon: "WrapText", on: now().wrap, run: () => toggle("wrap") }, { name: "Más sangría", run: () => style({ indent: (now().indent ?? 0) + 1 }) }, { name: "Menos sangría", off: !now().indent, run: () => style({ indent: Math.max(0, now().indent - 1) }) }]), { back: focusGrid });
const FONTS = ["", "Arial", "Calibri", "Cambria", "Courier New", "Georgia", "Times New Roman", "Verdana"];
const fontMenu = (at) => menu(at, [...[8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48].map((n) => ({ name: String(n), on: (now().size || 22) === n * 2, run: () => style({ size: n === 11 ? 0 : n * 2 }, "size") })), "|", ...FONTS.map((f) => ({ name: f || "Letra de la app", on: (now().font ?? "") === f, run: () => style({ font: f }, "size") }))], { back: focusGrid });
const inkMenu = (at, k) => colorMenu(at, now()[k] ?? "", k === "fill" ? "Sin relleno" : "Automático", (c) => style({ [k]: c }), focusGrid);

let painter = null;
function paintFormat() { if (painter) { painter = null; return showCell(); } if (copy(false, true)) { painter = true; showCell(); toast("Elige las celdas que quieres igualar"); } }
$("#scroll").addEventListener("pointerup", () => { if (!painter) return; painter = null; setTimeout(() => { paste("formats"); grid.setCut(null); copied = null; showCell(); }); });

function contextMenu(x, y, kind) {
  const rows = kind === "row", col = kind === "col", m = [];
  m.push({ name: "Cortar", icon: "Scissors", note: keyLabel("Mod+X"), run: () => clip(true) }, { name: "Copiar", icon: "Copy", note: keyLabel("Mod+C"), run: () => clip(false) }, { name: "Pegar", icon: "ClipboardPaste", note: keyLabel("Mod+V"), run: pasteHere });
  if (copied) m.push({ name: "Pegar solo los valores", run: () => paste("values") }, { name: "Pegar solo el formato", run: () => paste("formats") }, { name: "Pegar girado", run: () => paste("transpose") });
  m.push("|");
  if (!col) m.push({ name: "Insertar filas encima", icon: "Plus", run: () => insert(true) }, { name: "Insertar filas debajo", run: () => insert(true, true) });
  if (!rows) m.push({ name: "Insertar columnas a la izquierda", icon: "Plus", run: () => insert(false) }, { name: "Insertar columnas a la derecha", run: () => insert(false, true) });
  if (!col) m.push({ name: "Eliminar filas", icon: "Trash2", run: () => removeLines(true) });
  if (!rows) m.push({ name: "Eliminar columnas", icon: col ? "Trash2" : undefined, run: () => removeLines(false) });
  m.push("|");
  if (kind !== "cell") m.push(col ? { name: "Ajustar al contenido", icon: "MoveHorizontal", run: () => autofit([grid.sel.a[1]]) } : { name: "Altura automática", icon: "MoveHorizontal", run: () => act({ cmd: "size", s: S(), rows: true, spans: lines(true), size: null }) }, { name: col ? "Ancho…" : "Alto…", run: () => sizeOf(rows) }, { name: "Ocultar", icon: "EyeOff", run: () => hide(rows, true) }, { name: "Mostrar las ocultas de al lado", icon: "Eye", run: () => hide(rows, false) }, { name: "Inmovilizar hasta aquí", icon: "Snowflake", run: () => col ? freeze(grid.meta.freeze[0], sel()[0][3] + 1) : freeze(sel()[0][2] + 1, grid.meta.freeze[1]) }, frozen() ? { name: "Dejar de inmovilizar", run: () => freeze(0, 0) } : null, "|");
  if (!rows) m.push({ name: "Ordenar de menor a mayor", icon: "ArrowDownAZ", run: () => quickSort(false) }, { name: "Ordenar de mayor a menor", icon: "ArrowDownZA", run: () => quickSort(true) });
  if (kind === "cell") m.push({ name: "Formato condicional…", icon: "Highlighter", run: panels.rules }, { name: "Lista desplegable…", icon: "ListChecks", run: panels.validation });
  m.push("|", { name: "Borrar contenido", icon: "X", note: small.matches ? "" : "Supr", run: () => clear("values") }, { name: "Borrar formato", icon: "RemoveFormatting", run: () => clear("format") });
  menu([x, y], m, { back: focusGrid });
}
const sizeOf = (rows) => ask(rows ? "Alto de fila" : "Ancho de columna", "Tamaño en píxeles", String(Math.round((rows ? grid.rows : grid.cols).size(sel()[0][rows ? 0 : 1]))), (v) => { const n = Number(v.replace(",", ".")); if (!(n >= 3 && n <= 2000)) throw Error("Escribe un número entre 3 y 2000"); must({ cmd: "size", s: S(), rows, spans: lines(rows), size: n }); }, focusGrid);

// ── Copiar y pegar ───────────────────────────────────────────
let copied = null; // Texto de lo último copiado aquí: si el portapapeles sigue igual, se pega con fórmulas y formato.
const plain = (t) => t.replace(/\r\n?/g, "\n").replace(/\n$/, "");
function copy(cut, quiet) {
  if (sel().length > 1) { toast("Copia los rangos de uno en uno"); return null; }
  try { const out = q({ q: "copy", s: S(), rect: sel()[0], cut }); copied = { text: plain(out.text), cut }; if (!quiet) grid.setCut(sel()[0]); return out; } catch (e) { toast(e.message); return null; }
}
async function clip(cut) {
  const out = copy(cut);
  if (!out) return;
  try { await navigator.clipboard.write([new ClipboardItem({ "text/plain": new Blob([out.text], { type: "text/plain" }), "text/html": new Blob([out.html], { type: "text/html" }) })]); }
  catch { try { await navigator.clipboard.writeText(out.text); } catch { /* Sin permiso, se puede pegar dentro de la app igualmente. */ } }
}
function paste(mode) {
  const out = act({ cmd: "paste", s: S(), at: sel()[0], mode });
  if (!out) return;
  if (out.result) grid.selectRect(out.result, false);
  if (copied?.cut) { copied = null; grid.setCut(null); }
}
function pasteText(text) {
  if (!text) return;
  if (copied && plain(text) === copied.text) return paste("all");
  const out = act({ cmd: "pasteText", s: S(), at: sel()[0].slice(0, 2), text: plain(text) });
  if (out?.result) { grid.selectRect(out.result, false); if (text.includes('"')) growRows(out.result[0], Math.min(out.result[2], out.result[0] + 500)); }
}
async function pasteHere() {
  try { pasteText(await navigator.clipboard.readText()); }
  catch { if (copied) paste("all"); else toast(small.matches ? "Toca la celda dos veces y pega con el teclado" : `Pulsa ${keyLabel("Mod+V")} para pegar`); }
}
const onGrid = () => !grid.editing && (document.activeElement === ui.cell || document.activeElement === document.body) && !document.querySelector("dialog[open]") && !chartFocus();
for (const type of ["copy", "cut"]) document.addEventListener(type, (e) => {
  if (!onGrid() || getSelection()?.toString()) return;
  e.preventDefault();
  const out = copy(type === "cut");
  if (out) { e.clipboardData.setData("text/plain", out.text); if (out.html) e.clipboardData.setData("text/html", out.html); }
});
let onlyValues = false;
document.addEventListener("paste", (e) => {
  if (!onGrid()) return;
  e.preventDefault();
  const text = e.clipboardData.getData("text/plain"), mine = copied && plain(text) === copied.text;
  if (onlyValues && mine) paste("values"); else pasteText(text);
  onlyValues = false;
});

// ── Gráficos ─────────────────────────────────────────────────
const boxes = new Map();
let drawn = "";
const chartFocus = () => document.activeElement?.closest?.(".chart");
function drawCharts() {
  const list = grid.meta.charts, tag = `${current.id}/${S()}/`;
  for (const [k, b] of boxes) if (!k.startsWith(tag) || !list.some((c) => k === tag + c.id)) { b.el.remove(); boxes.delete(k); }
  if (!list.length) return;
  const data = q({ q: "charts", s: S() }), dark = root.dataset.theme === "dark";
  for (const c of list) {
    const k = tag + c.id, d = data.find((x) => x.id === c.id), sign = JSON.stringify([c.kind, c.title, c.stacked, c.w, c.h, d, dark]);
    let b = boxes.get(k);
    if (!b) { b = { el: chartBox(c.id), sign: "" }; boxes.set(k, b); ui.charts.append(b.el); }
    b.chart = c;
    if (b.sign !== sign) { b.sign = sign; b.el.querySelector(".draw").innerHTML = drawChart(c, d, c.w, c.h, dark); }
  }
  grid.draw();
}
function placeCharts(layer, left, top, sx, sy, zoom, W, H) {
  layer.style.cssText = `left:${left}px;top:${top}px;width:${W - left}px;height:${H - top}px`;
  for (const { el, chart: c, live } of boxes.values()) { const p = live ?? c; el.style.width = `${p.w}px`; el.style.height = `${p.h}px`; el.style.transform = `translate(${p.x * zoom - sx}px, ${p.y * zoom - sy}px) scale(${zoom})`; }
}
function chartBox(id) {
  const remove = () => { act({ cmd: "chartRemove", s: S(), id }); grid.focus(); }, edit = () => panels.chart(id);
  const el = element("div", { className: "chart", tabIndex: 0 }, element("div", { className: "draw" }), element("div", { className: "tools" }, button("Cambiar gráfico", "Pencil", edit), button("Eliminar gráfico", "Trash2", remove)), element("div", { className: "size" }));
  el.firstChild.style.height = "100%";
  let from = null;
  const mine = () => [...boxes.values()].find((b) => b.el === el);
  el.addEventListener("pointerdown", (e) => { if (e.button || e.target.closest(".tools")) return; e.preventDefault(); if (grid.editing && !grid.commit()) return; const pan = e.pointerType !== "mouse" && document.activeElement !== el; if (!pan) el.focus({ preventScroll: true }); el.setPointerCapture(e.pointerId); from = { pan, moved: false, x: e.clientX, y: e.clientY, size: !!e.target.closest(".size") }; });
  el.addEventListener("pointermove", (e) => {
    const b = mine();
    if (!from) { const m = e.target.closest("[data-tip]"); return showTip(m, e, el); }
    // Con el dedo, un gráfico sin elegir no se mueve: se desplaza la hoja.
    if (from.pan) { if (!from.moved && Math.hypot(e.clientX - from.x, e.clientY - from.y) < 6) return; from.moved = true; grid.scroll.scrollBy(from.x - e.clientX, from.y - e.clientY); from.x = e.clientX; from.y = e.clientY; return; }
    const c = b.chart, dx = (e.clientX - from.x) / prefs.zoom, dy = (e.clientY - from.y) / prefs.zoom;
    b.live = from.size ? { ...c, w: Math.max(180, Math.round(c.w + dx)), h: Math.max(130, Math.round(c.h + dy)) } : { ...c, x: Math.max(0, Math.round(c.x + dx)), y: Math.max(0, Math.round(c.y + dy)) };
    if (from.size) el.querySelector(".draw").innerHTML = drawChart(b.live, q({ q: "charts", s: S() }).find((x) => x.id === id), b.live.w, b.live.h, root.dataset.theme === "dark");
    grid.draw();
  });
  const end = (e) => {
    const b = mine();
    if (from && b?.live) { const { x, y, w, h } = b.live, c = b.chart; b.live = null; if (x !== c.x || y !== c.y || w !== c.w || h !== c.h) act({ cmd: "chartSet", s: S(), id, set: { x, y, w, h } }); }
    // En táctil no hay puntero encima: el dato sale al tocar.
    else if (from && e && e.pointerType !== "mouse" && !from.moved) { el.focus({ preventScroll: true }); showTip(document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-tip]"), e, el); }
    from = null;
  };
  el.addEventListener("pointerup", end); el.addEventListener("lostpointercapture", () => { if (from) end(); });
  el.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse") showTip(null); });
  el.addEventListener("dblclick", (e) => { if (!e.target.closest(".tools")) edit(); });
  el.addEventListener("blur", () => showTip(null));
  el.addEventListener("wheel", (e) => { if (!e.ctrlKey) grid.scroll.scrollBy(e.deltaX, e.deltaY); }, { passive: true });
  el.addEventListener("keydown", (e) => {
    if (e.target !== el) return;
    const c = mine().chart, step = { ArrowUp: [0, -10], ArrowDown: [0, 10], ArrowLeft: [-10, 0], ArrowRight: [10, 0] }[e.key];
    if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); remove(); }
    if (e.key === "Enter") { e.preventDefault(); edit(); }
    if (e.key === "Escape") grid.focus();
    if (step) { e.preventDefault(); act({ cmd: "chartSet", s: S(), id, set: { x: Math.max(0, c.x + step[0]), y: Math.max(0, c.y + step[1]) } }); }
  });
  return el;
}
function showTip(m, e) {
  const t = $("#chart-tip");
  t.hidden = !m;
  if (!m) return;
  t.textContent = m.dataset.tip;
  t.style.left = `${Math.min(e.clientX + 14, innerWidth - t.offsetWidth - 8)}px`; t.style.top = `${Math.max(8, e.clientY - t.offsetHeight - 10)}px`;
}
function addChart(kind = "column") {
  const r = region(), x = Math.min(grid.cols.pos(Math.min(r[3], grid.meta.extent[1]) + 1) + 24, (grid.scroll.scrollLeft + Math.max(20, grid.scroll.clientWidth - 560)) / prefs.zoom), y = small.matches ? grid.rows.pos(Math.min(r[2], grid.meta.extent[0]) + 2) : Math.max(grid.scroll.scrollTop / prefs.zoom + 20, grid.rows.pos(r[0]));
  const out = act({ cmd: "chartAdd", s: S(), rect: sel()[0], kind, x: small.matches ? 8 : x, y });
  if (!out) return;
  if (small.matches) act({ cmd: "chartSet", s: S(), id: out.result, set: { w: 320, h: 250 }, join: true });
  boxes.get(`${current.id}/${S()}/${out.result}`)?.el.focus({ preventScroll: true });
}
const chartMenu = (at) => menu(at, panels.kinds.map(([k, name, i]) => ({ name, icon: i, run: () => addChart(k) })));

// ── Buscar y reemplazar ──────────────────────────────────────
let hits = [], hit = -1;
const find = $("#find"), fText = element("input", { className: "field", placeholder: "Buscar", autocomplete: "off", spellcheck: false }), fWith = element("input", { className: "field", placeholder: "Reemplazar por", autocomplete: "off", spellcheck: false }), fOut = element("output");
const flag = (t) => { const b = element("input", { type: "checkbox", onchange: () => search() }); return [b, element("label", {}, b, t)]; };
const [fCase, lCase] = flag("Mayúsculas"), [fWhole, lWhole] = flag("Celda completa"), [fAll, lAll] = flag("Todas las hojas");
find.append(element("div", { className: "cols" }, fText, fOut, button("Anterior", "ChevronUp", () => go(-1)), button("Siguiente", "ChevronDown", () => go(1)), button("Cerrar", "X", () => closeFind())),
  element("div", { className: "cols" }, fWith, element("button", { className: "btn", onclick: () => replace(false) }, "Uno"), element("button", { className: "btn", onclick: () => replace(true) }, "Todos")), element("div", { className: "cols" }, lCase, lWhole, lAll));
const question = () => ({ s: fAll.checked ? null : S(), find: fText.value, case: fCase.checked, whole: fWhole.checked });
function search(stay) {
  hits = fText.value ? q({ q: "find", ...question() }) : [];
  const [r, c] = grid.sel.a, i = hits.findIndex((h) => h[0] > S() || h[0] === S() && (h[1] > r || h[1] === r && h[2] >= c));
  hit = hits.length ? Math.max(0, i) : -1;
  if (stay) count(); else go(0);
}
const count = () => { fOut.textContent = !fText.value ? "" : hits.length ? `${(hit + 1).toLocaleString("es")} de ${hits.length.toLocaleString("es")}${hits.length === 5000 ? "+" : ""}` : "Nada"; };
function go(d) {
  if (d && fText.value) { const at = hits[hit]?.join(); hits = q({ q: "find", ...question() }); const i = hits.findIndex((h) => h.join() === at); if (i >= 0) hit = i; }
  if (hits.length) { hit = (hit + d + hits.length) % hits.length; const [s, r, c] = hits[hit]; if (s !== S()) goSheet(s); grid.select([r, c]); grid.setFound({ s, r, c }); } else grid.setFound(null);
  count();
}
function replace(all) {
  if (!hits.length) return;
  const at = hits[hit], out = act({ cmd: "replace", ...question(), with: fWith.value, ...(all ? {} : { s: at[0], at: at.slice(1) }) });
  if (!out) return;
  if (all) toast(out.result === 1 ? "Un cambio" : `${out.result.toLocaleString("es")} cambios`);
  search(all);
}
function openFind(withReplace) { if (grid.editing && !grid.commit()) return; find.hidden = false; (withReplace ? fWith : fText).focus(); fText.select(); if (fText.value) search(true); }
function closeFind() { find.hidden = true; grid.setFound(null); grid.focus(); }
fText.oninput = () => search();
find.onkeydown = (e) => { if (e.key === "Escape") { e.preventDefault(); closeFind(); } if (e.key === "Enter" && !e.target.closest("button")) { e.preventDefault(); if (e.target === fWith) replace(false); else go(e.shiftKey ? -1 : 1); } e.key === "Tab" && e.stopPropagation(); };

// ── Guardar ──────────────────────────────────────────────────
function showState(text, error = false) { ui.state.textContent = text; ui.state.classList.toggle("error", error); }
let saveTimer, saving = Promise.resolve(), saveCost = 0;
function saveNow() {
  clearTimeout(saveTimer);
  return (saving = saving.then(async () => {
    const doc = current;
    if (!doc?.dirty || doc.guarded) return;
    const edits = doc.edits, t0 = performance.now();
    try {
      const bytes = saveBook(doc.id);
      saveCost = performance.now() - t0;
      try { doc.modified = await store.write(doc.key, bytes, doc.modified); }
      catch (e) {
        if (e === "conflict") return await resolveConflict(doc, bytes);
        if (e !== "missing") throw e;
        const old = doc.key;
        doc.key = await store.create(doc.name, bytes);
        retab(old, doc.key);
        doc.modified = await store.modified(doc.key);
        await refresh();
        toast("El archivo ya no existía; se ha vuelto a crear");
      }
      if (doc.edits === edits) { doc.dirty = false; if (doc === current) showState("Guardado"); } else if (doc === current) { clearTimeout(saveTimer); saveTimer = setTimeout(saveNow, 700 + saveCost * 5); }
    } catch (e) {
      if (e instanceof Crash) return recover(e);
      showState("Sin guardar", true);
      failed("No se pudo guardar")(e);
    }
  }).catch(console.error));
}
// Otro programa cambió el archivo: se conservan las dos versiones.
async function resolveConflict(doc, bytes) {
  await store.create(`${doc.name} (tu versión)`, bytes);
  doc.dirty = false;
  await reload(doc);
  await refresh();
  toast("El archivo cambió fuera de Spreadsheet. Tu versión está en una copia");
}
/** El archivo tenía cosas que aquí no se conservan: no se guarda encima sin permiso. */
function showNotice() {
  const box = $("#notice"), doc = current;
  if (!doc?.guarded) return box.replaceChildren();
  if (box.firstChild) return;
  box.replaceChildren(element("p", {}, element("strong", {}, "Los cambios no se están guardando. "), `Este archivo tiene ${doc.lost.join(", ")} y Spreadsheet no sabe conservarlo.`),
    element("button", { className: "btn primary", onclick: () => saveCopy().catch(failed("No se pudo guardar")) }, "Guardar una copia"),
    element("button", { className: "btn", onclick: () => { doc.guarded = false; box.replaceChildren(); saveNow(); } }, "Guardar encima"));
}
async function saveCopy() {
  const doc = current, key = await store.create(`${doc.name} (editado)`, saveBook(doc.id));
  doc.dirty = false; doc.guarded = false; forget(doc.key);
  prefs.tabs = prefs.tabs.filter((k) => k !== doc.key);
  await refresh(); await load(key);
  toast("Los cambios están en una copia. El original sigue igual");
}
async function recover(e) {
  const doc = current;
  await e.ready;
  kept.clear(); current = null;
  for (const [, b] of boxes) b.el.remove();
  boxes.clear();
  if (doc) await load(doc.key).catch(failed("No se pudo recuperar el libro"));
  toast("El motor de cálculo ha fallado. Se ha recuperado lo último guardado");
}

// ── Documentos y pestañas ────────────────────────────────────
// Cada libro abierto conserva su historial de deshacer mientras siga en el motor.
const kept = new Map(), names = new Map();
let nextId = 1;
const forget = (key) => { const d = kept.get(key); if (d) { kept.delete(key); call({ op: "close", doc: d.id }); } };
function retab(from, to) {
  prefs.tabs = prefs.tabs.map((k) => k === from ? to : k);
  if (kept.has(from)) { kept.set(to, kept.get(from)); kept.delete(from); }
  if (prefs.last === from) prefs.last = to;
  save();
}
function drawTabs() {
  const box = $("#tabs");
  box.hidden = prefs.tabs.length < 2;
  box.replaceChildren(...prefs.tabs.map((key) => {
    const name = key === current?.key ? current.name : library.files.find((f) => f.key === key)?.name ?? names.get(key) ?? "Documento";
    const go = element("button", { title: name, onclick: () => open(key).catch(missingTab(key)) }, name);
    go.setAttribute("role", "tab"); go.setAttribute("aria-selected", key === current?.key);
    return element("div", { className: key === current?.key ? "tab on" : "tab", onauxclick: (e) => { if (e.button === 1) closeTab(key); } }, go, button(`Cerrar ${name}`, "X", () => closeTab(key)));
  }));
  box.querySelector(".on")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
const missingTab = (key) => (e) => { failed("No se pudo abrir")(e); prefs.tabs = prefs.tabs.filter((k) => k !== key); save(); drawTabs(); };
async function closeTab(key) {
  if (prefs.tabs.length < 2) return;
  const i = prefs.tabs.indexOf(key);
  if (key === current?.key) { await open(prefs.tabs[i + 1] ?? prefs.tabs[i - 1]).catch(failed("No se pudo abrir")); if (key === current?.key) return; }
  prefs.tabs = prefs.tabs.filter((k) => k !== key);
  forget(key); save(); drawTabs();
}
function nextTab(step) { const n = prefs.tabs.length; if (n > 1) open(prefs.tabs[(prefs.tabs.indexOf(current.key) + step + n) % n]).catch(failed("No se pudo abrir")); }

const settle = () => { if (grid.editing && !grid.commit()) grid.cancel(); };
async function load(key) {
  let doc = kept.get(key);
  if (doc && await store.modified(key) !== doc.modified) { forget(key); doc = null; }
  if (!doc) {
    const { bytes, modified, name } = await store.read(key);
    doc = { id: nextId++, key, name, modified, dirty: false, edits: 0, views: {} };
    doc.lost = openBook(doc.id, bytes).lost ?? [];
    doc.guarded = doc.lost.length > 0;
    kept.set(key, doc);
    // Los libros que llevan más tiempo sin usarse salen de la memoria.
    for (const [k, d] of kept) if (kept.size > 6 && d !== doc && d !== current) forget(k);
  } else { kept.delete(key); kept.set(key, doc); }
  if (current) current.views = grid.memory();
  current = doc;
  names.set(key, doc.name);
  if (!prefs.tabs.includes(key)) prefs.tabs.push(key);
  ui.name.value = doc.name;
  document.title = `${doc.name} – Spreadsheet`;
  const info = q({ q: "info" });
  $("#notice").replaceChildren();
  if (doc.dirty) showNotice();
  if (!find.hidden) closeFind();
  grid.setBook(info, info.active, { views: doc.views });
  drawSheets(); drawCharts(); showCell();
  showState(doc.dirty ? "Sin guardar" : "", doc.dirty);
  prefs.last = key; save();
  drawDocs(); grid.focus();
}
const reload = async (doc) => { const views = grid.memory(); forget(doc.key); await load(doc.key); current.views = views; grid.setBook(grid.info, Math.min(grid.sheet, grid.info.sheets.length - 1), { views }); drawSheets(); drawCharts(); showCell(); };
async function open(key) {
  if (current?.key === key) return closeDrawer();
  settle();
  await saveNow();
  if (current?.dirty) {
    if (!await confirm(current.guarded ? "Los cambios de este libro no se han guardado. ¿Abrir el otro y perderlos?" : "No se han podido guardar los últimos cambios. ¿Abrir el otro documento y perderlos?", "Descartar cambios")) return;
    const old = current; current = null; forget(old.key);
  }
  await load(key);
  closeDrawer();
}
/** Un archivo que no es un libro de la carpeta: se copia dentro. Los CSV se convierten. */
async function importFile({ name, bytes }) {
  const csv = !(bytes[0] === 0x50 && bytes[1] === 0x4b), title = name.replace(/\.[^.]*$/, "") || "Importado", id = nextId++;
  if (bytes[0] === 0xd0 && bytes[1] === 0xcf) throw Error("es un libro de Excel antiguo o con contraseña. Guárdalo como .xlsx y vuelve a abrirlo");
  if (csv && /\.xls/i.test(name)) throw Error("el archivo está vacío o dañado");
  if (csv && !/\.(csv|tsv|txt|tab)$/i.test(name) && bytes.subarray(0, 4000).includes(0)) throw Error("solo se pueden abrir archivos .xlsx, .csv y .tsv");
  try { openBook(id, bytes, csv, title); return await store.create(title, csv ? saveBook(id) : bytes); } finally { call({ op: "close", doc: id }); }
}
async function openExternal(list) {
  for (let x of list ?? []) {
    try {
      if (typeof x === "string" && !/\.xls[xm]$/i.test(x) && native) x = { name: x.split(/[\\/]/).pop(), bytes: (await store.read(x)).bytes };
      const key = typeof x === "string" ? x : await importFile(x);
      await refresh(); await open(key);
    } catch (e) { if (e instanceof Crash) return recover(e); failed("No se pudo abrir")(e); }
  }
  await refresh();
}
const blank = () => { const id = nextId++; call({ op: "new", doc: id }); try { return saveBook(id); } finally { call({ op: "close", doc: id }); } };
async function create() {
  // Si ya hay una hoja en blanco abierta, se usa esa.
  const empty = current && grid.info.sheets.length === 1 && !grid.meta.extent[0] && !current.dirty && new RegExp(`^${NEW}( \\d+)?$`).test(current.name);
  if (!empty) { const key = await store.create(NEW, blank()); await refresh(); await open(key); }
  closeDrawer(); grid.focus();
}
async function rename() {
  const name = ui.name.value.trim(), doc = current;
  if (!doc || !name || name === doc.name) { ui.name.value = doc?.name ?? ""; return; }
  await saveNow();
  try {
    const old = doc.key;
    doc.key = await store.rename(old, name);
    retab(old, doc.key);
    doc.name = ui.name.value = native ? doc.key.split(/[\\/]/).pop().replace(/\.[^.]*$/, "") : name;
    doc.modified = await store.modified(doc.key);
    names.set(doc.key, doc.name);
    document.title = `${doc.name} – Spreadsheet`;
    prefs.last = doc.key; save();
  } catch (e) { ui.name.value = doc.name; failed("No se pudo renombrar")(e); }
  refresh();
}
async function remove(file) {
  if (!await confirm(`¿Eliminar «${file.name}»? ${!native || mobile ? "Se borrará para siempre." : "Irá a la papelera."}`, "Eliminar")) return;
  const mine = current?.key === file.key;
  try {
    if (mine) { settle(); clearTimeout(saveTimer); await saving; }
    await store.remove(file.key);
    prefs.tabs = prefs.tabs.filter((k) => k !== file.key); save();
  } catch (e) { return failed("No se pudo eliminar")(e); }
  if (mine) current = null;
  forget(file.key);
  await refresh();
  if (mine) { const next = prefs.tabs.at(-1) ?? library.files[0]?.key ?? await store.create(NEW, blank()); await refresh(); await load(next); }
}
async function refresh() { library = await store.list(); drawDocs(); }
// Al volver a la ventana se recogen los cambios hechos con otros programas.
async function sync() {
  if (!current) return;
  await refresh();
  const doc = current;
  if (doc.dirty || grid.editing) return;
  const modified = await store.modified(doc.key).catch(() => null);
  if (modified !== null && doc === current && !doc.dirty && !grid.editing && modified !== doc.modified) await reload(doc);
  if (current && grid.info.volatile && !grid.editing) tick();
}
function drawDocs() {
  drawTabs();
  $("#library-name").textContent = library.name;
  const files = [...library.files];
  if (current && !files.some((f) => f.key === current.key)) files.unshift({ key: current.key, name: current.name, dir: "fuera de la carpeta", outside: true });
  $("#doc-list").replaceChildren(...files.map((f) => {
    const row = element("button", { className: "row", title: f.name, onclick: () => open(f.key).catch(failed("No se pudo abrir")) }, f.name);
    if (f.dir) row.append(element("small", {}, f.dir));
    row.setAttribute("aria-current", f.key === current?.key);
    return element("li", {}, row, f.outside ? null : button(`Eliminar ${f.name}`, "Trash2", () => remove(f)));
  }));
}

// ── Exportar e imprimir ──────────────────────────────────────
async function exportXlsx() { settle(); if (await store.exportFile(`${current.name}.xlsx`, saveBook(current.id))) toast("Copia guardada"); }
async function exportCsv() {
  settle();
  const many = grid.info.sheets.filter((x) => !x.hidden).length > 1;
  if (await store.exportFile(`${current.name}${many ? ` - ${grid.meta.name}` : ""}.csv`, new TextEncoder().encode(q({ q: "csv", s: S() })))) toast(many ? `Se ha exportado la hoja «${grid.meta.name}»` : "CSV exportado");
}
async function saveAs() {
  settle();
  const key = await store.saveAs(`${current.name}.xlsx`, saveBook(current.id));
  if (!key) return;
  current.dirty = false; forget(key);
  if (key === current.key) await load(key); else await openExternal([key]);
  toast("Guardado");
}
function print() {
  settle();
  if (!grid.meta.extent[0] && !grid.meta.charts.length) return toast("Esta hoja está vacía");
  const box = $("#print"), data = q({ q: "charts", s: S() });
  box.classList.toggle("lines", grid.meta.grid);
  box.innerHTML = (grid.meta.extent[0] ? q({ q: "table", s: S() }) : "") + grid.meta.charts.map((c) => drawChart(c, data.find((x) => x.id === c.id), c.w, c.h, false)).join("");
  // El papel siempre es claro. Las tablas anchas se encogen hasta caber.
  const theme = root.dataset.theme, wide = grid.cols.pos(grid.meta.extent[1]) ;
  root.dataset.theme = "light";
  const t = box.querySelector("table"); if (t) t.style.zoom = Math.max(0.35, Math.min(1, 700 / wide));
  window.print();
  root.dataset.theme = theme; box.replaceChildren();
}

// ── Versiones nuevas ─────────────────────────────────────────
const updateEvery = 6 * 60 * 60 * 1000;
let checkedAt = 0, ready = null; // Versión ya descargada, que se instala al cerrar.
function showUpdate(title, detail, action, run, dismissed) {
  const box = $("#update"), close = button("Cerrar aviso", "X", () => { dismissed?.(); box.replaceChildren(); });
  box.replaceChildren(element("p", {}, element("strong", {}, title), detail), element("button", { className: "primary", onclick: () => Promise.resolve().then(run).catch(failed("No se pudo actualizar")) }, action), close);
}
const saved = async () => { settle(); await saveNow(); if (current?.dirty) throw Error("hay cambios sin guardar"); };
// Devuelve false si este paquete no se actualiza solo (.deb, .rpm, móvil o web).
async function download(asked) {
  if (!store.updates || !prefs.updates) return false;
  try {
    const got = await store.updates.download();
    if (!got) { if (asked) toast(`Tienes la última versión (${version})`); return true; }
    if (!prefs.updates) { store.updates.discard(); return true; } // Se desactivó mientras descargaba.
    if (asked) toast(`Spreadsheet ${got} está lista: se instalará al cerrar`);
    if (got !== ready) showUpdate(`Spreadsheet ${got} está lista`, "Se instalará sola al cerrar la app.", "Reiniciar ahora", async () => { await saved(); await store.updates.restart(); });
    ready = got;
    return true;
  } catch (e) { console.info("Sin actualización automática:", e); return false; }
}
async function checkUpdates(asked = false) {
  if (!asked && (!prefs.updates || Date.now() - checkedAt < updateEvery)) return;
  checkedAt = Date.now();
  try {
    if (await download(asked)) return;
    const found = await findUpdate();
    if (!found) { if (asked) toast(`Tienes la última versión (${version})`); return; }
    if (!asked && found === prefs.skipped) return;
    const skip = () => { prefs.skipped = found; save(); };
    if (native) showUpdate("Hay una versión nueva de Spreadsheet", `Tienes la ${version} y ya está la ${found}.`, "Descargar", () => store.openLink(downloads), skip);
    else showUpdate("Hay una versión nueva de Spreadsheet", `Recarga para usar la ${found}. Tus documentos se conservan.`, "Recargar", async () => { await saved(); location.reload(); }, skip);
  } catch (e) { if (asked) failed("No se pudo comprobar")(e); }
}
function toggleUpdates() {
  prefs.updates = !prefs.updates; save();
  toast(prefs.updates ? "Spreadsheet se mantendrá al día" : "Spreadsheet ya no buscará versiones nuevas");
  if (prefs.updates) { checkedAt = 0; return checkUpdates(); }
  ready = null; $("#update").replaceChildren();
  return store.updates?.discard();
}

// ── Comandos y paleta ────────────────────────────────────────
const cmd = (name, ico, run, key) => ({ name, icon: ico, run, key });
const bar = () => small.matches ? $("#formatbar") : $("#toolbar");
const insertFunction = () => panels.functionList((name) => { if (grid.editing) { const f = grid.editing.field; f.focus(); f.setRangeText(`${f.value ? "" : "="}${name}(`, f.selectionStart, f.selectionEnd, "end"); grid.changed(); } else grid.start("enter", `=${name}(`); });
const commands = [
  cmd("Nueva hoja de cálculo", "Plus", create, native ? "Mod+N" : "Mod+Alt+N"),
  cmd(native && !mobile ? "Abrir archivo…" : "Importar archivo…", "FolderOpen", async () => openExternal(await store.open()), "Mod+O"),
  ...(native && !mobile ? [cmd("Guardar como…", "SaveAll", saveAs, "Mod+Shift+S"), cmd("Cambiar carpeta de documentos…", "FolderOpen", async () => { if (await store.pickFolder()) refresh(); })] : []),
  cmd("Deshacer", "Undo2", () => history("undo"), "Mod+Z"), cmd("Rehacer", "Redo2", () => history("redo"), "Mod+Y"),
  cmd("Buscar", "TextSearch", () => openFind(false), "Mod+F"), cmd("Reemplazar", "Replace", () => openFind(true), "Mod+H"),
  cmd("Autosuma", "Sigma", autosum, "Alt+="), cmd("Insertar función…", "SquareFunction", insertFunction, "Shift+F3"),
  ...panels.kinds.map(([k, n, i]) => cmd(`Gráfico: ${n.toLowerCase()}`, i, () => addChart(k))),
  cmd("Ordenar de menor a mayor", "ArrowDownAZ", () => quickSort(false)), cmd("Ordenar de mayor a menor", "ArrowDownZA", () => quickSort(true)), cmd("Ordenar por varias columnas…", "ListFilter", panels.chooseSort),
  cmd("Poner o quitar filtro", "Funnel", toggleFilter, "Mod+Shift+L"),
  cmd("Formato condicional…", "Highlighter", panels.rules), cmd("Lista desplegable…", "ListChecks", panels.validation), cmd("Nombres…", "Tag", panels.nameList),
  cmd("Negrita", "Bold", () => toggle("bold"), "Mod+B"), cmd("Cursiva", "Italic", () => toggle("italic"), "Mod+I"), cmd("Subrayado", "Underline", () => toggle("underline"), "Mod+U"), cmd("Tachado", "Strikethrough", () => toggle("strike"), "Mod+5"),
  cmd("Formato personalizado de número…", "Hash", panels.customFormat, "Mod+1"), cmd("Ajustar el texto a la celda", "WrapText", () => toggle("wrap")), cmd("Combinar o separar celdas", "TableCellsMerge", merge), cmd("Copiar formato", "Paintbrush", paintFormat), cmd("Borrar formato", "RemoveFormatting", () => clear("format")),
  cmd("Pegar solo los valores", "ClipboardPaste", () => copied ? paste("values") : toast("Copia algo antes"), "Mod+Shift+V"),
  cmd("Insertar filas", "Plus", () => insert(true)), cmd("Insertar columnas", "Plus", () => insert(false)), cmd("Eliminar filas", "Trash2", () => removeLines(true)), cmd("Eliminar columnas", "Trash2", () => removeLines(false)),
  cmd("Ajustar columnas al contenido", "MoveHorizontal", () => { const r = sel()[0]; autofit(Array.from({ length: Math.min(r[3], Math.max(0, grid.meta.extent[1] - 1)) - r[1] + 1 || 1 }, (_, i) => r[1] + i)); }),
  cmd("Inmovilizar filas y columnas hasta la celda", "Snowflake", freezeHere), cmd("Dejar de inmovilizar", "Snowflake", () => freeze(0, 0)), cmd("Mostrar u ocultar la cuadrícula", "Grid3x3", () => act({ cmd: "grid", s: S(), on: !grid.meta.grid })),
  cmd("Insertar la fecha de hoy", "Calculator", () => stamp(false), "Mod+;"), cmd("Insertar la hora", "Calculator", () => stamp(true), "Mod+Shift+;"), cmd("Volver a calcular", "Calculator", tick, "F9"),
  cmd("Añadir hoja", "Sheet", addSheet, "Shift+F11"), cmd("Cambiar nombre de la hoja", "Pencil", () => renameSheet(S())), cmd("Duplicar hoja", "Copy", () => act({ cmd: "sheetCopy", s: S() })),
  cmd("Cerrar pestaña", "X", () => closeTab(current.key), native ? "Mod+W" : ""),
  cmd("Mostrar u ocultar documentos", "PanelLeft", toggleSidebar, "Mod+\\"), cmd("Mostrar u ocultar herramientas", "PanelTop", toggleToolbar),
  cmd("Ampliar", "ZoomIn", () => setZoom(prefs.zoom + 0.1), "Mod++"), cmd("Reducir", "ZoomIn", () => setZoom(prefs.zoom - 0.1), "Mod+-"), cmd("Tamaño normal", "ZoomIn", () => setZoom(1), "Mod+0"),
  cmd("Tema claro", "SunMoon", () => setTheme("light")), cmd("Tema oscuro", "SunMoon", () => setTheme("dark")), cmd("Tema del sistema", "SunMoon", () => setTheme("auto")),
  cmd("Guardar una copia .xlsx", "FileSpreadsheet", exportXlsx), cmd("Exportar la hoja como CSV", "FileText", exportCsv),
  ...(mobile ? [] : [cmd("Imprimir o guardar como PDF", "Printer", print, "Mod+P")]),
  cmd("Código fuente y licencia", "ExternalLink", () => store.openLink("https://github.com/Nebula-Syst/nebula-office-spreadsheet")),
  cmd("Buscar actualizaciones", "Download", () => checkUpdates(true)), cmd("Activar o desactivar actualizaciones", "Download", toggleUpdates),
].map((c) => ({ ...c, run: () => Promise.resolve().then(c.run).catch(failed("No se pudo completar")) }));
const run = (name) => commands.find((c) => c.name === name).run();

const fold = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
const palette = $("#palette"), input = $("#palette-input"), results = $("#palette-list");
let items = [], selected = 0;
function openPalette() { if (palette.open) return palette.close(); if (grid.editing && !grid.commit()) return; closeMenu(); input.value = ""; filter(); palette.showModal(); input.focus(); }
function filter() {
  const w = fold(input.value.trim()).split(/\s+/).filter(Boolean), cell = /^\$?[a-z]{1,3}\$?\d+(:\$?[a-z]{1,3}\$?\d+)?$/i.test(input.value.trim());
  const all = [
    ...library.files.map((f) => ({ name: f.name, icon: "FileSpreadsheet", note: f.dir || "Documento", run: () => open(f.key).catch(failed("No se pudo abrir")), doc: true })),
    ...grid.info.sheets.map((m, i) => ({ name: m.name, icon: "Sheet", note: "Hoja", hide: m.hidden || i === S(), run: () => goSheet(i), sheet: true })).filter((x) => !x.hide),
    ...commands.map((c) => ({ ...c, note: keyLabel(c.key) })),
  ];
  items = w.length ? all.filter((i) => w.every((x) => fold(i.name).includes(x))).slice(0, 60) : [...all.filter((i) => i.doc).slice(0, 4), ...all.filter((i) => !i.doc && !i.sheet)];
  const whole = fold(input.value.trim());
  if (w.length) items.sort((a, b) => fold(b.name).includes(whole) - fold(a.name).includes(whole));
  if (cell) items.unshift({ name: `Ir a ${input.value.trim().toUpperCase()}`, icon: "ArrowRight", note: "", run: () => goTo(input.value) });
  results.replaceChildren(...(items.length ? items.map((it, i) => { const li = element("li", { id: `opt-${i}`, onclick: () => choose(i), onpointermove: () => i !== selected && pick(i) }, icon(it.icon), element("span", {}, it.name), element("small", {}, it.note)); li.setAttribute("role", "option"); return li; }) : [element("li", { className: "empty" }, "Sin resultados")]));
  pick(0);
}
function pick(i) {
  selected = i;
  [...results.children].forEach((li, n) => li.setAttribute("aria-selected", items.length > 0 && n === i));
  input.setAttribute("aria-activedescendant", items.length ? `opt-${i}` : "");
  results.children[i]?.scrollIntoView({ block: "nearest" });
}
function choose(i) { const it = items[i]; if (!it) return; palette.close(); it.run(); }
input.addEventListener("input", filter);
input.addEventListener("keydown", (e) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step && items.length) { e.preventDefault(); pick((selected + step + items.length) % items.length); }
  if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); choose(selected); }
});
palette.addEventListener("click", (e) => { if (e.target === palette) palette.close(); });
palette.addEventListener("close", () => { if (!document.querySelector("dialog[open]")) grid.focus(); });

addEventListener("keydown", (e) => {
  if (!current || e.isComposing) return;
  const mod = isMac ? e.metaKey : e.ctrlKey, k = e.key.toLowerCase(), go = (fn) => { e.preventDefault(); e.stopPropagation(); fn(); };
  if (k === "k" && mod && !e.shiftKey && !e.altKey) return go(openPalette);
  if (document.querySelector("dialog[open]")) return;
  // Siempre, aunque se esté escribiendo en otro sitio.
  if (mod && !e.altKey) {
    if (k === "tab") return go(() => nextTab(e.shiftKey ? -1 : 1));
    if (k === "s") return go(() => e.shiftKey ? run(native && !mobile ? "Guardar como…" : "Guardar una copia .xlsx") : (async () => { settle(); await saveNow(); if (current && !current.dirty) showState("Guardado"); })());
    if (!e.shiftKey && k === "o") return go(() => commands[1].run());
    if (!e.shiftKey && k === "w" && native) return go(() => closeTab(current.key));
    if (!e.shiftKey && k === "f") return go(() => openFind(false));
    if (!e.shiftKey && k === "h") return go(() => openFind(true));
    if (!e.shiftKey && k === "p" && !mobile) return go(print);
    if (k === "\\") return go(toggleSidebar);
    if (k === "+" || k === "=" && !e.shiftKey) return go(() => setZoom(prefs.zoom + 0.1));
    if (k === "-") return go(() => setZoom(prefs.zoom - 0.1));
    if (k === "0") return go(() => setZoom(1));
  }
  if (mod && k === "n" && (native || e.altKey) && !e.shiftKey) return go(() => run("Nueva hoja de cálculo"));
  if (k === "f3" && e.shiftKey) return go(insertFunction);
  // Lo demás, solo con la cuadrícula activa.
  const typing = e.target.matches?.("input, textarea, select") && e.target !== ui.cell;
  if (typing || grid.editing) return;
  if (k === "f9") return go(tick);
  if (k === "f11" && e.shiftKey) return go(addSheet);
  if (e.altKey && !mod && k === "=") return go(autosum);
  if (e.altKey && !mod && k === "arrowdown" && cellInfo?.list) return go(() => { grid.start("edit"); suggest(grid.editing, grid.editing.field); });
  if (!mod || e.altKey) return;
  if (e.shiftKey) {
    if (k === "z") return go(() => history("redo"));
    if (k === "l") return go(toggleFilter);
    if (k === "v") { onlyValues = true; setTimeout(() => { onlyValues = false; }, 500); return; }
    if (k === ";" || k === ":") return go(() => stamp(true));
    return;
  }
  if (k === ";" || e.key === ",") return go(() => stamp(false));
  const keys = { z: () => history("undo"), y: () => history("redo"), b: () => toggle("bold"), i: () => toggle("italic"), u: () => toggle("underline"), 5: () => toggle("strike"), 1: panels.customFormat };
  if (keys[k]) return go(keys[k]);
}, true);

// ── Conexión de la interfaz ──────────────────────────────────
for (const b of document.querySelectorAll("[data-icon]")) { b.append(icon(b.dataset.icon)); if (b.ariaLabel) b.title ||= b.ariaLabel; }
const tool = (name, ico, fn, data = {}, key) => {
  const b = button(key ? `${name} (${keyLabel(key)})` : name, ico, (e) => Promise.resolve().then(() => fn(b, e)).catch(failed("No se pudo completar")));
  b.ariaLabel = name; Object.assign(b.dataset, data);
  if (data.ink) b.classList.add("ink");
  // El foco se queda en la hoja para poder seguir escribiendo.
  b.onpointerdown = (e) => { if (grid.editing && !grid.commit()) e.preventDefault(); if (e.pointerType === "mouse") e.preventDefault(); };
  return b;
};
const wide = (id, label, cls, fn) => { const b = element("button", { className: `wide ${cls}`, title: label, ariaLabel: label, type: "button", onclick: () => fn(b) }, element("span", { id }), icon("ChevronDown")); b.onpointerdown = (e) => { if (grid.editing) grid.commit(); e.preventDefault(); }; return b; };
const rule = () => element("i");
const num = (code) => style({ num: now().num === code ? "" : code });
const tools = () => ({
  undo: tool("Deshacer", "Undo2", () => history("undo"), {}, "Mod+Z"), redo: tool("Rehacer", "Redo2", () => history("redo"), {}, "Mod+Y"),
  paint: tool("Copiar formato", "Paintbrush", paintFormat, { on: "paint" }), euro: tool("Euros", "Euro", () => num(FORMATS[3][0])), pct: tool("Porcentaje", "Percent", () => num("0%")),
  less: tool("Menos decimales", "DecimalsArrowLeft", () => act({ cmd: "decimals", s: S(), rects: sel(), up: false })), more: tool("Más decimales", "DecimalsArrowRight", () => act({ cmd: "decimals", s: S(), rects: sel(), up: true })),
  bold: tool("Negrita", "Bold", () => toggle("bold"), { on: "bold" }, "Mod+B"), italic: tool("Cursiva", "Italic", () => toggle("italic"), { on: "italic" }, "Mod+I"), under: tool("Subrayado", "Underline", () => toggle("underline"), { on: "underline" }, "Mod+U"), strike: tool("Tachado", "Strikethrough", () => toggle("strike"), { on: "strike" }, "Mod+5"),
  color: tool("Color del texto", "Baseline", (b) => inkMenu(b, "color"), { ink: "color" }), fill: tool("Color de fondo", "PaintBucket", (b) => inkMenu(b, "fill"), { ink: "fill" }), border: tool("Bordes", "Grid2x2", borderMenu), merge: tool("Combinar celdas", "TableCellsMerge", merge, { on: "merge" }),
  left: tool("Alinear a la izquierda", "AlignLeft", () => style({ align: now().align === "left" ? "" : "left" }), { on: "align:left" }), center: tool("Centrar", "AlignCenter", () => style({ align: now().align === "center" ? "" : "center" }), { on: "align:center" }), right: tool("Alinear a la derecha", "AlignRight", () => style({ align: now().align === "right" ? "" : "right" }), { on: "align:right" }), align: tool("Más alineación", "AlignVerticalJustifyEnd", alignMenu), wrap: tool("Ajustar el texto", "WrapText", () => toggle("wrap"), { on: "wrap" }),
  sum: tool("Autosuma", "Sigma", autosum, {}, "Alt+="), filter: tool("Filtro", "Funnel", toggleFilter, { on: "filter" }, "Mod+Shift+L"), sort: tool("Ordenar", "ArrowDownAZ", panels.chooseSort), chart: tool("Gráfico", "ChartColumn", chartMenu), rules: tool("Formato condicional", "Highlighter", panels.rules), freeze: tool("Inmovilizar", "Snowflake", freezeMenu),
  find: tool("Buscar y reemplazar", "TextSearch", () => openFind(false), {}, "Mod+F"), format: tool("Formato de número", "Hash", panels.formatMenu), dots: tool("Todos los comandos", "Ellipsis", openPalette),
});
{
  const t = tools();
  $("#toolbar").append(t.undo, t.redo, t.paint, rule(), wide("num-name", "Formato de número", "num", panels.formatMenu), t.euro, t.pct, t.less, t.more, rule(), wide("size-name", "Tamaño y tipo de letra", "", fontMenu), t.bold, t.italic, t.under, t.strike, t.color, t.fill, t.border, rule(), t.left, t.center, t.right, t.align, t.wrap, t.merge, rule(), t.sum, t.chart, t.filter, t.sort, t.rules, t.freeze, t.find);
  const m = tools();
  $("#formatbar").append(m.undo, m.redo, m.sum, m.bold, m.fill, m.color, m.format, m.align, m.border, m.chart, m.filter, m.dots);
}
$("#toolbar").addEventListener("wheel", (e) => { if (!e.deltaX) e.currentTarget.scrollLeft += e.deltaY; }, { passive: true });
$("#btn-sidebar").onclick = toggleSidebar;
$("#scrim").onclick = closeDrawer;
$("#btn-palette").onclick = openPalette;
$("#btn-new").onclick = () => run("Nueva hoja de cálculo");
$("#btn-open").onclick = () => commands[1].run();
$("#btn-theme").onclick = () => setTheme(root.dataset.theme === "dark" ? "light" : "dark");
$("#btn-sheet").onclick = () => { if (!grid.editing || grid.commit()) addSheet(); };
$("#btn-sheets").onclick = (e) => sheetList(e.currentTarget);
$("#btn-zoom").onclick = (e) => menu(e.currentTarget, [0.5, 0.7, 0.8, 0.9, 1, 1.2, 1.5, 2, 3].map((z) => ({ name: `${Math.round(z * 100)} %`, on: z === prefs.zoom, run: () => setZoom(z) })), { back: focusGrid });
for (const [id, fn] of [["#btn-ok", () => grid.commit()], ["#btn-cancel", () => grid.cancel()], ["#btn-fx", insertFunction]]) { $(id).onpointerdown = (e) => e.preventDefault(); $(id).onclick = fn; }
ui.where.addEventListener("focus", () => ui.where.select());
ui.where.addEventListener("keydown", (e) => { if (e.key === "Enter") { const t = ui.where.value; ui.where.blur(); try { goTo(t); } catch (x) { toast(x.message); } showCell(); grid.focus(); } if (e.key === "Escape") { ui.where.blur(); showCell(); grid.focus(); } });
ui.where.addEventListener("blur", () => { ui.where.value = where(); });
ui.name.addEventListener("change", rename);
ui.name.addEventListener("keydown", (e) => { if (e.key === "Escape") ui.name.value = current.name; if (e.key === "Enter" || e.key === "Escape") { ui.name.blur(); grid.focus(); } });

systemDark.addEventListener("change", applyTheme);
small.addEventListener("change", () => setSidebar(small.matches ? "closed" : prefs.sidebar));
addEventListener("focus", () => sync().catch(console.error));
document.addEventListener("visibilitychange", () => { if (document.hidden) { if (grid.editing && mobile) settle(); saveNow(); } else checkUpdates(); });
// Los márgenes de las barras y del teclado de Android; si la página ya ha encogido
// por el teclado, no se cuenta dos veces.
function screenMargins() {
  const [top, right, bottom, left, keyboard] = NebulaScreen.margins().split(",").map(Number);
  const covered = keyboard - (innerHeight - visualViewport.height);
  for (const [k, v] of Object.entries({ top, right, bottom: Math.max(keyboard > bottom && covered < bottom ? 0 : bottom, covered), left })) root.style.setProperty(`--in-${k}`, `${v}px`);
}
if (window.NebulaScreen) { screenMargins(); addEventListener("nebula-screen", screenMargins); visualViewport.addEventListener("resize", screenMargins); }
// Con el teclado del móvil abierto, la app ocupa solo el espacio visible.
visualViewport?.addEventListener("resize", () => {
  if (!small.matches) return root.style.removeProperty("--vh");
  root.style.setProperty("--vh", `${visualViewport.height}px`);
  scrollTo(0, 0);
});
if (!native) {
  addEventListener("dragover", (e) => { if (e.dataTransfer.types.includes("Files")) e.preventDefault(); });
  addEventListener("drop", async (e) => { const files = [...e.dataTransfer.files]; if (!files.length) return; e.preventDefault(); openExternal(await Promise.all(files.map(fromFile))); });
  addEventListener("beforeunload", (e) => { if (grid.editing || current?.dirty) { saveNow(); e.preventDefault(); } });
}
if (store.window) {
  const win = store.window;
  $(".window").hidden = false;
  for (const b of document.querySelectorAll("[data-win]")) b.onclick = () => win[b.dataset.win]();
  win.onCloseRequested(async (e) => {
    settle(); await saveNow();
    if (current?.dirty && !await confirm(current.guarded ? "Los cambios de este libro no se han guardado. ¿Salir y perderlos?" : "No se han podido guardar los últimos cambios. ¿Salir y perderlos?", "Salir sin guardar")) return e.preventDefault();
    if (ready) { e.preventDefault(); await store.updates.finish(); }
  });
}

// ── Arranque ─────────────────────────────────────────────────
applyTheme();
root.dataset.toolbar = prefs.toolbar;
root.dataset.editing = "off";
root.dataset.sidebar = small.matches ? "closed" : prefs.sidebar;
setZoom(prefs.zoom);
try {
  await init();
  functions = call({ op: "functions" });
  panels.functions = () => functions;
  await refresh();
  const wanted = await store.initial() ?? prefs.last;
  if (!library.files.length && !wanted) {
    const id = nextId++;
    call({ op: "new", doc: id }); call({ doc: id, ...welcome() });
    await store.create("Presupuesto de ejemplo", saveBook(id)); call({ op: "close", doc: id });
    await refresh();
  }
  const isBook = !native || /\.xls[xm]$/i.test(wanted ?? "");
  try { if (!wanted || !isBook) throw 0; await load(wanted); }
  catch (e) {
    if (e) failed("No se pudo abrir")(e);
    prefs.tabs = prefs.tabs.filter((k) => k !== wanted);
    let done = false;
    for (const f of library.files.slice(0, 5)) try { await load(f.key); done = true; break; } catch (x) { console.error(x); }
    if (!done) { const key = await store.create(NEW, blank()); await refresh(); await load(key); }
    if (wanted && !isBook) await openExternal([wanted]);
  }
  store.onOpen(openExternal);
} catch (e) { failed("Spreadsheet no pudo arrancar")(e); }
document.fonts.ready.then(() => { applyTheme(); });
store.show?.(root.dataset.theme === "dark")?.catch(console.error);
if (!native && "serviceWorker" in navigator && isSecureContext) navigator.serviceWorker.register("sw.js").catch(console.error);
checkUpdates();
setInterval(() => checkUpdates(), updateEvery + 1000);
