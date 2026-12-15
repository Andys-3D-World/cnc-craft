// Installationsdateien des nativen Programms bauen (native/, ohne Tauri im Programm).
// Das Tauri-Kommandozeilen-Werkzeug packt nur: gleicher Name, gleiche Kennung und gleiches Update-Format wie bisher,
// damit installierte Versionen das native Programm als normales Update bekommen.
//   npm run native:pack                          alle Pakete dieses Systems
//   npm run native:pack -- --bundles app,dmg     nur diese
//   npm run native:pack -- --target x86_64-apple-darwin
// Ohne Update-Schlüssel (TAURI_SIGNING_PRIVATE_KEY) entstehen keine Update-Dateien.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const dir = join(root, "native");
const args = process.argv.slice(2);
const at = args.indexOf("--target");
const target = at >= 0 ? args[at + 1] : null;
const win = process.platform === "win32";

const run = (cmd, a) => {
  const r = spawnSync(cmd, a, { cwd: dir, stdio: "inherit", env: { MACOSX_DEPLOYMENT_TARGET: "10.15", ...process.env } });
  if (r.status !== 0) {
    console.error(`${cmd}: ${r.error ?? `exit code ${r.status}`}`);
    process.exit(r.status || 1);
  }
};

run("cargo", ["build", "--profile", "dist", "--locked", ...(target ? ["--target", target] : [])]);
// das Programm heißt im Paket wie bisher „cnc-craft“ (Verknüpfungen und Updates zeigen darauf)
const base = join(dir, "target", ...(target ? [target] : []));
const out = join(base, "release"); // hier sucht das Pack-Werkzeug
const exe = win ? ".exe" : "";
mkdirSync(out, { recursive: true });
copyFileSync(join(base, "dist", `cnc-craft-native${exe}`), join(out, `cnc-craft${exe}`));
const extra = process.env.TAURI_SIGNING_PRIVATE_KEY ? [] : ["--config", JSON.stringify({ bundle: { createUpdaterArtifacts: false } })];
run(process.execPath, [join(root, "node_modules", "@tauri-apps", "cli", "tauri.js"), "bundle", ...extra, ...args]);
