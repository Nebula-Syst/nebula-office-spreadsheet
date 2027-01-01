// Ventanas de la hoja: ordenar, reglas de color, listas, nombres, gráficos, formatos y filtro.
import { icon } from "./icons.js";
import { element, button, panel, field, text, select, check, menu, closeMenu, colorMenu } from "./ui.js";
import { colName, rectName } from "./grid.js";

const KINDS = [["column", "Columnas", "ChartColumn"], ["bar", "Barras", "ChartBar"], ["line", "Líneas", "ChartLine"], ["area", "Áreas", "ChartArea"], ["pie", "Circular", "ChartPie"], ["doughnut", "Anillo", "Donut"], ["scatter", "Dispersión", "ChartScatter"]];
export const FORMATS = [["", "General"], ["#,##0.00", "Número"], ["#,##0", "Entero"], ['#,##0.00\\ "€"', "Euros"], ['"$"#,##0.00', "Dólares"], ["0%", "Porcentaje"], ["0.00E+00", "Científico"], ["# ?/?", "Fracción"], ["dd/mm/yyyy", "Fecha"], ['d" de "mmmm" de "yyyy', "Fecha larga"], ["hh:mm", "Hora"], ["dd/mm/yyyy\\ hh:mm", "Fecha y hora"], ["[h]:mm", "Duración"], ["@", "Texto"]];
const LOOKS = [["Rojo", { fill: "#fde2df", color: "#8f1d1c" }], ["Ámbar", { fill: "#fdf0c4", color: "#7a5c00" }], ["Verde", { fill: "#d9f2dd", color: "#10602a" }], ["Azul", { fill: "#d6f1f6", color: "#0b4a5c" }], ["Texto rojo", { color: "#dc3c3d" }], ["Negrita", { bold: true }]];

export function createPanels({ q, act, must, grid, focus }) {
  const s = () => grid.sheet, meta = () => grid.meta;
  /** De «A1:C9, E1» a rangos, y al revés. */
  const ranges = (t) => {
    const out = q({ q: "refs", s: s(), text: `=${t.replace(/[;\n]/g, ",").split(",").map((x) => x.trim()).filter(Boolean).join("+")}` }).map((x) => x.rect);
    if (!out.length) throw Error("Escribe un rango, como A1:C20");
    return out;
  };
  const names = (list) => list.map(rectName).join("; ");

  function chooseSort() {
    let rect = grid.sel.rects[0];
    if (rect[0] === rect[2] && rect[1] === rect[3]) rect = q({ q: "region", s: s(), at: grid.sel.a, table: true });
    const last = Math.min(rect[3], Math.max(rect[1], meta().extent[1] - 1)), head = check("La primera fila tiene los títulos", true), box = element("div");
    const title = (c) => { const t = head.box.checked && q({ q: "cell", s: s(), at: [rect[0], c] }).shown; return t ? `${t} (${colName(c)})` : `Columna ${colName(c)}`; };
    const keys = [[Math.min(Math.max(grid.sel.a[1], rect[1]), last), false]];
    const draw = () => box.replaceChildren(...keys.map((k, i) => element("div", { className: "cols" }, element("span", {}, i ? "y luego" : "Por"),
      select(Array.from({ length: Math.min(200, last - rect[1] + 1) }, (_, n) => [rect[1] + n, title(rect[1] + n)]), k[0], (v) => { k[0] = +v; }),
      select([["", "De menor a mayor"], ["1", "De mayor a menor"]], k[1] ? "1" : "", (v) => { k[1] = !!v; }),
      keys.length > 1 ? button("Quitar", "X", () => { keys.splice(i, 1); draw(); }) : null)),
    element("button", { type: "button", className: "btn plain", onclick: () => { keys.push([rect[1], false]); draw(); } }, "Añadir otra columna"));
    head.box.onchange = draw; draw();
    panel("Ordenar", [element("p", {}, `Se ordenan las filas de ${rectName(rect)}.`), head, box], { action: "Ordenar", back: focus, ok: () => { must({ cmd: "sort", s: s(), rect, keys, header: head.box.checked }); } });
  }

  function filterMenu(col, at) {
    const f = meta().filter, c = f.range[1] + col, sort = (desc) => act({ cmd: "sort", s: s(), rect: f.range, keys: [[c, desc]], header: true });
    const values = q({ q: "filterValues", s: s(), col }), on = values.map((v) => v[2]);
    const find = text("", "Buscar"), list = element("div", { className: "filter-list" }), all = element("input", { type: "checkbox" });
    const shown = () => { const t = find.value.trim().toLowerCase(); return values.map((v, i) => i).filter((i) => !t || values[i][0].toLowerCase().includes(t)); };
    const draw = () => {
      const see = shown();
      all.checked = see.length > 0 && see.every((i) => on[i]); all.indeterminate = !all.checked && see.some((i) => on[i]);
      list.replaceChildren(element("label", {}, all, element("span", {}, "Seleccionar todo")), ...see.slice(0, 500).map((i) => { const b = element("input", { type: "checkbox", checked: on[i] }); b.onchange = () => { on[i] = b.checked; draw(); }; return element("label", {}, b, element("span", {}, values[i][0] || "(vacías)"), element("small", {}, values[i][1])); }), see.length > 500 ? element("small", {}, `Hay ${see.length - 500} más: usa la búsqueda`) : "");
    };
    all.onchange = () => { for (const i of shown()) on[i] = all.checked; draw(); };
    find.oninput = draw; draw();
    const item = (n, i, run) => element("button", { type: "button", className: "item", onclick: () => { closeMenu(true); run(); } }, icon(i), element("span", {}, n));
    const apply = () => {
      // Con una búsqueda escrita, se queda solo lo encontrado.
      const see = find.value.trim() ? new Set(shown()) : null, keep = values.filter((v, i) => on[i] && (!see || see.has(i))).map((v) => v[0]);
      if (!keep.length) return;
      closeMenu(true); act({ cmd: "filterSet", s: s(), col, allow: keep.length === values.length ? null : keep });
    };
    find.onkeydown = (e) => { if (e.key === "Enter") apply(); };
    menu(at, element("div", {}, item("Ordenar de menor a mayor", "ArrowDownAZ", () => sort(false)), item("Ordenar de mayor a menor", "ArrowDownZA", () => sort(true)), element("hr"), find, list,
      element("div", { className: "foot" }, element("button", { type: "button", className: "btn", onclick: () => { closeMenu(true); act({ cmd: "filterSet", s: s(), col, allow: null }); } }, "Quitar"), element("button", { type: "button", className: "btn primary", onclick: apply }, "Aplicar"))), { back: focus });
  }

  function formatMenu(at) {
    const now = q({ q: "cell", s: s(), at: grid.sel.a }), code = grid.styles[now.style]?.num ?? "", n = q({ q: "stats", s: s(), rects: [[...grid.sel.a, ...grid.sel.a]] }).nums ? Number(now.text.replace(",", ".")) : NaN;
    menu(at, [...FORMATS.map(([c, name]) => ({ name, on: c === code, note: name === "Texto" ? "" : q({ q: "sample", code: c, n: Number.isFinite(n) && !/[dmyh]/.test(c) ? n : /[dmyh]/.test(c) ? 46387.75 : 1234.5 }), run: () => act({ cmd: "style", s: s(), rects: grid.sel.rects, set: { num: c } }) })), "|", { name: "Personalizado…", run: customFormat }], { back: focus });
  }
  function customFormat() {
    const now = q({ q: "cell", s: s(), at: grid.sel.a }), i = text(now.num, "#.##0,00"), out = element("p"), stats = q({ q: "stats", s: s(), rects: [[...grid.sel.a, ...grid.sel.a]] });
    const n = stats.nums ? Number(now.text.replace(",", ".")) || 1234.567 : 1234.567, show = () => { try { out.textContent = `Así queda: ${q({ q: "sample", local: true, code: i.value, n })}`; } catch (e) { out.textContent = e.message; } };
    i.oninput = show; show();
    panel("Formato personalizado", [field("Código", i), out, element("p", {}, "0 es una cifra que siempre aparece; #, una opcional; dd/mm/aaaa, una fecha. El texto va entre comillas: 0,0\" kg\"")], { back: focus, ok: () => { must({ cmd: "style", s: s(), rects: grid.sel.rects, set: { numLocal: i.value } }); } });
  }

  // ── Formato condicional ────────────────────────────────────
  const OPS = [[">", "Es mayor que"], ["<", "Es menor que"], [">=", "Es mayor o igual que"], ["<=", "Es menor o igual que"], ["=", "Es igual a"], ["<>", "Es distinto de"], ["between", "Está entre"], ["outside", "No está entre"]];
  const TYPES = [["cell", "El valor de la celda"], ["text", "El texto de la celda"], ["dup", "Está repetido"], ["unique", "Aparece una sola vez"], ["top", "Está entre los mejores o peores"], ["formula", "Se cumple una fórmula"], ["scale", "Escala de color"], ["bar", "Barras dentro de la celda"]];
  const TEXTS = [["contains", "Contiene"], ["without", "No contiene"], ["begins", "Empieza por"], ["ends", "Termina en"]];
  const name = (list, v) => list.find((x) => x[0] === v)?.[1] ?? v;
  function describe(r) {
    if (r.kind === "cell") return `${name(OPS, r.op)} ${r.a}${r.b ? ` y ${r.b}` : ""}`;
    if (r.kind === "text") return `${name(TEXTS, r.op)} «${r.a}»`;
    if (r.kind === "top") return `Los ${r.a}${r.b === "%" ? " %" : ""} ${r.op === "bottom" ? "más bajos" : "más altos"}`;
    return r.kind === "formula" ? r.a : name(TYPES, r.kind);
  }
  function rules() {
    const list = element("div"), draw = () => list.replaceChildren(...(meta().rules.length ? meta().rules.map((r, i) => {
      const chip = element("span", {}, "123");
      Object.assign(chip.style, { padding: "3px 8px", borderRadius: "6px", background: r.kind === "scale" ? `linear-gradient(90deg, ${r.colors.join(",")})` : r.kind === "bar" ? r.colors[0] : r.style.fill || "", color: r.style.color || "", fontWeight: r.style.bold ? 700 : "" });
      return element("div", { className: "entry" }, chip, element("div", {}, element("b", {}, describe(r)), element("small", {}, names(r.ranges))), button("Cambiar", "Pencil", () => { p.close(); rule(i); }), button("Eliminar", "Trash2", () => { act({ cmd: "ruleRemove", s: s(), i }); draw(); }));
    }) : [element("p", {}, "Esta hoja no tiene ninguna. Una regla cambia el color de las celdas según lo que contienen.")]));
    draw();
    const p = panel("Formato condicional", list, { back: focus, extra: element("button", { type: "button", className: "btn", onclick: () => { p.close(); rule(null); } }, "Nueva regla") });
  }
  function rule(i) {
    const old = i === null ? { ranges: grid.sel.rects, kind: "cell", op: ">", a: "", b: "", style: LOOKS[0][1], colors: [] } : structuredClone(meta().rules[i]);
    const r = { ...old, colors: old.colors.length ? old.colors : ["#fde2df", "#fdf5cf", "#96d6a2"] }, where = text(names(r.ranges)), box = element("div");
    const kind = select(TYPES, r.kind, (v) => { r.kind = v; r.op = { cell: ">", text: "contains", top: "top" }[v] ?? ""; r.a = v === "top" ? "10" : ""; r.b = ""; if (v === "bar") r.colors = ["#0f9bb5"]; else if (v === "scale" && r.colors.length < 2) r.colors = ["#fde2df", "#fdf5cf", "#96d6a2"]; draw(); });
    const bind = (k, hint) => text(r[k], hint, { oninput: (e) => { r[k] = e.target.value; } });
    const draw = () => {
      const part = [];
      if (r.kind === "cell") part.push(element("div", { className: "cols" }, select(OPS, r.op, (v) => { r.op = v; draw(); }), bind("a", "Valor o =A1"), ...(r.op === "between" || r.op === "outside" ? [element("span", {}, "y"), bind("b", "Valor")] : [])));
      if (r.kind === "text") part.push(element("div", { className: "cols" }, select(TEXTS, r.op, (v) => { r.op = v; }), bind("a", "Texto")));
      if (r.kind === "formula") part.push(field("Fórmula, escrita para la primera celda", bind("a", "=$B2>100")));
      if (r.kind === "top") part.push(element("div", { className: "cols" }, select([["top", "Los más altos"], ["bottom", "Los más bajos"]], r.op || "top", (v) => { r.op = v; }), bind("a", "10"), select([["", "valores"], ["%", "por ciento"]], r.b, (v) => { r.b = v; })));
      if (r.kind === "scale" || r.kind === "bar") part.push(element("div", { className: "cols" }, ...r.colors.map((c, k) => { const x = element("input", { type: "color", value: c, ariaLabel: `Color ${k + 1}` }); x.oninput = () => { r.colors[k] = x.value; }; return x; }), element("span", {}, r.kind === "scale" ? "del más bajo al más alto" : "color de la barra")));
      else {
        const paint = (k) => button(k === "fill" ? "Otro fondo" : "Otro color de texto", k === "fill" ? "PaintBucket" : "Baseline", (e) => { const d = e.currentTarget.closest("dialog"); const x = element("input", { type: "color", value: r.style[k] || "#0f9bb5" }); x.style.cssText = "position:absolute;opacity:0"; d.append(x); x.onchange = () => { r.style = { ...r.style, [k]: x.value }; x.remove(); draw(); }; x.click(); });
        const same = (l) => JSON.stringify(l) === JSON.stringify(r.style), mine = LOOKS.some((l) => same(l[1])) ? [] : [["Tuyo", r.style]];
        part.push(element("div", { className: "looks" }, ...[...LOOKS, ...mine].map(([n, l]) => { const b = element("button", { type: "button", onclick: () => { r.style = l; draw(); } }, n); Object.assign(b.style, { background: l.fill ?? "", color: l.color ?? "", fontWeight: l.bold ? 700 : "" }); b.setAttribute("aria-pressed", same(l)); return b; }), paint("fill"), paint("color")));
      }
      box.replaceChildren(...part);
    };
    draw();
    panel(i === null ? "Nueva regla" : "Cambiar regla", [field("Celdas", where), field("Cuándo", kind), box], { action: "Guardar", back: rules, ok: () => { must({ cmd: "ruleSet", s: s(), i, rule: { ...r, ranges: ranges(where.value), colors: r.kind === "scale" || r.kind === "bar" ? r.colors : [], style: r.kind === "scale" || r.kind === "bar" ? {} : r.style } }); } });
  }

  function validation() {
    const at = grid.sel.a, now = meta().valid.find((v) => v.ranges.some((z) => at[0] >= z[0] && at[0] <= z[2] && at[1] >= z[1] && at[1] <= z[3])), i = text(now?.list ?? "", "Sí, No, Quizá");
    panel("Lista desplegable", [element("p", {}, `En ${names(grid.sel.rects)} solo se podrá elegir uno de estos valores.`), field("Valores separados por comas, o un rango como =A1:A20", i)], { back: focus, ok: () => { must({ cmd: "validSet", s: s(), rects: grid.sel.rects, list: i.value }); }, extra: now ? element("button", { type: "button", className: "btn", onclick: (e) => { act({ cmd: "validSet", s: s(), rects: grid.sel.rects, list: "" }); e.target.closest("dialog").querySelector("header .icon").click(); } }, "Quitar la lista") : null });
  }

  function nameList() {
    const list = element("div"), draw = () => list.replaceChildren(...(grid.info.names.length ? grid.info.names.map((n) => element("div", { className: "entry" }, element("div", {}, element("b", {}, n.name), element("small", {}, `=${n.src}`)), button("Cambiar", "Pencil", () => { p.close(); nameEdit(n); }), button("Eliminar", "Trash2", () => { act({ cmd: "nameRemove", name: n.name }); draw(); }))) : [element("p", {}, "No hay ninguno. Un nombre sirve para escribir =SUMA(Ventas) en vez de =SUMA(B2:B90).")]));
    draw();
    const p = panel("Nombres", list, { back: focus, extra: element("button", { type: "button", className: "btn", onclick: () => { p.close(); nameEdit(null); } }, "Nuevo nombre") });
  }
  function nameEdit(n) {
    const sheet = grid.info.sheets[s()].name, a = text(n?.name ?? "", "Ventas"), b = text(n ? `=${n.src}` : `='${sheet.replaceAll("'", "''")}'!${rectName(grid.sel.rects[0]).replace(/([A-Z]+)?(\d+)?/g, (m, c, r) => m && `${c ? `$${c}` : ""}${r ? `$${r}` : ""}`)}`);
    panel(n ? "Cambiar nombre" : "Nuevo nombre", [field("Nombre", a), field("Se refiere a", b)], { action: "Guardar", back: nameList, ok: () => { must({ cmd: "nameSet", old: n?.name ?? "", name: a.value, src: b.value }); } });
  }

  function chart(id) {
    const c = structuredClone(meta().charts.find((x) => x.id === id));
    if (!c) return;
    const kinds = element("div", { className: "kinds" }), title = text(c.title, "Sin título"), labels = text(c.labels, "Hoja1!A2:A9"), stacked = check("Apilar las series", c.stacked), list = element("div");
    const draw = () => {
      kinds.replaceChildren(...KINDS.map(([k, n, i]) => { const b = element("button", { type: "button", onclick: () => { c.kind = k; draw(); } }, icon(i), n); b.setAttribute("aria-pressed", c.kind === k); return b; }));
      stacked.hidden = !["column", "bar", "area"].includes(c.kind);
      list.replaceChildren(...c.series.map((x, i) => element("div", { className: "cols" }, text(x.name, "Nombre o =B1", { ariaLabel: "Nombre de la serie", oninput: (e) => { x.name = e.target.value; } }), text(x.values, "Hoja1!B2:B9", { ariaLabel: "Valores de la serie", oninput: (e) => { x.values = e.target.value; } }), button("Quitar serie", "X", () => { c.series.splice(i, 1); draw(); }))),
        element("button", { type: "button", className: "btn plain", onclick: () => { c.series.push({ name: "", values: "" }); draw(); } }, "Añadir serie"));
    };
    draw();
    panel("Gráfico", [kinds, field("Título", title), field("Etiquetas", labels), element("label", { className: "line" }, element("span", {}, "Series")), list, stacked], { back: focus, ok: () => { must({ cmd: "chartSet", s: s(), id, set: { kind: c.kind, title: title.value.trim(), labels: labels.value, stacked: stacked.box.checked, series: c.series.filter((x) => x.values.trim()) } }); } });
  }

  function functionList(insert) {
    const find = text("", "Busca por nombre o por lo que hace"), list = element("div"), all = api.functions();
    const fold = (t) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
    const draw = () => { const w = fold(find.value).split(/\s+/).filter(Boolean); const hits = all.filter((f) => w.every((x) => fold(`${f[0]} ${f[2]}`).includes(x))); list.replaceChildren(...hits.slice(0, 80).map((f) => { const row = element("button", { type: "button", className: "entry", onclick: () => { p.close(); insert(f[0]); } }, element("div", {}, element("b", {}, `${f[0]}(${f[1]})`), element("small", {}, f[2]))); row.style.cssText = "width:100%;text-align:left"; return row; }), element("p", {}, hits.length > 80 ? `Y ${hits.length - 80} más.` : hits.length ? "" : "Ninguna función coincide.")); };
    find.oninput = draw; draw();
    const p = panel("Funciones", [field(`${all.length} funciones`, find), list], { back: focus });
  }
  const api = { chooseSort, filterMenu, formatMenu, customFormat, rules, rule, validation, nameList, nameEdit, chart, functionList, kinds: KINDS, functions: () => [] };
  return api;
}
export { colorMenu };
