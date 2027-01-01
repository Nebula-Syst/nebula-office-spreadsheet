// La cuadrícula: dibujo en canvas, selección, edición y punteros.
const MAX_R = 1048576, MAX_C = 16384, HEAD = 24;
const PT = 4 / 3 * 0.9; // La letra de la app es más ancha que Calibri: así caben las mismas cifras.
export const colName = (c) => { let s = ""; for (c++; c > 0; c = Math.floor((c - 1) / 26)) s = String.fromCharCode(65 + (c - 1) % 26) + s; return s; };
export const rectName = ([r, c, r2, c2]) => r === 0 && r2 === MAX_R - 1 ? `${colName(c)}:${colName(c2)}` : c === 0 && c2 === MAX_C - 1 ? `${r + 1}:${r2 + 1}` : `${colName(c)}${r + 1}${r !== r2 || c !== c2 ? `:${colName(c2)}${r2 + 1}` : ""}`;
const inside = (q, r, c) => r >= q[0] && r <= q[2] && c >= q[1] && c <= q[3];
const meets = (a, b) => a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
const REFS = ["#0b8aa3", "#d9560f", "#6a4ce2", "#008a17", "#d23f77", "#b07a00"];

/** Posiciones de filas o columnas: un tamaño común y las que son distintas. */
class Axis {
  constructor(base, lines, max) {
    this.base = base; this.max = max; this.lines = lines;
    this.keys = Object.keys(lines).map(Number).sort((a, b) => a - b);
    let d = 0;
    this.extra = this.keys.map((k) => (d += this.size(k) - base));
  }
  size(i) { const l = this.lines[i]; return l ? l.hidden || l.filtered ? 0 : l.size ?? this.base : this.base; }
  pos(i) { let lo = 0, hi = this.keys.length; while (lo < hi) { const m = lo + hi >> 1; if (this.keys[m] < i) lo = m + 1; else hi = m; } return i * this.base + (lo ? this.extra[lo - 1] : 0); }
  at(px) { let lo = 0, hi = this.max - 1; while (lo < hi) { const m = lo + hi + 1 >> 1; if (this.pos(m) <= px) lo = m; else hi = m - 1; } while (lo > 0 && !this.size(lo)) lo--; return lo; }
  next(i, d) { let k = i + d; while (k >= 0 && k < this.max && !this.size(k)) k += d; return k < 0 || k >= this.max ? i : k; }
}

export function createGrid(box, api) {
  const $ = (s) => box.querySelector(s);
  const scroll = $("#scroll"), space = $("#space"), canvas = $("canvas"), ctx = canvas.getContext("2d"), input = $("#cell-input"), bar = document.querySelector("#formula"), layer = $("#charts"), grips = [...box.querySelectorAll(".grip")];
  const touch = matchMedia("(pointer: coarse)");
  let info, s = 0, meta, rows, cols, styles = [], zoom = 1, HW = 44, theme = {};
  let sel = { a: [0, 0], h: [0, 0], rects: [[0, 0, 0, 0]] }, tabCol = null, cut = null, found = null;
  let edit = null, point = null, refs = [], drag = null, limit = [0, 0];
  const views = new Map();
  let cache = { key: "", rects: [], cells: new Map() };

  // ── Datos ──────────────────────────────────────────────────
  const id = (r, c) => r * MAX_C + c;
  function setBook(next, sheet, fresh) {
    if (meta && !fresh) views.set(meta.id, { sel, x: scroll.scrollLeft, y: scroll.scrollTop });
    if (fresh) { views.clear(); styles = []; cache.key = ""; cut = null; edit = null; showEditor(false); for (const [k, v] of Object.entries(fresh.views ?? {})) views.set(+k, v); }
    const before = meta?.id;
    info = next; s = Math.min(sheet, info.sheets.length - 1); meta = info.sheets[s];
    if (styles.length < info.styles) styles.push(...api.q({ q: "styles", from: styles.length }));
    rows = new Axis(meta.row_height, meta.rows, MAX_R);
    cols = new Axis(meta.col_width, meta.cols, MAX_C);
    if (before !== meta.id || fresh) {
      const v = views.get(meta.id);
      sel = v?.sel ?? { a: [0, 0], h: [0, 0], rects: [[0, 0, 0, 0]] };
      tabCol = null; limit = [0, 0]; grow(v?.y ?? 0, v?.x ?? 0);
      scroll.scrollTo(v?.x ?? 0, v?.y ?? 0);
    }
    grow(); draw();
  }
  /** El espacio desplazable crece según se baja: la hoja entera tiene un millón de filas. */
  function grow(y = scroll.scrollTop, x = scroll.scrollLeft) {
    const r = Math.min(MAX_R, Math.max(meta.extent[0] + 60, sel.h[0] < MAX_R - 1 ? sel.h[0] + 30 : 0, rows.at((y + scroll.clientHeight * 2) / zoom) + 30, 100)), c = Math.min(MAX_C, Math.max(meta.extent[1] + 8, sel.h[1] < MAX_C - 1 ? sel.h[1] + 4 : 0, cols.at((x + scroll.clientWidth * 1.6) / zoom) + 3, 26));
    limit = [Math.max(limit[0], r), Math.max(limit[1], c)];
    space.style.height = `${HEAD + rows.pos(limit[0]) * zoom}px`; space.style.width = `${HW + cols.pos(limit[1]) * zoom}px`;
  }
  function data(want) {
    const key = `${info.version}/${s}`;
    if (cache.key !== key) cache = { key, rects: [], cells: new Map() };
    const missing = want.filter((q) => !cache.rects.some((k) => k[0] <= q[0] && k[1] <= q[1] && k[2] >= q[2] && k[3] >= q[3]));
    if (!missing.length) return;
    const rects = want.map(([a, b, c, d]) => [Math.max(0, a - 25), Math.max(0, b - 14), Math.min(MAX_R - 1, c + 40), Math.min(MAX_C - 1, d + 6)]);
    // De una celda combinada que empieza fuera de la vista también hace falta su valor.
    for (const m of meta.merges) if (rects.some((q) => meets(m, q)) && !rects.some((q) => inside(q, m[0], m[1]))) rects.push([m[0], m[1], m[0], m[1]]);
    cache = { key, rects, cells: new Map() };
    for (const c of api.q({ q: "view", s, rects })) cache.cells.set(id(c[0], c[1]), c);
  }
  const mergeAt = (r, c) => meta.merges.find((m) => inside(m, r, c));

  // ── Medidas ────────────────────────────────────────────────
  function freeze() { const [r, c] = meta.freeze; return [rows.pos(r) * zoom > scroll.clientHeight * 0.7 ? 0 : r, cols.pos(c) * zoom > scroll.clientWidth * 0.7 ? 0 : c]; }
  const X = (c) => HW + cols.pos(c) * zoom - (c < freeze()[1] ? 0 : scroll.scrollLeft);
  const Y = (r) => HEAD + rows.pos(r) * zoom - (r < freeze()[0] ? 0 : scroll.scrollTop);
  function box4([r, c, r2, c2]) { return [X(c), Y(r), X(c2) + cols.size(c2) * zoom, Y(r2) + rows.size(r2) * zoom]; }
  function spans() {
    const [fr, fc] = freeze(), W = scroll.clientWidth, H = scroll.clientHeight, fx = cols.pos(fc) * zoom, fy = rows.pos(fr) * zoom, x = scroll.scrollLeft, y = scroll.scrollTop;
    const cs = [], rs = [];
    if (fc) cs.push({ a: 0, z: fc - 1, p: HW, q: HW + fx, o: HW });
    cs.push({ a: Math.max(fc, cols.at((fx + x) / zoom)), z: cols.at((x + W - HW) / zoom), p: HW + fx, q: W, o: HW - x });
    if (fr) rs.push({ a: 0, z: fr - 1, p: HEAD, q: HEAD + fy, o: HEAD });
    rs.push({ a: Math.max(fr, rows.at((fy + y) / zoom)), z: rows.at((y + H - HEAD) / zoom), p: HEAD + fy, q: H, o: HEAD - y });
    return [rs, cs];
  }
  const lum = (h) => { const n = parseInt(h.slice(1), 16); return (0.299 * (n >> 16) + 0.587 * (n >> 8 & 255) + 0.114 * (n & 255)) / 255; };
  function ink(color, fill) {
    if (color) { if (!fill && theme.dark && lum(color) < 0.45) return `color-mix(in srgb, ${color} 45%, #fff)`; return color; }
    return fill ? lum(fill) > 0.55 ? "#171a21" : "#ffffff" : theme.ink;
  }
  const pt = (st) => (st.size ? st.size / 2 * PT * (st.font ? 1 / 0.9 : 1) : 13) * zoom;
  const font = (st) => `${st.italic ? "italic " : ""}${st.bold ? "650 " : ""}${pt(st)}px ${st.font ? `"${st.font.replace(/["\\;]/g, "")}", ` : ""}${theme.sans}`;
  const styleOf = (cell) => cell[5] ? { ...styles[cell[3]], ...cell[5] } : styles[cell[3]] ?? {};
  let folded = new Map();
  function lines(text, st, width) {
    if (!st.wrap) return text.split("\n");
    const key = `${ctx.font}|${Math.round(width)}|${text}`;
    if (folded.has(key)) return folded.get(key);
    const out = [];
    for (const para of text.split("\n")) {
      let line = "";
      for (let word of para.split(/(?<=\s)/)) {
        if (ctx.measureText((line + word).trimEnd()).width <= width) { line += word; continue; }
        if (line) { out.push(line.trimEnd()); line = ""; }
        while (ctx.measureText(word.trimEnd()).width > width && word.length > 1) { let n = word.length - 1; while (n > 1 && ctx.measureText(word.slice(0, n)).width > width) n--; out.push(word.slice(0, n)); word = word.slice(n); }
        line = word;
      }
      out.push(line.trimEnd());
    }
    if (folded.size > 4000) folded = new Map();
    folded.set(key, out);
    return out;
  }

  // ── Dibujo ─────────────────────────────────────────────────
  let queued = 0;
  const draw = () => { queued ||= requestAnimationFrame(() => { queued = 0; if (meta) try { paint(); } catch (e) { api.failed(e); } }); };
  function paint() {
    const W = scroll.clientWidth, H = scroll.clientHeight, dpr = devicePixelRatio || 1;
    if (!W || !H) return;
    if (canvas.width !== Math.round(W * dpr) || canvas.height !== Math.round(H * dpr)) { canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr); canvas.style.width = `${W}px`; canvas.style.height = `${H}px`; }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = theme.sheet; ctx.fillRect(0, 0, W, H);
    let [rs, cs] = spans();
    const wide = Math.max(38, String(rs.at(-1).z + 1).length * 8 + 16);
    if (wide !== HW) { HW = wide; grow(); [rs, cs] = spans(); }
    data(rs.flatMap((r) => cs.map((c) => [r.a, c.a, r.z, c.z])));
    for (const r of rs) for (const c of cs) region(r, c);
    heads(rs, cs, W, H);
    place();
  }
  function region(R, C) {
    if (C.q <= C.p || R.q <= R.p) return;
    ctx.save(); ctx.beginPath(); ctx.rect(C.p, R.p, C.q - C.p, R.q - R.p); ctx.clip();
    const x = (c) => Math.round(C.o + cols.pos(c) * zoom), y = (r) => Math.round(R.o + rows.pos(r) * zoom);
    const rl = [], cl = [];
    for (let r = R.a; r <= R.z; r++) if (rows.size(r)) rl.push(r);
    for (let c = C.a; c <= C.z; c++) if (cols.size(c)) cl.push(c);
    if (meta.grid) {
      ctx.strokeStyle = theme.grid; ctx.lineWidth = 1; ctx.beginPath();
      for (const c of cl) { const p = x(c + 1) - 0.5; ctx.moveTo(p, R.p); ctx.lineTo(p, R.q); }
      for (const r of rl) { const p = y(r + 1) - 0.5; ctx.moveTo(C.p, p); ctx.lineTo(C.q, p); }
      ctx.stroke();
    }
    const merges = meta.merges.filter((m) => m[0] <= R.z && m[2] >= R.a && m[1] <= C.z && m[3] >= C.a), covered = (r, c) => merges.find((m) => inside(m, r, c));
    const texts = [], edges = [];
    const visit = (cell, x0, y0, w, h, m) => {
      const st = styleOf(cell);
      if (st.fill) { ctx.fillStyle = st.fill; ctx.fillRect(x0 - 1, y0 - 1, w + 1, h + 1); }
      if (st.bar) { ctx.fillStyle = st.bar[1] || theme.accent; ctx.globalAlpha = 0.35; ctx.fillRect(x0 + 2, y0 + 3, Math.max(1, (w - 6) * st.bar[0]), h - 7); ctx.globalAlpha = 1; }
      if (st.border) edges.push([st.border, x0, y0, w, h]);
      if (cell[2] !== "") texts.push([cell, st, x0, y0, w, h, m]);
    };
    for (const r of rl) {
      const y0 = y(r), h = y(r + 1) - y0;
      // Se empieza antes del borde: el texto largo de una celda oculta se asoma.
      for (let c = Math.max(0, C.a - 14); c <= C.z; c++) {
        const cell = cache.cells.get(id(r, c));
        if (!cell || !cols.size(c) || (merges.length && covered(r, c))) continue;
        if (c < C.a && (cell[2] === "" || cell[4] !== "t")) continue;
        visit(cell, x(c), y0, x(c + 1) - x(c), h);
      }
    }
    for (const m of merges) {
      const x0 = x(m[1]), y0 = y(m[0]), w = x(m[3] + 1) - x0, h = y(m[2] + 1) - y0;
      ctx.fillStyle = theme.sheet; ctx.fillRect(x0, y0, w - 1, h - 1);
      const cell = cache.cells.get(id(m[0], m[1]));
      if (cell) visit(cell, x0, y0, w, h, m);
      for (let r = Math.max(m[0], R.a); r <= Math.min(m[2], R.z); r++) for (let c = Math.max(m[1], C.a); c <= Math.min(m[3], C.z); c++) {
        const b = (r !== m[0] || c !== m[1]) && styles[cache.cells.get(id(r, c))?.[3]]?.border;
        if (b) edges.push([[r === m[0] ? b[0] : "", c === m[3] ? b[1] : "", r === m[2] ? b[2] : "", c === m[1] ? b[3] : ""], x(c), y(r), x(c + 1) - x(c), y(r + 1) - y(r)]);
      }
    }
    for (const t of texts) write(t, x, merges);
    for (const [b, x0, y0, w, h] of edges) {
      const go = (v, ax, ay, bx, by) => {
        if (!v) return;
        const [kind, color] = v.split(" "), n = kind === "medium" || kind === "mediumDashed" ? 2 : kind === "thick" ? 3 : 1, k = n % 2 ? 0.5 : 0;
        ctx.strokeStyle = theme.dark && lum(color) < 0.35 ? theme.ink : color; ctx.lineWidth = n; ctx.setLineDash(/dash/i.test(kind) ? [4, 3] : kind === "dotted" || kind === "hair" ? [1, 2] : []);
        for (const d of kind === "double" ? [-1, 1] : [0]) { ctx.beginPath(); ctx.moveTo(ax - k + (ax === bx ? d : 0), ay - k + (ay === by ? d : 0)); ctx.lineTo(bx - k + (ax === bx ? d : 0), by - k + (ay === by ? d : 0)); ctx.stroke(); }
        ctx.setLineDash([]);
      };
      go(b[0], x0 - 1, y0, x0 + w, y0); go(b[1], x0 + w, y0 - 1, x0 + w, y0 + h); go(b[2], x0 - 1, y0 + h, x0 + w, y0 + h); go(b[3], x0, y0 - 1, x0, y0 + h);
    }
    const f = meta.filter?.range;
    if (f && f[0] >= R.a && f[0] <= R.z) for (const c of cl) if (c >= f[1] && c <= f[3]) {
      const on = meta.filter.allow[c - f[1]], px = x(c + 1) - 20, py = y(f[0] + 1) - 20;
      ctx.fillStyle = on ? theme.accent : theme.paper; ctx.beginPath(); ctx.roundRect(px, py, 16, 16, 4); ctx.fill();
      ctx.strokeStyle = on ? theme.accent : theme.line; ctx.lineWidth = 1; ctx.stroke();
      ctx.fillStyle = on ? theme.paper : theme.soft; ctx.beginPath(); ctx.moveTo(px + 4, py + 6); ctx.lineTo(px + 12, py + 6); ctx.lineTo(px + 8, py + 11); ctx.fill();
    }
    // Selección, referencias y copiado
    const frame = (q, color, width, dash, fill) => {
      if (q[0] > R.z || q[2] < R.a || q[1] > C.z || q[3] < C.a) return;
      const x0 = q[1] < C.a - 50 ? C.p - 9 : x(q[1]), y0 = q[0] < R.a - 200 ? R.p - 9 : y(q[0]), x1 = q[3] > C.z ? C.q + 9 : x(q[3] + 1), y1 = q[2] > R.z ? R.q + 9 : y(q[2] + 1);
      if (fill) { ctx.fillStyle = fill; ctx.fillRect(x0, y0, x1 - x0 - 1, y1 - y0 - 1); }
      if (width) { ctx.strokeStyle = color; ctx.lineWidth = width; ctx.setLineDash(dash ?? []); ctx.strokeRect(x0 - 0.5, y0 - 0.5, x1 - x0, y1 - y0); ctx.setLineDash([]); }
      return [x0, y0, x1, y1];
    };
    if (edit?.s !== s && edit) { refs.forEach((q, i) => q.s === s && frame(q.rect, REFS[i % 6], 2, null, `${REFS[i % 6]}22`)); ctx.restore(); return; }
    const many = sel.rects.length > 1 || !same(sel.rects[0], origin(sel.a));
    for (const q of sel.rects) { frame(q, theme.accent, sel.rects.length > 1 ? 1 : 0, null, many && !edit ? theme.wash : null); }
    if (sel.rects.length === 1) {
      const p = frame(sel.rects[0], theme.accent, 2);
      if (p && !edit && !touch.matches && sel.rects[0][2] <= R.z && sel.rects[0][3] <= C.z) { ctx.fillStyle = theme.sheet; ctx.fillRect(p[2] - 5, p[3] - 5, 9, 9); ctx.fillStyle = theme.accent; ctx.fillRect(p[2] - 4, p[3] - 4, 7, 7); }
    } else frame(origin(sel.a), theme.accent, 2);
    if (cut?.s === s) frame(cut.rect, theme.accent, 2, [5, 4]);
    if (found?.s === s) frame([found.r, found.c, found.r, found.c], theme.amber, 3);
    if (drag?.to) frame(drag.to, theme.accent, 2, [3, 3]);
    refs.forEach((q, i) => q.s === s && frame(q.rect, REFS[i % 6], 2, null, `${REFS[i % 6]}22`));
    ctx.restore();
  }
  function write([cell, st, x0, y0, w, h, m], x, merges) {
    const [r, c, , , kind] = cell;
    const f = meta.filter?.range;
    if (f && r === f[0] && c >= f[1] && c <= f[3] && !m) w = Math.max(10, w - 19); // El botón del filtro no tapa el título.
    let text = cell[2];
    ctx.font = font(st); ctx.textBaseline = "alphabetic";
    const size = pt(st), pad = 4 * zoom, dent = (st.indent ?? 0) * 9 * zoom, room = w - pad * 2 - dent;
    const align = st.align && st.align !== "justify" && st.align !== "fill" ? st.align : kind === "n" ? "right" : kind === "b" || kind === "e" ? "center" : "left";
    let a = x0, z = x0 + w;
    let list = lines(text, st, room);
    if (!st.wrap) {
      const need = Math.max(...list.map((l) => ctx.measureText(l).width));
      if (need > room) {
        if (kind === "n") { text = fit(text, st, room); list = [text]; }
        else if (!m) {
          const free = (k) => { const n = cache.cells.get(id(r, k)); return (!n || n[2] === "") && !merges.some((q) => inside(q, r, k)); };
          let k = c;
          if (align !== "right") while (z - a - pad * 2 < need * (align === "center" ? 2 : 1) && free(k + 1) && k < c + 40) { k++; z = x(k + 1); }
          k = c;
          if (align !== "left") while (z - a - pad * 2 < need * (align === "center" ? 2 : 1) && k > 0 && free(k - 1) && k > c - 14) { k--; a = x(k); }
        }
      }
    }
    ctx.save(); ctx.beginPath(); ctx.rect(a, y0, z - a - 1, h - 1); ctx.clip();
    ctx.fillStyle = kind === "e" && !st.color ? theme.red : ink(st.color, st.fill);
    const lh = size * 1.28, tall = list.length * lh, top = st.valign === "top" ? y0 + 2 * zoom : st.valign === "center" ? y0 + (h - tall) / 2 : y0 + h - tall - 2 * zoom;
    ctx.textAlign = align;
    const px = align === "left" ? x0 + pad + dent : align === "right" ? x0 + w - pad - dent : x0 + w / 2;
    list.forEach((l, i) => {
      const py = (tall > h ? Math.max(top, y0 + 1) : top) + i * lh + size * 0.98;
      ctx.fillText(l, px, py);
      if (st.underline || st.strike) { const n = ctx.measureText(l).width, from = align === "left" ? px : align === "right" ? px - n : px - n / 2; if (st.underline) ctx.fillRect(from, py + size * 0.12, n, Math.max(1, size / 14)); if (st.strike) ctx.fillRect(from, py - size * 0.3, n, Math.max(1, size / 14)); }
    });
    ctx.restore();
  }
  /** Un número que no cabe pierde decimales; si es entero, se ven almohadillas. */
  function fit(text, st, room) {
    if (!st.num && /^-?\d+,\d+$/.test(text)) { const n = Number(text.replace(",", ".")); for (let d = text.split(",")[1].length - 1; d >= 0; d--) { const t = n.toFixed(d).replace(".", ","); if (ctx.measureText(t).width <= room) return t; } }
    return "#".repeat(Math.max(1, Math.floor(room / ctx.measureText("#").width)));
  }
  function heads(rs, cs, W, H) {
    ctx.fillStyle = theme.head; ctx.fillRect(0, 0, W, HEAD); ctx.fillRect(0, 0, HW, H);
    ctx.font = `500 11.5px ${theme.sans}`; ctx.textAlign = "center"; ctx.textBaseline = "middle"; ctx.lineWidth = 1;
    const on = (i, k) => sel.rects.some((q) => i >= q[k] && i <= q[k + 2]);
    const paint = (axis, S, k) => {
      ctx.save(); ctx.beginPath(); if (k) ctx.rect(S.p, 0, S.q - S.p, HEAD); else ctx.rect(0, S.p, HW, S.q - S.p); ctx.clip();
      for (let i = S.a; i <= S.z; i++) {
        const n = axis.size(i); if (!n) continue;
        const a = Math.round(S.o + axis.pos(i) * zoom), z = Math.round(S.o + axis.pos(i + 1) * zoom), hit = on(i, k);
        if (hit) { ctx.fillStyle = theme.headOn; if (k) ctx.fillRect(a, 0, z - a, HEAD); else ctx.fillRect(0, a, HW, z - a); }
        ctx.strokeStyle = theme.line; ctx.beginPath(); if (k) { ctx.moveTo(z - 0.5, 5); ctx.lineTo(z - 0.5, HEAD - 5); } else { ctx.moveTo(8, z - 0.5); ctx.lineTo(HW - 8, z - 0.5); } ctx.stroke();
        ctx.fillStyle = hit ? theme.accent : theme.soft;
        if (z - a > 9) ctx.fillText(k ? colName(i) : i + 1, k ? (a + z) / 2 : HW / 2, k ? HEAD / 2 + 0.5 : (a + z) / 2);
        // Una marca avisa de que aquí hay algo oculto.
        if (i > 0 && !axis.size(i - 1)) { ctx.fillStyle = theme.accent; if (k) ctx.fillRect(a - 1, 4, 3, HEAD - 8); else ctx.fillRect(6, a - 1, HW - 12, 3); }
      }
      ctx.restore();
    };
    for (const S of cs) paint(cols, S, 1);
    for (const S of rs) paint(rows, S, 0);
    ctx.fillStyle = theme.head; ctx.fillRect(0, 0, HW, HEAD);
    ctx.strokeStyle = theme.line; ctx.beginPath(); ctx.moveTo(0, HEAD - 0.5); ctx.lineTo(W, HEAD - 0.5); ctx.moveTo(HW - 0.5, 0); ctx.lineTo(HW - 0.5, H);
    ctx.stroke();
    ctx.strokeStyle = theme.muted; ctx.beginPath();
    if (cs.length > 1) { ctx.moveTo(cs[0].q - 0.5, 0); ctx.lineTo(cs[0].q - 0.5, H); }
    if (rs.length > 1) { ctx.moveTo(0, rs[0].q - 0.5); ctx.lineTo(W, rs[0].q - 0.5); }
    ctx.stroke();
  }
  /** Lo que va en HTML sobre el canvas: editor, gráficos y tiradores táctiles. */
  function place() {
    const [r, c] = edit && edit.s === s ? edit.at : sel.a, q = box4(origin([r, c]));
    input.style.left = `${Math.max(edit ? HW : 0, q[0] - 1)}px`; input.style.top = `${Math.max(0, q[1] - 1)}px`;
    if (edit) size();
    api.place?.(layer, HW, HEAD, scroll.scrollLeft, scroll.scrollTop, zoom, scroll.clientWidth, scroll.clientHeight);
    const show = touch.matches && !edit && sel.rects.length === 1, b = box4(sel.rects[0]);
    grips.forEach((g, i) => { const x = i ? b[2] : b[0], y = i ? b[3] : b[1]; g.hidden = !show || x < HW - 2 || y < HEAD - 2 || x > scroll.clientWidth + 2 || y > scroll.clientHeight + 2; g.style.transform = `translate(${x}px, ${y}px)`; });
  }

  // ── Selección ──────────────────────────────────────────────
  const same = (a, b) => a.every((v, i) => v === b[i]);
  const origin = ([r, c]) => mergeAt(r, c) ?? [r, c, r, c];
  function around(a, h) {
    let q = [Math.min(a[0], h[0]), Math.min(a[1], h[1]), Math.max(a[0], h[0]), Math.max(a[1], h[1])];
    for (let again = true; again;) { again = false; for (const m of meta.merges) if (meets(m, q) && (m[0] < q[0] || m[1] < q[1] || m[2] > q[2] || m[3] > q[3])) { q = [Math.min(q[0], m[0]), Math.min(q[1], m[1]), Math.max(q[2], m[2]), Math.max(q[3], m[3])]; again = true; } }
    return q;
  }
  function select(a, h = a, { add = false, keep = false, show = true } = {}) {
    const m = mergeAt(a[0], a[1]);
    if (m && same(a, h)) { a = [m[0], m[1]]; h = a; }
    const q = around(a, h);
    sel = { a, h, rects: add ? [...sel.rects, q] : keep ? [...sel.rects.slice(0, -1), q] : [q] };
    if (show) reveal(h);
    grow(); draw(); api.onSelect();
  }
  function selectRect(q, show = true) { sel = { a: [q[0], q[1]], h: [q[2], q[3]], rects: [q] }; if (show) reveal(sel.a); grow(); draw(); api.onSelect(); }
  function reveal([r, c]) {
    grow();
    const [fr, fc] = freeze(), W = scroll.clientWidth, H = scroll.clientHeight, fx = cols.pos(fc) * zoom, fy = rows.pos(fr) * zoom;
    if (c >= fc && c < MAX_C - 1) { const a = cols.pos(c) * zoom, z = a + cols.size(c) * zoom; if (a - fx < scroll.scrollLeft) scroll.scrollLeft = a - fx; else if (z - scroll.scrollLeft > W - HW) scroll.scrollLeft = Math.min(a - fx, z - W + HW + 8); }
    if (r >= fr && r < MAX_R - 1) { const a = rows.pos(r) * zoom, z = a + rows.size(r) * zoom; if (a - fy < scroll.scrollTop) scroll.scrollTop = a - fy; else if (z - scroll.scrollTop > H - HEAD) scroll.scrollTop = Math.min(a - fy, z - H + HEAD + 4); }
  }
  function step([r, c], dr, dc) {
    const m = mergeAt(r, c);
    if (m) { if (dr > 0) r = m[2]; if (dc > 0) c = m[3]; if (dr < 0) r = m[0]; if (dc < 0) c = m[1]; }
    return [dr ? rows.next(r, Math.sign(dr)) : r, dc ? cols.next(c, Math.sign(dc)) : c];
  }
  function jump(at, dr, dc) {
    let [r, c] = api.q({ q: "jump", s, at, dr, dc });
    // Sin nada más adelante se para en el final de los datos, no en la fila un millón.
    if (dr > 0 && r === MAX_R - 1) r = Math.max(at[0], meta.extent[0] - 1);
    if (dc > 0 && c === MAX_C - 1) c = Math.max(at[1], meta.extent[1] - 1);
    return [r, c];
  }
  /** Con un rango elegido, Intro y Tab recorren sus celdas. */
  function walk(dr, dc) {
    const q = sel.rects[0];
    if (sel.rects.length === 1 && !same(q, origin(sel.a)) && q[2] < MAX_R - 1 && q[3] < MAX_C - 1) {
      let [r, c] = sel.a;
      if (dc) { c += dc; if (c > q[3]) { c = q[1]; r++; } if (c < q[1]) { c = q[3]; r--; } } else { r += dr; if (r > q[2]) { r = q[0]; c++; } if (r < q[0]) { r = q[2]; c--; } }
      if (r > q[2] || c > q[3]) [r, c] = [q[0], q[1]]; if (r < q[0] || c < q[1]) [r, c] = [q[2], q[3]];
      sel = { ...sel, a: [r, c] }; reveal([r, c]); draw(); api.onSelect(); return;
    }
    if (dc) tabCol ??= sel.a[1];
    const at = step(sel.a, dr, dc);
    if (dr > 0 && tabCol !== null) { at[1] = tabCol; tabCol = null; }
    const back = tabCol; select(at); tabCol = back;
  }

  // ── Edición ────────────────────────────────────────────────
  const fields = [input, bar];
  function showEditor(on) { input.classList.toggle("on", on); if (!on) { input.value = ""; input.style.width = input.style.height = ""; } }
  function start(mode, text, field = input) {
    if (edit) return;
    const cell = api.q({ q: "cell", s, at: sel.a });
    edit = { at: sel.a, s, mode, field, old: cell.text, st: styles[cell.style] ?? {}, list: cell.list };
    reveal(sel.a);
    input.value = bar.value = text ?? cell.text;
    showEditor(true);
    if (document.activeElement !== field) field.focus({ preventScroll: true });
    if (field === input) input.setSelectionRange(input.value.length, input.value.length);
    place(); api.onEditing(true); changed();
  }
  function size() {
    const st = edit.st, away = edit.s !== s, q = away ? [HW, HEAD, HW + 100, HEAD + 24] : box4(origin(edit.at)), W = scroll.clientWidth;
    input.style.font = font({ ...st, underline: false }); input.style.visibility = away ? "hidden" : "";
    input.style.background = st.fill || ""; input.style.color = st.fill || st.color ? ink(st.color, st.fill) : "";
    ctx.font = input.style.font;
    const need = Math.max(...input.value.split("\n").map((l) => ctx.measureText(l).width)) + 22, max = Math.max(120, W - q[0] - 6);
    input.style.width = `${Math.min(max, Math.max(q[2] - q[0] + 1, st.wrap ? 0 : need))}px`;
    input.style.minHeight = `${q[3] - q[1] + 1}px`; input.style.height = "0"; input.style.height = `${Math.min(input.scrollHeight + 2, scroll.clientHeight * 0.6)}px`;
  }
  function changed() {
    if (!edit) return;
    const v = edit.field.value;
    for (const f of fields) if (f !== edit.field) f.value = v;
    refs = v.startsWith("=") ? api.q({ q: "refs", s: edit.s, text: v }) : [];
    size(); draw(); api.onType(edit, edit.field);
  }
  function stop() { edit = null; point = null; refs = []; showEditor(false); api.onEditing(false); draw(); focus(); }
  function commit(after, fill) {
    if (!edit) return true;
    const { at, old, s: home } = edit, text = edit.field.value;
    if (text !== old || fill) {
      if (!api.enter(home, at, text, fill ? sel.rects : [])) { edit?.field.focus(); return false; }
    }
    stop();
    if (home !== s) api.goSheet(home);
    after?.();
    return true;
  }
  function cancel() { const home = edit.s; stop(); if (home !== s) api.goSheet(home); api.onSelect(); }
  const canPoint = () => {
    const f = edit?.field;
    if (!f?.value.startsWith("=")) return false;
    if (point && f.selectionStart === point.end && f.value.slice(point.start, point.end) === point.text) return true;
    point = null;
    return /[=(;:+\-*/^&<>\\{@]\s*$/.test(f.value.slice(0, f.selectionStart));
  };
  function pointTo(a, h = a) {
    const f = edit.field, q = around(a, h), n = info.sheets[s].name;
    const m = mergeAt(q[0], q[1]), one = m && same(m, q) ? [q[0], q[1], q[0], q[1]] : q;
    const text = (edit.s === s ? "" : `${/^[\p{L}_][\p{L}\d_]*$/u.test(n) && !/^[a-z]{1,3}\d+$/i.test(n) ? n : `'${n.replaceAll("'", "''")}'`}!`) + rectName(one);
    const from = point?.start ?? f.selectionStart, to = point?.end ?? f.selectionEnd;
    f.setRangeText(text, from, to, "end");
    point = { start: from, end: from + text.length, text, a, h };
    changed(); reveal(h);
  }
  /** F4: A1 → $A$1 → A$1 → $A1. */
  function anchor() {
    const f = edit.field, at = f.selectionStart, re = /\$?[A-Z]{1,3}\$?\d+/gi;
    for (let m; (m = re.exec(f.value));) if (m.index <= at && at <= m.index + m[0].length) {
      const [, a, c, b, r] = /(\$?)([A-Z]+)(\$?)(\d+)/i.exec(m[0]), next = a && b ? `${c}$${r}` : b ? `$${c}${r}` : a ? `${c}${r}` : `$${c}$${r}`;
      f.setRangeText(next, m.index, m.index + m[0].length, "end"); changed(); return;
    }
  }
  const focus = () => { if (!touch.matches && !document.querySelector("dialog[open]")) input.focus({ preventScroll: true }); };
  for (const f of fields) {
    f.addEventListener("input", (e) => {
      if (!edit) { if (f === input && !input.value) return; const text = f.value; start(f === bar ? "edit" : "enter", text, f); return; }
      if (e.isComposing) { size(); return; }
      point = null; changed();
    });
    f.addEventListener("keydown", key);
    f.addEventListener("click", () => { if (edit?.field === f) { edit.mode = "edit"; point = null; } });
  }
  bar.addEventListener("focus", () => { if (!edit) start("edit", undefined, bar); else edit.field = bar; });
  input.addEventListener("focus", () => { if (edit && edit.field !== input) { edit.field = input; } });

  function key(e) {
    if (e.isComposing || !meta) return;
    const mod = api.mac ? e.metaKey : e.ctrlKey, shift = e.shiftKey, k = e.key;
    const go = (fn) => { e.preventDefault(); e.stopPropagation(); fn(); };
    const arrow = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }[k];
    if (edit) {
      if (api.complete(e)) return go(() => {});
      if (k === "Escape") return go(cancel);
      if (k === "Enter") {
        if (e.altKey || (mod && shift)) return go(() => { e.target.setRangeText("\n", e.target.selectionStart, e.target.selectionEnd, "end"); changed(); });
        return go(() => commit(mod ? null : () => walk(shift ? -1 : 1, 0), mod));
      }
      if (k === "Tab") return go(() => commit(() => walk(0, shift ? -1 : 1)));
      if (k === "F4") return go(anchor);
      if (k === "F2") return go(() => { edit.mode = edit.mode === "edit" ? "enter" : "edit"; });
      if (arrow && !e.altKey && edit.mode === "enter") {
        if (canPoint()) return go(() => {
          const base = point?.h ?? sel.a, next = mod ? jump(base, ...arrow) : step(base, ...arrow);
          pointTo(shift && point ? point.a : next, next);
        });
        return go(() => commit(() => walk(...arrow)));
      }
      return;
    }
    if (arrow && !e.altKey) return go(() => {
      tabCol = null;
      const from = shift ? sel.h : sel.a, to = mod ? jump(from, ...arrow) : step(from, ...arrow);
      if (shift) select(sel.a, to, { keep: true }); else select(to);
    });
    const page = Math.max(1, Math.floor((scroll.clientHeight - HEAD) / (rows.base * zoom)) - 1);
    switch (k) {
      case "Enter": if (mod) return; return go(() => walk(shift ? -1 : 1, 0));
      case "Tab": if (mod) return; return go(() => walk(0, shift ? -1 : 1));
      case "F2": return go(() => start("edit"));
      case "Escape": return go(() => { cut = null; found = null; draw(); api.onEscape(); });
      case "Delete": return go(() => api.act({ cmd: "clear", s, rects: sel.rects, what: "values" }));
      case "Backspace": return go(() => start("enter", ""));
      case "Home": return go(() => { const to = [mod ? 0 : sel.h[0], 0]; shift ? select(sel.a, to, { keep: true }) : select(to); });
      case "End": return go(() => { const to = [mod ? Math.max(0, meta.extent[0] - 1) : sel.h[0], Math.max(0, meta.extent[1] - 1)]; shift ? select(sel.a, to, { keep: true }) : select(to); });
      case "PageDown": case "PageUp": if (mod) return go(() => api.nextSheet(k === "PageDown" ? 1 : -1)); return go(() => {
        const d = k === "PageDown" ? page : -page, to = [Math.max(0, Math.min(MAX_R - 1, sel.h[0] + d)), sel.h[1]];
        scroll.scrollTop += d * rows.base * zoom; shift ? select(sel.a, to, { keep: true }) : select(to);
      });
      case " ": if (mod) return go(() => selectRect([0, sel.rects[0][1], MAX_R - 1, sel.rects[0][3]], false)); if (shift) return go(() => selectRect([sel.rects[0][0], 0, sel.rects[0][2], MAX_C - 1], false));
    }
    if (mod && !e.altKey && k.toLowerCase() === "a") return go(selectAll);
    if (mod && !e.altKey && !shift && k.toLowerCase() === "d") return go(() => fillFrom("down"));
    if (mod && !e.altKey && !shift && k.toLowerCase() === "r") return go(() => fillFrom("right"));
  }
  function fillFrom(way) {
    const q = [...sel.rects[0]];
    if (way === "down") { if (q[0] === q[2]) { if (!q[0]) return; q[0]--; } api.act({ cmd: "fill", s, from: [q[0], q[1], q[0], q[3]], to: q, copy: true }); }
    else { if (q[1] === q[3]) { if (!q[1]) return; q[1]--; } api.act({ cmd: "fill", s, from: [q[0], q[1], q[2], q[1]], to: q, copy: true }); }
  }
  function selectAll() {
    const q = api.q({ q: "region", s, at: sel.a });
    const all = [0, 0, MAX_R - 1, MAX_C - 1], a = sel.a;
    sel = { a, h: [q[2], q[3]], rects: [same(q, sel.rects[0]) || same(q, origin(a)) ? all : q] };
    draw(); api.onSelect();
  }

  // ── Punteros ───────────────────────────────────────────────
  function hit(e, slack = 4) {
    const b = scroll.getBoundingClientRect(), x = e.clientX - b.left, y = e.clientY - b.top;
    if (x > scroll.clientWidth || y > scroll.clientHeight) return null;
    const [fr, fc] = freeze(), fx = HW + cols.pos(fc) * zoom, fy = HEAD + rows.pos(fr) * zoom;
    const cx = (Math.max(x, HW) - HW + (x < fx ? 0 : scroll.scrollLeft)) / zoom, cy = (Math.max(y, HEAD) - HEAD + (y < fy ? 0 : scroll.scrollTop)) / zoom, r = rows.at(cy), c = cols.at(cx), o = { x, y, r, c };
    const near = (axis, i, p) => { const z = axis.pos(i + 1) * zoom, a = axis.pos(i) * zoom; p *= zoom; return z - p <= slack ? i : i > 0 && p - a < slack ? (axis.size(i - 1) ? i - 1 : prev(axis, i)) : -1; };
    const prev = (axis, i) => i - 1;
    if (x < HW && y < HEAD) return { ...o, kind: "corner" };
    if (y < HEAD) { const i = near(cols, c, cx); return { ...o, kind: i >= 0 ? "colsize" : "col", i }; }
    if (x < HW) { const i = near(rows, r, cy); return { ...o, kind: i >= 0 ? "rowsize" : "row", i }; }
    if (sel.rects.length === 1 && !edit && !touch.matches) { const q = box4(sel.rects[0]); if (Math.abs(x - q[2]) < 6 && Math.abs(y - q[3]) < 6) return { ...o, kind: "fill" }; }
    const f = meta.filter?.range;
    if (f && r === f[0] && c >= f[1] && c <= f[3] && X(c) + cols.size(c) * zoom - x < 22 && Y(r) + rows.size(r) * zoom - y < 22) return { ...o, kind: "filter" };
    return { ...o, kind: "cell" };
  }
  let press = 0, tapped = null;
  scroll.addEventListener("pointerdown", (e) => {
    const h = hit(e);
    if (!h || !meta) return;
    if (e.pointerType !== "mouse") {
      clearTimeout(press);
      press = setTimeout(() => { press = 0; tapped = "menu"; menu(e, hit(e)); }, 520);
      tapped = null;
      return;
    }
    if (e.button === 2) return;
    e.preventDefault();
    if (e.button !== 0) return;
    if (edit) {
      if (h.kind === "cell" && canPoint()) { drag = { kind: "point", a: [h.r, h.c] }; pointTo(drag.a); scroll.setPointerCapture(e.pointerId); return; }
      if (!commit()) return;
    }
    focus();
    scroll.setPointerCapture(e.pointerId);
    down(h, e);
  });
  function down(h, e) {
    const mod = e.ctrlKey || e.metaKey;
    tabCol = null; found = null;
    if (h.kind === "corner") return selectRect([0, 0, MAX_R - 1, MAX_C - 1], false);
    if (h.kind === "filter") return api.onFilter(h.c - meta.filter.range[1], e.clientX, e.clientY);
    if (h.kind === "col" || h.kind === "row") {
      const col = h.kind === "col", i = col ? h.c : h.r;
      const from = e.shiftKey ? sel.a[col ? 1 : 0] : i;
      drag = { kind: h.kind, from, add: mod };
      band(col, from, i, mod); return;
    }
    if (h.kind === "colsize" || h.kind === "rowsize") {
      const col = h.kind === "colsize", axis = col ? cols : rows;
      drag = { kind: h.kind, i: h.i, start: col ? e.clientX : e.clientY, size: axis.size(h.i) }; return;
    }
    if (h.kind === "fill") { drag = { kind: "fill", from: sel.rects[0] }; return; }
    drag = { kind: "cell" };
    if (e.shiftKey) select(sel.a, [h.r, h.c], { keep: true, show: false }); else select([h.r, h.c], undefined, { add: mod, show: false });
  }
  function band(col, a, b, add, keep) {
    const q = col ? [0, Math.min(a, b), MAX_R - 1, Math.max(a, b)] : [Math.min(a, b), 0, Math.max(a, b), MAX_C - 1];
    const [r0, c0] = spans().map((x) => x.at(-1).a);
    sel = { a: col ? [r0 && meta.freeze[0] ? 0 : r0, a] : [a, c0 && meta.freeze[1] ? 0 : c0], h: col ? [MAX_R - 1, b] : [b, MAX_C - 1], rects: add && !keep ? [...sel.rects, q] : [...(keep ? sel.rects.slice(0, -1) : []), q] };
    draw(); api.onSelect();
  }
  let last = null, auto = 0;
  function move(e) {
    last = e;
    const b = scroll.getBoundingClientRect(), W = scroll.clientWidth, H = scroll.clientHeight;
    // Al pasar del borde la hoja avanza sola.
    const vx = e.clientX - b.left > W - 6 ? 1 : e.clientX - b.left < HW && drag.kind !== "row" ? -1 : 0, vy = e.clientY - b.top > H - 6 ? 1 : e.clientY - b.top < HEAD && drag.kind !== "col" ? -1 : 0;
    if ((vx || vy) && !/size/.test(drag.kind)) { auto ||= setInterval(() => { scroll.scrollBy(vx * 28, vy * 22); grow(); if (drag && last) follow(last); }, 40); } else { clearInterval(auto); auto = 0; }
    follow(e);
  }
  function follow(e) {
    const b = scroll.getBoundingClientRect(), p = { clientX: Math.max(b.left + (drag.kind === "col" ? 0 : HW + 1), Math.min(b.left + scroll.clientWidth - 2, e.clientX)), clientY: Math.max(b.top + (drag.kind === "row" ? 0 : HEAD + 1), Math.min(b.top + scroll.clientHeight - 2, e.clientY)) };
    if (drag.kind === "colsize" || drag.kind === "rowsize") {
      const col = drag.kind === "colsize", n = Math.max(3, Math.round(drag.size + ((col ? e.clientX : e.clientY) - drag.start) / zoom)), axis = col ? cols : rows;
      drag.now = n;
      const lines = { ...axis.lines, [drag.i]: { ...axis.lines[drag.i], hidden: false, size: n } };
      if (col) cols = new Axis(cols.base, lines, MAX_C); else rows = new Axis(rows.base, lines, MAX_R);
      return draw();
    }
    const h = hit(p, 0);
    if (!h) return;
    if (drag.kind === "point") return pointTo(drag.a, [h.r, h.c]);
    if (drag.kind === "col" || drag.kind === "row") return band(drag.kind === "col", drag.from, drag.kind === "col" ? h.c : h.r, false, true);
    if (drag.kind === "fill") {
      const f = drag.from, dr = h.r > f[2] ? h.r - f[2] : h.r < f[0] ? h.r - f[0] : 0, dc = h.c > f[3] ? h.c - f[3] : h.c < f[1] ? h.c - f[1] : 0;
      drag.to = Math.abs(dr) * 24 >= Math.abs(dc) * 80 ? [Math.min(f[0], h.r), f[1], Math.max(f[2], h.r), f[3]] : [f[0], Math.min(f[1], h.c), f[2], Math.max(f[3], h.c)];
      return draw();
    }
    if (h.r !== sel.h[0] || h.c !== sel.h[1]) select(sel.a, [h.r, h.c], { keep: true, show: false });
  }
  scroll.addEventListener("pointermove", (e) => {
    if (press && Math.hypot(e.movementX, e.movementY) > 6) { clearTimeout(press); press = 0; }
    if (drag) return move(e);
    if (e.pointerType !== "mouse" || !meta) return;
    const h = hit(e);
    scroll.style.cursor = { colsize: "col-resize", rowsize: "row-resize", fill: "crosshair", filter: "pointer", col: "default", row: "default", corner: "default" }[h?.kind] ?? "cell";
  });
  function up(e) {
    clearTimeout(press); press = 0; clearInterval(auto); auto = 0;
    const d = drag; drag = null;
    if (!d) return;
    if (d.now !== undefined) {
      const col = d.kind === "colsize", k = col ? 1 : 0, spans = sel.rects.filter((q) => (col ? q[2] - q[0] === MAX_R - 1 : q[3] - q[1] === MAX_C - 1) && d.i >= q[k] && d.i <= q[k + 2]).map((q) => [q[k], q[k + 2]]);
      api.act({ cmd: "size", s, rows: !col, spans: spans.length ? spans : [[d.i, d.i]], size: d.now });
    }
    if (d.to && !same(d.to, d.from)) {
      const f = d.from, t = d.to, smaller = t[2] - t[0] < f[2] - f[0] || t[3] - t[1] < f[3] - f[1];
      if (!smaller && api.act({ cmd: "fill", s, from: f, to: t, copy: e?.ctrlKey || e?.metaKey })) selectRect(t, false);
    }
    draw();
  }
  scroll.addEventListener("pointerup", up); scroll.addEventListener("pointercancel", up);
  scroll.addEventListener("click", (e) => {
    if (e.pointerType === "mouse" || !e.pointerType) return;
    if (tapped === "menu") return;
    const h = hit(e);
    if (!h) return;
    if (edit) { if (h.kind === "cell" && canPoint()) return pointTo([h.r, h.c]); if (!commit()) return; }
    if (h.kind === "cell" && same(sel.rects[0], origin([h.r, h.c])) && sel.rects.length === 1) return start("edit");
    down({ ...h, kind: h.kind.replace("size", "") }, e); drag = null;
  });
  scroll.addEventListener("dblclick", (e) => {
    const h = hit(e);
    if (!h || (e.pointerType && e.pointerType !== "mouse")) return;
    if (h.kind === "colsize") return api.autofit([h.i]);
    if (h.kind === "rowsize") return api.act({ cmd: "size", s, rows: true, spans: [[h.i, h.i]], size: null });
    if (h.kind === "fill") {
      // Rellena hasta donde llega la columna de al lado.
      const f = sel.rects[0], side = [f[1] - 1, f[3] + 1].find((c) => c >= 0 && api.q({ q: "stats", s, rects: [[f[2], c, f[2] + 1, c]] }).count === 2);
      if (side === undefined) return;
      const [end] = api.q({ q: "jump", s, at: [f[2], side], dr: 1, dc: 0 }), to = [f[0], f[1], end, f[3]];
      if (end > f[2] && api.act({ cmd: "fill", s, from: f, to })) selectRect(to, false);
      return;
    }
    if (h.kind === "cell" && !edit) start("edit");
  });
  function menu(e, h) {
    if (!h) return;
    if (edit && !commit()) return;
    const kind = h.kind.startsWith("col") ? "col" : h.kind.startsWith("row") ? "row" : "cell", k = kind === "col" ? h.c : h.r;
    if (kind === "cell" ? !sel.rects.some((q) => inside(q, h.r, h.c)) : !sel.rects.some((q) => kind === "col" ? q[2] === MAX_R - 1 && k >= q[1] && k <= q[3] : q[3] === MAX_C - 1 && k >= q[0] && k <= q[2])) { if (kind === "cell") select([h.r, h.c], undefined, { show: false }); else band(kind === "col", k, k); }
    api.onMenu(e.clientX, e.clientY, h.kind === "corner" ? "cell" : kind);
  }
  scroll.addEventListener("contextmenu", (e) => { e.preventDefault(); clearTimeout(press); if (tapped !== "menu") { if (e.pointerType === "touch") tapped = "menu"; menu(e, hit(e)); } });
  scroll.addEventListener("scroll", () => { clearTimeout(press); press = 0; grow(); draw(); api.onScroll?.(); }, { passive: true });
  scroll.addEventListener("wheel", (e) => { if (e.ctrlKey) { e.preventDefault(); api.zoom(e.deltaY < 0 ? 0.1 : -0.1); } }, { passive: false });
  grips.forEach((g, i) => {
    g.addEventListener("pointerdown", (e) => { e.preventDefault(); g.setPointerCapture(e.pointerId); const q = sel.rects[0]; sel = { ...sel, a: i ? [q[0], q[1]] : [q[2], q[3]], h: i ? [q[2], q[3]] : [q[0], q[1]] }; drag = { kind: "cell" }; });
    g.addEventListener("pointermove", (e) => drag && move(e));
    g.addEventListener("pointerup", up); g.addEventListener("pointercancel", up);
  });
  new ResizeObserver(() => { if (meta) { grow(); draw(); if (edit) reveal(edit.at); } }).observe(scroll);

  /** Ancho que necesita cada columna, o alto de cada fila, para lo que contiene. */
  function widths(list) {
    const z = zoom; zoom = 1;
    const got = api.q({ q: "longest", s, cols: list }), out = [];
    got.forEach((texts, i) => {
      let w = 0;
      for (const [t, n] of texts) { ctx.font = font(styles[n] ?? {}); w = Math.max(w, ...t.split("\n").map((l) => ctx.measureText(l).width + (styles[n]?.indent ?? 0) * 9)); }
      if (w) out.push([list[i], Math.min(600, Math.ceil(w) + 12 + (meta.filter && list[i] >= meta.filter.range[1] && list[i] <= meta.filter.range[3] ? 18 : 0))]);
    });
    zoom = z;
    return out;
  }
  function heights(from, to) {
    const z = zoom; zoom = 1;
    const out = [], cells = api.q({ q: "view", s, rects: [[from, 0, to, Math.min(120, Math.max(0, meta.extent[1] - 1))]] }), need = new Map();
    for (const cell of cells) {
      if (cell[2] === "" || mergeAt(cell[0], cell[1])) continue;
      const st = styleOf(cell); ctx.font = font(st);
      need.set(cell[0], Math.max(need.get(cell[0]) ?? 0, Math.ceil(lines(cell[2], st, cols.size(cell[1]) - 8 - (st.indent ?? 0) * 9).length * pt(st) * 1.28 + 5)));
    }
    for (const [r, h] of need) if (h > rows.size(r) && rows.size(r)) out.push([r, h]);
    zoom = z;
    return out;
  }

  return {
    setBook, draw, refresh() { cache.key = ""; draw(); }, select, selectRect, start, commit, cancel, changed, widths, heights, focus, pointTo, reveal,
    get sel() { return sel; }, get sheet() { return s; }, get meta() { return meta; }, get info() { return info; }, get editing() { return edit; }, get styles() { return styles; },
    get cols() { return cols; }, get rows() { return rows; }, X, Y, scroll,
    setCut(q) { cut = q ? { s, rect: q } : null; draw(); }, setFound(f) { found = f; draw(); },
    setTheme(t) { theme = t; folded = new Map(); draw(); },
    setZoom(z) { const k = z / zoom, y = scroll.scrollTop * k, x = scroll.scrollLeft * k; zoom = z; if (meta) { limit = [0, 0]; grow(y, x); scroll.scrollTo(x, y); draw(); } },
    memory() { if (!meta) return {}; views.set(meta.id, { sel, x: scroll.scrollLeft, y: scroll.scrollTop }); return Object.fromEntries(views); },
    limits: [MAX_R, MAX_C], HEAD, get left() { return HW; },
  };
}
