//! FLUIDNC: config.yaml ÜBER USB LESEN UND SICHER ERSETZEN.
//!
//! FluidNC hält fast alle Einstellungen in einer Datei auf dem Board (meist `config.yaml`). Über die laufende Verbindung
//! lässt sie sich nicht sauber lesen (die Zeilen kommen dort ohne Einrückung an), und zum Schreiben braucht FluidNC
//! XModem – deshalb läuft beides in einer eigenen kurzen Sitzung auf dem USB-Port (wie das Flashen).
//!
//! Am echten Board geprüft (PiBot V5.88 Ultra, FluidNC v4.0.3, 20.12.2026):
//! - `$Config/Filename` → `$Config/Filename=config.yaml`, `ok`
//! - `$LocalFS/Show=/name` → die Zeilen roh (auch leere), dann `ok`
//! - `$XR=/name` → das Board schickt `C`; 128er-Blöcke (SOH, Nummer, 255−Nummer, Daten, CRC-16) werden mit ACK bestätigt,
//!   Füllbytes 0x1A am Ende des letzten Blocks entfernt; nach EOT: ACK, `[MSG:INFO: Received N bytes to file …]`, `ok`
//! - `$LocalFS/Rename=/a>/b` benennt a in b um und überschreibt dabei ein vorhandenes b
//!
//! Ablauf beim Schreiben (nichts geht verloren, wenn unterwegs etwas schiefgeht): neue Datei unter einem eigenen Namen
//! hochladen, zurücklesen und vergleichen; erst dann die alte Datei in `…-backup.yaml` umbenennen und die neue an ihre
//! Stelle. FluidNC liest die Datei erst beim nächsten Start – neu gestartet wird nur auf Wunsch.
//! Nur im Stillstand (`Idle`/`Alarm`): FluidNC selbst prüft beim Hochladen nicht, ob sich die Maschine bewegt.
use std::io::{Read, Write};
use std::time::{Duration, Instant};

/// Name, unter dem die neue Datei erst einmal hochgeladen wird
pub const TEMP: &str = "/cnccraft-new.yaml";
/// FluidNC liest Zeilen der Datei mit höchstens 254 Zeichen ($LocalFS/Show bricht sonst ab)
pub const MAX_LINE: usize = 254;

const SOH: u8 = 0x01;
const EOT: u8 = 0x04;
const ACK: u8 = 0x06;
const NAK: u8 = 0x15;
const CAN: u8 = 0x18;
const PAD: u8 = 0x1A;

/// CRC-16/XMODEM (Polynom 0x1021, Start 0)
pub fn crc16(d: &[u8]) -> u16 {
    let mut c: u16 = 0;
    for &x in d {
        c ^= (x as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
        }
    }
    c
}

/// XModem-Blöcke (128 Byte, CRC). Leere Datei = ein Block nur aus Füllbytes (FluidNC schreibt dann 0 Byte)
pub fn packets(data: &[u8]) -> Vec<Vec<u8>> {
    let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(128).collect() };
    chunks
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let n = ((i + 1) & 0xff) as u8;
            let mut body = c.to_vec();
            body.resize(128, PAD);
            let crc = crc16(&body);
            let mut p = vec![SOH, n, 255 - n];
            p.extend_from_slice(&body);
            p.extend_from_slice(&crc.to_be_bytes());
            p
        })
        .collect()
}

/// Pfad auf dem Board: immer mit `/` vorn, ohne Zeichen, die den Befehl stören (Zeilenende, `>`)
pub fn path(name: &str) -> String {
    let n: String = name.trim().chars().filter(|c| !c.is_control() && *c != '>').collect();
    let n = n.trim_start_matches('/');
    format!("/{}", if n.is_empty() { "config.yaml" } else { n })
}

/// Name der Sicherung auf dem Board: `/config.yaml` → `/config-backup.yaml`
pub fn backup_name(cfg: &str) -> String {
    let p = path(cfg);
    match p.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.contains('/') => format!("{stem}-backup.{ext}"),
        _ => format!("{p}-backup"),
    }
}

/// Text zum Vergleichen: Zeilenenden wie Unix, ohne Leerzeichen am Zeilenende und ohne Leerzeilen am Schluss
pub fn normalize(t: &str) -> String {
    let lines: Vec<&str> = t.split('\n').map(|l| l.trim_end_matches(['\r', ' ', '\t'])).collect();
    let mut s = lines.join("\n");
    while s.ends_with('\n') {
        s.pop();
    }
    s
}

pub fn same(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

/// Text so, wie er aufs Board geht: Unix-Zeilenenden, am Schluss genau ein Zeilenende
pub fn prepared(t: &str) -> String {
    let mut s = t.replace("\r\n", "\n").replace('\r', "\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Was an einem Text vor dem Schreiben auffällt
#[derive(Debug, Clone, PartialEq)]
pub enum Issue {
    /// leer
    Empty,
    /// Tabulator in Zeile n (YAML erlaubt zum Einrücken nur Leerzeichen)
    Tab(usize),
    /// Zeile n zu lang
    Long(usize),
    /// kein `board:` und kein `name:` – vermutlich keine FluidNC-Datei
    NoBoard,
}

pub fn issues(text: &str) -> Vec<Issue> {
    if text.trim().is_empty() {
        return vec![Issue::Empty];
    }
    let mut out = vec![];
    for (i, l) in text.lines().enumerate() {
        if l.contains('\t') {
            out.push(Issue::Tab(i + 1));
        }
        if l.len() > MAX_LINE {
            out.push(Issue::Long(i + 1));
        }
    }
    let top = |k: &str| text.lines().any(|l| l.starts_with(k));
    if !top("board:") && !top("name:") {
        out.push(Issue::NoBoard);
    }
    out
}

/// „Received N bytes to file …“ aus der Antwort auf `$XR`
pub fn received_bytes(text: &str) -> Option<usize> {
    let i = text.find("Received ")?;
    text[i + 9..].split_whitespace().next()?.parse().ok()
}

/// Name der aktiven Datei aus `$Config/Filename=…`
pub fn filename_of(lines: &[String]) -> Option<String> {
    lines.iter().find_map(|l| l.trim().strip_prefix("$Config/Filename=")).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}

/// Zustand aus einem Statusbericht `<Idle|…>`
pub fn state_of(line: &str) -> Option<&str> {
    let l = line.trim().strip_prefix('<')?;
    Some(l.split(['|', ':', '>']).next().unwrap_or(""))
}

// ------------------------------------------------------------------ Sitzung auf dem Port

/// Eine Sitzung auf dem USB-Port. `T` ist der offene Port (Lesen mit kurzer Frist, wie serial.rs ihn öffnet)
pub struct Session<T: Read + Write> {
    p: T,
    /// angefangene Zeile
    part: Vec<u8>,
    /// Protokoll für die Oberfläche (gesendete Befehle, Meldungen des Boards)
    pub log: Vec<String>,
    /// Faktor für alle Wartezeiten (Tests: kleiner)
    pub slow: f64,
}

/// Ergebnis einer Zeile Befehl: die Zeilen vor `ok`
pub type Lines = Vec<String>;

impl<T: Read + Write> Session<T> {
    pub fn new(p: T) -> Self {
        Session { p, part: vec![], log: vec![], slow: 1.0 }
    }
    fn dur(&self, ms: u64) -> Duration {
        Duration::from_millis((ms as f64 * self.slow) as u64)
    }
    fn put(&mut self, b: &[u8]) -> Result<(), String> {
        self.p.write_all(b).map_err(|e| e.to_string())?;
        self.p.flush().map_err(|e| e.to_string())
    }
    /// ein Byte, höchstens bis `end`
    fn byte(&mut self, end: Instant) -> Option<u8> {
        let mut b = [0u8; 1];
        loop {
            match self.p.read(&mut b) {
                Ok(1) => return Some(b[0]),
                Ok(_) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => {}
                Err(_) => return None,
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// eine Zeile (ohne `\r\n`), höchstens bis `end`
    fn line(&mut self, end: Instant) -> Option<String> {
        loop {
            let b = self.byte(end)?;
            if b == b'\n' {
                let l = String::from_utf8_lossy(&self.part).trim_end_matches('\r').to_string();
                self.part.clear();
                return Some(l);
            }
            if self.part.len() < 4096 {
                self.part.push(b);
            }
        }
    }
    /// was noch ankommt, verwerfen
    fn drain(&mut self, ms: u64) {
        let end = Instant::now() + self.dur(ms);
        while self.byte(end).is_some() {}
        self.part.clear();
    }

    /// Befehl schicken, Zeilen bis `ok` sammeln (Statusberichte und Board-Meldungen `[MSG:…]` gehen ins Protokoll)
    pub fn cmd(&mut self, line: &str, ms: u64) -> Result<Lines, String> {
        self.log.push(format!("> {line}"));
        self.put(format!("{line}\n").as_bytes())?;
        let end = Instant::now() + self.dur(ms);
        let mut out = vec![];
        loop {
            let Some(l) = self.line(end) else { return Err(format!("{line}: timeout")) };
            if l == "ok" {
                return Ok(out);
            }
            if let Some(code) = l.strip_prefix("error:") {
                return Err(format!("{line}: error {}", code.trim()));
            }
            if l.starts_with('<') && l.ends_with('>') {
                continue;
            }
            if l.starts_with("[MSG:") {
                self.log.push(l.clone());
            }
            out.push(l);
        }
    }

    /// Nach dem Öffnen startet ein ESP32 oft neu: warten, bis ein Statusbericht kommt. Antwort: der Zustand
    pub fn ready(&mut self) -> Result<String, String> {
        let end = Instant::now() + self.dur(12_000);
        while Instant::now() < end {
            self.put(b"?")?;
            let step = Instant::now() + self.dur(500);
            let mut booting = false;
            while let Some(l) = self.line(step) {
                if let Some(s) = state_of(&l) {
                    // „Starting“: das Board startet gerade (öffnet man den USB-Port, startet ein ESP32 oft neu) – abwarten
                    if s == "Starting" {
                        booting = true;
                        continue;
                    }
                    let s = s.to_string();
                    self.drain(150);
                    return Ok(s);
                }
            }
            if booting {
                std::thread::sleep(self.dur(200));
            }
        }
        Err("no status".into())
    }

    /// aktive Konfigurationsdatei (Pfad mit `/`)
    pub fn config_name(&mut self) -> Result<String, String> {
        let l = self.cmd("$Config/Filename", 5000)?;
        Ok(path(&filename_of(&l).unwrap_or_else(|| "config.yaml".into())))
    }

    /// Datei vom Board lesen
    pub fn show(&mut self, name: &str) -> Result<String, String> {
        let lines = self.cmd(&format!("$LocalFS/Show={}", path(name)), 20_000)?;
        let mut lines: Vec<String> = lines.into_iter().filter(|l| !l.starts_with("[MSG:")).collect();
        if lines.last().is_some_and(|l| l == "Line too long") {
            return Err("Line too long".into());
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        Ok(lines.join("\n") + "\n")
    }

    /// Datei per XModem schreiben. Antwort: so viele Bytes hat das Board bekommen
    pub fn xmodem(&mut self, name: &str, data: &[u8]) -> Result<usize, String> {
        self.drain(100);
        let line = format!("$XR={}", path(name));
        self.log.push(format!("> {line}"));
        self.put(format!("{line}\n").as_bytes())?;
        // auf das „C“ warten; ein `error:` heißt: das Board nimmt jetzt nichts an (z. B. nicht im Stillstand)
        let end = Instant::now() + self.dur(10_000);
        loop {
            let Some(b) = self.byte(end) else { return Err("xmodem: no start".into()) };
            match b {
                b'C' if self.part.is_empty() => break,
                b'\n' => {
                    let l = String::from_utf8_lossy(&self.part).trim().to_string();
                    self.part.clear();
                    if let Some(c) = l.strip_prefix("error:") {
                        return Err(format!("{line}: error {c}"));
                    }
                }
                b'\r' => {}
                _ => self.part.push(b),
            }
        }
        self.part.clear();
        for (i, p) in packets(data).iter().enumerate() {
            let mut tries = 0;
            loop {
                self.put(p)?;
                let end = Instant::now() + self.dur(3000);
                let mut answer = None;
                while let Some(b) = self.byte(end) {
                    if matches!(b, ACK | NAK | CAN) {
                        answer = Some(b);
                        break;
                    }
                }
                match answer {
                    Some(ACK) => break,
                    Some(CAN) => return Err(format!("xmodem: cancelled at block {}", i + 1)),
                    _ => {
                        tries += 1;
                        if tries >= 8 {
                            let _ = self.put(&[CAN, CAN, CAN]);
                            return Err(format!("xmodem: block {} not accepted", i + 1));
                        }
                    }
                }
            }
        }
        self.put(&[EOT])?;
        // ACK auf EOT, dann Meldung und ok
        let end = Instant::now() + self.dur(5000);
        let mut got = None;
        loop {
            let Some(l) = self.line(end) else { break };
            let l = l.trim_start_matches(|c| c == ACK as char || c == NAK as char).to_string();
            if l.starts_with("[MSG:") {
                self.log.push(l.clone());
            }
            if let Some(n) = received_bytes(&l) {
                got = Some(n);
            }
            if l == "ok" {
                break;
            }
            if let Some(c) = l.strip_prefix("error:") {
                return Err(format!("{line}: error {}", c.trim()));
            }
        }
        got.ok_or_else(|| "xmodem: no confirmation".into())
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.cmd(&format!("$LocalFS/Rename={}>{}", path(from), path(to)), 5000).map(|_| ())
    }
    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        self.cmd(&format!("$LocalFS/Delete={}", path(name)), 5000).map(|_| ())
    }
    /// Neustart (`$Bye`); eine Antwort kommt oft nicht mehr
    pub fn restart(&mut self) -> Result<(), String> {
        self.log.push("> $Bye".into());
        self.put(b"$Bye\n")
    }
}

/// Dateiname für die Sicherung auf dem Computer: `config-2026-12-20_14-05-09.yaml` (Sekunden seit 1970, Ortszeit-Abstand)
pub fn mac_backup_name(cfg: &str, secs: i64, offset: i64) -> String {
    let t = secs + offset;
    let (days, rest) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Tage → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let p = path(cfg);
    // nur der Dateiname, ohne Ordner
    let base = p.rsplit('/').next().unwrap_or("config.yaml");
    let (stem, ext) = base.rsplit_once('.').filter(|(a, _)| !a.is_empty()).unwrap_or((base, "yaml"));
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("{stem}-{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}.{ext}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Stillstand? Nur dann wird geschrieben
pub fn standing(state: &str) -> bool {
    matches!(state, "Idle" | "Alarm" | "ConfigAlarm")
}

/// Lesen: Zustand, Name und Inhalt der aktiven Datei
pub fn read<T: Read + Write>(s: &mut Session<T>) -> Result<(String, String), String> {
    s.ready()?;
    let name = s.config_name()?;
    let text = s.show(&name)?;
    Ok((name, text))
}

/// Ergebnis des Schreibens
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub name: String,
    /// die Datei vor dem Tausch (zum Sichern auf dem Computer)
    pub old: String,
    pub bytes: usize,
}

/// Schreiben: hochladen unter TEMP, zurücklesen und vergleichen, alte Datei → Sicherung, neue an ihre Stelle, prüfen
pub fn write<T: Read + Write>(s: &mut Session<T>, text: &str, restart: bool) -> Result<Written, String> {
    let state = s.ready()?;
    if !standing(&state) {
        return Err(format!("state {state}"));
    }
    let data = prepared(text);
    let name = s.config_name()?;
    // ohne lesbare alte Datei nie tauschen: Umbenennen überschreibt, eine Sicherung gäbe es dann nicht
    let old = s.show(&name)?;
    let n = s.xmodem(TEMP, data.as_bytes())?;
    if n != data.len() {
        let _ = s.delete(TEMP);
        return Err(format!("xmodem: {n} of {} bytes", data.len()));
    }
    match s.show(TEMP) {
        Ok(back) if same(&back, &data) => {}
        _ => {
            let _ = s.delete(TEMP);
            return Err("check: file on the board differs".into());
        }
    }
    let backup = backup_name(&name);
    s.rename(&name, &backup)?;
    if let Err(e) = s.rename(TEMP, &name) {
        // alte Datei zurück an ihren Platz
        let _ = s.rename(&backup, &name);
        return Err(e);
    }
    let now = s.show(&name)?;
    if !same(&now, &data) {
        return Err("check: file on the board differs".into());
    }
    if restart {
        s.restart()?;
    }
    Ok(Written { name, old, bytes: n })
}

/// Ergebnis des Zurückholens
#[derive(Debug, Clone, PartialEq)]
pub struct Restored {
    pub name: String,
    /// jetzt aktiv (die frühere Sicherung)
    pub text: String,
    /// was vorher aktiv war (zum Sichern auf dem Computer); None = nicht lesbar
    pub previous: Option<String>,
}

/// Sicherung auf dem Board zurückholen: `…-backup.yaml` wieder an die Stelle der aktiven Datei
pub fn restore<T: Read + Write>(s: &mut Session<T>, restart: bool) -> Result<Restored, String> {
    let state = s.ready()?;
    if !standing(&state) {
        return Err(format!("state {state}"));
    }
    let name = s.config_name()?;
    let backup = backup_name(&name);
    let text = s.show(&backup)?;
    let previous = s.show(&name).ok();
    s.rename(&backup, &name)?;
    if restart {
        s.restart()?;
    }
    Ok(Restored { name, text, previous })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::ErrorKind;

    /// Schein-FluidNC: versteht ?, $Config/Filename, $LocalFS/Show/Rename/Delete und $XR mit XModem-CRC
    struct Fake {
        files: BTreeMap<String, Vec<u8>>,
        out: std::collections::VecDeque<u8>,
        inbuf: Vec<u8>,
        state: &'static str,
        /// XModem läuft: (Datei, bisher, nächste Blocknummer)
        xr: Option<(String, Vec<u8>, u8)>,
        /// so viele Blöcke zuerst mit NAK ablehnen
        nak: usize,
        restarted: bool,
        cmds: Vec<String>,
        /// so viele Statusberichte zuerst `<Starting>` (Board startet nach dem Öffnen neu)
        booting: usize,
    }
    impl Fake {
        fn new() -> Self {
            let mut files = BTreeMap::new();
            files.insert("/config.yaml".into(), b"board: Old\nname: Old\n\naxes:\n  x:\n    steps_per_mm: 80\n".to_vec());
            Fake { files, out: Default::default(), inbuf: vec![], state: "Idle", xr: None, nak: 0, restarted: false, cmds: vec![], booting: 0 }
        }
        fn say(&mut self, s: &str) {
            self.out.extend(s.bytes());
            self.out.extend(b"\r\n");
        }
        fn line(&mut self, l: &str) {
            self.cmds.push(l.to_string());
            if let Some(n) = l.strip_prefix("$XR=") {
                if !standing(self.state) {
                    return self.say("error:8");
                }
                self.xr = Some((n.to_string(), vec![], 1));
                self.out.push_back(b'C');
                return;
            }
            if l == "$Config/Filename" {
                self.say("$Config/Filename=config.yaml");
            } else if let Some(n) = l.strip_prefix("$LocalFS/Show=") {
                match self.files.get(n).cloned() {
                    Some(d) => {
                        for x in String::from_utf8_lossy(&d).lines() {
                            self.say(x);
                        }
                    }
                    None => return self.say("error:60"),
                }
            } else if let Some(r) = l.strip_prefix("$LocalFS/Rename=") {
                let (a, b) = r.split_once('>').unwrap();
                match self.files.remove(a) {
                    Some(d) => {
                        self.files.insert(b.to_string(), d);
                    }
                    None => return self.say("error:69"),
                }
            } else if let Some(n) = l.strip_prefix("$LocalFS/Delete=") {
                if self.files.remove(n).is_none() {
                    return self.say("error:69");
                }
            } else if l == "$Bye" {
                self.restarted = true;
                return;
            }
            self.say("ok");
        }
        fn byte(&mut self, b: u8) {
            if let Some((name, mut data, next)) = self.xr.take() {
                self.inbuf.push(b);
                if self.inbuf == [EOT] {
                    self.inbuf.clear();
                    while data.last() == Some(&PAD) {
                        data.pop();
                    }
                    let n = data.len();
                    self.files.insert(name.clone(), data);
                    self.out.push_back(ACK);
                    self.say(&format!("[MSG:INFO: Received {n} bytes to file /littlefs{name}]"));
                    self.say("ok");
                    return;
                }
                if self.inbuf.len() == 133 {
                    let p = std::mem::take(&mut self.inbuf);
                    let ok = p[0] == SOH && p[1] == next && p[2] == 255 - next && crc16(&p[3..131]).to_be_bytes() == [p[131], p[132]];
                    if ok && self.nak == 0 {
                        data.extend_from_slice(&p[3..131]);
                        self.out.push_back(ACK);
                        self.xr = Some((name, data, next.wrapping_add(1)));
                    } else {
                        self.nak = self.nak.saturating_sub(1);
                        self.out.push_back(NAK);
                        self.xr = Some((name, data, next));
                    }
                    return;
                }
                self.xr = Some((name, data, next));
                return;
            }
            match b {
                b'?' => {
                    let st = if self.booting > 0 {
                        self.booting -= 1;
                        "Starting"
                    } else {
                        self.state
                    };
                    let s = format!("<{st}|MPos:0.000,0.000,0.000|FS:0,0>");
                    self.say(&s);
                }
                b'\n' => {
                    let l = String::from_utf8_lossy(&std::mem::take(&mut self.inbuf)).to_string();
                    self.line(l.trim());
                }
                _ => self.inbuf.push(b),
            }
        }
    }
    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.out.pop_front() {
                Some(b) => {
                    buf[0] = b;
                    Ok(1)
                }
                None => Err(std::io::Error::new(ErrorKind::TimedOut, "t")),
            }
        }
    }
    impl Write for Fake {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            for &x in b {
                self.byte(x);
            }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn session(f: &mut Fake) -> Session<&mut Fake> {
        let mut s = Session::new(f);
        s.slow = 0.05;
        s
    }

    #[test]
    fn crc_and_blocks_like_xmodem() {
        // bekannter Prüfwert CRC-16/XMODEM für "123456789"
        assert_eq!(crc16(b"123456789"), 0x31C3);
        let p = packets(&[b'a'; 130]);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0][0], p[0][1], p[0][2], p[0].len()), (SOH, 1, 254, 133));
        assert_eq!(&p[1][3..5], b"aa");
        assert!(p[1][5..131].iter().all(|b| *b == PAD));
        assert_eq!(packets(b"").len(), 1);
        // Blocknummer läuft nach 255 auf 0
        assert_eq!(packets(&vec![0u8; 128 * 256])[255][1], 0);
    }

    #[test]
    fn names_and_text() {
        assert_eq!(path("config.yaml"), "/config.yaml");
        assert_eq!(path("//a.yaml\n"), "/a.yaml");
        assert_eq!(path("a>b.yaml"), "/ab.yaml");
        assert_eq!(backup_name("config.yaml"), "/config-backup.yaml");
        assert_eq!(backup_name("/my.machine.yml"), "/my.machine-backup.yml");
        assert_eq!(backup_name("cfg"), "/cfg-backup");
        assert!(same("a: 1\r\n  b: 2  \n\n", "a: 1\n  b: 2"));
        assert!(!same("a: 1\n  b: 2", "a: 1\nb: 2"), "indentation matters");
        assert_eq!(prepared("a\r\nb\n\n\n"), "a\nb\n");
        assert_eq!(received_bytes("\u{6}[MSG:INFO: Received 1374 bytes to file /littlefs/x.yaml]"), Some(1374));
        assert_eq!(filename_of(&["$Config/Filename=pibot.yaml".into()]), Some("pibot.yaml".into()));
        assert_eq!(state_of("<Alarm:1|MPos:0,0,0>"), Some("Alarm"));
        assert_eq!(state_of("ok"), None);
        // 2026-12-20 13:05:09 UTC = 1797771909
        assert_eq!(mac_backup_name("/config.yaml", 1_797_771_909, 3600), "config-2026-12-20_14-05-09.yaml");
        assert_eq!(mac_backup_name("/a b/../x", 0, 0), "x-1970-01-01_00-00-00.yaml");
        assert_eq!(mac_backup_name("/my cfg.yml", 0, 0), "my_cfg-1970-01-01_00-00-00.yml");
    }

    #[test]
    fn issues_before_writing() {
        assert_eq!(issues("  \n"), vec![Issue::Empty]);
        assert_eq!(issues("board: x\naxes:\n\tx: 1\n"), vec![Issue::Tab(3)]);
        let long = format!("board: x\nname: {}\n", "y".repeat(300));
        assert_eq!(issues(&long), vec![Issue::Long(2)]);
        assert_eq!(issues("axes:\n  x: 1\n"), vec![Issue::NoBoard]);
        assert!(issues("board: x\nname: y\n").is_empty());
    }

    #[test]
    fn reads_the_active_file() {
        let mut f = Fake::new();
        let (name, text) = read(&mut session(&mut f)).unwrap();
        assert_eq!(name, "/config.yaml");
        assert_eq!(text, "board: Old\nname: Old\n\naxes:\n  x:\n    steps_per_mm: 80\n");
    }

    #[test]
    fn writes_through_a_temp_file_and_keeps_a_backup() {
        let mut f = Fake::new();
        let new = format!("board: New\nname: Ä\naxes:\n  y:\n    motor1:\n      limit_neg_pin: gpio.37:low\n{}", "# pad\n".repeat(60));
        let w = write(&mut session(&mut f), &new, false).unwrap();
        assert_eq!(w.name, "/config.yaml");
        assert!(w.old.starts_with("board: Old"));
        assert_eq!(w.bytes, prepared(&new).len());
        assert_eq!(f.files["/config.yaml"], prepared(&new).into_bytes());
        assert!(f.files["/config-backup.yaml"].starts_with(b"board: Old"));
        assert!(!f.files.contains_key(TEMP), "temp file renamed away");
        assert!(!f.restarted);
        // Reihenfolge: erst hochladen und prüfen, dann tauschen
        let order: Vec<&str> = f.cmds.iter().map(|c| c.split('=').next().unwrap()).filter(|c| c.starts_with('$')).collect();
        assert_eq!(order, ["$Config/Filename", "$LocalFS/Show", "$XR", "$LocalFS/Show", "$LocalFS/Rename", "$LocalFS/Rename", "$LocalFS/Show"]);
    }

    #[test]
    fn a_rejected_block_is_sent_again() {
        let mut f = Fake::new();
        f.nak = 2;
        write(&mut session(&mut f), "board: B\n", true).unwrap();
        assert_eq!(f.files["/config.yaml"], b"board: B\n");
        assert!(f.restarted, "restart only when asked");
    }

    #[test]
    fn nothing_is_written_while_the_machine_moves() {
        let mut f = Fake::new();
        f.state = "Run";
        let before = f.files.clone();
        assert!(write(&mut session(&mut f), "board: B\n", false).unwrap_err().contains("Run"));
        assert_eq!(f.files, before);
        assert!(!f.cmds.iter().any(|c| c.starts_with("$XR") || c.starts_with("$LocalFS")));
    }

    /// Nur von Hand am echten Board: `CNC_FNC_PORT=/dev/cu.… cargo test --release fncfg -- --ignored --nocapture`.
    /// Liest die aktive Datei und schreibt/löscht nur eine Testdatei – die config.yaml bleibt unberührt
    #[test]
    #[ignore]
    fn real_board_read_and_test_file() {
        let Ok(port) = std::env::var("CNC_FNC_PORT") else { return };
        let p = serialport::new(&port, 115_200).timeout(Duration::from_millis(20)).open().unwrap();
        let mut s = Session::new(p);
        let (name, text) = read(&mut s).unwrap();
        println!("{name}: {} bytes, {} lines", text.len(), text.lines().count());
        assert!(text.contains("board:"));
        let data = prepared("# CNC Craft test - safe to delete\nboard: test\nname: Ä Ö Ü\n");
        assert_eq!(s.xmodem("/cnccraft-test.yaml", data.as_bytes()).unwrap(), data.len());
        assert!(same(&s.show("/cnccraft-test.yaml").unwrap(), &data));
        s.delete("/cnccraft-test.yaml").unwrap();
        println!("{}", s.log.join("\n"));
    }

    /// Nur von Hand am echten Board (wie oben): der ganze Schreib-Ablauf mehrmals mit neuem Öffnen wie in der App,
    /// aber mit der Testdatei statt der config.yaml und ohne Tausch/Neustart. `CNC_FNC_LOOPS` = Durchläufe (Standard 5)
    #[test]
    #[ignore]
    fn real_board_write_loop_test_file() {
        let Ok(port) = std::env::var("CNC_FNC_PORT") else { return };
        let loops: usize = std::env::var("CNC_FNC_LOOPS").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
        let mut fails = vec![];
        for i in 0..loops {
            let t0 = Instant::now();
            let mut p = serialport::new(&port, 115_200).timeout(Duration::from_millis(20)).open().unwrap();
            let _ = p.write_data_terminal_ready(false);
            let _ = p.write_request_to_send(false);
            std::thread::sleep(Duration::from_millis(400));
            let mut s = Session::new(p);
            let r = (|| -> Result<usize, String> {
                let st = s.ready()?;
                // wie write(): nur im Stillstand
                if !standing(&st) {
                    return Err(format!("state {st}"));
                }
                let name = s.config_name()?;
                let old = s.show(&name)?;
                let data = prepared(&format!("# CNC Craft test - safe to delete\n{old}"));
                let n = s.xmodem("/cnccraft-test.yaml", data.as_bytes())?;
                if n != data.len() {
                    return Err(format!("xmodem: {n} of {}", data.len()));
                }
                if !same(&s.show("/cnccraft-test.yaml")?, &data) {
                    return Err("check: differs".into());
                }
                s.delete("/cnccraft-test.yaml")?;
                println!("state {st}");
                Ok(n)
            })();
            println!("run {}: {:?} in {:.1} s", i + 1, r, t0.elapsed().as_secs_f64());
            if r.is_err() {
                println!("{}", s.log.iter().rev().take(25).rev().cloned().collect::<Vec<_>>().join("\n"));
                let _ = s.delete("/cnccraft-test.yaml");
                fails.push(i + 1);
            }
            drop(s);
            std::thread::sleep(Duration::from_millis(300));
        }
        assert!(fails.is_empty(), "failed runs: {fails:?}");
    }

    #[test]
    fn waits_while_the_board_is_starting() {
        // opening the USB port restarts an ESP32: the first reports say Starting – writing must wait, not fail
        let mut f = Fake::new();
        f.booting = 3;
        let w = write(&mut session(&mut f), "board: New\n", false).unwrap();
        assert!(w.old.starts_with("board: Old"));
        assert_eq!(f.files["/config.yaml"], b"board: New\n");
        // still refused while really moving
        let mut f = Fake::new();
        f.booting = 2;
        f.state = "Run";
        assert!(write(&mut session(&mut f), "board: New\n", false).unwrap_err().contains("Run"));
        assert!(f.files["/config.yaml"].starts_with(b"board: Old"));
    }

    #[test]
    fn never_swaps_without_a_readable_old_file() {
        let mut f = Fake::new();
        f.files.clear();
        assert!(write(&mut session(&mut f), "board: B\n", false).is_err());
        assert!(f.files.is_empty(), "nothing uploaded");
    }

    #[test]
    fn the_backup_comes_back() {
        let mut f = Fake::new();
        write(&mut session(&mut f), "board: Broken\n", false).unwrap();
        let r = restore(&mut session(&mut f), false).unwrap();
        assert!(r.text.starts_with("board: Old"));
        assert_eq!(r.previous.as_deref(), Some("board: Broken\n"));
        assert!(f.files["/config.yaml"].starts_with(b"board: Old"));
        assert!(!f.files.contains_key("/config-backup.yaml"));
    }
}
