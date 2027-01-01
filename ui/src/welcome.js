// Libro de ejemplo que se crea la primera vez.
const rows = [
  ["Categoría", "Previsto", "Gastado", "Queda", "% usado"],
  ["Vivienda", 780, 780], ["Comida", 320, 286.4], ["Transporte", 90, 104.2], ["Suministros", 140, 118.75], ["Ocio", 120, 73.5], ["Ahorro", 250, 250],
];
export function welcome() {
  const list = [], put = (r, c, text) => list.push({ cmd: "enter", s: 0, at: [r, c], text: String(text).replace(/^(-?\d+)\.(\d+)$/, "$1,$2") });
  const style = (rect, set) => list.push({ cmd: "style", s: 0, rects: [rect], set });
  list.push({ cmd: "sheetRename", s: 0, name: "Presupuesto" });
  put(0, 0, "Presupuesto del mes"); put(1, 0, "Un ejemplo para probar: cambia cualquier número y todo se recalcula.");
  rows.forEach((row, i) => { row.forEach((v, c) => put(3 + i, c, v)); if (i) { put(3 + i, 3, `=B${4 + i}-C${4 + i}`); put(3 + i, 4, `=C${4 + i}/B${4 + i}`); } });
  put(10, 0, "Total"); for (const [c, l] of [[1, "B"], [2, "C"], [3, "D"]]) put(10, c, `=SUMA(${l}5:${l}10)`); put(10, 4, "=C11/B11");
  style([0, 0, 0, 0], { bold: true, size: 32 }); style([1, 0, 1, 0], { color: "#617178" });
  style([3, 0, 3, 4], { bold: true, fill: "#0a6c86", color: "#ffffff" }); style([3, 1, 3, 4], { align: "right" });
  style([4, 1, 10, 3], { num: '#,##0.00\\ "€"' }); style([4, 4, 10, 4], { num: "0%" }); style([10, 0, 10, 4], { bold: true });
  list.push({ cmd: "border", s: 0, rects: [[10, 0, 10, 4]], sides: "top", line: "medium #0a6c86" });
  list.push({ cmd: "sizes", s: 0, rows: false, sizes: [[0, 130], [1, 104], [2, 104], [3, 104], [4, 84]] }, { cmd: "sizes", s: 0, rows: true, sizes: [[0, 32]] });
  list.push({ cmd: "ruleSet", s: 0, i: null, rule: { ranges: [[4, 4, 9, 4]], kind: "cell", op: ">", a: "100%", b: "", style: { fill: "#fde2df", color: "#8f1d1c" }, colors: [] } });
  list.push({ cmd: "chartAdd", s: 0, rect: [3, 0, 9, 2], kind: "column", x: 0, y: 286 }, { cmd: "chartSet", s: 0, id: 1, set: { title: "Previsto y gastado", w: 526, h: 280 } });
  return { cmd: "batch", list };
}
