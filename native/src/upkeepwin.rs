//! WARTUNG UND LAUFZEITEN (Extras → Prüfen, auch Maschine → Extras): Fenster, Datei und Anschluss an die Maschinen.
//! Die Rechnung steht in core/src/upkeep.rs. Hier wird nur mitgelesen, was `Link` ohnehin meldet – es geht nie etwas an
//! eine Maschine, und eine fällige Wartung hält keinen Start auf.
//! Eigene Datei `upkeep.json` neben den Einstellungen: Sie wird während eines Auftrags geschrieben, und niemand sonst
//! schreibt hinein (die Einstellungen schreibt manches Fenster als Ganzes zurück). Alles bleibt auf diesem Rechner.
use crate::mach::Link;
use crate::run::Runner;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, BG_INPUT, BORDER, DANGER, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::upkeep::{self, Book, Cutter, Due, End, Job, Meter, Part, Seen, Start, Task, Tool, Who};
use crate::App;
use eframe::egui::{self, vec2, Color32, RichText};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// so oft wird während eines Auftrags gespeichert (Sekunden); mit offenem Fenster öfter, damit man es zählen sieht
const SAVE: f64 = 300.0;
const SAVE_OPEN: f64 = 15.0;
const NAME_LEN: usize = 60;

// ------------------------------------------------------------------ Datei

/// jedes Schreiben in diesem Programmlauf (Fenster und Anzeige lesen dann neu)
static REV: AtomicU64 = AtomicU64::new(1);
static LOCK: Mutex<()> = Mutex::new(());

fn file() -> Option<PathBuf> {
    crate::natstore::path().map(|p| p.with_file_name("upkeep.json"))
}

fn load_from(p: &Path) -> Book {
    std::fs::read_to_string(p).ok().and_then(|t| Book::read(&t)).unwrap_or_default()
}
fn load() -> Book {
    file().map(|p| load_from(&p)).unwrap_or_default()
}

/// Lesen, ändern, schreiben. Eine unlesbare Datei wird nie überschrieben, sondern beiseite gelegt
fn change_at<R>(p: &Path, f: impl FnOnce(&mut Book) -> R) -> Result<R, String> {
    let _one = LOCK.lock();
    let e = |e: std::io::Error| e.to_string();
    let mut b = match std::fs::read_to_string(p) {
        Ok(t) => match Book::read(&t) {
            Some(b) => b,
            None => {
                aside(p).map_err(e)?;
                Book::default()
            }
        },
        Err(x) if x.kind() == std::io::ErrorKind::NotFound => Book::default(),
        // kein gültiger Text: auch das ist eine beschädigte Datei
        Err(x) if x.kind() == std::io::ErrorKind::InvalidData => {
            aside(p).map_err(e)?;
            Book::default()
        }
        // gerade nicht lesbar (Rechte, Netzlaufwerk): nichts anfassen
        Err(x) => return Err(x.to_string()),
    };
    let r = f(&mut b);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(e)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, b.text()).map_err(e)?;
    std::fs::rename(&tmp, p).map_err(e)?;
    REV.fetch_add(1, Ordering::Relaxed);
    Ok(r)
}
fn aside(p: &Path) -> std::io::Result<()> {
    std::fs::rename(p, p.with_extension(format!("damaged-{}.json", now())))
}

// ------------------------------------------------------------------ Zeit und Texte

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// heute, in Ortszeit (Tage seit 1970)
pub(crate) fn today() -> i64 {
    let s = now() as i64;
    (s + crate::chrome::local_offset(s)).div_euclid(86400)
}
/// Tag ohne Uhrzeit, in der Schreibweise der Sprache
pub(crate) fn day_text(lang: &str, day: i64) -> String {
    let t = crate::startpage::date_text(day.max(0) as u64 * 86400);
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<u32>().ok()).unwrap_or(1);
    let s = crate::chrome::medium_date(lang, n(0, 4) as i64, n(5, 7), n(8, 10), 0, 0);
    s.trim_end_matches(", 00:00").trim_end_matches(", 12:00\u{202f}AM").trim_end_matches(" 00:00").to_string()
}
/// „34 min“, „12 h 05 min“, ab 100 Stunden „123 h“
pub fn span(secs: f64) -> String {
    let m = (secs.max(0.0) / 60.0).floor() as u64;
    match m {
        0 if secs >= 1.0 => "< 1 min".into(),
        0..=59 => format!("{m} min"),
        60..=5999 => format!("{} h {:02} min", m / 60, m % 60),
        _ => format!("{} h", m / 60),
    }
}

/// Name einer Aufgabe: Vorschläge in der Sprache des Programms
fn task_name(tx: &Texts, t: &Task) -> String {
    let k = format!("upk.t.{}", t.id);
    if t.id.is_empty() || !tx.has_key(&k) { t.name.clone() } else { tx.t(&k) }
}
fn cutter_name(t: &Cutter) -> String {
    if t.d > 0.0 { format!("{} · Ø {}", t.name, crate::unitfld::fmt_len_u(t.d, 1.0)) } else { t.name.clone() }
}
/// „noch 12 h 30 min · bis 14.03.2027“
fn left_text(tx: &Texts, l: &upkeep::Left, today: i64) -> String {
    if l.due == Due::Now {
        return tx.t("upk.due");
    }
    let mut s = vec![];
    if let Some(h) = l.hours {
        s.push(tx.tv("upk.left.h", &[("h", span(h * 3600.0))]));
    }
    if let Some(d) = l.days {
        s.push(tx.tv("upk.left.d", &[("d", day_text(&tx.lang, today + d))]));
    }
    s.join(" · ")
}
fn color(d: Due) -> Color32 {
    match d {
        Due::Now => DANGER,
        Due::Soon => WARNING,
        Due::Fine => SUCCESS,
        Due::Never => MUTED,
    }
}

// ------------------------------------------------------------------ was gerade läuft

/// Maschine dieser Art mit dem gemerkten Profil
fn who(tx: &Texts, mode: &str, saved: Option<&Value>) -> Who {
    let s = |k: &str| saved.and_then(|v| v[k].as_str()).unwrap_or("").trim().to_string();
    let (id, name) = (s("id"), s("name"));
    let shown = match crate::machprof::profile_by_id(&id) {
        Some(p) => crate::machprof::profile_name(tx, p),
        None => name.clone(),
    };
    Who {
        key: if id.is_empty() && name.is_empty() { upkeep::nameless(mode) } else { format!("{mode}|{id}|{name}") },
        name: if shown.is_empty() { tx.t(&format!("mode.{mode}")) } else { shown },
        mode: mode.into(),
    }
}

fn seen(l: &Link, r: &Runner) -> Seen {
    let job = l.real_job();
    let paused = l.job.as_ref().is_some_and(|j| j.paused);
    let still = matches!(l.state.split(':').next().unwrap_or(""), "Hold" | "Door" | "Alarm" | "Check" | "Sleep" | "Tool");
    Seen {
        connected: l.connected(),
        job,
        moving: job && !paused && !still,
        on: l.spindle.is_some_and(|s| s > 0.0),
        line: if job { r.numbers(l).map_or(0, |n| n.0) } else { 0 },
        starts: r.runs,
        finished: l.finished,
    }
}

/// Kommentare im Programm, die einen Fräser nennen („Werkzeug: …“, „WERKZEUGWECHSEL …“, jede Sprache), mit der Zeile des
/// Jobs, ab der sie gelten. Gezählt werden wie im Job (run::job_lines) nur Zeilen mit Befehl
pub fn tool_notes(text: &str) -> Vec<(usize, String)> {
    let mut n = 0;
    let mut out: Vec<(usize, String)> = vec![];
    for l in text.lines().map(str::trim) {
        let own = crate::run::has_command(l);
        if l.contains('(') {
            let note = crate::grbl::comment_of(l);
            if crate::toolnote::parse_note(note.trim(), &note_forms()).is_some() {
                out.push((n, note.trim().to_string()));
            }
        }
        n += own as usize;
    }
    out
}

fn note_forms() -> Vec<&'static str> {
    static TPL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let tpls = TPL.get_or_init(|| {
        let of = |k: &'static str| crate::texts::LANGS.iter().map(move |(l, _)| crate::jobtext::ascii(&Texts::new(l).t(k)));
        of("gc.tool").chain(of("gc.toolChange")).chain(of("gc.toolLoad")).collect()
    });
    tpls.iter().map(String::as_str).collect()
}

/// Fräser im Programm: ab welcher Zeile welcher, aus den Kommentaren von `tool_notes`.
/// Steht derselbe in der Bibliothek, zählt er unter seiner Kennung, sonst unter Name und Durchmesser
pub fn tools_of(notes: &[(usize, String)], lib: &[Value]) -> Vec<Tool> {
    let mut out: Vec<Tool> = vec![];
    for (i, note) in notes {
        let Some((name, d)) = crate::toolnote::parse_note(note, &note_forms()) else { continue };
        let d = d.unwrap_or(0.0);
        let mine = lib.iter().find(|t| {
            crate::jobtext::ascii(t["name"].as_str().unwrap_or("")).trim() == name.trim() && (t["diameter"].as_f64().unwrap_or(0.0) - d).abs() < 0.06
        });
        let t = match mine.and_then(|t| Some((t["id"].as_str()?, t))) {
            Some((id, t)) => Tool { from: *i, key: id.into(), name: t["name"].as_str().unwrap_or("").into(), d: t["diameter"].as_f64().unwrap_or(d) },
            None => Tool { from: *i, key: format!("|{name}|{d}"), name, d },
        };
        if out.last().is_none_or(|o| o.key != t.key) {
            out.push(t);
        }
    }
    out
}

pub struct Upkeep {
    t0: Instant,
    /// Zähler je Platz (slots.rs)
    meters: BTreeMap<usize, Meter>,
    saved: f64,
    /// noch nicht gespeichert, weil das Schreiben nicht ging: beim nächsten Mal mit
    wait: Vec<Part>,
    /// was in diesem Programmlauf schon gemeldet wurde
    said: std::collections::BTreeSet<String>,
    /// fällige Punkte für die Start-Checkliste: (Stand der Datei, Maschine, Job, Tag) → Namen
    due: Option<((u64, String, Option<u64>, i64), Vec<String>)>,
    /// Stunden für die Anzeige unter Maschine → Extras
    line: Option<((u64, String), String)>,
    pub win: Option<UpkeepWin>,
}
impl Default for Upkeep {
    fn default() -> Self {
        Upkeep { t0: Instant::now(), meters: BTreeMap::new(), saved: 0.0, wait: vec![], said: Default::default(), due: None, line: None, win: None }
    }
}

impl App {
    fn upkeep_who(&self) -> Who {
        who(&self.tx, &self.cur_mode(), self.mset.saved.as_ref())
    }

    fn upkeep_start(&self, l: &Link, r: &Runner, who: Who) -> Start {
        // ein Auftrag, der schon auf der SD-Karte des Boards lief, ist nicht der geladene
        let job = r.job.as_ref().filter(|j| r.started == Some(j.id) && !l.job.as_ref().is_some_and(|j| j.found));
        let tools = job.filter(|j| j.mode == "mill").map(|j| {
            let st = Settings::load();
            tools_of(&j.tools, &crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now())
        });
        Start { who, job: job.map_or_else(|| self.tx.t("upk.card"), |j| j.name.clone()), at: now(), tools: tools.unwrap_or_default() }
    }

    /// jedes Bild, auch mit verdecktem Fenster (machine_tick): allen Maschinen zuschauen
    pub(crate) fn upkeep_tick(&mut self) {
        let mut meters = std::mem::take(&mut self.upkeep.meters);
        let t = self.upkeep.t0.elapsed().as_secs_f64();
        let mut parts = vec![];
        let m = meters.entry(self.slots.n).or_default();
        parts.extend(m.look(t, &seen(&self.link, &self.runner), || self.upkeep_start(&self.link, &self.runner, self.upkeep_who())));
        for (n, link, runner, mode, saved) in self.slots.bg.iter().map(crate::slots::Mach::watch) {
            let m = meters.entry(n).or_default();
            parts.extend(m.look(t, &seen(link, runner), || self.upkeep_start(link, runner, who(&self.tx, mode, saved))));
        }
        // Platz weg: seine Zähler fangen für die nächste Maschine neu an
        meters.retain(|n, m| {
            let there = *n == self.slots.n || self.slots.bg.iter().any(|b| b.n == *n);
            if !there {
                parts.extend(m.close(End::Lost));
            }
            there
        });
        if t - self.upkeep.saved >= if self.upkeep.win.is_some() { SAVE_OPEN } else { SAVE } {
            self.upkeep.saved = t;
            parts.extend(meters.values_mut().filter_map(Meter::part));
        }
        self.upkeep.meters = meters;
        self.upkeep_book(parts);
    }

    /// beim Beenden, wenn die Maschinen schon angehalten sind
    pub(crate) fn upkeep_exit(&mut self) {
        let parts = self.upkeep.meters.values_mut().filter_map(|m| m.close(End::Stopped)).collect();
        self.upkeep_book(parts);
    }

    fn upkeep_change<R>(&mut self, f: impl FnOnce(&mut Book) -> R) -> Option<R> {
        match change_at(&file()?, f) {
            Ok(r) => Some(r),
            Err(e) => {
                // nicht alle paar Minuten dieselbe Meldung
                if self.upkeep.said.insert(format!("!{e}")) {
                    self.log(self.tx.tv("upk.saveErr", &[("e", e)]));
                }
                None
            }
        }
    }

    fn upkeep_book(&mut self, parts: Vec<Part>) {
        if parts.is_empty() {
            return;
        }
        let day = today();
        let parts: Vec<Part> = std::mem::take(&mut self.upkeep.wait).into_iter().chain(parts).collect();
        let ended: Vec<Part> = parts.iter().filter(|p| p.job.is_some()).cloned().collect();
        let Some(book) = self.upkeep_change(|b| {
            parts.iter().for_each(|p| b.add(p, day));
            b.clone()
        }) else {
            self.upkeep.wait = parts;
            return;
        };
        // nach dem Auftrag einmal sagen, was fällig geworden ist
        for p in &ended {
            let mut new = vec![];
            for t in book.due_tasks(&p.who.key, day) {
                let n = task_name(&self.tx, t);
                if self.upkeep.said.insert(format!("{}|{n}|{}", p.who.key, t.day)) {
                    new.push(n);
                }
            }
            for u in &p.tools {
                if let Some(t) = book.tools.get(&u.key).filter(|t| t.due() == Due::Now) {
                    if self.upkeep.said.insert(format!("{}|{}", u.key, t.since)) {
                        new.push(self.tx.tv("upk.cutterDue", &[("name", cutter_name(t)), ("t", span(t.run))]));
                    }
                }
            }
            if !new.is_empty() {
                self.log(self.tx.tv("upk.log", &[("list", new.join(", "))]));
            }
        }
    }

    /// Was für die gewählte Maschine und die Fräser des geladenen Auftrags fällig ist (Zeilen in der Start-Checkliste)
    pub(crate) fn upkeep_due(&mut self) -> Vec<String> {
        let (w, day) = (self.upkeep_who(), today());
        let job = self.runner.job.as_ref();
        let key = (REV.load(Ordering::Relaxed), w.key.clone(), job.map(|j| j.id), day);
        if let Some((k, v)) = &self.upkeep.due {
            if *k == key {
                return v.clone();
            }
        }
        let book = load();
        let mut out: Vec<String> = book.due_tasks(&w.key, day).into_iter().map(|t| task_name(&self.tx, t)).collect();
        if book.tools.values().any(|t| t.due() == Due::Now) {
            if let Some(j) = job {
                let mut keys: Vec<String> = self.upkeep_start_tools(j);
                keys.sort();
                keys.dedup();
                out.extend(keys.iter().filter_map(|k| book.tools.get(k)).filter(|t| t.due() == Due::Now).map(|t| self.tx.tv("upk.cutterDue", &[("name", cutter_name(t)), ("t", span(t.run))])));
            }
        }
        self.upkeep.due = Some((key, out.clone()));
        out
    }
    /// Lief auf der gewählten Maschine heute schon ein Auftrag (länger als zwei Minuten)?
    pub(crate) fn upkeep_ran_today(&self) -> bool {
        let (key, day) = (self.upkeep_who().key, today());
        let of = |s: u64| (s as i64 + crate::chrome::local_offset(s as i64)).div_euclid(86400);
        load().jobs.iter().rev().any(|j| j.machine == key && j.run > 120.0 && of(j.start) == day)
    }
    fn upkeep_start_tools(&self, j: &crate::run::Loaded) -> Vec<String> {
        if j.mode != "mill" {
            return vec![];
        }
        let st = Settings::load();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
        tools_of(&j.tools, &lib).into_iter().map(|t| t.key).collect()
    }

    /// Maschine → Extras: Stunden und der Knopf zum Fenster
    pub(crate) fn upkeep_section(&mut self, ui: &mut egui::Ui) {
        let w = self.upkeep_who();
        let key = (REV.load(Ordering::Relaxed), w.key.clone());
        if self.upkeep.line.as_ref().is_none_or(|(k, _)| *k != key) {
            let h = load().machines.get(&w.key).map_or(0.0, |m| m.hours());
            self.upkeep.line = Some((key, self.tx.tv("upk.hours", &[("name", w.name), ("t", span(h * 3600.0))])));
        }
        let due = self.upkeep_due();
        let text = self.upkeep.line.as_ref().map(|l| l.1.clone()).unwrap_or_default();
        let (title, icons) = (self.tx.t("upk.title"), &mut self.icons);
        let mut open = false;
        crate::rpsect::show(ui, "upk.title", &title, true, |ui| {
            crate::rpsect::hint(ui, &text, MUTED);
            for d in &due {
                crate::rpsect::hint(ui, &format!("⚠ {d}"), WARNING);
            }
            let size = vec2(ui.available_width(), 26.0);
            open = theme::text_button(ui, icons, theme::Btn::Secondary, theme::Slot::Flow(size), Some("upkeep"), &self.tx.t("upk.open"), true).clicked();
        });
        if open {
            self.upkeep_open();
        }
    }

    pub(crate) fn upkeep_open(&mut self) {
        // was gerade läuft, soll schon drinstehen
        let parts = self.upkeep.meters.values_mut().filter_map(Meter::part).collect();
        self.upkeep_book(parts);
        let w = self.upkeep_who();
        let day = today();
        let Some(book) = self.upkeep_change(|b| {
            b.machine(&w, day);
            b.clone()
        }) else {
            return;
        };
        self.upkeep.win = Some(UpkeepWin { tab: 0, own: w.key.clone(), key: w.key, book, rev: REV.load(Ordering::Relaxed), dirty: false, undo: None });
    }

    pub(crate) fn upkeep_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.upkeep.win.take() else { return };
        if !w.dirty && w.rev != REV.load(Ordering::Relaxed) {
            (w.rev, w.book) = (REV.load(Ordering::Relaxed), load());
        }
        // solange gezählt wird, soll man es sehen
        if self.upkeep.meters.values().any(Meter::busy) {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        let act = w.ui(ctx, &self.tx, today());
        let still = !ctx.input(|i| i.pointer.any_down());
        if w.dirty && (still || act != Act::None) {
            w.dirty = false;
            self.upkeep_change(|b| b.take_edits(&w.book));
        }
        let (key, day) = (w.key.clone(), today());
        match act {
            Act::None => {}
            Act::Close => return,
            Act::Propose => {
                w.undo = w.tasks_undo();
                self.upkeep_change(|b| b.propose(&key, day));
            }
            Act::Renew(k) => {
                w.undo = w.book.tools.get(&k).map(|t| Undo::Cutter(k.clone(), t.clone()));
                self.upkeep_change(|b| b.tools.get_mut(&k).map(|t| t.renew(day)));
            }
            Act::Forget(k) => {
                w.undo = w.book.tools.get(&k).map(|t| Undo::Cutter(k.clone(), t.clone()));
                self.upkeep_change(|b| b.tools.remove(&k));
            }
            Act::ClearJobs => {
                w.undo = Some(Undo::Jobs(w.book.jobs.clone()));
                self.upkeep_change(|b| b.jobs.clear());
            }
            Act::DropMachine => {
                w.undo = w.book.machines.get(&key).map(|m| Undo::Machine(key.clone(), m.clone()));
                self.upkeep_change(|b| b.machines.remove(&key));
                w.key = w.own.clone();
            }
            Act::Undo => {
                if let Some(u) = w.undo.take() {
                    self.upkeep_change(|b| u.back(b));
                }
            }
        }
        self.upkeep.win = Some(w);
    }

    /// nur für Bilder (pagelook.rs): „0“–„2“ = Reiter mit Beispielwerten, „tab“ = die Stelle unter Maschine → Extras
    pub(crate) fn look_upkeep(&mut self, what: &str) {
        // Beispielwerte nur in eine eigene Datei, nie in die echte
        if std::env::var_os("CNC_CRAFT_NATIVE_STORE").is_none() {
            return self.upkeep_open();
        }
        let (w, day) = (self.upkeep_who(), today());
        let example = [("3 mm Schaftfräser", 3.0, 5.2, 5.0, 2.9), ("6 mm Schaftfräser", 6.0, 7.4, 8.0, 6.6), ("V-Nut 60°", 6.0, 1.3, 0.0, 0.0)];
        self.upkeep_change(|b| {
            *b = Book::default();
            b.machine(&w, day - 40).run = 38.4 * 3600.0;
            b.propose(&w.key, day - 40);
            if let Some(m) = b.machines.get_mut(&w.key) {
                (m.jobs, m.on, m.before) = (57, 35.1 * 3600.0, 120.0);
                for (t, done) in m.tasks.iter_mut().zip([26.0, 21.0, 9.0, 0.0]) {
                    t.at = done * 3600.0;
                }
            }
            for (i, (name, d, h, limit, last)) in example.iter().enumerate() {
                b.tools.insert(i.to_string(), Cutter { name: (*name).into(), d: *d, run: h * 3600.0, jobs: 9 - 2 * i as u64, limit: *limit, since: day - 20, last: last * 3600.0 });
            }
            for (i, (name, m, end)) in [("Schild Werkstatt", 42.0, End::Done), ("Kiste Seiten", 95.0, End::Done), ("Zahnrad Z24", 7.5, End::Stopped), ("Kiste Deckel", 31.0, End::Lost), ("Kiste Deckel", 58.0, End::Done)].iter().enumerate() {
                b.jobs.push(Job { start: now() - 90_000 * (5 - i as u64), name: (*name).into(), machine: w.key.clone(), run: m * 60.0, end: *end });
            }
        });
        self.upkeep_open();
        if what == "tab" {
            self.upkeep.win = None;
            (self.st.rp_tab, self.st.rp_sub[2]) = (2, 3);
        }
        if let Some(u) = &mut self.upkeep.win {
            u.tab = what.parse().unwrap_or(0);
        }
    }
}

// ------------------------------------------------------------------ Fenster

#[derive(Clone, Debug, PartialEq)]
enum Act {
    None,
    Close,
    Propose,
    Renew(String),
    Forget(String),
    ClearJobs,
    DropMachine,
    Undo,
}

/// Der letzte Schritt, zum Zurücknehmen. Was inzwischen gezählt wurde, bleibt dabei
#[derive(Clone, Debug, PartialEq)]
enum Undo {
    Tasks(String, Vec<Task>),
    Cutter(String, Cutter),
    Jobs(Vec<Job>),
    Machine(String, upkeep::Machine),
}
impl Undo {
    fn back(self, b: &mut Book) {
        match self {
            Undo::Tasks(k, t) => {
                if let Some(m) = b.machines.get_mut(&k) {
                    m.tasks = t;
                }
            }
            Undo::Cutter(k, mut t) => {
                if let Some(n) = b.tools.get(&k) {
                    (t.run, t.jobs) = (t.run + n.run, t.jobs + n.jobs);
                }
                b.tools.insert(k, t);
            }
            Undo::Jobs(mut old) => {
                old.append(&mut b.jobs);
                b.jobs = old;
            }
            Undo::Machine(k, mut m) => {
                if let Some(n) = b.machines.get(&k) {
                    (m.run, m.on, m.jobs) = (m.run + n.run, m.on + n.on, m.jobs + n.jobs);
                }
                b.machines.insert(k, m);
            }
        }
    }
}

pub struct UpkeepWin {
    tab: usize,
    /// gezeigte Maschine und die gerade gewählte
    key: String,
    own: String,
    book: Book,
    rev: u64,
    /// Felder geändert, noch nicht gespeichert
    dirty: bool,
    undo: Option<Undo>,
}

fn txt(ui: &mut egui::Ui, s: impl Into<String>, size: f32, w: W, c: Color32) -> egui::Response {
    ui.add(egui::Label::new(RichText::new(s).font(theme::font(size, w)).color(c)).truncate())
}

/// Kasten einer Zeile: farbiger Punkt, links Text mit Balken, rechts Felder und Knöpfe
fn row(ui: &mut egui::Ui, due: Due, share: f64, left: impl FnOnce(&mut egui::Ui), right_w: f32, right: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(BG_INPUT).stroke(egui::Stroke::new(1.0, BORDER)).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.set_min_height(38.0);
            let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, color(due));
            let w = (ui.available_width() - right_w).max(120.0);
            ui.allocate_ui_with_layout(vec2(w, 38.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.y = 3.0;
                left(ui);
                if due != Due::Never {
                    let (r, _) = ui.allocate_exact_size(vec2(w - 16.0, 4.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2, BORDER);
                    let part = egui::Rect::from_min_size(r.min, vec2(r.width() * share.clamp(0.0, 1.0) as f32, r.height()));
                    ui.painter().rect_filled(part, 2, color(due));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
        });
    });
    ui.add_space(6.0);
}

/// Zahlenfeld; 0 zeigt „–“ (zählt nicht)
fn field(ui: &mut egui::Ui, v: &mut f64, max: f64, tip: &str) -> bool {
    let d = egui::DragValue::new(v).range(0.0..=max).speed(0.5).max_decimals(1).custom_formatter(|n, _| if n <= 0.0 { "–".into() } else { crate::jsmath::js_num((n * 10.0).round() / 10.0) });
    ui.add_sized(vec2(52.0, 24.0), crate::calcnum::dv(d)).on_hover_text(tip).changed()
}

impl UpkeepWin {
    fn tasks_undo(&self) -> Option<Undo> {
        self.book.machines.get(&self.key).map(|m| Undo::Tasks(self.key.clone(), m.tasks.clone()))
    }

    fn head(&mut self, ui: &mut egui::Ui, tx: &Texts, act: &mut Act) {
        let name = |m: &upkeep::Machine| if m.name.is_empty() { tx.t(&format!("mode.{}", m.mode)) } else { m.name.clone() };
        let Some(m) = self.book.machines.get(&self.key) else { return };
        let (shown, mode) = (name(m), m.mode.clone());
        if self.book.machines.len() > 1 {
            ui.horizontal(|ui| {
                txt(ui, tx.t("upk.machine"), 11.5, W::Regular, MUTED);
                crate::controls::combo("upk-machine").selected_text(shown).width(300.0).truncate().show_ui(ui, |ui| {
                    for (k, m) in &self.book.machines {
                        ui.selectable_value(&mut self.key, k.clone(), format!("{} · {}", name(m), tx.t(&format!("mode.{}", m.mode))));
                    }
                });
                if self.key != self.own && crate::pagelook::button(ui, &tx.t("upk.dropMachine"), false, false, true).clicked() {
                    *act = Act::DropMachine;
                }
            });
        } else {
            txt(ui, shown, 14.0, W::Bold, TEXT);
        }
        ui.add_space(8.0);
        let Some(m) = self.book.machines.get_mut(&self.key) else { return };
        let on = match mode.as_str() {
            "laser" => Some("upk.on.laser"),
            "mill" | "lathe" => Some("upk.on.spindle"),
            _ => None,
        };
        let mut tiles = vec![(tx.t("upk.run"), span(m.hours() * 3600.0), false), (tx.t("upk.jobs"), m.jobs.to_string(), false), (tx.t("upk.since"), day_text(&tx.lang, m.since), false)];
        if let Some(k) = on.filter(|_| m.on > 0.0) {
            tiles.insert(1, (tx.t(k), span(m.on), false));
        }
        crate::pagelook::info_grid(ui, &tiles);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            txt(ui, tx.t("upk.before"), 11.5, W::Regular, MUTED);
            self.dirty |= field(ui, &mut m.before, 1e6, &tx.t("upk.beforeTip"));
            txt(ui, "h", 11.5, W::Regular, MUTED);
        });
    }

    fn tasks(&mut self, ui: &mut egui::Ui, tx: &Texts, day: i64) {
        let undo = self.tasks_undo();
        let Some(m) = self.book.machines.get_mut(&self.key) else { return };
        if m.tasks.is_empty() {
            crate::pagelook::empty_box(ui, &tx.t("upk.noTasks"));
            return;
        }
        // Fälliges zuerst
        let mut order: Vec<usize> = (0..m.tasks.len()).collect();
        let share = |t: &Task| t.left(m.run, day).share;
        order.sort_by(|a, b| share(&m.tasks[*b]).total_cmp(&share(&m.tasks[*a])));
        let (run, mut drop, mut done) = (m.run, None, None);
        for i in order {
            let t = &mut m.tasks[i];
            let l = t.left(run, day);
            let (mut changed, mut typed) = (false, false);
            let (mut hours, mut days) = (t.hours, t.days);
            let (own, last) = (t.id.is_empty(), t.day);
            row(
                ui,
                l.due,
                l.share,
                |ui| {
                    if own {
                        let w = ui.available_width() - 16.0;
                        typed = ui.add(egui::TextEdit::singleline(&mut t.name).id_salt(("upk-own", i)).char_limit(NAME_LEN).desired_width(w).hint_text(tx.t("upk.ownHint"))).changed();
                    } else {
                        txt(ui, task_name(tx, t), 12.5, W::Semi, TEXT);
                    }
                    let mut s = left_text(tx, &l, day);
                    if !s.is_empty() {
                        s.push_str(" · ");
                    }
                    s.push_str(&tx.tv("upk.last", &[("d", day_text(&tx.lang, last))]));
                    txt(ui, s, 11.0, W::Regular, if l.due >= Due::Soon { color(l.due) } else { MUTED });
                },
                366.0,
                |ui| {
                    if crate::pagelook::button(ui, "✕", false, false, true).on_hover_text(tx.t("upk.remove")).clicked() {
                        drop = Some(i);
                    }
                    if crate::pagelook::button(ui, &tx.t("upk.done"), l.due == Due::Now, false, true).on_hover_text(tx.t("upk.doneTip")).clicked() {
                        done = Some(i);
                    }
                    ui.add_space(6.0);
                    txt(ui, tx.t("upk.days"), 11.5, W::Regular, MUTED);
                    changed |= field(ui, &mut days, 3650.0, &tx.t("upk.daysTip"));
                    txt(ui, "h", 11.5, W::Regular, MUTED);
                    changed |= field(ui, &mut hours, 1e5, &tx.t("upk.hoursTip"));
                    txt(ui, tx.t("upk.every"), 11.5, W::Regular, MUTED);
                },
            );
            (t.hours, t.days) = (hours, days.round());
            self.dirty |= changed || typed;
        }
        if let Some(i) = done {
            m.tasks[i].done(run, day);
        }
        if let Some(i) = drop {
            m.tasks.remove(i);
        }
        if done.is_some() || drop.is_some() {
            (self.undo, self.dirty) = (undo, true);
        }
    }

    fn cutters(&mut self, ui: &mut egui::Ui, tx: &Texts, act: &mut Act) {
        if self.book.tools.is_empty() {
            crate::pagelook::empty_box(ui, &tx.t("upk.noCutters"));
            return;
        }
        let mut keys: Vec<(String, f64)> = self.book.tools.iter().map(|(k, t)| (k.clone(), t.share().unwrap_or(0.0) * 1e9 + t.run)).collect();
        keys.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (k, _) in keys {
            let Some(t) = self.book.tools.get_mut(&k) else { continue };
            let mut limit = t.limit;
            let mut changed = false;
            row(
                ui,
                t.due(),
                t.share().unwrap_or(0.0),
                |ui| {
                    txt(ui, format!("{}: {}", cutter_name(t), span(t.run)), 12.5, W::Semi, if t.due() >= Due::Soon { color(t.due()) } else { TEXT });
                    let mut s = format!("{}: {} · {}", tx.t("upk.jobs"), t.jobs, tx.tv("upk.sinceDay", &[("d", day_text(&tx.lang, t.since))]));
                    if t.last > 0.0 {
                        s.push_str(&format!(" · {}", tx.tv("upk.before1", &[("t", span(t.last))])));
                    }
                    txt(ui, s, 11.0, W::Regular, MUTED);
                },
                330.0,
                |ui| {
                    if crate::pagelook::button(ui, "✕", false, false, true).on_hover_text(tx.t("upk.remove")).clicked() {
                        *act = Act::Forget(k.clone());
                    }
                    if crate::pagelook::button(ui, &tx.t("upk.renew"), t.due() == Due::Now, false, true).on_hover_text(tx.t("upk.renewTip")).clicked() {
                        *act = Act::Renew(k.clone());
                    }
                    ui.add_space(6.0);
                    txt(ui, "h", 11.5, W::Regular, MUTED);
                    changed = field(ui, &mut limit, 1e5, &tx.t("upk.limitTip"));
                    txt(ui, tx.t("upk.limit"), 11.5, W::Regular, MUTED);
                },
            );
            t.limit = limit;
            self.dirty |= changed;
        }
    }

    fn jobs(&self, ui: &mut egui::Ui, tx: &Texts) {
        if self.book.jobs.is_empty() {
            crate::pagelook::empty_box(ui, &tx.t("upk.noJobs"));
            return;
        }
        let many = self.book.machines.len() > 1;
        let w = ui.available_width();
        // Datum, Name, Maschine, Dauer, Ergebnis
        let cols = [150.0, w - 150.0 - 100.0 - 130.0 - if many { 180.0 } else { 0.0 } - 16.0, if many { 180.0 } else { 0.0 }, 100.0, 130.0];
        for (i, j) in self.book.jobs.iter().rev().enumerate() {
            let (rect, _) = ui.allocate_exact_size(vec2(w, 26.0), egui::Sense::hover());
            if i % 2 == 0 {
                ui.painter().rect_filled(rect, 5, BG_INPUT);
            }
            let (end, col) = match j.end {
                End::Done => ("upk.end.done", SUCCESS),
                End::Stopped => ("upk.end.stopped", WARNING),
                End::Lost => ("upk.end.lost", DANGER),
            };
            let machine = self.book.machines.get(&j.machine).map(|m| m.name.clone()).unwrap_or_default();
            let cells = [(crate::startpage::local_date(&tx.lang, j.start), MUTED), (j.name.clone(), TEXT), (machine, MUTED), (span(j.run), TEXT), (tx.t(end), col)];
            let mut x = rect.min.x + 8.0;
            for ((t, c), cw) in cells.into_iter().zip(cols) {
                if cw > 0.0 {
                    let r = egui::Rect::from_min_size(egui::pos2(x, rect.min.y), vec2(cw - 10.0, rect.height()));
                    let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    txt(&mut u, t, 11.5, W::Regular, c);
                }
                x += cw;
            }
        }
    }

    fn ui(&mut self, ctx: &egui::Context, tx: &Texts, day: i64) -> Act {
        let (mut act, mut open) = (Act::None, true);
        let screen = crate::theme::room(ctx);
        let (w, h) = ((screen.width() - 48.0).clamp(560.0, 900.0), (screen.height() - 130.0).clamp(320.0, 720.0));
        theme::window(tx.t("upk.title")).id(egui::Id::unique("upkeep-win")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(w);
            let top = ui.cursor().min.y;
            self.head(ui, tx, &mut act);
            ui.add_space(10.0);
            let due = |n: usize| if n > 0 { format!(" ({n})") } else { String::new() };
            let tasks = self.book.due_tasks(&self.key, day).len();
            let cut = self.book.tools.values().filter(|t| t.due() == Due::Now).count();
            let names = [tx.t("upk.tab.tasks") + &due(tasks), tx.t("upk.tab.cutters") + &due(cut), tx.t("upk.tab.jobs")];
            let items: Vec<(String, bool)> = names.into_iter().enumerate().map(|(i, n)| (n, i == self.tab)).collect();
            if let Some(i) = crate::pagelook::segmented(ui, &items) {
                self.tab = i;
            }
            ui.add_space(10.0);
            let note = 40.0;
            let room = (h - (ui.cursor().min.y - top) - 50.0 - if self.tab == 0 { note } else { 0.0 }).max(120.0);
            egui::ScrollArea::vertical().id_salt(("upk", self.tab)).max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(ui, |ui| match self.tab {
                0 => self.tasks(ui, tx, day),
                1 => self.cutters(ui, tx, &mut act),
                _ => self.jobs(ui, tx),
            });
            if self.tab == 0 {
                ui.add_space(6.0);
                crate::pagelook::bar_note(ui, crate::pagelook::Note::Warn, &tx.t("upk.safe"));
            }
            let room = self.book.machines.get(&self.key).is_some_and(|m| m.tasks.len() < upkeep::MOST_TASKS);
            let more = self.book.machines.get(&self.key).is_some_and(|m| upkeep::proposals(&m.mode).iter().any(|p| !m.tasks.iter().any(|t| t.id == p.0)));
            let empty = self.book.machines.get(&self.key).is_some_and(|m| m.tasks.is_empty());
            let (mut own, tab, undo) = (false, self.tab, self.undo.is_some());
            let jobs = !self.book.jobs.is_empty();
            let (close, _) = crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |ui| {
                if tab == 0 {
                    if crate::pagelook::button(ui, &tx.t("upk.propose"), empty, false, more && room).on_hover_text(tx.t("upk.proposeTip")).clicked() {
                        act = Act::Propose;
                    }
                    own = crate::pagelook::button(ui, &tx.t("upk.own"), false, false, room).clicked();
                }
                if tab == 2 && crate::pagelook::button(ui, &tx.t("upk.clear"), false, false, jobs).clicked() {
                    act = Act::ClearJobs;
                }
                if undo && crate::pagelook::button(ui, &tx.t("upk.undo"), false, false, true).clicked() {
                    act = Act::Undo;
                }
            });
            if own {
                self.undo = self.tasks_undo();
                if let Some(m) = self.book.machines.get_mut(&self.key) {
                    m.tasks.push(Task { hours: 50.0, at: m.run, day, ..Task::default() });
                    self.dirty = true;
                }
            }
            if close {
                act = Act::Close;
            }
        });
        if !open || (act == Act::None && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

/// Kasten in der Start-Checkliste. true = „Ansehen“ geklickt
pub fn start_row(ui: &mut egui::Ui, due: &[String], tx: &Texts) -> bool {
    let mut view = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(tx.t("upk.startDue")).strong().color(WARNING));
        for d in due {
            ui.add(egui::Label::new(RichText::new(format!("• {d}")).color(TEXT)).wrap());
        }
        view = ui.button(tx.t("jc.view")).clicked();
    });
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-upkeep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_never_overwritten() {
        let d = dir("file");
        let p = d.join("upkeep.json");
        let w = Who { key: "mill|".into(), name: "M".into(), mode: "mill".into() };
        change_at(&p, |b| b.machine(&w, 3).run = 60.0).unwrap();
        assert_eq!(load_from(&p).machines["mill|"].run, 60.0);
        assert!(!p.with_extension("json.tmp").exists());
        for broken in [&b"{\"format\":"[..], &[0xff, 0xfe, 0][..]] {
            std::fs::write(&p, broken).unwrap();
            assert_eq!(load_from(&p), Book::default());
            change_at(&p, |b| b.machine(&w, 3).run += 5.0).unwrap();
            assert_eq!(load_from(&p).machines["mill|"].run, 5.0);
            let kept: Vec<PathBuf> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()).filter(|q| q.to_string_lossy().contains("damaged")).collect();
            assert_eq!(kept.len(), 1);
            assert_eq!(std::fs::read(&kept[0]).unwrap(), broken);
            std::fs::remove_file(&kept[0]).unwrap();
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cutters_are_found_in_programs_of_every_language() {
        let lib = [serde_json::json!({ "id": "t3", "name": "3 mm Schaftfräser", "diameter": 3.0 }), serde_json::json!({ "id": "t6", "name": "6 mm", "diameter": 6.35 })];
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            let c = |k: &str, i: &str, n: &str, d: &str| format!("({})", crate::jobtext::ascii(&tx.tv(k, &[("i", i.into()), ("name", n.into()), ("d", d.into())])));
            let lines = [
                "G21".into(),
                c("gc.toolListItem", "1", "3 mm Schaftfräser", "3.0"),
                c("gc.tool", "1", "3 mm Schaftfräser", "3.0"),
                "G1 X5 (cut)".into(),
                format!("M0 {}", c("gc.toolChange", "2", "Fremder", "8.0")),
                c("gc.tool", "2", "Fremder", "8.0"),
                format!("T2 M6 {}", c("gc.toolLoad", "3", "6 mm", "6.4")),
            ];
            // reine Kommentar-Zeilen kommen nicht in den Auftrag, zählen aber: Der erste Fräser steht nur dort
            let text = lines.join("\n");
            let t = tools_of(&tool_notes(&text), &lib);
            assert_eq!(t.iter().map(|t| (t.from, t.key.as_str())).collect::<Vec<_>>(), [(1, "t3"), (2, "|Fremder|8"), (3, "t6")], "{l}");
            assert_eq!(crate::run::job_lines(&text).len(), 4, "{l}");
            assert_eq!(t[0].name, "3 mm Schaftfräser");
        }
    }

    #[test]
    fn names_times_and_days() {
        for (s, t) in [(0.0, "0 min"), (20.0, "< 1 min"), (61.0, "1 min"), (3600.0, "1 h 00 min"), (45300.0, "12 h 35 min"), (3.6e6, "1000 h"), (-5.0, "0 min")] {
            assert_eq!(span(s), t);
        }
        for (l, d) in [("de", "23.12.2026"), ("en", "Dec 23, 2026"), ("zh", "2026年12月23日"), ("fr", "23 déc. 2026"), ("pl", "23 gru 2026")] {
            assert_eq!(day_text(l, 20810), d);
        }
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for mode in ["mill", "laser", "plasma", "lathe", "plotter"] {
                assert!(tx.has_key(&format!("mode.{mode}")), "{l} {mode}");
                for (id, ..) in upkeep::proposals(mode) {
                    assert!(tx.has_key(&format!("upk.t.{id}")), "{l} {id}");
                }
            }
        }
        let tx = Texts::new("de");
        assert_eq!(who(&tx, "mill", None), Who { key: "mill|".into(), name: tx.t("mode.mill"), mode: "mill".into() });
        let own = who(&tx, "laser", Some(&serde_json::json!({ "id": "", "name": "Eigenbau" })));
        assert_eq!((own.key.as_str(), own.name.as_str()), ("laser||Eigenbau", "Eigenbau"));
    }

    #[test]
    fn undo_keeps_what_was_counted_meanwhile() {
        let mut b = Book::default();
        let old = Cutter { run: 100.0, jobs: 3, limit: 2.0, ..Cutter::default() };
        b.tools.insert("t".into(), Cutter { run: 7.0, jobs: 1, last: 100.0, ..Cutter::default() });
        Undo::Cutter("t".into(), old.clone()).back(&mut b);
        assert_eq!(b.tools["t"], Cutter { run: 107.0, jobs: 4, ..old });
        b.jobs = vec![Job { name: "new".into(), ..Job::default() }];
        Undo::Jobs(vec![Job { name: "old".into(), ..Job::default() }]).back(&mut b);
        assert_eq!(b.jobs.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(), ["old", "new"]);
    }

    /// Der Auftrag endet, nachdem die Meldungen abgeholt sind und bevor gezählt wird: die Steuerung hat ihn schon nicht mehr,
    /// „fertig“ kommt erst beim nächsten Bild. Er ist trotzdem fertig und nicht abgebrochen
    #[test]
    fn a_job_that_ends_between_two_messages_is_done() {
        let mut t = crate::slots::tests::app();
        let _board = t.connect("upkeep-b");
        // die Pause hält ihn an, bis der Test so weit ist – auch auf einem langsamen Rechner
        t.app.link.start_job(["G21 G90", "G1 X2 F600", "M0 (flip the part)", "G1 X0"].map(String::from).to_vec()).unwrap();
        t.until("pause", |a| a.link.job.as_ref().is_some_and(|j| j.paused));
        assert!(t.app.upkeep.meters.values().any(Meter::busy));
        t.app.link.resume().unwrap();
        let t0 = Instant::now();
        while t.app.link.has_job() {
            assert!(t0.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        t.app.upkeep_tick();
        t.until("done", |a| a.link.finished == 1 && !a.upkeep.meters.values().any(Meter::busy));
        let last = load().jobs.pop().unwrap();
        assert_eq!(last.end, End::Done, "{last:?}");
    }

    /// der ganze Weg mit einem Schein-Board: starten, Pause, fertig – und Abbruch
    #[test]
    fn a_real_run_is_counted() {
        let mut t = crate::slots::tests::app();
        let board = t.connect("upkeep-a");
        t.job("(upk)\nG21 G90\nG1 X2 F600\nG1 X0\n");
        t.until("done", |a| a.link.finished == 1 && !a.upkeep.meters.values().any(Meter::busy));
        let key = t.app.upkeep_who().key;
        let name = t.app.runner.job.as_ref().map(|j| j.name.clone()).unwrap_or_default();
        let _ = (board, name);
        let b = load();
        assert!(b.machines[&key].jobs >= 1);
        assert!(b.jobs.iter().any(|j| j.end == End::Done && j.machine == key), "{:?}", b.jobs);

        // fällige Wartung: steht in der Liste vor dem Start, hält ihn aber nicht auf
        let texts = |t: &mut crate::slots::tests::T| {
            let (app, ctx) = (&mut t.app, t.ctx.clone());
            let out = t.ctx.run_ui(Default::default(), |_| {
                app.machine_tick(&ctx);
                app.run_frame(&ctx);
            });
            let mut s = String::new();
            for c in &out.shapes {
                if let egui::Shape::Text(x) = &c.shape {
                    s.push_str(x.galley.text());
                    s.push('\n');
                }
            }
            s
        };
        let title = t.app.tx.t("upk.startDue");
        for due in [false, true] {
            change_at(&file().unwrap(), |b| {
                let m = b.machines.get_mut(&key).unwrap();
                m.tasks = vec![Task { name: "Oil the {rails}".into(), hours: if due { 1e-7 } else { 1.0 }, day: today(), ..Task::default() }];
            })
            .unwrap();
            let runs = t.app.runner.runs;
            t.app.start_click();
            let t0 = Instant::now();
            let mut shown = String::new();
            while !shown.contains(&t.app.tx.t("scl.title.mill")) {
                assert!(t0.elapsed().as_secs() < 20, "{:?}", t.app.st.log);
                shown = texts(&mut t);
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
            assert_eq!((shown.contains(&title), shown.contains("Oil the {rails}")), (due, due), "{shown}");
            let Some(crate::run::Pending { phase: crate::run::Phase::Checklist { ticks, .. }, .. }) = t.app.runner.pending.as_mut() else { panic!() };
            ticks.fill(true);
            t.app.runner.confirm(&mut t.app.link, "", &t.app.tx);
            assert_eq!(t.app.runner.runs, runs + 1, "{:?}", t.app.st.log);
            let done = t.app.link.finished + 1;
            t.until("next done", |a| a.link.finished == done && !a.upkeep.meters.values().any(Meter::busy));
        }
        assert_eq!(load().machines[&key].jobs, b.machines[&key].jobs + 2);
    }
}
