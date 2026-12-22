# core

Everything of CNC Craft that works without a window: machine connections (GRBL, Marlin, Ruida, K40, plotters), flashing
boards, reading and writing files, and all calculations (geometry, G-code, simulation, import).

There is no crate of its own here: `native/src/main.rs` takes the files in with `#[path]`, and their tests run with the
program (`npm test`). Paths in tests are relative to `native/`.

`firmware/` holds the GRBL file that can be flashed to an Arduino UNO or Nano.

Up to 0.6.7 these files were in `src-tauri/src/`, `src-wasm/` and `src-ui/`, next to the old program (Tauri, TypeScript).
Comments that name `.ts` files, `lib.rs` or `src-ui/…` mean that program; the git tag `before-tauri-cleanup` has it.
