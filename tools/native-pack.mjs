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
const bundle = process.env.TAURI_SIGNING_PRIVATE_KEY ? {} : { createUpdaterArtifacts: false };
if (process.platform === "linux") {
  // Die AppImage enthält fertige Bibliotheken von Ubuntu (GTK …, legt das Pack-Werkzeug immer dazu) mit ihren Lizenztexten.
  // Bei diesen Paketen findet es den Text nicht; dazu die vollen Texte, auf die die anderen nur verweisen.
  const pkgs = ["libcap2", "libdbus-1-3", "libkeyutils1", "liblzma5", "libpcre3", "libselinux1", "libproxy1v5", "librsvg2-common", "dconf-gsettings-backend", "glib-networking"];
  // die GTK-Einstellungen (gschema.xml) nimmt es von allen Paketen des Rechners mit
  const owners = spawnSync("dpkg", ["-S", "/usr/share/glib-2.0/schemas/*.gschema.xml"], { encoding: "utf8" }).stdout ?? "";
  for (const line of owners.split("\n")) for (const p of line.includes(": /") ? line.split(": /")[0].split(", ") : []) pkgs.push(p.split(":")[0]);
  const doc = [...new Set(pkgs)].map((p) => `/usr/share/doc/${p}/copyright`);
  const full = ["Apache-2.0", "GFDL-1.3", "GPL-2", "GPL-3", "LGPL-2", "LGPL-2.1", "LGPL-3", "MPL-1.1", "MPL-2.0"].map((l) => `/usr/share/common-licenses/${l}`);
  bundle.linux = { appimage: { files: Object.fromEntries([...doc, ...full].filter((f) => existsSync(f)).map((f) => [f, f])) } };
}
const extra = Object.keys(bundle).length ? ["--config", JSON.stringify({ bundle })] : [];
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

// Dasselbe beim .rpm. Nötig sind hier die Dateien der Bibliotheken: die heißen bei Fedora und openSUSE gleich, die Pakete nicht.
// Ein .rpm lässt sich nicht nachträglich ändern: auspacken und mit denselben Angaben neu packen.
const rpms = join(out, "bundle", "rpm");
const REQUIRES = ["libudev.so.1", "libxkbcommon.so.0", "libxkbcommon-x11.so.0", "libwayland-client.so.0", "libEGL.so.1"];
const ask = (cmd, a) => {
  const r = spawnSync(cmd, a, { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`${cmd}: ${r.error ?? r.stderr}`);
  return r.stdout;
};
for (const f of process.platform === "linux" && existsSync(rpms) ? readdirSync(rpms).filter((n) => n.endsWith(".rpm")) : []) {
  const file = join(rpms, f);
  if (!/webkit|gtk/i.test(ask("rpm", ["-qp", "--requires", file]))) continue;
  const tmp = mkdtempSync(join(tmpdir(), "cnc-craft-rpm-"));
  const tree = join(tmp, "tree");
  mkdirSync(tree);
  run("sh", ["-c", 'cd "$1" && rpm2cpio "$2" | cpio -idm --quiet', "sh", tree, file]);
  const tag = (t) => ask("rpm", ["-qp", "--qf", `%{${t}}`, file]).trim();
  // nur die eigenen Dateien und Ordner (/usr/bin und so weiter gehören dem System)
  const list = ask("find", [tree, "-type", "f", "-printf", '"/%P"\\n']) + ask("find", [tree, "-mindepth", "1", "-type", "d", "-path", "*/usr/lib/CNC Craft*", "-printf", '%%dir "/%P"\\n']);
  const spec = [
    ...["Name", "Version", "Release", "Summary", "License"].map((t) => `${t}: ${tag(t.toUpperCase())}`),
    "AutoReqProv: no",
    ...REQUIRES.map((l) => `Requires: ${l}()(64bit)`),
    "Recommends: libvulkan.so.1()(64bit)",
    "%description",
    tag("DESCRIPTION"),
    "%install",
    `cp -a "${tree}/." "%{buildroot}/"`,
    "%files",
    "%defattr(-,root,root,-)",
    list,
  ].join("\n");
  writeFileSync(join(tmp, "app.spec"), spec);
  run("rpmbuild", ["-bb", "--target", "x86_64", "--define", `_topdir ${join(tmp, "top")}`, "--define", "_build_id_links none", "--define", "__os_install_post %{nil}", "--define", "debug_package %{nil}", join(tmp, "app.spec")]);
  const made = join(tmp, "top", "RPMS", "x86_64");
  copyFileSync(join(made, readdirSync(made)[0]), file);
  if (/webkit|gtk/i.test(ask("rpm", ["-qp", "--requires", file]))) throw new Error("the .rpm still asks for WebKit");
  if (process.env.TAURI_SIGNING_PRIVATE_KEY) tauri(["signer", "sign", file]);
  rmSync(tmp, { recursive: true, force: true });
}
