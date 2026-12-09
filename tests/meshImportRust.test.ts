// 3MF and OBJ reading is only in Rust (src-tauri/src/meshimport.rs; in the app directly, in the window as WebAssembly,
// command import_mesh). The cases in fixtures/meshimport-cases.json.gz were written once from the former TypeScript
// readers (parse3mf and objParse.ts, now removed); `cargo test meshimport` and this test check that Rust still reads
// them the same: number of triangles, size and a checksum over every corner. Broken files must still be refused – OBJ
// with the same kind of error, and the message the window shows never contains text from the file.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { meshSummary } from "./camParts.ts";
import { meshFromPositions, meshBody, positionsFromRaw } from "../src/stlMesh.ts";
import { rustNowBin } from "../src/wasm/rustNow.ts";
import { meshErrorText } from "../src/importers/meshRust.ts";

const en = JSON.parse(readFileSync(new URL("../src/i18n/lang/en.json", import.meta.url), "utf8")) as Record<string, string>;
const tr = (k: string, p: Record<string, string | number> = {}) => (en[k] ?? k).replace(/\{(\w+)\}/g, (_, n) => String(p[n] ?? ""));

const cases: { name: string; kind: "3mf" | "obj"; file: string; want: Record<string, unknown> }[] =
  JSON.parse(gunzipSync(readFileSync(new URL("./fixtures/meshimport-cases.json.gz", import.meta.url))).toString());

test("3MF/OBJ fixture: enough cases of both kinds", () => {
  assert.ok(cases.filter(c => c.kind === "3mf").length >= 25);
  assert.ok(cases.filter(c => c.kind === "obj").length >= 15);
});

test("3MF/OBJ from Rust (WebAssembly) read the same as the former window", () => {
  let read = 0, refused = 0;
  for (const c of cases) {
    const r = rustNowBin("import_mesh", meshBody(c.kind, new Uint8Array(Buffer.from(c.file, "hex"))));
    assert.ok(r, "Rust answered");
    const want = c.want as { error?: string };
    if (typeof r.head.err === "string") {
      assert.ok(typeof want.error === "string", `${c.name}: Rust refused (${r.head.err}), the TypeScript read it`);
      if (c.kind === "obj") assert.ok(r.head.err.startsWith(want.error), `${c.name}: ${r.head.err} vs ${want.error}`);
      refused++;
      continue;
    }
    assert.equal(want.error, undefined, `${c.name}: Rust read it, the TypeScript failed`);
    const pos = positionsFromRaw(r.body);
    assert.ok(pos, c.name);
    assert.deepEqual(JSON.parse(JSON.stringify(meshSummary(meshFromPositions(pos, c.kind)))), c.want, c.name);
    read++;
  }
  assert.ok(read >= 20 && refused >= 5, `${read} read, ${refused} refused`);
});

/** OBJ text through Rust: corners or the kind of error */
function obj(s: string): { pos: Float32Array } | { err: string } {
  const r = rustNowBin("import_mesh", meshBody("obj", new TextEncoder().encode(s)));
  assert.ok(r);
  return typeof r.head.err === "string" ? { err: r.head.err } : { pos: positionsFromRaw(r.body)! };
}
const tri = (s: string) => { const m = obj(s); assert.ok("pos" in m, JSON.stringify(m)); return m.pos; };
const fails = (s: string, code: string) => { const m = obj(s); assert.ok("err" in m && m.err.startsWith(code), `${code}: ${JSON.stringify(m)}`); };

test("OBJ: triangles, polygons fanned out, v/vt/vn, negative numbers, the rest skipped", () => {
  const p = tri(`# Kommentar
mtllib x.mtl
o Teil
v 0 0 0
v 1 0 0 1.0
v 1.5e0 1 0
v 0 1 -2.5
vn 0 0 1
vt 0 0
usemtl holz
s off
f 1 2 3
f 1/1/1 2/1/1 3/1/1 4/1/1
f -4 -3 -1
`);
  assert.equal(p.length / 9, 4);
  assert.deepEqual(Array.from(p.slice(0, 9)), [0, 0, 0, 1, 0, 0, 1.5, 1, 0]);
  // polygon 1-2-3-4 → (1,2,3) + (1,3,4)
  assert.deepEqual(Array.from(p.slice(18, 27)), [0, 0, 0, 1.5, 1, 0, 0, 1, -2.5]);
  // negative: -4 = first corner, -1 = last
  assert.deepEqual(Array.from(p.slice(27, 36)), [0, 0, 0, 1, 0, 0, 0, 1, -2.5]);
});

test("OBJ: continuation with \\, CRLF, degenerate faces don't count", () => {
  assert.equal(tri("v 0 0 0\r\nv 1 0 0\r\nv 0 1 0\r\nf 1 2 \\\r\n 3\r\nf 1 1 2\r\nf 1 2\r\n").length / 9, 1);
});

test("OBJ: broken files give a clear message without text from the file", () => {
  fails("", "noVertices");
  fails("hallo welt\n\x00\x01\x02", "noVertices");
  fails("v 0 0 0\nv 1 1 1\n", "noFaces");
  fails("v 0 0\nf 1 1 1\n", "badNumber");
  fails("v 0 abc 0\n", "badNumber");
  fails("v 1e999 0 0\n", "badNumber");
  fails("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n", "badIndex");
  fails("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 -9\n", "badIndex");
  fails("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 0\n", "badIndex");
  fails("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 x\n", "badIndex");
  const m = obj("v 0 0 0\n<script>alert(1)</script> \nv <img> 0 0\n");
  assert.ok("err" in m);
  assert.equal(m.err, "badNumber line 3");
  // the window's message: translated, with the line, never the file's text
  const text = meshErrorText(tr, "obj", m.err);
  assert.ok(!text.includes("<") && !text.startsWith("m3d."), text);
  assert.ok(text.includes("3"), text);
  // 3MF: a zip that is no zip, and a missing part with a name from the file
  for (const e of ["zip: no directory", "inflate: unexpected end", "3mf: missing part <b>x</b>", "3mf xml: </a> closes <b>"]) {
    const s = meshErrorText(tr, "3mf", e);
    assert.ok(!s.includes("<") && !s.startsWith("m3d."), s);
  }
});
