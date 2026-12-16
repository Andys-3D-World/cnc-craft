# Contributing to CNC Craft

Thanks for wanting to help! There are many ways, and most need no programming:

- **Report bugs** and **suggest features** – use the [issue forms](https://github.com/Andys-3D-World/cnc-craft/issues/new/choose).
  English or German is fine.
- **Test with your machine** – especially boards and controllers that are not well tested yet.
- **Improve translations** – texts are in [`src/i18n/lang/`](src/i18n/lang), one JSON file per language.
- **Ask and answer questions**, show your projects in [Discussions](https://github.com/Andys-3D-World/cnc-craft/discussions).

## Code

CNC Craft is written in Rust (window: egui, drawing: wgpu). See [Building from source](README.md#building-from-source).
Where things are:

| Folder | What |
|---|---|
| `native/` | The program: windows, panels, drawing, machine state and the Stop paths |
| `src-tauri/src/` | Machine connections, flashing, files and the calculations (geometry, G-code, import), shared with `native/` |
| `src-wasm/`, `src-ui/` | More shared calculations, and the windows of the program up to 0.5.2 (Leptos, WebAssembly) |
| `src/` | TypeScript of the program up to 0.5.2 |
| `src/i18n/lang/` | All texts in 7 languages |

New code should be Rust where possible; calculations come with `cargo test` tests.

Before you open a pull request:

```bash
npx tsc --noEmit          # types
npm test                  # JavaScript tests
npm run test:rust         # Rust tests (src-tauri, src-ui, src-wasm)
(cd native && cargo test --release)   # tests of the program
```

Rules that keep the project in shape:

- **English** in code, commit messages and the CHANGELOG. Older comments are in German; new ones may be English or German.
- Every new or changed text goes into **all 7 language files** with the same key, and the UI uses `t("key")` –
  never hard-coded text.
- Add a line to `CHANGELOG.md` under "Next version (unreleased)" (groups: New / Improved / Fixed / Security).
- Never put text from outside (board answers, file names, imported files, Wi-Fi names) into `innerHTML` without
  `esc(...)`.
- Do not remove the safe stop when disconnecting during a job (`stop_for_close` in `native/src/protos.rs`, `close_current()` in `src-tauri/src/lib.rs`).
- Code or data from another project: only with a GPL-3.0 compatible licence, and add it to
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). After adding a library run `python3 tools/licenses/generate.py`.
- Keep pull requests small and focused – one feature or fix per pull request.

By contributing you agree that your contribution is licensed under the [GPL-3.0-or-later](LICENSE).
