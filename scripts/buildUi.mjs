// Baut die Oberfläche in Rust (src-ui, Probestück Weg A) als WebAssembly und erzeugt den Klebe-Code mit
// tools/ui-bindgen (keine Extra-Installation nötig). Ergebnis: src/uiGen/cnc_ui.js + cnc_ui_bg.wasm (nicht im Git;
// Vite bindet beides wie eigenen Code ein – Dateien aus public/ darf der Code nicht importieren)
import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
// --strict (Release-Bau): ein Fehler bricht ab. Sonst nur eine Warnung – das Fenster zeichnet dann wie bisher selbst
const strict = process.argv.includes("--strict");
const run = (cmd, args, cwd) => {
  const r = spawnSync(cmd, args, { cwd, stdio: "inherit" });
  if (r.status !== 0) {
    console.error(`${cmd} ${args.join(" ")} failed – the 2D view stays with the window drawing`);
    process.exit(strict ? 1 : 0);
  }
};
run("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown"], join(root, "src-ui"));
run("cargo", ["build", "--release"], join(root, "tools", "ui-bindgen"));
const out = join(root, "src", "uiGen");
mkdirSync(out, { recursive: true });
run(join(root, "tools", "ui-bindgen", "target", "release", "ui-bindgen" + (process.platform === "win32" ? ".exe" : "")),
  [join(root, "src-ui", "target", "wasm32-unknown-unknown", "release", "cnc_craft_ui.wasm"), out, "cnc_ui"], root);
console.log("Rust UI ready: src/uiGen/cnc_ui.js");
