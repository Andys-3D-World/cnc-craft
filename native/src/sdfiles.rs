//! DATEIEN AUF DER SD-KARTE DES BOARDS: auflisten, holen, schreiben, löschen, Ordner anlegen, umbenennen – über die
//! Weboberfläche des Boards (WLAN), auf demselben Weg wie der Job auf der Karte (sdjob.rs). Hier nur Protokoll und Regeln
//! für Namen, ohne Fenster (sdwin.rs) und ohne Maschine; gestartet wird hier nie etwas.
//!
//! Belegt aus dem Quelltext der Firmware (gelesen 21.12.2026):
//! - **Grbl_ESP32 / MKS DLC32** (makerbase-mks/MKS-DLC32-FIRMWARE, WebUI/WebServer.cpp `handle_direct_SDFileList`):
//!   `GET /upload?path=…&action=delete|deletedir|createdir&filename=…&dontlist=yes`, Antwort JSON `files` (name, size als
//!   Text „12.34 KB“, Ordner „-1“), `path`, `total`, `used`, `occupation`, `status`. Holen: `/SD/<pfad>`. Umbenennen gibt es
//!   nicht. `deletedir` löscht samt Inhalt. Ohne Karte `{"status":"No SD Card"}`, belegt `{"status":"Busy"}`. Bricht das
//!   Hochladen ab, bleibt der angefangene Teil auf der Karte liegen (`UPLOAD_FILE_ABORTED`).
//! - **FluidNC** (bdring/FluidNC, WebUI/WebUIServer.cpp `handleFileOps`): dieselben Anfragen, dazu `action=rename&newname=…`
//!   (seit Juli 2023); Größe als Zahl. Holen: `/sd/<pfad>`. `deletedir` löscht samt Inhalt. Abgebrochene Teile räumt sie weg.
//! - **grblHAL** (grblHAL/Plugin_WebUI, fs_handlers.c `fs_action_handler`): `delete`, `createdir`, `deletedir` (nur leere
//!   Ordner); kein Umbenennen, `dontlist` unbekannt. Ohne Karte 400. Pfad und Name liegen in Feldern von 100 Zeichen ohne
//!   Prüfung der Länge, der Kopf beim Hochladen auch (Plugin_networking/http_upload.h) – darum die Grenzen hier. Ein Name mit
//!   mehr als 40 Zeichen oder `?` `!` `~` lässt sich dort nicht starten (Plugin_SD_card, fs_stream.c `filename_valid`).
//! - **Marlin** kann nur auflisten (M20) und löschen (M30); eine Datei zurücklesen kann es nicht – hier nicht dabei.
//!
//! Namen vom Board sind fremder Text: Anzeige nur über `shown`, in Adressen nur prozent-kodiert, zum Starten nur `startable`.
use crate::camfetch::url_encode;
use crate::sdjob::{self, enc_path, get, Answer};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

/// Pfad samt Name höchstens so lang (Feldgrößen von grblHAL, siehe oben)
pub const MAX_PATH: usize = 55;
/// Name einer neuen Datei; länger startet grblHAL nicht
pub const MAX_NAME: usize = 40;
/// größte Datei beim Hochladen
pub const MAX_FILE: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fw {
    Hal,
    Fluid,
    /// Grbl_ESP32 und die MKS-Boards
    Esp,
}
impl Fw {
    /// wie `sdjob::run_line_of`
    pub fn of(firmware: &str) -> Fw {
        let f = firmware.to_lowercase();
        if f.contains("grblhal") {
            Fw::Hal
        } else if f.contains("fluidnc") {
            Fw::Fluid
        } else {
            Fw::Esp
        }
    }
    pub fn can_rename(self) -> bool {
        self == Fw::Fluid
    }
}

/// Zugang zur Karte eines Boards
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub host: String,
    pub port: u16,
    pub fw: Fw,
    /// Einhängepunkt der Karte bei grblHAL („/sd“), sonst leer – steht in der Antwort auf die Wurzel
    pub base: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// genau wie vom Board (nur so findet es die Datei wieder)
    pub name: String,
    pub dir: bool,
    /// Bytes; manche Boards melden nur gerundet („12.34 KB“)
    pub size: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    /// Ordner ab der Wurzel der Karte, „/“ oder „/teile“
    pub dir: String,
    pub entries: Vec<Entry>,
    /// Bytes gesamt und belegt (gerundet), wenn das Board es sagt
    pub total: Option<f64>,
    pub used: Option<f64>,
}
impl Listing {
    /// gibt es den Namen schon? (FAT unterscheidet Groß und klein nicht)
    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|e| same(&e.name, name))
    }
    pub fn free(&self) -> Option<f64> {
        Some((self.total? - self.used?).max(0.0))
    }
}

pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

type Cancel<'a> = &'a dyn Fn() -> bool;

// ------------------------------------------------------------ Namen

/// Zur Anzeige: Steuerzeichen und unsichtbare Zeichen (auch die, die die Schreibrichtung umdrehen) werden „·“
pub fn shown(name: &str) -> String {
    let bad = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fffd}');
    name.chars().take(120).map(|c| if bad(c) { '·' } else { c }).collect()
}

/// Lässt sich mit dem Namen vom Board etwas anfangen? Err = Fehler-Kennung
pub fn usable(dir: &str, name: &str) -> Result<(), String> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '"', '\u{fffd}']) || name.chars().any(char::is_control) {
        return Err("name".into());
    }
    if join(dir, name).len() > MAX_PATH {
        return Err("long".into());
    }
    Ok(())
}

pub fn join(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}
pub fn parent(dir: &str) -> String {
    match dir.rfind('/') {
        Some(i) if i > 0 => dir[..i].to_string(),
        _ => "/".into(),
    }
}

/// Name für eine neue Datei oder einen Ordner: nur Zeichen, die jede Firmware überall versteht. Umlaute werden
/// ausgeschrieben, Leerzeichen zu „_“. Leer = nichts Brauchbares übrig
pub fn new_name(name: &str) -> String {
    let mut o = String::new();
    for c in name.trim().chars() {
        match c {
            'ä' => o.push_str("ae"),
            'ö' => o.push_str("oe"),
            'ü' => o.push_str("ue"),
            'Ä' => o.push_str("Ae"),
            'Ö' => o.push_str("Oe"),
            'Ü' => o.push_str("Ue"),
            'ß' => o.push_str("ss"),
            'ł' => o.push('l'),
            'Ł' => o.push('L'),
            c if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') => o.push(c),
            c if c.is_ascii() => o.push('_'),
            c => {
                let before = o.len();
                o.extend(std::iter::once(c).nfd().filter(char::is_ascii_alphanumeric));
                if o.len() == before {
                    o.push('_');
                }
            }
        }
    }
    let o = o.trim_matches('.');
    if !o.chars().any(|c| c.is_ascii_alphanumeric()) {
        return String::new();
    }
    // zu lang: vorne kürzen, die Endung bleibt
    match o.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 8 && !stem.is_empty() => format!("{}.{ext}", &stem[..stem.len().min(MAX_NAME - 1 - ext.len())]),
        _ => o[..o.len().min(MAX_NAME)].to_string(),
    }
}

/// Darf der Pfad in die Startzeile? Nur Zeichen, die auf der Leitung nichts anderes bedeuten (`?` `!` `~` und alles ab 0x80
/// fängt GRBL unterwegs ab, `[ESP…]` trennt an Leerzeichen)
pub fn startable(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or("");
    path.starts_with('/') && path.len() <= MAX_PATH && !name.is_empty() && name.len() <= MAX_NAME && !path.contains("..") && path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
}

/// Name für eine Datei auf dem Computer (jedes System): nichts, was aus dem Ordner hinausführt oder Windows stört
pub fn local_name(name: &str) -> String {
    let s: String = shown(name).chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '·') { '_' } else { c }).collect();
    let s = s.trim_matches([' ', '.']).to_string();
    let stem = s.split('.').next().unwrap_or("").to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if s.is_empty() || device {
        format!("_{s}")
    } else {
        s
    }
}

/// Was von der Datei auf der Karte liefe, im selben Zuschnitt wie ein eigener Job. Err = Fehler-Kennung: „toolchange:N“
/// und „empty“ wie sdjob.rs, „lines:N“ = Zeile, die das Board anders lesen könnte als CNC Craft
pub fn runs_as(bytes: &[u8]) -> Result<(String, usize), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("lines:{}", bytes[..e.valid_up_to()].iter().filter(|b| **b == b'\n').count() + 1))?;
    let mut lines = vec![];
    for (i, l) in text.split('\n').enumerate() {
        let l = l.strip_suffix('\r').unwrap_or(l);
        // länger als der Zeilenpuffer (255): das Board schnitte die Zeile ab oder hörte mitten im Job auf
        // $-Befehle und [ESP…] stellen etwas um; „/“ (Satz ausblenden) und ein altes Zeilenende lesen nicht alle gleich
        if l.len() > 240 || !l.is_ascii() || l.bytes().any(|b| b.is_ascii_control() && b != b'\t') || l.trim_start().starts_with(['$', '[', '/', '<', '{']) {
            return Err(format!("lines:{}", i + 1));
        }
        // eine Klammer mitten in der Klammer oder ohne Ende zählt nicht überall gleich
        let (code, open) = (l.split(';').next().unwrap_or(""), l.matches('(').count());
        if open > 1 || (open == 1 && (l.matches(')').count() != 1 || l.find(')') < l.find('(') || code.len() != l.len())) || (open == 0 && code.contains(')')) {
            return Err(format!("lines:{}", i + 1));
        }
        lines.push(l.to_string());
    }
    sdjob::file_text(&lines)
}

// ------------------------------------------------------------ Antworten

/// „12.34 KB“ (formatBytes / btoa) oder eine Zahl in Bytes
fn size_of(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
    let n: f64 = s[..end].parse().ok()?;
    let f = match s[end..].trim().to_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        "TB" => 1024.0f64.powi(4),
        _ => return None,
    };
    Some(n * f)
}

/// Statuszeile des Boards für eine Meldung: kurz und ohne Steuerzeichen
fn board(status: &str) -> String {
    format!("board:{}", shown(status).chars().take(80).collect::<String>().trim())
}

struct Reply {
    json: Value,
    status: String,
}

/// Antwort der Weboberfläche auf `/upload` lesen; die üblichen Ablehnungen werden zu Fehler-Kennungen
fn reply(a: &Answer, fw: Fw) -> Result<Reply, String> {
    match a.code {
        200..=299 => {}
        // ohne Anmeldung schickt Grbl_ESP32 zur Startseite
        300..=399 | 401 | 403 => return Err("auth".into()),
        400 if fw == Fw::Hal => return Err("no-card".into()),
        404 => return Err("no-card-web".into()),
        c => return Err(format!("http-{c}")),
    }
    if !a.whole {
        return Err("broken-read".into());
    }
    // Namen stehen ungeschützt in der Antwort: Steuerzeichen darin machten sie sonst ganz unlesbar
    let text: String = String::from_utf8_lossy(&a.body).chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let json: Value = match serde_json::from_str(text.trim()) {
        Ok(v @ Value::Object(_)) => v,
        _ if text.trim_start().starts_with('<') => return Err("no-card-web".into()),
        _ => return Err("answer".into()),
    };
    let status = json["status"].as_str().unwrap_or("").to_string();
    if json["files"].is_null() && json["path"].is_null() {
        let l = status.to_lowercase();
        return Err(if l.contains("no sd") || l.contains("not present") {
            "no-card".into()
        } else if l.contains("busy") {
            "card-busy".into()
        } else if l.contains("authentication") {
            "auth".into()
        } else if l.contains("does not exist") {
            "gone".into()
        } else {
            board(&status)
        });
    }
    Ok(Reply { json, status })
}

fn entries(v: &Value) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for f in v["files"].as_array().into_iter().flatten() {
        let Some(name) = f["name"].as_str().filter(|n| !n.is_empty() && *n != "." && *n != "..") else { continue };
        let size = size_of(&f["size"]);
        out.push(Entry { name: name.to_string(), dir: size.is_some_and(|s| s < 0.0), size: size.unwrap_or(0.0).max(0.0) });
    }
    out
}

fn query(card: &Card, dir: &str) -> String {
    let p = format!("{}{}", card.base, if card.base.is_empty() || dir != "/" { dir } else { "" });
    format!("/upload?path={}", url_encode(&p))
}

// ------------------------------------------------------------ Vorgänge

/// Ordner auflisten. Die Wurzel merkt sich nebenbei den Einhängepunkt (`card.base`)
pub fn list(card: &mut Card, dir: &str, cancel: Cancel) -> Result<Listing, String> {
    let r = reply(&get(&card.host, card.port, &query(card, dir), &|_, _| {}, cancel)?, card.fw)?;
    if card.fw == Fw::Hal && dir == "/" && card.base.is_empty() {
        let p = r.json["path"].as_str().unwrap_or("").trim_end_matches('/');
        if p.starts_with('/') && startable(p) {
            card.base = p.to_string();
        }
    }
    let total = size_of(&r.json["total"]).filter(|t| *t > 0.0);
    Ok(Listing { dir: dir.to_string(), entries: entries(&r.json), total, used: total.and(size_of(&r.json["used"])).filter(|u| *u >= 0.0) })
}

/// Datei holen. `got` = (angekommen, angekündigt)
pub fn read(card: &Card, path: &str, got: &dyn Fn(usize, usize), cancel: Cancel) -> Result<Vec<u8>, String> {
    // Grbl_ESP32 und MKS nennen die Karte /SD/, FluidNC und grblHAL /sd/
    let dirs = if card.fw == Fw::Esp { ["/SD", "/sd"] } else { ["/sd", "/SD"] };
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    let mut why = "gone";
    for d in dirs {
        let a = get(&card.host, card.port, &format!("{d}{}", enc_path(path)), got, cancel)?;
        match a.code {
            200 => {}
            300..=399 | 401 | 403 => return Err("auth".into()),
            500 => {
                why = "no-card";
                continue;
            }
            _ => continue,
        }
        // eine Seite („nicht gefunden“, Anmeldung) statt der Datei
        let start = String::from_utf8_lossy(&a.body[..a.body.len().min(200)]).trim_start().to_lowercase();
        if !matches!(ext.as_str(), "html" | "htm") && (start.starts_with("<!doctype") || start.starts_with("<html")) {
            continue;
        }
        if a.body.len() >= MAX_FILE - 65536 {
            return Err("big".into());
        }
        return if a.whole { Ok(a.body) } else { Err("broken-read".into()) };
    }
    Err(why.into())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Delete,
    /// nur leere Ordner: zwei der drei Firmwares löschten den Inhalt sonst ungefragt mit
    DeleteDir,
    MakeDir,
    Rename(String),
}

/// Einen Eintrag ändern. Ok nur, wenn das Board es bestätigt – `name` so, wie es ihn gemeldet hat
pub fn act(card: &mut Card, dir: &str, name: &str, what: &Act, cancel: Cancel) -> Result<(), String> {
    usable(dir, name)?;
    let (action, extra) = match what {
        Act::Delete => ("delete", String::new()),
        Act::DeleteDir => {
            if !list(card, &join(dir, name), cancel)?.entries.is_empty() {
                return Err("not-empty".into());
            }
            ("deletedir", String::new())
        }
        Act::MakeDir => ("createdir", String::new()),
        Act::Rename(to) => {
            if !card.fw.can_rename() {
                return Err("no-rename".into());
            }
            usable(dir, to)?;
            ("rename", format!("&newname={}", url_encode(to)))
        }
    };
    let q = format!("{}&action={action}&filename={}{extra}&dontlist=yes", query(card, dir), url_encode(name));
    let r = reply(&get(&card.host, card.port, &q, &|_, _| {}, cancel)?, card.fw)?;
    let want = match what {
        Act::Delete | Act::DeleteDir => format!("{name} deleted"),
        Act::MakeDir => format!("{name} created"),
        Act::Rename(to) => format!("{name} renamed to {to}"),
    };
    if r.status == want {
        return Ok(());
    }
    let l = r.status.to_lowercase();
    Err(match what {
        // ältere Fassung ohne „rename“: sie sagt „Ok“ und tut nichts
        Act::Rename(_) if l == "ok" => "no-rename".into(),
        Act::Delete | Act::DeleteDir if l.ends_with(" does not exist!") => "gone".into(),
        Act::MakeDir if l.ends_with(" already exists!") => "exists".into(),
        _ => board(&r.status),
    })
}

/// Schreiben und zurücklesen. Ok(true) = gleich, Ok(false) = angenommen, aber nicht zurücklesbar. Bricht es ab, wird der
/// angefangene Teil weggeräumt (Grbl_ESP32 lässt ihn liegen); klappt das nicht, endet die Fehler-Kennung auf „+rest“
pub fn write(card: &mut Card, dir: &str, name: &str, bytes: &[u8], progress: &dyn Fn(usize, usize), cancel: Cancel) -> Result<bool, String> {
    usable(dir, name)?;
    if new_name(name) != name {
        return Err("name".into());
    }
    let path = format!("{}{}", card.base, join(dir, name));
    if path.len() > MAX_PATH {
        return Err("long".into());
    }
    // Bevor das erste Stück hinausgeht, liegt dort noch unberührt, was vorher da war
    let begun = std::cell::Cell::new(false);
    let progress = &|a: usize, b: usize| {
        begun.set(true);
        progress(a, b);
    };
    // zurückgelesen wird ohne den Einhängepunkt; upload_as liest unter dem Pfad, unter dem es schreibt
    let r = if card.base.is_empty() {
        sdjob::upload_as(&card.host, card.port, &path, bytes, progress, cancel)
    } else {
        sdjob::upload_as(&card.host, card.port, &path, bytes, progress, cancel).and_then(|_| match read(card, &join(dir, name), &|_, _| {}, cancel) {
            Ok(b) if b == bytes => Ok(true),
            Ok(_) => Err("verify".into()),
            Err(e) if e == "cancelled" => Err(e),
            Err(_) => Ok(false),
        })
    };
    let half = |e: &str| matches!(e, "cancelled" | "broken" | "verify" | "no-answer") || e.starts_with("board:") && (e.contains("fail") || e.contains("error"));
    r.map_err(|e| if begun.get() && half(&e) && !tidy(card, dir, name) { format!("{e}+rest") } else { e })
}

/// Angefangene Datei entfernen; true = sie ist weg. Das Board braucht nach dem Abbruch einen Moment
fn tidy(card: &mut Card, dir: &str, name: &str) -> bool {
    let t0 = std::time::Instant::now();
    let late = || t0.elapsed() > std::time::Duration::from_secs(8);
    while !late() {
        std::thread::sleep(std::time::Duration::from_millis(300));
        match list(card, dir, &late) {
            Ok(l) if !l.has(name) => return true,
            Ok(_) => {
                let _ = act(card, dir, name, &Act::Delete, &late);
            }
            // Karte herausgezogen: dort lässt sich nichts mehr aufräumen, und starten lässt sich davon auch nichts
            Err(e) if e == "no-card" => return true,
            Err(_) => {}
        }
    }
    false
}

/// Ist das im selben Zuschnitt wie `job`? Kommentare und Leerzeilen zählen nicht (sie bewegen nichts)
pub fn same_job(bytes: &[u8], job: &[String]) -> Result<bool, String> {
    Ok(runs_as(bytes)? == sdjob::file_text(job)?)
}

/// Schein-Board mit einer Karte im Speicher, Antworten wie im Quelltext der drei Firmwares
#[cfg(test)]
pub(crate) mod fake {
    use super::Fw;
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[derive(Default)]
    pub struct State {
        /// Pfad → Inhalt; None = Ordner
        pub files: BTreeMap<String, Option<Vec<u8>>>,
        /// jede Anfrage (erste Zeile), dekodiert
        pub asked: Vec<String>,
        /// statt der Karte: Zustandscode und Text
        pub deny: Option<(u16, String)>,
        /// alte FluidNC: „rename“ unbekannt, Antwort „Ok“
        pub no_rename: bool,
        /// jede Antwort dauert so lange; beim Hochladen und Holen je 4 KB
        pub slow: Duration,
        /// die Karte nimmt nur so viele Bytes an, dann bricht die Leitung ab
        pub break_at: Option<usize>,
        /// Holen: Content-Length stimmt, aber die Leitung bricht vorher ab
        pub short_read: bool,
    }
    pub struct Board {
        pub port: u16,
        pub st: Arc<Mutex<State>>,
    }
    impl Board {
        pub fn put(&self, path: &str, body: &str) {
            self.st.lock().unwrap().files.insert(path.into(), Some(body.as_bytes().to_vec()));
        }
        pub fn dir(&self, path: &str) {
            self.st.lock().unwrap().files.insert(path.into(), None);
        }
        pub fn paths(&self) -> Vec<String> {
            self.st.lock().unwrap().files.keys().cloned().collect()
        }
    }

    fn unescape(s: &str) -> String {
        let (b, mut o, mut i) = (s.as_bytes(), vec![], 0);
        while i < b.len() {
            if b[i] == b'%' {
                o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                o.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8(o).unwrap()
    }

    pub fn start(fw: Fw) -> Board {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let st = Arc::new(Mutex::new(State::default()));
        let s2 = st.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                serve(s, fw, &s2);
            }
        });
        Board { port, st }
    }

    fn text_size(n: usize) -> String {
        if n < 1024 {
            format!("{n} B")
        } else {
            format!("{:.2} KB", n as f64 / 1024.0)
        }
    }

    fn listing(st: &State, fw: Fw, dir: &str, status: &str) -> String {
        let mount = if fw == Fw::Hal { "/sd" } else { "" };
        let d = dir.trim_end_matches('/');
        let d = d.strip_prefix(mount).unwrap_or(d);
        let mut rows = vec![];
        for (p, c) in &st.files {
            let Some(n) = p.strip_prefix(&format!("{d}/")).filter(|n| !n.contains('/')) else { continue };
            rows.push(match (fw, c) {
                (Fw::Fluid, Some(c)) => format!("{{\"name\":\"{n}\",\"shortname\":\"{n}\",\"size\":{},\"datetime\":\"\"}}", c.len()),
                (Fw::Fluid, None) => format!("{{\"name\":\"{n}\",\"shortname\":\"{n}\",\"size\":-1,\"datetime\":\"\"}}"),
                (_, Some(c)) => format!("{{\"name\":\"{n}\",\"shortname\":\"{n}\",\"size\":\"{}\",\"datetime\":\"\"}}", text_size(c.len())),
                (_, None) => format!("{{\"name\":\"{n}\",\"shortname\":\"{n}\",\"size\":\"-1\",\"datetime\":\"\"}}"),
            });
        }
        format!("{{\"files\":[{}],\"path\":\"{mount}{d}/\",\"total\":\"14.83 GB\",\"used\":\"1.50 GB\",\"occupation\":\"10\",\"mode\":\"direct\",\"status\":\"{status}\"}}", rows.join(","))
    }

    fn serve(mut s: TcpStream, fw: Fw, st: &Mutex<State>) {
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let (mut buf, mut chunk) = (vec![], [0u8; 4096]);
        let h = loop {
            let k = s.read(&mut chunk).unwrap_or(0);
            if k == 0 {
                return;
            }
            buf.extend_from_slice(&chunk[..k]);
            if let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break h + 4;
            }
        };
        let head = String::from_utf8_lossy(&buf[..h]).to_string();
        let line = head.lines().next().unwrap().to_string();
        let mut parts = line.split(' ');
        let (method, url) = (parts.next().unwrap(), parts.next().unwrap());
        let (slow, deny, break_at, short) = {
            let mut g = st.lock().unwrap();
            g.asked.push(format!("{method} {}", unescape(url)));
            (g.slow, g.deny.clone(), g.break_at, g.short_read)
        };
        let send = |s: &mut TcpStream, code: u16, body: &[u8]| {
            let _ = s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
            let _ = s.write_all(body);
        };
        if method == "GET" {
            std::thread::sleep(slow);
        }
        if let Some((code, text)) = deny {
            return send(&mut s, code, text.as_bytes());
        }
        let mount = if fw == Fw::Hal { "/sd" } else { "" };
        if method == "POST" {
            let want: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap();
            let mut dead = false;
            while buf.len() < h + want && !dead {
                std::thread::sleep(slow);
                let k = s.read(&mut chunk).unwrap_or(0);
                dead = k == 0 || break_at.is_some_and(|b| buf.len() > b);
                buf.extend_from_slice(&chunk[..k]);
            }
            let body = &buf[h..];
            let find = |p: &str| body.windows(p.len()).position(|w| w == p.as_bytes());
            let Some(at) = find("filename=\"") else { return };
            let name: String = body[at + 10..].iter().take_while(|b| **b != b'"').map(|b| *b as char).collect();
            let from = find("octet-stream\r\n\r\n").unwrap() + 16;
            let to = if dead { body.len() } else { body.len() - body.iter().rev().skip(3).position(|b| *b == b'\n').unwrap() - 5 };
            let mut g = st.lock().unwrap();
            // FluidNC räumt einen abgebrochenen Teil selbst weg, Grbl_ESP32 nicht
            if !dead || fw != Fw::Fluid {
                g.files.insert(name.strip_prefix(mount).unwrap().to_string(), Some(body[from..to].to_vec()));
            }
            let dir = name.rsplit_once('/').unwrap().0.to_string();
            let j = listing(&g, fw, &dir, if fw == Fw::Hal { "ok" } else { "Ok" });
            drop(g);
            if !dead {
                send(&mut s, 200, j.as_bytes());
            }
            return;
        }
        let web = if fw == Fw::Esp { "/SD" } else { "/sd" };
        if let Some(p) = url.strip_prefix(web) {
            let f = st.lock().unwrap().files.get(&unescape(p)).cloned().flatten();
            let Some(f) = f else { return send(&mut s, 404, b"<html>404</html>") };
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", f.len()).as_bytes());
            let end = if short { f.len() / 2 } else { f.len() };
            for c in f[..end].chunks(4096) {
                std::thread::sleep(slow);
                if s.write_all(c).is_err() {
                    return;
                }
            }
            if fw == Fw::Esp && !short {
                let _ = s.write_all(&[0; 700]); // die MKS-Firmware schickt immer volle Blöcke
            }
            return;
        }
        let Some(q) = url.strip_prefix("/upload?") else { return send(&mut s, 404, b"") };
        let arg = |k: &str| q.split('&').find_map(|p| p.strip_prefix(&format!("{k}="))).map(unescape).unwrap_or_default();
        let (dir, name) = (arg("path"), arg("filename"));
        let mut g = st.lock().unwrap();
        let at = format!("{}/{name}", dir.trim_end_matches('/').strip_prefix(mount).unwrap_or(dir.trim_end_matches('/')));
        let status = match arg("action").as_str() {
            "" => if fw == Fw::Hal { "ok".into() } else { "Ok".to_string() },
            "delete" => if g.files.get(&at).is_some_and(Option::is_some) && g.files.remove(&at).is_some() { format!("{name} deleted") } else { format!("{name} does not exist!") },
            "deletedir" => {
                // samt Inhalt, wie bei Grbl_ESP32 und FluidNC
                g.files.retain(|p, _| *p != at && !p.starts_with(&format!("{at}/")));
                format!("{name} deleted")
            }
            "createdir" => if g.files.contains_key(&at) { format!("{name} already exists!") } else { g.files.insert(at, None); format!("{name} created") },
            "rename" if fw == Fw::Fluid && !g.no_rename => {
                let new = arg("newname");
                let c = g.files.remove(&at).unwrap();
                g.files.insert(at.replace(&name, &new), c);
                format!("{name} renamed to {new}")
            }
            _ => "Ok".into(),
        };
        let dir_ok = dir.trim_end_matches('/').strip_prefix(mount).unwrap_or("");
        let j = if fw == Fw::Esp && !dir_ok.is_empty() && !g.files.contains_key(dir_ok) { format!("{{\"status\":\" {dir} does not exist on SD Card\"}}") } else { listing(&g, fw, &dir, &status) };
        drop(g);
        if fw == Fw::Fluid {
            let (a, b) = j.split_at(j.len() / 2);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n", a.len(), b.len()).as_bytes());
        } else {
            send(&mut s, 200, j.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::time::Duration;

    const ALL: [Fw; 3] = [Fw::Esp, Fw::Fluid, Fw::Hal];
    fn card(b: &fake::Board, fw: Fw) -> Card {
        Card { host: "127.0.0.1".into(), port: b.port, fw, base: String::new() }
    }
    fn go() -> bool {
        false
    }
    fn names(l: &Listing) -> Vec<&str> {
        l.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn lists_files_and_folders_of_every_firmware() {
        for fw in ALL {
            let b = fake::start(fw);
            b.put("/a.nc", &"x".repeat(2048));
            b.dir("/teile");
            b.put("/teile/mit leer.nc", "G0");
            let mut c = card(&b, fw);
            let l = list(&mut c, "/", &go).unwrap();
            assert_eq!(names(&l), ["a.nc", "teile"], "{fw:?}");
            assert_eq!((l.entries[0].dir, l.entries[0].size, l.entries[1].dir), (false, 2048.0, true), "{fw:?}");
            assert!(l.total.unwrap() > 15e9 && l.used.unwrap() < 2e9 && l.free().unwrap() > 13e9);
            assert_eq!(c.base, if fw == Fw::Hal { "/sd" } else { "" });
            assert_eq!(names(&list(&mut c, "/teile", &go).unwrap()), ["mit leer.nc"], "{fw:?}");
            assert_eq!(read(&c, "/teile/mit leer.nc", &|_, _| {}, &go).unwrap(), b"G0", "{fw:?}");
            assert_eq!(read(&c, "/weg.nc", &|_, _| {}, &go), Err("gone".into()), "{fw:?}");
        }
    }

    #[test]
    fn says_why_the_card_cannot_be_read() {
        for (fw, code, text, why) in [
            (Fw::Esp, 200, "{\"status\":\"No SD Card\"}", "no-card"),
            (Fw::Fluid, 200, "{\"status\":\"No SD card\"}", "no-card"),
            (Fw::Hal, 400, "", "no-card"),
            (Fw::Esp, 200, "{\"status\":\"Busy\"}", "card-busy"),
            (Fw::Esp, 200, "{\"status\":\" /x does not exist on SD Card\"}", "gone"),
            (Fw::Esp, 401, "", "auth"),
            (Fw::Esp, 302, "", "auth"),
            (Fw::Esp, 404, "", "no-card-web"),
            (Fw::Fluid, 200, "<!DOCTYPE html><html></html>", "no-card-web"),
            (Fw::Esp, 500, "", "http-500"),
            (Fw::Esp, 200, "quatsch", "answer"),
            (Fw::Esp, 200, "{\"status\":\"Etwas\\u001b[31m anderes\"}", "board:Etwas·[31m anderes"),
        ] {
            let b = fake::start(fw);
            b.st.lock().unwrap().deny = Some((code, text.into()));
            assert_eq!(list(&mut card(&b, fw), "/", &go), Err(why.into()), "{fw:?} {code} {text}");
        }
        // „Upload failed“ vom letzten Mal steht noch in der Antwort: die Liste stimmt trotzdem
        let b = fake::start(Fw::Esp);
        b.st.lock().unwrap().deny = Some((200, "{\"files\":[{\"name\":\"a.nc\",\"size\":\"1 B\"}],\"path\":\"/\",\"status\":\"Upload failed\"}".into()));
        assert_eq!(names(&list(&mut card(&b, Fw::Esp), "/", &go).unwrap()), ["a.nc"]);
    }

    #[test]
    fn deletes_exactly_the_named_file_and_only_empty_folders() {
        for fw in ALL {
            let b = fake::start(fw);
            b.put("/a.nc", "1");
            b.put("/a b&action=x.nc", "2");
            b.dir("/voll");
            b.put("/voll/wichtig.nc", "3");
            b.dir("/leer");
            let mut c = card(&b, fw);
            list(&mut c, "/", &go).unwrap();
            act(&mut c, "/", "a b&action=x.nc", &Act::Delete, &go).unwrap();
            assert_eq!(b.paths(), ["/a.nc", "/leer", "/voll", "/voll/wichtig.nc"], "{fw:?}");
            assert_eq!(act(&mut c, "/", "voll", &Act::DeleteDir, &go), Err("not-empty".into()), "{fw:?}");
            act(&mut c, "/", "leer", &Act::DeleteDir, &go).unwrap();
            assert_eq!(act(&mut c, "/", "weg.nc", &Act::Delete, &go), Err("gone".into()), "{fw:?}");
            act(&mut c, "/voll", "wichtig.nc", &Act::Delete, &go).unwrap();
            assert_eq!(b.paths(), ["/a.nc", "/voll"], "{fw:?}");
            // Namen, die aus dem Ordner hinausführen, gehen gar nicht erst hinaus
            let n = b.st.lock().unwrap().asked.len();
            for bad in ["..", ".", "", "../a.nc", "a\nb", "a\\b", "a\"b"] {
                assert_eq!(act(&mut c, "/", bad, &Act::Delete, &go), Err("name".into()), "{bad:?}");
            }
            assert_eq!(act(&mut c, "/", &"x".repeat(60), &Act::Delete, &go), Err("long".into()));
            assert_eq!(b.st.lock().unwrap().asked.len(), n);
        }
    }

    #[test]
    fn makes_folders_and_renames_only_where_the_firmware_can() {
        for fw in ALL {
            let b = fake::start(fw);
            b.put("/a.nc", "1");
            let mut c = card(&b, fw);
            list(&mut c, "/", &go).unwrap();
            act(&mut c, "/", "neu", &Act::MakeDir, &go).unwrap();
            assert_eq!(act(&mut c, "/", "neu", &Act::MakeDir, &go), Err("exists".into()));
            let r = act(&mut c, "/", "a.nc", &Act::Rename("b.nc".into()), &go);
            assert_eq!(r, if fw == Fw::Fluid { Ok(()) } else { Err("no-rename".into()) }, "{fw:?}");
            assert_eq!(b.paths().contains(&"/b.nc".to_string()), fw == Fw::Fluid);
        }
        // ältere FluidNC: sagt „Ok“ und tut nichts
        let b = fake::start(Fw::Fluid);
        b.put("/a.nc", "1");
        b.st.lock().unwrap().no_rename = true;
        assert_eq!(act(&mut card(&b, Fw::Fluid), "/", "a.nc", &Act::Rename("b.nc".into()), &go), Err("no-rename".into()));
    }

    #[test]
    fn writes_into_a_folder_and_reads_back() {
        let text = "G1 X1 Y2\n".repeat(3000);
        for fw in ALL {
            let b = fake::start(fw);
            b.dir("/teile");
            let mut c = card(&b, fw);
            list(&mut c, "/", &go).unwrap();
            let last = Cell::new((0, 0));
            assert_eq!(write(&mut c, "/teile", "neu.nc", text.as_bytes(), &|a, b| last.set((a, b)), &go), Ok(true), "{fw:?}");
            assert_eq!(b.st.lock().unwrap().files["/teile/neu.nc"].as_deref(), Some(text.as_bytes()), "{fw:?}");
            assert!(last.get().0 == last.get().1 && last.get().0 > text.len());
            assert_eq!(write(&mut c, "/", "a b.nc", b"x", &|_, _| {}, &go), Err("name".into()));
        }
    }

    #[test]
    fn a_stopped_or_broken_upload_leaves_nothing_behind() {
        let text = "G1 X1 Y2\n".repeat(400_000);
        for fw in ALL {
            let b = fake::start(fw);
            b.st.lock().unwrap().slow = Duration::from_millis(2);
            let mut c = card(&b, fw);
            list(&mut c, "/", &go).unwrap();
            let sent = Cell::new(0);
            let t0 = std::time::Instant::now();
            let r = write(&mut c, "/", "halb.nc", text.as_bytes(), &|a, _| sent.set(a), &|| sent.get() > 100_000);
            assert_eq!(r, Err("cancelled".into()), "{fw:?}");
            assert!(sent.get() < 200_000, "stops at once, not at the end");
            assert!(t0.elapsed() < Duration::from_secs(8));
            assert!(b.paths().is_empty(), "{fw:?} {:?}", b.paths());
            // abgebrochen, bevor etwas hinausging: die alte Datei bleibt
            b.put("/halb.nc", "alt");
            assert_eq!(write(&mut c, "/", "halb.nc", text.as_bytes(), &|_, _| {}, &|| true), Err("cancelled".into()));
            assert_eq!(b.st.lock().unwrap().files.remove("/halb.nc"), Some(Some(b"alt".to_vec())), "{fw:?}");
            // die Leitung reißt ab
            b.st.lock().unwrap().break_at = Some(50_000);
            let r = write(&mut c, "/", "halb.nc", text.as_bytes(), &|_, _| {}, &go);
            assert!(matches!(&r, Err(e) if e == "broken" || e == "no-answer"), "{fw:?} {r:?}");
            assert!(b.paths().is_empty(), "{fw:?} {:?}", b.paths());
        }
    }

    #[test]
    fn a_download_can_be_stopped_and_half_a_file_is_an_error() {
        for fw in ALL {
            let b = fake::start(fw);
            b.put("/gross.nc", &"G1 X1 Y2\n".repeat(100_000));
            let c = card(&b, fw);
            b.st.lock().unwrap().slow = Duration::from_millis(5);
            let have = Cell::new((0, 0));
            assert_eq!(read(&c, "/gross.nc", &|a, n| have.set((a, n)), &|| have.get().0 > 40_000), Err("cancelled".into()));
            assert_eq!(have.get().1, 900_000);
            let mut g = b.st.lock().unwrap();
            (g.slow, g.short_read) = (Duration::ZERO, true);
            drop(g);
            assert_eq!(read(&c, "/gross.nc", &|_, _| {}, &go), Err("broken-read".into()), "{fw:?}");
        }
    }

    #[test]
    fn names_from_the_board_are_foreign_text() {
        assert_eq!(shown("a\u{1b}[31m\u{202e}cn.b\n"), "a·[31m·cn.b·");
        assert_eq!(new_name("Größe Müller Ä.nc"), "Groesse_Mueller_Ae.nc");
        assert_eq!(new_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(new_name("a?b!c~d.nc"), "a_b_c_d.nc");
        assert_eq!(new_name("Żółw é.gcode"), "Zolw_e.gcode");
        assert_eq!(new_name(" .. "), "");
        assert_eq!(new_name("日本"), "");
        let long = new_name(&format!("{}.gcode", "x".repeat(90)));
        assert!(long.len() == MAX_NAME && long.ends_with("x.gcode"), "{long}");
        assert!(startable("/teile/a-1_b.nc"));
        for bad in ["/a b.nc", "/a?.nc", "/a!.nc", "/a~.nc", "/ä.nc", "/a]\n$H.nc", "a.nc", "/", "/../a.nc", "/a%.nc"] {
            assert!(!startable(bad), "{bad:?}");
        }
        assert!(!startable(&format!("/{}", "x".repeat(41))));
        assert_eq!(local_name("../a:b.nc"), "_a_b.nc");
        assert_eq!(local_name("con.nc"), "_con.nc");
        assert_eq!(local_name("..."), "_");
    }

    #[test]
    fn only_a_file_the_board_reads_like_we_do_can_be_started() {
        assert_eq!(runs_as(b"%\r\n(Kopf)\r\nG21 (mm)\r\ng1 x1 f500 ; hin\r\nM5\r\n%\r\n").unwrap().1, 3);
        for (bad, e) in [
            ("G0 X1\n$H\n", "lines:2"),
            ("G0 X1\n[ESP444]RESTART\n", "lines:2"),
            ("/G0 X1\n", "lines:1"),
            ("G0 X1 (a (b) G1 Z-9)\n", "lines:1"),
            ("G0 X1 (offen\n", "lines:1"),
            ("G0 X1 ) Z-9\n", "lines:1"),
            ("G0 X1 ; ( \nG1\n", "lines:1"),
            ("G0 X1\rG1 Z-9\n", "lines:1"),
            ("G0 X1\nM6 T2\n", "toolchange:2"),
            ("(nur Text)\n", "empty"),
        ] {
            assert_eq!(runs_as(bad.as_bytes()), Err(e.to_string()), "{bad:?}");
        }
        assert_eq!(runs_as(b"G0 X1\nG0 \xff\n"), Err("lines:2".into()));
        assert_eq!(runs_as(format!("G0 X1 ({})\n", "x".repeat(250)).as_bytes()), Err("lines:1".into()));
        let job: Vec<String> = ["G21", "G1 X1 F500"].map(String::from).to_vec();
        assert_eq!(same_job(b"(x)\nG21\n\nG1 X1 F500\n", &job), Ok(true));
        assert_eq!(same_job(b"G21\nG1 X2 F500\n", &job), Ok(false));
    }
}
