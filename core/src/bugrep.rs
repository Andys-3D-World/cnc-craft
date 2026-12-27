//! FEHLERBERICHT: TEXT BAUEN UND PERSÖNLICHE DATEN ENTFERNEN – vorher src/bugReport.ts. Die TS-Fassung bleibt als
//! Rechen-Zwilling für `npm test` und schreibt tests/fixtures/bugreport-cases.json; der Test unten prüft Zeichen für
//! Zeichen dagegen.
//!
//! Bereinigt werden IP- und MAC-Adressen, E-Mails, WLAN-Namen und -Passwörter, Hostnamen und Benutzernamen in
//! Dateipfaden. Die Muster sind die regulären Ausdrücke der TS-Fassung, hier von Hand nachgebaut und genau nach den
//! Regeln von JavaScript (ohne u-Schalter): Text als UTF-16-Einheiten, \s wie in JS (mit U+FEFF, ohne U+0085), \w und \b
//! nur ASCII, Groß/klein nur bei ASCII-Buchstaben, `.` ohne \n \r U+2028 U+2029. Treffer der Reihe nach von links,
//! ohne Überlappung, wie `replace(/…/g)`. Nur Text – an die Maschine geht von hier nichts.

type U = Vec<u16>;

pub const ISSUE_REPO: &str = "Andys-3D-World/cnc-craft";
pub const BUG_TEMPLATE: &str = "bug_report.yml";
/// GitHub nimmt längere Adressen nicht sicher an
pub const MAX_URL: usize = 8000;
const HIDDEN: &str = "•••";

/// Auswahl-Werte genau wie in bug_report.yml (GitHub füllt Auswahlfelder nur mit dem exakten Text)
pub const AREAS: [&str; 14] = [
    "Drawing / design",
    "Import (SVG, DXF, PDF, EPS, PLT, LightBurn, images, STL, 3MF, OBJ, PLY, GLB, STEP)",
    "Export (SVG, DXF, PDF, PLT)",
    "Generators (box, gear, puzzle, name …)",
    "Router CAM / toolpaths",
    "Laser (layers, image engraving)",
    "Plasma",
    "Simulation / G-code editor",
    "Machine control / connection",
    "Flash board / Wi-Fi setup / settings ($$)",
    "Wiring diagrams",
    "Camera",
    "Updates / installation",
    "Other",
];
pub const SEVERITIES: [&str; 4] = [
    "Small (looks wrong, typo, inconvenient)",
    "Medium (a feature does not work, but there is a workaround)",
    "Big (crash, data lost, job cannot be done)",
    "Safety (machine moved unexpectedly, did not stop, laser/spindle stayed on)",
];

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct BugInfo {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub mode: String,
    pub board: String,
    pub firmware: String,
    /// "" | "usb" | "net"
    pub connection: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BugReport {
    pub title: String,
    pub what: String,
    pub steps: String,
    pub expected: String,
    pub area: String,
    pub severity: String,
    /// None = Systemangaben abgewählt
    pub info: Option<BugInfo>,
    /// Maschine/Board mitschicken
    pub machine: bool,
    /// leer = Konsole abgewählt
    pub console_lines: Vec<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Zeichenklassen wie in JavaScript (je UTF-16-Einheit)
// ---------------------------------------------------------------------------------------------------------------

fn is_s(u: u16) -> bool {
    matches!(u, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}
fn is_w(u: u16) -> bool {
    u < 128 && ((u as u8).is_ascii_alphanumeric() || u == b'_' as u16)
}
fn is_d(u: u16) -> bool {
    (0x30..=0x39).contains(&u)
}
fn is_hex(u: u16) -> bool {
    u < 128 && (u as u8).is_ascii_hexdigit()
}
fn is_lt(u: u16) -> bool {
    matches!(u, 0x0A | 0x0D | 0x2028 | 0x2029)
}
fn c(ch: char) -> u16 {
    ch as u16
}
fn u(s: &str) -> U {
    s.encode_utf16().collect()
}

/// Text mit Lese-Hilfen für die Muster
struct T<'a>(&'a [u16]);
impl T<'_> {
    fn at(&self, i: usize) -> Option<u16> {
        self.0.get(i).copied()
    }
    fn is(&self, i: usize, ch: char) -> bool {
        self.at(i) == Some(c(ch))
    }
    fn test(&self, i: usize, f: impl Fn(u16) -> bool) -> bool {
        self.at(i).is_some_and(f)
    }
    /// \b: Wortzeichen auf genau einer Seite
    fn wb(&self, i: usize) -> bool {
        let a = i > 0 && self.test(i - 1, is_w);
        a != self.test(i, is_w)
    }
    /// Ende einer Folge passender Zeichen ab i
    fn run(&self, mut i: usize, f: impl Fn(u16) -> bool) -> usize {
        while self.test(i, &f) {
            i += 1;
        }
        i
    }
    /// genau dieser Text (Groß/klein egal, nur ASCII); Ende oder None
    fn ci(&self, i: usize, lit: &str) -> Option<usize> {
        for (k, b) in lit.bytes().enumerate() {
            let x = self.at(i + k)?;
            if x >= 128 || !(x as u8).eq_ignore_ascii_case(&b) {
                return None;
            }
        }
        Some(i + lit.len())
    }
    /// genau dieser Text (Groß/klein zählt)
    fn lit(&self, i: usize, lit: &str) -> Option<usize> {
        for (k, b) in lit.bytes().enumerate() {
            if self.at(i + k)? != b as u16 {
                return None;
            }
        }
        Some(i + lit.len())
    }
    /// `.*$` mit m-Schalter: bis vor das nächste Zeilenende
    fn line_end(&self, i: usize) -> usize {
        self.run(i, |u| !is_lt(u))
    }
}

/// Treffer der Reihe nach ersetzen wie `replace(/…/g, …)`. f(t, i): Ok((Ende, Ersatz)) = Treffer ab i;
/// Err(k) = kein Treffer ab i und – nachgewiesen – auch keiner vor k (k > i)
fn replace(s: &[u16], f: impl Fn(&T, usize) -> Result<(usize, U), usize>) -> U {
    let t = T(s);
    let (mut out, mut i, mut last) = (U::with_capacity(s.len()), 0, 0);
    while i < s.len() {
        match f(&t, i) {
            Ok((e, r)) => {
                out.extend_from_slice(&s[last..i]);
                out.extend(r);
                i = e;
                last = e;
            }
            Err(k) => i = k.max(i + 1),
        }
    }
    out.extend_from_slice(&s[last..]);
    out
}
fn cat(a: &[u16], b: &str) -> U {
    let mut v = a.to_vec();
    v.extend(b.encode_utf16());
    v
}
fn no(i: usize) -> Result<(usize, U), usize> {
    Err(i + 1)
}

// ---------------------------------------------------------------------------------------------------------------
// Die einzelnen Muster (in derselben Reihenfolge wie in cleanText)
// ---------------------------------------------------------------------------------------------------------------

/// /(\/Users\/|\/home\/)[^/\\\s"'<>]+/gi → "$1<user>"
fn users(t: &T, i: usize) -> Result<(usize, U), usize> {
    let Some(e) = t.ci(i, "/users/").or_else(|| t.ci(i, "/home/")) else { return no(i) };
    let r = t.run(e, |u| !(is_s(u) || [c('/'), c('\\'), c('"'), c('\''), c('<'), c('>')].contains(&u)));
    if r == e {
        return no(i);
    }
    Ok((r, cat(&t.0[i..e], "<user>")))
}

/// /([A-Za-z]:[\\/]Users[\\/])[^/\\"'<>\n]+/gi → "$1<user>"
fn win_users(t: &T, i: usize) -> Result<(usize, U), usize> {
    let slash = |u: u16| u == c('\\') || u == c('/');
    let ok = t.test(i, |u| u < 128 && (u as u8).is_ascii_alphabetic())
        && t.is(i + 1, ':')
        && t.test(i + 2, slash)
        && t.ci(i + 3, "users").is_some()
        && t.test(i + 8, slash);
    if !ok {
        return no(i);
    }
    let e = i + 9;
    let r = t.run(e, |u| ![c('/'), c('\\'), c('"'), c('\''), c('<'), c('>'), c('\n')].contains(&u));
    if r == e {
        return no(i);
    }
    Ok((r, cat(&t.0[i..e], "<user>")))
}

/// /[\w.+-]+@[\w-]+(?:\.[\w-]+)+/g → "<email>"
fn email(t: &T, i: usize) -> Result<(usize, U), usize> {
    let a = t.run(i, |u| is_w(u) || u == c('.') || u == c('+') || u == c('-'));
    // jeder Anfang innerhalb derselben Folge endet am selben Zeichen: geht es hier nicht, dort auch nicht
    let fail = Err(a.max(i + 1));
    if a == i || !t.is(a, '@') {
        return fail;
    }
    let lab = |u: u16| is_w(u) || u == c('-');
    let mut k = t.run(a + 1, lab);
    if k == a + 1 {
        return fail;
    }
    let mut parts = 0;
    while t.is(k, '.') {
        let e = t.run(k + 1, lab);
        if e == k + 1 {
            break;
        }
        k = e;
        parts += 1;
    }
    if parts == 0 {
        return fail;
    }
    Ok((k, u("<email>")))
}

/// /\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b/gi → "<mac>"
fn mac(t: &T, i: usize) -> Result<(usize, U), usize> {
    if !t.wb(i) {
        return no(i);
    }
    let mut p = i;
    for k in 0..6 {
        if !(t.test(p, is_hex) && t.test(p + 1, is_hex)) {
            return no(i);
        }
        p += 2;
        if k < 5 {
            if !(t.is(p, ':') || t.is(p, '-')) {
                return no(i);
            }
            p += 1;
        }
    }
    if !t.wb(p) {
        return no(i);
    }
    Ok((p, u("<mac>")))
}

/// Mögliche Enden von (?:25[0-5]|2[0-4]\d|1?\d?\d) ab p, in der Reihenfolge, in der JS sie probiert
fn octet(t: &T, p: usize) -> Vec<usize> {
    let mut v = Vec::new();
    let d = |i: usize| t.test(i, is_d);
    if t.is(p, '2') && t.is(p + 1, '5') && t.test(p + 2, |u| (c('0')..=c('5')).contains(&u)) {
        v.push(p + 3);
    }
    if t.is(p, '2') && t.test(p + 1, |u| (c('0')..=c('4')).contains(&u)) && d(p + 2) {
        v.push(p + 3);
    }
    // 1?\d?\d: erst mit „1“, dann ohne; \d? erst mit, dann ohne
    if t.is(p, '1') {
        if d(p + 1) && d(p + 2) {
            v.push(p + 3);
        }
        if d(p + 1) {
            v.push(p + 2);
        }
    }
    if d(p) && d(p + 1) {
        v.push(p + 2);
    }
    if d(p) {
        v.push(p + 1);
    }
    v
}
fn ip4_rest(t: &T, p: usize, k: usize) -> Option<usize> {
    for e in octet(t, p) {
        if k == 3 {
            if t.wb(e) {
                return Some(e);
            }
        } else if t.is(e, '.') {
            if let Some(r) = ip4_rest(t, e + 1, k + 1) {
                return Some(r);
            }
        }
    }
    None
}
/// IPv4 (Zahlen 0–255, Wortgrenzen) → "<ip>"
fn ip4(t: &T, i: usize) -> Result<(usize, U), usize> {
    if !t.wb(i) {
        return no(i);
    }
    match ip4_rest(t, i, 0) {
        Some(e) => Ok((e, u("<ip>"))),
        None => no(i),
    }
}

/// /\b(?:[0-9a-f]{0,4}:){2,7}[0-9a-f]{1,4}\b/gi → "<ip>", wenn „::“ mit Buchstabe oder mindestens 4 Doppelpunkte
fn ip6(t: &T, i: usize) -> Result<(usize, U), usize> {
    if !t.wb(i) {
        return no(i);
    }
    let mut ends = Vec::new();
    let mut p = i;
    while ends.len() < 7 {
        let h = t.run(p, is_hex);
        if h - p > 4 || !t.is(h, ':') {
            break;
        }
        p = h + 1;
        ends.push(p);
    }
    for n in (2..=ends.len()).rev() {
        let st = ends[n - 1];
        let h = t.run(st, is_hex);
        if (1..=4).contains(&(h - st)) && t.wb(h) {
            let m = &t.0[i..h];
            let dbl = m.windows(2).any(|w| w == [c(':'), c(':')]);
            let letter = m.iter().any(|&u| u < 128 && (u as u8).is_ascii_hexdigit() && !(u as u8).is_ascii_digit());
            let colons = m.iter().filter(|&&u| u == c(':')).count();
            let r = if (dbl && letter) || colons >= 4 { u("<ip>") } else { m.to_vec() };
            return Ok((h, r));
        }
    }
    no(i)
}

/// /(\$(?:5[1-4]|3[0-3]\d)\s*=\s*)\S.*$/gm → "$1•••" (MKS: WLAN in $51–$54, grblHAL: WLAN in $74–$77, Hostname in $3xx)
fn dollar(t: &T, i: usize) -> Result<(usize, U), usize> {
    if !t.is(i, '$') {
        return no(i);
    }
    let q = if t.is(i + 1, '5') && t.test(i + 2, |u| (c('1')..=c('4')).contains(&u)) {
        i + 3
    } else if t.is(i + 1, '7') && t.test(i + 2, |u| (c('4')..=c('7')).contains(&u)) {
        i + 3
    } else if t.is(i + 1, '3') && t.test(i + 2, |u| (c('0')..=c('3')).contains(&u)) && t.test(i + 3, is_d) {
        i + 4
    } else {
        return no(i);
    };
    let q = t.run(q, is_s);
    if !t.is(q, '=') {
        return no(i);
    }
    let r = t.run(q + 1, is_s);
    if !t.test(r, |u| !is_s(u)) {
        return no(i);
    }
    Ok((t.line_end(r + 1), cat(&t.0[i..r], HIDDEN)))
}

/// /(\[ESP\d{3}\])\s*\S.*$/gm → "$1•••"
fn esp(t: &T, i: usize) -> Result<(usize, U), usize> {
    let Some(p) = t.lit(i, "[ESP") else { return no(i) };
    if !(t.test(p, is_d) && t.test(p + 1, is_d) && t.test(p + 2, is_d) && t.is(p + 3, ']')) {
        return no(i);
    }
    let g = p + 4;
    let r = t.run(g, is_s);
    if !t.test(r, |u| !is_s(u)) {
        return no(i);
    }
    Ok((t.line_end(r + 1), cat(&t.0[i..g], HIDDEN)))
}

/// /(\bP=\d+\s+T=\w\s+V=)\S.*$/gm → "$1•••" („[ESP401]P=53 T=S V=…“)
fn esp401(t: &T, i: usize) -> Result<(usize, U), usize> {
    if !t.wb(i) {
        return no(i);
    }
    let Some(p) = t.lit(i, "P=") else { return no(i) };
    let d = t.run(p, is_d);
    let s1 = t.run(d, is_s);
    if d == p || s1 == d {
        return no(i);
    }
    let Some(p) = t.lit(s1, "T=") else { return no(i) };
    if !t.test(p, is_w) {
        return no(i);
    }
    let s2 = t.run(p + 1, is_s);
    if s2 == p + 1 {
        return no(i);
    }
    let Some(g) = t.lit(s2, "V=") else { return no(i) };
    if !t.test(g, |u| !is_s(u)) {
        return no(i);
    }
    Ok((t.line_end(g + 1), cat(&t.0[i..g], HIDDEN)))
}

/// /(tcp:\/\/)[^\s:/<]+/gi → "$1<host>"
fn tcp(t: &T, i: usize) -> Result<(usize, U), usize> {
    let Some(e) = t.ci(i, "tcp://") else { return no(i) };
    let r = t.run(e, |u| !(is_s(u) || u == c(':') || u == c('/') || u == c('<')));
    if r == e {
        return no(i);
    }
    Ok((r, cat(&t.0[i..e], "<host>")))
}

/// /\b[\w-]+\.local\b/gi → "<host>.local"
fn local(t: &T, i: usize) -> Result<(usize, U), usize> {
    let a = t.run(i, |u| is_w(u) || u == c('-'));
    // jeder Anfang innerhalb derselben Folge endet am selben Zeichen
    let fail = Err(a.max(i + 1));
    if !t.wb(i) {
        return no(i);
    }
    if a == i {
        return fail;
    }
    match t.ci(a, ".local") {
        Some(e) if t.wb(e) => Ok((e, u("<host>.local"))),
        _ => fail,
    }
}

/// Enden der Schlüsselnamen ab p, in der Reihenfolge der Alternativen
/// (PWD|PASSWORD|PASSWORT|PASS|PSK|SSID|HOSTNAME|HOST\s*NAME|AP[_ ]?NAME)
fn key_names(t: &T, p: usize) -> Vec<usize> {
    let mut v: Vec<usize> = ["PWD", "PASSWORD", "PASSWORT", "PASS", "PSK", "SSID", "HOSTNAME"]
        .iter()
        .filter_map(|k| t.ci(p, k))
        .collect();
    if let Some(e) = t.ci(p, "HOST") {
        if let Some(e) = t.ci(t.run(e, is_s), "NAME") {
            v.push(e);
        }
    }
    if let Some(e) = t.ci(p, "AP") {
        if t.test(e, |u| u == c('_') || u == c(' ')) {
            if let Some(e) = t.ci(e + 1, "NAME") {
                v.push(e);
            }
        }
        if let Some(e) = t.ci(e, "NAME") {
            v.push(e);
        }
    }
    v
}
/// \s*[=:]\s* und der Wert dahinter: (Anfang des Werts, Ende) oder None
fn key_value(t: &T, e: usize) -> Option<(usize, usize)> {
    let f = t.run(e, is_s);
    if !(t.is(f, '=') || t.is(f, ':')) {
        return None;
    }
    let h = t.run(f + 1, is_s);
    let v1 = |u: u16| !(is_s(u) || u == c(':') || u == c(']'));
    let v2 = |u: u16| !(is_s(u) || u == c(':') || u == c(']') || u == c('='));
    let mut k = t.run(h, v1);
    if k == h {
        return None;
    }
    while t.is(k, ' ') && t.test(k + 1, v2) {
        k = t.run(k + 1, v2);
    }
    Some((h, k))
}
/// SECRET_KEYS: /((?:\$?[\w/]*?(?:…Namen…))\s*[=:]\s*)([^\s:\]]+(?: [^\s:\]=]+)*)/gi → "$1•••"
fn secret(t: &T, i: usize) -> Result<(usize, U), usize> {
    let mut reach = i;
    // \$? erst mit, dann ohne; [\w/]*? so kurz wie möglich
    for q in [if t.is(i, '$') { Some(i + 1) } else { None }, Some(i)].into_iter().flatten() {
        let mut p = q;
        loop {
            for e in key_names(t, p) {
                if let Some((h, end)) = key_value(t, e) {
                    return Ok((end, cat(&t.0[i..h], HIDDEN)));
                }
            }
            if !t.test(p, |u| is_w(u) || u == c('/')) {
                break;
            }
            p += 1;
        }
        reach = reach.max(p);
    }
    // jeder spätere Anfang bis `reach` probiert nur Stellen, die hier schon fehlschlugen
    Err(reach)
}

/// Eine Zeile (oder mehrere) von persönlichen Daten befreien – als UTF-16 wie in JS
pub fn clean_u(s: &[u16]) -> U {
    let mut v = replace(s, users);
    for f in [win_users, email, mac, ip4, ip6, dollar, esp, esp401, tcp, local, secret] {
        v = replace(&v, f);
    }
    v
}
pub fn clean_text(s: &str) -> String {
    String::from_utf16_lossy(&clean_u(&u(s)))
}

/// String.prototype.trim (JS-Leerzeichen und Zeilenenden)
fn trim_u(s: &[u16]) -> &[u16] {
    let a = s.iter().position(|&x| !is_s(x)).unwrap_or(s.len());
    let b = s.iter().rposition(|&x| !is_s(x)).map_or(a, |k| k + 1);
    &s[a..b]
}
fn trimmed(s: &str) -> U {
    trim_u(&u(s)).to_vec()
}
/// leer oder nur Leerzeichen (wie `!s.trim()`)
pub fn is_blank(s: &str) -> bool {
    trimmed(s).is_empty()
}

/// Betriebssystem so, wie es im Formular steht – nur wenn eindeutig (Windows 10/11, Linux-Paket wissen wir nicht)
pub fn os_option(os: &str, arch: &str) -> String {
    if os == "macos" {
        return (if arch == "aarch64" { "macOS (Apple chip)" } else { "macOS (Intel)" }).into();
    }
    String::new()
}

pub fn os_text(os: &str, arch: &str) -> String {
    let n = match os {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        "" => "?",
        o => o,
    };
    if arch.is_empty() {
        n.into()
    } else {
        format!("{n} ({arch})")
    }
}

pub fn machine_text(i: &BugInfo) -> String {
    let mode = match i.mode.as_str() {
        "mill" => "Router",
        "laser" => "Laser",
        "plasma" => "Plasma",
        m => m,
    };
    [mode, i.board.as_str(), i.firmware.as_str()].iter().filter(|s| !s.is_empty()).map(|s| clean_text(s)).collect::<Vec<_>>().join(" · ")
}

/// Letzte n Konsolenzeilen, bereinigt (n = 0 wie slice(-0): alle)
pub fn console_tail(lines: &[String], n: usize) -> Vec<String> {
    let kept: Vec<&String> = lines.iter().filter(|l| !trimmed(l).is_empty()).collect();
    let from = if n == 0 { 0 } else { kept.len().saturating_sub(n) };
    kept[from..].iter().map(|l| clean_text(l)).collect()
}

pub fn conn_text(c: &str) -> &'static str {
    if c == "net" {
        "Wi-Fi / network"
    } else {
        "USB"
    }
}

/// Alles als Markdown – für „In die Zwischenablage kopieren“
pub fn report_markdown(r: &BugReport) -> String {
    let title = clean_text(&r.title);
    let mut out: Vec<String> = vec![format!("## {}", if title.is_empty() { "Bug" } else { title.as_str() }), String::new()];
    let sec = |out: &mut Vec<String>, h: &str, v: &str| {
        let v = trimmed(v);
        if !v.is_empty() {
            out.push(format!("### {h}"));
            out.push(String::from_utf16_lossy(&clean_u(&v)));
            out.push(String::new());
        }
    };
    if let Some(i) = &r.info {
        out.push(format!("- **Version:** {}", clean_text(&i.version)));
        out.push(format!("- **OS:** {}", os_text(&i.os, &i.arch)));
        if r.machine {
            out.push(format!("- **Machine:** {}", machine_text(i)));
            if !i.connection.is_empty() {
                out.push(format!("- **Connection:** {}", conn_text(&i.connection)));
            }
        }
    }
    if !r.area.is_empty() {
        out.push(format!("- **Area:** {}", r.area));
    }
    if !r.severity.is_empty() {
        out.push(format!("- **Severity:** {}", r.severity));
    }
    out.push(String::new());
    sec(&mut out, "What happened?", &r.what);
    sec(&mut out, "Steps to reproduce", &r.steps);
    sec(&mut out, "What did you expect instead?", &r.expected);
    if !r.console_lines.is_empty() {
        out.push("### Console output".into());
        out.push("```text".into());
        out.extend(r.console_lines.iter().map(|l| clean_text(l)));
        out.push("```".into());
        out.push(String::new());
    }
    out.join("\n")
}

/// wie URLSearchParams.toString(): Leerzeichen → +, nur *-._ und Buchstaben/Ziffern bleiben, sonst %XX (UTF-8)
fn form_enc(s: &[u16], out: &mut String) {
    for b in String::from_utf16_lossy(s).bytes() {
        match b {
            b' ' => out.push('+'),
            b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            _ if b.is_ascii_alphanumeric() => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
}

/// Felder für die Adresse; what/steps/expected als UTF-16 (beim Kürzen kann ein Ersatzpaar zerfallen, wie in JS)
fn build_url(r: &BugReport, what: &[u16], steps: &[u16], expected: &[u16], lines: &[String]) -> String {
    let mut q: Vec<(&str, U)> = vec![("template", u(BUG_TEMPLATE))];
    let mut title = u("[Bug] ");
    let ct = clean_u(&u(&r.title));
    let ct = trim_u(&ct);
    title.extend_from_slice(&ct[..ct.len().min(200)]);
    q.push(("title", title));
    if let Some(i) = &r.info {
        q.push(("version", u(&(clean_text(&i.version) + " Beta"))));
        let os = os_option(&i.os, &i.arch);
        if !os.is_empty() {
            q.push(("os", u(&os)));
        }
        if r.machine {
            let m = machine_text(i);
            if !m.is_empty() {
                q.push(("machine", u(&m)));
            }
            if !i.connection.is_empty() {
                q.push(("connection", u(conn_text(&i.connection))));
            }
        }
    }
    if !r.area.is_empty() {
        q.push(("area", u(&r.area)));
    }
    if !r.severity.is_empty() {
        q.push(("severity", u(&r.severity)));
    }
    for (k, v) in [("what", what), ("steps", steps), ("expected", expected)] {
        let v = trim_u(v);
        if !v.is_empty() {
            q.push((k, clean_u(v)));
        }
    }
    if !lines.is_empty() {
        q.push(("console", u(&lines.iter().map(|l| clean_text(l)).collect::<Vec<_>>().join("\n"))));
    }
    address(&q)
}

/// Adresse „Neues Issue“ aus Feldern (Name wie im Formular, Text ungekürzt)
fn address(q: &[(&str, U)]) -> String {
    let mut url = format!("https://github.com/{ISSUE_REPO}/issues/new?");
    for (n, (k, v)) in q.iter().enumerate() {
        if n > 0 {
            url.push('&');
        }
        url.push_str(k);
        url.push('=');
        form_enc(v, &mut url);
    }
    url
}

/// dasselbe für andere Formulare (okreport.rs); die Texte müssen schon bereinigt sein (`clean_text`)
pub fn form_address(fields: &[(&str, String)]) -> String {
    address(&fields.iter().map(|(k, v)| (*k, u(v))).collect::<Vec<_>>())
}

/// Adresse der GitHub-Seite „Neues Issue“ mit vorausgefüllten Feldern. Wird sie zu lang, fallen zuerst die ältesten
/// Konsolenzeilen weg, danach wird der Text gekürzt. full = false: nicht alles passte hinein (dann alles in die
/// Zwischenablage legen).
pub fn issue_url(r: &BugReport, max: usize) -> (String, bool) {
    let (what, steps, expected) = (u(&r.what), u(&r.steps), u(&r.expected));
    let mut lines: &[String] = &r.console_lines;
    let mut url = build_url(r, &what, &steps, &expected, lines);
    while url.len() > max && !lines.is_empty() {
        lines = &lines[1usize.max(lines.len().div_ceil(10))..];
        url = build_url(r, &what, &steps, &expected, lines);
    }
    // Texte selbst zu lang (sehr selten): Beschreibung kürzen, bis es passt – alles steht auch in der Zwischenablage
    let full = lines.len() == r.console_lines.len();
    let mut keep = 1.0f64;
    while url.len() > max && keep > 0.05 {
        keep *= 0.7;
        let cut = |s: &[u16]| s[..((s.len() as f64 * keep).floor() as usize).min(s.len())].to_vec();
        url = build_url(r, &cut(&what), &cut(&steps), &cut(&expected), &[]);
    }
    (url, full && keep == 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Cases {
        clean: Vec<(String, String)>,
        tail: Vec<(Vec<String>, usize, Vec<String>)>,
        os: Vec<(String, String, String, String)>,
        machine: Vec<(BugInfo, String)>,
        markdown: Vec<(BugReport, String)>,
        url: Vec<(BugReport, usize, String, bool)>,
    }

    /// Zeichen für Zeichen wie src/bugReport.ts (Fälle aus tests/bugReport.test.ts)
    #[test]
    fn same_as_typescript() {
        let k: Cases = serde_json::from_str(include_str!("../../tests/fixtures/bugreport-cases.json")).unwrap();
        assert!(k.clean.len() > 500, "zu wenige Fälle: {}", k.clean.len());
        for (i, o) in &k.clean {
            assert_eq!(&clean_text(i), o, "cleanText({i:?})");
        }
        for (l, n, o) in &k.tail {
            assert_eq!(&console_tail(l, *n), o);
        }
        for (os, arch, opt, txt) in &k.os {
            assert_eq!(&os_option(os, arch), opt);
            assert_eq!(&os_text(os, arch), txt);
        }
        for (i, o) in &k.machine {
            assert_eq!(&machine_text(i), o);
        }
        for (r, o) in &k.markdown {
            assert_eq!(&report_markdown(r), o);
        }
        for (r, max, url, full) in &k.url {
            let (a, b) = issue_url(r, *max);
            assert_eq!(&a, url);
            assert_eq!(&b, full);
        }
    }

    /// the field names, areas and severities of the GitHub form (.github/ISSUE_TEMPLATE/bug_report.yml)
    #[test]
    fn same_fields_as_the_github_form() {
        let yml = include_str!("../../.github/ISSUE_TEMPLATE/bug_report.yml").replace("\r\n", "\n");
        for id in ["version", "os", "area", "severity", "what", "steps", "expected", "machine", "connection", "console"] {
            assert!(yml.contains(&format!("id: {id}\n")), "{id}");
        }
        let os = [os_option("macos", "aarch64"), os_option("macos", "x86_64")];
        for v in AREAS.iter().chain(&SEVERITIES).copied().chain(os.iter().map(|s| s.as_str())) {
            assert!(yml.contains(&format!("- {v}\n")), "{v}");
        }
    }

    #[test]
    fn hides_the_usual_things() {
        assert_eq!(clean_text("Connected to 192.168.4.1:8080"), "Connected to <ip>:8080");
        assert_eq!(clean_text("[ESP401]P=53 T=S V=HomeNet"), "[ESP401]•••");
        assert_eq!(clean_text("/Users/max/a.svg"), "/Users/<user>/a.svg");
        assert_eq!(clean_text("12:30:45 G1 X10.5"), "12:30:45 G1 X10.5");
    }
}
