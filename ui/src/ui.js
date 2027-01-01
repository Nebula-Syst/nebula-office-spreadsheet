// Piezas comunes: avisos, menús y ventanas.
import { icon } from "./icons.js";

export const $ = (s) => document.querySelector(s);
export const root = document.documentElement;
export const small = matchMedia("(max-width: 760px)");
export const isMac = /Mac|iPhone|iPad/.test(navigator.platform);
export const element = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children.filter((c) => c != null)); return e; };
export const button = (name, ico, onclick) => element("button", { className: "icon", type: "button", ariaLabel: name, title: name, onclick }, icon(ico));
export const keyLabel = (k = "") => small.matches ? "" : k.replace("Mod", isMac ? "⌘" : "Ctrl").replace("Shift", isMac ? "⇧" : "Mayús").replace("Alt", isMac ? "⌥" : "Alt");

let toastTimer;
export function toast(text) {
  const t = $("#toast");
  t.textContent = text; t.classList.add("show");
  // Dentro de una ventana, el aviso tiene que quedar por encima.
  const top = [...document.querySelectorAll("dialog[open]")].at(-1);
  (top ?? document.body).append(t);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove("show"), Math.max(3200, text.length * 60));
}
export const failed = (what) => (e) => { console.error(e); toast(`${what}: ${e?.message ?? e}`); };
export function confirm(text, action) {
  const d = $("#confirm");
  d.querySelector("p").textContent = text;
  d.querySelector(".danger").textContent = action;
  d.returnValue = "no";
  d.showModal();
  return new Promise((ok) => d.addEventListener("close", () => ok(d.returnValue === "yes"), { once: true }));
}

// ── Menús ────────────────────────────────────────────────────
let open_ = null;
export function closeMenu(focus) { if (!open_) return; const m = open_; open_ = null; m.box.remove(); if (focus) m.back?.(); m.onclose?.(); }
/** Abre un menú. `at` es un elemento o `[x, y]`; `body`, una lista de opciones o un elemento. */
export function menu(at, body, { back, onclose } = {}) {
  const same = open_ && at instanceof Element && open_.at === at;
  closeMenu();
  if (same) return null;
  const box = element("div", { className: "menu", role: Array.isArray(body) ? "menu" : "dialog" });
  if (Array.isArray(body) && body.some((x) => x?.icon)) box.classList.add("icons");
  if (Array.isArray(body)) for (const it of body) {
    if (!it) continue;
    if (it === "|") { if (box.lastChild && box.lastChild.tagName !== "HR") box.append(element("hr")); continue; }
    const b = element("button", { className: `item${it.on ? " on" : ""}`, type: "button", disabled: !!it.off, onclick: () => { closeMenu(true); it.run(); } }, it.icon ? icon(it.icon) : null, element("span", {}, it.name), it.note ? element("small", {}, it.note) : null);
    b.setAttribute("role", "menuitem");
    box.append(b);
  } else box.append(body);
  document.body.append(box);
  const r = at instanceof Element ? at.getBoundingClientRect() : { left: at[0], right: at[0], top: at[1], bottom: at[1] }, w = box.offsetWidth, h = box.offsetHeight, H = visualViewport?.height ?? innerHeight;
  box.style.left = `${Math.max(8, Math.min(r.left, innerWidth - w - 8))}px`;
  box.style.top = `${r.bottom + 4 + h < H - 8 ? r.bottom + 4 : r.top - h - 4 > 8 ? r.top - h - 4 : Math.max(8, H - h - 8)}px`;
  open_ = { box, at, back, onclose };
  if (!small.matches) box.querySelector("input:not([type=checkbox]):not([type=color]), .item:not(:disabled)")?.focus();
  box.addEventListener("keydown", (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step && !e.target.matches("input:not([type=checkbox])")) { const all = [...box.querySelectorAll(".item:not(:disabled), input[type=checkbox]")]; e.preventDefault(); all[(all.indexOf(document.activeElement) + step + all.length) % all.length]?.focus(); }
    if (e.key === "Escape" || e.key === "Tab" && Array.isArray(body)) { e.preventDefault(); closeMenu(true); }
    e.stopPropagation();
  });
  return box;
}
addEventListener("pointerdown", (e) => { if (open_ && !open_.box.contains(e.target) && !(open_.at instanceof Element && open_.at.contains(e.target))) closeMenu(); }, true);
addEventListener("blur", () => closeMenu());
addEventListener("resize", () => { if (!small.matches) closeMenu(); });

const COLORS = ["#ffffff", "#f1f3f5", "#d5dade", "#aab3b9", "#7b868d", "#535d63", "#30383d", "#161c20", "#000000", "#0f9bb5",
  "#fde2df", "#fdebd8", "#fdf5cf", "#e0f3e3", "#d6f1f6", "#dbe8fd", "#e6e0fb", "#fbe0ec", "#f2e6dc", "#e3eaf0",
  "#f6a59d", "#f8bf86", "#f5dc6e", "#96d6a2", "#83d2e2", "#93bbf8", "#b7a5f3", "#f29cc1", "#cfae92", "#a9bccb",
  "#dc3c3d", "#e87722", "#d9a300", "#1f9d45", "#0a7a96", "#2370cd", "#6a4ce2", "#d23f77", "#8a5a34", "#4b6579",
  "#8f1d1c", "#94470c", "#7a5c00", "#10602a", "#0b4a5c", "#143f7a", "#3c2699", "#841f48", "#54351d", "#273845"];
export function colorMenu(at, now, none, pick, back) {
  const run = (c) => { closeMenu(true); pick(c); };
  const custom = element("input", { type: "color", value: /^#[0-9a-f]{6}$/i.test(now) ? now : "#0f9bb5", ariaLabel: "Otro color" });
  custom.onchange = () => run(custom.value);
  const box = element("div", {}, element("button", { className: "item", type: "button", onclick: () => run("") }, element("span", {}, none)),
    element("div", { className: "swatches" }, ...COLORS.map((c) => { const b = element("button", { type: "button", title: c, ariaLabel: c, onclick: () => run(c) }); b.style.background = c; return b; })),
    element("label", { className: "item" }, custom, element("span", {}, "Otro color…")));
  box.lastChild.style.cssText = "display:flex;align-items:center;gap:8px;padding:2px 8px";
  menu(at, box, { back });
}

// ── Ventanas ─────────────────────────────────────────────────
/** Ventana con un título, contenido y botones. `ok` puede lanzar un error: se enseña y no se cierra. */
export function panel(title, content, { action = "Aceptar", ok, back, extra } = {}) {
  const error = element("p", { className: "error", role: "alert" }), d = element("dialog", { className: "panel" });
  const close = () => { d.close(); d.remove(); back?.(); };
  const body = element("div", { className: "content" }, ...[content].flat(), error);
  const form = element("form", { method: "dialog", onsubmit: (e) => { e.preventDefault(); error.textContent = ""; try { if (ok?.() !== false) close(); } catch (x) { error.textContent = x.message ?? x; } } });
  form.append(element("header", {}, element("h2", {}, title), button("Cerrar", "X", close)), body, element("footer", {}, extra ?? null, ok ? element("button", { className: "btn", type: "button", onclick: close }, "Cancelar") : null, element("button", { className: "btn primary" }, ok ? action : "Listo")));
  d.append(form);
  d.addEventListener("cancel", (e) => { e.preventDefault(); close(); });
  d.addEventListener("keydown", (e) => { if (e.key !== "Escape") e.stopPropagation(); });
  document.body.append(d);
  d.showModal();
  (body.querySelector("[autofocus]") ?? body.querySelector("input, select"))?.focus();
  return { close, body, error, dialog: d };
}
export const field = (label, input) => element("label", { className: "line" }, element("span", {}, label), input);
export const text = (value = "", placeholder = "", more = {}) => element("input", { className: "field", value, placeholder, autocomplete: "off", spellcheck: false, ...more });
export const select = (options, value, onchange) => { const s = element("select", { className: "field", onchange: () => onchange?.(s.value) }, ...options.map(([v, n]) => element("option", { value: v }, n))); s.value = value; return s; };
export const check = (label, checked) => { const box = element("input", { type: "checkbox", checked }); const l = element("label", { className: "check" }, box, label); l.box = box; return l; };
export const ask = (title, label, value, ok, back) => { const i = text(value); const p = panel(title, field(label, i), { ok: () => ok(i.value), back }); i.select(); return p; };
