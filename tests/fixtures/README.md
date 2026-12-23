# Test fixtures

Recorded inputs and results. The tests in `core/src/` and `native/src/` compare with them, most of them number by number or
line by line. Most were recorded from the TypeScript program up to 0.5.2, some later from the Rust code. The scripts that
wrote them are gone with that program (git tag `before-tauri-cleanup`), so the files are now the fixed reference.

**A wanted change of the G-code means changing the expected G-code here on purpose – and trying it at a machine without a
workpiece.**

- `millgcode-cases.json.gz`: 156 small router drawings with their job, warnings, threads, tool per section and G-code.
  A tool-less job ("Standard") is a hand-written test in `millgcode.rs`.
- `lasergcode-cases.json.gz` (75 laser drawings; with pictures also the rastered points, zlib-packed, base64) and
  `plasmagcode-cases.json.gz` (43 plasma drawings): job, G-code and warnings.
- `post-drawing.gcode`: the router program of one test drawing (outline 100 x 70 mm with tabs and tool T2, a pocket, three
  drilled holes and a round hole with T1). `post-drawing-table.gcode` is the same job for a controller with a tool table.
  `gcodesim-cases.json` names them.
- `nodegraph-0.4.8.cncgraph`: a node-graph template as version 0.4.8 wrote it, with every node type of that time.
- `keepout-*` (keep-out zones for clamps) and `rotarywrap-*` (rotary axis): cases written by `keepout-make.py` and
  `rotarywrap-make.py` (hand-written edge cases, real router programs, random programs with a fixed seed). The `-expected`
  file next to them is the result; new cases need new expected results, checked by hand.
- `laserfire-pinned.json.gz`: over 18000 S values and commands of the laser test fire.
- `rotarystock-cases.json.gz`: shapes of the stock on the rotary axis.
- `lightburn-shapes.lbrn` and `.lbrn2`: hand-written small files in the format of LightBurn (old and new way of storing
  points) with the same drawing: layers, rectangle, circle, curve, group, text and unknown parts. Not saved by LightBurn.
- Files a test can write again itself (`UPDATE_FIXTURES=1 cargo test --release <name>` in `native/`): `carvesim-sample.bin`,
  `gcodesim-sample.bin`, `plotter-sample.gcode`.

`.gz` files are packed with `gzip -9 -n`.
