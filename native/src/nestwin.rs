//! VERSCHACHTELN im Probestück (Extras → „Verschachteln“) – Fenster wie nest_open in src-ui/cmdw.rs, Ablauf wie
//! open_nest_dialog / after_nest / spill_to_beds in src-ui/edcmd.rs, Schritte wie src/editor/nest.ts:
//! Teile bilden und alles drumherum rechnet core/src/nestprep.rs, die Plätze sucht core/src/nest.rs (beide unverändert
//! eingebunden). Die App zeichnet die Raster der Teile auf einem Canvas des Fensters; hier zeichnet sie tiny-skia (aus resvg)
//! mit denselben Schritten: Fläche (gerade/ungerade bei „Löcher nutzen“), Kästen für Bilder, Rand mit runden Enden in der
//! Breite des Abstands, belegt ist jede Zelle mit Deckung > 0. Kantenglättung (Antialiasing) kann am Rand einer Zelle
//! anders ausfallen als im Browser; das macht höchstens eine Zelle (0,25 mm und mehr) mehr oder weniger Abstand.
use crate::nest;
use crate::project::MM_TO_PX;
use crate::shapes::{self, shape_bounds, shape_to_paths, Bounds, Path, Pt};
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use resvg::tiny_skia;
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_nest";
const MM: f64 = MM_TO_PX;
pub const ANCHORS: [&str; 9] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];
const DIRS: [&str; 4] = ["left", "up", "down", "right"];
const ROTS: [&str; 4] = ["none", "90", "45", "auto"];

// ------------------------------------------------------------------ Einstellungen (load_nest_options, overflowPref)

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub gap: f64,
    pub margin: f64,
    pub rotate: String,
    pub holes: bool,
    pub anchor: String,
    pub dir: String,
    pub share: bool,
    pub strips: bool,
    pub overflow: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { gap: 3.0, margin: 3.0, rotate: "90".into(), holes: false, anchor: "bl".into(), dir: "right".into(), share: false, strips: false, overflow: false }
    }
}

/// gemerkte Einstellungen (Zahl < 0 oder kaputt → Vorgabe; unbekannte Drehung, Ecke, Richtung → Vorgabe)
pub fn load(raw: Option<&str>) -> Opts {
    let Some(s) = raw.and_then(|r| serde_json::from_str::<Value>(r).ok()).filter(|v| !v.is_null()) else { return Opts::default() };
    let num = |k: &str, d: f64| {
        let v = crate::jobtext::js_number(s.get(k));
        if v.is_finite() && v >= 0.0 {
            v
        } else {
            d
        }
    };
    let pick = |k: &str, list: &[&str], d: &str| s.get(k).and_then(Value::as_str).filter(|v| list.contains(v)).unwrap_or(d).to_string();
    let t = |k: &str| shapes::truthy(s.get(k));
    Opts {
        gap: num("gapMm", 3.0),
        margin: num("marginMm", 3.0),
        rotate: pick("rotate", &ROTS, "90"),
        holes: t("holes"),
        anchor: pick("anchor", &ANCHORS, "bl"),
        dir: pick("dir", &DIRS, "right"),
        share: t("share"),
        strips: t("strips"),
        overflow: s.get("overflow") == Some(&Value::Bool(true)),
    }
}

/// gespeichert wie im Fenster der App ({ ...opts, overflow })
pub fn stored(o: &Opts) -> String {
    json!({ "gapMm": o.gap, "marginMm": o.margin, "rotate": o.rotate, "holes": o.holes, "share": o.share, "strips": o.strips, "anchor": o.anchor, "dir": o.dir, "overflow": o.overflow })
        .to_string()
}

/// Richtung, die vom Startpunkt aus in die Wand zeigen würde, ist nicht erlaubt (dir_allowed in cmdw.rs)
pub fn dir_allowed(a: &str, d: &str) -> bool {
    let c: Vec<char> = a.chars().collect();
    let (a0, a1) = (c.first().copied(), c.get(1).copied());
    !((a1 == Some('l') && d == "left") || (a1 == Some('r') && d == "right") || (a0 == Some('t') && d == "up") || (a0 == Some('b') && d == "down"))
}
/// nach einem Klick auf einen Startpunkt: gesperrte Richtung durch die erste erlaubte waagerechte ersetzen (nest_paint)
pub fn fix_dir(o: &mut Opts) {
    if !dir_allowed(&o.anchor, &o.dir) {
        if let Some(d) = DIRS.iter().find(|d| dir_allowed(&o.anchor, d) && (**d == "right" || **d == "left")) {
            o.dir = d.to_string();
        }
    }
}

// ------------------------------------------------------------------ Raster (rasterize in nest.ts)

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub cols: i64,
    pub rows: i64,
    pub runs: Vec<Vec<[i64; 2]>>,
    pub ox: f64,
    pub oy: f64,
    pub cells: i64,
}

/// Formen (Welt-Pixel, schon gedreht) als Maske – um half_gap dicker
pub fn rasterize(paths: &[Path], boxes: &[Bounds], cell: f64, half_gap: f64, holes: bool) -> Option<Mask> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |x: f64, y: f64| {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    };
    for p in paths {
        for q in &p.pts {
            grow(q.x, q.y);
        }
    }
    for b in boxes {
        grow(b.min_x, b.min_y);
        grow(b.max_x, b.max_y);
    }
    if !min_x.is_finite() {
        return None;
    }
    let pad = half_gap + 2.0 * cell; // Luft, damit der dicke Rand nicht abgeschnitten wird
    let (ox, oy) = (min_x - pad, min_y - pad);
    let cols = ((max_x - min_x + 2.0 * pad) / cell).ceil().max(1.0) as i64;
    let rows = ((max_y - min_y + 2.0 * pad) / cell).ceil().max(1.0) as i64;
    let mut pm = tiny_skia::Pixmap::new(cols as u32, rows as u32)?;
    // Welt → Raster: x nach rechts, y nach oben (im Bild ist Zeile 0 oben)
    let xf = |x: f64| ((x - ox) / cell) as f32;
    let yf = |y: f64| (rows as f64 - (y - oy) / cell) as f32;
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(0, 0, 0, 255);
    paint.anti_alias = true;
    let id = tiny_skia::Transform::identity();
    let trace = |pb: &mut tiny_skia::PathBuilder, p: &Path| {
        for (i, q) in p.pts.iter().enumerate() {
            if i == 0 {
                pb.move_to(xf(q.x), yf(q.y));
            } else {
                pb.line_to(xf(q.x), yf(q.y));
            }
        }
        if p.closed {
            pb.close();
        }
    };
    let closed: Vec<&Path> = paths.iter().filter(|p| p.closed && p.pts.len() >= 3).collect();
    if holes {
        // Löcher bleiben frei (gerade/ungerade-Regel)
        let mut pb = tiny_skia::PathBuilder::new();
        for p in &closed {
            trace(&mut pb, p);
        }
        if let Some(path) = pb.finish() {
            pm.fill_path(&path, &paint, tiny_skia::FillRule::EvenOdd, id, None);
        }
    } else {
        for p in &closed {
            let mut pb = tiny_skia::PathBuilder::new();
            trace(&mut pb, p);
            if let Some(path) = pb.finish() {
                pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, id, None);
            }
        }
    }
    let rect = |b: &Bounds| tiny_skia::Rect::from_xywh(xf(b.min_x), yf(b.max_y), ((b.max_x - b.min_x) / cell) as f32, ((b.max_y - b.min_y) / cell) as f32);
    for b in boxes {
        if let Some(r) = rect(b) {
            pm.fill_rect(r, &paint, id, None);
        }
    }
    let stroke = tiny_skia::Stroke { width: (2.0 * half_gap / cell).max(1.0) as f32, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
    let mut pb = tiny_skia::PathBuilder::new();
    for p in paths {
        trace(&mut pb, p);
    }
    if let Some(path) = pb.finish() {
        pm.stroke_path(&path, &paint, &stroke, id, None);
    }
    for b in boxes {
        if let Some(r) = rect(b) {
            pm.stroke_path(&tiny_skia::PathBuilder::from_rect(r), &paint, &stroke, id, None);
        }
    }
    let data = pm.data();
    let mut runs = Vec::with_capacity(rows as usize);
    let mut cells = 0;
    for r in 0..rows {
        let ir = rows - 1 - r; // Bildzeile von oben → Rasterzeile von unten
        let mut row = Vec::new();
        let mut start = -1i64;
        for c in 0..=cols {
            let on = c < cols && data[((ir * cols + c) * 4 + 3) as usize] > 0;
            if on && start < 0 {
                start = c;
            }
            if !on && start >= 0 {
                row.push([start, c - 1]);
                cells += c - start;
                start = -1;
            }
        }
        runs.push(row);
    }
    Some(Mask { cols, rows, runs, ox, oy, cells })
}

/// Punktezüge der Formen; Formen ohne Punkte (z. B. Bilder) als Kasten
fn unit_geometry(members: &[&Value]) -> (Vec<Path>, Vec<Bounds>) {
    let (mut paths, mut boxes) = (vec![], vec![]);
    for s in members {
        let ps = shape_to_paths(s);
        if ps.is_empty() {
            boxes.extend(shape_bounds(s));
        }
        paths.extend(ps);
    }
    (paths, boxes)
}

fn rotate_paths(paths: &[Path], cx: f64, cy: f64, a: f64) -> Vec<Path> {
    if a == 0.0 {
        return paths.to_vec();
    }
    let (c, s) = (a.cos(), a.sin());
    paths.iter().map(|p| Path { closed: p.closed, pts: p.pts.iter().map(|q| Pt { x: cx + (q.x - cx) * c - (q.y - cy) * s, y: cy + (q.x - cx) * s + (q.y - cy) * c }).collect(), raw: None }).collect()
}

/// Form ohne Bilddaten
fn lean(s: &Value) -> Value {
    let mut c = s.clone();
    if let Some(o) = c.as_object_mut() {
        o.remove("img");
    }
    c
}

// ------------------------------------------------------------------ Verschachteln (nestShapes)

/// Was das Verschachteln vom Programm wissen muss
pub struct Env<'a> {
    /// Bettgröße in mm
    pub bed: [f64; 2],
    /// Material-Platte (getStock): Text der gespeicherten Platte, falls es eine gibt
    pub plate: Option<Value>,
    /// Werkzeug + Sicherheitsabstand je Form (stockClearance) in mm
    pub clearance: &'a dyn Fn(&[&Value]) -> f64,
}

#[derive(Debug, Default, PartialEq)]
pub struct NestResult {
    pub placed: usize,
    pub failed: usize,
    pub total: usize,
    pub failed_ids: Vec<Value>,
}

/// `all` = Formen des Bettes, `only` = Stellen, die verschachtelt werden; container = Stelle der Umrandung
pub fn nest_shapes(all: &mut [Value], only: &[usize], o: &Opts, gap: f64, container: Option<usize>, ignore_bed: bool, env: &Env) -> NestResult {
    nest_sets(all, &[only.to_vec()], o, gap, container, ignore_bed, env)
}

/// Formen zu Teilen zusammenfassen wie beim Verschachteln: Gruppen und was innen liegt, gehört dazu
pub fn units(all: &[Value], idx: &[usize], bed: [f64; 2]) -> Vec<Vec<usize>> {
    let list: Vec<Value> = idx.iter().filter_map(|&i| all.get(i)).map(lean).collect();
    let o = Opts::default();
    let plan = crate::nestprep::run(&json!({ "sets": [list], "bed": bed, "gapMm": o.gap, "marginMm": o.margin, "rotate": "none", "anchor": o.anchor, "dir": o.dir, "container": null, "stock": null }));
    let mut out: Vec<Vec<usize>> = plan
        .ok()
        .and_then(|p| p["units"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|u| u["at"].as_array().into_iter().flatten().filter_map(|a| idx.get(a[1].as_u64()? as usize).copied()).collect())
        .collect();
    // in der Reihenfolge der Zeichnung, nicht der Größe nach
    out.sort_by_key(|u| u.iter().min().copied());
    out
}

/// Wie nest_shapes, aber mit mehreren Sätzen (nestShapesAsync(opts, undefined, sets)): Teile werden je Satz gebildet
/// (Original + Kopien beim Duplizieren, die noch übereinander liegen)
pub fn nest_sets(all: &mut [Value], sets: &[Vec<usize>], o: &Opts, gap: f64, container: Option<usize>, ignore_bed: bool, env: &Env) -> NestResult {
    let lists: Vec<Vec<Value>> = sets.iter().map(|l| l.iter().filter_map(|&i| all.get(i)).map(lean).collect()).collect();
    let (bw, bh) = (env.bed[0] * MM, env.bed[1] * MM);
    // Material-Platte: verbrauchte Fläche (Jobs, Kamera-Erkennung) und alles außerhalb der Platte meiden
    let stock = env.plate.as_ref().and_then(|p| {
        let n = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (x, y, w, h) = (n("x"), n("y"), n("w"), n("h"));
        let used = p.get("used").and_then(Value::as_str).unwrap_or("");
        let has_used = crate::stockgrid::decode(used, (n("cols") * n("rows")) as usize).iter().any(|u| *u != 0);
        (has_used || x != 0.0 || y != 0.0 || w < env.bed[0] - 0.01 || h < env.bed[1] - 0.01)
            .then(|| json!({ "x": x, "y": y, "w": w, "h": h, "cell": n("cell"), "cols": n("cols"), "rows": n("rows"), "used": used }))
    });
    let plan = crate::nestprep::run(&json!({
        "sets": lists, "bed": env.bed, "gapMm": gap, "marginMm": o.margin, "rotate": o.rotate, "anchor": o.anchor, "dir": o.dir,
        "container": container.and_then(|c| all.get(c)).map(lean), "stock": stock,
    }));
    let Ok(plan) = plan else { return NestResult::default() };
    let punits = plan["units"].as_array().cloned().unwrap_or_default();
    if punits.is_empty() {
        return NestResult::default();
    }
    let members: Vec<Vec<usize>> = punits
        .iter()
        .map(|u| {
            u["at"].as_array().into_iter().flatten().filter_map(|a| sets.get(a[0].as_u64()? as usize)?.get(a[1].as_u64()? as usize).copied()).collect()
        })
        .collect();
    let rec = &plan["rec"];
    let f = |k: &str| rec[k].as_f64().unwrap_or(0.0);
    let b = |k: &str| rec[k].as_bool().unwrap_or(false);
    let (cell, tr, mx, my) = (f("cell"), b("tr"), b("mx"), b("my"));
    let half = plan["half"].as_f64().unwrap_or(0.0);
    // Welt → gedachtes Bett (gespiegelt bzw. über Eck gedreht)
    let tp = |q: Pt| -> Pt {
        let (x, y) = (if mx { bw - q.x } else { q.x }, if my { bh - q.y } else { q.y });
        if tr {
            Pt { x: y, y: x }
        } else {
            Pt { x, y }
        }
    };
    let draw = |ps: &[Path], bs: &[Bounds]| -> Option<Mask> {
        let ps: Vec<Path> = ps.iter().map(|p| Path { closed: p.closed, pts: p.pts.iter().map(|q| tp(*q)).collect(), raw: None }).collect();
        let bs: Vec<Bounds> = bs
            .iter()
            .map(|b| {
                let (a, c) = (tp(Pt { x: b.min_x, y: b.min_y }), tp(Pt { x: b.max_x, y: b.max_y }));
                Bounds { min_x: a.x.min(c.x), min_y: a.y.min(c.y), max_x: a.x.max(c.x), max_y: a.y.max(c.y) }
            })
            .collect();
        rasterize(&ps, &bs, cell, half, o.holes)
    };
    let mut masks: Vec<Value> = Vec::new();
    let mut push_mask = |m: &Mask| -> usize {
        masks.push(json!({ "cols": m.cols, "rows": m.rows, "runs": m.runs, "cells": m.cells }));
        masks.len() - 1
    };
    // Formen, die liegen bleiben, sind Hindernisse (die Umrandung selbst nicht – sie wird als „außen“ gesperrt)
    let moving: Vec<&Value> = members.iter().flatten().filter_map(|&i| all.get(i)).map(|s| &s["id"]).collect();
    let mut obstacles = Vec::new();
    if !ignore_bed {
        for (i, s) in all.iter().enumerate() {
            if moving.contains(&&s["id"]) || Some(i) == container {
                continue;
            }
            let (ps, bs) = unit_geometry(&[s]);
            if let Some(m) = draw(&ps, &bs) {
                // liegt nicht genau auf dem Raster → Rust trägt es auf beiden Nachbarzellen ein
                obstacles.push(json!({ "mask": push_mask(&m), "x": (m.ox / cell).floor(), "y": (m.oy / cell).floor() }));
            }
        }
    }
    let stock_area = plan["stockCells"].as_array().map(|cells| {
        let mem: Vec<&Value> = members.iter().flatten().filter_map(|&i| all.get(i)).collect();
        let clear = (env.clearance)(&mem);
        json!({ "cells": cells, "grow": ((clear * MM - half) / cell).ceil() })
    });
    // Masken je Teil und Drehung; gleiche Teile teilen sich die Masken (verschoben) und damit die Nummer
    let mut unit_masks: Vec<Vec<(f64, usize, Mask)>> = Vec::new();
    for (k, u) in punits.iter().enumerate() {
        let list = match u["same"].as_u64() {
            Some(same) => {
                let (sx, sy) = (u["sx"].as_f64().unwrap_or(0.0), u["sy"].as_f64().unwrap_or(0.0));
                unit_masks.get(same as usize).cloned().unwrap_or_default().into_iter().map(|(a, id, m)| (a, id, Mask { ox: m.ox + sx, oy: m.oy + sy, ..m })).collect()
            }
            None => {
                let mem: Vec<&Value> = members[k].iter().filter_map(|&i| all.get(i)).collect();
                let (ps, bs) = unit_geometry(&mem);
                let (cx, cy) = (u["cx"].as_f64().unwrap_or(0.0), u["cy"].as_f64().unwrap_or(0.0));
                let mut v = Vec::new();
                for a in u["angles"].as_array().into_iter().flatten().filter_map(Value::as_f64) {
                    if let Some(m) = draw(&rotate_paths(&ps, cx, cy, a), &bs) {
                        let id = push_mask(&m);
                        v.push((a, id, m));
                    }
                }
                v
            }
        };
        unit_masks.push(list);
    }
    let units: Vec<Value> = unit_masks
        .iter()
        .map(|l| json!({ "size": l.first().map_or(0, |x| x.2.cells), "masks": l.iter().map(|(a, id, m)| json!({ "a": a, "mask": id, "ox": m.ox, "oy": m.oy })).collect::<Vec<_>>() }))
        .collect();
    let mut job = rec.clone();
    job["masks"] = json!(masks);
    job["obstacles"] = json!(obstacles);
    job["stock"] = stock_area.unwrap_or(Value::Null);
    job["outline"] = plan["outline"].clone();
    job["units"] = json!(units);
    let Ok(job) = serde_json::from_value::<nest::Job>(job) else { return NestResult::default() };
    let res = nest::run(&job);
    // Antwort übernehmen: je Teil drehen (um seine Mitte) und verschieben, dann ggf. der ganze Block mittig
    let mut r = NestResult { total: punits.len(), ..Default::default() };
    let mut done: Vec<usize> = Vec::new();
    for q in res["placed"].as_array().into_iter().flatten() {
        let Some(k) = q["unit"].as_u64().map(|k| k as usize) else { continue };
        let u = &punits[k];
        if q["placed"] != true {
            r.failed += 1;
            r.failed_ids.extend(members[k].iter().filter_map(|&i| all.get(i)).map(|s| s["id"].clone()));
            continue;
        }
        let a = q["a"].as_f64().unwrap_or(0.0);
        let (dx, dy) = (q["dx"].as_f64().unwrap_or(0.0), q["dy"].as_f64().unwrap_or(0.0));
        let (cx, cy) = (u["cx"].as_f64().unwrap_or(0.0), u["cy"].as_f64().unwrap_or(0.0));
        for &i in &members[k] {
            if a != 0.0 {
                shapes::rotate_shape(&mut all[i], cx, cy, a);
            }
            shapes::translate_shape(&mut all[i], dx, dy);
        }
        done.extend(&members[k]);
        r.placed += 1;
    }
    let ce = &res["centre"];
    if ce["moved"] == true {
        if let (Some(dx), Some(dy)) = (ce["dx"].as_f64(), ce["dy"].as_f64()) {
            for &i in &done {
                shapes::translate_shape(&mut all[i], dx, dy);
            }
        }
    }
    r
}

/// größte ausgewählte geschlossene Form (Fläche) – Umrandung für „in eigener Kontur“, nur wenn außer ihr (und ihrer
/// Gruppe) noch etwas ausgewählt ist (nest_container)
pub fn container(all: &[Value], sel: &[usize]) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_a = 0.0;
    for &i in sel {
        let Some(p) = shape_to_paths(&all[i]).into_iter().find(|q| q.closed && q.pts.len() >= 3) else { continue };
        let a = shapes::path_area(&p.pts).abs();
        if a > best_a {
            best_a = a;
            best = Some(i);
        }
    }
    let b = best?;
    let g = all[b].get("groupId").filter(|g| shapes::truthy(Some(g)));
    let others = sel.iter().filter(|&&i| i != b && !(g.is_some() && all[i].get("groupId") == g)).count();
    (others > 0).then_some(b)
}

// ------------------------------------------------------------------ Fenster

pub struct NestWin {
    pub o: Opts,
    gap_s: String,
    margin_s: String,
    /// ausgewählte Formen (0 = alles)
    n: usize,
    /// es gibt eine Umrandung; Haken „in eigener Kontur“
    pub has_container: bool,
    pub inside: bool,
    mill: bool,
}

impl NestWin {
    pub fn new(o: Opts, n: usize, has_container: bool, mill: bool) -> Self {
        let (gap_s, margin_s) = (crate::jsmath::js_num(o.gap), crate::jsmath::js_num(o.margin));
        NestWin { o, gap_s, margin_s, n, has_container, inside: true, mill }
    }

    /// Some(Einstellungen) = verschachteln; zweiter Wert: Fenster offen
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> (bool, Option<Opts>) {
        let (mut open, mut run, mut close) = (true, None, false);
        crate::theme::window(tx.t("nest.title")).id(egui::Id::unique("nest-win")).open(&mut open).collapsible(false).resizable(false).default_width(360.0).show(ctx, |ui| {
            let scope = if self.n > 0 { tx.tv("nest.scopeSel", &[("n", self.n.to_string())]) } else { tx.t("nest.scopeAll") };
            ui.label(RichText::new(scope).color(theme::MUTED));
            egui::Grid::new("nest-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tx.t("nest.gap"));
                let r = ui.add_enabled(!self.o.share, crate::theme::line(&mut self.gap_s).desired_width(90.0));
                if r.lost_focus() {
                    self.gap_s = crate::calcnum::resolve(&self.gap_s);
                }
                ui.end_row();
                ui.label(tx.t("nest.margin"));
                let r = ui.add(crate::theme::line(&mut self.margin_s).desired_width(90.0));
                if r.lost_focus() {
                    self.margin_s = crate::calcnum::resolve(&self.margin_s);
                }
                ui.end_row();
                ui.label(tx.t("nest.rotate"));
                let label = |v: &str| match v {
                    "none" => tx.t("nest.rotNone"),
                    "auto" => tx.t("nest.rotAuto"),
                    x => format!("{x}°"),
                };
                crate::controls::combo("nest-rot").selected_text(label(&self.o.rotate)).width(150.0).show_ui(ui, |ui| {
                    for r in ROTS {
                        ui.selectable_value(&mut self.o.rotate, r.to_string(), label(r));
                    }
                });
                ui.end_row();
            });
            crate::controls::check(ui, &mut self.o.holes, tx.t("nest.holes"));
            crate::controls::check(ui, &mut self.o.overflow, tx.t("nest.overflow")).on_hover_text(tx.t("nest.overflowTip"));
            if self.has_container {
                crate::controls::check(ui, &mut self.inside, tx.t("nest.inside")).on_hover_text(tx.t("nest.insideTip"));
            }
            crate::controls::check(ui, &mut self.o.share, tx.t("nest.share")).on_hover_text(tx.t("nest.shareTip"));
            crate::controls::check(ui, &mut self.o.strips, tx.t("nest.strips")).on_hover_text(tx.t("nest.stripsTip"));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(tx.t("nest.start"));
                    egui::Grid::new("nest-anchors").spacing([4.0, 4.0]).show(ui, |ui| {
                        for (i, a) in ANCHORS.iter().enumerate() {
                            let on = self.o.anchor == *a;
                            let b = egui::Button::new(RichText::new("●").color(if on { theme::ON_ACCENT } else { theme::MUTED })).min_size(egui::vec2(28.0, 28.0)).selected(on);
                            if ui.add(b).on_hover_text(tx.t(&format!("nest.a.{a}"))).clicked() {
                                self.o.anchor = a.to_string();
                                fix_dir(&mut self.o);
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(tx.t("nest.dir"));
                    let mut arrow = |ui: &mut egui::Ui, d: &str, glyph: &str| {
                        let ok = dir_allowed(&self.o.anchor, d);
                        let on = self.o.dir == d;
                        let b = egui::Button::new(glyph).min_size(egui::vec2(28.0, 28.0)).selected(on);
                        if ui.add_enabled(ok, b).on_hover_text(tx.t(&format!("nest.d.{d}"))).clicked() {
                            self.o.dir = d.to_string();
                        }
                    };
                    egui::Grid::new("nest-dirs").spacing([4.0, 4.0]).show(ui, |ui| {
                        ui.label("");
                        arrow(ui, "up", "↑");
                        ui.label("");
                        ui.end_row();
                        arrow(ui, "left", "←");
                        arrow(ui, "down", "↓");
                        arrow(ui, "right", "→");
                        ui.end_row();
                    });
                });
            });
            if self.mill {
                ui.add(egui::Label::new(RichText::new(tx.t("nest.millHint")).color(theme::MUTED)).wrap());
            }
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("nest.run")), true, |_| {});
            if c {
                close = true;
            }
            if k {
                // num0: parseFloat, sonst 0, nie unter 0
                let num0 = |s: &str| {
                    let v = crate::rpanel::parse_float(s);
                    if v.is_nan() {
                        0.0
                    } else {
                        v.max(0.0)
                    }
                };
                let mut o = self.o.clone();
                o.gap = num0(&self.gap_s);
                o.margin = num0(&self.margin_s);
                run = Some(o);
            }
        });
        if run.is_some() || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        (open, run)
    }
}

/// Raster-Platte eines Bettes (getStock): gespeicherte Platte, sonst keine (dann ist das Bett frei)
pub fn plate(st: &crate::settings::Settings, mode: &str, bed: usize) -> Option<Value> {
    let k = format!("cnc_craft_stock_{mode}{}", if bed > 0 { format!("_bed{bed}") } else { String::new() });
    st.get(&k).map(|t| crate::stockgrid::plate_read(&t, 20)).filter(|d| d.get("cols").is_some())
}

/// Nummer der Einträge eines Bettes (für Meldungen)
pub fn ids_at(all: &[Value], ids: &[Value]) -> Vec<usize> {
    all.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"])).map(|(i, _)| i).collect()
}


/// forRust: Bilder nur mit Kennung, Gruppe und Maßen
fn for_rust(s: &Value) -> Value {
    if s.get("type").and_then(Value::as_str) == Some("image") {
        let mut m = serde_json::Map::new();
        for k in ["id", "type", "groupId", "x", "y", "w", "h"] {
            if let Some(v) = s.get(k) {
                m.insert(k.into(), v.clone());
            }
        }
        return Value::Object(m);
    }
    s.clone()
}

// ------------------------------------------------------------------ Ablauf im Programm (open_nest_dialog in edcmd.rs)

impl crate::App {
    fn nest_mode(&self) -> String {
        self.project.machine_mode(self.project.active).to_string()
    }

    /// Extras → Verschachteln: Fenster öffnen
    pub(crate) fn nest_open(&mut self) {
        if self.project.shapes().is_empty() {
            self.log(self.tx.t("nest.empty"));
            return;
        }
        let sel: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect();
        let has = container(self.project.shapes(), &sel).is_some();
        let o = load(crate::settings::Settings::load().get(KEY).as_deref());
        self.nest_win = Some(NestWin::new(o, sel.len(), has, self.nest_mode() == "mill"));
    }

    pub(crate) fn nest_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.nest_win.take() else { return };
        let (open, run) = w.ui(ctx, &self.tx);
        if open {
            self.nest_win = Some(w);
            return;
        }
        let Some(o) = run else { return };
        let mut own = crate::natstore::Store::load();
        own.set(KEY, stored(&o));
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        self.nest_run(o, w.has_container && w.inside);
    }

    pub(crate) fn nest_run(&mut self, o: Opts, inside: bool) {
        let st = crate::settings::Settings::load();
        let mode = self.nest_mode();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let n = self.project.shapes().len();
        let sel: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().filter(|&i| i < n).collect();
        // was verschachtelt wird: die Auswahl, sonst alles
        let list: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(self.project.shapes()) } else { sel.clone() };
        let cw = |ix: &[usize]| {
            let l: Vec<&Value> = ix.iter().filter_map(|&i| lib.bed.get(i)).collect();
            crate::stripswin::cut_width(&l, &mode, &lib)
        };
        let gap = if o.share { cw(&list) } else { o.gap };
        let margin = st.json("cnc_craft_stock_options").and_then(|v| v.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
        let clear = |mem: &[&Value]| 2.0 * mem.iter().map(|s| crate::dupwin::tool_radius(&st, &mode, s)).fold(0.0, f64::max) + margin;
        let env = Env { bed: self.project.bed, plate: plate(&st, &mode, self.project.active), clearance: &clear };
        let id_of = |i: usize| self.project.shapes()[i]["id"].clone();
        let mut msgs: Vec<String> = Vec::new();
        let (parts_ids, r, spill) = if let Some(c) = container(self.project.shapes(), &sel).filter(|_| inside) {
            // in eigener Kontur: die größte ausgewählte geschlossene Form ist die Umrandung, der Rest wird hineingelegt
            let all = self.project.shapes();
            let cg = all[c].get("groupId").filter(|g| shapes::truthy(Some(g))).cloned();
            let parts: Vec<usize> = sel.iter().copied().filter(|&i| i != c && !(cg.is_some() && all[i].get("groupId") == cg.as_ref())).collect();
            let ids: Vec<Value> = parts.iter().map(|&i| id_of(i)).collect();
            let mut r = NestResult::default();
            self.ed.change(&mut self.project, |all, _, _| r = nest_shapes(all, &parts, &o, gap, Some(c), false, &env));
            msgs.push(if r.total == 0 {
                self.tx.t("nest.empty")
            } else if r.failed > 0 {
                self.tx.tv("nest.insidePartial", &[("n", r.placed.to_string()), ("total", r.total.to_string()), ("failed", r.failed.to_string())])
            } else {
                self.tx.tv("nest.insideDone", &[("n", r.placed.to_string())])
            });
            (ids, r, false)
        } else {
            let ids: Vec<Value> = list.iter().map(|&i| id_of(i)).collect();
            let mut r = NestResult::default();
            self.ed.change(&mut self.project, |all, _, _| r = nest_shapes(all, &list, &o, gap, None, false, &env));
            let spill = r.failed > 0 && o.overflow && r.total > 0;
            if r.total == 0 {
                msgs.push(self.tx.t("nest.empty"));
            } else if spill {
            } else if r.failed > 0 {
                msgs.push(self.tx.tv("nest.partial", &[("n", r.placed.to_string()), ("total", r.total.to_string()), ("failed", r.failed.to_string())]));
            } else {
                msgs.push(self.tx.tv("nest.done", &[("n", r.placed.to_string())]));
            }
            (ids, r, spill)
        };
        for m in msgs {
            self.log(m);
        }
        if spill {
            self.nest_spill(&o, gap, r.failed_ids.clone(), r.placed);
        }
        self.nest_after(&parts_ids, &r.failed_ids, &o);
        self.refresh(false);
    }

    /// Was nicht aufs aktive Bett gepasst hat, kommt aufs nächste Bett derselben Maschine (gibt es keins, wird eins
    /// angelegt) und wird dort verschachtelt – bis alles liegt. Passt ein Teil nicht mal auf ein leeres Bett: zu groß.
    fn nest_spill(&mut self, o: &Opts, gap: f64, failed: Vec<Value>, placed_here: usize) {
        let st = crate::settings::Settings::load();
        let start = self.project.active;
        let mut used = vec![format!("{} ({placed_here})", self.bed_label(start))];
        let mut left = failed;
        let mut guard = 0;
        // die Teile liegen danach auf anderen Betten: der Verlauf beginnt neu (wie „Auf Bett verschieben“)
        let tool = self.ed.tool;
        self.ed.reset();
        self.ed.tool = tool;
        while !left.is_empty() && guard < 100 {
            let cur = self.project.active;
            let modes: Vec<String> = (0..self.project.infos().len()).map(|i| self.project.machine_mode(i).to_string()).collect();
            let target = crate::bedmode::next_same(&modes, cur).unwrap_or_else(|| {
                let m = modes[cur].clone();
                let i = self.project.add_bed();
                self.project.set_bed_field(i, "mode", Some(json!(m)));
                i
            });
            self.project.set_active(cur);
            let was_empty = self.project.infos().get(target).is_some_and(|_| {
                self.project.set_active(target);
                let e = self.project.shapes().is_empty();
                self.project.set_active(cur);
                e
            });
            let idx = ids_at(self.project.shapes(), &left);
            self.project.move_to_bed(&idx, target);
            self.project.set_active(target);
            let mode = self.project.machine_mode(target).to_string();
            let only = ids_at(self.project.shapes(), &left);
            let margin = st.json("cnc_craft_stock_options").and_then(|v| v.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
            let clear = |mem: &[&Value]| 2.0 * mem.iter().map(|s| crate::dupwin::tool_radius(&st, &mode, s)).fold(0.0, f64::max) + margin;
            let env = Env { bed: self.project.bed, plate: plate(&st, &mode, target), clearance: &clear };
            let r = nest_shapes(self.project.shapes_mut(), &only, o, gap, None, false, &env);
            if r.placed > 0 {
                used.push(format!("{} ({})", self.bed_label(target), r.placed));
            }
            if r.placed == 0 && was_empty {
                let m = self.tx.tv("nest.tooBig", &[("n", r.failed.to_string()), ("name", self.bed_label(target))]);
                self.log(m);
                break;
            }
            left = r.failed_ids;
            guard += 1;
        }
        self.project.set_active(start);
        self.ed.sel.clear();
        self.refresh(true);
        let m = self.tx.tv("nest.spread", &[("list", used.join(", "))]);
        self.log(m);
    }

    /// Nach dem Verschachteln: Nachbarn auf einen gemeinsamen Schnitt zusammenschieben, dann Stege setzen (after_nest)
    fn nest_after(&mut self, list: &[Value], failed: &[Value], o: &Opts) {
        let st = crate::settings::Settings::load();
        let mode = self.nest_mode();
        let parts: Vec<usize> = self.project.shapes().iter().enumerate().filter(|(_, s)| list.contains(&s["id"]) && !failed.contains(&s["id"])).map(|(i, _)| i).collect();
        if parts.is_empty() {
            return;
        }
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let sheet = crate::stripswin::sheet(&st, &mode, self.project.active, self.project.bed);
        if o.share {
            let l: Vec<&Value> = parts.iter().filter_map(|&i| lib.bed.get(i)).collect();
            let gap = crate::stripswin::cut_width(&l, &mode, &lib);
            let all = self.project.shapes();
            let mine: Vec<Value> = parts.iter().map(|&i| for_rust(&all[i])).collect();
            let others: Vec<Value> = all.iter().enumerate().filter(|(i, _)| !parts.contains(i)).map(|(_, s)| for_rust(s)).collect();
            let to = [if o.anchor.ends_with('r') { 1 } else { -1 }, if o.anchor.starts_with('t') { 1 } else { -1 }];
            let r = crate::joinstrips::run(&json!({ "op": "snug", "shapes": mine, "others": others, "gap": gap, "margin": o.margin, "sheet": sheet, "to": to })).unwrap_or(Value::Null);
            let moves = r["moves"].as_array().cloned().unwrap_or_default();
            if !moves.is_empty() {
                self.ed.change(&mut self.project, |all, _, _| {
                    for m in &moves {
                        let (dx, dy) = (m["d"][0].as_f64().unwrap_or(0.0), m["d"][1].as_f64().unwrap_or(0.0));
                        for i in m["i"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                            if let Some(&k) = parts.get(i as usize) {
                                shapes::translate_shape(&mut all[k], dx, dy);
                            }
                        }
                    }
                });
            }
            // Laser und Plasma schneiden die gemeinsame Linie nur einmal
            match mode.as_str() {
                "laser" => self.rp_set_settings(crate::libdata::Kind::Laser, json!({ "shareCuts": true })),
                "plasma" => self.rp_set_settings(crate::libdata::Kind::Plasma, json!({ "shareCuts": true })),
                _ => {}
            }
            let m = self.tx.tv("nest.shared", &[("mm", crate::jsmath::js_num(gap))]);
            self.log(m);
        }
        if o.strips {
            let so = crate::stripswin::options(&st, &mode);
            let mut msgs = Vec::new();
            self.ed.change(&mut self.project, |all, _, _| {
                let env = crate::stripswin::Env { mode: &mode, lib: &lib, sheet };
                msgs = crate::stripswin::place(all, &lib.bed, &parts, &so, &env);
            });
            self.edit_log(msgs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(seed: &mut u64, x: f64, y: f64, w: f64, h: f64) -> Value {
        crate::edit::polyline(seed, &shapes::make_rect_points(x * MM, y * MM, (x + w) * MM, (y + h) * MM, 0.0), true, "outside")
    }
    fn no_clear(_: &[&Value]) -> f64 {
        2.0
    }

    #[test]
    fn options_like_the_app() {
        assert_eq!(load(None), Opts::default());
        let o = load(Some(r#"{"gapMm":-1,"marginMm":"7","rotate":"33","anchor":"tr","dir":"up","holes":1,"overflow":"yes","share":true}"#));
        assert_eq!((o.gap, o.margin, o.rotate.as_str(), o.anchor.as_str(), o.dir.as_str(), o.holes, o.overflow, o.share), (3.0, 7.0, "90", "tr", "up", true, false, true));
        assert_eq!(load(Some(&stored(&o))), o);
        let mut o = Opts { anchor: "br".into(), dir: "right".into(), ..Opts::default() };
        fix_dir(&mut o);
        assert_eq!(o.dir, "left");
        assert!(!dir_allowed("tl", "up") && dir_allowed("tl", "down"));
    }

    #[test]
    fn raster_is_the_shape_plus_half_the_gap() {
        // 10 × 10 mm Quadrat, Zelle 1 mm (2 px), halber Abstand 1 mm: etwa 12 × 12 Zellen belegt
        let p = Path { closed: true, pts: shapes::make_rect_points(0.0, 0.0, 20.0, 20.0, 0.0), raw: None };
        let m = rasterize(&[p.clone()], &[], 2.0, 2.0, false).unwrap();
        let rows_on = m.runs.iter().filter(|r| !r.is_empty()).count();
        assert!((12..=14).contains(&rows_on), "{rows_on}");
        let widest = m.runs.iter().flat_map(|r| r.iter().map(|q| q[1] - q[0] + 1)).max().unwrap();
        assert!((12..=14).contains(&widest), "{widest}");
        // Loch bleibt bei „Löcher nutzen“ frei
        let hole = Path { closed: true, pts: shapes::make_rect_points(6.0, 6.0, 14.0, 14.0, 0.0), raw: None };
        let full = rasterize(&[p.clone(), hole.clone()], &[], 0.5, 0.5, false).unwrap();
        let holed = rasterize(&[p, hole], &[], 0.5, 0.5, true).unwrap();
        assert!(holed.cells < full.cells);
        assert!(rasterize(&[], &[], 1.0, 1.0, false).is_none());
    }

    #[test]
    fn nested_parts_do_not_overlap_and_keep_the_gap() {
        let mut seed = 5u64;
        let mut all: Vec<Value> = (0..6).map(|i| rect(&mut seed, 50.0 + i as f64 * 7.0, 80.0, 40.0, 25.0)).collect();
        let env = Env { bed: [200.0, 150.0], plate: None, clearance: &no_clear };
        let o = Opts { gap: 4.0, margin: 5.0, rotate: "none".into(), ..Opts::default() };
        let only: Vec<usize> = (0..6).collect();
        let r = nest_shapes(&mut all, &only, &o, o.gap, None, false, &env);
        assert_eq!((r.placed, r.failed, r.total), (6, 0, 6));
        let b: Vec<Bounds> = all.iter().map(|s| shape_bounds(s).unwrap()).collect();
        for (i, a) in b.iter().enumerate() {
            // im Bett mit Rand
            assert!(a.min_x >= 5.0 * MM - 1e-6 && a.min_y >= 5.0 * MM - 1e-6 && a.max_x <= 195.0 * MM + 1e-6 && a.max_y <= 145.0 * MM + 1e-6, "{a:?}");
            for c in b.iter().skip(i + 1) {
                let dx = (c.min_x - a.max_x).max(a.min_x - c.max_x);
                let dy = (c.min_y - a.max_y).max(a.min_y - c.max_y);
                assert!(dx.max(dy) >= 4.0 * MM - 1e-6, "{a:?} {c:?}");
            }
        }
        // erstes Teil unten links
        assert!(b.iter().any(|a| (a.min_x - 5.0 * MM).abs() < 2.0 * MM && (a.min_y - 5.0 * MM).abs() < 2.0 * MM));
        // zu viel für das Bett: der Rest bleibt liegen und wird gemeldet
        let mut big: Vec<Value> = (0..8).map(|_| rect(&mut seed, 0.0, 0.0, 90.0, 60.0)).collect();
        let only: Vec<usize> = (0..8).collect();
        let r = nest_shapes(&mut big, &only, &o, o.gap, None, false, &env);
        assert_eq!(r.placed + r.failed, 8);
        assert!(r.failed > 0 && r.failed_ids.len() == r.failed);
    }

    #[test]
    fn container_and_texts() {
        let mut seed = 9u64;
        let all = vec![rect(&mut seed, 0.0, 0.0, 100.0, 100.0), rect(&mut seed, 10.0, 10.0, 10.0, 10.0)];
        assert_eq!(container(&all, &[0, 1]), Some(0));
        assert_eq!(container(&all, &[0]), None);
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let t = Texts::new(l);
            for k in [
                "nest.inside", "nest.insideTip", "nest.insideDone", "nest.insidePartial", "nest.overflow", "nest.overflowTip", "nest.share", "nest.shareTip", "nest.strips", "nest.stripsTip", "nest.shared", "nest.tooBig",
                "nest.spread", "nest.title", "nest.scopeSel", "nest.scopeAll", "nest.gap", "nest.margin", "nest.rotate", "nest.rotNone", "nest.rotAuto", "nest.holes", "nest.millHint", "nest.start", "nest.dir", "nest.run",
                "nest.empty", "nest.done", "nest.partial", "nest.a.tl", "nest.a.mc", "nest.a.br", "nest.d.right", "nest.d.up", "bed.name",
            ] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
