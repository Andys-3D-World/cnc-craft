//! PROJEKT NICHT VERLIEREN wie src-ui/projsafe.rs (Ablauf) und impmgr.rs (save_project, guard_unsaved, load_project_text):
//!  - Fenstertitel zeigt „● “ vor dem Namen, solange es ungespeicherte Änderungen gibt
//!  - Fenster schließen (roter Knopf, ⌘W, ⌘Q, Alt+F4) und anderes Projekt öffnen: bei Änderungen fragen „Speichern / Nicht
//!    speichern / Abbrechen“. Das Schließen selbst bleibt der normale Weg von eframe: `on_exit` hält danach die Maschine an
//!  - Automatische Sicherung alle 90 s (nur wenn sich seitdem etwas geändert hat) – in den Ordner des Probestücks (neben
//!    trial-settings.json), nie in den der App. Beim Speichern/Schließen wird sie gelöscht – liegt sie beim Start noch da,
//!    ist das Programm abgestürzt → „Projekt wiederherstellen?“
//! Geändert heißt: der Inhalt (alle Betten und was sonst in der Datei steht) ist ein anderer als beim letzten Speichern oder
//! Öffnen – verglichen wird eine Prüfsumme, so ist nach „Rückgängig“ bis zum gespeicherten Stand auch nichts mehr offen.
use crate::project::{LoadError, Project, RECOVERY_PATH};
use crate::settings::Settings;
use crate::theme::{self, Btn, Slot, MUTED, TEXT, W};
use crate::{store, App};
use eframe::egui::{self, vec2, Key, RichText, ViewportCommand};
use serde_json::{json, Value};
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const AUTOSAVE: Duration = Duration::from_secs(90);
/// wie store.rs: größer ist keine Sicherung – und kein Projekt, das hier geöffnet wird
pub(crate) const MAX_PROJECT: u64 = 512 * 1024 * 1024;

/// Was nach der Frage weitergeht
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Close,
    Open(PathBuf),
    /// neues, leeres Projekt
    New,
    /// Beispielprojekt (examples.rs)
    Example(&'static str),
}

pub struct Safe {
    /// Prüfsumme beim letzten Speichern/Öffnen; None = noch nie (Start) oder wiederhergestellt (gilt immer als geändert)
    base: Option<u64>,
    started: bool,
    /// erstes Bild war schon da (dort wird nach einer Sicherung gesehen – vorher darf sie niemand löschen)
    first_done: bool,
    /// Stand der letzten Messung für Titel und Sicherung
    dirty: bool,
    sum: u64,
    /// nächste Messung frühestens (große Projekte seltener)
    next_check: Instant,
    /// Stand der letzten automatischen Sicherung
    auto_sum: Option<u64>,
    last_auto: Instant,
    writing: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// offene Frage „Änderungen speichern?“
    ask: Option<Next>,
    /// Antwort war da: das Fenster darf zu
    close_ok: bool,
    /// Frage „Projekt wiederherstellen?“ beim Start: Text und Zeitpunkt
    recover: Option<(String, u64)>,
    /// vorgeschlagener Pfad (aus der Sicherung), bis gespeichert ist
    suggested: Option<PathBuf>,
    /// Meldungen zur zuletzt gelesenen LightBurn-Datei; gezeigt werden sie erst, wenn sie wirklich geöffnet ist
    notes: Vec<String>,
}

impl Default for Safe {
    fn default() -> Self {
        let now = Instant::now();
        Safe {
            base: None,
            started: false,
            first_done: false,
            dirty: false,
            sum: 0,
            next_check: now,
            auto_sum: None,
            last_auto: now,
            writing: None,
            ask: None,
            close_ok: false,
            recover: None,
            suggested: None,
            notes: Vec::new(),
        }
    }
}

// ------------------------------------------------------------------ Prüfsumme

fn mix(v: &Value, h: &mut impl Hasher) {
    match v {
        Value::Null => 0u8.hash(h),
        Value::Bool(b) => (1u8, b).hash(h),
        // 5 und 5.0 sind derselbe Wert
        Value::Number(n) => (2u8, n.as_f64().unwrap_or(0.0).to_bits()).hash(h),
        Value::String(s) => (3u8, s).hash(h),
        Value::Array(a) => {
            (4u8, a.len()).hash(h);
            a.iter().for_each(|x| mix(x, h));
        }
        Value::Object(o) => {
            (5u8, o.len()).hash(h);
            for (k, x) in o {
                k.hash(h);
                mix(x, h);
            }
        }
    }
}

/// Felder der Datei, die sich ohne Zutun ändern (Bibliothek, Maschine, gezeigtes Bett, Zeitpunkt) – zählen nicht als Änderung
const NOT_COUNTED: [&str; 10] = ["shapes", "saved", "bed", "machineMode", "activeBed", "tools", "laserLayers", "plasmaCuts", "lathe", "__nativeListsTaken"];

/// Prüfsumme des Inhalts; eine einfache Bett-Liste mit nur einem Bett ohne Namen zählt wie keine
pub fn checksum(p: &Project) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.beds.len().hash(&mut h);
    for i in 0..p.beds.len() {
        // in der Reihenfolge der Datei: Vorder-/Rückseite anschauen ist keine Änderung
        let l = p.file_order(i);
        l.len().hash(&mut h);
        l.iter().for_each(|s| mix(s, &mut h));
        p.machine_mode(i).hash(&mut h);
        for (k, v) in p.bed_entry(i).and_then(Value::as_object).into_iter().flatten() {
            let plain = v == &Value::Bool(false) || v.as_str() == Some("") || v.is_null();
            if !plain && !k.starts_with("__native") && k != "n" && k != "mode" {
                k.hash(&mut h);
                mix(v, &mut h);
            }
        }
    }
    for (k, v) in &p.data {
        if k != "beds" && !NOT_COUNTED.contains(&k.as_str()) {
            k.hash(&mut h);
            mix(v, &mut h);
        }
    }
    h.finish()
}

/// Prüfsumme mit dem, was nur in den Einstellungen steht und trotzdem in die Datei kommt: Werte der Drehbank, wenn ein Bett
/// eine ist
pub fn file_sum(p: &Project, st: &Settings) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    checksum(p).hash(&mut h);
    if let Some(l) = crate::projlib::lathe_part(p, st) {
        // noch einmal aufgeräumt: so sind Vorgaben, die nie gespeichert wurden, und dieselben Werte aus der Datei gleich
        mix(&crate::gcode::js_roundtrip(crate::latheset::clean(&l)), &mut h);
    }
    h.finish()
}

/// Fenstertitel (update_title): „● name – CNC Craft x.y.z“, ohne Namen und ohne Änderung nur der Grundtitel
pub fn title(base: &str, name: Option<&str>, dirty: bool, untitled: &str) -> String {
    let name = name.filter(|n| !n.is_empty());
    if name.is_none() && !dirty {
        return base.to_string();
    }
    format!("{}{} – {base}", if dirty { "● " } else { "" }, name.unwrap_or(untitled))
}

// ------------------------------------------------------------------ Schreiben

/// Datei schreiben, ohne die alte zu gefährden: Nebendatei im selben Ordner, auf die Platte, dann umbenennen. Ein Verweis
/// (Symlink) bleibt einer. Darf im Ordner keine neue Datei entstehen, wird die vorhandene direkt beschrieben.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let err = |e: std::io::Error| e.to_string();
    let name = target.file_name().ok_or("no file name")?.to_string_lossy().to_string();
    let tmp = target.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // Rest eines Absturzes mit derselben Nummer
            std::fs::remove_file(&tmp).map_err(err)?;
            std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(err)?
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && target.is_file() => return std::fs::write(&target, data).map_err(err),
        Err(e) => return Err(err(e)),
    };
    let done = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    let done = done.and_then(|_| {
        if let Ok(m) = std::fs::metadata(&target) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        std::fs::rename(&tmp, &target)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map_err(err)
}

/// Text der automatischen Sicherung: das Projekt, dazu der Pfad (recoveryPath)
pub fn recovery_text(project: &str, path: Option<&Path>) -> String {
    let Ok(Value::Object(mut o)) = serde_json::from_str::<Value>(project) else { return String::new() };
    o.insert(RECOVERY_PATH.into(), path.and_then(Path::to_str).map_or(Value::Null, |p| json!(p)));
    Value::Object(o).to_string()
}

/// Projekt und vorgeschlagener Pfad aus einer Sicherung. Der Pfad ist nur ein Vorschlag für den Speichern-Dialog
pub fn read_recovered(text: &str) -> Result<(Project, Option<PathBuf>), LoadError> {
    let p = Project::parse(text)?;
    let path = serde_json::from_str::<Value>(text).ok().and_then(|v| v[RECOVERY_PATH].as_str().map(String::from)).filter(|s| crate::startpage::valid_path(s)).map(PathBuf::from);
    Ok((p, path))
}

fn leaf(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

// ------------------------------------------------------------------ Mehrere Fenster

const PLACES: usize = 8;

/// Ordner der Sicherung dieses Programms; die Sperre geht mit ihm auf, auch bei einem Absturz
struct Place {
    dir: PathBuf,
    _lock: Option<std::fs::File>,
}

fn lock_in(dir: &Path) -> Option<std::fs::File> {
    let f = std::fs::File::options().create(true).truncate(false).write(true).open(dir.join("recovery.lock")).ok()?;
    f.try_lock().ok().map(|_| f)
}

/// Das erste Programm nimmt den Ordner selbst, jedes weitere einen Unterordner. Liegt im Ordner keine Sicherung, holt das erste
/// die eines abgestürzten weiteren Fensters dorthin
fn place(base: &Path) -> Place {
    let _ = std::fs::create_dir_all(base);
    let more = |n: usize| base.join(format!("window-{n}"));
    if let Some(l) = lock_in(base) {
        for d in (2..=PLACES).map(more).filter(|d| d.join(store::RECOVERY_FILE).is_file()) {
            if base.join(store::RECOVERY_FILE).exists() {
                break;
            }
            if let Some(_free) = lock_in(&d) {
                let _ = std::fs::rename(d.join(store::RECOVERY_FILE), base.join(store::RECOVERY_FILE));
            }
        }
        return Place { dir: base.to_path_buf(), _lock: Some(l) };
    }
    for d in (2..=PLACES).map(more) {
        // liegt dort eine alte Sicherung, bleibt sie für das nächste erste Programm
        if std::fs::create_dir_all(&d).is_ok() && !d.join(store::RECOVERY_FILE).exists() {
            if let Some(l) = lock_in(&d) {
                return Place { dir: d, _lock: Some(l) };
            }
        }
    }
    // Sperren gehen hier nicht (manche Netzlaufwerke): wie früher
    Place { dir: base.to_path_buf(), _lock: None }
}

// ------------------------------------------------------------------ Ablauf

impl App {
    /// Ordner der eigenen Sicherung (nie der Datenordner der App). Läuft das Programm zweimal, hat jedes Fenster seine eigene
    fn safe_dir() -> Option<PathBuf> {
        static OWN: std::sync::OnceLock<Option<Place>> = std::sync::OnceLock::new();
        OWN.get_or_init(|| crate::userfonts::base().map(|b| place(&b))).as_ref().map(|p| p.dir.clone())
    }
    pub(crate) fn safe_off(&self) -> bool {
        self.bench.is_some() || std::env::var_os("CNC_NATIVE_BENCH").is_some() || ["CNC_NATIVE_SHOT", "CNC_NATIVE_FRAMES"].iter().any(|k| std::env::var_os(k).is_some())
    }

    /// jetzt genau nachsehen (vor Entscheidungen)
    pub(crate) fn dirty_now(&mut self) -> bool {
        self.safe.sum = file_sum(&self.project, &Settings::load());
        self.safe.dirty = self.safe.started && self.safe.base != Some(self.safe.sum);
        self.safe.dirty
    }
    /// gespeichert oder frisch geöffnet
    fn mark_clean(&mut self) {
        self.safe.sum = file_sum(&self.project, &Settings::load());
        self.safe.base = Some(self.safe.sum);
        self.safe.dirty = false;
    }
    /// laufendes Schreiben abwarten, dann die Sicherung löschen (sonst käme sie danach wieder)
    fn clear_backup(&mut self) {
        if let Some(rx) = self.safe.writing.take() {
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
        self.safe.auto_sum = None;
        if let Some(d) = Self::safe_dir() {
            store::clear_recovery(&d);
        }
    }

    /// Name für den Fenstertitel (imp_project_name): gespeicherter oder vorgeschlagener Pfad
    pub(crate) fn safe_title(&self) -> String {
        let name = self.path.as_deref().or(self.safe.suggested.as_deref()).map(leaf);
        title(&self.st.base_title, name.as_deref(), self.safe.dirty, &self.tx.t("proj.untitled"))
    }

    /// erstes Bild vorbei (vorher gilt noch nichts als geändert)?
    pub(crate) fn safe_ready(&self) -> bool {
        self.safe.first_done || self.safe_off()
    }

    /// wird gerade gefragt? (dann ruhen die Tasten der Zeichenfläche und die Startseite)
    pub(crate) fn safe_asking(&self) -> bool {
        self.safe.ask.is_some() || self.safe.recover.is_some()
    }

    /// Speichern; `as_new` oder noch kein Name: erst der Dialog. false = abgebrochen oder Fehler
    pub(crate) fn save_project(&mut self, as_new: bool) -> bool {
        let path = match self.path.clone().filter(|_| !as_new) {
            Some(p) => p,
            None => {
                let known = self.path.clone().or_else(|| self.safe.suggested.clone());
                let name = known.as_deref().map(leaf).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{}.cncc", self.tx.t("proj.defaultName")));
                let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.t("proj.saveTitle")).add_filter(self.tx.t("imp.fProject"), &["cncc"]).set_file_name(&name);
                if let Some(dir) = known.as_deref().and_then(Path::parent).filter(|d| d.is_dir()) {
                    d = d.set_directory(dir);
                }
                // genau den gewählten Pfad nehmen (keine Endung anhängen)
                let Some(p) = d.save_file() else { return false };
                p
            }
        };
        self.save_to(path).is_ok()
    }

    /// Projekt in genau diese Datei schreiben, sie ist danach die Datei des Projekts
    pub(crate) fn save_to(&mut self, path: PathBuf) -> Result<(), String> {
        match write_atomic(&path, self.project_text().as_bytes()) {
            Ok(()) => {
                self.recent_note(&path);
                self.log(self.tx.tv("proj.saved", &[("p", path.display().to_string())]));
                self.path = Some(path);
                self.safe.suggested = None;
                self.mark_clean();
                self.clear_backup();
                Ok(())
            }
            Err(e) => {
                self.log(self.tx.tv("proj.saveError", &[("e", e.clone())]));
                Err(e)
            }
        }
    }

    /// Projekt öffnen: lesen und prüfen, bei ungespeicherten Änderungen erst fragen (load_project_text)
    pub(crate) fn open_path(&mut self, p: PathBuf) {
        // aus LightBurn: erst im Hintergrund lesen, dann kommt der Aufruf noch einmal
        if crate::lbrnopen::is_file(&leaf(&p)) && !self.lbrn.is_ready(&p) {
            return self.lbrn_start(p, crate::lbrnopen::Goal::Open);
        }
        if let Some(pr) = self.read_project(&p) {
            if self.dirty_now() {
                if crate::lbrnopen::is_file(&leaf(&p)) {
                    let notes = std::mem::take(&mut self.safe.notes);
                    self.lbrn.put(p.clone(), pr, notes);
                }
                self.safe.ask = Some(Next::Open(p));
            } else {
                self.take_project(pr, p);
            }
        }
    }
    /// Neues Projekt: leere Zeichnung mit der Bettgröße von jetzt; bei ungespeicherten Änderungen erst fragen
    pub(crate) fn new_project(&mut self) {
        if self.dirty_now() {
            self.safe.ask = Some(Next::New);
        } else {
            self.take_new();
        }
    }
    fn take_new(&mut self) {
        let [w, h] = self.project.bed;
        let mut pr = Project::empty();
        pr.bed = [w, h];
        pr.data.insert("bed".into(), json!({ "w": w, "h": h }));
        self.set_project(pr);
        self.path = None;
        self.safe.suggested = None;
        self.mark_clean();
        self.safe.started = true;
        if self.safe.first_done && self.safe.recover.is_none() {
            self.clear_backup();
        }
        self.a2.start.open = false;
        self.log(self.tx.t("proj.newDone"));
    }
    /// Beispiel öffnen: eine neue Zeichnung ohne Datei; bei ungespeicherten Änderungen erst fragen
    pub(crate) fn open_example(&mut self, id: &'static str) {
        if self.dirty_now() {
            self.safe.ask = Some(Next::Example(id));
        } else {
            self.take_example(id);
        }
    }
    fn take_example(&mut self, id: &'static str) {
        let libs = crate::libdata::Libs::load(&Settings::load(), &self.tx);
        let Some(pr) = crate::examples::project(id, &self.tx, &libs, self.project.bed, &mut self.seed) else { return };
        self.set_project(pr);
        let name = self.tx.t(&format!("ex.{id}.name"));
        self.path = None;
        self.safe.suggested = Some(PathBuf::from(format!("{name}.cncc")));
        self.mark_clean();
        self.safe.started = true;
        if self.safe.first_done && self.safe.recover.is_none() {
            self.clear_backup();
        }
        self.a2.start.open = false;
        self.log(self.tx.tv("ex.opened", &[("name", name)]));
        self.log(self.tx.t(&format!("ex.{id}.how")));
        self.log(self.tx.t("ex.note"));
    }
    pub(crate) fn open_dialog(&mut self) {
        if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("proj.openTitle")).add_filter(self.tx.t("lb.projects"), &["cncc", "lbrn2", "lbrn"]).pick_file() {
            self.open_path(p);
        }
    }
    /// Meldungen aus read_project zeigen (nach dem Öffnen oder Einfügen)
    pub(crate) fn read_notes(&mut self) {
        for l in self.take_notes() {
            self.log(l);
        }
    }
    pub(crate) fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.safe.notes)
    }
    pub(crate) fn read_project(&mut self, p: &Path) -> Option<Project> {
        self.safe.notes.clear();
        if let Some((pr, notes)) = self.lbrn.take(p) {
            self.safe.notes = notes;
            return Some(pr);
        }
        let r = match std::fs::metadata(p) {
            Ok(m) if m.len() > MAX_PROJECT => Err(self.tx.t("svg.errTooBig")),
            Ok(_) => std::fs::read_to_string(p).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let r = r.and_then(|t| {
            Project::parse(&t).map_err(|e| {
                self.tx.t(match e {
                    LoadError::Broken => "proj.errBroken",
                    LoadError::Invalid => "proj.errInvalid",
                })
            })
        });
        match r {
            Ok(pr) => Some(pr),
            Err(e) => {
                self.log(self.tx.tv("proj.openError", &[("e", e)]));
                None
            }
        }
    }
    fn take_project(&mut self, pr: Project, p: PathBuf) {
        self.set_project(pr);
        if crate::lbrnopen::is_file(&leaf(&p)) {
            // fremde Datei: nie überschreiben, beim Speichern daneben eine .cncc vorschlagen
            self.path = None;
            self.safe.suggested = Some(p.with_extension("cncc"));
            self.read_notes();
        } else {
            self.recent_note(&p);
            self.opened_note(leaf(&p));
            self.path = Some(p);
            self.safe.suggested = None;
        }
        self.mark_clean();
        self.safe.started = true;
        if self.safe.first_done && self.safe.recover.is_none() {
            self.clear_backup();
        }
    }
    fn set_project(&mut self, pr: Project) {
        self.project = pr;
        // gehört zum alten Projekt und darf nicht ins neue geschrieben werden
        self.iw.mix = None;
        crate::linked::clean_project(&mut self.project);
        // in einem anderen Programm geänderte Maße: Formeln, die nicht mehr passen, lösen (livevars.rs)
        let vars = crate::livevars::Vars::of(&self.project);
        for b in self.project.beds.iter_mut() {
            crate::livevars::release(b, &vars);
        }
        self.lists_open();
        self.ed.reset();
        self.refresh(true);
    }
    fn opened_note(&mut self, name: String) {
        let n: usize = self.project.beds.iter().map(Vec::len).sum();
        self.log(self.tx.tv("proj.opened", &[("name", name), ("n", n.to_string())]));
    }

    /// Anfang eines Bildes: Schließen-Wunsch, Änderungen, automatische Sicherung
    pub(crate) fn safe_frame(&mut self, ctx: &egui::Context) {
        if self.safe_off() {
            return;
        }
        if !self.safe.first_done {
            // erstes Bild: was der Start eingestellt hat, ist keine Änderung. Liegt eine Sicherung da: fragen
            self.safe.first_done = true;
            self.safe.started = true;
            self.mark_clean();
            self.safe.recover = Self::safe_dir().and_then(|d| store::read_recovery(&d));
            if let Some(p) = crate::natstore::damaged() {
                self.log(self.tx.tv("nat.lib.damaged", &[("p", p.display().to_string())]));
            }
            quit_item_closes_the_window();
        }
        // arbeitet noch eine Maschine, kommt zuerst deren Frage (quit_check in slots.rs); danach wird erneut geschlossen
        if ctx.input(|i| i.viewport().close_requested()) && !self.safe.close_ok && !self.slots.asking_to_quit() {
            if self.dirty_now() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.safe.ask = Some(Next::Close);
            } else if self.safe.recover.is_none() {
                self.clear_backup();
            }
            // Frage nach der Wiederherstellung noch offen: die Sicherung bleibt für den nächsten Start
        }
        let now = Instant::now();
        if now >= self.safe.next_check && !ctx.input(|i| i.pointer.any_down()) {
            self.dirty_now();
            // große Projekte (Bilder) seltener: höchstens zwei Hundertstel der Zeit fürs Nachsehen
            self.safe.next_check = Instant::now() + Duration::from_secs(1).max(now.elapsed() * 50);
        }
        self.autosave(ctx);
    }

    /// Änderungen über den KI-Zugriff sichern, solange das Fenster verdeckt ist und `ui` ruht (mcp.rs). `look` = eben geändert;
    /// true = nichts mehr offen
    pub(crate) fn safe_hidden(&mut self, ctx: &egui::Context, look: bool) -> bool {
        if !self.safe.first_done || self.safe_off() {
            return true;
        }
        if look {
            self.dirty_now();
        }
        self.autosave(ctx);
        !self.safe.dirty || self.safe.recover.is_some() || (self.safe.writing.is_none() && self.safe.auto_sum == Some(self.safe.sum))
    }

    fn autosave(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.safe.writing {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                r => {
                    self.safe.writing = None;
                    if !matches!(r, Ok(Ok(()))) {
                        // nicht geschrieben: beim nächsten Mal wieder
                        self.safe.auto_sum = None;
                        eprintln!("[Recovery] {r:?}");
                    }
                }
            }
        }
        if !self.safe.dirty || self.safe.recover.is_some() {
            return;
        }
        let wait = AUTOSAVE.saturating_sub(self.safe.last_auto.elapsed());
        if !wait.is_zero() {
            // auch ohne Mausbewegung rechtzeitig wieder hier sein
            ctx.request_repaint_after(wait);
            return;
        }
        self.safe.last_auto = Instant::now();
        if self.safe.auto_sum == Some(self.safe.sum) {
            return;
        }
        let Some(dir) = Self::safe_dir() else { return };
        self.safe.auto_sum = Some(self.safe.sum);
        let (text, path) = (self.project_text(), self.path.clone().or_else(|| self.safe.suggested.clone()));
        let (tx, rx) = std::sync::mpsc::channel();
        self.safe.writing = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(store::write_recovery(&dir, &recovery_text(&text, path.as_deref())).map_err(|e| e.to_string()));
        });
    }

    /// Programmende: kam es ohne Frage (Abmelden, „Beenden“ im Dock), bleiben Änderungen als Sicherung liegen
    pub(crate) fn safe_on_exit(&mut self) {
        if self.safe_off() || self.safe.close_ok || !self.safe.started || self.safe.recover.is_some() || !self.dirty_now() {
            return;
        }
        if let Some(rx) = self.safe.writing.take() {
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
        if let Some(d) = Self::safe_dir() {
            let text = recovery_text(&self.project_text(), self.path.as_deref().or(self.safe.suggested.as_deref()));
            let _ = store::write_recovery(&d, &text);
        }
    }

    // -------------------------------------------------------------- Fragen

    pub(crate) fn safe_windows(&mut self, ctx: &egui::Context) {
        if let Some((_, secs)) = self.safe.recover.as_ref().filter(|_| self.safe.ask.is_none()) {
            let time = crate::startpage::local_date(&self.tx.lang, *secs);
            let (title, text) = (self.tx.t("recover.title"), self.tx.tv("recover.text", &[("time", time)]));
            let keys = [("recover.restore", Btn::Primary), ("recover.discard", Btn::Secondary)];
            // Escape entscheidet hier nichts: die Sicherung geht nur mit einem Klick verloren
            if let Some(i) = self.choice(ctx, "recover", &title, &text, &keys) {
                let (text, _) = self.safe.recover.take().unwrap_or_default();
                if i == 0 {
                    self.restore(&text);
                } else {
                    self.clear_backup();
                }
            }
            return;
        }
        let Some(next) = self.safe.ask.clone() else { return };
        let (title, text) = (self.tx.t("unsaved.title"), self.tx.t("unsaved.text"));
        let keys = [("unsaved.save", Btn::Primary), ("unsaved.discard", Btn::Danger), ("dlg.cancel", Btn::Secondary)];
        let mut a = self.choice(ctx, "unsaved", &title, &text, &keys);
        if a.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            a = Some(2);
        }
        let Some(a) = a else { return };
        self.safe.ask = None;
        // Speichern abgebrochen oder nicht gelungen: alles bleibt, wie es ist
        let go = match a {
            0 => self.save_project(false),
            1 => true,
            _ => false,
        };
        match next {
            Next::Close if go => {
                self.safe.recover = None;
                self.clear_backup();
                self.safe.close_ok = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Next::Close => {
                self.upd.close_cancelled();
                // das Ja zu den laufenden Maschinen galt nur für dieses Schließen
                self.slots.quit_cancelled();
            }
            Next::New if go => self.take_new(),
            Next::Example(id) if go => self.take_example(id),
            Next::Open(p) if go => {
                if let Some(pr) = self.read_project(&p) {
                    self.take_project(pr, p);
                }
            }
            Next::Open(_) => self.lbrn.forget(),
            _ => {}
        }
    }

    /// Kleines Fenster mit Text und Knöpfen; gibt die Nummer des gedrückten
    fn choice(&mut self, ctx: &egui::Context, id: &str, title: &str, text: &str, keys: &[(&str, Btn)]) -> Option<usize> {
        let mut out = None;
        egui::Modal::new(egui::Id::unique(("projsafe", id))).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(RichText::new(title).font(theme::font(12.0, W::Bold)).color(TEXT));
            ui.add_space(6.0);
            ui.label(RichText::new(text).font(theme::font(10.4, W::Regular)).color(MUTED));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                for (i, (key, look)) in keys.iter().enumerate() {
                    let t = self.tx.t(key);
                    let w = crate::shell::text_w(ui, &t, theme::font(10.14, W::Semi)) + 28.0;
                    if theme::text_button(ui, &mut self.icons, *look, Slot::Flow(vec2(w, 28.0)), None, &t, true).clicked() {
                        out = Some(i);
                    }
                }
            });
            // die Frage verdeckt die Job-Leiste: Stopp bleibt erreichbar
            if self.link.has_job() || self.plot.sending() {
                ui.add_space(8.0);
                let t = self.tx.t("rp.stop");
                let r = theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(110.0, 28.0)), Some("stop"), &t, true).on_hover_text(self.tx.t("rp.stopTip"));
                if crate::press::now(&r) {
                    self.stop_click(ui.ctx());
                }
            }
        });
        out
    }

    /// Sicherung zurückholen: ohne Pfad, gilt als geändert, der alte Pfad ist nur ein Vorschlag (restore_recovered)
    fn restore(&mut self, text: &str) {
        match read_recovered(text) {
            Ok((pr, path)) => {
                self.set_project(pr);
                self.path = None;
                self.opened_note(path.as_deref().map(leaf).filter(|n| !n.is_empty()).unwrap_or_else(|| self.tx.t("proj.recovered")));
                self.safe.suggested = path;
                self.safe.base = None;
                self.safe.dirty = true;
                self.a2.start.open = false;
                self.log(self.tx.t("recover.done"));
            }
            Err(e) => {
                let e = self.tx.t(if matches!(e, LoadError::Broken) { "proj.errBroken" } else { "proj.errInvalid" });
                self.log(self.tx.tv("proj.openError", &[("e", e)]));
            }
        }
    }
}

/// Mac: der Eintrag „Beenden“ (⌘Q) im Menü, das winit anlegt, beendet das Programm sofort (`terminate:`) – ohne Frage. Er
/// schließt jetzt das Fenster (`performClose:`), also derselbe Weg wie der rote Knopf; das Schließen beendet das Programm.
#[cfg(target_os = "macos")]
fn quit_item_closes_the_window() {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Sel};
    use objc2::{class, msg_send, sel};
    if objc2_foundation::NSThread::isMainThread_class() {
        // SAFETY: nur im Hauptfaden; alle Nachrichten gibt es in AppKit seit jeher mit genau diesen Typen, jedes Ergebnis
        // darf nil sein. `target` hält das Menü schwach, das Fenster lebt bis zum Programmende
        unsafe {
            let app: Option<Retained<AnyObject>> = msg_send![class!(NSApplication), sharedApplication];
            let Some(app) = app else { return };
            let menu: Option<Retained<AnyObject>> = msg_send![&app, mainMenu];
            let windows: Option<Retained<AnyObject>> = msg_send![&app, windows];
            let (Some(menu), Some(windows)) = (menu, windows) else { return };
            let window: Option<Retained<AnyObject>> = msg_send![&windows, firstObject];
            let Some(window) = window else { return };
            let tops: isize = msg_send![&menu, numberOfItems];
            for i in 0..tops {
                let top: Option<Retained<AnyObject>> = msg_send![&menu, itemAtIndex: i];
                let Some(top) = top else { continue };
                let sub: Option<Retained<AnyObject>> = msg_send![&top, submenu];
                let Some(sub) = sub else { continue };
                let n: isize = msg_send![&sub, numberOfItems];
                for k in 0..n {
                    let item: Option<Retained<AnyObject>> = msg_send![&sub, itemAtIndex: k];
                    let Some(item) = item else { continue };
                    let action: Option<Sel> = msg_send![&item, action];
                    if action == Some(sel!(terminate:)) {
                        let _: () = msg_send![&item, setTarget: &*window];
                        let _: () = msg_send![&item, setAction: sel!(performClose:)];
                    }
                }
            }
        }
    }
}
#[cfg(not(target_os = "macos"))]
fn quit_item_closes_the_window() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-projsafe-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    const P: &str = r#"{"format":"cnc-craft-project","version":1,"saved":"x","bed":{"w":300,"h":200},"shapes":[{"id":"a","type":"rect","x":0,"y":0,"w":10,"h":10},{"id":"b","type":"circle","x":5,"y":5,"w":3,"h":3}],"beds":[{"name":"","done":false,"n":1,"mode":"mill"},{"name":"","done":false,"n":1,"mode":"laser"}],"activeBed":0,"nodeGraph":{"n":1}}"#;

    /// Zweimal offen: jedes Programm hat seine eigene Sicherung; die eines abgestürzten zweiten findet das nächste erste
    #[test]
    fn two_programs_never_share_a_backup() {
        let d = std::env::temp_dir().join(format!("cnc-native-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let one = place(&d);
        let two = place(&d);
        let three = place(&d);
        assert_eq!(one.dir, d);
        assert_eq!((two.dir.clone(), three.dir.clone()), (d.join("window-2"), d.join("window-3")));
        store::write_recovery(&two.dir, "two").unwrap();
        // Fenster 2 arbeitet noch: seine Sicherung bleibt ihm
        drop(one);
        let again = place(&d);
        assert_eq!(again.dir, d);
        assert!(store::read_recovery(&d).is_none() && store::read_recovery(&two.dir).is_some());
        // abgestürzt (Sperre weg, Sicherung liegt noch da): das nächste Programm fragt danach
        drop((again, two));
        let next = place(&d);
        assert_eq!(store::read_recovery(&next.dir).map(|r| r.0).as_deref(), Some("two"));
        drop((next, three));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_real_changes_count() {
        let p = Project::parse(P).ok().unwrap();
        let c = checksum(&p);
        // anderes Bett zeigen, speichern (Zeitpunkt), Bibliothek, Maschine: keine Änderung
        let mut q = p.clone();
        q.set_active(1);
        q.data.insert("saved".into(), json!("y"));
        q.data.insert("laserLayers".into(), json!([{ "id": "L9" }]));
        q.data.insert("machineMode".into(), json!("laser"));
        q.set_lists_taken(true);
        assert_eq!(checksum(&q), c);
        assert_eq!(checksum(&Project::parse(&q.to_text()).ok().unwrap()), c);
        let changed = |f: &dyn Fn(&mut Project)| {
            let mut q = p.clone();
            f(&mut q);
            checksum(&q) != c
        };
        assert!(changed(&|q| q.beds[1][0]["x"] = json!(6)));
        assert!(changed(&|q| drop(q.beds[1].pop())));
        assert!(changed(&|q| {
            q.add_bed();
        }));
        assert!(changed(&|q| q.toggle_done()));
        assert!(changed(&|q| q.set_bed_field(0, "name", Some(json!("Front")))));
        assert!(changed(&|q| q.set_bed_field(1, "mode", Some(json!("plasma")))));
        assert!(changed(&|q| drop(q.data.insert("nodeGraph".into(), json!({ "n": 2 })))));
        // leeres Projekt: eine Bett-Liste anlegen ändert nichts, 5 und 5.0 sind gleich
        let mut e = Project::empty();
        let c0 = checksum(&e);
        e.set_bed_field(0, "name", Some(json!("")));
        assert_eq!(checksum(&e), c0);
        assert!(!changed(&|q| q.beds[1][0]["x"] = json!(5.0)));
    }

    #[test]
    fn lathe_values_count_only_with_a_lathe_bed() {
        let st = |d: f64| Settings::from_map([(crate::lathewin::KEY.to_string(), json!({ "job": { "stockD": d } }).to_string())].into_iter().collect());
        let mut p = Project::parse(P).ok().unwrap();
        assert_eq!(file_sum(&p, &st(30.0)), file_sum(&p, &st(31.0)));
        p.set_bed_field(1, "mode", Some(json!("lathe")));
        assert_ne!(file_sum(&p, &st(30.0)), file_sum(&p, &st(31.0)));
        assert_eq!(file_sum(&p, &st(30.0)), file_sum(&p, &st(30.0)));
        // noch nie etwas eingestellt und die Vorgabe gespeichert: dasselbe
        let empty = Settings::from_map(Default::default());
        let full = Settings::from_map([(crate::lathewin::KEY.to_string(), crate::latheset::clean(&Value::Null).to_string())].into_iter().collect());
        assert_eq!(file_sum(&p, &empty), file_sum(&p, &full));
        // Dreh-Fenster nur geöffnet und geschlossen: auch
        let mut lt = crate::lathewin::Lt::open(&empty, &crate::texts::Texts::new("en"));
        lt.close_clean();
        let closed = Settings::from_map([(crate::lathewin::KEY.to_string(), lt.stored())].into_iter().collect());
        assert_eq!(file_sum(&p, &empty), file_sum(&p, &closed));
    }

    #[test]
    fn title_like_the_app() {
        assert_eq!(title("CNC Craft 1", None, false, "Untitled"), "CNC Craft 1");
        assert_eq!(title("CNC Craft 1", None, true, "Untitled"), "● Untitled – CNC Craft 1");
        assert_eq!(title("CNC Craft 1", Some("a.cncc"), false, "Untitled"), "a.cncc – CNC Craft 1");
        assert_eq!(title("CNC Craft 1", Some("a.cncc"), true, "Untitled"), "● a.cncc – CNC Craft 1");
    }

    #[test]
    fn writing_replaces_the_file_and_leaves_nothing_behind() {
        let d = dir("write");
        let p = d.join("a.cncc");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        // kein Ordner: Fehler, nichts angelegt
        assert!(write_atomic(&d.join("no").join("b.cncc"), b"x").is_err());
        #[cfg(unix)]
        {
            let l = d.join("link.cncc");
            std::os::unix::fs::symlink(&p, &l).unwrap();
            write_atomic(&l, b"three").unwrap();
            assert!(std::fs::symlink_metadata(&l).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read(&p).unwrap(), b"three");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_there_and_back() {
        let d = dir("backup");
        let p = Project::parse(P).ok().unwrap();
        let path = if cfg!(windows) { "C:\\x\\part.cncc" } else { "/x/part.cncc" };
        store::write_recovery(&d, &recovery_text(&p.to_text(), Some(Path::new(path)))).unwrap();
        let (text, secs) = store::read_recovery(&d).unwrap();
        assert!(secs > 0);
        let (q, sug) = read_recovered(&text).ok().unwrap();
        assert_eq!(checksum(&q), checksum(&p));
        assert_eq!(sug, Some(PathBuf::from(path)));
        // der Pfad steht nie im gespeicherten Projekt
        assert!(!q.to_text().contains(RECOVERY_PATH));
        // fremder Pfad (andere Endung, nicht absolut): kein Vorschlag
        for bad in ["/etc/passwd", "x.cncc"] {
            assert_eq!(read_recovered(&recovery_text(&p.to_text(), Some(Path::new(bad)))).ok().unwrap().1, None);
        }
        store::clear_recovery(&d);
        assert!(store::read_recovery(&d).is_none());
        assert!(read_recovered("{").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
