// Tests für den Fehlerbericht (persönliche Daten entfernen, GitHub-Adresse) – laufen mit `npm test`
import { test } from "node:test";
import assert from "node:assert/strict";
import { cleanText, consoleTail, issueUrl, reportMarkdown, osOption, AREAS, SEVERITIES, MAX_URL, type BugReport } from "../src/bugReport.ts";

const report = (o: Partial<BugReport> = {}): BugReport => ({
  title: "Box generator crashes", what: "It crashes", steps: "1. Open box", expected: "No crash",
  area: AREAS[3], severity: SEVERITIES[2],
  info: { version: "0.3.5", os: "macos", arch: "aarch64", mode: "laser", board: "MKS DLC32 MAX", firmware: "Grbl_ESP32 1.0.10", connection: "net" },
  machine: true, consoleLines: ["ok", "> $I"], ...o
});

test("IP, MAC and e-mail addresses are hidden", () => {
  assert.equal(cleanText("Connected to 192.168.4.1:8080"), "Connected to <ip>:8080");
  assert.equal(cleanText("IP=10.0.0.25]"), "IP=<ip>]");
  assert.equal(cleanText("MAC 24:6F:28:AB:CD:EF"), "MAC <mac>");
  assert.equal(cleanText("fe80::1ff:fe23:4567:890a"), "<ip>");
  assert.equal(cleanText("mail me: max.muster@example.com"), "mail me: <email>");
  // Uhrzeiten und Koordinaten bleiben
  assert.equal(cleanText("12:30:45 <Idle|MPos:1.000,2.500,0.000|FS:0,0>"), "12:30:45 <Idle|MPos:1.000,2.500,0.000|FS:0,0>");
  assert.equal(cleanText("G1 X10.5 Y20 F1500"), "G1 X10.5 Y20 F1500");
});

test("Wi-Fi names, passwords and host names are hidden", () => {
  const i = cleanText("[MSG:Mode=STA:SSID=Fritz Box 7590:Status=Connected:IP=192.168.178.40:MAC=24-6F-28-AB-CD-EF]");
  assert.ok(!i.includes("Fritz"), i);
  assert.ok(!i.includes("192.168"), i);
  assert.ok(i.includes("Status=Connected"), i);
  assert.ok(!cleanText("$Sta/Password=geheim123").includes("geheim"));
  assert.ok(!cleanText("$Wifi STA PWD=geheim123").includes("geheim"));
  assert.ok(!cleanText("$Sta/SSID=Mein WLAN").includes("Mein"));
  assert.ok(!cleanText("$53=HomeNet").includes("HomeNet"));
  assert.ok(!cleanText("$54=supersecret").includes("supersecret"));
  assert.ok(!cleanText("$320=laser-garage").includes("garage"));
  assert.ok(!cleanText("[ESP101]geheim").includes("geheim"));
  assert.ok(!cleanText("[ESP401]P=53 T=S V=HomeNet").includes("HomeNet"));
  assert.ok(!cleanText("Hostname: laser-garage").includes("garage"));
  assert.ok(!cleanText("tcp://laser-garage:23").includes("garage"));
  assert.ok(!cleanText("http://mks_grbl.local/").includes("mks_grbl"));
  // normale GRBL-Einstellungen bleiben
  assert.equal(cleanText("$30=1000"), "$30=1000");
  assert.equal(cleanText("$110=5000.000"), "$110=5000.000");
});

test("user names in file paths are hidden", () => {
  assert.equal(cleanText("/Users/andreas/Desktop/box.svg"), "/Users/<user>/Desktop/box.svg");
  assert.equal(cleanText("/home/max/cnc/a.dxf"), "/home/<user>/cnc/a.dxf");
  assert.equal(cleanText("C:\\Users\\Max Muster\\x.svg"), "C:\\Users\\<user>\\x.svg");
  assert.equal(cleanText("C:\\Users\\max\\Documents\\x.svg"), "C:\\Users\\<user>\\Documents\\x.svg");
});

test("console tail keeps the last lines, cleaned", () => {
  const lines = Array.from({ length: 80 }, (_, i) => `line ${i} 192.168.0.${i}`);
  const tail = consoleTail(lines, 50);
  assert.equal(tail.length, 50);
  assert.equal(tail[0], "line 30 <ip>");
});

test("issue URL prefills the bug form fields", () => {
  const { url, full } = issueUrl(report());
  assert.ok(full);
  const u = new URL(url);
  assert.equal(u.origin + u.pathname, "https://github.com/Andys-3D-World/cnc-craft/issues/new");
  const q = u.searchParams;
  assert.equal(q.get("template"), "bug_report.yml");
  assert.equal(q.get("title"), "[Bug] Box generator crashes");
  assert.equal(q.get("version"), "0.3.5 Beta");
  assert.equal(q.get("os"), "macOS (Apple chip)");
  assert.equal(q.get("machine"), "Laser · MKS DLC32 MAX · Grbl_ESP32 1.0.10");
  assert.equal(q.get("connection"), "Wi-Fi / network");
  assert.equal(q.get("area"), AREAS[3]);
  assert.equal(q.get("severity"), SEVERITIES[2]);
  assert.equal(q.get("console"), "ok\n> $I");
});

test("unticked info is not sent", () => {
  const q = new URL(issueUrl(report({ info: null, consoleLines: [] })).url).searchParams;
  for (const k of ["version", "os", "machine", "connection", "console"]) assert.equal(q.get(k), null, k);
  const q2 = new URL(issueUrl(report({ machine: false })).url).searchParams;
  assert.equal(q2.get("machine"), null);
  assert.equal(q2.get("version"), "0.3.5 Beta");
});

test("field ids match the GitHub bug form", async () => {
  const { readFileSync } = await import("node:fs");
  const yml = readFileSync(new URL("../.github/ISSUE_TEMPLATE/bug_report.yml", import.meta.url), "utf8");
  for (const id of ["version", "os", "area", "severity", "what", "steps", "expected", "machine", "connection", "console"])
    assert.ok(yml.includes(`id: ${id}\n`), id);
  for (const v of [...AREAS, ...SEVERITIES, osOption("macos", "aarch64"), osOption("macos", "x86_64")])
    assert.ok(yml.includes(`- ${v}\n`), v);
});

test("long reports are shortened to fit the URL limit", () => {
  const lines = Array.from({ length: 2000 }, (_, i) => `ok äöü line ${i}`);
  const r = issueUrl(report({ consoleLines: lines }));
  assert.ok(r.url.length <= MAX_URL);
  assert.equal(r.full, false);
  // die neuesten Zeilen bleiben
  assert.ok(new URL(r.url).searchParams.get("console")!.endsWith("line 1999"));
  const huge = issueUrl(report({ what: "ä".repeat(20000), consoleLines: [] }));
  assert.ok(huge.url.length <= MAX_URL);
  assert.equal(huge.full, false);
});

test("markdown for the clipboard is cleaned", () => {
  const md = reportMarkdown(report({ what: "See /Users/andreas/x.svg at 192.168.1.2" }));
  assert.ok(md.includes("/Users/<user>/x.svg at <ip>"));
  assert.ok(md.includes("```text\nok\n> $I\n```"));
});

// Zwilling für Rust (src-ui/bugrep.rs): dieselben Aufrufe, Antworten in tests/fixtures/bugreport-cases.json;
// `cargo test same_as_typescript` in src-ui vergleicht Zeichen für Zeichen. Nach einer gewollten Änderung:
// UPDATE_FIXTURES=1 node --test tests/bugReport.test.ts
test("bug report: pinned result for Rust (bugreport-cases.json)", async () => {
  const { readFileSync, writeFileSync, existsSync } = await import("node:fs");
  const { machineText, osText } = await import("../src/bugReport.ts");
  const file = new URL("./fixtures/bugreport-cases.json", import.meta.url);
  // fester Zufall (immer dieselben Fälle)
  let seed = 12345;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const pick = <T,>(a: T[]) => a[Math.floor(rnd() * a.length)];
  const TOK = ["/Users/", "/users/", "/HOME/", "/home/", "C:\\Users\\", "d:/USERS/", "C:\\Users", "x:", "\\", "/", "\"", "'", "<", ">",
    "@", ".", "+", "-", "_", "max", "Muster", "example", "com", "de", "1", "12", "192", "168", "255", "256", "25", "249", "199", "0", "007",
    ":", "::", "fe80", "1ff", "ABCD", "abcde", "24", "6F", "28", "AB", "CD", "EF", "g", "12345", "$", "$5", "$51", "$54", "$55", "$3", "$32",
    "$320", "$310", "$340", "$30", "=", " = ", " ", "  ", "\t", "\n", "\r", "\r\n", "\u2028", "\u2029", "\u00a0", "\ufeff", "\u0085",
    "\u1680", "\u3000", "[ESP", "[ESP101]", "[ESP4011]", "ESP", "]", "[", "P=", "T=", "V=", "P=53 T=S V=", "tcp://", "TCP://", "http://",
    ".local", ".LOCAL", ".locale", "mks_grbl", "laser-garage", "PWD", "pwd", "Password", "PASSWORT", "pass", "PSK", "ssid", "SSID",
    "Hostname", "HOST NAME", "host\tname", "AP_NAME", "ap name", "APNAME", "Sta/", "Wifi STA ", "geheim", "Fritz Box", "ſ", "K", "ı",
    "ä", "ö", "ü", "€", "😀", "é", "Ä", "\u0000", "ok", "<Idle|MPos:1.000,2.500,0.000|FS:0,0>", "G1 X10.5", "12:30:45", "MSG:", "Mode=STA:"];
  const str = (n: number) => { let s = ""; for (let i = 0; i < n; i++) s += pick(TOK); return s; };
  const clean: [string, string][] = [];
  const fixed = [
    "", "Connected to 192.168.4.1:8080", "IP=10.0.0.25]", "MAC 24:6F:28:AB:CD:EF", "fe80::1ff:fe23:4567:890a", "::1", "1::2", "a::b",
    "1:2:3:4:5", "1:2:3:4", "12:30:45", "1.2.3.456", "1.2.3.4.5", "01.02.03.04", "255.255.255.255", "256.1.1.1", "999.1.1.1",
    "mail me: max.muster@example.com", "a@b", "a@b.c", "a@b.", ".@-.-", "[MSG:Mode=STA:SSID=Fritz Box 7590:Status=Connected:IP=192.168.178.40:MAC=24-6F-28-AB-CD-EF]",
    "$Sta/Password=geheim123", "$Wifi STA PWD=geheim123", "$Sta/SSID=Mein WLAN", "$53=HomeNet", "$54 = super secret\nnext", "$53=\nHomeNet",
    "$53=", "$53= ", "$320=laser-garage", "$30=1000", "$110=5000.000", "[ESP101]geheim", "[ESP100] My Net\r\nok", "[ESP401]P=53 T=S V=HomeNet",
    "P=53 T=S V=x", "xP=53 T=S V=x", "P=53\tT=_\u00a0V=x\u2028y", "Hostname: laser-garage", "HOST  NAME:x", "AP_NAME=a b c=d e", "AP NAME:]",
    "PASSWORD:  a b=c d", "PASSWORDX=1", "pass==x", "tcp://laser-garage:23", "http://mks_grbl.local/", "-x.local", "a-b.local.x",
    "/Users/andreas/Desktop/box.svg", "/home/max/cnc/a.dxf", "C:\\Users\\Max Muster\\x.svg", "C:\\Users\\max\\Documents\\x.svg",
    "/Users/", "/Users/\u00a0x", "C:/Users/a\nb", "ſsid=x", "\u212Aey", "😀 192.168.0.1 😀", "a\ufeffb", "x".repeat(300) + "@y.z",
    "24:6F:28:AB:CD:EF:01", "x24-6F-28-AB-CD-EF", "24:6F:28:AB:CD", "24-6f-28-ab-cd-ef_", "24:6F-28:AB-CD:EF", "-24:6f:28:ab:cd:ef-",
    "1:2:3:4:5:6:7:8:9", "12345::1", "ab:cd:ef", "dead::beef!", "2001:db8::1/64", "a:b:c:d:e:f:1:2", "1.2.3.4:5.6.7.8", "x@y.z.", "a+b@c-d.e_f.g",
    "SSID=" + "w".repeat(50) + " " + "v".repeat(10), "$" + "a/".repeat(40) + "pwd=1",
  ];
  for (const s of fixed) clean.push([s, cleanText(s)]);
  for (let i = 0; i < 1500; i++) { const s = str(1 + Math.floor(rnd() * 12)); clean.push([s, cleanText(s)]); }
  // Adressen: Ziffern, Punkte, Doppelpunkte, Hex, @ – damit IPv4/IPv6/MAC/E-Mail oft zutreffen oder knapp nicht
  const NET = ["1", "2", "9", "25", "255", "256", "19", "0", "10", "168", ".", ".", ":", ":", "::", "-", "a", "F", "fe", "abcd", "g", "@", "x", "_", " ", "$5", "=", "é"];
  for (let i = 0; i < 1000; i++) { let s = ""; for (let n = 2 + Math.floor(rnd() * 14); n > 0; n--) s += pick(NET); clean.push([s, cleanText(s)]); }
  const tail: [string[], number, string[]][] = [];
  for (const n of [50, 3, 1, 0]) for (let k = 0; k < 4; k++) {
    const lines = Array.from({ length: Math.floor(rnd() * 70) }, () => pick(["", " ", "\t\u00a0", "ok", str(3), str(6)]));
    tail.push([lines, n, consoleTail(lines, n)]);
  }
  const os: [string, string, string, string][] = [];
  for (const o of ["macos", "windows", "linux", "", "freebsd"]) for (const a of ["aarch64", "x86_64", ""]) os.push([o, a, osOption(o, a), osText(o, a)]);
  const info = () => ({
    version: pick(["0.3.5", "0.4.0 192.168.0.9", "", "1.0"]), os: pick(["macos", "windows", "linux", ""]), arch: pick(["aarch64", "x86_64", ""]),
    mode: pick(["mill", "laser", "plasma", "lathe", ""]), board: pick(["MKS DLC32 MAX", "", "Board at 10.0.0.2", "Ä 😀"]),
    firmware: pick(["Grbl_ESP32 1.0.10", "", "grblHAL $320=garage"]), connection: pick(["", "usb", "net", "other"]),
  });
  const machine: [ReturnType<typeof info>, string][] = [];
  for (let i = 0; i < 40; i++) { const x = info(); machine.push([x, machineText(x)]); }
  const rep = (): BugReport => ({
    title: pick(["", " ", "Box generator crashes", str(4), "é".repeat(199) + "😀x", "😀".repeat(150)]),
    what: pick(["", "  \n ", "It crashes at /Users/max/a.svg", str(8), "ä".repeat(1200)]),
    steps: pick(["", "1. Open box", str(5), "x😀".repeat(700)]), expected: pick(["", "No crash", str(3)]),
    area: pick(["", ...AREAS]), severity: pick(["", ...SEVERITIES]), info: rnd() < 0.2 ? null : info(), machine: rnd() < 0.7,
    consoleLines: rnd() < 0.3 ? [] : Array.from({ length: Math.floor(rnd() * 120) }, () => pick(["ok", str(4), `line äöü ${Math.floor(rnd() * 999)}`])),
  });
  const markdown: [BugReport, string][] = [];
  const url: [BugReport, number, string, boolean][] = [];
  for (let i = 0; i < 40; i++) { const r = rep(); markdown.push([r, reportMarkdown(r)]); }
  for (let i = 0; i < 60; i++) {
    const r = rep(), max = pick([MAX_URL, MAX_URL, 3000, 600, 200]);
    const o = issueUrl(r, max);
    url.push([r, max, o.url, o.full]);
  }
  const huge = report({ what: "ä".repeat(20000), consoleLines: [] });
  url.push([huge, MAX_URL, issueUrl(huge).url, issueUrl(huge).full]);
  const got = JSON.stringify({ clean, tail, os, machine, markdown, url });
  if (process.env.UPDATE_FIXTURES || !existsSync(file)) writeFileSync(file, got);
  assert.equal(got, readFileSync(file, "utf8"));
});
