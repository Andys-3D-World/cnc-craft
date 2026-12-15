//! ZEICHNUNG NEU EINLESEN IM PROBESTÜCK – wie src-ui/reimppw.rs (Bedienung) und src-ui/reimpw.rs (Inhalt des Fensters).
//! Eine in CAD geänderte Datei ersetzt die importierte Zeichnung: Geometrie aus der Datei, alles in CNC Craft Gesetzte
//! bleibt. Den Plan (gleich, geändert, neu, weg, unklar …) rechnet reimport.rs der App, das Ausführen reimportapply.rs –
//! beide unverändert eingebunden; hier nur Auswahl der Zeichnung, Fenster, Häkchen, Farben auf der Zeichenfläche.
//!
//! 3D-Modelle (STL/3MF/OBJ) wie die App: das Fenster „3D-Modell in 2D umwandeln“ öffnet sich vorbelegt (stlwin.rs, re),
//! verglichen wird mit der Toleranz für Netze (MESH_TOL). Unterschiede zur App: Vorder- und Rückseite eines
//! Bettes sind eine Liste; ändert das Aktualisieren mehrere Betten, ist es ein Rückgängig-Schritt über alle (record_beds).
//! Datei- und Ebenennamen sind fremder Text: nur als Text gezeigt. Hier geht nichts an die Maschine.
use crate::editcmd::Sel;
use crate::linked::Holder;
use crate::linkedcopies::{is_linked, IDENT};
use crate::project::{Project, MM_TO_PX};
use crate::reimport;
use crate::reimportapply;
use crate::shapes;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, MUTED, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Color32, Pos2, Rect, RichText, Stroke};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

const COL_CHANGED: Color32 = Color32::from_rgb(0xff, 0xa5, 0x3a);
const COL_NEW: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
const COL_GONE: Color32 = Color32::from_rgb(0xff, 0x5a, 0x5a);
const COL_UNCLEAR: Color32 = Color32::from_rgb(0xb4, 0x8c, 0xff);
const COL_EDITED: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x99);
const MAX_ROWS: usize = 80;
/// „Zeichnung neu einlesen“ geht mit diesen Formaten (REIMPORT_EXTENSIONS: Vektor + 3D-Modelle)
pub const REIMPORT_EXTENSIONS: [&str; 12] = ["svg", "dxf", "pdf", "ai", "plt", "hpgl", "hpg", "stl", "3mf", "obj", "step", "stp"];

fn ext_of(n: &str) -> String {
    n.rsplit('.').next().unwrap_or("").to_lowercase()
}
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
fn n_of(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn i_of(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_f64).map_or(i64::MIN, |x| x as i64)
}
fn kind(v: &Value) -> &str {
    v.get("kind").and_then(Value::as_str).unwrap_or("")
}

// =====================================================================
// WELCHE ZEICHNUNG (reimportPanel.ts / reimportMatch.ts)
// =====================================================================

/// Formen, die mitmachen: aus dieser Datei, keine verknüpfte Kopie, kein Bild, kein Generator, ein Pfad (candidates)
pub fn candidates<'a>(list: &'a [Value], source: &str) -> Vec<&'a Value> {
    list.iter()
        .filter(|s| s.get("source").and_then(Value::as_str) == Some(source) && !is_linked(s) && s.get("type").and_then(Value::as_str) != Some("image") && !truthy(s.get("gen")) && shapes::shape_to_paths(s).len() == 1)
        .collect()
}

/// Lässt sich diese Form aus ihrer Datei erneuern? (canReimport)
pub fn can_reimport(s: &Value) -> bool {
    let Some(src) = s.get("source").and_then(Value::as_str) else { return false };
    REIMPORT_EXTENSIONS.contains(&ext_of(src).as_str()) && candidates(std::slice::from_ref(s), src).len() == 1
}

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub n: usize,
    pub beds: Vec<usize>,
}

/// Importierte Zeichnungen des Projekts (knownSources), nach Namen sortiert
pub fn known_sources(p: &Project) -> Vec<Known> {
    let mut out: Vec<Known> = Vec::new();
    for (b, l) in p.beds.iter().enumerate() {
        for s in l.iter().filter(|s| can_reimport(s)) {
            let name = s["source"].as_str().unwrap_or("").to_string();
            let e = match out.iter_mut().position(|k| k.name == name) {
                Some(i) => &mut out[i],
                None => {
                    out.push(Known { name, n: 0, beds: Vec::new() });
                    out.last_mut().unwrap()
                }
            };
            e.n += 1;
            if !e.beds.contains(&b) {
                e.beds.push(b);
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.name.cmp(&b.name)));
    out
}

// =====================================================================
// PLAN, WAHL, AUSFÜHREN
// =====================================================================

/// Plan gegen die neu gelesene Datei (makePlan): Listen = Betten
#[cfg(test)]
pub fn make_plan(lists: &[Vec<Value>], file: &[Value], source: &str, unit_file: bool) -> Value {
    make_plan_tol(lists, file, source, reimport::CURVE_TOL, unit_file)
}
/// Toleranz für Konturen aus 3D-Modellen (MESH_TOL in src-ui/reimppw.rs)
pub const MESH_TOL: f64 = 0.1;
/// tol: Bögen der Vektor-Dateien CURVE_TOL, 3D-Modelle MESH_TOL (0,1)
pub fn make_plan_tol(lists: &[Vec<Value>], file: &[Value], source: &str, tol: f64, unit_file: bool) -> Value {
    reimport::plan_reimport(lists, file, source, tol, unit_file)
}

/// Wahl im Fenster (Choices in reimportApply.ts)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub changed: bool,
    pub added: bool,
    pub gone: bool,
    pub skip: BTreeSet<i64>,
    pub off: BTreeSet<i64>,
    /// unklarer Eintrag → Datei-Form (Zahl) oder "gone"; fehlt = bleibt, wie er ist (Reihenfolge wie Map in JS)
    pub unclear: Vec<(i64, Value)>,
    pub open_new: bool,
}

impl Choices {
    /// Vorgabe (defaultChoices): Weggefallenes nur, wenn sicher aus der Datei; eine fremde Datei ändert nichts
    pub fn default_for(plan: &Value) -> Choices {
        let diff = truthy(plan.get("different"));
        let items = plan["items"].as_array().cloned().unwrap_or_default();
        let exact = |c: i64| plan["clusters"].get(c.max(0) as usize).filter(|_| c >= 0).is_some_and(|x| truthy(x.get("exact")));
        Choices { changed: !diff, added: !diff, gone: !diff && items.iter().all(|i| kind(i) != "gone" || exact(i_of(i, "cluster"))), ..Default::default() }
    }
    fn unclear_of(&self, id: i64) -> Option<&Value> {
        self.unclear.iter().find(|(k, _)| *k == id).map(|(_, v)| v)
    }
    fn set_unclear(&mut self, id: i64, v: Option<Value>) {
        self.unclear.retain(|(k, _)| *k != id);
        if let Some(v) = v {
            self.unclear.push((id, v));
        }
    }
    /// wie choicesForRust
    pub fn to_rust(&self) -> reimportapply::Choices {
        let j = json!({
            "changed": self.changed, "added": self.added, "gone": self.gone,
            "skip": self.skip.iter().map(|v| *v as f64).collect::<Vec<_>>(),
            "off": self.off.iter().map(|v| *v as f64).collect::<Vec<_>>(),
            "unclear": self.unclear.iter().map(|(k, v)| json!([*k as f64, v])).collect::<Vec<_>>(),
            "openNew": self.open_new,
        });
        serde_json::from_value(j).expect("choices")
    }
}

/// Wie viele Formen der Knopf ändern würde (todo)
pub fn todo(plan: &Value, c: &Choices) -> usize {
    let items = plan["items"].as_array().cloned().unwrap_or_default();
    let a = items
        .iter()
        .filter(|i| {
            let cl = i_of(i, "cluster");
            let k = kind(i);
            !c.skip.contains(&cl)
                && !c.off.contains(&i_of(i, "id"))
                && cl >= 0
                && ((k == "changed" && c.changed) || (k == "new" && c.added) || (k == "gone" && c.gone) || (k == "unclear" && c.unclear_of(i_of(i, "id")).is_some()))
        })
        .count();
    let b = if c.open_new {
        plan["openNew"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter(|o| {
                        let cl = i_of(o, "cluster");
                        !c.skip.contains(&cl) && !items.iter().any(|i| i_of(i, "cluster") == cl && c.unclear_of(i_of(i, "id")) == o.get("nu"))
                    })
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };
    a + b
}

/// Plan ausführen (applyInRust): lange Texte nur als Platzhalter, ein Vorrat frischer Kennungen
pub fn apply(lists: &[Vec<Value>], plan: &Value, c: &Choices, source: &str, seed: &mut u64) -> Value {
    let fresh = plan["fresh"].as_array().map_or(0, Vec::len);
    let n = 4 * (fresh + lists.iter().map(Vec::len).sum::<usize>()) + 64;
    let ids: Vec<String> = (0..n).map(|_| crate::edit::new_id(seed)).collect();
    apply_with(lists, plan, c, source, ids)
}
pub fn apply_with(lists: &[Vec<Value>], plan: &Value, c: &Choices, source: &str, ids: Vec<String>) -> Value {
    let mut h = Holder::default();
    let job = reimportapply::Job {
        lists: lists.iter().map(|l| h.pack_list(l)).collect(),
        plan: h.pack(plan),
        choices: c.to_rust(),
        source: h.pack(&json!(source)).as_str().unwrap_or(source).to_string(),
        ids,
    };
    let mut r = reimportapply::apply_plan(&job);
    if let Some(l) = r.get_mut("lists") {
        *l = h.unpack(l.take());
    }
    r
}

/// Form der Datei an ihrem Platz auf dem Bett (placedShape)
pub fn placed(plan: &Value, cluster: i64, nu: i64) -> Option<Value> {
    let s = plan["fresh"].get(usize::try_from(nu).ok()?)?;
    let mut lean = s.clone();
    if let Some(o) = lean.as_object_mut() {
        o.shift_remove("img");
    }
    let m = usize::try_from(cluster).ok().and_then(|c| plan["clusters"].get(c)).and_then(|c| c.get("m")).cloned().unwrap_or_else(|| json!(IDENT.to_vec()));
    let r = reimport::imp_call(&json!({ "op": "place", "shape": lean, "m": m, "grow": plan["grow"] }));
    (!r.is_null()).then_some(r)
}

/// Anzahl je Art (countKinds)
fn counts(items: &[&Value]) -> Value {
    reimport::imp_call(&json!({ "op": "counts", "kinds": items.iter().map(|i| kind(i)).collect::<Vec<_>>() }))
}

// =====================================================================
// FENSTER
// =====================================================================

pub struct Win {
    pub source: String,
    pub name: String,
    file: Vec<Value>,
    /// Inhalt der Datei (für „Als neue Zeichnung einfügen“)
    bytes: Vec<u8>,
    warnings: Vec<String>,
    /// Konturen aus einem 3D-Modell (Toleranz MESH_TOL statt CURVE_TOL)
    mesh: bool,
    unit_file: bool,
    pub plan: Value,
    pub ch: Choices,
    /// Stand der Betten beim Planen
    sig: u64,
    /// Rückgängig-Stand beim Planen (ändert er sich, wird neu geplant)
    at_pos: (usize, usize),
    hot: i64,
    placed: HashMap<(i64, i64), Value>,
    cand_no: Vec<((i64, i64), usize)>,
    ask_different: bool,
}

#[derive(Default)]
pub struct Reimp {
    /// Auswahl der Zeichnung (mehrere im Projekt)
    pub choose: Option<Vec<Known>>,
    pub win: Option<Win>,
    /// Frage beim Import: Datei ist schon im Projekt (Name, Inhalt)
    pub ask: Option<(String, Vec<u8>)>,
}

/// Import einer Datei, deren Name schon als Zeichnung im Projekt steht: fragen (import_bytes in src-ui/impmgr.rs).
/// Nur Vektor-Dateien – 3D-Modelle kann das Probestück noch nicht neu einlesen.
pub fn ask_on_import(p: &Project, name: &str) -> bool {
    let e = ext_of(name);
    REIMPORT_EXTENSIONS.contains(&e.as_str()) && known_sources(p).iter().any(|k| k.name == name)
}

/// Namen der geteilten Betten (Stücke gemacht), deren Zeichnung sich durch den Plan ändert (bedSplit/pieceBeds)
pub fn split_beds(p: &Project, beds: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    for b in beds {
        let split = crate::seamcore::bed_split(p, b).and_then(|s| s.get("id").and_then(Value::as_str).map(String::from));
        if split.is_some_and(|id| !crate::seamcore::piece_beds(p, &id).is_empty()) && !out.contains(&b) {
            out.push(b);
        }
    }
    out
}

fn sig_of(p: &Project) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for l in &p.beds {
        serde_json::to_string(l).unwrap_or_default().hash(&mut h);
    }
    h.finish()
}

impl Win {
    fn new(source: String, name: String, file: Vec<Value>, bytes: Vec<u8>, warnings: Vec<String>) -> Win {
        Win { source, name, file, bytes, warnings, mesh: false, unit_file: false, plan: Value::Null, ch: Choices::default(), sig: 0, at_pos: (0, 0), hot: -1, placed: HashMap::new(), cand_no: Vec::new(), ask_different: false }
    }

    fn place(&mut self, cl: i64, nu: i64) -> Option<Value> {
        if let Some(s) = self.placed.get(&(cl, nu)) {
            return Some(s.clone());
        }
        let s = placed(&self.plan, cl, nu)?;
        self.placed.insert((cl, nu), s.clone());
        Some(s)
    }

    fn placed_at(&self, cl: i64, nu: i64) -> Option<Value> {
        self.placed.get(&(cl, nu)).cloned()
    }

    /// neu planen (compute); keep = Gewähltes behalten, soweit es das noch gibt
    fn compute(&mut self, p: &Project, ed_pos: (usize, usize), keep: bool) {
        let tol = if self.mesh { MESH_TOL } else { reimport::CURVE_TOL };
        let fresh = make_plan_tol(&p.beds, &self.file, &self.source, tol, self.unit_file);
        let old_plan = std::mem::replace(&mut self.plan, fresh);
        let old_ch = std::mem::take(&mut self.ch);
        self.ch = Choices::default_for(&self.plan);
        self.sig = sig_of(p);
        self.at_pos = ed_pos;
        if keep && !old_plan.is_null() {
            let cluster_key = |plan: &Value, c: i64| -> String {
                let Some(cl) = usize::try_from(c).ok().and_then(|c| plan["clusters"].get(c)) else { return String::new() };
                format!("{}|{}", cl["list"], cl["ids"].as_array().map(|a| a.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join("|")).unwrap_or_default())
            };
            let item_key = |plan: &Value, i: &Value| -> String {
                let old = i.get("oldId").filter(|v| !v.is_null());
                let mid = match old {
                    Some(v) => v.as_str().map(String::from).unwrap_or_else(|| v.to_string()),
                    None => cluster_key(plan, i_of(i, "cluster")),
                };
                let last = if truthy(old) { String::new() } else { i.get("nu").map(|v| v.to_string()).unwrap_or_default() };
                format!("{}|{mid}|{last}", kind(i))
            };
            self.ch.changed = old_ch.changed;
            self.ch.added = old_ch.added;
            self.ch.gone = old_ch.gone;
            self.ch.open_new = old_ch.open_new;
            let old_items = old_plan["items"].as_array().cloned().unwrap_or_default();
            let off: BTreeSet<String> = old_items.iter().filter(|i| old_ch.off.contains(&i_of(i, "id"))).map(|i| item_key(&old_plan, i)).collect();
            let items = self.plan["items"].as_array().cloned().unwrap_or_default();
            for i in &items {
                if off.contains(&item_key(&self.plan, i)) {
                    self.ch.off.insert(i_of(i, "id"));
                }
            }
            let skipped: BTreeSet<String> = old_ch.skip.iter().map(|c| cluster_key(&old_plan, *c)).collect();
            let nc = self.plan["clusters"].as_array().map_or(0, Vec::len);
            for c in 0..nc as i64 {
                if skipped.contains(&cluster_key(&self.plan, c)) {
                    self.ch.skip.insert(c);
                }
            }
            for i in items.iter().filter(|i| kind(i) == "unclear") {
                let was = old_items.iter().find(|x| kind(x) == "unclear" && x.get("oldId") == i.get("oldId"));
                let Some(v) = was.and_then(|w| old_ch.unclear_of(i_of(w, "id"))).cloned() else { continue };
                let has = i["cands"].as_array().is_some_and(|c| c.contains(&v));
                if v.as_str() == Some("gone") || has {
                    self.ch.set_unclear(i_of(i, "id"), Some(v));
                }
            }
        }
        self.placed.clear();
        // Formen der Datei an ihrem Platz einmal vorweg (die Zeichenfläche liest nur)
        for i in self.items() {
            let cl = i_of(&i, "cluster");
            let mut nus: Vec<i64> = i["cands"].as_array().map(|c| c.iter().filter_map(Value::as_f64).map(|v| v as i64).collect()).unwrap_or_default();
            if i.get("nu").is_some_and(|v| !v.is_null()) {
                nus.push(i_of(&i, "nu"));
            }
            for nu in nus {
                let _ = self.place(cl, nu);
            }
        }
        self.cand_no.clear();
        for i in self.plan["items"].as_array().cloned().unwrap_or_default().iter().filter(|i| kind(i) == "unclear") {
            for c in i["cands"].as_array().cloned().unwrap_or_default() {
                let k = (i_of(i, "cluster"), c.as_f64().map_or(i64::MIN, |x| x as i64));
                if !self.cand_no.iter().any(|(x, _)| *x == k) {
                    let n = self.cand_no.len() + 1;
                    self.cand_no.push((k, n));
                }
            }
        }
        self.hot = -1;
    }

    fn items(&self) -> Vec<Value> {
        self.plan["items"].as_array().cloned().unwrap_or_default()
    }
    fn old_of<'a>(&self, p: &'a Project, i: &Value) -> Option<&'a Value> {
        let l = p.beds.get(usize::try_from(i_of(i, "list")).ok()?)?;
        let id = i.get("oldId")?;
        l.iter().find(|s| s.get("id") == Some(id))
    }
}

fn short(v: f64, d: f64) -> String {
    crate::units::fmt_len_short(v, d, crate::unitfld::inch())
}

/// „Kreis Ø 5 mm“, „Kontur 40 × 20 mm“
fn name_of(tx: &Texts, s: Option<&Value>, i: Option<&Value>) -> String {
    let Some(s) = s else { return String::new() };
    let u = crate::unitfld::unit().to_string();
    let circle = s.get("type").and_then(Value::as_str) == Some("circle");
    let ck = if shapes::is_closed_shape(s) { "reimp.s.closed" } else { "reimp.s.open" };
    if let Some(b) = i.and_then(|i| i.get("box")).filter(|b| truthy(Some(b))) {
        if !circle {
            let g = |k: usize| b.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
            return tx.tv(ck, &[("w", short(g(0), 2.0)), ("h", short(g(1), 2.0)), ("u", u)]);
        }
    }
    if circle {
        return tx.tv("reimp.s.circle", &[("d", short(2.0 * n_of(s, "w").abs() / MM_TO_PX, 2.0)), ("u", u)]);
    }
    let (w, h) = match shapes::shape_bounds(s) {
        Some(b) => (short((b.max_x - b.min_x) / MM_TO_PX, 2.0), short((b.max_y - b.min_y) / MM_TO_PX, 2.0)),
        None => (String::new(), String::new()),
    };
    tx.tv(ck, &[("w", w), ("h", h), ("u", u)])
}
fn pos_of(tx: &Texts, s: Option<&Value>) -> String {
    let Some(b) = s.and_then(shapes::shape_bounds) else { return String::new() };
    tx.tv("reimp.at", &[("x", short((b.min_x + b.max_x) / 2.0 / MM_TO_PX, 1.0)), ("y", short((b.min_y + b.max_y) / 2.0 / MM_TO_PX, 1.0))])
}
fn what_of(tx: &Texts, old: Option<&Value>, i: &Value) -> String {
    let u = crate::unitfld::unit().to_string();
    let mut a: Vec<String> = Vec::new();
    let pair = |w: f64, h: f64| format!("{} × {}", short(w, 2.0), short(h, 2.0));
    let round = old.and_then(|o| o.get("type")).and_then(Value::as_str) == Some("circle");
    let (size, bx) = (i.get("size").filter(|v| truthy(Some(v))), i.get("box").filter(|v| truthy(Some(v))));
    let g = |v: &Value, k: usize| v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let resized = !round && size.is_some() && bx.is_some();
    if resized {
        let b = bx.unwrap();
        a.push(tx.tv("reimp.w.size", &[("a", pair(g(b, 0), g(b, 1))), ("b", pair(g(b, 2), g(b, 3))), ("u", u.clone())]));
    } else if let Some(s) = size {
        a.push(tx.tv("reimp.w.size", &[("a", short(g(s, 0), 2.0)), ("b", short(g(s, 1), 2.0)), ("u", u.clone())]));
    }
    if let Some(m) = i.get("moved").and_then(Value::as_f64) {
        if !resized {
            a.push(tx.tv("reimp.w.moved", &[("d", crate::unitfld::fmt_len_u(m, 2.0))]));
        }
    }
    if let Some(d) = i.get("depth").filter(|v| truthy(Some(v))) {
        a.push(tx.tv("reimp.w.depth", &[("a", short(g(d, 0), 2.0)), ("b", short(g(d, 1), 2.0)), ("u", u)]));
    }
    if kind(i) == "changed" && a.is_empty() {
        a.push(tx.t("reimp.w.form"));
    }
    if kind(i) == "new" && truthy(i.get("part")) {
        a.push(tx.t("reimp.w.part"));
    }
    a.join(", ")
}
fn kind_col(k: &str) -> Color32 {
    match k {
        "edited" => COL_EDITED,
        "changed" => COL_CHANGED,
        "new" => COL_NEW,
        "gone" => COL_GONE,
        _ => COL_UNCLEAR,
    }
}
fn chip(ui: &mut egui::Ui, col: Color32, hollow: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
    if hollow {
        ui.painter().rect_stroke(r, 3, Stroke::new(1.0, COL_EDITED), egui::StrokeKind::Inside);
    } else {
        ui.painter().rect_filled(r, 3, col);
    }
}

/// Was im Fenster angeklickt wurde
enum Act {
    Show(i64),
    Cluster(i64),
    AsNew,
    Replan,
}

impl App {
    /// Befehl „Zeichnung neu einlesen“ (open_choice)
    pub(crate) fn reimport_open(&mut self) {
        let all = known_sources(&self.project);
        if all.is_empty() {
            self.log(self.tx.t("reimp.none"));
            return;
        }
        let sel: BTreeSet<String> = self.ed.selected(&self.project).into_iter().filter(|s| can_reimport(s)).filter_map(|s| s["source"].as_str().map(String::from)).collect();
        if sel.len() == 1 {
            let n = sel.into_iter().next().unwrap();
            self.reimport_file(&n);
            return;
        }
        if all.len() == 1 {
            self.reimport_file(&all[0].name);
            return;
        }
        let list = if sel.is_empty() { all } else { all.into_iter().filter(|k| sel.contains(&k.name)).collect() };
        self.a9b.re.choose = Some(list);
    }

    /// Datei wählen, lesen und vergleichen (reimport_with_dialog)
    pub(crate) fn reimport_file(&mut self, source: &str) {
        let model = ["stl", "3mf", "obj", "step", "stp"].contains(&ext_of(source).as_str());
        let list: Vec<&str> = if model { vec!["stl", "3mf", "obj", "step", "stp"] } else { crate::import::VECTOR.to_vec() };
        let exts = crate::import::dialog_exts(&list);
        let exts: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(path) = crate::filedlg::FileDialog::new().set_title(self.tx.tv("reimp.dlgTitle", &[("name", source.to_string())])).add_filter(self.tx.t(if model { "imp.fModel" } else { "imp.fVector" }), &exts).pick_file() else {
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| source.to_string());
        let bytes = match std::fs::metadata(&path).ok().filter(|m| m.len() <= crate::import::MAX_FILE).and_then(|_| std::fs::read(&path).ok()) {
            Some(b) => b,
            None => {
                self.log(format!("{} {name}", self.tx.t("imp.error")));
                return;
            }
        };
        self.reimport_bytes(source, &name, &bytes);
    }

    /// Inhalt der geänderten Datei mit den Formen von `source` vergleichen; geändert wird erst nach „Aktualisieren“
    pub(crate) fn reimport_bytes(&mut self, source: &str, name: &str, bytes: &[u8]) {
        if crate::modelcore::is_model(name) {
            // 3D-Modell: wieder mit Ansicht und Schnitthöhe, vorbelegt mit denen vom letzten Mal (reimport_bytes in impmgr.rs)
            let last = self.project.beds.iter().flatten().filter(|s| s.get("source").and_then(Value::as_str) == Some(source)).find_map(|s| reimport::clean_imp(s.get("imp")).and_then(|i| i.m));
            self.log(self.tx.tv("stl.reading", &[("name", name.to_string())]));
            if crate::stepjob::is_step(name) {
                return self.step_open(name.to_string(), bytes.to_vec(), crate::stepjob::Goal::Reimport(source.to_string(), last));
            }
            match crate::modelcore::read(&self.tx, name, bytes) {
                Ok((m, lines)) => {
                    for l in lines {
                        self.log(l);
                    }
                    self.st.models.stl = Some(crate::stlwin::StlWin::reimport(m, source.to_string(), bytes.to_vec(), last.as_ref()));
                }
                Err(e) => self.log(self.tx.tv("stl.loadError", &[("e", e)])),
            }
            return;
        }
        let read = crate::import::read_for_reimport(&self.tx, source, name, bytes, &mut self.seed);
        let (file, warnings) = match read {
            Ok(r) => r,
            Err(e) => {
                self.log(format!("{} {name}: {e}", self.tx.t("imp.error")));
                return;
            }
        };
        if file.is_empty() {
            self.log(self.tx.tv("imp.noShapes", &[("name", name.to_string())]));
            return;
        }
        let mut w = Win::new(source.to_string(), name.to_string(), file, bytes.to_vec(), warnings);
        w.compute(&self.project, (self.ed.pos, self.ed.steps().len()), false);
        if !w.items().iter().any(|i| truthy(i.get("oldId"))) {
            self.log(self.tx.t("reimp.none"));
            return;
        }
        self.a9b.re.win = Some(w);
    }

    /// Konturen aus dem 3D-Fenster (Modell-Koordinaten) vergleichen – wie take → openReimportPanel mit mesh
    pub(crate) fn reimport_take(&mut self, source: &str, name: &str, file: Vec<Value>, bytes: Vec<u8>) {
        if file.is_empty() {
            self.log(self.tx.tv("imp.noShapes", &[("name", name.to_string())]));
            return;
        }
        let mut w = Win::new(source.to_string(), name.to_string(), file, bytes, Vec::new());
        w.mesh = true;
        w.compute(&self.project, (self.ed.pos, self.ed.steps().len()), false);
        if !w.items().iter().any(|i| truthy(i.get("oldId"))) {
            self.log(self.tx.t("reimp.none"));
            return;
        }
        self.a9b.re.win = Some(w);
    }

    /// Auswahl der Zeichnung und das Fenster, einmal je Bild
    /// true = Frage gestellt, der Import wartet auf die Antwort
    pub(crate) fn reimport_ask(&mut self, name: &str, bytes: &[u8]) -> bool {
        if !ask_on_import(&self.project, name) {
            return false;
        }
        self.a9b.re.ask = Some((name.to_string(), bytes.to_vec()));
        true
    }

    pub(crate) fn reimport_windows(&mut self, ctx: &egui::Context) {
        if let Some((name, bytes)) = self.a9b.re.ask.take() {
            let mut answer: Option<&str> = None;
            let mut open = true;
            crate::theme::window(self.tx.t("reimp.askTitle")).id(egui::Id::unique("reimport-ask")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
                ui.label(self.tx.tv("reimp.askText", &[("name", name.clone())]));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(self.tx.t("dlg.cancel")).clicked() {
                        answer = Some("cancel");
                    }
                    if ui.button(self.tx.t("reimp.askAgain")).clicked() {
                        answer = Some("again");
                    }
                    if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(150.0, 26.0)), None, &self.tx.t("reimp.askUpdate"), true).clicked() {
                        answer = Some("update");
                    }
                });
            });
            if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some("cancel");
            }
            match answer {
                None => self.a9b.re.ask = Some((name, bytes)),
                Some("again") => self.import_bytes(name, bytes),
                Some("update") => self.reimport_bytes(&name, &name, &bytes),
                _ => {}
            }
        }
        if let Some(list) = self.a9b.re.choose.clone() {
            let mut pick: Option<String> = None;
            let mut close = false;
            let mut open = true;
            crate::theme::window(self.tx.t("reimp.title")).open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
                ui.label(RichText::new(self.tx.t("reimp.which")).color(MUTED));
                ui.add_space(6.0);
                for k in &list {
                    let beds: Vec<String> = k.beds.iter().map(|b| self.bed_label(*b)).collect();
                    let info = self.tx.tv("reimp.sourceInfo", &[("n", k.n.to_string()), ("beds", beds.join(", "))]);
                    if ui.add_sized([ui.available_width(), 34.0], egui::Button::new(RichText::new(format!("{}\n{info}", k.name)))).clicked() {
                        pick = Some(k.name.clone());
                    }
                }
                ui.add_space(6.0);
                if ui.button(self.tx.t("dlg.cancel")).clicked() {
                    close = true;
                }
            });
            if !open || close || pick.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.a9b.re.choose = None;
            }
            if let Some(n) = pick {
                self.reimport_file(&n);
            }
        }
        let Some(mut w) = self.a9b.re.win.take() else { return };
        // Zeichnung inzwischen geändert (Rückgängig, Bearbeiten …)? Dann neu planen, Gewähltes bleibt
        let pos = (self.ed.pos, self.ed.steps().len());
        if pos != w.at_pos && sig_of(&self.project) != w.sig {
            w.compute(&self.project, pos, true);
            if !w.items().iter().any(|i| truthy(i.get("oldId"))) {
                return;
            }
        }
        w.at_pos = pos;
        let mut open = true;
        let mut run = false;
        let mut close = false;
        let mut act: Option<Act> = None;
        let work = todo(&w.plan, &w.ch);
        egui::Window::new(self.tx.t("reimp.title")).id(egui::Id::unique("reimport-panel")).open(&mut open).collapsible(false).resizable(true).default_width(380.0).default_pos(ctx.content_rect().right_top() + vec2(-420.0, 90.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.7).show(ui, |ui| {
                act = self.reimport_body(ui, &mut w);
            });
            ui.separator();
            ui.label(RichText::new(if work > 0 { self.tx.tv("reimp.will", &[("n", work.to_string())]) } else { self.tx.t("reimp.willNone") }).color(MUTED));
            ui.horizontal(|ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(110.0, 30.0)), None, &self.tx.t("dlg.cancel"), true).clicked() {
                    close = true;
                }
                let ok = !(truthy(w.plan.get("different")) && work == 0);
                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(200.0, 30.0)), None, &format!("✓ {}", self.tx.t("reimp.apply")), ok).clicked() {
                    run = true;
                }
            });
        });
        if w.ask_different {
            let mut answer = None;
            egui::Modal::new(egui::Id::unique("reimp-different")).show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(format!("⚠ {}", self.tx.t("reimp.differentConfirm")));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(self.tx.t("dlg.cancel")).clicked() {
                        answer = Some(false);
                    }
                    if ui.button(self.tx.t("reimp.apply")).clicked() {
                        answer = Some(true);
                    }
                });
            });
            match answer {
                Some(true) => {
                    w.ask_different = false;
                    if self.reimport_apply(&mut w) {
                        return;
                    }
                }
                Some(false) => w.ask_different = false,
                None => {}
            }
        }
        match act {
            Some(Act::Show(id)) => self.reimport_show(&mut w, id),
            Some(Act::Cluster(c)) => self.reimport_show_cluster(&w, c),
            Some(Act::AsNew) => {
                // ganz normal einfügen (die Datei hat nichts mehr mit der alten zu tun); 3D-Modell: das Fenster wie beim Import
                if w.mesh {
                    self.import_model(w.name.clone(), w.bytes.clone());
                    return;
                }
                match crate::import::import(&self.tx, &w.name, &w.bytes, self.project.bed, &mut self.seed) {
                    Ok(out) => {
                        if !out.shapes.is_empty() {
                            self.ed.add(&mut self.project, out.shapes);
                            self.refresh(false);
                        }
                        for l in out.lines {
                            self.log(l);
                        }
                    }
                    Err(e) => self.log(format!("{} {}: {e}", self.tx.t("imp.error"), w.name)),
                }
                return;
            }
            Some(Act::Replan) => {
                let pos = (self.ed.pos, self.ed.steps().len());
                w.compute(&self.project, pos, true);
            }
            None => {}
        }
        if run {
            if truthy(w.plan.get("different")) {
                w.ask_different = true;
            } else if self.reimport_apply(&mut w) {
                return;
            }
        }
        if !open || close {
            return;
        }
        self.a9b.re.win = Some(w);
    }

    /// Inhalt des Fensters (blocks in reimppw.rs)
    fn reimport_body(&self, ui: &mut egui::Ui, w: &mut Win) -> Option<Act> {
        let tx = &self.tx;
        let mut act = None;
        let plan = w.plan.clone();
        let items = w.items();
        let on = |i: &Value, ch: &Choices| !ch.skip.contains(&i_of(i, "cluster"));
        let all: Vec<&Value> = items.iter().collect();
        let n = counts(&all);
        let nk = |k: &str| n.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        ui.label(RichText::new(&w.name).strong());
        if w.name != w.source {
            ui.label(tx.tv("reimp.otherName", &[("name", w.source.clone())]));
        }
        let uf = plan.get("unitFactor").and_then(Value::as_f64).unwrap_or(0.0);
        if uf != 0.0 && !uf.is_nan() {
            let fmt = |v: f64| crate::jsmath::js_num(crate::jsmath::js_round(v * 1000.0) / 1000.0);
            let f = if uf >= 1.0 { format!("× {}", fmt(uf)) } else { format!("÷ {}", fmt(1.0 / uf)) };
            ui.label(RichText::new(format!("⚠ {}", tx.tv("reimp.unit", &[("f", f.clone())]))).color(WARNING));
            let mut file = w.unit_file;
            egui::ComboBox::from_id_salt("reimp-unit").width(ui.available_width() - 8.0).selected_text(if file { tx.tv("reimp.unitFile", &[("f", f.clone())]) } else { tx.t("reimp.unitBefore") }).show_ui(ui, |ui| {
                ui.selectable_value(&mut file, false, tx.t("reimp.unitBefore"));
                ui.selectable_value(&mut file, true, tx.tv("reimp.unitFile", &[("f", f.clone())]));
            });
            if file != w.unit_file {
                w.unit_file = file;
                act = Some(Act::Replan);
            }
        }
        if truthy(plan.get("different")) {
            egui::Frame::new().stroke(Stroke::new(1.0, WARNING)).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.label(format!("⚠ {}", tx.t("reimp.different")));
                if ui.button(tx.t("reimp.asNew")).clicked() {
                    act = Some(Act::AsNew);
                }
            });
        }
        // Übersicht
        for (k, col) in [("changed", COL_CHANGED), ("new", COL_NEW), ("gone", COL_GONE)] {
            if nk(k) == 0.0 {
                continue;
            }
            ui.horizontal(|ui| {
                let v = match k {
                    "changed" => &mut w.ch.changed,
                    "new" => &mut w.ch.added,
                    _ => &mut w.ch.gone,
                };
                ui.checkbox(v, "");
                chip(ui, col, false);
                ui.label(tx.t(&format!("reimp.k.{k}")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.strong(crate::jsmath::js_num(nk(k))));
            });
        }
        for (col, key, v, hollow) in [(COL_UNCLEAR, "reimp.k.unclear", "unclear", false), (COL_EDITED, "reimp.k.edited", "edited", false), (COL_EDITED, "reimp.k.same", "same", true)] {
            if nk(v) != 0.0 {
                ui.horizontal(|ui| {
                    ui.add_space(21.0);
                    chip(ui, col, hollow);
                    ui.label(tx.t(key));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.strong(crate::jsmath::js_num(nk(v))));
                });
            }
        }
        if nk("changed") + nk("new") + nk("gone") + nk("unclear") == 0.0 {
            ui.label(RichText::new(tx.t("reimp.nothing")).color(MUTED));
        }
        // gesetzte Teile
        let clusters = plan["clusters"].as_array().cloned().unwrap_or_default();
        if clusters.len() > 1 {
            egui::CollapsingHeader::new(tx.tv("reimp.places", &[("n", clusters.len().to_string())])).default_open(clusters.len() <= 6).show(ui, |ui| {
                for (ci, cl) in clusters.iter().enumerate() {
                    let ci = ci as i64;
                    let mine: Vec<&Value> = items.iter().filter(|x| i_of(x, "cluster") == ci).collect();
                    let k = counts(&mine);
                    let part = |key: &str, t: &str| k.get(key).and_then(Value::as_f64).filter(|v| *v != 0.0).map(|v| tx.tv(t, &[("n", crate::jsmath::js_num(v))]));
                    let what: Vec<String> = [part("changed", "reimp.n.changed"), part("new", "reimp.n.new"), part("gone", "reimp.n.gone"), part("unclear", "reimp.n.unclear")].into_iter().flatten().collect();
                    let what = if what.is_empty() { tx.t("reimp.n.same") } else { what.join(", ") };
                    let label = format!("{} · {}", self.bed_label(cl["list"].as_u64().unwrap_or(0) as usize), tx.tv("reimp.n.shapes", &[("n", cl["ids"].as_array().map_or(0, Vec::len).to_string())]));
                    ui.horizontal(|ui| {
                        let mut v = !w.ch.skip.contains(&ci);
                        if ui.checkbox(&mut v, "").changed() {
                            if v {
                                w.ch.skip.remove(&ci);
                            } else {
                                w.ch.skip.insert(ci);
                            }
                        }
                        if ui.link(label).clicked() {
                            act = Some(Act::Cluster(ci));
                        }
                        ui.label(RichText::new(what).color(MUTED));
                    });
                }
            });
        }
        // unklare: wählen
        let unclear: Vec<&Value> = items.iter().filter(|i| kind(i) == "unclear" && on(i, &w.ch)).collect();
        if !unclear.is_empty() {
            egui::Frame::new().stroke(Stroke::new(1.0, COL_UNCLEAR)).corner_radius(4).inner_margin(6).show(ui, |ui| {
                ui.label(tx.t("reimp.unclearHint"));
                for i in unclear.iter().take(MAX_ROWS) {
                    let id = i_of(i, "id");
                    let cl = i_of(i, "cluster");
                    let s = self.project.beds.get(i_of(i, "list").max(0) as usize).and_then(|l| l.iter().find(|s| s.get("id") == i.get("oldId")));
                    ui.horizontal_wrapped(|ui| {
                        if ui.link(format!("{} {}", name_of(tx, s, None), pos_of(tx, s))).clicked() {
                            act = Some(Act::Show(id));
                        }
                        if truthy(i.get("conflict")) {
                            ui.label(RichText::new(tx.t("reimp.conflict")).color(MUTED));
                        }
                    });
                    let cur = w.ch.unclear_of(id).cloned();
                    let mut opts: Vec<(Option<Value>, String)> = vec![(None, tx.t("reimp.leave"))];
                    for k in i["cands"].as_array().cloned().unwrap_or_default() {
                        let nu = k.as_f64().map_or(i64::MIN, |x| x as i64);
                        let f = w.place(cl, nu);
                        let no = w.cand_no.iter().find(|(x, _)| *x == (cl, nu)).map_or(0, |(_, n)| *n);
                        opts.push((Some(k.clone()), format!("{no}: {} {}", name_of(tx, f.as_ref(), None), pos_of(tx, f.as_ref()))));
                    }
                    if cl >= 0 {
                        opts.push((Some(json!("gone")), tx.t("reimp.remove")));
                    }
                    let shown = opts.iter().find(|o| o.0 == cur).map(|o| o.1.clone()).unwrap_or_default();
                    let mut pick = cur.clone();
                    egui::ComboBox::from_id_salt(("reimp-unc", id)).width(ui.available_width() - 8.0).selected_text(shown).show_ui(ui, |ui| {
                        for (v, l) in &opts {
                            ui.selectable_value(&mut pick, v.clone(), l);
                        }
                    });
                    if pick != cur {
                        w.ch.set_unclear(id, pick);
                        act = Some(Act::Show(id));
                    }
                }
            });
        }
        let open_new = plan["openNew"].as_array().map_or(0, Vec::len);
        if open_new > 0 {
            ui.checkbox(&mut w.ch.open_new, tx.tv("reimp.openNew", &[("n", open_new.to_string())]));
        }
        // Liste der Änderungen
        let mut list: Vec<&Value> = items.iter().filter(|i| matches!(kind(i), "changed" | "new" | "gone" | "edited") && on(i, &w.ch)).collect();
        if !list.is_empty() {
            let fresh = plan["fresh"].as_array().cloned().unwrap_or_default();
            let layer_of = |s: Option<&Value>| s.and_then(|s| reimport::clean_imp(s.get("imp"))).and_then(|m| m.l).filter(|l| !l.is_empty());
            let mut layers: BTreeSet<String> = fresh.iter().filter_map(|s| layer_of(Some(s))).collect();
            for i in &list {
                if let Some(l) = layer_of(w.old_of(&self.project, i)) {
                    layers.insert(l);
                }
            }
            let order = |k: &str| match k {
                "changed" => 0,
                "new" => 1,
                "gone" => 2,
                _ => 3,
            };
            list.sort_by_key(|i| (order(kind(i)), i_of(i, "list")));
            let beds = self.project.beds.len();
            egui::Frame::new().stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(6).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("reimp-list").max_height(180.0).show(ui, |ui| {
                    for i in list.iter().take(MAX_ROWS) {
                        let id = i_of(i, "id");
                        let k = kind(i);
                        let s: Option<Value> = if truthy(i.get("oldId")) { w.old_of(&self.project, i).cloned() } else { w.place(i_of(i, "cluster"), i_of(i, "nu")) };
                        let layer = if layers.len() > 1 {
                            let imp_src = if i.get("nu").is_some_and(|v| !v.is_null()) { fresh.get(i_of(i, "nu").max(0) as usize) } else { s.as_ref() };
                            layer_of(imp_src)
                        } else {
                            None
                        };
                        let more: Vec<String> = [Some(what_of(tx, w.old_of(&self.project, i), i)), layer.map(|l| tx.tv("reimp.layer", &[("name", l)])), (beds > 1).then(|| self.bed_label(i_of(i, "list").max(0) as usize))]
                            .into_iter()
                            .flatten()
                            .filter(|s| !s.is_empty())
                            .collect();
                        let kind_on = match k {
                            "changed" => w.ch.changed,
                            "new" => w.ch.added,
                            _ => w.ch.gone,
                        };
                        ui.horizontal(|ui| {
                            if k == "edited" {
                                ui.add_space(18.0);
                            } else {
                                let mut v = kind_on && !w.ch.off.contains(&id);
                                if ui.add_enabled(kind_on, egui::Checkbox::new(&mut v, "")).changed() {
                                    if v {
                                        w.ch.off.remove(&id);
                                    } else {
                                        w.ch.off.insert(id);
                                    }
                                }
                            }
                            chip(ui, kind_col(k), false);
                            let mut text = RichText::new(name_of(tx, s.as_ref(), Some(i)));
                            if w.hot == id {
                                text = text.strong();
                            }
                            if ui.add(egui::Label::new(text).sense(egui::Sense::click())).clicked() {
                                act = Some(Act::Show(id));
                            }
                            if !more.is_empty() {
                                ui.label(RichText::new(format!("– {}", more.join(" · "))).color(MUTED));
                            }
                        });
                    }
                    if list.len() > MAX_ROWS {
                        ui.label(RichText::new(tx.tv("reimp.more", &[("n", (list.len() - MAX_ROWS).to_string())])).color(MUTED));
                    }
                });
            });
        }
        // Hinweise
        let warn = |ui: &mut egui::Ui, t: String| {
            ui.label(RichText::new(format!("⚠ {t}")).color(WARNING));
        };
        let exact = |c: i64| usize::try_from(c).ok().and_then(|c| clusters.get(c)).is_some_and(|x| truthy(x.get("exact")));
        if nk("gone") != 0.0 && !items.iter().all(|i| kind(i) != "gone" || exact(i_of(i, "cluster"))) {
            warn(ui, tx.t("reimp.goneOld"));
        }
        let moved = clusters.iter().filter(|x| truthy(x.get("movedInFile"))).count();
        if moved > 0 {
            ui.label(RichText::new(tx.tv("reimp.movedInFile", &[("n", moved.to_string())])).color(MUTED));
        }
        if clusters.iter().any(|x| truthy(x.get("ambiguous"))) && (nk("unclear") != 0.0 || open_new > 0) {
            warn(ui, tx.t("reimp.ambiguous"));
        }
        if items.iter().any(|i| i_of(i, "cluster") < 0) {
            warn(ui, tx.t("reimp.lost"));
        }
        // geteiltes Bett (Stücke gemacht): die Stücke passen danach nicht mehr
        let splits = split_beds(&self.project, clusters.iter().map(|x| i_of(x, "list").max(0) as usize));
        if !splits.is_empty() && nk("changed") + nk("new") + nk("gone") != 0.0 {
            let names: Vec<String> = splits.iter().map(|b| self.bed_label(*b)).collect();
            warn(ui, tx.tv("reimp.pieces", &[("beds", names.join(", "))]));
        }
        let ids: BTreeSet<&str> = clusters.iter().flat_map(|c| c["ids"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
        if self.project.beds.iter().flatten().any(|s| is_linked(s) && s["link"]["of"].as_str().is_some_and(|o| ids.contains(o))) {
            ui.label(RichText::new(tx.t("reimp.links")).color(MUTED));
        }
        for wn in &w.warnings {
            ui.label(RichText::new(format!("{} {wn}", tx.t("log.note"))).color(MUTED));
        }
        act
    }

    /// Eintrag zeigen: sein Bett, seine Form gewählt
    fn reimport_show(&mut self, w: &mut Win, id: i64) {
        let Some(i) = w.items().into_iter().find(|i| i_of(i, "id") == id) else { return };
        let l = i_of(&i, "list").max(0) as usize;
        if l != self.project.active && l < self.project.beds.len() {
            self.project.set_active(l);
            self.ed.sel.clear();
            self.refresh(false);
        }
        w.hot = id;
        let sel: Sel = match i.get("oldId").filter(|v| truthy(Some(v))) {
            Some(old) => self.project.shapes().iter().position(|s| s.get("id") == Some(old)).into_iter().collect(),
            None => Sel::new(),
        };
        self.ed.sel = sel;
    }

    fn reimport_show_cluster(&mut self, w: &Win, c: i64) {
        let Some(cl) = usize::try_from(c).ok().and_then(|c| w.plan["clusters"].get(c)).cloned() else { return };
        let l = cl["list"].as_u64().unwrap_or(0) as usize;
        if l != self.project.active && l < self.project.beds.len() {
            self.project.set_active(l);
            self.refresh(false);
        }
        let ids: Vec<&Value> = cl["ids"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        self.ed.sel = self.project.shapes().iter().enumerate().filter(|(_, s)| s.get("id").is_some_and(|id| ids.contains(&id))).map(|(i, _)| i).collect();
    }

    /// „Zeichnung aktualisieren“; true = fertig (Fenster zu)
    fn reimport_apply(&mut self, w: &mut Win) -> bool {
        // inzwischen geändert? Dann erst neu ansehen
        if sig_of(&self.project) != w.sig {
            let pos = (self.ed.pos, self.ed.steps().len());
            w.compute(&self.project, pos, true);
            self.log(self.tx.t("reimp.stale"));
            return false;
        }
        let r = apply(&self.project.beds, &w.plan, &w.ch, &w.source, &mut self.seed);
        let changed: Vec<bool> = r["changed"].as_array().map(|a| a.iter().map(|v| v.as_bool().unwrap_or(false)).collect()).unwrap_or_default();
        if !changed.iter().any(|x| *x) {
            self.log(self.tx.t("reimp.doneNone"));
            return true;
        }
        let any_done = { let d = &r["done"]; n_of(d, "changed") + n_of(d, "added") + n_of(d, "removed") > 0.0 };
        let split = if any_done { split_beds(&self.project, (0..changed.len()).filter(|k| changed[*k])) } else { vec![] };
        let lists: Vec<Vec<Value>> = r["lists"].as_array().map(|a| a.iter().map(|l| l.as_array().cloned().unwrap_or_default()).collect()).unwrap_or_default();
        if lists.len() != self.project.beds.len() {
            self.log(self.tx.t("reimp.doneNone"));
            return true;
        }
        // ein Rückgängig-Schritt über alle geänderten Betten (replaceSheets in src-ui/bedst.rs)
        let before = self.project.beds.clone();
        for (k, l) in lists.into_iter().enumerate() {
            if changed.get(k).copied().unwrap_or(false) {
                self.project.beds[k] = l;
            }
        }
        self.ed.record_beds(&mut self.project, before);
        let touched: BTreeSet<&str> = r["touched"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        self.ed.sel = self.project.shapes().iter().enumerate().filter(|(_, s)| s.get("id").and_then(Value::as_str).is_some_and(|id| touched.contains(id))).map(|(i, _)| i).collect();
        self.refresh(false);
        let d = &r["done"];
        let n = |k: &str| crate::jsmath::js_num(n_of(d, k));
        let any = n_of(d, "changed") + n_of(d, "added") + n_of(d, "removed") > 0.0;
        let text = if any { self.tx.tv("reimp.done", &[("name", w.name.clone()), ("c", n("changed")), ("a", n("added")), ("g", n("removed"))]) } else { self.tx.t("reimp.doneNone") };
        self.log(text);
        if !split.is_empty() {
            let names: Vec<String> = split.iter().map(|b| self.bed_label(*b)).collect();
            self.log(self.tx.tv("reimp.pieces", &[("beds", names.join(", "))]));
        }
        true
    }

    /// Farben auf der Zeichenfläche: geändert orange (alt gestrichelt), neu grün, weg rot, unklar violett mit Nummern
    pub(crate) fn reimport_overlay(&self, p: &egui::Painter, vr: Rect) {
        let Some(w) = self.a9b.re.win.as_ref() else { return };
        let li = self.project.active as i64;
        let v = &self.view;
        let scr = |x: f64, y: f64| v.to_screen(vr, x as f32, y as f32);
        let trace = |s: &Value, st: Stroke, dash: Option<(f32, f32)>| {
            for path in shapes::shape_to_paths(s) {
                if path.pts.len() < 2 {
                    continue;
                }
                let mut pts: Vec<Pos2> = path.pts.iter().map(|q| scr(q.x, q.y)).collect();
                if path.closed {
                    pts.push(pts[0]);
                }
                match dash {
                    Some((a, b)) => {
                        p.extend(egui::Shape::dashed_line(&pts, st, a, b));
                    }
                    None => {
                        p.add(egui::Shape::line(pts, st));
                    }
                }
            }
        };
        let now: HashMap<String, Value> = self.project.shapes().iter().filter_map(|s| Some((s.get("id")?.as_str()?.to_string(), s.clone()))).collect();
        for i in w.items() {
            if i_of(&i, "list") != li || w.ch.skip.contains(&i_of(&i, "cluster")) || w.ch.off.contains(&i_of(&i, "id")) {
                continue;
            }
            let s = i.get("oldId").and_then(Value::as_str).and_then(|id| now.get(id)).cloned();
            let thick = if w.hot == i_of(&i, "id") { 4.0 } else { 2.4 };
            let cl = i_of(&i, "cluster");
            match kind(&i) {
                "changed" if w.ch.changed => {
                    if truthy(i.get("depthOnly")) {
                        if let Some(s) = &s {
                            trace(s, Stroke::new(thick, COL_CHANGED), None);
                        }
                        continue;
                    }
                    if let Some(s) = &s {
                        trace(s, Stroke::new(1.3, COL_CHANGED), Some((5.0, 4.0)));
                    }
                    if let Some(f) = w.placed_at(cl, i_of(&i, "nu")) {
                        trace(&f, Stroke::new(thick, COL_CHANGED), None);
                    }
                }
                "new" if w.ch.added => {
                    if let Some(f) = w.placed_at(cl, i_of(&i, "nu")) {
                        trace(&f, Stroke::new(thick, COL_NEW), None);
                    }
                }
                "gone" => {
                    let Some(s) = &s else { continue };
                    let gone = w.ch.gone;
                    trace(s, Stroke::new(thick, COL_GONE), if gone { None } else { Some((3.0, 4.0)) });
                    if gone {
                        if let Some(b) = shapes::shape_bounds(s) {
                            let (a, z) = (scr(b.min_x, b.min_y), scr(b.max_x, b.max_y));
                            let st = Stroke::new(thick, COL_GONE.gamma_multiply(0.55));
                            p.line_segment([a, z], st);
                            p.line_segment([Pos2::new(a.x, z.y), Pos2::new(z.x, a.y)], st);
                        }
                    }
                }
                "unclear" => {
                    let Some(s) = &s else { continue };
                    trace(s, Stroke::new(thick, COL_UNCLEAR), None);
                    let v = w.ch.unclear_of(i_of(&i, "id")).cloned();
                    for k in i["cands"].as_array().cloned().unwrap_or_default() {
                        let chosen = v.as_ref() == Some(&k);
                        if let Some(f) = w.placed_at(cl, k.as_f64().map_or(i64::MIN, |x| x as i64)) {
                            trace(&f, Stroke::new(if chosen { 3.0 } else { 1.4 }, COL_UNCLEAR), if chosen { None } else { Some((4.0, 4.0)) });
                        }
                    }
                }
                _ => {}
            }
        }
        for ((cl, nu), no) in w.cand_no.clone() {
            let list = usize::try_from(cl).ok().and_then(|c| w.plan["clusters"].get(c)).map_or(-1, |c| i_of(c, "list"));
            if list != li || w.ch.skip.contains(&cl) {
                continue;
            }
            let Some(f) = w.placed_at(cl, nu) else { continue };
            let Some(b) = shapes::shape_bounds(&f) else { continue };
            let c = scr((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            p.circle_filled(c, 9.0, COL_UNCLEAR);
            p.text(c, egui::Align2::CENTER_CENTER, no.to_string(), theme::font(11.0, theme::W::Bold), Color32::from_rgb(0x1b, 0x10, 0x30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn gz(name: &str) -> Value {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join(name)).unwrap()).read_to_string(&mut text).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// Zwilling: der Plan des Probestücks (Betten → make_plan_tol) ist der Plan der App (reimportMatch.ts; Fälle der App
    /// aus reimport-cases und reimport.test.ts), Zahlen auf 1e-9
    #[test]
    fn same_plan_as_the_app() {
        let mut cases: Vec<Value> = gz("reimport-cases.json.gz")["plans"].as_array().unwrap().clone();
        let n0 = cases.len();
        cases.extend(gz("reimport-tests.json.gz").as_array().unwrap().iter().cloned());
        assert!(n0 >= 50 && cases.len() >= n0 + 30);
        for (i, c) in cases.iter().enumerate() {
            let job = &c["job"];
            let lists: Vec<Vec<Value>> = job["lists"].as_array().unwrap().iter().map(|l| l["shapes"].as_array().cloned().unwrap_or_default()).collect();
            let file = job["file"].as_array().cloned().unwrap_or_default();
            let tol = job["tol"].as_f64().unwrap_or(reimport::CURVE_TOL);
            let got = make_plan_tol(&lists, &file, job["source"].as_str().unwrap_or(""), tol, job["unit"].as_str() == Some("file"));
            assert!(near(&got, &c["want"]), "plan {i}");
            // die Vorgabe der Häkchen und die Zahl auf dem Knopf gehen ohne Fehler
            let ch = Choices::default_for(&got);
            let _ = todo(&got, &ch);
        }
    }
    /// Zahlen auf 1e-9, der Rest genau (Reihenfolge der Felder egal) – wie `same` in reimport.rs
    fn near(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                (x - y).abs() <= 1e-9 * (1.0 + x.abs())
            }
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| near(p, q)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| near(p, q))),
            _ => a == b,
        }
    }

    /// Zwilling: Ausführen über die Wahl des Probestücks (Choices → choicesForRust, Platzhalter) wie die App
    #[test]
    fn same_result_as_the_app() {
        let all = gz("reimportapply-cases.json.gz");
        let cases = all.as_array().unwrap();
        assert!(cases.len() >= 20);
        for c in cases {
            let job = &c["job"];
            let ch = &job["choices"];
            let set = |k: &str| ch[k].as_array().map(|a| a.iter().filter_map(Value::as_f64).map(|v| v as i64).collect()).unwrap_or_default();
            let choices = Choices {
                changed: ch["changed"].as_bool().unwrap_or(false),
                added: ch["added"].as_bool().unwrap_or(false),
                gone: ch["gone"].as_bool().unwrap_or(false),
                skip: set("skip"),
                off: set("off"),
                unclear: ch["unclear"].as_array().map(|a| a.iter().map(|e| (e[0].as_f64().unwrap() as i64, e[1].clone())).collect()).unwrap_or_default(),
                open_new: ch["openNew"].as_bool().unwrap_or(false),
            };
            let lists: Vec<Vec<Value>> = job["lists"].as_array().unwrap().iter().map(|l| l.as_array().cloned().unwrap_or_default()).collect();
            let ids: Vec<String> = job["ids"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let got = apply_with(&lists, &job["plan"], &choices, job["source"].as_str().unwrap_or(""), ids);
            assert!(crate::ornament::exact_diff(&got, &c["want"], "").is_none(), "{}: {:?}", c["name"], crate::ornament::exact_diff(&got, &c["want"], ""));
        }
    }

    #[test]
    fn choices_and_sources() {
        let plan = json!({ "different": false, "clusters": [{ "exact": false }], "items": [{ "id": 0, "kind": "gone", "cluster": 0 }, { "id": 1, "kind": "changed", "cluster": 0 }], "openNew": [] });
        let c = Choices::default_for(&plan);
        assert!(c.changed && c.added && !c.gone);
        assert_eq!(todo(&plan, &c), 1);
        let s = json!({ "id": "a", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "source": "teil.dxf" });
        assert!(can_reimport(&s));
        let mut img = s.clone();
        img["source"] = json!("bild.png");
        assert!(!can_reimport(&img));
        let mut p = Project::empty();
        p.shapes_mut().push(s);
        assert_eq!(known_sources(&p), vec![Known { name: "teil.dxf".into(), n: 1, beds: vec![0] }]);
    }

    /// Frage beim Import nur für Vektor-Dateien, die schon im Projekt stehen; geteilte Betten mit Stücken werden erkannt
    #[test]
    fn ask_and_split_beds() {
        let mut p = Project::empty();
        p.shapes_mut().push(json!({ "id": "a", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 10, "source": "teil.dxf" }));
        assert!(ask_on_import(&p, "teil.dxf"));
        assert!(!ask_on_import(&p, "anderes.dxf"));
        assert!(!ask_on_import(&p, "teil.png"));
        p.shapes_mut()[0]["source"] = json!("teil.stl");
        assert!(ask_on_import(&p, "teil.stl"), "3D models are re-imported like the app");
        assert!(split_beds(&p, [0]).is_empty());
        let k = p.add_bed();
        p.set_bed_field(0, "split", Some(json!({ "id": "s1", "seams": [] })));
        assert!(split_beds(&p, [0]).is_empty(), "no pieces made yet");
        p.set_bed_field(k, "piece", Some(json!({ "of": "s1", "name": "A1" })));
        assert_eq!(split_beds(&p, [0, 0, k]), vec![0]);
    }

    /// 3D-Modell neu einlesen (wie take → openReimportPanel mit mesh): Platte eingefügt, im Modell breiter gemacht →
    /// „geändert“ mit MESH_TOL; die Einstellungen vom letzten Mal (MeshCut) kommen aus dem `imp` der Formen
    #[test]
    fn model_reimport_like_the_app() {
        use crate::modelcore as mc;
        let tx = Texts::new("en");
        let stl = |w: f32| crate::modelcore::tests::stl_bytes(&crate::modelcore::tests::cube(0.0, 0.0, 0.0, w, 10.0, 5.0));
        let mut seed = 5u64;
        let cut_at = |m: &mc::Model| {
            let mut v = mc::Views::default();
            let (lo, hi) = v.range(&m.welded, "top");
            let s = v.slice(&m.welded, "top", mc::height_of(500.0, lo, hi)).unwrap();
            (s, lo)
        };
        let (m, _) = mc::read(&tx, "teil.stl", &stl(20.0)).unwrap();
        let (s, lo) = cut_at(&m);
        let o = mc::Origin { run: "r1".into(), cut: mc::cut_of("top", s.height - lo, 50.0, true, false), raw: false };
        let mut p = Project::empty();
        p.beds[0] = mc::slice_shapes(&s, 0.5, true, "teil.stl", &mut seed, &o);
        p.beds[0][0]["millingDepth"] = json!(4.5);
        // vorbelegt wie beim letzten Mal
        let last = p.beds[0].iter().find_map(|s| reimport::clean_imp(s.get("imp")).and_then(|i| i.m)).unwrap();
        assert_eq!((last["v"].as_str(), last["p"].as_f64(), last["holes"].as_bool(), last["feat"].as_bool()), (Some("top"), Some(50.0), Some(true), Some(false)));
        let (m2, _) = mc::read(&tx, "teil.stl", &stl(30.0)).unwrap();
        let w = crate::stlwin::StlWin::reimport(m2, "teil.stl".into(), vec![], Some(&last));
        assert_eq!(w.re.as_ref().map(|r| r.0.as_str()), Some("teil.stl"));
        let (s2, lo2) = cut_at(&w.model);
        let o2 = mc::Origin { run: "file".into(), cut: mc::cut_of("top", s2.height - lo2, 50.0, true, false), raw: true };
        let file = mc::slice_shapes(&s2, 0.5, true, "teil.stl", &mut seed, &o2);
        let plan = make_plan_tol(&p.beds, &file, "teil.stl", MESH_TOL, false);
        let kinds: Vec<&str> = plan["items"].as_array().unwrap().iter().map(kind).collect();
        assert_eq!(kinds, ["changed"], "{plan}");
        let r = apply(&p.beds, &plan, &Choices::default_for(&plan), "teil.stl", &mut seed);
        let s = &r["lists"][0][0];
        assert_eq!(s["millingDepth"], json!(4.5));
        let b = shapes::shape_bounds(s).unwrap();
        assert!(((b.max_x - b.min_x) / MM_TO_PX - 15.0).abs() < 0.2, "{s}");
    }

    /// Neu einlesen von Anfang an: Rechteck importieren, in der Datei breiter machen → „geändert“, nach dem Ausführen
    /// hat die Form die neue Breite und ihre Einstellung (Frästiefe) behalten
    #[test]
    fn reimport_keeps_settings() {
        let tx = Texts::new("en");
        let svg = |w: f64| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50"><rect x="10" y="10" width="{w}" height="10"/></svg>"#);
        let mut seed = 5u64;
        let out = crate::import::import(&tx, "teil.svg", svg(20.0).as_bytes(), [300.0, 200.0], &mut seed).unwrap();
        assert!(out.shapes[0].get("imp").is_some(), "imported shapes carry their origin record");
        let mut p = Project::empty();
        p.beds[0] = out.shapes;
        p.beds[0][0]["millingDepth"] = json!(4.5);
        let (file, _) = crate::import::read_for_reimport(&tx, "teil.svg", "teil.svg", svg(30.0).as_bytes(), &mut seed).unwrap();
        let plan = make_plan(&p.beds, &file, "teil.svg", false);
        let kinds: Vec<&str> = plan["items"].as_array().unwrap().iter().map(kind).collect();
        assert_eq!(kinds, ["changed"], "{plan}");
        let ch = Choices::default_for(&plan);
        let r = apply(&p.beds, &plan, &ch, "teil.svg", &mut seed);
        let s = &r["lists"][0][0];
        assert_eq!(s["millingDepth"], json!(4.5));
        let b = shapes::shape_bounds(s).unwrap();
        assert!(((b.max_x - b.min_x) / MM_TO_PX - 30.0).abs() < 1e-6, "{s}");
    }
}
