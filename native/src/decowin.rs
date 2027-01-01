//! ERHABENE SCHRIFT MIT GRAT und PROFILLEISTE im Probestück (Extras → Zier-Fräsen) – wie open_ridge / open_moulding in
//! src-ui/decoh.rs. Gerechnet wird mit deco.rs aus der App (unverändert eingebunden: ridge_plan, ridge_depth, ridge_curve,
//! mould_lines, mould_preview), der Rahmen des Programms mit facing.rs (gc_wrap) wie in der App.
//!  - Grat: stellt die ausgewählten geschlossenen Formen ein (auf der Linie, Tiefe, V-Stichel) und legt auf Wunsch eine
//!    Grund-Tasche darunter. Nichts geht an die Maschine.
//!  - Profilleiste: Bahnen entlang der ausgewählten Linien → „Als Job laden“ (Prüfungen in run.rs, es startet nichts),
//!    „G-Code speichern“ (Post-Prozessor wie die App) oder „Simulation“ (zeigt nur).
use crate::deco::{self, Pt as DPt, RidgeOpts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::project::MM_TO_PX;
use crate::shapes::{self, shape_to_paths, Pt};
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use eframe::egui::{self, pos2, vec2, Color32, Sense};
use serde_json::{json, Value};
use std::sync::mpsc;

pub const KEY_RIDGE: &str = "cnc_craft_ridge";
pub const KEY_MOULD: &str = "cnc_craft_moulding";
const MM: f64 = MM_TO_PX;
/// SAFE_Z in decoh.rs
const SAFE_Z: f64 = 5.0;
/// DEFAULT_PLUNGE in toolLibrary.ts
const DEFAULT_PLUNGE: f64 = 300.0;
/// MOULD_KINDS in src/deco/moulding.ts
pub const MOULD_KINDS: [&str; 8] = ["chamfer", "cove", "round", "ogee", "steps", "double", "groove", "bead"];
/// Texte des Programms (WRAP_TEXTS in gcWrap.ts)
const WRAP_TEXTS: [&str; 9] = ["gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];
/// mehr Zeilen kann das Fenster nicht laden (decoh.rs)
const MAX_LINES: usize = 500_000;

fn num(v: &Value, k: &str) -> f64 {
    crate::jobtext::js_number(v.get(k))
}
fn s(v: &Value, k: &str) -> String {
    v.get(k).map(crate::jobtext::js_string).unwrap_or_else(|| "undefined".into())
}
/// `!!v` in JavaScript
fn truthy(v: Option<&Value>) -> bool {
    shapes::truthy(v)
}
/// `+v.toFixed(d)`
fn fixn(v: f64, d: usize) -> f64 {
    to_fixed(v, d).parse::<f64>().unwrap_or(f64::NAN)
}

/// Eine Linie der Auswahl in mm (selection in decoh.rs): Form, Punkte, geschlossen
#[derive(Clone, Debug)]
pub struct Item {
    pub idx: usize,
    /// Kennung der Form: findet sie wieder, wenn sich die Zeichnung geändert hat, solange das Fenster offen ist
    pub id: String,
    pub pts: Vec<DPt>,
    pub closed: bool,
}

/// Ausgewählte Formen als Linien in mm (ohne Bilder und Sperrflächen); sel in der Reihenfolge der Formen
pub fn selection(all: &[Value], sel: &[usize]) -> Vec<Item> {
    let mut out = vec![];
    for &i in sel {
        let Some(sh) = all.get(i) else { continue };
        if sh["type"] == "image" || truthy(sh.get("keepOut")) {
            continue;
        }
        for p in shape_to_paths(sh) {
            if p.pts.len() <= 1 {
                continue;
            }
            // isClosedShape (shapeTransform.ts)
            let closed = p.closed && (sh["type"] == "circle" || sh["type"] == "rect" || (sh["type"] == "polyline" && truthy(sh.get("closed"))));
            out.push(Item { idx: i, id: sh["id"].as_str().unwrap_or("").to_string(), pts: p.pts.iter().map(|q| DPt { x: q.x / MM, y: q.y / MM }).collect(), closed });
        }
    }
    out
}

/// Gemerkte Werte über die Vorgaben legen (dialog in decoh.rs: nur gleiche Art, Zahlen nur endlich)
pub fn merge(mut o: Value, raw: Option<&str>) -> Value {
    if let Some(sv) = raw.filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str::<Value>(r).ok()).filter(|v| v.is_object()) {
        let keys: Vec<String> = o.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        for k in keys {
            let (Some(v), ov) = (sv.get(&k), &o[&k]) else { continue };
            let same = match (v, ov) {
                (Value::Number(n), Value::Number(_)) => n.as_f64().is_some_and(f64::is_finite),
                (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => true,
                _ => false,
            };
            if same {
                o[&k] = v.clone();
            }
        }
    }
    o
}

/// „Name · ØD“ wie tool_opts in decoh.rs
fn tool_label(t: &Value) -> String {
    format!("{} · Ø{}", crate::simtab::clean_line(&s(t, "name")), s(t, "diameter"))
}
fn tool_of<'a>(list: &'a [Value], id: &Value) -> Option<&'a Value> {
    list.iter().find(|t| t.get("id") == Some(id))
}

/// Zahl übernehmen wie das Fenster der App: nur endlich und in den Grenzen, sonst bleibt der alte Wert
fn take(o: &mut Value, k: &str, v: Option<f64>, lo: f64, hi: f64) -> bool {
    match v {
        Some(x) if x.is_finite() && x >= lo && x <= hi && o[k].as_f64() != Some(x) => {
            o[k] = json!(x);
            true
        }
        _ => false,
    }
}
fn field(ui: &mut egui::Ui, tx: &Texts, o: &mut Value, label: &str, tip: &str, k: &str, step: f64, lo: f64, hi: f64) -> bool {
    let tip = if tip.is_empty() { String::new() } else { tx.t(tip) };
    let v = crate::reliefwin::num_row(ui, &tx.t(label), &tip, o[k].as_f64().unwrap_or(f64::NAN), step, "mm");
    take(o, k, v, lo, hi)
}
fn pick(ui: &mut egui::Ui, id: &str, label: &str, cur: &mut Value, opts: &[(Value, String)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(TEXT));
        let shown = opts.iter().find(|o| &o.0 == cur).map(|o| o.1.clone()).unwrap_or_default();
        crate::controls::combo(id).selected_text(shown).width(170.0).show_ui(ui, |ui| {
            for (v, t) in opts {
                if ui.selectable_label(v == cur, t).clicked() && v != cur {
                    *cur = v.clone();
                    changed = true;
                }
            }
        });
    });
    changed
}
fn tool_opts(l: &[Value]) -> Vec<(Value, String)> {
    l.iter().map(|t| (t.get("id").cloned().unwrap_or(Value::Null), tool_label(t))).collect()
}
fn keep(key: &str, o: &Value) {
    let mut st = crate::natstore::Store::load();
    st.set(key, o.to_string());
    let _ = st.save();
}

/// Umrechnung mm → Bild (Fit in decoh.rs: Zeichnung einpassen)
struct Fit {
    k: f64,
    cx: f64,
    cy: f64,
    mx: f64,
    my: f64,
}
impl Fit {
    fn new(w: f64, h: f64, pts: &[DPt]) -> Fit {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pts {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        let k = ((w - 40.0) / (x1 - x0).max(1e-6)).min((h - 40.0) / (y1 - y0).max(1e-6));
        Fit { k, cx: w / 2.0, cy: h / 2.0, mx: (x0 + x1) / 2.0, my: (y0 + y1) / 2.0 }
    }
    fn at(&self, p: &DPt) -> (f64, f64) {
        (self.cx + (p.x - self.mx) * self.k, self.cy - (p.y - self.my) * self.k)
    }
}

/// Fläche zwischen einer Kurve oben und einer festen Unterkante, als Streifen (die Kurve muss nicht gewölbt sein)
fn area_under(p: &egui::Painter, top: &[(f32, f32)], bottom: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for w in top.windows(2) {
        let b = mesh.vertices.len() as u32;
        for q in [pos2(w[0].0, w[0].1), pos2(w[1].0, w[1].1), pos2(w[1].0, bottom), pos2(w[0].0, bottom)] {
            mesh.colored_vertex(q, color);
        }
        mesh.add_triangle(b, b + 1, b + 2);
        mesh.add_triangle(b, b + 2, b + 3);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Umrisse gerade-ungerade füllen (fill("evenodd")): Zeile für Zeile die Stücke zwischen den Kanten
pub fn fill_evenodd(p: &egui::Painter, loops: &[Vec<(f32, f32)>], color: Color32) {
    let (mut y0, mut y1) = (f32::INFINITY, f32::NEG_INFINITY);
    for l in loops {
        for q in l {
            y0 = y0.min(q.1);
            y1 = y1.max(q.1);
        }
    }
    if !y0.is_finite() || !y1.is_finite() {
        return;
    }
    let mut y = y0.floor() + 0.5;
    while y < y1 {
        let mut xs: Vec<f32> = vec![];
        for l in loops {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a.1 <= y) != (b.1 <= y) {
                    xs.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
        }
        xs.sort_by(f32::total_cmp);
        for c in xs.chunks(2) {
            if let [a, b] = c {
                p.line_segment([pos2(*a, y), pos2(*b, y)], egui::Stroke::new(1.0, color));
            }
        }
        y += 1.0;
    }
}

const CW: f64 = 560.0;
const CH: f64 = 400.0;

// =====================================================================
// ERHABENE SCHRIFT MIT GRAT
// =====================================================================

pub struct Ridge {
    pub o: Value,
    items: Vec<Item>,
    loops: Vec<Vec<DPt>>,
    nest: Vec<f64>,
    inr: f64,
    vs: Vec<Value>,
    es: Vec<Value>,
    saved: String,
}

/// Optionen für deco.rs (ridge_now in decoh.rs: Winkel, Spitze, Ø des V-Stichels, größte Tiefe)
pub fn ridge_opts(v: &Value, max: f64) -> RidgeOpts {
    RidgeOpts { angle: num(v, "angle"), tip_dia: num(v, "tipDia"), tool_dia: num(v, "diameter"), max_depth: max }
}

/// Fenster öffnen (open_ridge): Err = Text-Schlüssel für das Protokoll
pub fn open_ridge(mode: &str, all: &[Value], sel: &[usize], tools: &[Value], raw: Option<&str>) -> Result<Ridge, &'static str> {
    if mode != "mill" {
        return Err("deco.onlyMill");
    }
    let items: Vec<Item> = selection(all, sel).into_iter().filter(|i| i.closed).collect();
    if items.is_empty() {
        return Err("deco.needClosed");
    }
    let vs: Vec<Value> = tools.iter().filter(|x| x["type"] == "vbit" && num(x, "angle") > 0.0).cloned().collect();
    let es: Vec<Value> = tools.iter().filter(|x| matches!(x["type"].as_str(), Some("endmill" | "bullnose"))).cloned().collect();
    if vs.is_empty() || es.is_empty() {
        return Err("deco.ridgeTools");
    }
    let loops: Vec<Vec<DPt>> = items.iter().map(|i| i.pts.clone()).collect();
    let plan = deco::ridge_plan(&loops, &ridge_opts(&vs[0], 8.0));
    let inr = plan["inr"].as_f64().unwrap_or(f64::NAN);
    let nest: Vec<f64> = plan["nest"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
    let mut o = merge(json!({ "v": vs[0]["id"], "e": es[0]["id"], "max": 8, "ground": true, "margin": 8, "radius": 5 }), raw);
    if tool_of(&vs, &o["v"]).is_none() {
        o["v"] = vs[0]["id"].clone();
    }
    if tool_of(&es, &o["e"]).is_none() {
        o["e"] = es[0]["id"].clone();
    }
    let saved = o.to_string();
    Ok(Ridge { o, items, loops, nest, inr, vs, es, saved })
}

/// Dieselben Linien in der Zeichnung von jetzt (Stellen neu gesucht). None = eine fehlt oder liegt anders als beim Öffnen
pub fn find_again(all: &[Value], items: &[Item]) -> Option<Vec<Item>> {
    let mut at: Vec<usize> = vec![];
    for it in items {
        let i = all.iter().position(|s| !it.id.is_empty() && s["id"].as_str() == Some(&it.id) && !crate::project::not_shown(s))?;
        if !at.contains(&i) {
            at.push(i);
        }
    }
    let now = selection(all, &at);
    let same = now.len() == items.len() && now.iter().zip(items).all(|(a, b)| a.id == b.id && a.closed == b.closed && a.pts.len() == b.pts.len() && a.pts.iter().zip(&b.pts).all(|(p, q)| p.x == q.x && p.y == q.y));
    same.then_some(now)
}

/// Formen einstellen und die Grund-Tasche vorn einfügen (Ridge::ok). Gibt die neue Auswahl zurück (Stellen der Formen)
pub fn ridge_apply(all: &mut Vec<Value>, items: &[Item], nest: &[f64], loops: &[Vec<DPt>], depth: f64, o: &Value, seed: &mut u64) -> Vec<usize> {
    let z = -fixn(depth, 3);
    let ground = truthy(o.get("ground"));
    for (i, it) in items.iter().enumerate() {
        let Some(sh) = all.get_mut(it.idx) else { continue };
        sh["millingMode"] = json!("on-line");
        sh["millingDepth"] = json!(z);
        sh["toolId"] = o["v"].clone();
        if let Some(m) = sh.as_object_mut() {
            m.remove("flute");
            m.remove("tro");
        }
        // Loch im Buchstaben (o, e, a …): auch dort muss der Grund geräumt werden
        let mut rest: Vec<Value> = sh.get("ops").and_then(Value::as_array).map(|a| a.iter().filter(|x| x.get("ridge") != Some(&Value::Bool(true))).cloned().collect()).unwrap_or_default();
        if ground && nest.get(i).is_some_and(|n| n % 2.0 == 1.0) {
            rest.push(json!({ "kind": "pocket", "toolId": o["e"], "depth": z, "ridge": true }));
            sh["ops"] = json!(rest);
        } else if !rest.is_empty() {
            sh["ops"] = json!(rest);
        } else if let Some(m) = sh.as_object_mut() {
            m.remove("ops");
        }
    }
    let mut added = vec![];
    if ground {
        let pts: Vec<&DPt> = loops.iter().flatten().collect();
        let mg = num(o, "margin");
        let x0 = pts.iter().fold(f64::INFINITY, |a, q| a.min(q.x)) - mg;
        let y0 = pts.iter().fold(f64::INFINITY, |a, q| a.min(q.y)) - mg;
        let x1 = pts.iter().fold(f64::NEG_INFINITY, |a, q| a.max(q.x)) + mg;
        let y1 = pts.iter().fold(f64::NEG_INFINITY, |a, q| a.max(q.y)) + mg;
        let r = num(o, "radius").min((x1 - x0) / 2.0).min((y1 - y0) / 2.0) * MM;
        let rect: Vec<Pt> = shapes::make_rect_points(x0 * MM, y0 * MM, x1 * MM, y1 * MM, r);
        let mut bg = crate::edit::polyline(seed, &rect, true, "pocket");
        bg["millingDepth"] = json!(z);
        bg["toolId"] = o["e"].clone();
        added.push(bg);
    }
    let n = added.len();
    all.splice(0..0, added);
    let mut out: Vec<usize> = (0..n).collect();
    for it in items {
        if !out.contains(&(it.idx + n)) {
            out.push(it.idx + n);
        }
    }
    out
}

pub enum RidgeAct {
    None,
    Close,
    Apply(f64),
}

impl Ridge {
    fn v(&self) -> Value {
        tool_of(&self.vs, &self.o["v"]).cloned().unwrap_or(Value::Null)
    }
    fn e(&self) -> Value {
        tool_of(&self.es, &self.o["e"]).cloned().unwrap_or(Value::Null)
    }
    /// Tiefenplan zu den jetzigen Werten (ridge_check: hängt nur am Innenabstand)
    pub fn plan(&self) -> Value {
        deco::ridge_depth(self.inr, &ridge_opts(&self.v(), num(&self.o, "max")))
    }
    /// Text unter der Vorschau und Warnungen (refresh in decoh.rs)
    pub fn notes(&self, tx: &Texts) -> (String, Vec<String>) {
        let p = self.plan();
        let depth = num(&p, "depth");
        let mut warn = vec![];
        if num(&p, "flat") > 0.05 {
            let key = if truthy(p.get("coneLimit")) { "deco.warnCone" } else { "deco.warnFlat" };
            warn.push(tx.tv(key, &[("f", to_fixed(num(&p, "flat"), 2)), ("d", to_fixed(num(&p, "full"), 2))]));
        }
        if !truthy(self.o.get("ground")) {
            warn.push(tx.t("deco.warnNoGround"));
        } else if num(&self.o, "margin") < num(&self.e(), "diameter") {
            warn.push(tx.tv("deco.warnMargin", &[("d", s(&self.e(), "diameter"))]));
        }
        (tx.tv("deco.ridgeInfo", &[("d", to_fixed(depth, 2)), ("w", to_fixed(2.0 * self.inr, 2))]), warn)
    }

    fn draw(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(CW as f32, CH as f32), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6, Color32::from_rgb(0x16, 0x16, 0x1c));
        let at = |x: f64, y: f64| (rect.min.x + x as f32, rect.min.y + y as f32);
        // oben: Umrisse; unten: Schnitt durch die dickste Stelle
        let all: Vec<DPt> = self.loops.iter().flatten().copied().collect();
        let f = Fit::new(CW, CH * 0.6, &all);
        let rings: Vec<Vec<(f32, f32)>> = self.loops.iter().map(|l| l.iter().map(|q| { let (x, y) = f.at(q); at(x, y) }).collect()).collect();
        fill_evenodd(&p, &rings, Color32::from_rgb(0xc9, 0xa3, 0x6a));
        for r in &rings {
            let mut pts: Vec<egui::Pos2> = r.iter().map(|q| pos2(q.0, q.1)).collect();
            if let Some(&f0) = pts.first() {
                pts.push(f0);
            }
            p.add(egui::Shape::line(pts, egui::Stroke::new(2.0, Color32::from_rgb(0xff, 0xd2, 0x3c))));
        }
        let v = self.v();
        let plan = self.plan();
        let inr = self.inr;
        let depth = num(&plan, "depth");
        let span = inr + 2f64.max(inr * 0.6);
        let k = ((CW - 80.0) / (2.0 * span)).min(CH * 0.3 / 1f64.max(depth * 1.3));
        let (x0, ytop) = (CW / 2.0, CH * 0.68);
        let z = |z: f64| ytop - z * k;
        // die Höhen rechnet deco.rs (ridge_curve)
        let zs = deco::ridge_curve(inr, span, depth, num(&v, "angle"), num(&v, "tipDia"), 200);
        let mut top = vec![at(x0 - span * k, z(-depth))];
        for (i, zi) in zs.iter().enumerate() {
            let x = -span + 2.0 * span * i as f64 / 200.0;
            let zv = if zi.is_finite() { *zi } else { -depth };
            top.push(at(x0 + x * k, z(zv)));
        }
        if top.iter().all(|q| q.0.is_finite() && q.1.is_finite()) {
            area_under(&p, &top, rect.min.y + (CH - 10.0) as f32, Color32::from_rgb(0x8a, 0x62, 0x38));
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> RidgeAct {
        let mut act = RidgeAct::None;
        let mut open = true;
        let (info, warn) = self.notes(tx);
        let depth = num(&self.plan(), "depth");
        crate::theme::window(format!("🏔 {}", tx.t("deco.ridge"))).id(egui::Id::unique("native-ridge")).open(&mut open).collapsible(false).resizable(false).default_width(880.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(290.0);
                    ui.add(egui::Label::new(egui::RichText::new(crate::texts::plain(&tx.t("deco.ridgeHint"))).color(MUTED)).wrap());
                    let vo = tool_opts(&self.vs);
                    pick(ui, "rg-v", &tx.t("deco.vbit"), &mut self.o["v"], &vo);
                    field(ui, tx, &mut self.o, "deco.maxDepth", "", "max", 0.1, 0.2, 60.0);
                    let mut g = truthy(self.o.get("ground"));
                    if crate::controls::check(ui, &mut g, tx.t("deco.ground")).changed() {
                        self.o["ground"] = json!(g);
                    }
                    if g {
                        let eo = tool_opts(&self.es);
                        pick(ui, "rg-e", &tx.t("deco.groundTool"), &mut self.o["e"], &eo);
                        field(ui, tx, &mut self.o, "deco.margin", "", "margin", 1.0, 0.0, 200.0);
                        field(ui, tx, &mut self.o, "deco.corner", "", "radius", 1.0, 0.0, 100.0);
                    }
                });
                ui.vertical(|ui| {
                    self.draw(ui);
                    ui.label(egui::RichText::new(&info).color(TEXT));
                    for w in &warn {
                        ui.label(egui::RichText::new(format!("⚠ {w}")).color(WARNING));
                    }
                });
            });
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("deco.apply"), depth > 0.05, |_| {});
            if k {
                act = RidgeAct::Apply(depth);
            }
            if c {
                act = RidgeAct::Close;
            }
        });
        // Werte merken wie das Fenster der App (bei jeder Änderung)
        let txt = self.o.to_string();
        if txt != self.saved {
            keep(KEY_RIDGE, &self.o);
            self.saved = txt;
        }
        if !open {
            act = RidgeAct::Close;
        }
        act
    }
}

// =====================================================================
// PROFILLEISTE
// =====================================================================

pub struct Mould {
    pub o: Value,
    paths: Vec<Item>,
    any_open: bool,
    tools: Vec<Value>,
    saved: String,
    /// Ergebnis (mould_check) zu einem Auftrag (Schlüssel)
    done: Option<(String, Value)>,
    running: Option<String>,
    rx: Option<mpsc::Receiver<(String, Value)>>,
    look: Option<(String, Value)>,
    /// Zeichnung beim Öffnen (run::fingerprint): aus ihr stammen die Linien
    pub print: String,
}

pub const MOULD_TOOL_TYPES: [&str; 4] = ["ball", "taper", "endmill", "bullnose"];

pub fn open_mould(mode: &str, all: &[Value], sel: &[usize], tools: &[Value], raw: Option<&str>) -> Result<Mould, &'static str> {
    if mode != "mill" {
        return Err("deco.onlyMill");
    }
    let paths = selection(all, sel);
    if paths.is_empty() {
        return Err("deco.needLine");
    }
    let tl: Vec<Value> = tools.iter().filter(|x| MOULD_TOOL_TYPES.contains(&x["type"].as_str().unwrap_or(""))).cloned().collect();
    if tl.is_empty() {
        return Err("face.noTool");
    }
    let any_open = paths.iter().any(|p| !p.closed);
    let first = tl.iter().find(|x| x["type"] == "ball").unwrap_or(&tl[0]);
    let mut o = merge(
        json!({ "kind": "ogee", "side": "1", "width": 15, "height": 8, "tool": first["id"], "over": 0, "rough": 0, "down": 0, "allow": 0.3 }),
        raw,
    );
    if !MOULD_KINDS.contains(&o["kind"].as_str().unwrap_or("")) {
        o["kind"] = json!("ogee");
    }
    if o["side"] != "-1" {
        o["side"] = json!("1");
    }
    if tool_of(&tl, &o["tool"]).is_none() {
        o["tool"] = tl[0]["id"].clone();
    }
    let pos = |k: &str| num(&o, k) > 0.0;
    if !pos("over") || !pos("rough") || !pos("down") {
        let t = tool_of(&tl, &o["tool"]).cloned().unwrap_or(Value::Null);
        mould_defaults(&mut o, &t);
    }
    let saved = o.to_string();
    Ok(Mould { o, paths, any_open, tools: tl, saved, done: None, running: None, rx: None, look: None, print: String::new() })
}

/// Vorgaben zum Fräser (defaults in decoh.rs)
pub fn mould_defaults(o: &mut Value, x: &Value) {
    let sd = crate::reliefcam::step_dia(x);
    let ball = crate::reliefcam::is_ball_tip(x);
    o["over"] = json!(fixn(sd * if ball { 0.1 } else { 0.3 }, 2));
    o["rough"] = json!(fixn(sd * 0.4, 2));
    let sz = x.get("stepZ");
    o["down"] = json!(fixn(if truthy(sz) { num(x, "stepZ") } else { 1.0 }, 2));
}

/// Fräserform für deco.rs (tool_spec in decoh.rs; was fehlt, fehlt auch hier)
fn tool_spec(x: &Value) -> Value {
    let mut m = serde_json::Map::new();
    for k in ["type", "diameter", "angle", "tipDia", "cornerR"] {
        if let Some(v) = x.get(k) {
            m.insert(k.into(), v.clone());
        }
    }
    Value::Object(m)
}

/// Auftrag für mould_check (mould_in in decoh.rs, ohne toolId)
pub fn mould_job(paths: &[Item], o: &Value, x: &Value) -> Value {
    let r = crate::reliefcam::cut_diameter(x) / 2.0;
    let fr = x.get("feedrate");
    let feed = if truthy(fr) { fr.cloned().unwrap_or(json!(800)) } else { json!(800) };
    let plunge = match x.get("plungeFeed") {
        None | Some(Value::Null) => json!(DEFAULT_PLUNGE),
        Some(v) => v.clone(),
    };
    let side = if o["side"] == "-1" { -1 } else { 1 };
    let paths: Vec<Value> = paths.iter().map(|p| json!({ "pts": p.pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>(), "closed": p.closed })).collect();
    json!({
        "paths": paths, "side": side,
        "opts": { "kind": o["kind"], "width": o["width"], "height": o["height"], "R": r, "roughOver": o["rough"], "finishOver": o["over"], "stepDown": o["down"], "allowance": o["allow"] },
        "tool": tool_spec(x), "feed": feed, "plunge": plunge, "safeZ": SAFE_Z,
    })
}

/// Bahnen rechnen (mould_check); kein lesbarer Auftrag = null wie ohne Antwort
pub fn mould_check(job: &Value) -> Value {
    match serde_json::from_value::<deco::MouldJob>(job.clone()) {
        Ok(j) => deco::mould_lines(&j),
        Err(_) => Value::Null,
    }
}

/// Das ganze Programm (gcode_of in decoh.rs: gc_wrap um die Zeilen). None = die App gibt hier einen Fehler
pub fn mould_gcode(r: &Value, job: &Value, x: &Value, spindle: &str, tx: &Texts) -> Option<String> {
    let mut texts = serde_json::Map::new();
    for k in std::iter::once("deco.gcMould").chain(WRAP_TEXTS) {
        texts.insert(k.into(), json!(crate::jobtext::ascii(&tx.gc_raw(k))));
    }
    let rpm = x.get("rpm");
    let rpm = js_round(if truthy(rpm) { num(x, "rpm") } else { 12000.0 });
    let a = json!({
        "texts": texts,
        "head": { "key": "deco.gcMould", "vals": [["w", job["opts"]["width"]], ["h", job["opts"]["height"]]] },
        "name": crate::jobtext::ascii(&s(x, "name")),
        "d": x.get("diameter").cloned().unwrap_or(Value::Null),
        "rpm": rpm,
        "spindle": spindle,
        "lines": r["lines"],
    });
    crate::facing::wrap_json(&a).ok().and_then(|g| g["g"].as_str().map(String::from))
}

pub enum MouldAct {
    None,
    Close,
    Load(String),
    Save(String),
    Sim(String),
}

/// Ergebnis brauchbar zum Laden (cut > 0, nicht zu viele Zeilen)
fn usable(r: &Value) -> bool {
    num(r, "cut") > 0.0 && r["lines"].as_array().is_some_and(|l| l.len() <= MAX_LINES)
}

impl Mould {
    pub fn tool(&self) -> Value {
        tool_of(&self.tools, &self.o["tool"]).cloned().unwrap_or(Value::Null)
    }
    pub fn job(&self) -> Value {
        mould_job(&self.paths, &self.o, &self.tool())
    }
    /// Der Auftrag ohne die Linien: die bleiben, solange das Fenster offen ist, und können sehr viele Punkte haben
    fn values(&self) -> Value {
        mould_job(&[], &self.o, &self.tool())
    }
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() {
                self.done = Some(r);
                self.running = None;
                self.rx = None;
            }
        }
        let k = self.values().to_string();
        if self.running.is_none() && self.done.as_ref().is_none_or(|d| d.0 != k) {
            let job = self.job();
            let (txc, rx) = mpsc::channel();
            let (ctx2, k2) = (ctx.clone(), k.clone());
            std::thread::spawn(move || {
                let r = mould_check(&job);
                let _ = txc.send((k2, r));
                ctx2.request_repaint();
            });
            self.running = Some(k);
            self.rx = Some(rx);
        }
    }
    fn ready(&self) -> Option<&Value> {
        let k = self.values().to_string();
        self.done.as_ref().filter(|d| d.0 == k).map(|d| &d.1).filter(|r| usable(r))
    }
    /// Text und Warnungen (show_mould in decoh.rs)
    fn notes(&self, r: &Value, tx: &Texts) -> (String, Vec<String>) {
        let x = self.tool();
        let job = self.values();
        let feed = num(&job, "feed");
        let mut warn = vec![];
        let lines_n = r["lines"].as_array().map_or(0, Vec::len);
        let fl = num(&x, "fluteLen");
        if fl > 0.0 && num(&job["opts"], "height") > fl {
            warn.push(tx.tv("deco.warnFlute", &[("l", s(&x, "fluteLen"))]));
        }
        if truthy(r.get("lost")) {
            warn.push(tx.tv("deco.warnLost", &[("n", s(r, "lost"))]));
        }
        if lines_n > MAX_LINES {
            warn.push(tx.t("deco.tooMany"));
        }
        let (cut, air) = (num(r, "cut"), num(r, "air"));
        let info = if cut > 0.0 {
            tx.tv("deco.mouldInfo", &[("l", to_fixed(cut / 1000.0, 1)), ("m", js_num(1f64.max(js_round(cut / feed + air / 3000.0))))])
        } else {
            tx.t("deco.empty")
        };
        (info, warn)
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(CW as f32, CH as f32), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6, Color32::from_rgb(0x16, 0x16, 0x1c));
        let job = self.values();
        let rr = num(&job["opts"], "R");
        let height = num(&self.o, "height");
        let u0 = -rr - 4.0;
        let u1 = num(&self.o, "width") + rr + 6.0;
        let k = ((CW - 60.0) / (u1 - u0)).min((CH - 120.0) / (height + 6.0));
        let xf = |u: f64| rect.min.x + (30.0 + (u - u0) * k) as f32;
        let zf = |z: f64| rect.min.y + (60.0 - z * k) as f32;
        // Oberfläche nach dem Schlichten und das Profil, soweit der Fräser hinkommt (mould_preview) – nur neu, wenn sich etwas ändert
        let look = json!({ "opts": job["opts"], "tool": job["tool"] });
        let lk = format!("{look}|{u0}|{u1}");
        if self.look.as_ref().is_none_or(|l| l.0 != lk) {
            let pv = serde_json::from_value::<deco::MouldLook>(look).map(|l| deco::mould_preview(&l, u0, u1, 500)).unwrap_or(Value::Null);
            self.look = Some((lk, pv));
        }
        let pv = &self.look.as_ref().unwrap().1;
        let area = |zs: &Value, color: Color32| {
            let Some(a) = zs.as_array().filter(|a| a.len() == 501) else { return };
            let top: Vec<(f32, f32)> = a.iter().enumerate().map(|(i, z)| (xf(u0 + (u1 - u0) * i as f64 / 500.0), zf(z.as_f64().unwrap_or(f64::NAN)))).collect();
            if top.iter().all(|q| q.0.is_finite() && q.1.is_finite()) {
                area_under(&p, &top, zf(-height - 5.0), color);
            }
        };
        area(&pv["left"], Color32::from_rgb(0xd0, 0x64, 0x3c)); // bleibt stehen (der Fräser kommt nicht hin)
        area(&pv["want"], Color32::from_rgb(0xc9, 0xa3, 0x6a)); // gewünschtes Profil
        let dash = [pos2(xf(0.0), zf(3.0)), pos2(xf(0.0), zf(-height - 5.0))];
        p.extend(egui::Shape::dashed_line(&dash, egui::Stroke::new(1.0, Color32::from_rgb(0xff, 0xd2, 0x3c)), 6.0, 5.0));
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, spindle: impl Fn() -> String) -> MouldAct {
        self.step(ctx);
        let mut act = MouldAct::None;
        let mut open = true;
        crate::theme::window(tx.t("deco.moulding")).id(egui::Id::unique("native-moulding")).open(&mut open).collapsible(false).resizable(false).default_width(880.0).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(290.0);
                    let kinds: Vec<(Value, String)> = MOULD_KINDS.iter().map(|k| (json!(k), tx.t(&format!("deco.md.{k}")))).collect();
                    pick(ui, "md-kind", &tx.t("deco.section"), &mut self.o["kind"], &kinds);
                    let sides: Vec<(Value, String)> = if self.any_open {
                        vec![(json!("1"), tx.t("deco.left")), (json!("-1"), tx.t("deco.right"))]
                    } else {
                        vec![(json!("1"), tx.t("deco.outside")), (json!("-1"), tx.t("deco.inside"))]
                    };
                    pick(ui, "md-side", &tx.t("deco.side"), &mut self.o["side"], &sides);
                    field(ui, tx, &mut self.o, "deco.width", "", "width", 0.1, 0.5, 200.0);
                    field(ui, tx, &mut self.o, "deco.depth", "", "height", 0.1, 0.2, 100.0);
                    let to = tool_opts(&self.tools);
                    if pick(ui, "md-tool", &tx.t("pcb.tool"), &mut self.o["tool"], &to) {
                        let t = self.tool();
                        mould_defaults(&mut self.o, &t);
                    }
                    field(ui, tx, &mut self.o, "c3d.stepDown", "", "down", 0.1, 0.05, 50.0);
                    field(ui, tx, &mut self.o, "deco.roughOver", "", "rough", 0.1, 0.05, 50.0);
                    field(ui, tx, &mut self.o, "deco.finishOver", "deco.finishOverTip", "over", 0.05, 0.02, 20.0);
                    field(ui, tx, &mut self.o, "deco.allow", "", "allow", 0.1, 0.0, 5.0);
                    ui.add(egui::Label::new(egui::RichText::new(crate::texts::plain(&tx.t("deco.mouldHint"))).color(MUTED)).wrap());
                });
                ui.vertical(|ui| {
                    self.draw(ui);
                    let k = self.values().to_string();
                    match self.done.as_ref().filter(|d| d.0 == k) {
                        None => {
                            ui.label(egui::RichText::new(tx.t("rlf.building")).color(MUTED));
                        }
                        Some((_, r)) => {
                            let (info, warn) = self.notes(r, tx);
                            ui.label(egui::RichText::new(info).color(TEXT));
                            for w in warn {
                                ui.label(egui::RichText::new(format!("⚠ {w}")).color(WARNING));
                            }
                        }
                    }
                });
            });
            let ok = self.ready().is_some();
            let text = |me: &Self| me.ready().and_then(|r| mould_gcode(r, &me.values(), &me.tool(), &spindle(), tx));
            let (mut save, mut sim) = (false, false);
            let (c, load) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("c3d.load"), ok, |ui| {
                save = crate::pagelook::button(ui, &tx.t("c3d.save"), false, false, ok).clicked();
                sim = crate::pagelook::button(ui, &tx.t("nat.c3d.sim"), false, false, ok).on_hover_text(tx.t("nat.c3d.simTip")).clicked();
            });
            if load {
                if let Some(g) = text(self) {
                    act = MouldAct::Load(g);
                }
            }
            if save {
                if let Some(g) = text(self) {
                    act = MouldAct::Save(g);
                }
            }
            if sim {
                if let Some(g) = text(self) {
                    act = MouldAct::Sim(g);
                }
            }
            if c {
                act = MouldAct::Close;
            }
        });
        let txt = self.o.to_string();
        if txt != self.saved {
            keep(KEY_MOULD, &self.o);
            self.saved = txt;
        }
        if !open {
            act = MouldAct::Close;
        }
        act
    }
}

// =====================================================================
// Anschluss an das Programm
// =====================================================================

#[derive(Default)]
pub struct DecoWin {
    ridge: Option<Ridge>,
    mould: Option<Mould>,
}

impl crate::App {
    fn deco_sel(&self) -> Vec<usize> {
        crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect()
    }
    fn deco_tools(&self) -> Vec<Value> {
        let st = crate::settings::Settings::load();
        crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_mill()
    }
    /// „ridge“ / „moulding“ aus der Extras-Tafel oder dem Kontextmenü
    pub(crate) fn deco_open(&mut self, name: &str) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        let sel = self.deco_sel();
        let tools = self.deco_tools();
        let st = crate::settings::Settings::load();
        let r = if name == "ridge" {
            open_ridge(&mode, self.project.shapes(), &sel, &tools, st.get(KEY_RIDGE).as_deref()).map(|w| self.ex.deco.ridge = Some(w))
        } else {
            open_mould(&mode, self.project.shapes(), &sel, &tools, st.get(KEY_MOULD).as_deref()).map(|w| self.ex.deco.mould = Some(Mould { print: crate::run::fingerprint(&self.project), ..w }))
        };
        if let Err(k) = r {
            self.log(self.tx.t(k));
        }
    }

    pub(crate) fn deco_windows(&mut self, ctx: &egui::Context) {
        if let Some(mut w) = self.ex.deco.ridge.take() {
            match w.ui(ctx, &self.tx) {
                RidgeAct::None => self.ex.deco.ridge = Some(w),
                RidgeAct::Close => {}
                RidgeAct::Apply(depth) => {
                    // die Zeichnung ist bedienbar geblieben: gelöscht, verschoben oder ein anderes Bett gewählt?
                    let Some(items) = find_again(self.project.shapes(), &w.items) else {
                        self.log(self.tx.t("deco.changed"));
                        return;
                    };
                    w.items = items;
                    self.ed.change(&mut self.project, |all, sel, seed| {
                        let got = ridge_apply(all, &w.items, &w.nest, &w.loops, depth, &w.o, seed);
                        *sel = got.into_iter().collect();
                    });
                    self.refresh(false);
                    self.log(self.tx.tv("deco.ridgeDone", &[("d", to_fixed(depth, 2))]));
                }
            }
        }
        if let Some(mut w) = self.ex.deco.mould.take() {
            // Drehrichtung wie spindleCode("M3"): erst beim Laden oder Speichern lesen
            let spindle = || if crate::settings::Settings::load().get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4".to_string() } else { "M3".to_string() };
            match w.ui(ctx, &self.tx, spindle) {
                MouldAct::None => self.ex.deco.mould = Some(w),
                MouldAct::Close => {}
                MouldAct::Load(g) => {
                    let name = self.tx.t("deco.moulding");
                    if self.load_text_job_of(&name, &g, w.print.clone()) {
                        self.log(self.tx.t("deco.mouldLoaded"));
                    } else {
                        self.ex.deco.mould = Some(w);
                    }
                }
                MouldAct::Save(g) => {
                    let post = crate::gcode::ActivePost::of(&crate::settings::Settings::load(), true);
                    self.save_posted(&g, &post, "moulding.gcode");
                    self.ex.deco.mould = Some(w);
                }
                MouldAct::Sim(g) => {
                    let name = self.tx.t("deco.moulding");
                    self.sim_load_text(&name, g);
                    self.st.page = crate::shell::Page::Sim;
                    self.ex.deco.mould = Some(w);
                }
            }
        }
    }
}

#[cfg(test)]
mod twins {
    use super::*;
    use crate::gcode::{posted_text, ActivePost, Job};
    use crate::project::Project;
    use crate::settings::Settings;

    fn first_diff(a: &str, b: &str) -> String {
        let at = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
        format!("line {} (native {:?}, app {:?}; {} / {} lines)", at + 1, a.lines().nth(at), b.lines().nth(at), a.lines().count(), b.lines().count())
    }
    /// Zahlen wie nach JSON.stringify/parse (z. B. -0 → 0)
    /// Zahlen als f64 auf beiden Seiten (JavaScript kennt nur eine Art Zahl)
    fn rt(v: Value) -> Value {
        match v {
            Value::Number(n) => json!(n.as_f64().unwrap()),
            Value::Array(a) => Value::Array(a.into_iter().map(rt).collect()),
            Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, rt(v))).collect()),
            v => v,
        }
    }

    /// Fälle mit Kreisen bzw. Bögen: Winkelfunktionen von libm gegen node (jsmath.rs) – einzelne Punkte weichen in der
    /// letzten Stelle ab. Gemessen (13.12.2026): größte Abweichung relativ MEASURED, Grenze LOOSE_TOL
    const LOOSE: [&str; 2] = ["ridge-margin-corner-fr", "mould-bead-inside-taper-linuxcnc"];
    const LOOSE_TOL: f64 = 1e-13;

    /// größte relative Abweichung zweier gleich gebauter Werte (None = anders gebaut)
    fn max_rel(a: &Value, b: &Value) -> Option<f64> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64()?, y.as_f64()?);
                Some((x - y).abs() / (1.0 + x.abs()))
            }
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).try_fold(0.0f64, |m, (p, q)| Some(m.max(max_rel(p, q)?))),
            (Value::Object(x), Value::Object(y)) if x.len() == y.len() => x.iter().try_fold(0.0f64, |m, (k, p)| Some(m.max(max_rel(p, y.get(k)?)?))),
            _ => (a == b).then_some(0.0),
        }
    }

    /// gleich – bei LOOSE-Fällen bis auf LOOSE_TOL
    fn same(name: &str, a: &Value, b: &Value) -> bool {
        let (a, b) = (rt(a.clone()), rt(b.clone()));
        if LOOSE.contains(&name) {
            let m = max_rel(&a, &b);
            if m.is_some_and(|m| m > 0.0) {
                eprintln!("{name}: max relative difference {m:?}");
            }
            m.is_some_and(|m| m <= LOOSE_TOL)
        } else {
            a == b
        }
    }

    /// Fenster, Bahnen, Programm und gespeicherte Datei Zeichen für Zeichen wie die App (native/tests/deco-fixtures.ts)
    #[test]
    fn same_ridge_and_moulding_as_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/deco-twins.json")).expect("recorded results in native/tests/fixtures");
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(all.len() >= 9);
        let mut bad: Vec<String> = vec![];
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let st = Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect());
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let project = Project::empty();
            let tools = Job { project: &project, settings: &st, tx: &tx, grbl: None }.tools_mill();
            if rt(json!(tools)) != rt(c["tools"].clone()) {
                bad.push(format!("{name}: tools differ"));
                continue;
            }
            let shapes: Vec<Value> = c["shapes"].as_array().unwrap().clone();
            let sel: Vec<usize> = c["sel"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            let stored = c.get("stored").map(|v| v.to_string());
            if c["kind"] == "ridge" {
                let w = match open_ridge("mill", &shapes, &sel, &tools, stored.as_deref()) {
                    Ok(w) => w,
                    Err(e) => {
                        bad.push(format!("{name}: {e}"));
                        continue;
                    }
                };
                if rt(w.o.clone()) != rt(c["o"].clone()) || rt(json!(w.inr)) != rt(c["inr"].clone()) || rt(json!(w.nest)) != rt(c["nest"].clone()) {
                    bad.push(format!("{name}: window values {} / app {} {} {}", w.o, c["o"], c["inr"], c["nest"]));
                    continue;
                }
                let plan = w.plan();
                if rt(plan.clone()) != rt(c["plan"].clone()) {
                    bad.push(format!("{name}: plan {plan} / app {}", c["plan"]));
                    continue;
                }
                let depth = num(&plan, "depth");
                let mut out = shapes.clone();
                let mut seed = 7u64;
                let got = ridge_apply(&mut out, &w.items, &w.nest, &w.loops, depth, &w.o, &mut seed);
                if truthy(w.o.get("ground")) {
                    out[0]["id"] = json!("NEW");
                }
                if !same(name, &json!(out), &c["shapesOut"]) {
                    bad.push(format!("{name}: shapes {:?}", crate::ornament::exact_diff(&rt(json!(out)), &rt(c["shapesOut"].clone()), "")));
                }
                if json!(got) != c["selOut"] {
                    bad.push(format!("{name}: selection {got:?} / app {}", c["selOut"]));
                }
                if tx.tv("deco.ridgeDone", &[("d", to_fixed(depth, 2))]) != c["done"] {
                    bad.push(format!("{name}: message differs"));
                }
                continue;
            }
            let w = match open_mould("mill", &shapes, &sel, &tools, stored.as_deref()) {
                Ok(w) => w,
                Err(e) => {
                    bad.push(format!("{name}: {e}"));
                    continue;
                }
            };
            if rt(w.o.clone()) != rt(c["o"].clone()) {
                bad.push(format!("{name}: values {} / app {}", w.o, c["o"]));
                continue;
            }
            let job = w.job();
            if !same(name, &job, &c["job"]) {
                bad.push(format!("{name}: job {:?}", crate::ornament::exact_diff(&rt(job.clone()), &rt(c["job"].clone()), "")));
                continue;
            }
            let r = mould_check(&job);
            let got = json!([r["cut"], r["air"], r["lost"], r["lines"].as_array().map_or(0, Vec::len)]);
            let want = json!([c["cut"], c["air"], c["lost"], c["lineCount"]]);
            if rt(got.clone()) != rt(want.clone()) {
                bad.push(format!("{name}: paths {got} / app {want}"));
                continue;
            }
            let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
            let g = mould_gcode(&r, &job, &w.tool(), spindle, &tx).unwrap();
            let want = c["gcode"].as_str().unwrap();
            if g != want {
                bad.push(format!("{name}: G-code {}", first_diff(&g, want)));
                continue;
            }
            let post = ActivePost::of(&st, true);
            let mut log = vec![];
            let file = posted_text(&g, &post, &tx, &mut log);
            match (file.as_deref(), c["file"].as_str()) {
                (Some(a), Some(b)) if a != b => bad.push(format!("{name}: file {}", first_diff(a, b))),
                (a, b) if a.is_some() != b.is_some() => bad.push(format!("{name}: file refused differently")),
                _ => {}
            }
            if json!(log) != c["fileLog"] || json!(post.extensions()) != c["exts"] || json!(post.file_name("moulding.gcode")) != c["fileName"] {
                bad.push(format!("{name}: file log, extensions or name differ"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The drawing changed while the window was open: moved up in the list is fine, gone or moved on the bed is not
    #[test]
    fn lines_are_found_again_by_their_id() {
        let sq = |id: &str, x: f64| serde_json::json!({ "id": id, "type": "polyline", "closed": true, "x": x, "y": 0, "w": 60, "h": 60,
            "points": [{ "x": x, "y": 0 }, { "x": x + 60.0, "y": 0 }, { "x": x + 60.0, "y": 60 }, { "x": x, "y": 60 }] });
        let all = vec![sq("a", 0.0), sq("b", 100.0), sq("c", 200.0)];
        let items = selection(&all, &[1, 2]);
        assert_eq!(items.len(), 2);
        let again = find_again(&all[1..], &items).unwrap();
        assert_eq!(again.iter().map(|i| i.idx).collect::<Vec<_>>(), [0, 1]);
        assert!(find_again(&all[..2], &items).is_none(), "c is gone");
        assert!(find_again(&[sq("b", 101.0), sq("c", 200.0)], &items).is_none(), "b was moved");
    }
}
