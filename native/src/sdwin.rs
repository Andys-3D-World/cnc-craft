//! FENSTER „DATEIEN AUF DER SD-KARTE“: was auf der Karte im Board liegt, holen, schreiben, löschen, Ordner anlegen und – wo
//! die Firmware es kann – umbenennen. Das Protokoll steht in sdfiles.rs, hier Ablauf und Oberfläche.
//!
//! Sicherheit: Jeder Vorgang braucht eine ruhende Maschine (`begin_upload`: Idle, kein Job, kein Alarm) und sperrt so lange
//! den Start und alle Befehle; Stopp, Trennen, „Abbrechen“ und eine Maschine, die sich trotzdem bewegt, beenden ihn sofort.
//! Gelöscht und ersetzt wird erst nach einer Rückfrage mit den Namen. Gestartet wird hier nichts: „Für den Start
//! vorbereiten“ holt die Datei und legt sie als Job bereit, der Start ist ein eigener Klick und geht den gewöhnlichen Weg
//! (sdcard.rs, startgate.rs) mit allen Prüfungen.
//! NICHT an einem echten Board ausprobiert, nur mit dem Schein-Board in sdfiles.rs.
use crate::jobwins::GCODE_EXTS;
use crate::sdcard::{self, card_why, why, Dest, OnCard, To};
use crate::sdfiles::{self, join, new_name, shown, Act, Card, Entry, Fw, Listing};
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, ACCENT, DANGER, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::App;
use eframe::egui::{self, vec2, Align, Color32, Label, Layout, RichText, Sense};
use std::cmp::Ordering as Ord;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Good,
    Warn,
    Bad,
}
type Say = (Tone, String);

/// Was mit einer geholten Datei geschieht
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// ins Programm laden, Simulation zeigen
    Show,
    /// als Job für „Von der Karte starten“ bereitlegen
    Start,
}

#[derive(Default)]
struct Out {
    say: Vec<Say>,
    file: Option<(Want, String, Vec<u8>)>,
    /// neue Liste (None = abgebrochen, die alte bleibt)
    list: Option<Result<Listing, String>>,
    base: String,
}

/// Was ein Vorgang im eigenen Faden braucht
struct Run {
    cancel: Arc<AtomicBool>,
    stops: Arc<AtomicU64>,
    epoch: u64,
    /// (getan, gesamt) in Bytes; gesamt 0 = unbekannt
    prog: Arc<(AtomicUsize, AtomicUsize)>,
    tx: Texts,
}
impl Run {
    fn off(&self) -> bool {
        self.cancel.load(Ordering::SeqCst) || self.stops.load(Ordering::SeqCst) != self.epoch
    }
    fn progress(&self, a: usize, b: usize) {
        self.prog.0.store(a, Ordering::Relaxed);
        self.prog.1.store(b, Ordering::Relaxed);
    }
    fn failed(&self, name: &str, e: &str) -> Say {
        (Tone::Bad, self.tx.tv("sd.failed", &[("name", shown(name)), ("e", why(e, &self.tx))]))
    }
}

struct Op {
    label: String,
    rx: Receiver<Out>,
    cancel: Arc<AtomicBool>,
    prog: Arc<(AtomicUsize, AtomicUsize)>,
}

/// Datei vom Computer auf die Karte
#[derive(Debug, Clone, PartialEq)]
struct Up {
    from: PathBuf,
    name: String,
}

/// Offene Rückfrage oder Eingabe unter der Liste
#[derive(Debug, Clone, PartialEq)]
enum Ask {
    Delete(Vec<Entry>),
    /// diese Namen gibt es auf der Karte schon
    Replace(Vec<Up>, Vec<String>),
    ReplaceJob(String),
    NewDir(String),
    Rename(String, String),
    /// aktuellen Job unter diesem Namen schreiben
    Job(String),
}

/// „Von der Karte starten“: vorbereitete Datei und der Job, zu dem sie gehört
struct Ready {
    job: u64,
    name: String,
}

#[derive(Default)]
pub struct SdWin {
    pub open: bool,
    /// Verbindung, für die Liste und Ordner gelten
    target: String,
    base: String,
    dir: String,
    list: Option<Listing>,
    /// seit dem Öffnen schon gefragt (ein Fehler wird nicht von selbst wiederholt)
    tried: bool,
    sel: BTreeSet<String>,
    query: String,
    by_size: bool,
    down: bool,
    say: Vec<Say>,
    ask: Option<Ask>,
    op: Option<Op>,
    ready: Option<Ready>,
    /// der Job wird gerade geschrieben: letzte Zeile der Konsole beim Klick
    job: Option<String>,
    /// Szene für ein Bild (lookscene.rs): Liste ohne Maschine, kein Vorgang läuft
    look: bool,
}

/// „12,3 MB“ in der Schreibweise der Sprache
fn size_text(b: f64, tx: &Texts) -> String {
    let (mut v, mut u) = (b, 0);
    while v >= 1000.0 && u < 4 {
        v /= 1024.0;
        u += 1;
    }
    let s = if u == 0 || v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
    let s = if matches!(tx.lang.as_str(), "en" | "zh") { s } else { s.replace('.', ",") };
    format!("{s} {}", ["B", "KB", "MB", "GB", "TB"][u])
}

pub fn is_gcode(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| GCODE_EXTS.contains(&e.to_lowercase().as_str()) || matches!(e.to_lowercase().as_str(), "gco" | "cnc"))
}

/// Ordner zuerst, dann nach Name oder Größe; gesucht wird im Namen
fn rows<'a>(l: &'a Listing, query: &str, by_size: bool, down: bool) -> Vec<&'a Entry> {
    let q = crate::cmdsearch::fold_text(query.trim());
    let mut v: Vec<&Entry> = l.entries.iter().filter(|e| crate::cmdsearch::fold_text(&shown(&e.name)).contains(&q)).collect();
    v.sort_by(|a, b| {
        let name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
        let o = if by_size { a.size.partial_cmp(&b.size).unwrap_or(Ord::Equal).then(name) } else { name };
        b.dir.cmp(&a.dir).then(if down { o.reverse() } else { o })
    });
    v
}

/// Namen für eine Rückfrage, höchstens 12
fn names_text(names: &[String], tx: &Texts) -> String {
    let mut s = names.iter().take(12).map(|n| format!("•  {n}")).collect::<Vec<_>>().join("\n");
    if names.len() > 12 {
        s += &format!("\n{}", tx.tv("sd.more", &[("n", (names.len() - 12).to_string())]));
    }
    s
}

/// freier Name in einem Ordner des Computers: nie etwas überschreiben
fn free_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let name = sdfiles::local_name(name);
    let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
    let mut p = dir.join(&name);
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({i}){ext}"));
        i += 1;
    }
    p
}

/// Nicht zwei Dateien auf denselben Namen: „a.nc“, „a_2.nc“
fn single(name: String, taken: &[Up]) -> String {
    let mut n = name.clone();
    let mut i = 2;
    while taken.iter().any(|u| sdfiles::same(&u.name, &n)) {
        let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
        n = format!("{}_{i}{ext}", &stem[..stem.len().min(sdfiles::MAX_NAME - 3 - ext.len())]);
        i += 1;
    }
    n
}

/// Hält die Maschine für den Vorgang fest; losgelassen auch, wenn er abstürzt
struct Hold(crate::machine::Machine);
impl Hold {
    /// Kurz nach einem Befehl steht noch eine Antwort aus: einen Moment darauf warten
    fn take(m: crate::machine::Machine, run: &Run) -> Result<Hold, String> {
        let t0 = Instant::now();
        loop {
            match m.begin_upload() {
                Ok(()) => return Ok(Hold(m)),
                Err(e) if e != "busy" || t0.elapsed() > Duration::from_millis(1500) => return Err(e),
                Err(_) if run.off() => return Err("cancelled".into()),
                Err(_) => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        self.0.end_upload();
    }
}

impl App {
    /// Warum die Karte jetzt gar nicht geht (Text für das Fenster)
    fn sd_blocked(&self) -> Option<&'static str> {
        if self.sd.look {
            None
        } else if !self.link.connected() {
            Some("sd.why.connect")
        } else if card_why(&self.link, false).is_none() {
            None
        } else if crate::run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some()) && self.link.is_grbl() {
            Some("sd.why.usb")
        } else {
            Some("sd.why.other")
        }
    }

    pub(crate) fn sd_open(&mut self) {
        self.sd.open = true;
        self.sd.tried = false;
    }

    /// Fenster mit einer erfundenen Karte (Bild ohne Maschine); `what` = "list", "delete", "ready" oder "none"
    pub(crate) fn sd_scene(&mut self, what: &str) {
        self.sd.open = true;
        if what == "none" {
            return;
        }
        let e = |name: &str, kb: f64| Entry { name: name.into(), dir: kb < 0.0, size: kb.max(0.0) * 1024.0 };
        let entries = vec![e("Schilder", -1.0), e("Tests", -1.0), e("cnccraft.nc", 184.0), e("frontplatte.nc", 1312.4), e("herz_laser.gcode", 96.2), e("uhr_rueckwand.nc", 740.0), e("vogelhaus.nc", 412.7)];
        let sel = match what {
            "delete" => ["herz_laser.gcode", "uhr_rueckwand.nc"].map(String::from).to_vec(),
            _ => vec!["vogelhaus.nc".to_string()],
        };
        self.sd.look = true;
        self.sd.dir = "/".into();
        self.sd.sel = sel.into_iter().collect();
        if what == "delete" {
            self.sd.ask = Some(Ask::Delete(entries.iter().filter(|x| self.sd.sel.contains(&x.name)).cloned().collect()));
        }
        if what == "ready" {
            self.load_gcode_text("vogelhaus.nc", "G21 G90\nG0 X1\n".into(), false);
            self.sd.ready = self.runner.job.as_ref().map(|j| Ready { job: j.id, name: "vogelhaus.nc".into() });
            self.sd.say = vec![(Tone::Good, self.tx.tv("sd.uploaded", &[("n", "2".into())]))];
        }
        self.sd.list = Some(Listing { dir: "/".into(), entries, total: Some(15.9e9), used: Some(1.3e9) });
    }

    fn sd_fw(&self) -> Fw {
        Fw::of(self.link.firmware.as_deref().unwrap_or(""))
    }

    /// Voller Pfad auf der Karte, wie ihn die Startzeile braucht
    fn sd_path(&self, name: &str) -> String {
        format!("{}{}", self.sd.base, join(&self.sd.dir, name))
    }

    /// Einen Vorgang anfangen. Danach wird der Ordner neu gelesen
    fn sd_run(&mut self, label: String, work: impl FnOnce(&mut Card, &Run) -> Out + Send + 'static) {
        if self.sd.op.is_some() || self.sd_blocked().is_some() {
            return;
        }
        self.sd.say.clear();
        self.sd.ask = None;
        if self.motion_here() {
            self.sd.say = vec![(Tone::Bad, self.tx.t("sd.busy"))];
            return;
        }
        let (Some(m), Some(host)) = (self.link.handle(), crate::sdjob::host_of(&self.link.target)) else { return };
        let run = Run { cancel: Arc::default(), stops: self.link.stop_counter(), epoch: self.link.stops(), prog: Arc::default(), tx: Texts::new(&self.tx.lang) };
        let mut card = Card { host, port: self.runner.card_port(), fw: self.sd_fw(), base: self.sd.base.clone() };
        let (otx, rx) = channel();
        self.sd.op = Some(Op { label, rx, cancel: run.cancel.clone(), prog: run.prog.clone() });
        self.runner.card_files = true;
        let dir = self.sd.dir.clone();
        std::thread::spawn(move || {
            let mut out = Out::default();
            match Hold::take(m, &run) {
                Err(e) => out.list = Some(Err(e)),
                Ok(_hold) => {
                    // die Wurzel sagt bei grblHAL, unter welchem Namen die Karte hängt
                    let base = if card.fw == Fw::Hal && card.base.is_empty() && dir != "/" { sdfiles::list(&mut card, "/", &|| run.off()).map(|_| ()) } else { Ok(()) };
                    if let Err(e) = base {
                        out.list = Some(Err(e));
                    } else {
                        out = work(&mut card, &run);
                        out.list = match sdfiles::list(&mut card, &dir, &|| run.off()) {
                            Err(e) if e == "cancelled" => None,
                            r => Some(r),
                        };
                    }
                    out.base = card.base.clone();
                }
            }
            if run.off() && out.say.is_empty() {
                out.say.push((Tone::Warn, run.tx.t("card.err.cancelled")));
            }
            let _ = otx.send(out);
        });
    }

    fn sd_refresh(&mut self) {
        self.sd.tried = true;
        self.sd_run(self.tx.t("sd.reading"), |_, _| Out::default());
    }

    fn sd_go(&mut self, dir: String) {
        if self.sd.op.is_none() {
            (self.sd.dir, self.sd.list, self.sd.query) = (dir, None, String::new());
            self.sd.sel.clear();
            self.sd_refresh();
        }
    }

    /// Eine Datei holen und dann ins Programm (bzw. für den Start) geben
    fn sd_fetch(&mut self, name: String, want: Want) {
        let path = join(&self.sd.dir, &name);
        self.sd_run(self.tx.tv("sd.loading", &[("name", shown(&name))]), move |card, run| {
            let mut out = Out::default();
            match sdfiles::read(card, &path, &|a, b| run.progress(a, b), &|| run.off()) {
                Ok(b) => out.file = Some((want, name, b)),
                Err(e) => out.say.push(run.failed(&name, &e)),
            }
            out
        });
    }

    /// Auf dem Computer speichern: eine Datei unter einem gewählten Namen, mehrere in einen Ordner
    fn sd_save(&mut self, names: Vec<String>) {
        let dlg = crate::filedlg::FileDialog::new().set_title(self.tx.t("sd.save"));
        let to: Vec<(String, PathBuf)> = if let [one] = &names[..] {
            let Some(p) = dlg.set_file_name(sdfiles::local_name(one)).save_file() else { return };
            vec![(one.clone(), p)]
        } else {
            let Some(d) = dlg.pick_folder() else { return };
            names.into_iter().map(|n| (n, d.clone())).collect()
        };
        self.sd_save_to(to);
    }

    fn sd_save_to(&mut self, to: Vec<(String, PathBuf)>) {
        let dir = self.sd.dir.clone();
        self.sd_run(self.tx.t("sd.saving"), move |card, run| {
            let (mut out, mut done) = (Out::default(), 0);
            for (name, p) in to {
                if run.off() {
                    break;
                }
                let r = sdfiles::read(card, &join(&dir, &name), &|a, b| run.progress(a, b), &|| run.off()).and_then(|b| {
                    let p = if p.is_dir() { free_path(&p, &name) } else { p };
                    std::fs::write(p, b).map_err(|e| format!("disk:{e}"))
                });
                match r {
                    Ok(()) => done += 1,
                    Err(e) => out.say.push(run.failed(&name, &e)),
                }
            }
            if done > 0 {
                out.say.push((Tone::Good, run.tx.tv("sd.saved", &[("n", done.to_string())])));
            }
            out
        });
    }

    /// Dateien vom Computer: Namen für die Karte zurechtmachen, vorhandene nur nach einer Rückfrage ersetzen
    fn sd_upload_ask(&mut self, files: Vec<PathBuf>) {
        let mut up: Vec<Up> = vec![];
        for from in files {
            let raw = from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let n = new_name(&raw);
            let name = single(if n.is_empty() { "file.nc".into() } else { n }, &up);
            up.push(Up { from, name });
        }
        if up.is_empty() {
            return;
        }
        let there: Vec<String> = up.iter().filter(|u| self.sd.list.as_ref().is_some_and(|l| l.has(&u.name))).map(|u| u.name.clone()).collect();
        if there.is_empty() {
            self.sd_upload(up);
        } else {
            self.sd.ask = Some(Ask::Replace(up, there));
        }
    }

    fn sd_upload(&mut self, up: Vec<Up>) {
        let dir = self.sd.dir.clone();
        for u in &up {
            sdcard::forget(&self.link.target, &self.sd_path(&u.name));
        }
        let dirs: Vec<String> = self.sd.list.iter().flat_map(|l| &l.entries).filter(|e| e.dir).map(|e| e.name.clone()).collect();
        self.sd_run(self.tx.t("sd.uploading"), move |card, run| {
            let (mut out, mut done, mut blind) = (Out::default(), 0, false);
            for u in up {
                if run.off() {
                    break;
                }
                let size = std::fs::metadata(&u.from).map(|m| m.len()).unwrap_or(0);
                let r = if size > sdfiles::MAX_FILE as u64 {
                    Err("big".into())
                } else if dirs.iter().any(|d| sdfiles::same(d, &u.name)) {
                    Err("exists".into())
                } else {
                    std::fs::read(&u.from).map_err(|e| format!("disk:{e}")).and_then(|b| sdfiles::write(card, &dir, &u.name, &b, &|a, b| run.progress(a, b), &|| run.off()))
                };
                match r {
                    Ok(proven) => {
                        done += 1;
                        blind |= !proven;
                    }
                    Err(e) => {
                        let stop = !matches!(e.as_str(), "big" | "exists" | "long" | "name") && !e.starts_with("disk:");
                        out.say.push(run.failed(&u.name, &e));
                        // Karte voll, Leitung weg: mit den übrigen ginge es genauso
                        if stop {
                            break;
                        }
                    }
                }
            }
            if done > 0 {
                out.say.push(if blind { (Tone::Warn, run.tx.t("sd.uploadedBlind")) } else { (Tone::Good, run.tx.tv("sd.uploaded", &[("n", done.to_string())])) });
            }
            out
        });
    }

    fn sd_delete(&mut self, list: Vec<Entry>) {
        let dir = self.sd.dir.clone();
        for e in &list {
            sdcard::forget(&self.link.target, &self.sd_path(&e.name));
        }
        self.sd.sel.clear();
        self.sd_run(self.tx.t("sd.deleting"), move |card, run| {
            let (mut out, mut done) = (Out::default(), 0);
            for e in list {
                if run.off() {
                    break;
                }
                match sdfiles::act(card, &dir, &e.name, if e.dir { &Act::DeleteDir } else { &Act::Delete }, &|| run.off()) {
                    Ok(()) => done += 1,
                    Err(x) => out.say.push(run.failed(&e.name, &x)),
                }
            }
            if done > 0 {
                out.say.push((Tone::Good, run.tx.tv("sd.deleted", &[("n", done.to_string())])));
            }
            out
        });
    }

    /// Ordner anlegen oder umbenennen
    fn sd_act(&mut self, name: String, what: Act) {
        let dir = self.sd.dir.clone();
        if matches!(what, Act::Rename(_)) {
            sdcard::forget(&self.link.target, &self.sd_path(&name));
        }
        self.sd.sel.clear();
        self.sd_run(self.tx.t("sd.working"), move |card, run| {
            let mut out = Out::default();
            if let Err(e) = sdfiles::act(card, &dir, &name, &what, &|| run.off()) {
                out.say.push(run.failed(&name, &e));
            }
            out
        });
    }

    /// Aktuellen Job schreiben: derselbe Weg wie „Job auf die Karte schreiben“, nur mit eigenem Namen und Ordner
    fn sd_job(&mut self, name: String) {
        self.sd.ask = None;
        self.sd.say.clear();
        if self.runner.busy() || self.runner.card_writing() {
            return;
        }
        self.sd.ready = None;
        sdcard::forget(&self.link.target, &self.sd_path(&name));
        self.sd.job = Some(self.st.log.last().cloned().unwrap_or_default());
        self.runner.card_dest = Some(Dest { base: self.sd.base.clone(), dir: self.sd.dir.clone(), name });
        self.card_click(To::CardWrite);
    }

    /// Ergebnis des Schreib-Fadens (sdcard.rs)
    pub(crate) fn sd_job_written(&mut self, line: &str) {
        if self.sd.job.take().is_some() {
            let ok = [self.tx.t("card.written"), self.tx.t("card.writtenBlind")].iter().position(|t| t == line);
            let tone = [Tone::Good, Tone::Warn, Tone::Bad][ok.unwrap_or(2)];
            self.sd_refresh();
            self.sd.say = vec![(tone, line.to_string())];
        }
    }

    /// Geholte Datei: anzeigen oder für den Start bereitlegen. Fährt nichts
    fn sd_take(&mut self, want: Want, name: String, bytes: Vec<u8>) {
        let title = shown(&name);
        if want == Want::Show {
            if self.load_gcode_bytes(&title, &bytes) {
                self.sd.open = false;
                self.st.page = crate::shell::Page::Sim;
            } else {
                self.sd.say.push((Tone::Bad, self.tx.tv("sd.failed", &[("name", title), ("e", self.tx.t("m.why.empty"))])));
            }
            return;
        }
        let fail = |me: &mut App, e: &str| me.sd.say.push((Tone::Bad, me.tx.tv("sd.failed", &[("name", title.clone()), ("e", why(e, &me.tx))])));
        let (text, lines) = match sdfiles::runs_as(&bytes) {
            Ok(x) => x,
            Err(e) => return fail(self, &e),
        };
        if !self.load_gcode_bytes(&title, &bytes) {
            return fail(self, "empty");
        }
        let Some(job) = self.runner.job.as_ref() else { return };
        // Prüfungen und Checkliste gelten dem geladenen Job: was auf der Karte läuft, muss Zeile für Zeile dasselbe sein
        if sdfiles::same_job(&bytes, &job.send) != Ok(true) {
            return fail(self, "adapted");
        }
        let ready = Ready { job: job.id, name: title };
        sdcard::set_file(Some(OnCard { target: self.link.target.clone(), path: self.sd_path(&name), sum: sdcard::checksum(&text), lines }));
        self.sd.ready = Some(ready);
    }

    /// Fenster zeichnen
    pub(crate) fn sd_frame(&mut self, ctx: &egui::Context) {
        if self.sd.open {
            self.sd_window(ctx);
        }
    }

    /// Jedes Bild: Ergebnis abholen, bei Bewegung abbrechen, nach dem Öffnen einmal lesen
    pub(crate) fn sd_tick(&mut self, ctx: &egui::Context) {
        if let Some(op) = &self.sd.op {
            let st = self.link.state.split(':').next().unwrap_or("");
            // von anderer Seite gestartet (Weboberfläche, Taster am Gerät): der Karte ihre Ruhe lassen
            if matches!(st, "Run" | "Jog" | "Home" | "Hold" | "Door") || !self.sd.open {
                op.cancel.store(true, Ordering::SeqCst);
            }
            match op.rx.try_recv() {
                Ok(out) => {
                    self.sd.op = None;
                    self.runner.card_files = false;
                    self.sd_done(out);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.sd.op = None;
                    self.runner.card_files = false;
                }
                Err(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        // andere Maschine oder getrennt: Liste und Ordner galten der alten
        if !self.sd.look && (self.sd.op.is_none() && self.sd.target != self.link.target || !self.link.connected() && self.sd.list.is_some()) {
            let (open, query) = (self.sd.open, std::mem::take(&mut self.sd.query));
            let (by_size, down) = (self.sd.by_size, self.sd.down);
            self.sd = SdWin { open, query, by_size, down, target: self.link.target.clone(), dir: "/".into(), op: self.sd.op.take(), ..Default::default() };
        }
        if self.sd.dir.is_empty() {
            self.sd.dir = "/".into();
        }
        // der Start hat abgelehnt, bevor etwas geschrieben wurde: den Grund aus der Konsole auch hier zeigen
        if self.sd.job.is_some() && !self.runner.busy() && !self.runner.card_writing() && !self.sg_asking() {
            let was = self.sd.job.take();
            if let Some(l) = self.st.log.last().filter(|l| Some(*l) != was.as_ref()) {
                self.sd.say = vec![(Tone::Bad, l.clone())];
            }
        }
        if self.sd.ready.as_ref().is_some_and(|r| self.runner.job.as_ref().map(|j| j.id) != Some(r.job)) {
            self.sd.ready = None;
        }
        if self.sd.open && !self.sd.look && !self.sd.tried && self.sd.op.is_none() && self.sd_blocked().is_none() && !self.motion_here() {
            self.sd_refresh();
        }
    }

    fn sd_done(&mut self, out: Out) {
        // was schon dasteht, gehört dazu (Job geschrieben, danach neu gelesen); sd_run hat vorher geleert
        self.sd.say.extend(out.say);
        if !out.base.is_empty() {
            self.sd.base = out.base;
        }
        match out.list {
            Some(Ok(l)) => {
                self.sd.sel.retain(|n| l.entries.iter().any(|e| e.name == *n));
                self.sd.list = Some(l);
            }
            Some(Err(e)) => {
                self.sd.list = None;
                self.sd.sel.clear();
                self.sd.say.push((Tone::Bad, why(&e, &self.tx)));
            }
            None => {}
        }
        if let Some((want, name, bytes)) = out.file {
            self.sd_take(want, name, bytes);
        }
    }

    fn sd_window(&mut self, ctx: &egui::Context) {
        let blocked = self.sd_blocked();
        let mut open = true;
        let mut todo: Option<Todo> = None;
        let title = self.tx.t("sd.title");
        // kein fremder Ordner in der Kopfzeile: der Titel bleibt fest
        theme::window(title).id(egui::Id::unique("nat-sdcard")).open(&mut open).collapsible(false).resizable(false).default_width(WIDTH).show(ctx, |ui| {
            ui.set_width(WIDTH);
            if let Some(k) = blocked {
                ui.add(Label::new(RichText::new(self.tx.t(k)).font(theme::font(12.0, W::Regular)).color(TEXT)).wrap());
                ui.add_space(4.0);
                note(ui, &self.tx.t("sd.reader"), MUTED);
            } else {
                todo = self.sd_body(ui);
            }
        });
        if !open {
            self.sd.open = false;
        }
        match todo {
            None => {}
            Some(Todo::Refresh) => self.sd_refresh(),
            Some(Todo::Go(d)) => self.sd_go(d),
            Some(Todo::Fetch(n, w)) => self.sd_fetch(n, w),
            Some(Todo::Save(n)) => self.sd_save(n),
            Some(Todo::PickUpload) => {
                let files = crate::filedlg::FileDialog::new().set_title(self.tx.t("sd.upload")).pick_files();
                self.sd_upload_ask(files.unwrap_or_default());
            }
            Some(Todo::Upload(u)) => self.sd_upload(u),
            Some(Todo::Job(n)) => self.sd_job(n),
            Some(Todo::Delete(l)) => self.sd_delete(l),
            Some(Todo::Act(n, a)) => self.sd_act(n, a),
            Some(Todo::Start) => self.card_click(To::CardRun),
        }
    }

    fn sd_body(&mut self, ui: &mut egui::Ui) -> Option<Todo> {
        let mut todo = None;
        let rename = self.sd_fw().can_rename();
        let has_job = self.runner.job.as_ref().is_some_and(|j| !j.lines.is_empty() && j.mode != "lathe");
        let idle = self.sd.op.is_none() && !self.runner.busy() && !self.runner.card_writing();
        let free = idle && self.sd.ask.is_none();
        let (tx, icons, sd) = (&self.tx, &mut self.icons, &mut self.sd);
        let b = |ui: &mut egui::Ui, icons: &mut crate::icons::Icons, kind: Btn, w: f32, icon: Option<&str>, key: &str, on: bool| theme::text_button(ui, icons, kind, Slot::Flow(vec2(w, 28.0)), icon, &tx.t(key), on);

        // Ordner, Suche, aktualisieren
        ui.horizontal(|ui| {
            if b(ui, icons, Btn::Secondary, 34.0, Some("arrowUp"), "", free && sd.dir != "/").on_hover_text(tx.t("sd.up")).clicked() {
                todo = Some(Todo::Go(sdfiles::parent(&sd.dir)));
            }
            let path = if sd.dir == "/" { tx.t("sd.root") } else { shown(&sd.dir) };
            ui.allocate_ui_with_layout(vec2(WIDTH - 34.0 - 34.0 - 180.0 - 30.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(WIDTH - 34.0 - 34.0 - 180.0 - 30.0);
                ui.add(Label::new(RichText::new(path).font(theme::font(13.0, W::Semi)).color(TEXT)).truncate());
            });
            ui.add_sized(vec2(180.0, 28.0), theme::line(&mut sd.query).hint_text(tx.t("sd.search")));
            if b(ui, icons, Btn::Secondary, 34.0, Some("refresh"), "", free).on_hover_text(tx.t("sd.refresh")).clicked() {
                todo = Some(Todo::Refresh);
            }
        });
        ui.add_space(4.0);

        // Liste
        let list = sd.list.clone().unwrap_or_default();
        let shown_rows = rows(&list, &sd.query, sd.by_size, sd.down);
        ui.horizontal(|ui| {
            let mut all = !shown_rows.is_empty() && shown_rows.iter().all(|e| sd.sel.contains(&e.name));
            if ui.add_enabled(free && !shown_rows.is_empty(), crate::controls::Check::without_text(&mut all)).on_hover_text(tx.t("sd.all")).changed() {
                sd.sel = if all { shown_rows.iter().map(|e| e.name.clone()).collect() } else { BTreeSet::new() };
            }
            let mut head = |ui: &mut egui::Ui, size: bool, key: &str| {
                let mark = if sd.by_size != size { "" } else if sd.down { "  ↓" } else { "  ↑" };
                let t = RichText::new(format!("{}{mark}", tx.t(key))).font(theme::font(11.0, W::Semi)).color(MUTED);
                if ui.add(Label::new(t).sense(Sense::click()).selectable(false)).clicked() {
                    (sd.by_size, sd.down) = (size, sd.by_size == size && !sd.down);
                }
            };
            head(ui, false, "sd.name");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                head(ui, true, "sd.size");
            });
        });
        egui::ScrollArea::vertical().id_salt("sd-list").max_height(260.0).min_scrolled_height(260.0).auto_shrink([false, false]).show(ui, |ui| {
            if shown_rows.is_empty() && sd.op.is_none() && sd.list.is_some() {
                note(ui, &tx.t(if sd.query.trim().is_empty() { "sd.empty" } else { "sd.nothing" }), MUTED);
            }
            for e in &shown_rows {
                ui.push_id(&e.name, |ui| {
                    ui.horizontal(|ui| {
                        let mut on = sd.sel.contains(&e.name);
                        let mut flip = ui.add_enabled(free, crate::controls::Check::without_text(&mut on)).changed();
                        let (ir, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                        icons.paint(ui.ctx(), ui.painter(), if e.dir { "open" } else { "file" }, egui::Rect::from_center_size(ir.center(), vec2(14.0, 14.0)), if e.dir { ACCENT } else { MUTED });
                        let t = RichText::new(shown(&e.name)).font(theme::font(12.0, if e.dir { W::Semi } else { W::Regular })).color(TEXT);
                        let w = ui.available_width() - 96.0;
                        let r = ui.allocate_ui_with_layout(vec2(w, 18.0), Layout::left_to_right(Align::Center), |ui| {
                            ui.set_min_width(w);
                            ui.add(Label::new(t).truncate().selectable(false).sense(Sense::click()))
                        });
                        if r.inner.clicked() && free {
                            if e.dir {
                                todo = Some(Todo::Go(join(&sd.dir, &e.name)));
                            } else {
                                (on, flip) = (!on, true);
                            }
                        }
                        if flip {
                            if on {
                                sd.sel.insert(e.name.clone());
                            } else {
                                sd.sel.remove(&e.name);
                            }
                        }
                        let s = if e.dir { tx.t("sd.folder") } else { size_text(e.size, tx) };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.0);
                            ui.add(Label::new(RichText::new(s).font(theme::font(11.0, W::Regular)).color(MUTED)).selectable(false));
                        });
                    });
                });
            }
        });
        ui.separator();
        if let (Some(t), Some(u), Some(f)) = (list.total, list.used, list.free()) {
            note(ui, &tx.tv("sd.space", &[("used", size_text(u, tx)), ("total", size_text(t, tx)), ("free", size_text(f, tx))]), MUTED);
        }

        // Knöpfe zur Auswahl
        let sel: Vec<Entry> = list.entries.iter().filter(|e| sd.sel.contains(&e.name)).cloned().collect();
        let files: Vec<String> = sel.iter().filter(|e| !e.dir).map(|e| e.name.clone()).collect();
        let one = (sel.len() == 1 && files.len() == 1).then(|| files[0].clone());
        let code = one.clone().filter(|n| is_gcode(n));
        let third = (WIDTH - 2.0 * ui.spacing().item_spacing.x) / 3.0;
        ui.horizontal(|ui| {
            if b(ui, icons, Btn::Secondary, third, Some("import"), "sd.load", free && code.is_some()).on_hover_text(tx.t("sd.loadTip")).clicked() {
                todo = code.clone().map(|n| Todo::Fetch(n, Want::Show));
            }
            if b(ui, icons, Btn::Secondary, third, Some("save"), "sd.save", free && !files.is_empty() && files.len() == sel.len()).on_hover_text(tx.t("sd.saveTip")).clicked() {
                todo = Some(Todo::Save(files.clone()));
            }
            if b(ui, icons, Btn::Danger, third, Some("delete"), "sd.delete", free && !sel.is_empty()).clicked() {
                sd.ask = Some(Ask::Delete(sel.clone()));
            }
        });
        ui.horizontal(|ui| {
            let ok = code.as_ref().is_some_and(|n| sdfiles::startable(&format!("{}{}", sd.base, join(&sd.dir, n))));
            let tip = if code.is_some() && !ok { "sd.startName" } else { "sd.prepareTip" };
            let w = if rename { third } else { third * 2.0 + ui.spacing().item_spacing.x };
            if b(ui, icons, Btn::Secondary, w, Some("play"), "sd.prepare", free && ok).on_hover_text(tx.t(tip)).on_disabled_hover_text(tx.t(tip)).clicked() {
                todo = code.clone().map(|n| Todo::Fetch(n, Want::Start));
            }
            if rename && b(ui, icons, Btn::Secondary, third, Some("pen"), "sd.rename", free && sel.len() == 1).clicked() {
                sd.ask = Some(Ask::Rename(sel[0].name.clone(), new_name(&sel[0].name)));
            }
            if b(ui, icons, Btn::Secondary, third, Some("plus"), "sd.newDir", free && sd.list.is_some()).clicked() {
                sd.ask = Some(Ask::NewDir(String::new()));
            }
        });
        ui.horizontal(|ui| {
            let half = (WIDTH - ui.spacing().item_spacing.x) / 2.0;
            if b(ui, icons, Btn::Secondary, half, Some("export"), "sd.upload", free && sd.list.is_some()).on_hover_text(tx.t("sd.uploadTip")).clicked() {
                todo = Some(Todo::PickUpload);
            }
            if b(ui, icons, Btn::Secondary, half, Some("gcode"), "sd.job", free && sd.list.is_some() && has_job).on_hover_text(tx.t("sd.jobTip")).on_disabled_hover_text(tx.t("sd.jobTip")).clicked() {
                let name = self.runner.job.as_ref().map(|j| j.name.clone()).unwrap_or_default();
                let stem = new_name(name.rsplit_once('.').map_or(name.as_str(), |x| x.0));
                sd.ask = Some(Ask::Job(new_name(&format!("{}.nc", if stem.is_empty() { "job" } else { &stem }))));
            }
        });

        // Rückfrage
        if let Some(a) = ask_ui(ui, tx, icons, sd, &list) {
            todo = Some(a);
        }
        // Fortschritt oder Ergebnis
        if let Some(op) = &sd.op {
            ui.add_space(4.0);
            let (a, n) = (op.prog.0.load(Ordering::Relaxed), op.prog.1.load(Ordering::Relaxed));
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(WIDTH - 120.0, 28.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_width(WIDTH - 120.0);
                    let t = if n > 0 { format!("{}  {} / {}", op.label, size_text(a as f64, tx), size_text(n as f64, tx)) } else { op.label.clone() };
                    ui.add(Label::new(RichText::new(t).font(theme::font(11.0, W::Regular)).color(TEXT)).truncate());
                    ui.add(egui::ProgressBar::new(if n > 0 { a as f32 / n as f32 } else { 0.0 }).desired_height(6.0));
                });
                if b(ui, icons, Btn::Secondary, 110.0, None, "dlg.cancel", true).clicked() {
                    op.cancel.store(true, Ordering::SeqCst);
                }
            });
        } else if self.runner.card_writing() {
            note(ui, &tx.t("card.writing"), TEXT);
        }
        for (tone, t) in &sd.say {
            note(ui, t, match tone {
                Tone::Good => SUCCESS,
                Tone::Warn => WARNING,
                Tone::Bad => DANGER,
            });
        }
        // vorbereitete Datei: der Start ist ein eigener Klick
        if let Some(r) = &sd.ready {
            ui.add_space(4.0);
            note(ui, &tx.tv("sd.ready", &[("name", r.name.clone())]), TEXT);
            note(ui, &tx.t("card.hint"), MUTED);
            if b(ui, icons, Btn::Primary, WIDTH, Some("play"), "card.run", free).on_hover_text(tx.t("sd.runTip")).clicked() {
                todo = Some(Todo::Start);
            }
        }
        todo
    }
}

const WIDTH: f32 = 560.0;

enum Todo {
    Refresh,
    Go(String),
    Fetch(String, Want),
    Save(Vec<String>),
    PickUpload,
    Upload(Vec<Up>),
    Job(String),
    Delete(Vec<Entry>),
    Act(String, Act),
    Start,
}

fn note(ui: &mut egui::Ui, t: &str, c: Color32) {
    ui.add(Label::new(RichText::new(t).font(theme::font(11.0, W::Regular)).color(c)).wrap());
}

/// Die offene Rückfrage; Antwort = was zu tun ist
fn ask_ui(ui: &mut egui::Ui, tx: &Texts, icons: &mut crate::icons::Icons, sd: &mut SdWin, list: &Listing) -> Option<Todo> {
    let mut ask = sd.ask.take()?;
    let (mut todo, mut keep) = (None, true);
    ui.add_space(4.0);
    egui::Frame::new().fill(theme::BG_PANEL2).stroke(egui::Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(10).show(ui, |ui| {
        ui.set_width(WIDTH - 22.0);
        let (text, ok, kind) = match &ask {
            Ask::Delete(l) => (tx.tv("sd.askDelete", &[("n", l.len().to_string())]), "sd.delete", Btn::Danger),
            Ask::Replace(_, l) => (tx.tv("sd.askReplace", &[("n", l.len().to_string())]), "sd.replace", Btn::Danger),
            Ask::ReplaceJob(_) => (tx.tv("sd.askReplace", &[("n", "1".into())]), "sd.replace", Btn::Danger),
            Ask::NewDir(_) => (tx.t("sd.newDirName"), "sd.newDir", Btn::Primary),
            Ask::Rename(n, _) => (tx.tv("sd.newName", &[("name", shown(n))]), "sd.rename", Btn::Primary),
            Ask::Job(_) => (tx.t("sd.jobName"), "sd.write", Btn::Primary),
        };
        ui.add(Label::new(RichText::new(text).font(theme::font(12.0, W::Semi)).color(TEXT)).wrap());
        let folder = tx.t("sd.folder");
        match &mut ask {
            Ask::Delete(l) => {
                let n: Vec<String> = l.iter().map(|e| if e.dir { format!("{}  ({folder})", shown(&e.name)) } else { shown(&e.name) }).collect();
                note(ui, &names_text(&n, tx), TEXT);
                note(ui, &tx.t(if l.iter().any(|e| e.dir) { "sd.noUndoDir" } else { "sd.noUndo" }), WARNING);
            }
            Ask::Replace(_, l) => {
                note(ui, &names_text(l, tx), TEXT);
                note(ui, &tx.t("sd.noUndo"), WARNING);
            }
            Ask::ReplaceJob(n) => {
                note(ui, &names_text(std::slice::from_ref(n), tx), TEXT);
                note(ui, &tx.t("sd.noUndo"), WARNING);
            }
            Ask::NewDir(n) | Ask::Rename(_, n) | Ask::Job(n) => {
                ui.add_sized(vec2(WIDTH - 22.0, 28.0), theme::line(n));
                let clean = new_name(n);
                if !n.trim().is_empty() && clean != n.trim() {
                    note(ui, &tx.tv("sd.willBe", &[("name", if clean.is_empty() { "–".into() } else { clean })]), MUTED);
                }
            }
        }
        ui.horizontal(|ui| {
            // der Name muss frei sein; beim Job wird danach gefragt
            let ready = match &ask {
                Ask::NewDir(n) => !new_name(n).is_empty() && !list.has(&new_name(n)),
                Ask::Rename(old, n) => !new_name(n).is_empty() && !list.entries.iter().any(|e| e.name != *old && sdfiles::same(&e.name, &new_name(n))) && new_name(n) != *old,
                Ask::Job(n) => is_gcode(&new_name(n)) && !list.entries.iter().any(|e| e.dir && sdfiles::same(&e.name, &new_name(n))),
                _ => true,
            };
            if theme::text_button(ui, icons, kind, Slot::Flow(vec2(170.0, 28.0)), None, &tx.t(ok), ready).clicked() {
                keep = false;
                todo = match ask.clone() {
                    Ask::Delete(l) => Some(Todo::Delete(l)),
                    Ask::Replace(u, _) => Some(Todo::Upload(u)),
                    Ask::ReplaceJob(n) => Some(Todo::Job(n)),
                    Ask::NewDir(n) => Some(Todo::Act(new_name(&n), Act::MakeDir)),
                    Ask::Rename(old, n) => Some(Todo::Act(old, Act::Rename(new_name(&n)))),
                    Ask::Job(n) if list.has(&new_name(&n)) => {
                        (ask, keep) = (Ask::ReplaceJob(new_name(&n)), true);
                        None
                    }
                    Ask::Job(n) => Some(Todo::Job(new_name(&n))),
                };
            }
            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(110.0, 28.0)), None, &tx.t("dlg.cancel"), true).clicked() {
                keep = false;
            }
        });
    });
    if keep {
        sd.ask = Some(ask);
    }
    todo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdfiles::fake;
    use crate::slots::tests::{app, LONG, T};

    /// Programm, Schein-Steuerung und Schein-Karte
    fn setup(fw: Fw) -> (T, crate::fakegrbl::Board, fake::Board) {
        let mut t = app();
        sdcard::set_file(None);
        let b = t.connect("tcp://127.0.0.1:23");
        t.app.link.firmware = Some(match fw {
            Fw::Hal => "grblHAL",
            Fw::Fluid => "FluidNC",
            Fw::Esp => "Grbl_ESP32",
        }.into());
        let c = fake::start(fw);
        t.app.runner.card_web = c.port;
        (t, b, c)
    }
    fn idle(t: &mut T) {
        t.until("card", |a| (a.sd.tried || !a.sd.open) && a.sd.op.is_none() && !a.runner.card_writing());
    }
    /// Befehle an die Steuerung ohne die Fragen, die die Verbindung von selbst stellt ($$, $G, $I …)
    fn sent(b: &crate::fakegrbl::Board) -> usize {
        b.lines().iter().filter(|l| !l.starts_with('$') || ["$F", "$SD", "$J", "$H"].iter().any(|k| l.starts_with(k))).count()
    }
    fn names(a: &App) -> Vec<String> {
        a.sd.list.as_ref().map(|l| l.entries.iter().map(|e| e.name.clone()).collect()).unwrap_or_default()
    }
    fn tones(a: &App) -> Vec<Tone> {
        a.sd.say.iter().map(|s| s.0).collect()
    }
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnccraft-sd-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn opens_with_the_list_and_walks_through_folders() {
        for fw in [Fw::Esp, Fw::Fluid, Fw::Hal] {
            let (mut t, b, c) = setup(fw);
            c.put("/b.nc", "G0 X1");
            c.dir("/teile");
            c.put("/teile/a.nc", "G0 X2");
            let before = sent(&b);
            t.app.sd_open();
            t.until("list", |a| a.sd.list.is_some() && a.sd.op.is_none());
            assert_eq!(names(&t.app), ["b.nc", "teile"]);
            t.app.sd_go("/teile".into());
            idle(&mut t);
            assert_eq!(names(&t.app), ["a.nc"], "{fw:?}");
            assert_eq!(t.app.sd_path("a.nc"), if fw == Fw::Hal { "/sd/teile/a.nc" } else { "/teile/a.nc" });
            // ein Fehler wird gesagt und nicht von selbst wiederholt
            c.st.lock().unwrap().deny = Some((if fw == Fw::Hal { 400 } else { 200 }, "{\"status\":\"No SD Card\"}".into()));
            t.app.sd_refresh();
            idle(&mut t);
            let n = c.st.lock().unwrap().asked.len();
            t.run_for(300);
            assert_eq!(c.st.lock().unwrap().asked.len(), n);
            assert_eq!(t.app.sd.say, vec![(Tone::Bad, t.app.tx.t("card.err.no-card"))]);
            assert_eq!(sent(&b), before, "no line goes to the machine");
        }
    }

    #[test]
    fn a_file_from_the_card_becomes_the_job_and_nothing_starts() {
        let (mut t, b, c) = setup(Fw::Esp);
        c.put("/a.nc", "(Kopf)\r\nG21 G90\r\nG0 X1 Y1\r\nM5\r\n");
        t.app.sd_open();
        idle(&mut t);
        let before = sent(&b);
        t.app.sd_fetch("a.nc".into(), Want::Show);
        idle(&mut t);
        assert!(t.app.st.page == crate::shell::Page::Sim && !t.app.sd.open);
        assert_eq!(t.app.runner.job.as_ref().unwrap().name, "a.nc");
        assert_eq!(sdcard::the_file(), None, "loading to look at it does not arm the start");
        // für den Start: bereit, aber erst ein eigener Klick schickt genau die Startzeile
        t.app.sd_open();
        t.app.sd_fetch("a.nc".into(), Want::Start);
        idle(&mut t);
        assert!(t.app.sd.ready.is_some(), "{:?}", t.app.sd.say);
        t.run_for(200);
        assert_eq!(sent(&b), before, "{:?}", b.lines());
        assert_eq!(sdcard::the_file().unwrap().path, "/a.nc");
        let send = t.app.runner.job.as_ref().unwrap().send.to_vec();
        let id = t.app.runner.job.as_ref().unwrap().id;
        let out = t.app.runner.card_fire(&mut t.app.link, To::CardRun, id, &send, &t.app.tx);
        assert_eq!(out, vec![t.app.tx.tv("card.started", &[("n", "3".into())])]);
        t.until("start line", |_| b.lines().iter().any(|l| l == "[ESP220]/a.nc"));
    }

    #[test]
    fn a_file_that_would_run_differently_is_not_offered() {
        let (mut t, b, c) = setup(Fw::Esp);
        for (name, text) in [("h.nc", "G21\n$H\n"), ("t.nc", "G21\nG0 X1\nM6 T2\n"), ("z.nc", "G21 G90\nG81 X1 Y1 Z-2 R1 F100\nG80\n"), ("leer.nc", "\n")] {
            c.put(&format!("/{name}"), text);
            t.app.sd_open();
            idle(&mut t);
            let before = sent(&b);
            t.app.sd_fetch(name.into(), Want::Start);
            idle(&mut t);
            t.run_for(50);
            assert!(t.app.sd.ready.is_none(), "{name}");
            assert_eq!((tones(&t.app), sdcard::the_file()), (vec![Tone::Bad], None), "{name} {:?}", t.app.sd.say);
            assert_eq!(sent(&b), before);
        }
    }

    #[test]
    fn uploads_ask_before_replacing_and_downloads_never_overwrite() {
        let (mut t, _b, c) = setup(Fw::Fluid);
        let d = tmp("up");
        for (n, s) in [("Größe 1.nc", "G0 X1\n"), ("alt.nc", "neu\n")] {
            std::fs::write(d.join(n), s).unwrap();
        }
        c.put("/ALT.nc", "wichtig");
        t.app.sd_open();
        idle(&mut t);
        t.app.sd_upload_ask(vec![d.join("Größe 1.nc")]);
        idle(&mut t);
        assert_eq!(c.paths(), ["/ALT.nc", "/Groesse_1.nc"]);
        assert_eq!(tones(&t.app), [Tone::Good]);
        t.app.sd_upload_ask(vec![d.join("alt.nc")]);
        t.run_for(100);
        assert!(matches!(&t.app.sd.ask, Some(Ask::Replace(_, l)) if l == &["alt.nc"]));
        assert_eq!(c.paths().len(), 2, "nothing written before the answer");
        // holen: in einen Ordner, in dem es den Namen schon gibt
        t.app.sd.ask = None;
        std::fs::write(d.join("ALT.nc"), "lokal").unwrap();
        t.app.sd_save_to(vec![("ALT.nc".into(), d.clone()), ("Groesse_1.nc".into(), d.clone())]);
        idle(&mut t);
        assert_eq!(std::fs::read_to_string(d.join("ALT.nc")).unwrap(), "lokal");
        assert_eq!(std::fs::read_to_string(d.join("ALT (2).nc")).unwrap(), "wichtig");
        assert_eq!(std::fs::read_to_string(d.join("Groesse_1.nc")).unwrap(), "G0 X1\n");
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(single("a.nc".into(), &[Up { from: PathBuf::new(), name: "A.nc".into() }]), "a_2.nc");
    }

    #[test]
    fn deleting_disarms_the_start_from_the_card() {
        let (mut t, _b, c) = setup(Fw::Esp);
        c.put("/a.nc", "G21\nG0 X1\n");
        c.put("/b.nc", "G21\n");
        c.dir("/leer");
        t.app.sd_open();
        idle(&mut t);
        t.app.sd_fetch("a.nc".into(), Want::Start);
        idle(&mut t);
        assert!(sdcard::the_file().is_some());
        let all: Vec<Entry> = t.app.sd.list.as_ref().unwrap().entries.iter().filter(|e| e.name != "b.nc").cloned().collect();
        t.app.sd_delete(all);
        idle(&mut t);
        assert_eq!((names(&t.app), sdcard::the_file()), (vec!["b.nc".to_string()], None));
        t.app.sd_act("neu".into(), Act::MakeDir);
        idle(&mut t);
        assert_eq!(names(&t.app), ["b.nc", "neu"]);
    }

    /// Stopp, „Abbrechen“ und Schließen beenden eine Übertragung; bis dahin startet und fährt nichts
    #[test]
    fn stop_ends_a_transfer_at_once() {
        let (mut t, b, c) = setup(Fw::Esp);
        let d = tmp("stop");
        let big = d.join("gross.nc");
        std::fs::write(&big, "G1 X1 Y2\n".repeat(400_000)).unwrap();
        t.app.sd_open();
        idle(&mut t);
        c.st.lock().unwrap().slow = Duration::from_millis(3);
        for how in 0..3 {
            t.app.sd_open();
            idle(&mut t);
            t.app.sd_upload_ask(vec![big.clone()]);
            t.until("runs", |a| a.sd.op.as_ref().is_some_and(|o| o.prog.0.load(Ordering::Relaxed) > 50_000));
            assert!(t.app.motion_here(), "no file dialog hides the stop button now");
            let before = sent(&b);
            assert!(t.app.link.start_job(vec!["G0 X1".into()]).is_err());
            assert_eq!(sent(&b), before);
            let t0 = Instant::now();
            match how {
                0 => t.app.machine_stop(),
                1 => t.app.sd.op.as_ref().unwrap().cancel.store(true, Ordering::SeqCst),
                _ => t.app.sd.open = false,
            }
            idle(&mut t);
            assert!(t0.elapsed() < Duration::from_secs(9), "{how}");
            assert!(c.paths().is_empty(), "{how}: the unfinished part is gone, {:?}", c.paths());
            // nach dem Stopp wieder benutzbar
            t.until("idle again", |a| a.link.state == "Idle");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_card_rests_while_the_machine_works() {
        let (mut t, _b, c) = setup(Fw::Esp);
        c.put("/a.nc", "G0 X1\n");
        t.job(LONG);
        t.app.sd_open();
        t.run_for(200);
        t.app.sd_refresh();
        t.app.sd_delete(vec![Entry { name: "a.nc".into(), dir: false, size: 1.0 }]);
        t.run_for(200);
        let asked = c.st.lock().unwrap().asked.len();
        assert_eq!((asked, c.paths().len()), (0, 1));
        assert_eq!(t.app.sd.say, vec![(Tone::Bad, t.app.tx.t("sd.busy"))]);
        t.app.machine_stop();
        t.until("stopped", |a| a.link.job.is_none());
    }

    #[test]
    fn writes_the_job_under_its_own_name() {
        let (mut t, _b, c) = setup(Fw::Hal);
        c.dir("/teile");
        t.app.sd_open();
        idle(&mut t);
        t.app.sd_go("/teile".into());
        idle(&mut t);
        t.app.load_gcode_text("x", "G21 G90\nG0 X-1 Y-1\nM5".into(), false);
        // der gewöhnliche Start (Grenzen, Koordinatensystem) wartet nicht hinter einem verdeckten Fenster (hidden.rs):
        // hier gleich sein letzter Schritt, mit dem Platz, den das Fenster gewählt hat
        t.app.sd.job = Some(String::new());
        t.app.runner.card_dest = Some(Dest { base: t.app.sd.base.clone(), dir: t.app.sd.dir.clone(), name: "mein.nc".into() });
        let (id, send) = t.app.runner.job.as_ref().map(|j| (j.id, j.send.to_vec())).unwrap();
        let out = t.app.runner.card_fire(&mut t.app.link, To::CardWrite, id, &send, &t.app.tx);
        assert_eq!(out, vec![t.app.tx.t("card.writing")]);
        t.until("written", |a| a.sd.job.is_none() && a.sd.op.is_none() && !a.runner.card_writing());
        let have = c.st.lock().unwrap().files.get("/teile/mein.nc").cloned().flatten().unwrap_or_default();
        let want = sdfiles::runs_as(b"G21 G90\nG0 X-1 Y-1\nM5").unwrap().0;
        assert_eq!(String::from_utf8_lossy(&have), want, "{:?}", t.app.sd.say);
        assert_eq!(sdcard::the_file().unwrap().path, "/sd/teile/mein.nc");
        assert_eq!((tones(&t.app), names(&t.app)), (vec![Tone::Good], vec!["mein.nc".to_string()]));
    }

    #[test]
    fn sorting_sizes_and_texts() {
        let e = |n: &str, s: f64| Entry { name: n.into(), dir: s < 0.0, size: s.max(0.0) };
        let l = Listing { entries: vec![e("b.nc", 5.0), e("Ä.nc", 9.0), e("a.nc", 7.0), e("z", -1.0)], ..Default::default() };
        let n = |q: &str, s, d| rows(&l, q, s, d).iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(n("", false, false), ["z", "a.nc", "b.nc", "Ä.nc"]);
        assert_eq!(n("", true, true), ["z", "Ä.nc", "a.nc", "b.nc"]);
        assert_eq!(n("a", false, false), ["a.nc", "Ä.nc"]);
        assert_eq!(size_text(2048.0, &Texts::new("de")), "2,0 KB");
        assert_eq!(size_text(700.0, &Texts::new("en")), "700 B");
        assert!(is_gcode("A.NC") && is_gcode("a.gcode") && !is_gcode("bild.png") && !is_gcode("nc"));
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            for k in ["cancelled", "no-card", "card-busy", "gone", "answer", "broken-read", "name", "long", "exists", "not-empty", "no-rename", "lines", "adapted", "big", "disk", "http", "rest"] {
                assert!(tx.has(&format!("card.err.{k}")), "{lang} {k}");
            }
            for k in ["title", "open", "openTip", "why.connect", "why.usb", "why.other", "reader", "load", "save", "delete", "rename", "upload", "job", "prepare", "ready", "askDelete", "noUndo", "busy"] {
                assert!(tx.has(&format!("sd.{k}")), "{lang} {k}");
            }
        }
        let tx = Texts::new("en");
        assert!(why("cancelled+rest", &tx).ends_with(&tx.t("card.err.rest")));
        assert_eq!(why("http-500", &tx), tx.tv("card.err.http", &[("v", "500".into())]));
        assert_eq!(why("Connection refused (os error 61)", &tx), tx.t("card.err.no-answer"));
    }
}
