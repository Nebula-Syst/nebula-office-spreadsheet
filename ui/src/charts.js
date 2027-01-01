// Gráficos en SVG a partir de los datos que devuelve el motor.
const LIGHT = ["#0b8aa3", "#f47230", "#6a4ce2", "#f2a600", "#ee7fac", "#008a17", "#257de0", "#ec4647"];
const DARK = ["#1fa3bd", "#e76624", "#9887ef", "#d28e05", "#e24d8b", "#0aac23", "#338ced", "#eb6263"];
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const cut = (s, n) => s.length > n ? `${s.slice(0, Math.max(1, n - 1))}…` : s;
const short = (n) => {
  const a = Math.abs(n), f = (x, u) => `${x.toLocaleString("es", { maximumFractionDigits: 1 })}${u}`;
  return a >= 1e9 ? f(n / 1e9, " mM") : a >= 1e6 ? f(n / 1e6, " M") : a >= 1e4 ? f(n / 1e3, " mil") : n.toLocaleString("es", { maximumFractionDigits: a && a < 1 ? 3 : 2 });
};
function ticks(lo, hi, n) {
  if (lo === hi) { lo = Math.min(0, lo); hi = hi || 1; if (lo === hi) hi = lo + 1; }
  const raw = (hi - lo) / n, p = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 2.5, 5, 10].find((k) => k * p >= raw - 1e-12) * p;
  const out = [];
  for (let v = Math.floor(lo / step + 1e-9) * step; out.length < 30; v += step) { out.push(+v.toPrecision(12)); if (v >= hi - step * 1e-9) break; }
  return out;
}

/** Devuelve el SVG de un gráfico. `chart` es su configuración y `data`, sus valores. */
export function drawChart(chart, data, W, H, dark) {
  const colors = dark ? DARK : LIGHT, col = (i) => colors[i % 8];
  const round = chart.kind === "pie" || chart.kind === "doughnut";
  // Más de ocho series no se distinguen por color: las demás se avisan.
  const series = data.series.slice(0, 8), extra = data.series.length - series.length;
  const text = (x, y, t, more = "") => `<text x="${x}" y="${y}" ${more}>${esc(t)}</text>`;
  let o = "", top = 14;
  if (chart.title) { o += text(16, 25, cut(chart.title, Math.floor((W - 32) / 7.6)), 'class="title"'); top = 40; }
  const legend = round ? data.labels.slice(0, series[0]?.values.length ?? 0) : series.length > 1 ? series.map((s, i) => s.name || `Serie ${i + 1}`) : [];
  let bottom = H - 12;
  if (legend.length) {
    const rows = [[]];
    let x = 16;
    for (let i = 0; i < Math.min(legend.length, round ? 12 : 8); i++) {
      const t = cut(legend[i] || "(vacío)", 18), w = t.length * 6.3 + 26;
      if (x + w > W - 12 && rows.at(-1).length) { if (rows.length === 2) break; rows.push([]); x = 16; }
      rows.at(-1).push([x, t, i]); x += w;
    }
    bottom -= rows.length * 18 + 2;
    rows.forEach((r, j) => r.forEach(([x, t, i]) => { const y = bottom + 16 + j * 18; o += `<rect x="${x}" y="${y - 9}" width="10" height="10" rx="3" fill="${col(i)}"/>${text(x + 15, y, t)}`; }));
  }
  if (extra > 0) o += text(W - 12, 25, `y ${extra} más`, 'text-anchor="end"');
  const nums = series.flatMap((s) => s.values).filter((v) => v !== null);
  if (!nums.length) return wrap(o + text(W / 2, H / 2, "Sin números que dibujar", 'text-anchor="middle"'));

  if (round) {
    const v = series[0].values.map((x) => Math.max(0, x ?? 0)), total = v.reduce((a, b) => a + b, 0);
    if (!total) return wrap(o + text(W / 2, H / 2, "Sin números que dibujar", 'text-anchor="middle"'));
    const r = Math.max(20, Math.min(W - 40, bottom - top) / 2 - 4), cx = W / 2, cy = (top + bottom) / 2, hole = chart.kind === "doughnut" ? r * 0.6 : 0;
    let a = -Math.PI / 2;
    v.forEach((x, i) => {
      if (!x) return;
      const share = x / total, z = a + Math.min(share, 0.99999) * 2 * Math.PI, big = share > 0.5 ? 1 : 0;
      const p = (q, k) => `${(cx + Math.cos(q) * k).toFixed(2)} ${(cy + Math.sin(q) * k).toFixed(2)}`;
      const pct = `${(share * 100).toLocaleString("es", { maximumFractionDigits: 1 })} %`;
      o += `<path class="mark gap" d="M${p(a, r)}A${r} ${r} 0 ${big} 1 ${p(z, r)}${hole ? `L${p(z, hole)}A${hole} ${hole} 0 ${big} 0 ${p(a, hole)}Z` : `L${cx} ${cy}Z`}" fill="${col(i)}" data-tip="${esc(`${data.labels[i] ?? ""}\n${series[0].text[i]} · ${pct}`)}"/>`;
      if (share > 0.07 && r > 50) { const m = (a + z) / 2, k = hole ? r * 0.8 : r * 0.68; o += `<text class="on" x="${cx + Math.cos(m) * k}" y="${cy + Math.sin(m) * k + 4}" text-anchor="middle"${[1, 3, 4].includes(i % 8) ? ' style="fill:#0b0b0b"' : ""}>${Math.round(share * 100)} %</text>`; }
      a = z;
    });
    return wrap(o);
  }

  const n = Math.max(...series.map((s) => s.values.length)), flat = chart.kind === "bar", scatter = chart.kind === "scatter", stacked = chart.stacked && ["column", "bar", "area"].includes(chart.kind);
  let lo = Math.min(...nums), hi = Math.max(...nums);
  if (stacked) { lo = 0; hi = 0; for (let i = 0; i < n; i++) { let a = 0, b = 0; for (const s of series) { const v = s.values[i] ?? 0; if (v > 0) a += v; else b += v; } hi = Math.max(hi, a); lo = Math.min(lo, b); } }
  if (!scatter && !(chart.kind === "line" && lo > 0 && (hi - lo) < hi * 0.15)) { lo = Math.min(0, lo); hi = Math.max(0, hi); }
  const T = ticks(lo, hi, flat ? Math.max(2, Math.floor(W / 90)) : Math.max(2, Math.floor((bottom - top) / 42)));
  [lo, hi] = [T[0], T.at(-1)];
  const labels = data.labels.slice(0, n), lab = T.map(short);
  const left = 18 + (flat ? Math.min(W * 0.32, Math.max(...labels.map((l) => l.length)) * 6.2) : Math.max(...lab.map((l) => l.length)) * 6.2);
  const right = W - 16, base = bottom - 20;
  const val = flat ? (v) => left + (v - lo) / (hi - lo) * (right - left) : (v) => base - (v - lo) / (hi - lo) * (base - top);
  for (const [i, t] of T.entries()) {
    const p = Math.round(val(t)) + 0.5, zero = t === 0 ? " zero" : "";
    o += flat ? `<path class="grid${zero}" d="M${p} ${top}V${base}"/>${text(p, base + 16, lab[i], 'text-anchor="middle"')}` : `<path class="grid${zero}" d="M${left} ${p}H${right}"/>${text(left - 7, p + 4, lab[i], 'text-anchor="end"')}`;
  }
  const tip = (s, i) => esc(`${labels[i] ?? ""}\n${s.name ? `${s.name}: ` : ""}${s.text[i]}`);

  if (scatter) {
    const xs = data.x.length && data.x.some((x) => x !== null) ? data.x : Array.from({ length: n }, (_, i) => i + 1), real = xs.filter((x) => x !== null);
    const X = ticks(Math.min(...real), Math.max(...real), Math.max(2, Math.floor((right - left) / 80))), px = (v) => left + (v - X[0]) / (X.at(-1) - X[0]) * (right - left);
    for (const t of X) o += text(px(t), base + 16, short(t), 'text-anchor="middle"');
    series.forEach((s, k) => s.values.forEach((v, i) => { if (v !== null && xs[i] != null) o += `<circle class="mark gap" cx="${px(xs[i]).toFixed(1)}" cy="${val(v).toFixed(1)}" r="4.5" fill="${col(k)}" data-tip="${esc(`${s.name || "Punto"}\n${short(xs[i])}; ${s.text[i]}`)}"/>`; }));
    return wrap(o);
  }
  const span = (flat ? base - top : right - left) / n, along = flat ? top : left;
  // Etiquetas del eje: solo las que caben.
  const room = flat ? span / 15 : span / (Math.min(12, Math.max(...labels.map((l) => l.length), 1)) * 6.4 + 8), every = Math.max(1, Math.ceil(1 / room));
  labels.forEach((l, i) => { if (i % every) return; const at = along + span * (i + 0.5); o += flat ? text(left - 7, at + 4, cut(l, Math.floor((left - 14) / 6)), 'text-anchor="end"') : text(at, base + 16, cut(l, Math.max(3, Math.floor(span * every / 6.4))), 'text-anchor="middle"'); });

  if (chart.kind === "line" || chart.kind === "area") {
    const x = (i) => left + span * (i + 0.5), sum = Array(n).fill(0);
    series.forEach((s, k) => {
      let run = [];
      const runs = [run];
      s.values.forEach((v, i) => { if (v === null && !stacked) { run = []; runs.push(run); return; } const from = stacked ? sum[i] : 0; if (stacked) sum[i] += v ?? 0; run.push([x(i), val(stacked ? sum[i] : v), val(from)]); });
      for (const r of runs) {
        if (!r.length) continue;
        const line = r.map((p) => `${p[0].toFixed(1)} ${p[1].toFixed(1)}`).join("L");
        if (chart.kind === "area") o += `<path d="M${line}L${[...r].reverse().map((p) => `${p[0].toFixed(1)} ${p[2].toFixed(1)}`).join("L")}Z" fill="${col(k)}" fill-opacity="${stacked ? 0.75 : 0.18}"/>`;
        o += r.length === 1 ? `<circle cx="${r[0][0]}" cy="${r[0][1]}" r="4" fill="${col(k)}"/>` : `<path d="M${line}" fill="none" stroke="${col(k)}" stroke-width="2" stroke-linejoin="round"/>`;
      }
    });
    // Una franja por categoría enseña todos sus valores.
    for (let i = 0; i < n; i++) o += `<rect class="band" x="${left + span * i}" y="${top}" width="${span}" height="${base - top}" data-x="${x(i)}" data-tip="${esc(`${labels[i] ?? ""}\n${series.map((s) => `${s.name ? `${s.name}: ` : ""}${s.text[i] ?? ""}`).join("\n")}`)}"/>`;
    return wrap(o);
  }
  const lanes = stacked ? 1 : series.length, thick = Math.max(1, Math.min(48, (span * 0.72) / lanes - (lanes > 1 ? 2 : 0))), pack = thick * lanes + (lanes - 1) * 2;
  for (let i = 0; i < n; i++) {
    let up = 0, down = 0;
    series.forEach((s, k) => {
      const v = s.values[i];
      if (!v) return;
      const from = stacked ? (v > 0 ? up : down) : 0, to = from + v;
      if (stacked) { if (v > 0) up = to; else down = to; }
      const a = along + span * (i + 0.5) - pack / 2 + (stacked ? 0 : k * (thick + 2)), p = val(Math.max(lo, Math.min(hi, from))), q = val(to), len = Math.abs(q - p) - (stacked && from ? 2 : 0), rad = Math.min(4, thick / 2, len);
      if (len <= 0) return;
      const start = q > p ? q - len : q + len, dir = Math.sign(q - start) || 1;
      const d = flat ? `M${start} ${a}H${q - dir * rad}Q${q} ${a} ${q} ${a + rad}V${a + thick - rad}Q${q} ${a + thick} ${q - dir * rad} ${a + thick}H${start}Z` : `M${a} ${start}V${q - dir * rad}Q${a} ${q} ${a + rad} ${q}H${a + thick - rad}Q${a + thick} ${q} ${a + thick} ${q - dir * rad}V${start}Z`;
      o += `<path class="mark" d="${d}" fill="${col(k)}" data-tip="${tip(s, i)}"/>`;
    });
  }
  return wrap(o);

  function wrap(body) { return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="${esc(chart.title || "Gráfico")}">${body}</svg>`; }
}
