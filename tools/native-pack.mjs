// Installationsdateien des nativen Programms bauen (native/, ohne Tauri im Programm).
// Das Tauri-Kommandozeilen-Werkzeug packt nur: gleicher Name, gleiche Kennung und gleiches Update-Format wie bisher,
// damit installierte Versionen das native Programm als normales Update bekommen.
//   npm run native:pack                          alle Pakete dieses Systems
//   npm run native:pack -- --bundles app,dmg     nur diese
//   npm run native:pack -- --target x86_64-apple-darwin
// Ohne Update-Schlüssel (TAURI_SIGNING_PRIVATE_KEY) entstehen keine Update-Dateien.
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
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
const tauri = (a) => run(process.execPath, [join(root, "node_modules", "@tauri-apps", "cli", "tauri.js"), ...a]);
tauri(["bundle", ...extra, ...args]);

// Das Werkzeug trägt beim .deb immer WebKit und GTK als nötig ein – das native Programm braucht beides nicht.
// Dafür das, was es beim Start lädt (Tastatur, Fenster, Grafik, USB). Danach neu unterschreiben.
const debs = join(out, "bundle", "deb");
const DEPENDS = "libudev1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libegl1, libvulkan1 | libgl1";
for (const f of process.platform === "linux" && existsSync(debs) ? readdirSync(debs).filter((n) => n.endsWith(".deb")) : []) {
  const tmp = mkdtempSync(join(tmpdir(), "cnc-craft-deb-"));
  const pkg = join(tmp, "pkg");
  run("dpkg-deb", ["-R", join(debs, f), pkg]);
  const control = join(pkg, "DEBIAN", "control");
  const text = readFileSync(control, "utf8");
  if (!/^Depends: .*$/m.test(text)) throw new Error("no Depends line in the .deb");
  writeFileSync(control, text.replace(/^Depends: .*$/m, `Depends: ${DEPENDS}`));
  run("dpkg-deb", ["--root-owner-group", "-Zxz", "-b", pkg, join(debs, f)]);
  if (process.env.TAURI_SIGNING_PRIVATE_KEY) tauri(["signer", "sign", join(debs, f)]);
  rmSync(tmp, { recursive: true, force: true });
}
