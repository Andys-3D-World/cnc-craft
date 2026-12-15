/**
 * Zwillings-Daten für native/src/stepocct.rs: kleine, selbst geschriebene STEP-Dateien, gerechnet mit der
 * ORIGINAL-Seite der App (public/occt/occt-import-js.js + .wasm, genau wie cnc-step-worker.js) in node.
 *   node native/tests/step-fixtures.ts            schreibt native/tests/fixtures/step-twins.json
 *   node native/tests/step-fixtures.ts viele.step 400    schreibt eine große Datei zum Zeitmessen (mehr Teile)
 */
import { writeFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const occtDir = join(here, "../../public/occt");
/** STEP_PARAMS aus src/importers/meshImport.ts (steht dort als Konstante; hier geprüft) */
const PARAMS = { linearUnit: "millimeter", linearDeflectionType: "bounding_box_ratio", linearDeflection: 0.0005, angularDeflection: 0.1 };
const src = readFileSync(join(here, "../../src/importers/meshImport.ts"), "utf8");
if (!src.includes('linearUnit: "millimeter", linearDeflectionType: "bounding_box_ratio", linearDeflection: 0.0005, angularDeflection: 0.1')) throw new Error("STEP_PARAMS geändert");

type P3 = [number, number, number];
/** STEP schreibt Kommazahlen immer mit Punkt */
const r = (x: number) => (Number.isInteger(x) ? `${x}.` : String(x));

class Step {
  lines: string[] = [];
  add(s: string): string { this.lines.push(`#${this.lines.length + 1}=${s};`); return `#${this.lines.length}`; }
  pt(p: P3) { return this.add(`CARTESIAN_POINT('',(${p.map(r).join(",")}))`); }
  dir(p: P3) { return this.add(`DIRECTION('',(${p.map(r).join(",")}))`); }
  axis(o: P3, z: P3, x: P3) { return this.add(`AXIS2_PLACEMENT_3D('',${this.pt(o)},${this.dir(z)},${this.dir(x)})`); }
  vertex(p: P3) { return this.add(`VERTEX_POINT('',${this.pt(p)})`); }
  line(a: string, b: string, p: P3, q: P3) {
    const d: P3 = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    const n = Math.hypot(...d);
    const v = this.add(`VECTOR('',${this.dir([d[0] / n, d[1] / n, d[2] / n])},1.)`);
    return this.add(`EDGE_CURVE('',${a},${b},${this.add(`LINE('',${this.pt(p)},${v})`)},.T.)`);
  }
  loop(edges: [string, boolean][]) {
    const l = edges.map(([e, f]) => this.add(`ORIENTED_EDGE('',*,*,${e},${f ? ".T." : ".F."})`));
    return this.add(`EDGE_LOOP('',(${l.join(",")}))`);
  }
  face(surface: string, loops: string[], same = true) {
    const b = loops.map((l, i) => this.add(`${i ? "FACE_BOUND" : "FACE_OUTER_BOUND"}('',${l},.T.)`));
    return this.add(`ADVANCED_FACE('',(${b.join(",")}),${surface},${same ? ".T." : ".F."})`);
  }
  solid(name: string, faces: string[]) {
    return this.add(`MANIFOLD_SOLID_BREP('${name}',${this.add(`CLOSED_SHELL('',(${faces.join(",")}))`)})`);
  }
  /** Quader, wahlweise mit rundem Durchgangsloch von oben nach unten */
  box(name: string, o: P3, s: P3, hole = 0) {
    const c = (i: number): P3 => [o[0] + (i & 1 ? s[0] : 0), o[1] + (i & 2 ? s[1] : 0), o[2] + (i & 4 ? s[2] : 0)];
    const v = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => this.vertex(c(i)));
    const edges = new Map<string, string>();
    const edge = (a: number, b: number): [string, boolean] => {
      const k = `${Math.min(a, b)}-${Math.max(a, b)}`;
      if (!edges.has(k)) edges.set(k, this.line(v[Math.min(a, b)], v[Math.max(a, b)], c(Math.min(a, b)), c(Math.max(a, b))));
      return [edges.get(k)!, a < b];
    };
    const bore = hole ? this.circles([o[0] + s[0] / 2, o[1] + s[1] / 2, o[2]], hole, s[2]) : null;
    // Ecken gegen den Uhrzeigersinn von außen, Normale, Richtung X
    const sides: [number[], P3, P3][] = [
      [[0, 2, 3, 1], [0, 0, -1], [1, 0, 0]], [[4, 5, 7, 6], [0, 0, 1], [1, 0, 0]], [[0, 1, 5, 4], [0, -1, 0], [1, 0, 0]],
      [[2, 6, 7, 3], [0, 1, 0], [1, 0, 0]], [[0, 4, 6, 2], [-1, 0, 0], [0, 1, 0]], [[1, 3, 7, 5], [1, 0, 0], [0, 1, 0]],
    ];
    const faces = sides.map(([q, n, x], i) => {
      const loops = [this.loop(q.map((a, k) => edge(a, q[(k + 1) % 4])))];
      if (bore && i < 2) loops.push(this.loop([[i ? bore.top : bore.bottom, i === 0]]));
      return this.face(this.add(`PLANE('',${this.axis(c(q[0]), n, x)})`), loops);
    });
    if (bore) faces.push(this.face(bore.surface, [this.loop([[bore.bottom, false], [bore.seam, true], [bore.top, true], [bore.seam, false]])], false));
    return this.solid(name, faces);
  }
  circles(o: P3, rad: number, h: number) {
    const t: P3 = [o[0], o[1], o[2] + h];
    const a = this.vertex([o[0] + rad, o[1], o[2]]), b = this.vertex([t[0] + rad, t[1], t[2]]);
    const ring = (v: string, p: P3) => this.add(`EDGE_CURVE('',${v},${v},${this.add(`CIRCLE('',${this.axis(p, [0, 0, 1], [1, 0, 0])},${r(rad)})`)},.T.)`);
    return {
      bottom: ring(a, o), top: ring(b, t), seam: this.line(a, b, [o[0] + rad, o[1], o[2]], [t[0] + rad, t[1], t[2]]),
      surface: this.add(`CYLINDRICAL_SURFACE('',${this.axis(o, [0, 0, 1], [1, 0, 0])},${r(rad)})`),
    };
  }
  cylinder(name: string, o: P3, rad: number, h: number) {
    const c = this.circles(o, rad, h);
    return this.solid(name, [
      this.face(c.surface, [this.loop([[c.bottom, true], [c.seam, true], [c.top, false], [c.seam, false]])]),
      this.face(this.add(`PLANE('',${this.axis(o, [0, 0, -1], [1, 0, 0])})`), [this.loop([[c.bottom, false]])]),
      this.face(this.add(`PLANE('',${this.axis([o[0], o[1], o[2] + h], [0, 0, 1], [1, 0, 0])})`), [this.loop([[c.top, true]])]),
    ]);
  }
  /** Ring: eine Fläche mit zwei Nähten */
  torus(name: string, o: P3, big: number, small: number) {
    const v = this.vertex([o[0] + big + small, o[1], o[2]]);
    const e1 = this.add(`EDGE_CURVE('',${v},${v},${this.add(`CIRCLE('',${this.axis(o, [0, 0, 1], [1, 0, 0])},${r(big + small)})`)},.T.)`);
    const e2 = this.add(`EDGE_CURVE('',${v},${v},${this.add(`CIRCLE('',${this.axis([o[0] + big, o[1], o[2]], [0, -1, 0], [1, 0, 0])},${r(small)})`)},.T.)`);
    const s = this.add(`TOROIDAL_SURFACE('',${this.axis(o, [0, 0, 1], [1, 0, 0])},${r(big)},${r(small)})`);
    return this.solid(name, [this.face(s, [this.loop([[e1, true], [e2, true], [e1, false], [e2, false]])])]);
  }
  file(name: string, solids: string[], inch = false) {
    const mm = this.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
    let len = mm;
    if (inch) {
      const dim = this.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
      const f = this.add(`LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),${mm})`);
      len = this.add(`(CONVERSION_BASED_UNIT('INCH',${f})LENGTH_UNIT()NAMED_UNIT(${dim}))`);
    }
    const ang = this.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    const sol = this.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    const unc = this.add(`UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),${len},'distance_accuracy_value','')`);
    const ctx = this.add(`(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((${unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((${len},${ang},${sol}))REPRESENTATION_CONTEXT('',''))`);
    const rep = this.add(`ADVANCED_BREP_SHAPE_REPRESENTATION('',(${[this.axis([0, 0, 0], [0, 0, 1], [1, 0, 0]), ...solids].join(",")}),${ctx})`);
    const app = this.add("APPLICATION_CONTEXT('automotive design')");
    this.add(`APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,${app})`);
    const prod = this.add(`PRODUCT('${name}','${name}','',(${this.add(`PRODUCT_CONTEXT('',${app},'mechanical')`)}))`);
    const form = this.add(`PRODUCT_DEFINITION_FORMATION('','',${prod})`);
    const def = this.add(`PRODUCT_DEFINITION('design','',${form},${this.add(`PRODUCT_DEFINITION_CONTEXT('part definition',${app},'design')`)})`);
    this.add(`SHAPE_DEFINITION_REPRESENTATION(${this.add(`PRODUCT_DEFINITION_SHAPE('','',${def})`)},${rep})`);
    return `ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('CNC Craft test'),'2;1');\nFILE_NAME('${name}','2026-12-15T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n${this.lines.join("\n")}\nENDSEC;\nEND-ISO-10303-21;\n`;
  }
}

const [, , bigOut, bigN] = process.argv;
if (bigOut) {
  const s = new Step(), list: string[] = [];
  for (let i = 0; i < Number(bigN || 100); i++) {
    const x = (i % 20) * 60, y = Math.floor(i / 20) * 60;
    list.push(s.box(`platte ${i}`, [x, y, 0], [50, 40, 5 + (i % 7)], 6 + (i % 5)), s.torus(`ring ${i}`, [x + 25, y + 20, 30], 12, 3), s.cylinder(`stift ${i}`, [x + 25, y + 20, 40], 4, 20));
  }
  writeFileSync(bigOut, s.file("viele", list));
  process.exit(0);
}

const files: [string, string][] = [];
{ const s = new Step(); files.push(["platte", s.file("platte", [s.box("platte", [5, -3, 1.5], [40, 25, 6], 7.25)])]); }
{ const s = new Step(); files.push(["zoll", s.file("zoll", [s.box("klotz", [0, 0, 0], [1.5, 1, 0.25]), s.cylinder("stift", [3, 0.5, 0], 0.5, 2)], true)]); }
{ const s = new Step(); files.push(["ring", s.file("ring", [s.torus("ring", [0, 0, 10], 12, 3)])]); }
// Fehler: keine STEP-Datei, abgeschnitten, ohne Körper, verweist ins Leere
files.push(["keine", "hello"]);
files.push(["halb", files[0][1].slice(0, 4000)]);
files.push(["leer", new Step().file("leer", [])]);
files.push(["kaputt", files[0][1].replace(/CARTESIAN_POINT\('',\([^)]*\)\)/g, (m, i) => (i % 3 ? m : "DIRECTION('',(1.E400,-0.,$))"))]);

// als CommonJS laden (das Projekt ist "type": "module")
const js = join(occtDir, "occt-import-js.js"), cjs: any = { exports: {} };
new Function("module", "exports", "require", "__filename", "__dirname", readFileSync(js, "utf8"))(cjs, cjs.exports, createRequire(import.meta.url), js, occtDir);
const occt = await cjs.exports({ locateFile: (p: string) => join(occtDir, p) });
const bits = (x: number) => { const b = new DataView(new ArrayBuffer(4)); b.setFloat32(0, x); return b.getUint32(0); };
const out = [];
for (const [name, text] of files) {
  let res: any = null, thrown = false;
  try { res = occt.ReadStepFile(new TextEncoder().encode(text), PARAMS); } catch { thrown = true; }
  const ok = !!res?.success;
  // genau wie cnc-step-worker.js zusammensetzen; gespeichert wird die Bit-Form der f32-Zahlen
  const meshes: number[] = [], pos: number[] = [];
  for (const m of ok ? res.meshes : []) {
    const P = m.attributes.position.array, I = m.index.array;
    meshes.push(I.length / 3);
    for (const i of I) pos.push(bits(Math.fround(P[i * 3])), bits(Math.fround(P[i * 3 + 1])), bits(Math.fround(P[i * 3 + 2])));
  }
  // kleine Ergebnisse ganz, große als Prüfsumme (FNV-1a über alle Zahlen) – so bleibt die Datei klein
  let h = 0x811c9dc5;
  for (const b of pos) for (const s of [0, 8, 16, 24]) h = Math.imul(h ^ ((b >>> s) & 255), 0x01000193) >>> 0;
  out.push({ name, text, ok, thrown, meshes, hash: h, first: pos.slice(0, 90) });
  console.log(name, ok ? `${meshes.length} Teile, ${pos.length / 9} Dreiecke` : thrown ? "Ausnahme" : "nicht lesbar");
}
writeFileSync(join(here, "fixtures/step-twins.json"), JSON.stringify(out, null, 1) + "\n");
