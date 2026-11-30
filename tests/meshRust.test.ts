// 3MF/OBJ from Rust (import_mesh_data in src-tauri/src/meshimport.rs): the raw answer becomes triangles only when it is
// whole (9 values per triangle) and every number is finite; otherwise the window reads the file itself.
import "./rustGen.ts"; // loads the WebAssembly (STL slices are cut only in Rust)
import { test } from "node:test";
import assert from "node:assert/strict";
import { positionsFromRaw, meshFromPositions } from "../src/stlMesh.ts";

test("positionsFromRaw: whole triangles with finite numbers only", () => {
  const two = new Float32Array([0, 0, 0, 10, 0, 0, 10, 5, 0, 0, 0, 0, 10, 5, 0, 0, 5, 2.5]);
  const f = positionsFromRaw(two.buffer.slice(0));
  assert.ok(f);
  const m = meshFromPositions(f!, "obj");
  assert.equal(m.triangleCount, 2);
  assert.deepEqual([m.min, m.max], [[0, 0, 0], [10, 5, 2.5]]);
  assert.equal(positionsFromRaw(new ArrayBuffer(0)), null, "empty");
  assert.equal(positionsFromRaw(new Float32Array(8).buffer), null, "not 9 values per triangle");
  assert.equal(positionsFromRaw(new ArrayBuffer(37)), null, "not whole floats");
  const bad = two.slice(); bad[4] = NaN;
  assert.equal(positionsFromRaw(bad.buffer), null, "NaN");
  bad[4] = Infinity;
  assert.equal(positionsFromRaw(bad.buffer), null, "Infinity");
});
