//! KI-ZUGRIFF AUF DEN ENTWURF (MCP): Claude (Desktop oder Code) darf zeichnen, Generatoren und den Knoten-Editor benutzen,
//! die Zeichnung lesen, speichern und exportieren – so, als säße jemand davor.
//!
//! SICHERHEIT
//!  - Ab Werk AUS. Nur der Schalter unter Einrichten → Programm macht es an. Er liegt in einer eigenen Datei (`mcp.json`),
//!    die weder der Werkstatt-Sync noch das Übernehmen fremder Einstellungen anfasst.
//!  - NUR ENTWURF: ausgeführt wird allein, was in der festen Liste in mcptools.rs steht. Es gibt dort kein Werkzeug, das
//!    verbindet, G-Code sendet, startet, fährt, referenziert oder Maschinen-Einstellungen ändert, und Namen von Befehlen
//!    der Oberfläche werden nie ungeprüft weitergereicht (Test unten in mcptools.rs).
//!  - Solange sich an irgendeiner Maschine etwas bewegt oder ein Start vorbereitet wird, ruht alles, was rechnet oder
//!    ändert: das Rechnen läuft im Faden der Oberfläche, und dort muss „Stopp“ sofort gehen.
//!  - Nur dieser Rechner (127.0.0.1, zufälliger Port) und nur mit dem Schlüssel aus `mcp-link.json` (bei jedem Start neu,
//!    nur für den eigenen Benutzer lesbar). Kein HTTP: eine Webseite im Browser kann den Schlüssel nie als erste Zeile
//!    schicken.
//!
//! WEG: Claude startet `cnc-craft-native --mcp` (mcpbridge.rs). Diese Brücke spricht MCP über stdin/stdout und reicht jeden
//! Werkzeug-Aufruf als eine Zeile JSON `{token, tool, args}` hierher weiter; Antwort: eine Zeile JSON. Der Faden des
//! Anschlusses rechnet nichts, er legt den Auftrag in einen Kanal und weckt die Oberfläche (`mcp_poll`).
use crate::App;
use eframe::egui;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SWITCH: &str = "mcp.json";
const LINK: &str = "mcp-link.json";
/// größte Zeile in beide Richtungen
pub const MAX_LINE: u64 = 32 * 1024 * 1024;
/// so lange darf ein Auftrag auf die Oberfläche warten; danach wird er auch nicht mehr ausgeführt
const WAIT: Duration = Duration::from_secs(90);
/// so oft nachsehen, ob die Link-Datei noch da ist
const WATCH: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 3 });
/// so lange darf das Hereinkommen eines Auftrags dauern
const READ: Duration = Duration::from_secs(10);
/// so viele Verbindungen zugleich
const MAX_CONN: usize = 8;

fn dir() -> Option<PathBuf> {
    crate::natstore::path().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Schalter: an nur, wenn die Datei genau das sagt (fehlt sie oder ist sie kaputt: aus)
pub fn switched_on(d: &Path) -> bool {
    std::fs::read_to_string(d.join(SWITCH)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v["on"] == json!(true))
}
fn store_switch(d: &Path, on: bool) -> Result<(), String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(SWITCH), json!({ "on": on }).to_string()).map_err(|e| e.to_string())
}

/// Adresse und Schlüssel des laufenden Programms (für die Brücke); None = Programm zu oder Schalter aus
pub fn link() -> Option<(SocketAddr, String)> {
    link_in(&dir()?)
}
fn link_in(d: &Path) -> Option<(SocketAddr, String)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(d.join(LINK)).ok()?).ok()?;
    let port = u16::try_from(v["port"].as_u64()?).ok().filter(|p| *p > 0)?;
    Some((SocketAddr::from((Ipv4Addr::LOCALHOST, port)), v["token"].as_str()?.to_string()))
}

/// Datei nur für den eigenen Benutzer
fn write_private(p: &Path, text: &str) -> std::io::Result<()> {
    let _ = std::fs::remove_file(p);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(p)?.write_all(text.as_bytes())
}

/// ein Aufruf, der auf die Oberfläche wartet
pub struct Req {
    pub tool: String,
    pub args: Value,
    until: Instant,
    /// das Programm hat angefangen (dann nicht noch einmal schicken)
    begun: Arc<AtomicBool>,
    reply: Sender<Value>,
}

/// der laufende Anschluss; weg = zu
pub struct Server {
    port: u16,
    token: String,
    file: PathBuf,
    stop: Arc<AtomicBool>,
    /// Schreiben und Löschen der Link-Datei nie zugleich
    filing: Arc<Mutex<()>>,
    rx: Receiver<Req>,
}

impl Server {
    fn start(d: &Path, wake: impl Fn() + Send + Sync + 'static) -> Result<Server, String> {
        let e = |e: std::io::Error| e.to_string();
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(|e| e.to_string())?;
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(e)?;
        let port = l.local_addr().map_err(e)?.port();
        let file = d.join(LINK);
        std::fs::create_dir_all(d).map_err(e)?;
        let text = json!({ "port": port, "token": token }).to_string();
        write_private(&file, &text).map_err(e)?;
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (off, tok, wake) = (stop.clone(), token.clone(), Arc::new(wake));
        std::thread::spawn(move || {
            let busy = Arc::new(AtomicUsize::new(0));
            for s in l.incoming() {
                if off.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(s) = s else { continue };
                if busy.load(Ordering::SeqCst) >= MAX_CONN {
                    continue;
                }
                busy.fetch_add(1, Ordering::SeqCst);
                let (tok, tx, wake, busy, off) = (tok.clone(), tx.clone(), wake.clone(), busy.clone(), off.clone());
                std::thread::spawn(move || {
                    let _ = serve(s, &tok, &tx, &*wake, &off);
                    busy.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        let filing = Arc::new(Mutex::new(()));
        // zwei Programmfenster teilen sich die Datei: hat das andere sie beim Beenden gelöscht (oder ist es abgestürzt),
        // schreibt dieses sie wieder
        let (off, lock, dir, at, own) = (stop.clone(), filing.clone(), d.to_path_buf(), file.clone(), token.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(WATCH);
            let _one = lock.lock().unwrap_or_else(|e| e.into_inner());
            if off.load(Ordering::SeqCst) {
                break;
            }
            let there = link_in(&dir).is_some_and(|(to, t)| t == own || TcpStream::connect_timeout(&to, Duration::from_millis(300)).is_ok());
            if !there {
                let _ = write_private(&at, &text);
            }
        });
        Ok(Server { port, token, file, stop, filing, rx })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _one = self.filing.lock().unwrap_or_else(|e| e.into_inner());
        self.stop.store(true, Ordering::SeqCst);
        // den wartenden Faden wecken, damit der Port frei wird
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_millis(200));
        // nur die eigene Datei: ein zweites laufendes Programm kann sie inzwischen neu geschrieben haben
        if link_in(self.file.parent().unwrap_or(Path::new(""))).is_some_and(|(_, t)| t == self.token) {
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// gleich lang vergleichen, egal wo der erste Unterschied liegt
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0
}

/// erste Zeile, alles zusammen bis zur Frist (tröpfelnde Verbindungen halten keinen Platz besetzt)
fn read_line_until(s: &mut TcpStream, until: Instant) -> std::io::Result<Vec<u8>> {
    let (mut line, mut buf) = (Vec::new(), [0u8; 65536]);
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || line.len() as u64 > MAX_LINE {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        s.set_read_timeout(Some(left))?;
        let n = s.read(&mut buf)?;
        let end = buf[..n].iter().position(|b| *b == b'\n');
        line.extend_from_slice(&buf[..end.unwrap_or(n)]);
        if n == 0 || end.is_some() {
            return Ok(line);
        }
    }
}

/// eine Verbindung = ein Aufruf. Ohne richtigen Schlüssel: zu, ohne ein Wort
fn serve(mut s: TcpStream, token: &str, tx: &Sender<Req>, wake: &(dyn Fn() + Send + Sync), off: &AtomicBool) -> std::io::Result<()> {
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let v: Value = serde_json::from_slice(&read_line_until(&mut s, Instant::now() + READ)?).unwrap_or(Value::Null);
    if !v["token"].as_str().is_some_and(|t| same(t, token)) {
        return Ok(());
    }
    let (reply, back) = channel();
    let begun = Arc::new(AtomicBool::new(false));
    let req = Req { tool: v["tool"].as_str().unwrap_or("").to_string(), args: v["args"].clone(), until: Instant::now() + WAIT, begun: begun.clone(), reply };
    let mut out = json!({ "error": "CNC Craft did not answer in time. A dialog may be open in the app, or it is busy." });
    if !off.load(Ordering::SeqCst) && tx.send(req).is_ok() {
        wake();
        if let Ok(v) = back.recv_timeout(WAIT) {
            out = v;
        } else if begun.load(Ordering::SeqCst) {
            out = json!({ "error": "CNC Craft is still working on this call and will finish it. Do not send it again; look at the drawing with get_drawing a little later." });
        }
    }
    let mut out = out.to_string();
    if out.len() as u64 >= MAX_LINE {
        out = json!({ "error": "The answer is too large. Ask for less at once (offset, limit, ids)." }).to_string();
    }
    s.write_all(out.as_bytes())?;
    s.write_all(b"\n")
}

/// Zustand im Programm
#[derive(Default)]
pub struct Mcp {
    srv: Option<Server>,
    /// Auftrag, der noch wartet (Maustaste gedrückt)
    next: Option<Req>,
    /// warum der Anschluss nicht aufging
    pub err: Option<String>,
    /// zuletzt in den Knoten-Editor gelegter Graph (mcptools.rs)
    pub graph: Option<String>,
    /// Änderung bei verdecktem Fenster, noch nicht gesichert
    unsaved: bool,
    /// Zeile „kopiert“ hinter einem der beiden Knöpfe, bis wann
    pub copied: Option<(u8, Instant)>,
}
impl Mcp {
    pub fn on(&self) -> bool {
        self.srv.is_some()
    }
}

/// Befehl für die Einrichtung in Claude (AppImage: die Datei selbst, nicht ihr entpackter Inhalt; Flatpak: über `flatpak run`,
/// die Datei darin gibt es außerhalb nicht)
fn command() -> Vec<String> {
    match crate::updater::flatpak() {
        Some(id) => ["flatpak", "run", &id].map(String::from).to_vec(),
        None => vec![exe()],
    }
}
fn exe() -> String {
    let p = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok()).unwrap_or_default();
    p.to_string_lossy().into_owned()
}
/// Zeile für das Terminal (Claude Code)
pub fn code_line(cmd: &[String]) -> String {
    let q = |a: &String| if cfg!(windows) { format!("\"{a}\"") } else { format!("'{}'", a.replace('\'', "'\\''")) };
    format!("claude mcp add --scope user cnc-craft -- {} --mcp", cmd.iter().map(q).collect::<Vec<_>>().join(" "))
}
/// Eintrag für claude_desktop_config.json (Claude Desktop)
pub fn desktop_text(cmd: &[String]) -> String {
    let args: Vec<&str> = cmd.iter().skip(1).map(String::as_str).chain(["--mcp"]).collect();
    serde_json::to_string_pretty(&json!({ "mcpServers": { "cnc-craft": { "command": cmd.first(), "args": args } } })).unwrap_or_default()
}

impl App {
    /// beim Start des Programms: nur wenn der Nutzer den Schalter früher selbst angemacht hat
    pub(crate) fn mcp_start(&mut self, ctx: &egui::Context) {
        if dir().is_some_and(|d| switched_on(&d)) {
            self.mcp_open(ctx);
        }
    }
    fn mcp_open(&mut self, ctx: &egui::Context) {
        let c = ctx.clone();
        match dir().ok_or("no folder for settings".to_string()).and_then(|d| Server::start(&d, move || c.request_repaint())) {
            Ok(s) => (self.mcp.srv, self.mcp.err) = (Some(s), None),
            Err(e) => (self.mcp.srv, self.mcp.err) = (None, Some(e)),
        }
    }
    /// Schalter in den Einstellungen – der einzige Weg, es an- oder auszumachen
    pub(crate) fn mcp_switch(&mut self, ctx: &egui::Context, on: bool) {
        self.mcp.srv = None;
        self.mcp.next = None;
        self.mcp.err = dir().and_then(|d| store_switch(&d, on).err());
        if on && self.mcp.err.is_none() {
            self.mcp_open(ctx);
        }
        let k = if self.mcp.on() { "nat.mcp.logOn" } else { "nat.mcp.logOff" };
        self.log(self.tx.t(k));
    }

    /// wartende Aufträge ausführen, höchstens einen je Bild (dazwischen reagiert das Fenster). Läuft in `logic`, also auch bei
    /// verdecktem Fenster
    pub(crate) fn mcp_poll(&mut self, ctx: &egui::Context) {
        // bei verdecktem Fenster ruht `ui` und damit das automatische Sichern
        let hidden = ctx.input(|i| i.viewport().visible()) == Some(false);
        if self.mcp.unsaved {
            self.mcp.unsaved = hidden && !self.safe_hidden(ctx, false);
        }
        let Some(srv) = &self.mcp.srv else { return };
        let Some(r) = self.mcp.next.take().or_else(|| srv.rx.try_recv().ok()) else { return };
        // weitere Aufträge im nächsten Bild
        ctx.request_repaint();
        if Instant::now() > r.until {
            return;
        }
        // mitten im Ziehen nichts unter der Maus ändern
        if ctx.input(|i| i.pointer.any_down()) {
            self.mcp.next = Some(r);
            return;
        }
        r.begun.store(true, Ordering::SeqCst);
        let v = match self.mcp_call(&r.tool, &r.args) {
            Ok(a) => json!({ "text": a.text, "png": a.png }),
            Err(e) => json!({ "error": e }),
        };
        let _ = r.reply.send(v);
        self.mcp.unsaved = hidden && !self.safe_hidden(ctx, true);
    }

    /// Abschnitt in Einrichten → Programm
    pub(crate) fn mcp_section(&mut self, ui: &mut egui::Ui) {
        use crate::pagelook::{self as look, section, set_row, toggle};
        let (mut on, was) = (self.mcp.on(), self.mcp.on());
        let mut copy = None;
        let now = Instant::now();
        let copied = self.mcp.copied.filter(|c| c.1 > now).map(|c| c.0);
        if copied.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        let (tx, err) = (&self.tx, self.mcp.err.clone());
        section(ui, &mut self.icons, "sparkle", &tx.t("nat.mcp.title"), |ui| {
            set_row(ui, &tx.t("nat.mcp.switch"), &tx.t("nat.mcp.hint"), 40.0, |ui| toggle(ui, &mut on));
            if let Some(e) = err {
                look::desc(ui, &tx.tv("nat.mcp.err", &[("e", e)]));
            }
            if was {
                for (n, key, hint) in [(0u8, "nat.mcp.code", "nat.mcp.codeHint"), (1, "nat.mcp.desktop", "nat.mcp.desktopHint")] {
                    set_row(ui, &tx.t(key), &tx.t(hint), 130.0, |ui| {
                        let label = if copied == Some(n) { "nat.mcp.copied" } else { "nat.mcp.copy" };
                        if look::button(ui, &tx.t(label), false, false, true).clicked() {
                            copy = Some(n);
                        }
                    });
                }
                ui.add_space(6.0);
                look::desc(ui, &tx.t("nat.mcp.then"));
                ui.add_space(4.0);
            }
        });
        // nur für Bilder der Seite (pagelook::look_show)
        if std::env::var("CNC_NATIVE_SHOW").is_ok_and(|v| v == "setup.mcp") {
            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
        }
        if let Some(n) = copy {
            ui.ctx().copy_text(if n == 0 { code_line(&command()) } else { desktop_text(&command()) });
            self.mcp.copied = Some((n, now + Duration::from_secs(3)));
        }
        if on != was {
            let ctx = ui.ctx().clone();
            self.mcp_switch(&ctx, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn ask(at: SocketAddr, line: &str) -> String {
        let mut s = TcpStream::connect(at).unwrap();
        s.write_all(line.as_bytes()).unwrap();
        s.write_all(b"\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn off_unless_the_switch_file_says_on() {
        let d = tmp("switch");
        assert!(!switched_on(&d), "off after installing");
        for t in ["", "{}", "{\"on\":1}", "{\"on\":\"true\"}", "true", "{\"on\":false}"] {
            std::fs::write(d.join(SWITCH), t).unwrap();
            assert!(!switched_on(&d), "{t}");
        }
        store_switch(&d, true).unwrap();
        assert!(switched_on(&d));
        store_switch(&d, false).unwrap();
        assert!(!switched_on(&d));
        assert!(!Mcp::default().on());
    }

    #[test]
    fn only_with_the_key_and_only_while_it_runs() {
        let d = tmp("key");
        let s = Server::start(&d, || {}).unwrap();
        let (at, token) = link_in(&d).unwrap();
        assert!(at.ip().is_loopback());
        assert_eq!(token.len(), 64);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(d.join(LINK)).unwrap().permissions()) & 0o777, 0o600);
        // no key, a wrong key, a web page: closed without an answer, nothing reaches the window
        for l in ["{}".to_string(), json!({ "token": "x", "tool": "undo" }).to_string(), json!({ "token": token[1..], "tool": "undo" }).to_string(), "POST / HTTP/1.1".into()] {
            assert_eq!(ask(at, &l), "", "{l}");
        }
        assert!(s.rx.try_recv().is_err());
        let line = json!({ "token": token, "tool": "undo", "args": { "steps": 2 } }).to_string();
        let t = std::thread::spawn(move || ask(at, &line));
        let r = s.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((r.tool.as_str(), &r.args["steps"]), ("undo", &json!(2)));
        r.reply.send(json!({ "text": "ok" })).unwrap();
        assert_eq!(t.join().unwrap(), "{\"text\":\"ok\"}\n");
        drop(s);
        assert!(link_in(&d).is_none(), "the key file is gone");
        // the waiting thread closes the port a moment later; until then nobody gets an answer
        let closed = (0..60).any(|_| TcpStream::connect_timeout(&at, Duration::from_millis(500)).is_err() || { std::thread::sleep(Duration::from_millis(50)); false });
        assert!(closed);
    }

    #[test]
    fn a_second_program_keeps_its_key_file() {
        let d = tmp("two");
        let a = Server::start(&d, || {}).unwrap();
        let b = Server::start(&d, || {}).unwrap();
        drop(a);
        assert_eq!(link_in(&d).unwrap().1, b.token);
    }

    /// another copy of the program that ends takes the file with it: the one still running writes it again
    #[test]
    fn the_key_file_comes_back() {
        let d = tmp("back");
        let a = Server::start(&d, || {}).unwrap();
        let mine = link_in(&d).unwrap();
        let wait = |ok: &dyn Fn() -> bool| (0..80).any(|_| ok() || { std::thread::sleep(Duration::from_millis(50)); false });
        std::fs::remove_file(d.join(LINK)).unwrap();
        assert!(wait(&|| link_in(&d).as_ref() == Some(&mine)), "missing file");
        let b = Server::start(&d, || {}).unwrap();
        assert_ne!(link_in(&d).unwrap().1, mine.1);
        drop(b);
        assert!(wait(&|| link_in(&d).as_ref() == Some(&mine)), "file of a program that has ended");
        drop(a);
        std::thread::sleep(WATCH + Duration::from_millis(300));
        assert!(link_in(&d).is_none(), "nobody writes it after switching off");
    }

    #[test]
    fn setup_texts_for_claude() {
        if !cfg!(windows) {
            assert_eq!(code_line(&["/Applications/CNC Craft.app/x".into()]), "claude mcp add --scope user cnc-craft -- '/Applications/CNC Craft.app/x' --mcp");
            assert!(code_line(&["/a'b".into()]).contains("'/a'\\''b'"));
        }
        // Flatpak: der Befehl besteht aus mehreren Teilen
        let run = ["flatpak", "run", "io.github.x.cnc-craft"].map(String::from);
        let v: Value = serde_json::from_str(&desktop_text(&run)).unwrap();
        assert_eq!(v["mcpServers"]["cnc-craft"], json!({ "command": "flatpak", "args": ["run", "io.github.x.cnc-craft", "--mcp"] }));
        if !cfg!(windows) {
            assert!(code_line(&run).ends_with("-- 'flatpak' 'run' 'io.github.x.cnc-craft' --mcp"));
        }
        let v: Value = serde_json::from_str(&desktop_text(&["C:\\x y\\c.exe".into()])).unwrap();
        assert_eq!(v["mcpServers"]["cnc-craft"], json!({ "command": "C:\\x y\\c.exe", "args": ["--mcp"] }));
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in ["title", "switch", "hint", "err", "code", "codeHint", "desktop", "desktopHint", "copy", "copied", "then", "logOn", "logOff", "did"] {
                assert!(tx.has(&format!("nat.mcp.{k}")), "{l} {k}");
            }
        }
    }
}
