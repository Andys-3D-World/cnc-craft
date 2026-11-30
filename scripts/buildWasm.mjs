// Baut die Rechen-Module als WebAssembly (src-wasm, dieselben Dateien wie src-tauri/src) und legt sie nach
// public/wasm/cnc_core.wasm – das Fenster lädt sie beim Start (src/wasm/rustNow.ts).
// --strict (Release-Bau): ein Fehler bricht ab. Sonst nur eine Warnung – das Fenster rechnet dann selbst.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const strict = process.argv.includes("--strict");
const r = spawnSync("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown"], { cwd: join(root, "src-wasm"), stdio: "inherit" });
if (r.status !== 0) {
  const msg = "WebAssembly build failed (rustup target add wasm32-unknown-unknown?) – the window calculates in TypeScript";
  if (strict) { console.error(msg); process.exit(1); }
  console.warn(msg);
  process.exit(0);
}
mkdirSync(join(root, "public", "wasm"), { recursive: true });
copyFileSync(join(root, "src-wasm", "target", "wasm32-unknown-unknown", "release", "cnc_craft_wasm.wasm"), join(root, "public", "wasm", "cnc_core.wasm"));
console.log("WebAssembly ready: public/wasm/cnc_core.wasm");
