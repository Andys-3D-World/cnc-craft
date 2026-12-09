# Test fixtures

`post-drawing.gcode` and `post-drawing-table.gcode` are the neutral router program of one small test drawing, written by
`src/cam.ts` in the running app (language English, tools of a fresh install: T1 = 3 mm end mill, T2 = 6 mm end mill):

- outline 100 x 70 mm, cut out (outside) 6 mm deep with 4 holding tabs, tool T2
- pocket 28 x 20 mm, 3 mm deep, tool T1
- three drilled holes, 6 mm deep, tool T1
- a round hole (inside), radius 9 mm, 4 mm deep, tool T1 – this gives the arcs (G2/G3)
- a tool change between T1 and T2

`post-drawing.gcode` is what GRBL gets (and what every post without tool table starts from).
`post-drawing-table.gcode` is the same job generated for a controller with a tool table: the tools carry their numbers,
the first one too. `tests/postProcess.test.ts` sends both through every post-processor, in mm and in inches.

To make them again after a change to the generator: start the preview, build the drawing above and call
`generateGcode(shapes)` – once as it is, once inside `withPost()` (src/post/postExport.ts) with LinuxCNC and
"Tool table" chosen.

`nodegraph-0.4.8.cncgraph` is a node-graph template file as version 0.4.8 wrote it: every node type of that version
with the settings and connections it had then. `tests/nodeGraph.test.ts` loads it to make sure old templates keep working.

`millgcode-cases.json.gz` (gzip, because pocket G-code is long; pack it with `gzip -9 -n`) holds, for 156 small test
drawings, the job for the Rust mill G-code (`src/camJob.ts`), what came beside the G-code (`side`: warnings as shown,
threads, tool per section) and the G-code. It was recorded from the former TypeScript generator (`src/cam.ts`, removed
on 1.12.2026 – it is in the git history, with its maker `millgcode-make.js`); since then it is the pinned reference.
`cargo test millgcode` and `tests/gcodeWasm.test.ts` (the same Rust as WebAssembly) check the Rust G-code against it line
by line. A tool-less job ("Standard") is a hand-written test in `millgcode.rs`. A wanted change of the G-code means
changing the expected G-code here on purpose – and trying it at a machine without a workpiece.

`keepout-cases.json` / `keepout-expected.json` (keep-out zones for clamps) and `rotarywrap-cases.json.gz` /
`rotarywrap-expected.json.gz` (rotary axis; packed, because arcs become many short lines) are shared cases for a
TypeScript module and its Rust twin: `src/keepOut.ts` and `src-tauri/src/keepout.rs`, `src/rotaryWrap.ts` and
`src-tauri/src/rotarywrap.rs`. The cases are written by `keepout-make.py` and `rotarywrap-make.py` (hand-written edge
cases, real router programs taken from `millgcode-cases.json.gz`, random programs with a fixed seed). `npm test` pins
what the TypeScript gives in the `-expected` file (`UPDATE_FIXTURES=1 npm test` writes it again), `cargo test keepout`
and `cargo test rotarywrap` compare the Rust result with it line by line. The rotary `-expected` file also holds the job
the Rust side gets for each case (`wrapJob` in `src/rotaryRust.ts`).

`lasergcode-cases.json.gz` holds, for 75 small laser drawings, the job for the Rust laser G-code (`src/laserJob.ts`), the
G-code and the warnings; drawings with pictures also hold the rastered picture points (`data`: zlib-packed, base64).
`plasmagcode-cases.json.gz` holds the same for 43 small plasma drawings (`src/plasmaJob.ts`). Both were recorded from the
former TypeScript generators (`laserCam.ts`, `plasmaCam.ts`, removed on 1.12.2026 with their makers
`lasergcode-make.js` / `plasmagcode-make.js` – see the git history) and are now the pinned reference: `cargo test
lasergcode`, `cargo test plasmagcode` and `tests/gcodeWasm.test.ts` check the Rust G-code and warnings against them line
by line.

`stockfootprint-pinned.json` holds, for 63 shape/plate/margin cases, the footprint the former TypeScript `footprintCells`
(`src/stockCore.ts`, removed 9.12.2026 – in the git history) gave: number of cells, bounds and an FNV-1a checksum of the
cells in their order. `tests/stockFootprintRust.test.ts` checks the Rust footprint (`stockgrid.rs`) against it.
