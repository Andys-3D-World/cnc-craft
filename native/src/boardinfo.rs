//! BOARD-INFO ($I) IM PROBESTÜCK – wie mi_parse_info / mi_last_board_info in src-ui/machinfo.rs und requestInfo in
//! src/machine.ts: 2,5 s nach dem Verbinden einmal still `$I` (nur GRBL-Familie, nie im Job), die Antwortzeilen
//! ([VER:…], [OPT:…], MKS-Name, „FW version:“, Hostname) werden gelesen. Die Seite „Einstellungen ($$)“ zeigt sie als
//! Karte, die Flash-Seite das zuletzt gesehene Board. Gespeichert wird nur in die eigene Datei des Probestücks
//! (natstore.rs, Schlüssel `cnc_craft_board_info` wie in der App) – nie in die settings.json der App.
//! Die regulären Ausdrücke der App sind hier von Hand nachgebaut. Anders als die App: kein `[ESP800]` danach (die
//! ESP-Firmware-Zeile kommt nur, wenn das Board sie von selbst schickt), das Datum steht als JJJJ-MM-TT.
//! Texte vom Board sind fremder Text: in der Oberfläche nur als Text gezeichnet.
use serde_json::{json, Value};

pub const INFO_KEY: &str = "cnc_craft_board_info";
/// so lange nach dem Verbinden wird gefragt (setTimeout 2500 in connect())
pub const ASK_AFTER_MS: u128 = 2500;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardInfo {
    pub name: String,
    pub version: String,
    pub date: String,
    pub options: String,
    pub rx: f64,
    pub fw: String,
    pub host: String,
    pub raw: Vec<String>,
}

/// JS `trim()` (Leerraum wie String.prototype.trim)
fn trim(s: &str) -> String {
    s.trim_matches(crate::gcodesim::js_space).to_string()
}

/// `/^(.*)\.(\d{8})$/`: Version und Datum „1.1h.20190825“
fn ver_date(s: &str) -> Option<(String, String)> {
    let i = s.rfind('.')?;
    let d = &s[i + 1..];
    (d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit())).then(|| (s[..i].to_string(), d.to_string()))
}

/// `/MKS[ _]DLC32[ A-Za-z0-9_]*/`: erster Treffer
fn mks(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(p) = text[from..].find("MKS") {
        let i = from + p;
        let j = i + 3;
        if b.get(j).is_some_and(|c| *c == b' ' || *c == b'_') && text[j + 1..].starts_with("DLC32") {
            let mut e = j + 1 + 5;
            while e < b.len() && (b[e] == b' ' || b[e] == b'_' || b[e].is_ascii_alphanumeric()) {
                e += 1;
            }
            return Some(text[i..e].to_string());
        }
        from = i + 1;
    }
    None
}

/// `/FW version:\s*([^,#\]]+)/i`
fn fw_version(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    let i = low.find("fw version:")? + "fw version:".len();
    let rest = text[i..].trim_start_matches(crate::gcodesim::js_space);
    let v: String = rest.chars().take_while(|c| !matches!(c, ',' | '#' | ']')).collect();
    (!v.is_empty()).then_some(v)
}

fn host_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
}

/// `/hostname:\s*([A-Za-z0-9_.-]+)/i` oder `/^\$(?:System\/Hostname|ESP112|Hostname|300|320)=([A-Za-z0-9_.-]+)\s*$/`
fn hostname(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    if let Some(p) = low.find("hostname:") {
        let rest = text[p + 9..].trim_start_matches(crate::gcodesim::js_space);
        let v: String = rest.chars().take_while(|c| host_char(*c)).collect();
        if !v.is_empty() {
            return Some(v);
        }
    }
    for k in ["System/Hostname", "ESP112", "Hostname", "300", "320"] {
        if let Some(rest) = text.strip_prefix(&format!("${k}=")) {
            let v: String = rest.chars().take_while(|c| host_char(*c)).collect();
            let tail = &rest[v.len()..];
            if !v.is_empty() && tail.chars().all(crate::gcodesim::js_space) {
                return Some(v);
            }
        }
    }
    None
}

/// `/^\[(VER|OPT|ESP|MSG:.*(MKS|Version))/i` oder `/FW (version|target|HW)/i`
fn info_like(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let head = ["[ver", "[opt", "[esp"].iter().any(|p| low.starts_with(p))
        || (low.starts_with("[msg:") && (low[5..].contains("mks") || low[5..].contains("version")));
    head || ["fw version", "fw target", "fw hw"].iter().any(|p| low.contains(p))
}

impl BoardInfo {
    /// eine Zeile vom Board auswerten (mi_parse_info); true = etwas Neues erkannt
    pub fn parse(&mut self, text: &str) -> bool {
        let mut hit = false;
        if let Some(body) = text.strip_prefix("[VER:").and_then(|b| b.strip_suffix(']')).filter(|b| !b.contains(['\n', '\r'])) {
            let parts: Vec<&str> = body.split(':').collect();
            let first = trim(parts[0]);
            let rest = trim(&parts[1..].join(":"));
            if first.contains(',') {
                // MKS: "1.0.10,20250113"
                let mut it = first.split(',');
                self.version = trim(it.next().unwrap_or(""));
                self.date = trim(it.next().unwrap_or(""));
            } else if let Some((v, d)) = ver_date(&first) {
                // GRBL: "1.1h.20190825"
                self.version = v;
                self.date = d;
            } else {
                self.version = first;
            }
            if !rest.is_empty() {
                self.name = rest;
            }
            hit = true;
        }
        if let Some(body) = text.strip_prefix("[OPT:").and_then(|b| b.strip_suffix(']')).filter(|b| !b.contains(['\n', '\r'])) {
            let p: Vec<&str> = body.split(',').collect();
            self.options = p[0].to_string();
            if let Some(rx) = p.get(2).filter(|s| !s.is_empty()) {
                // parseInt(rx, 10): führende Ziffern nach Leerraum
                let t = rx.trim_start_matches(crate::gcodesim::js_space);
                let (sign, t) = match t.strip_prefix('-') {
                    Some(r) => (-1.0, r),
                    None => (1.0, t.strip_prefix('+').unwrap_or(t)),
                };
                let d: String = t.chars().take_while(char::is_ascii_digit).collect();
                self.rx = d.parse::<f64>().map(|n| sign * n).unwrap_or(0.0);
            }
            hit = true;
        }
        if let Some(m) = mks(text) {
            if self.name.is_empty() {
                self.name = trim(&m.replace('_', " "));
                hit = true;
            }
        }
        if let Some(fw) = fw_version(text) {
            self.fw = trim(&fw);
            hit = true;
        }
        if let Some(h) = hostname(text) {
            self.host = h;
            hit = true;
        }
        if (hit || info_like(text)) && !self.raw.iter().any(|r| r == text) && self.raw.len() < 40 {
            self.raw.push(text.to_string());
        }
        hit
    }

    /// wie in der App gespeichert: alle Felder, dazu Firmware, Port und „gesehen“ (ISO-Zeit, UTC)
    pub fn to_saved(&self, firmware: &str, port: &str, seen: &str) -> Value {
        json!({
            "name": self.name, "version": self.version, "date": self.date, "options": self.options, "rx": self.rx,
            "fw": self.fw, "host": self.host, "raw": self.raw, "firmware": firmware, "port": port, "seen": seen,
        })
    }
}

/// zuletzt gesehenes Board (mi_last_board_info): eigener Speicher über dem der App
pub fn last_seen(st: &crate::settings::Settings) -> Option<Value> {
    st.json(INFO_KEY).filter(Value::is_object)
}

/// speichern (nur in die eigene Datei)
pub fn save_seen(v: &Value) {
    let mut s = crate::natstore::Store::load();
    s.set(INFO_KEY, v.to_string());
    let _ = s.save();
}

/// ISO-Zeit wie `new Date().toISOString()` (UTC)
pub fn iso_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    iso_of(secs as i64)
}
pub fn iso_of(ms: i64) -> String {
    let (days, rem) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // Tage seit 1970 → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let (h, mi, s, msr) = (rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{msr:03}Z")
}

/// „20250113“ → „2025-01-13“ (die App zeigt das Datum im Format des Systems)
pub fn fmt_build_date(d: &str) -> String {
    if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])
    } else {
        d.to_string()
    }
}

/// Zeilen der Karte (Beschriftung, Wert) wie board in settingsh.rs – leere Werte fallen weg
pub fn card_rows(b: &BoardInfo, fw_ver: &str, tx: &crate::texts::Texts) -> Vec<(String, String)> {
    let rx = if b.rx != 0.0 && !b.rx.is_nan() { format!("{} {}", crate::jsmath::js_num(b.rx), tx.t("sp.board.chars")) } else { String::new() };
    let date = if b.date.is_empty() { String::new() } else { fmt_build_date(&b.date) };
    [
        (tx.t("sp.board.name"), b.name.clone()),
        (tx.t("sp.board.version"), b.version.clone()),
        (tx.t("sp.board.date"), date),
        (tx.t("sp.board.firmware"), fw_ver.to_string()),
        (tx.t("sp.board.buffer"), rx),
        (tx.t("sp.board.esp"), b.fw.clone()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect()
}

/// Liste der eingebauten Funktionen aus [OPT:…] (OPT_KEYS in settingsh.rs): bekannte Buchstaben übersetzt
pub fn options_text(opts: &str, tx: &crate::texts::Texts) -> String {
    const OPT_KEYS: &str = "VNMCPZHTADSR0+*$#IEWL2";
    opts.chars()
        .filter(|ch| OPT_KEYS.contains(*ch))
        .map(|ch| {
            let k = match ch {
                '$' => "sp.opt.dollar".to_string(),
                '#' => "sp.opt.hash".to_string(),
                '*' => "sp.opt.star".to_string(),
                '+' => "sp.opt.plus".to_string(),
                _ => format!("sp.opt.{ch}"),
            };
            if tx.has_key(&k) {
                tx.t(&k)
            } else {
                ch.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// erste Stelle wie /\d+(\.\d+)+/ (min = Anzahl „.Zahl“-Gruppen mindestens, max = höchstens) – wie in src-ui/flashpw.rs
fn digits_at(b: &[u8], i: usize, min: usize, max: usize) -> Option<usize> {
    let run = |mut j: usize| {
        let s = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        (j > s).then_some(j)
    };
    let mut j = run(i)?;
    let mut groups = 0;
    while groups < max && j + 1 < b.len() && b[j] == b'.' && b[j + 1].is_ascii_digit() {
        j = run(j + 1)?;
        groups += 1;
    }
    (groups >= min).then_some(j)
}
fn find_ver(s: &str, min: usize, max: usize) -> Option<&str> {
    let b = s.as_bytes();
    (0..b.len()).filter(|&i| b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit())).find_map(|i| digits_at(b, i, min, max).map(|e| &s[i..e]))
}
/// "1.0.10" vs "1.0.4" -> 1 / 0 / -1 (None = nicht vergleichbar)
pub fn cmp_version(a: &str, b: &str) -> Option<i32> {
    let parts = |s: &str| find_ver(s, 1, usize::MAX).map(|m| m.split('.').map(|x| x.parse::<f64>().unwrap_or(f64::NAN)).collect::<Vec<f64>>());
    let (pa, pb) = (parts(a)?, parts(b)?);
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0.0), pb.get(i).copied().unwrap_or(0.0));
        if x != y {
            return Some(if x > y { 1 } else { -1 });
        }
    }
    Some(0)
}
fn has_ci(hay: &str, needle: &str) -> bool {
    hay.to_lowercase().contains(&needle.to_lowercase())
}

/// Hinweis unter dem Vergleich: (Text, Art "newer" | "same" | "older" | "warn")
pub type CmpItem = (String, &'static str);

/// Was ist gerade auf dem Board – und passt die Datei dazu? (board_compare in src-ui/flashpw.rs)
/// `now` = verbunden und Version bekannt; sonst das zuletzt gesehene Board; `file` = (Version, Name) der Datei
pub fn board_compare(tx: &crate::texts::Texts, now: Option<&BoardInfo>, last: Option<&Value>, file: Option<(&str, &str)>) -> Option<(String, Vec<CmpItem>)> {
    let st = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let (name, version, date, seen) = match now.filter(|b| !b.version.is_empty()) {
        Some(b) => (b.name.clone(), b.version.clone(), b.date.clone(), String::new()),
        None => {
            let bi = last?;
            (st(bi, "name"), st(bi, "version"), st(bi, "date"), st(bi, "seen"))
        }
    };
    if version.is_empty() {
        return None;
    }
    // toLocaleDateString: hier JJJJ-MM-TT (der Datumsteil der ISO-Zeit)
    let when = if seen.is_empty() { String::new() } else { format!(" · {}", tx.tv("fl.board.seen", &[("d", seen.chars().take(10).collect())])) };
    let mut items: Vec<CmpItem> = vec![];
    if let Some((fv, fname)) = file {
        let file_name = format!("{fv} {fname}");
        match cmp_version(find_ver(&file_name, 2, 2).unwrap_or(""), &version) {
            Some(1) => items.push((format!("↑ {}", tx.t("fl.board.newer")), "newer")),
            Some(0) => items.push((format!("= {}", tx.t("fl.board.same")), "same")),
            Some(-1) => items.push((format!("↓ {}", tx.t("fl.board.older")), "older")),
            _ => {}
        }
        // MAX-Datei für normales DLC32 oder umgekehrt?
        if has_ci(&name, "DLC32") && has_ci(&file_name, "DLC32") && has_ci(&name, "MAX") != has_ci(&file_name, "MAX") {
            items.push((format!("⚠ {}", tx.tv("fl.board.otherModel", &[("board", name.clone())])), "warn"));
        }
    }
    let nm = [&name, &version].iter().filter(|v| !v.is_empty()).map(|v| v.as_str()).collect::<Vec<_>>().join(" · ");
    let rest = if date.is_empty() { String::new() } else { format!(" ({})", fmt_build_date(&date)) } + &when;
    Some((format!("{}: {nm}{rest}", tx.t("fl.board.now")), items))
}

impl crate::App {
    /// jedes Bild: zur rechten Zeit still `$I` fragen, Neues gleich merken (nur in der eigenen Datei)
    pub fn board_info_poll(&mut self) {
        self.link.info_poll();
        if self.link.info_new {
            self.link.info_new = false;
            let fw = self.link.firmware.clone().unwrap_or_default();
            save_seen(&self.link.info.to_saved(&fw, &self.link.target, &iso_now()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zeilen echter Boards (MKS DLC32 MAX, GRBL 1.1h, FluidNC, grblHAL) wie mi_parse_info der App
    #[test]
    fn parses_like_the_app() {
        let mut b = BoardInfo::default();
        assert!(b.parse("[VER:1.1h.20190825:]"));
        assert_eq!((b.version.as_str(), b.date.as_str(), b.name.as_str()), ("1.1h", "20190825", ""));
        assert!(b.parse("[OPT:VNMZL,15,128]"));
        assert_eq!((b.options.as_str(), b.rx), ("VNMZL", 128.0));
        let mut m = BoardInfo::default();
        assert!(m.parse("[VER:1.0.10,20250113:MKS DLC32 MAX]"));
        assert_eq!((m.version.as_str(), m.date.as_str(), m.name.as_str()), ("1.0.10", "20250113", "MKS DLC32 MAX"));
        let mut f = BoardInfo::default();
        assert!(f.parse("[VER:4.1 FluidNC v4.1.1 (esp32-wifi) :]"));
        assert_eq!(f.version, "4.1 FluidNC v4.1.1 (esp32-wifi)");
        let mut h = BoardInfo::default();
        assert!(h.parse("[VER:1.1f.20250416:]"));
        assert!(h.parse("[OPT:VNMSL,35,1024,3,0]"));
        assert_eq!(h.rx, 1024.0);
        assert!(h.parse("[MSG:Mode=STA:SSID=Home:Status=Connected:IP=192.168.1.7] hostname: mks_grbl"));
        assert_eq!(h.host, "mks_grbl");
        let mut k = BoardInfo::default();
        assert!(k.parse("Welcome MKS_DLC32_V2 board"));
        assert_eq!(k.name, "MKS DLC32 V2 board");
        assert!(k.parse("FW version: ESP3D 3.0, FW target: grbl"));
        assert_eq!(k.fw, "ESP3D 3.0");
        assert!(k.parse("$Hostname=cnc-1"));
        assert_eq!(k.host, "cnc-1");
        // keine Info: nichts gemerkt
        let mut n = BoardInfo::default();
        assert!(!n.parse("ok"));
        assert!(!n.parse("[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]"));
        assert!(n.raw.is_empty());
        // gleiche Zeile nur einmal
        b.parse("[OPT:VNMZL,15,128]");
        assert_eq!(b.raw.len(), 2);
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(iso_of(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_of(1_765_712_345_678), "2025-12-14T11:39:05.678Z");
        assert_eq!(fmt_build_date("20250113"), "2025-01-13");
        assert_eq!(fmt_build_date("x"), "x");
    }

    #[test]
    fn card_like_the_app() {
        let tx = crate::texts::Texts::new("en");
        let mut b = BoardInfo::default();
        b.parse("[VER:1.1h.20190825:]");
        b.parse("[OPT:VZ+,15,128]");
        let rows = card_rows(&b, "Grbl 1.1h", &tx);
        assert_eq!(rows[0], (tx.t("sp.board.version"), "1.1h".into()));
        assert_eq!(rows.last().unwrap(), &(tx.t("sp.board.buffer"), format!("128 {}", tx.t("sp.board.chars"))));
        assert_eq!(options_text("VZ+Q", &tx), format!("{}, {}, {}", tx.t("sp.opt.V"), tx.t("sp.opt.Z"), tx.t("sp.opt.plus")));
    }

    #[test]
    fn flash_compare_like_the_app() {
        let tx = crate::texts::Texts::new("en");
        assert_eq!(cmp_version("1.0.10", "1.0.4"), Some(1));
        assert_eq!(cmp_version("1.1h", "1.1"), Some(0));
        assert_eq!(cmp_version("x", "1.0"), None);
        let mut b = BoardInfo::default();
        b.parse("[VER:1.0.10,20250113:MKS DLC32 MAX]");
        let (line, items) = board_compare(&tx, Some(&b), None, Some(("V1.0.12", "mks_dlc32_v2.bin"))).unwrap();
        assert_eq!(line, format!("{}: MKS DLC32 MAX · 1.0.10 (2025-01-13)", tx.t("fl.board.now")));
        assert_eq!(items[0], (format!("↑ {}", tx.t("fl.board.newer")), "newer"));
        assert_eq!(items[1].1, "warn");
        // nicht verbunden: zuletzt gesehen
        let last = b.to_saved("Grbl 1.1h", "/dev/x", "2026-12-14T10:00:00.000Z");
        let (line, items) = board_compare(&tx, None, Some(&last), None).unwrap();
        assert!(line.ends_with(&format!(" · {}", tx.tv("fl.board.seen", &[("d", "2026-12-14".into())]))), "{line}");
        assert!(items.is_empty());
        assert_eq!(board_compare(&tx, None, None, None), None);
    }

    /// nach der Startmeldung einmal still $I (requestInfo), die Antwort füllt die Board-Info
    #[test]
    fn asks_once_after_the_welcome() {
        use crate::fakegrbl::Board;
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_: [f64; 3]| false));
        let mut link = crate::mach::Link::default();
        link.attach(rd, wr);
        let tx = crate::texts::Texts::new("en");
        let t0 = std::time::Instant::now();
        while link.info.version.is_empty() {
            let _ = link.poll(&tx);
            link.info_poll();
            assert!(t0.elapsed().as_secs() < 5, "no $I answer");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for _ in 0..40 {
            let _ = link.poll(&tx);
            link.info_poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!((link.info.version.as_str(), link.info.options.as_str(), link.info.rx), ("1.1h", "VNMZL", 128.0));
        assert!(link.info_new);
        assert_eq!(b.lines().iter().filter(|l| *l == "$I").count(), 1);
        link.close_blocking();
    }
}
