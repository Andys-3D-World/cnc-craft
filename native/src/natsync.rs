//! WERKSTATT-SYNC im Probestück – wie src-ui/lsync.rs (Ablauf), src-ui/synch.rs und src-ui/sync.rs (Fenster) der App.
//!
//! Fräswerkzeuge, Laser-Ebenen und Plasma-Schnitte über einen gemeinsamen Ordner (NAS, Dropbox, USB-Stick) mit einem
//! zweiten Rechner gleich halten. Den Abgleich je Bibliothek rechnet libsync.rs der App (unverändert eingebunden):
//! `<Ordner>/cnc-craft-sync/tools.json`, `laser.json`, `plasma.json`, je Eintrag gewinnt der neuere, Gelöschtes bleibt
//! gelöscht (Grabsteine). Gleiches Dateiformat wie die App – Probestück und App können denselben Ordner benutzen.
//!
//! Was das Probestück dabei schreibt (nie die Dateien der App):
//!  - den gemeinsamen Ordner, den man selbst gewählt hat (wie die App);
//!  - die abgeglichenen Bibliotheken, Grabsteine und Reihenfolge (`cnc_craft_sync_meta`) in seine eigene
//!    `trial-settings.json` (natstore.rs) – die settings.json der App bleibt unberührt;
//!  - die Sicherung vor dem Abgleich in `backups/library-sync-….json` neben `trial-settings.json`.
//! Ordner, an/aus und Name stehen unter einem eigenen Schlüssel (`cnc_craft_native_sync`), nicht unter dem der App:
//! das Probestück gleicht erst ab, wenn man es hier selbst einrichtet (ab Werk aus).
//! Automatisch (wenn an): kurz nach dem Start, wenn das Fenster den Fokus bekommt (höchstens alle 10 s), 8 s nach einer
//! Änderung der Bibliothek hier und jede Minute. Der Abgleich läuft in einem eigenen Faden (Netzlaufwerke sind langsam).
use crate::libdata::{id_of, Kind, Libs};
use crate::natstore::Store;
use crate::texts::Texts;
use crate::theme::{DANGER, MUTED};
use crate::App;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// Einstellungen des Probestücks (Ordner, an/aus, Name) – eigener Schlüssel, nie der der App
pub const KEY_CFG: &str = "cnc_craft_native_sync";
/// Grabsteine, Reihenfolge, letzter Abgleich (gleicher Schlüssel wie die App, geschrieben nur in trial-settings.json)
const KEY_META: &str = "cnc_craft_sync_meta";
/// Kennung dieses Rechners (wie die App; fehlt sie, bekommt das Probestück eine eigene)
const KEY_DEVICE: &str = "cnc_craft_sync_device";
pub const SYNC_KINDS: [Kind; 3] = [Kind::Tools, Kind::Laser, Kind::Plasma];
const INTERVAL: Duration = Duration::from_secs(60);
const AFTER_CHANGE: Duration = Duration::from_secs(8);

/// Wahrheitswert wie in JavaScript (fehlend/null/false/0/"" = falsch)
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Stelle in SYNC_KINDS (None = Drehbank, wird nicht abgeglichen)
pub fn sync_index(k: Kind) -> Option<usize> {
    SYNC_KINDS.iter().position(|x| *x == k)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// `x.slice(0, 40)` in UTF-16-Zeichen
fn slice40(s: &str) -> String {
    let mut n = 0;
    s.chars()
        .take_while(|c| {
            n += c.len_utf16();
            n <= 40
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub folder: String,
    pub name: String,
}

impl Config {
    /// load() der App: kaputt = Standardwerte; nur aus der Datei des Probestücks
    pub fn load(own: &Store) -> Config {
        let v: Value = own.get(KEY_CFG).and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
        Config {
            enabled: truthy(v.get("enabled")),
            folder: v.get("folder").and_then(Value::as_str).unwrap_or("").to_string(),
            name: v.get("name").and_then(Value::as_str).map(slice40).unwrap_or_default(),
        }
    }
    pub fn store(&self, own: &mut Store) {
        own.set(KEY_CFG, json!({ "enabled": self.enabled, "folder": self.folder, "name": self.name }).to_string());
    }
}

/// Name des Rechners wie set_config: getrimmt, höchstens 40 Zeichen
pub fn clean_name(n: &str) -> String {
    slice40(n.trim())
}

/// Sync-Daten (getMeta): gespeicherte gesäubert (rules.rs sync_meta wie die App), kaputt = leer
pub fn meta_of(st_text: Option<&str>) -> Value {
    crate::rules::sync_meta(st_text)
}

/// Meta lesen: eigene Datei vor der App (Settings-Überlagerung)
fn load_meta(own: &Store) -> Value {
    let mut st = crate::settings::Settings::load_app();
    st.overlay(own);
    meta_of(st.get(KEY_META).as_deref())
}
fn save_meta(own: &mut Store, m: &Value) {
    own.set(KEY_META, m.to_string());
}

/// Kennung dieses Rechners (deviceId): die der App, sonst eine eigene (a-z0-9, höchstens 24), in trial-settings.json
pub fn device_id(own: &mut Store) -> String {
    let mut st = crate::settings::Settings::load_app();
    st.overlay(own);
    let d: String = st.get(KEY_DEVICE).unwrap_or_default().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).take(24).collect();
    if !d.is_empty() {
        return d;
    }
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    let n = u64::from_le_bytes(b);
    let d = format!("d{}{}", base36(n).chars().take(8).collect::<String>(), base36(now_ms()).chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    own.set(KEY_DEVICE, d.clone());
    d
}
fn base36(mut n: u64) -> String {
    let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s = Vec::new();
    loop {
        s.push(d[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Hier gelöscht → Grabsteine; Reihenfolge geändert → Zeitstempel (noteRemoved / noteOrder). before/now: Kennungen
pub fn note_changes(own: &mut Store, k: Kind, before: &[String], now: &[String]) {
    let Some(i) = sync_index(k) else { return };
    let gone: Vec<&String> = before.iter().filter(|id| !now.contains(id)).collect();
    // Reihenfolge: die gebliebenen stehen anders, oder ein neuer Eintrag steht nicht hinten (Kopie direkt dahinter)
    let kept_before: Vec<&String> = before.iter().filter(|id| now.contains(id)).collect();
    let kept_now: Vec<&String> = now.iter().filter(|id| before.contains(id)).collect();
    let new_inside = now.iter().position(|id| !before.contains(id)).is_some_and(|p| now[p..].iter().any(|id| before.contains(id)));
    let reordered = kept_before != kept_now || new_inside;
    if gone.is_empty() && !reordered {
        return;
    }
    let dev = device_id(own);
    let t = now_ms();
    let mut m = load_meta(own);
    let kind = ["tools", "laser", "plasma"][i];
    if !gone.is_empty() {
        let tombs = m[kind]["tombstones"].as_array_mut();
        if let Some(tombs) = tombs {
            for id in gone {
                tombs.retain(|x| x["id"] != json!(id));
                tombs.push(json!({ "id": id, "deleted": true, "updated": t, "device": dev }));
            }
        }
    }
    if reordered {
        m[kind]["order"] = json!({ "updated": t, "device": dev });
    }
    save_meta(own, &m);
}

/// Lokaler Stand im Sync-Format (local_doc): lebende Einträge (ohne Gerät = von hier), Grabsteine, Reihenfolge
pub fn local_doc(items: &[Value], kind_meta: &Value, dev: &str) -> String {
    let alive: Vec<Value> = items
        .iter()
        .map(|x| {
            let mut c = x.clone();
            if !truthy(x.get("device")) {
                c["device"] = json!(dev);
            }
            c
        })
        .collect();
    let ids: Vec<Value> = alive.iter().map(|x| x.get("id").cloned().unwrap_or(Value::Null)).collect();
    let mut entries = alive;
    for t in kind_meta["tombstones"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        if !ids.contains(&t["id"]) {
            entries.push(t.clone());
        }
    }
    let order = &kind_meta["order"];
    json!({
        "format": crate::libsync::FORMAT,
        "entries": entries,
        "order": { "ids": ids, "updated": order.get("updated").cloned().unwrap_or(Value::Null), "device": order.get("device").cloned().unwrap_or(Value::Null) },
    })
    .to_string()
}

/// Math.max(0, Math.round(+v) || 0)
fn whole(v: &Value) -> f64 {
    let r = crate::jsmath::js_round(crate::twosided::js_to_number(Some(v)));
    if r == 0.0 || r.is_nan() {
        0.0
    } else {
        r.max(0.0)
    }
}

/// Teil eines Ergebnisses: lebende Einträge, Reihenfolge (Kennungen), Grabsteine und Reihenfolge für die Meta (apply)
pub fn split_result(r: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>, Value) {
    let list = r["entries"].as_array().cloned().unwrap_or_default();
    let alive: Vec<Value> = list.iter().filter(|e| truthy(Some(e)) && !truthy(e.get("deleted"))).cloned().collect();
    let order: Vec<Value> = r["order"]["ids"].as_array().map(|a| a.iter().map(|x| json!(crate::jobtext::js_string(x))).collect()).unwrap_or_default();
    let tombs: Vec<Value> = list
        .iter()
        .filter(|e| truthy(Some(e)) && truthy(e.get("deleted")) && e["id"].is_string())
        .map(|e| {
            let d = if truthy(e.get("device")) { crate::jobtext::js_string(&e["device"]) } else { String::new() };
            json!({ "id": e["id"], "deleted": true, "updated": whole(&e["updated"]), "device": d })
        })
        .collect();
    let od = &r["order"]["device"];
    let od = if truthy(Some(od)) { crate::jobtext::js_string(od) } else { String::new() };
    (alive, order, tombs, json!({ "updated": whole(&r["order"]["updated"]), "device": od }))
}

/// added + updated + removed + copies
pub fn summary_n(r: &Value) -> f64 {
    let s = &r["summary"];
    ["added", "updated", "removed", "copies"].iter().map(|k| s[*k].as_f64().unwrap_or(0.0)).sum()
}

/// Fehlertext (err_text): `sync.err.<e>`, wenn es den Text gibt
pub fn err_text(tx: &Texts, e: &str) -> String {
    let k = format!("sync.err.{e}");
    if tx.has_key(&k) {
        tx.t(&k)
    } else {
        e.to_string()
    }
}

/// Ordner für die Sicherung vor dem Abgleich: neben trial-settings.json
fn backup_dir() -> Option<PathBuf> {
    crate::natstore::path().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// Ein Abgleich im Faden: je Bibliothek das Ergebnis von libsync (JSON) oder ein Fehler
type Outcome = Result<Vec<Value>, String>;

#[derive(Default)]
pub struct SyncState {
    pub open: bool,
    name_edit: String,
    job: Option<(std::thread::JoinHandle<Outcome>, bool)>,
    /// der Stand, mit dem `job` rechnet
    sent: Vec<(String, String)>,
    last_error: String,
    last_try: Option<Instant>,
    started: Option<Instant>,
    focused: bool,
    seen_change: Option<Instant>,
    /// zuletzt gelesen: nicht eingerichtet oder aus – dann keine Bilder nur zum Nachsehen
    off: bool,
    #[allow(dead_code)]
    rx: Option<Receiver<()>>,
}

impl SyncState {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
}

impl App {
    fn sync_cfg(&mut self) -> Config {
        let tx = &self.tx;
        self.lib.parts(tx).map(|(_, own)| Config::load(own)).unwrap_or_default()
    }
    fn sync_set(&mut self, f: impl FnOnce(&mut Config)) {
        self.sync.off = false;
        let tx = &self.tx;
        if let Some((_, own)) = self.lib.parts(tx) {
            let mut c = Config::load(own);
            f(&mut c);
            c.store(own);
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
        }
    }

    /// Text für Knopf-Hinweis und Fenster (status_text)
    pub(crate) fn sync_status(&mut self) -> (String, bool) {
        let c = self.sync_cfg();
        if c.folder.is_empty() {
            return (self.tx.t("sync.noFolder"), false);
        }
        if self.sync.busy() {
            return (self.tx.t("sync.busy"), false);
        }
        if !self.sync.last_error.is_empty() {
            return (self.tx.tv("sync.lastError", &[("e", self.sync.last_error.clone())]), true);
        }
        let tx = &self.tx;
        let last = self.lib.parts(tx).map(|(_, own)| load_meta(own)["lastSync"].as_f64().unwrap_or(0.0)).unwrap_or(0.0);
        if last > 0.0 {
            let time = crate::sheetwin::date_text((last / 1000.0) as u64, &self.tx.lang);
            return (self.tx.tv("sync.last", &[("time", time)]), false);
        }
        (self.tx.t("sync.never"), false)
    }

    pub(crate) fn sync_open(&mut self) {
        self.sync.name_edit = self.sync_cfg().name;
        self.sync.open = true;
    }

    /// Einen Abgleich starten (sync_now); manual = auch „alles aktuell“ / „erst Ordner wählen“ melden
    pub(crate) fn sync_now(&mut self, manual: bool) {
        if self.sync.busy() {
            return;
        }
        let c = self.sync_cfg();
        if c.folder.is_empty() {
            if manual {
                self.log(self.tx.t("sync.needFolder"));
            }
            return;
        }
        self.sync.last_try = Some(Instant::now());
        let Some((docs, dev)) = self.sync_docs() else { return };
        self.sync.sent = docs.clone();
        let folder = PathBuf::from(&c.folder);
        let name = c.name.clone();
        let h = std::thread::spawn(move || -> Outcome {
            let now = now_ms();
            let mut out = vec![];
            for (kind, doc) in docs {
                let r = crate::libsync::sync_kind(&folder, &kind, &doc, &dev, &name, now).map_err(|e| e.to_string())?;
                out.push(serde_json::to_value(r).map_err(|e| e.to_string())?);
            }
            Ok(out)
        });
        self.sync.job = Some((h, manual));
    }

    /// Stand der Bibliotheken für den Abgleich: (Art, Text) und die Kennung dieses Geräts
    fn sync_docs(&mut self) -> Option<(Vec<(String, String)>, String)> {
        let (libs, own) = self.lib.parts(&self.tx)?;
        let dev = device_id(own);
        let meta = load_meta(own);
        let docs = SYNC_KINDS
            .iter()
            .map(|k| {
                let kind = k.id().to_string();
                let doc = local_doc(&libs.lib(*k).items, &meta[kind.as_str()], &dev);
                (kind, doc)
            })
            .collect();
        Some((docs, dev))
    }

    /// Ergebnis übernehmen (zweiter Teil von do_sync)
    fn sync_finish(&mut self, res: Outcome, manual: bool) {
        // während des Abgleichs hier geändert: das Ergebnis kennt die Änderung nicht und würde sie löschen – noch einmal
        let sent = std::mem::take(&mut self.sync.sent);
        if res.is_ok() && self.sync_docs().is_some_and(|(now, _)| now != sent) {
            return self.sync_now(manual);
        }
        let tx = &self.tx;
        let results = match res {
            Ok(r) => r,
            Err(e) => {
                self.sync.last_error = err_text(&tx, &e);
                self.log(tx.tv("sync.log.fail", &[("e", self.sync.last_error.clone())]));
                return;
            }
        };
        let changes = results.iter().filter(|r| summary_n(r) > 0.0).count();
        let mut logs = vec![];
        let mut changed_kinds = vec![];
        {
            let Some((libs, own)) = self.lib.parts(tx) else { return };
            let mut meta = load_meta(own);
            let first = meta["lastSync"].as_f64().unwrap_or(0.0) == 0.0;
            // vor jeder Änderung hier (und vor dem allerersten Abgleich) den alten Stand sichern
            if changes > 0 || first {
                let secs = now_ms() / 1000;
                let f = libs.build_file(&crate::libdata::KINDS, "CNC Craft (sync)", &crate::libtab::today().1);
                let r = backup_dir().ok_or_else(|| "no data folder".to_string()).and_then(|d| crate::libsync::write_backup(&d, &Libs::file_text(&f), secs).map_err(|e| e.to_string()));
                match r {
                    Ok(p) => {
                        if changes > 0 {
                            logs.push(tx.tv("sync.log.backup", &[("p", p.display().to_string())]));
                        }
                    }
                    Err(e) => {
                        let e = err_text(&tx, &e);
                        self.sync.last_error = e.clone();
                        self.log(tx.tv("sync.log.backupFail", &[("e", e)]));
                        return;
                    }
                }
            }
            for (k, r) in SYNC_KINDS.iter().zip(&results) {
                let kind = k.id();
                let lib = tx.t(&format!("lib.io.part.{kind}"));
                if truthy(r["summary"].get("broken")) {
                    logs.push(tx.tv("sync.log.broken", &[("lib", lib.clone())]));
                }
                let n = summary_n(r);
                let (alive, order, tombs, ord) = split_result(r);
                let (ok, changed) = libs.apply_synced(*k, &alive, &order);
                if !ok {
                    continue;
                }
                if changed {
                    changed_kinds.push(*k);
                }
                meta[kind]["tombstones"] = Value::Array(tombs);
                meta[kind]["order"] = ord;
                if n == 0.0 || n.is_nan() {
                    continue;
                }
                let s = &r["summary"];
                let what: Vec<String> = [("updated", "sync.n.updated"), ("added", "sync.n.added"), ("removed", "sync.n.removed"), ("copies", "sync.n.copies")]
                    .iter()
                    .filter(|(f, _)| s[*f].as_f64().unwrap_or(0.0) != 0.0)
                    .map(|(f, key)| tx.tv(key, &[("n", crate::jsmath::js_num(s[*f].as_f64().unwrap_or(0.0)))]))
                    .filter(|x| !x.is_empty())
                    .collect();
                let from = r["from"].as_str().filter(|f| !f.is_empty()).map(|f| tx.tv("sync.from", &[("name", f.to_string())])).unwrap_or_default();
                logs.push(tx.tv("sync.log.changes", &[("lib", lib), ("what", what.join(", ")), ("from", from)]));
            }
            meta["lastSync"] = json!(now_ms());
            save_meta(own, &meta);
            if let Err(e) = own.save() {
                logs.push(tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
        }
        for k in changed_kinds {
            self.lib.keep_synced(k, tx);
        }
        if changes == 0 && manual {
            logs.push(tx.t("sync.log.upToDate"));
        }
        for l in logs {
            self.log(l);
        }
        self.sync.last_error.clear();
    }

    /// Jedes Bild: fertigen Abgleich übernehmen, automatisch abgleichen (wenn an)
    pub(crate) fn sync_poll(&mut self, ctx: &egui::Context) {
        if self.sync.job.as_ref().is_some_and(|j| j.0.is_finished()) {
            if let Some((h, manual)) = self.sync.job.take() {
                let res = h.join().unwrap_or_else(|_| Err("thread".into()));
                self.sync_finish(res, manual);
            }
        }
        if self.sync.busy() {
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let started = *self.sync.started.get_or_insert_with(Instant::now);
        // Fokus: höchstens alle 10 s
        let focused = ctx.input(|i| i.focused);
        let gained = focused && !self.sync.focused;
        self.sync.focused = focused;
        let since = |t: Option<Instant>, d: Duration| t.is_none_or(|t| t.elapsed() >= d);
        let change = self.lib.changed_at.filter(|t| Some(*t) != self.sync.seen_change);
        let due = (self.sync.last_try.is_none() && started.elapsed() >= Duration::from_secs(3))
            || since(self.sync.last_try, INTERVAL)
            || (gained && since(self.sync.last_try, Duration::from_secs(10)))
            || change.is_some_and(|t| t.elapsed() >= AFTER_CHANGE);
        if !due {
            if !self.sync.off {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
            return;
        }
        // nur wenn eingerichtet und an (die Einstellung liest die eigene Datei – das kostet: nur wenn fällig)
        if let Some(t) = change {
            self.sync.seen_change = Some(t);
        }
        let c = self.sync_cfg();
        if c.enabled && !c.folder.is_empty() {
            self.sync_now(false);
        } else {
            self.sync.last_try = Some(Instant::now());
            self.sync.off = true;
        }
    }

    /// Fenster „Werkstatt-Sync“ (sync.rs)
    pub(crate) fn sync_window(&mut self, ctx: &egui::Context) {
        if !self.sync.open {
            return;
        }
        let c = self.sync_cfg();
        let (status, err) = self.sync_status();
        let tx = &self.tx;
        let busy = self.sync.busy();
        let mut open = true;
        let (mut choose, mut now, mut close, mut set_auto, mut set_name) = (false, false, false, None, None);
        crate::theme::window(format!("🔄 {}", tx.t("sync.title"))).id(egui::Id::unique("nat-sync")).open(&mut open).collapsible(false).resizable(false).default_width(460.0).show(ctx, |ui| {
            ui.set_max_width(460.0);
            ui.add(egui::Label::new(RichText::new(tx.t("sync.intro")).color(MUTED)).wrap());
            ui.add_space(6.0);
            egui::Grid::new("sync-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tx.t("sync.folder"));
                ui.horizontal(|ui| {
                    if c.folder.is_empty() {
                        ui.label(RichText::new(tx.t("sync.noFolder")).color(MUTED).italics());
                    } else {
                        ui.add(egui::Label::new(RichText::new(&c.folder).monospace()).truncate()).on_hover_text(&c.folder);
                    }
                    choose = ui.button(format!("📁 {}", tx.t("sync.choose"))).clicked();
                });
                ui.end_row();
                ui.label(tx.t("sync.device"));
                let r = ui.add(crate::theme::line(&mut self.sync.name_edit).hint_text(tx.t("sync.devicePh")).char_limit(40).desired_width(240.0));
                if r.lost_focus() && clean_name(&self.sync.name_edit) != c.name {
                    set_name = Some(self.sync.name_edit.clone());
                }
                ui.end_row();
            });
            let mut auto = c.enabled;
            if ui.add_enabled(!c.folder.is_empty(), egui::Checkbox::new(&mut auto, tx.t("sync.auto"))).changed() {
                set_auto = Some(auto);
            }
            ui.label(RichText::new(&status).color(if err { DANGER } else { MUTED }));
            ui.add(egui::Label::new(RichText::new(tx.t("sync.note")).small().color(MUTED)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                now = ui.add_enabled(!c.folder.is_empty() && !busy, egui::Button::new(format!("⟳ {}", tx.t("sync.now")))).clicked();
                close = ui.button(tx.t("dlg.close")).clicked();
            });
        });
        if choose {
            // Pfad genau so behalten, wie der Dialog ihn liefert
            if let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("sync.chooseTitle")).pick_folder() {
                let f = p.to_string_lossy().to_string();
                self.sync_set(|c| c.folder = f);
                self.sync.last_error.clear();
            }
        }
        if let Some(n) = set_name {
            self.sync_set(|c| c.name = clean_name(&n));
        }
        if let Some(a) = set_auto {
            self.sync_set(|c| c.enabled = a);
            if a {
                self.sync_now(false);
            }
        }
        if now {
            // Name übernehmen, falls noch nicht mit Enter/Tab bestätigt
            let n = self.sync.name_edit.clone();
            self.sync_set(|c| c.name = clean_name(&n));
            self.sync_now(true);
        }
        if busy {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if !open || close {
            self.sync.open = false;
        }
        let _ = channel::<()>;
        let _ = id_of;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cnc-natsync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn config_only_from_the_own_file() {
        let d = tmp("cfg");
        let mut own = Store::at(d.join("own.json"));
        assert_eq!(Config::load(&own), Config::default());
        let long = "Werkstatt ".repeat(8);
        Config { enabled: true, folder: "/Volumes/NAS/cnc".into(), name: clean_name(&format!("  {long}  ")) }.store(&mut own);
        let c = Config::load(&own);
        assert!(c.enabled);
        assert_eq!(c.folder, "/Volumes/NAS/cnc");
        assert_eq!(c.name.encode_utf16().count(), 40);
        assert!(!c.name.starts_with(' '));
        own.set(KEY_CFG, "kaputt".into());
        assert_eq!(Config::load(&own), Config::default());
    }

    #[test]
    fn local_doc_and_result_like_the_app() {
        let items = vec![json!({ "id": "a", "name": "A", "updated": 5, "device": "x" }), json!({ "id": "b", "name": "B" })];
        let meta = json!({ "tombstones": [{ "id": "a", "deleted": true, "updated": 1, "device": "x" }, { "id": "z", "deleted": true, "updated": 9, "device": "x" }],
            "order": { "updated": 7, "device": "q" } });
        let doc: Value = serde_json::from_str(&local_doc(&items, &meta, "me")).unwrap();
        assert_eq!(doc["format"], "cnc-craft-sync");
        assert_eq!(doc["entries"][1]["device"], "me");
        assert_eq!(doc["entries"][0]["device"], "x");
        // der Grabstein von „a“ fällt weg (lebt hier), der von „z“ bleibt
        assert_eq!(doc["entries"].as_array().unwrap().len(), 3);
        assert_eq!(doc["entries"][2]["id"], "z");
        assert_eq!(doc["order"], json!({ "ids": ["a", "b"], "updated": 7, "device": "q" }));
        assert!(crate::libsync::parse_doc(&doc.to_string()).is_some());
        let r = json!({ "entries": [{ "id": "b", "name": "B" }, { "id": "z", "deleted": true, "updated": 9.6, "device": null }],
            "order": { "ids": ["b"], "updated": -3, "device": "q" }, "summary": { "added": 1, "updated": 0, "removed": 2, "copies": 0 } });
        let (alive, order, tombs, ord) = split_result(&r);
        assert_eq!(alive.len(), 1);
        assert_eq!(order, vec![json!("b")]);
        assert_eq!(tombs, vec![json!({ "id": "z", "deleted": true, "updated": 10.0, "device": "" })]);
        assert_eq!(ord, json!({ "updated": 0.0, "device": "q" }));
        assert_eq!(summary_n(&r), 3.0);
        assert_eq!(err_text(&Texts::new("en"), "busy"), Texts::new("en").t("sync.err.busy"));
        assert_eq!(err_text(&Texts::new("en"), "odd"), "odd");
    }

    #[test]
    fn two_computers_meet_in_the_folder() {
        // zwei „Rechner“ gleichen über denselben Ordner ab: neue Einträge kommen an, Gelöschtes bleibt gelöscht
        let d = tmp("two");
        let folder = d.join("shared");
        std::fs::create_dir_all(&folder).unwrap();
        let empty = meta_of(None);
        let a_items = vec![json!({ "id": "t1", "name": "Flat 6", "updated": 1000, "device": "a" })];
        let r1 = crate::libsync::sync_kind(&folder, "tools", &local_doc(&a_items, &empty["tools"], "a"), "a", "Office", 2000).unwrap();
        assert_eq!(r1.summary.added, 0);
        let b_items = vec![json!({ "id": "t2", "name": "V 90", "updated": 1500, "device": "b" })];
        let r2 = crate::libsync::sync_kind(&folder, "tools", &local_doc(&b_items, &empty["tools"], "b"), "b", "Workshop", 3000).unwrap();
        let v = serde_json::to_value(&r2).unwrap();
        let (alive, _, _, _) = split_result(&v);
        let ids: Vec<&str> = alive.iter().map(id_of).collect();
        assert!(ids.contains(&"t1") && ids.contains(&"t2"), "{ids:?}");
        assert_eq!(r2.from, "Office");
        // „a“ löscht t1 (Grabstein) – „b“ bekommt es nicht zurück
        let mut own = Store::at(d.join("own.json"));
        own.set(KEY_DEVICE, "a".into());
        // nicht die Sync-Daten der echten App auf diesem Rechner benutzen
        own.set(KEY_META, "{}".into());
        note_changes(&mut own, Kind::Tools, &["t1".into(), "t2".into()], &["t2".into()]);
        let m = load_meta(&own);
        assert_eq!(m["tools"]["tombstones"][0]["id"], "t1");
        let a_now = vec![json!({ "id": "t2", "name": "V 90", "updated": 1500, "device": "b" })];
        crate::libsync::sync_kind(&folder, "tools", &local_doc(&a_now, &m["tools"], "a"), "a", "Office", 4000).unwrap();
        let r4 = crate::libsync::sync_kind(&folder, "tools", &local_doc(&alive, &empty["tools"], "b"), "b", "Workshop", 5000).unwrap();
        let (alive4, _, tombs4, _) = split_result(&serde_json::to_value(&r4).unwrap());
        assert_eq!(alive4.iter().map(id_of).collect::<Vec<_>>(), vec!["t2"]);
        assert_eq!(tombs4.len(), 1);
        // Sicherung neben der eigenen Datei
        let p = crate::libsync::write_backup(&d, "{\"x\":1}", 1767600249).unwrap();
        assert!(p.starts_with(d.join("backups")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Während der Ordner abgeglichen wird, ändert jemand hier ein Werkzeug: Das alte Ergebnis darf es nicht zurücksetzen
    #[test]
    fn a_change_during_the_sync_is_kept() {
        let mut t = crate::slots::tests::app();
        let d = tmp("during");
        let app = &mut t.app;
        app.sync_set(|c| (c.folder, c.enabled) = (d.display().to_string(), true));
        app.sync_now(true);
        assert!(app.sync.busy());
        let feed = |app: &mut App| app.lib.parts(&app.tx).unwrap().0.lib(Kind::Tools).items[0]["feedrate"].as_f64();
        {
            let (libs, _) = app.lib.parts(&app.tx).unwrap();
            let id = crate::libdata::id_of(&libs.lib(Kind::Tools).items[0]).to_string();
            libs.update(Kind::Tools, &id, &json!({ "feedrate": 4321 }));
        }
        let (h, manual) = app.sync.job.take().unwrap();
        let res = h.join().unwrap();
        app.sync_finish(res, manual);
        assert_eq!(feed(app), Some(4321.0));
        // es läuft gleich noch einmal – jetzt mit der Änderung
        let (h, manual) = app.sync.job.take().expect("once more");
        let res = h.join().unwrap();
        app.sync_finish(res, manual);
        assert!(!app.sync.busy() && app.sync.last_error.is_empty());
        assert_eq!(feed(app), Some(4321.0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn order_notes_only_when_it_changes() {
        let d = tmp("order");
        let mut own = Store::at(d.join("own.json"));
        own.set(KEY_DEVICE, "dev1".into());
        own.set(KEY_META, "{}".into());
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // hinten angefügt: keine neue Reihenfolge
        note_changes(&mut own, Kind::Laser, &ids(&["a", "b"]), &ids(&["a", "b", "c"]));
        assert_eq!(load_meta(&own)["laser"]["order"]["updated"], 0);
        // Kopie in der Mitte und Tauschen: neue Reihenfolge
        note_changes(&mut own, Kind::Laser, &ids(&["a", "b"]), &ids(&["a", "c", "b"]));
        assert!(load_meta(&own)["laser"]["order"]["updated"].as_f64().unwrap() > 0.0);
        assert_eq!(load_meta(&own)["laser"]["order"]["device"], "dev1");
        note_changes(&mut own, Kind::Lathe, &ids(&["a"]), &ids(&[]));
        assert_eq!(load_meta(&own)["tools"]["tombstones"], json!([]));
        let _ = std::fs::remove_dir_all(&d);
    }
}
