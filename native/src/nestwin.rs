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
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{mpsc, Arc};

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

/// belegte Zellen, linke untere Ecke in Welt-Pixeln und Zahl der belegten Zellen
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub data: Arc<nest::MaskData>,
    pub ox: f64,
    pub oy: f64,
    pub cells: i64,
}

/// Formen (Welt-Pixel, schon gedreht) als Maske – um half_gap dicker
pub fn rasterize(paths: &[Path], boxes: &[Bounds], cell: f64, half_gap: f64, holes: bool) -> Option<Mask> {
    rasterize_in(paths, boxes, cell, half_gap, holes, None)
}

/// wie `rasterize`, mit `bed` nur, was in der Fläche von 0, 0 bis dorthin liegt (Welt-Pixel)
fn rasterize_in(paths: &[Path], boxes: &[Bounds], cell: f64, half_gap: f64, holes: bool, bed: Option<[f64; 2]>) -> Option<Mask> {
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
    let (mut ox, mut oy) = (min_x - pad, min_y - pad);
    let mut cols = ((max_x - min_x + 2.0 * pad) / cell).ceil().max(1.0) as i64;
    let mut rows = ((max_y - min_y + 2.0 * pad) / cell).ceil().max(1.0) as i64;
    if let Some(b) = bed {
        // ganze Zellen wegnehmen, zwei rundherum bleiben als Rand
        let cut = |o: &mut f64, n: &mut i64, end: f64| {
            let skip = ((-*o / cell).floor() as i64 - 2).max(0);
            *o += skip as f64 * cell;
            *n = (*n - skip).min(((end - *o) / cell).ceil() as i64 + 2);
        };
        cut(&mut ox, &mut cols, b[0]);
        cut(&mut oy, &mut rows, b[1]);
        if cols < 1 || rows < 1 {
            return None;
        }
    }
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
                row.push((start, c - 1));
                cells += c - start;
                start = -1;
            }
        }
        runs.push(row);
    }
    Some(Mask { data: Arc::new(nest::MaskData { cols, rows, runs }), ox, oy, cells })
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
    let o = Opts::default();
    let plan = crate::nestprep::run(&crate::nestprep::Job {
        sets: vec![idx.iter().filter_map(|&i| all.get(i)).collect()],
        bed,
        gap_mm: o.gap,
        margin_mm: o.margin,
        rotate: "none",
        anchor: &o.anchor,
        dir: &o.dir,
        container: None,
        stock: None,
    });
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
    nest_with(all, sets, o, gap, container, ignore_bed, env, &mut Work::default())
}

/// Fortschritt und Abbruch, wenn im Hintergrund verschachtelt wird
#[derive(Default)]
pub struct Ctl {
    pub cancel: AtomicBool,
    /// Teile, die schon liegen, und alle
    pub placed: AtomicUsize,
    pub total: AtomicUsize,
}
impl Ctl {
    fn off(&self) -> bool {
        self.cancel.load(Relaxed)
    }
}

/// Was mehrere Läufe hintereinander teilen (Verteilen auf mehrere Betten): die schon gezeichneten Raster. Schlüssel sind
/// die genauen Punkte und alle Maße des Rasters, dahinter je Drehung die Maske (None = nichts zu sehen)
#[derive(Default)]
pub struct Work {
    seen: HashMap<Vec<u64>, HashMap<u64, Option<Mask>>>,
    pub ctl: Option<Arc<Ctl>>,
}

/// Größe des Rasters, bevor es gezeichnet wird (Zellen) – wie in `rasterize`
fn mask_size(paths: &[Path], boxes: &[Bounds], cell: f64, half: f64) -> Option<(i64, i64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let pts = paths.iter().flat_map(|p| p.pts.iter().map(|q| (q.x, q.y))).chain(boxes.iter().flat_map(|b| [(b.min_x, b.min_y), (b.max_x, b.max_y)]));
    for (x, y) in pts {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let n = |a: f64, b: f64| ((b - a + 2.0 * (half + 2.0 * cell)) / cell).ceil().max(1.0) as i64;
    x0.is_finite().then(|| (n(x0, x1), n(y0, y1)))
}

#[allow(clippy::too_many_arguments)]
fn nest_with(all: &mut [Value], sets: &[Vec<usize>], o: &Opts, gap: f64, container: Option<usize>, ignore_bed: bool, env: &Env, work: &mut Work) -> NestResult {
    let (bw, bh) = (env.bed[0] * MM, env.bed[1] * MM);
    // Material-Platte: verbrauchte Fläche (Jobs, Kamera-Erkennung) und alles außerhalb der Platte meiden
    let stock = env.plate.as_ref().and_then(|p| {
        let n = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (x, y, w, h) = (n("x"), n("y"), n("w"), n("h"));
        let used = p.get("used").and_then(Value::as_str).unwrap_or("");
        let has_used = crate::stockgrid::decode(used, (n("cols") * n("rows")) as usize).iter().any(|u| *u != 0);
        (has_used || x != 0.0 || y != 0.0 || w < env.bed[0] - 0.01 || h < env.bed[1] - 0.01)
            .then(|| crate::nestprep::Stock { x, y, w, h, cell: n("cell"), cols: n("cols"), rows: n("rows"), used: used.to_string() })
    });
    let plan = crate::nestprep::run(&crate::nestprep::Job {
        sets: sets.iter().map(|l| l.iter().filter_map(|&i| all.get(i)).collect()).collect(),
        bed: env.bed,
        gap_mm: gap,
        margin_mm: o.margin,
        rotate: &o.rotate,
        anchor: &o.anchor,
        dir: &o.dir,
        container: container.and_then(|c| all.get(c)),
        stock,
    });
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
    let i = |k: &str| rec[k].as_i64().unwrap_or(0);
    let (cell, tr, mx, my) = (f("cell"), b("tr"), b("mx"), b("my"));
    let half = plan["half"].as_f64().unwrap_or(0.0);
    let mut job = nest::Job {
        sets: vec![], cols: i("cols"), rows: i("rows"), lo: i("lo"), hi_x: i("hiX"), hi_y: i("hiY"), cell, tr, mx, my, cx: b("cx"), cy: b("cy"),
        masks: vec![], obstacles: vec![], stock: None, outline: serde_json::from_value(plan["outline"].clone()).unwrap_or(None), units: vec![],
    };
    // Welt → gedachtes Bett (gespiegelt bzw. über Eck gedreht)
    let tp = |q: Pt| -> Pt {
        let (x, y) = (if mx { bw - q.x } else { q.x }, if my { bh - q.y } else { q.y });
        if tr {
            Pt { x: y, y: x }
        } else {
            Pt { x, y }
        }
    };
    let turned = |ps: &[Path], bs: &[Bounds]| -> (Vec<Path>, Vec<Bounds>) {
        let ps = ps.iter().map(|p| Path { closed: p.closed, pts: p.pts.iter().map(|q| tp(*q)).collect(), raw: None }).collect();
        let bs = bs
            .iter()
            .map(|b| {
                let (a, c) = (tp(Pt { x: b.min_x, y: b.min_y }), tp(Pt { x: b.max_x, y: b.max_y }));
                Bounds { min_x: a.x.min(c.x), min_y: a.y.min(c.y), max_x: a.x.max(c.x), max_y: a.y.max(c.y) }
            })
            .collect();
        (ps, bs)
    };
    let mut masks: Vec<Arc<nest::MaskData>> = Vec::new();
    // Formen, die liegen bleiben, sind Hindernisse (die Umrandung selbst nicht – sie wird als „außen“ gesperrt)
    if !ignore_bed {
        let moving: HashSet<usize> = members.iter().flatten().copied().collect();
        // dieselbe Kennung zweimal (sollte es nicht geben): beide gelten als bewegt
        let ids: HashSet<String> = moving.iter().filter_map(|&i| all.get(i)).map(|s| s["id"].to_string()).collect();
        let still: Vec<&Value> = all.iter().enumerate().filter(|(i, s)| Some(*i) != container && !moving.contains(i) && !ids.contains(&s["id"].to_string())).map(|(_, s)| s).collect();
        let bed = [job.cols, job.rows].map(|n| n as f64 * cell);
        let drawn = crate::par::each(still.len(), |k| {
            let (ps, bs) = unit_geometry(&[still[k]]);
            let (ps, bs) = turned(&ps, &bs);
            // was größer als das Bett ist (Rahmen, eine riesige Zeichnung), nur im Bett zeichnen
            let big = mask_size(&ps, &bs, cell, half).is_some_and(|(c, r)| c > 2 * job.cols.max(200) || r > 2 * job.rows.max(200));
            rasterize_in(&ps, &bs, cell, half, o.holes, big.then_some(bed))
        });
        for m in drawn.into_iter().flatten() {
            // liegt nicht genau auf dem Raster → nest.rs trägt es auf beiden Nachbarzellen ein
            job.obstacles.push(nest::Obstacle { mask: masks.len(), x: (m.ox / cell).floor() as i64, y: (m.oy / cell).floor() as i64 });
            masks.push(m.data);
        }
    }
    if let Some(cells) = serde_json::from_value::<Option<Vec<(usize, usize)>>>(plan["stockCells"].clone()).ok().flatten() {
        let mem: Vec<&Value> = members.iter().flatten().filter_map(|&i| all.get(i)).collect();
        let clear = (env.clearance)(&mem);
        job.stock = Some(nest::Area { cells, grow: ((clear * MM - half) / cell).ceil() });
    }
    // Masken je Teil und Drehung; gleiche Teile teilen sich die Masken (verschoben) und damit die Nummer.
    // Zuerst sammeln, was noch zu zeichnen ist …
    struct Geo {
        ps: Vec<Path>,
        bs: Vec<Bounds>,
        c: (f64, f64),
        key: Vec<u64>,
        angles: Vec<f64>,
    }
    let geos: Vec<Option<Geo>> = punits
        .iter()
        .enumerate()
        .map(|(k, u)| {
            if u["same"].as_u64().is_some() {
                return None;
            }
            let mem: Vec<&Value> = members[k].iter().filter_map(|&i| all.get(i)).collect();
            let (ps, bs) = unit_geometry(&mem);
            let c = (u["cx"].as_f64().unwrap_or(0.0), u["cy"].as_f64().unwrap_or(0.0));
            let mut key = vec![cell.to_bits(), half.to_bits(), bw.to_bits(), bh.to_bits(), c.0.to_bits(), c.1.to_bits(), u64::from(tr) | u64::from(mx) << 1 | u64::from(my) << 2 | u64::from(o.holes) << 3, job.lo as u64, bs.len() as u64];
            key.extend(bs.iter().flat_map(|b| [b.min_x, b.min_y, b.max_x, b.max_y].map(f64::to_bits)));
            for p in &ps {
                key.extend([u64::from(p.closed), p.pts.len() as u64]);
                key.extend(p.pts.iter().flat_map(|q| [q.x.to_bits(), q.y.to_bits()]));
            }
            Some(Geo { ps, bs, c, key, angles: u["angles"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect() })
        })
        .collect();
    let todo: Vec<&Geo> = geos.iter().flatten().filter(|g| !work.seen.contains_key(&g.key)).collect();
    // … dann in mehreren Fäden zeichnen. Was in keiner Drehung aufs Bett passt, braucht kein Raster (sonst kostet ein
    // riesiges Teil Sekunden und Gigabytes); passt eine, zählt auch die erste: nach ihrer Größe wird sortiert
    let ctl = work.ctl.clone();
    if let Some(c) = ctl.as_ref().filter(|c| c.total.load(Relaxed) == 0) {
        c.total.store(punits.len(), Relaxed);
    }
    let off = || ctl.as_ref().is_some_and(|c| c.off());
    let (room_x, room_y) = (job.hi_x - job.lo, job.hi_y - job.lo);
    let at_angle = |g: &Geo, a: f64| turned(&rotate_paths(&g.ps, g.c.0, g.c.1, a), &g.bs);
    let sizes: Vec<Vec<Option<(i64, i64)>>> = crate::par::each(todo.len(), |k| todo[k].angles.iter().map(|&a| { let (ps, bs) = at_angle(todo[k], a); mask_size(&ps, &bs, cell, half) }).collect());
    let fits = |s: &Option<(i64, i64)>| s.is_some_and(|(c, r)| c <= room_x && r <= room_y);
    let jobs: Vec<(usize, usize)> = sizes.iter().enumerate().flat_map(|(k, l)| { let any = l.iter().any(fits); l.iter().enumerate().filter(move |(j, s)| fits(s) || (any && *j == 0 && s.is_some())).map(move |(j, _)| (k, j)) }).collect();
    let drawn = crate::par::each(jobs.len(), |n| {
        if off() {
            return None;
        }
        let (k, j) = jobs[n];
        let (ps, bs) = at_angle(todo[k], todo[k].angles[j]);
        rasterize(&ps, &bs, cell, half, o.holes)
    });
    if off() {
        return NestResult::default();
    }
    let mut fresh: Vec<HashMap<u64, Option<Mask>>> = vec![HashMap::new(); todo.len()];
    for (&(k, j), m) in jobs.iter().zip(drawn) {
        fresh[k].insert(todo[k].angles[j].to_bits(), m);
    }
    for (g, m) in todo.iter().zip(fresh) {
        work.seen.insert(g.key.clone(), m);
    }
    let mut unit_masks: Vec<Vec<(f64, usize, Mask)>> = Vec::new();
    for (u, g) in punits.iter().zip(&geos) {
        let list = match (g, u["same"].as_u64()) {
            (Some(g), _) => {
                let known = work.seen.get(&g.key);
                g.angles
                    .iter()
                    .filter_map(|&a| {
                        let m = known?.get(&a.to_bits())?.clone()?;
                        masks.push(m.data.clone());
                        Some((a, masks.len() - 1, m))
                    })
                    .collect()
            }
            (None, same) => {
                let (sx, sy) = (u["sx"].as_f64().unwrap_or(0.0), u["sy"].as_f64().unwrap_or(0.0));
                same.and_then(|k| unit_masks.get(k as usize)).cloned().unwrap_or_default().into_iter().map(|(a, id, m)| (a, id, Mask { ox: m.ox + sx, oy: m.oy + sy, ..m })).collect()
            }
        };
        unit_masks.push(list);
    }
    job.units = unit_masks
        .iter()
        .map(|l| nest::Unit { size: l.first().map_or(0.0, |x| x.2.cells as f64), masks: l.iter().map(|(a, id, m)| nest::UnitMask { a: *a, mask: *id, ox: m.ox, oy: m.oy }).collect() })
        .collect();
    let refs: Vec<&nest::MaskData> = masks.iter().map(|m| &**m).collect();
    let (spots, centre) = nest::place(&job, &refs, &mut |ok| {
        if let Some(c) = ctl.as_ref().filter(|_| ok) {
            c.placed.fetch_add(1, Relaxed);
        }
        !off()
    });
    if off() {
        return NestResult::default();
    }
    // Antwort übernehmen: je Teil drehen (um seine Mitte) und verschieben, dann ggf. der ganze Block mittig
    let mut r = NestResult { total: punits.len(), ..Default::default() };
    let mut done: Vec<usize> = Vec::new();
    for (k, spot) in spots {
        let u = &punits[k];
        let Some(q) = spot else {
            r.failed += 1;
            r.failed_ids.extend(members[k].iter().filter_map(|&i| all.get(i)).map(|s| s["id"].clone()));
            continue;
        };
        let (cx, cy) = (u["cx"].as_f64().unwrap_or(0.0), u["cy"].as_f64().unwrap_or(0.0));
        let [dx, dy] = [q.dx, q.dy].map(|v| if v.is_finite() { v } else { 0.0 });
        for &i in &members[k] {
            if q.a != 0.0 {
                shapes::rotate_shape(&mut all[i], cx, cy, q.a);
            }
            shapes::translate_shape(&mut all[i], dx, dy);
        }
        done.extend(&members[k]);
        r.placed += 1;
    }
    if let Some((dx, dy)) = centre.and_then(|c| c.by) {
        for &i in &done {
            shapes::translate_shape(&mut all[i], dx, dy);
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
    /// es wird gerade gerechnet
    busy: Option<Busy>,
}

impl NestWin {
    pub fn new(o: Opts, n: usize, has_container: bool, mill: bool) -> Self {
        let (gap_s, margin_s) = (crate::jsmath::js_num(o.gap), crate::jsmath::js_num(o.margin));
        NestWin { o, gap_s, margin_s, n, has_container, inside: true, mill, busy: None }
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
    let ids: HashSet<String> = ids.iter().map(Value::to_string).collect();
    all.iter().enumerate().filter(|(_, s)| ids.contains(&s["id"].to_string())).map(|(i, _)| i).collect()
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

// ------------------------------------------------------------------ Rechnung in einem eigenen Faden

/// der Faden rechnet: Fortschritt, Antwort und der Stand der Zeichnung, für den sie gilt
pub struct Busy {
    ctl: Arc<Ctl>,
    rx: mpsc::Receiver<Option<Done>>,
    rev: u64,
    active: usize,
    /// Namen und Arten der Betten
    list: Option<Value>,
}

struct Input {
    p: crate::project::Project,
    /// eigener Verlauf: Muster und verknüpfte Kopien ziehen darin nach, bevor der Rest auf andere Betten geht
    ed: crate::edit::Editor,
    st: crate::settings::Settings,
    o: Opts,
    gap: f64,
    /// Stellen und Kennungen der Formen, die verschachtelt werden
    list: Vec<usize>,
    ids: Vec<Value>,
    container: Option<usize>,
}

struct Done {
    p: crate::project::Project,
    ed: crate::edit::Editor,
    o: Opts,
    ids: Vec<Value>,
    inside: bool,
    /// erstes Bett: was liegt, was nicht, und seine Formen danach
    r: NestResult,
    made: Vec<Value>,
    /// auf weitere Betten verteilt (dann gelten die Betten aus `p`)
    spread: Option<Spread>,
}
#[derive(Default)]
struct Spread {
    /// Bett und Zahl der Teile darauf
    used: Vec<(usize, usize)>,
    /// so viele passen nicht einmal auf dieses leere Bett
    too_big: Option<(usize, usize)>,
    /// so viele liegen noch lose auf dem letzten Bett: mehr Betten als `MAX_BEDS` wären nötig
    left: usize,
}

/// Abstand zu verbrauchter Fläche: Werkzeug und Rand der Material-Platte
fn clear_of(st: &crate::settings::Settings, mode: &str, mem: &[&Value]) -> f64 {
    let margin = st.json("cnc_craft_stock_options").and_then(|v| v.get("margin").and_then(Value::as_f64)).filter(|m| m.is_finite() && *m >= 0.0).unwrap_or(2.0);
    2.0 * mem.iter().map(|s| crate::dupwin::tool_radius(st, mode, s)).fold(0.0, f64::max) + margin
}

impl Input {
    /// None = abgebrochen
    fn run(self, ctl: Option<Arc<Ctl>>) -> Option<Done> {
        let Input { mut p, mut ed, st, o, gap, list, ids, container } = self;
        let off = ctl.clone();
        let mut work = Work { ctl, ..Default::default() };
        let mode = p.machine_mode(p.active).to_string();
        let (mut r, mut made) = (NestResult::default(), Vec::new());
        {
            let clear = |mem: &[&Value]| clear_of(&st, &mode, mem);
            let env = Env { bed: p.bed, plate: plate(&st, &mode, p.active), clearance: &clear };
            ed.change(&mut p, |all, _, _| {
                r = nest_with(all, &[list], &o, gap, container, false, &env, &mut work);
                made = all.to_vec();
            });
        }
        let stopped = || off.as_ref().is_some_and(|c| c.off());
        let spill = container.is_none() && r.failed > 0 && o.overflow && r.total > 0;
        let spread = (spill && !stopped()).then(|| spread(&mut p, &st, &o, gap, &r, &mut work));
        (!stopped()).then_some(Done { p, ed, o, ids, inside: container.is_some(), r, made, spread })
    }
}

/// So viele weitere Betten höchstens: eine große Wand braucht auf einer kleinen Maschine schnell ein paar hundert
const MAX_BEDS: usize = 1000;

/// Was nicht aufs aktive Bett gepasst hat, kommt aufs nächste Bett derselben Maschine (gibt es keins, wird eins
/// angelegt) und wird dort verschachtelt – bis alles liegt. Passt ein Teil nicht mal auf ein leeres Bett: zu groß.
fn spread(p: &mut crate::project::Project, st: &crate::settings::Settings, o: &Opts, gap: f64, first: &NestResult, work: &mut Work) -> Spread {
    let start = p.active;
    let mut out = Spread { used: vec![(start, first.placed)], ..Default::default() };
    let mut left = first.failed_ids.clone();
    let mut guard = 0;
    while !left.is_empty() && guard < MAX_BEDS && !work.ctl.as_ref().is_some_and(|c| c.off()) {
        let cur = p.active;
        let modes: Vec<String> = (0..p.beds.len()).map(|i| p.machine_mode(i).to_string()).collect();
        let target = crate::bedmode::next_same(&modes, cur).unwrap_or_else(|| {
            let m = modes[cur].clone();
            let i = p.add_bed();
            p.set_bed_field(i, "mode", Some(json!(m)));
            i
        });
        let was_empty = p.beds.get(target).is_some_and(Vec::is_empty);
        let idx = ids_at(p.shapes(), &left);
        p.move_to_bed(&idx, target);
        p.set_active(target);
        let mode = p.machine_mode(target).to_string();
        let only = ids_at(p.shapes(), &left);
        let clear = |mem: &[&Value]| clear_of(st, &mode, mem);
        let env = Env { bed: p.bed, plate: plate(st, &mode, target), clearance: &clear };
        let r = nest_with(p.shapes_mut(), &[only], o, gap, None, false, &env, work);
        if r.placed > 0 {
            out.used.push((target, r.placed));
        }
        if r.placed == 0 && was_empty {
            out.too_big = Some((r.failed, target));
            break;
        }
        left = r.failed_ids;
        guard += 1;
    }
    out.left = if out.too_big.is_none() { left.len() } else { 0 };
    p.set_active(start);
    out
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
        if let Some(b) = w.busy.take() {
            w.busy = self.nest_wait(ctx, b);
            if w.busy.is_some() {
                self.nest_win = Some(w);
            }
            return;
        }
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
        w.busy = self.nest_start(ctx, o, w.has_container && w.inside);
        if w.busy.is_some() {
            self.nest_win = Some(w);
        }
    }

    /// Viele Teile dauern: in einem eigenen Faden rechnen, solange zeigt das Fenster den Fortschritt
    fn nest_start(&mut self, ctx: &egui::Context, o: Opts, inside: bool) -> Option<Busy> {
        let input = self.nest_input(o, inside);
        let ctl = Arc::new(Ctl::default());
        let (tx, rx) = mpsc::channel();
        let busy = Busy { ctl: ctl.clone(), rx, rev: self.project.beds.rev(), active: self.project.active, list: self.project.data.get("beds").cloned() };
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(input.run(Some(ctl)));
            ctx2.request_repaint();
        });
        // das meiste ist sofort fertig: dann blitzt kein Fenster auf
        if let Ok(done) = busy.rx.recv_timeout(std::time::Duration::from_millis(120)) {
            self.nest_take(done);
            return None;
        }
        Some(busy)
    }

    /// Fenster, solange der Faden rechnet. None = fertig oder abgebrochen
    fn nest_wait(&mut self, ctx: &egui::Context, b: Busy) -> Option<Busy> {
        // inzwischen gezeichnet, Bett oder Projekt gewechselt: das Ergebnis passt nicht mehr
        if b.rev != self.project.beds.rev() || b.active != self.project.active || b.list.as_ref() != self.project.data.get("beds") {
            b.ctl.cancel.store(true, Relaxed);
            self.log(self.tx.t("nest.changed"));
            return None;
        }
        match b.rx.try_recv() {
            Ok(done) => {
                self.nest_take(done);
                return None;
            }
            // der Faden ist ohne Antwort weg
            Err(mpsc::TryRecvError::Disconnected) => return None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let (mut open, mut stop) = (true, false);
        crate::theme::window(self.tx.t("nest.title")).id(egui::Id::unique("nest-win")).open(&mut open).collapsible(false).resizable(false).default_width(360.0).show(ctx, |ui| {
            let (n, all) = (b.ctl.placed.load(Relaxed), b.ctl.total.load(Relaxed));
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(self.tx.t("mesh.busy"));
                if all > 0 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format!("{n} / {all}")).color(theme::MUTED)));
                }
            });
            ui.add(egui::ProgressBar::new(if all > 0 { n as f32 / all as f32 } else { 0.0 }).desired_height(6.0));
            ui.add_space(4.0);
            stop = ui.button(self.tx.t("dlg.cancel")).clicked();
        });
        if !open || stop || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            b.ctl.cancel.store(true, Relaxed);
            return None;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(80));
        Some(b)
    }

    /// Verschachteln ohne Fenster: rechnet hier und wartet (Zugriff für KI)
    pub(crate) fn nest_run(&mut self, o: Opts, inside: bool) {
        let done = self.nest_input(o, inside).run(None);
        self.nest_take(done);
    }

    /// alles, was die Rechnung braucht, als eigene Kopie
    fn nest_input(&mut self, o: Opts, inside: bool) -> Input {
        let st = crate::settings::Settings::load();
        let mode = self.nest_mode();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let all = self.project.shapes();
        let n = all.len();
        let sel: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().filter(|&i| i < n).collect();
        // was verschachtelt wird: die Auswahl, sonst alles
        let list: Vec<usize> = if sel.is_empty() { crate::drawlayers::open(all) } else { sel.clone() };
        let gap = if o.share {
            let l: Vec<&Value> = list.iter().filter_map(|&i| lib.bed.get(i)).collect();
            crate::stripswin::cut_width(&l, &mode, &lib)
        } else {
            o.gap
        };
        // in eigener Kontur: die größte ausgewählte geschlossene Form ist die Umrandung, der Rest wird hineingelegt
        let c = container(all, &sel).filter(|_| inside);
        let list = match c {
            Some(c) => {
                let cg = all[c].get("groupId").filter(|g| shapes::truthy(Some(g)));
                sel.iter().copied().filter(|&i| i != c && !(cg.is_some() && all[i].get("groupId") == cg)).collect()
            }
            None => list,
        };
        let ids = list.iter().map(|&i| all[i]["id"].clone()).collect();
        let mut ed = crate::edit::Editor::new(self.ed.seed.rotate_left(17));
        ed.sel = self.ed.sel.clone();
        Input { p: self.project.clone(), ed, st, o, gap, list, ids, container: c }
    }

    /// Ergebnis übernehmen und melden
    fn nest_take(&mut self, done: Option<Done>) {
        let Some(d) = done else { return };
        let r = &d.r;
        let n = [("n", r.placed.to_string()), ("total", r.total.to_string()), ("failed", r.failed.to_string())];
        let short = |t: &Texts, k: &str| t.tv(k, &n[..1]);
        let spill = d.spread.is_some();
        match d.spread {
            None => {
                self.ed.change(&mut self.project, |all, _, _| *all = d.made);
                let m = if r.total == 0 {
                    self.tx.t("nest.empty")
                } else if d.inside {
                    if r.failed > 0 { self.tx.tv("nest.insidePartial", &n) } else { short(&self.tx, "nest.insideDone") }
                } else if r.failed > 0 {
                    self.tx.tv("nest.partial", &n)
                } else {
                    short(&self.tx, "nest.done")
                };
                self.log(m);
            }
            Some(s) => {
                let before = self.project.take_beds(d.p);
                self.ed.notes.extend(d.ed.notes);
                // ein Schritt über alle Betten: Rückgängig holt die Teile zurück und nimmt die neuen Betten wieder weg
                self.ed.record_moved(&self.project, before);
                self.ed.sel.clear();
                self.refresh(true);
                if let Some((n, bed)) = s.too_big {
                    let m = self.tx.tv("nest.tooBig", &[("n", n.to_string()), ("name", self.bed_label(bed))]);
                    self.log(m);
                }
                if s.left > 0 {
                    let placed: usize = s.used.iter().map(|u| u.1).sum();
                    self.log(self.tx.tv("nest.partial", &[("n", placed.to_string()), ("total", (placed + s.left).to_string()), ("failed", s.left.to_string())]));
                }
                let list: Vec<String> = s.used.iter().map(|(b, n)| format!("{} ({n})", self.bed_label(*b))).collect();
                let m = self.tx.tv("nest.spread", &[("list", list.join(", "))]);
                self.log(m);
            }
        }
        self.nest_after(&d.ids, &d.r.failed_ids, &d.o);
        if !spill || !d.ids.is_empty() {
            self.refresh(false);
        }
    }

    /// Nach dem Verschachteln: Nachbarn auf einen gemeinsamen Schnitt zusammenschieben, dann Stege setzen (after_nest)
    fn nest_after(&mut self, list: &[Value], failed: &[Value], o: &Opts) {
        let st = crate::settings::Settings::load();
        let mode = self.nest_mode();
        let gone: HashSet<usize> = ids_at(self.project.shapes(), failed).into_iter().collect();
        let parts: Vec<usize> = ids_at(self.project.shapes(), list).into_iter().filter(|i| !gone.contains(i)).collect();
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
        let rows_on = m.data.runs.iter().filter(|r| !r.is_empty()).count();
        assert!((12..=14).contains(&rows_on), "{rows_on}");
        let widest = m.data.runs.iter().flat_map(|r| r.iter().map(|q| q.1 - q.0 + 1)).max().unwrap();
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

    /// Auf jedem Bett: verschachtelte Teile halten von allem anderen den Abstand
    fn apart(beds: &[Vec<Value>], still: &[Value], gap: f64) -> Result<(), String> {
        for b in beds {
            let l: Vec<(bool, Bounds)> = b.iter().map(|s| (still.contains(&s["id"]), shape_bounds(s).unwrap())).collect();
            for (i, (sa, a)) in l.iter().enumerate() {
                for (sc, c) in l.iter().skip(i + 1).filter(|q| !(*sa && q.0)) {
                    let (dx, dy) = ((c.min_x - a.max_x).max(a.min_x - c.max_x), (c.min_y - a.max_y).max(a.min_y - c.max_y));
                    // über Eck zählt die schräge Entfernung
                    if dx.max(0.0).hypot(dy.max(0.0)) < gap * MM - 1e-6 {
                        return Err(format!("{sa} {a:?} / {sc} {c:?}"));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn selected_parts_go_around_what_stays() {
        let mut r = 77u64;
        let mut rnd = |a: f64, b: f64| {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            a + (b - a) * ((r >> 33) as f64 / (1u64 << 31) as f64)
        };
        let mut seed = 21u64;
        let mut spread = 0;
        for case in 0..16 {
            let mut t = crate::slots::tests::app();
            t.app.project = crate::project::Project::empty();
            t.app.project.bed = [200.0, 150.0];
            // drei bleiben liegen, eine davon ragt über den Rand des Bettes
            let mut all = vec![rect(&mut seed, -12.3, -8.0, 40.0, 30.0)];
            all.extend((0..2).map(|_| { let (x, y) = (rnd(0.0, 150.0), rnd(0.0, 110.0)); rect(&mut seed, x, y, rnd(5.0, 45.0), rnd(5.0, 35.0)) }));
            let n = 4 + 2 * case;
            // die übrigen liegen neben dem Bett (übereinander gälten sie als ein Teil mit Loch)
            all.extend((0..n).map(|i| rect(&mut seed, i as f64 * 60.0, 200.0, rnd(20.0, 50.0), rnd(15.0, 35.0))));
            *t.app.project.shapes_mut() = all.clone();
            // auf dem zweiten Bett liegt auch schon etwas
            t.app.project.add_bed();
            let there = rect(&mut seed, 30.0, 20.0, 60.0, 50.0);
            t.app.project.set_active(1);
            t.app.project.shapes_mut().push(there.clone());
            t.app.project.set_active(0);
            t.app.ed.reset();
            t.app.ed.sel = (3..3 + n).collect();
            let anchor = ["bl", "tr", "mc", "tl"][case % 4].to_string();
            let mut o = Opts { gap: 3.0, margin: 5.0, rotate: "none".into(), anchor, overflow: true, ..Opts::default() };
            fix_dir(&mut o);
            t.app.nest_run(o, false);
            let still: Vec<Value> = all[..3].iter().chain([&there]).map(|s| s["id"].clone()).collect();
            let beds: Vec<Vec<Value>> = t.app.project.beds.iter().cloned().collect();
            assert_eq!(beds[0][..3], all[..3], "was liegen bleibt, bewegt sich nicht");
            assert_eq!(beds.iter().map(Vec::len).sum::<usize>(), n + 4, "{case}: nichts verloren");
            if let Err(e) = apart(&beds, &still, 3.0) {
                panic!("{case}: {e}");
            }
            spread += usize::from(beds[1].len() > 1);
        }
        assert!(spread > 3, "{spread}");
    }

    /// Eine große Wand auf einer kleinen Maschine: es werden so viele Betten, wie nötig sind
    #[test]
    fn more_than_a_hundred_beds() {
        let mut seed = 9u64;
        let mut t = crate::slots::tests::app();
        t.app.project = crate::project::Project::empty();
        t.app.project.bed = [200.0, 150.0];
        *t.app.project.shapes_mut() = (0..130).map(|i| rect(&mut seed, i as f64 * 200.0, 0.0, 150.0, 100.0)).collect();
        t.app.ed.reset();
        let before = t.app.project.beds.clone();
        t.app.nest_run(Opts { overflow: true, ..Opts::default() }, false);
        assert_eq!(t.app.project.beds.len(), 130);
        // Rückgängig: alles wieder auf einem Bett
        t.app.history_to(0);
        assert_eq!(t.app.project.beds, before);
        t.app.history_to(1);
        assert_eq!(t.app.project.beds.len(), 130);
        for b in t.app.project.beds.iter() {
            let q = shape_bounds(&b[0]).unwrap();
            assert!(b.len() == 1 && q.min_x >= 0.0 && q.min_y >= 0.0 && q.max_x <= 200.0 * MM && q.max_y <= 150.0 * MM, "{q:?}");
        }
    }

    /// Kopien eines änderbaren Musters auf mehreren Betten: jede bleibt genau einmal da, auch nach der nächsten Änderung
    #[test]
    fn a_pattern_over_several_beds_stays_complete() {
        for (cols, first) in [(2.0, false), (3.0, false), (3.0, true)] {
            let mut seed = 5u64;
            let mut t = crate::slots::tests::app();
            t.app.project = crate::project::Project::empty();
            t.app.project.bed = [200.0, 150.0];
            // ein großes Teil dabei, das zuerst Platz bekommt: das Original des Musters rutscht so auch auf andere Betten
            let mut all = vec![rect(&mut seed, 0.0, 0.0, 60.0, 50.0)];
            if first {
                all.push(rect(&mut seed, 900.0, 0.0, 180.0, 130.0));
            }
            t.app.ed.reset();
            t.app.ed.add(&mut t.app.project, all);
            t.app.ed.sel = [0].into();
            let o = crate::editcmd::ArrayOpts { kind: "grid".into(), cols, rows: 4.0, spacing: "gap".into(), gap_x: 10.0, gap_y: 10.0, count: 6.0, total: 360.0, rotate: true, cx: 0.0, cy: 0.0 };
            t.app.ed.change(&mut t.app.project, |l, sel, seed| drop(crate::patterns::create(l, sel, seed, &o)));
            let n = t.app.project.shapes().len();
            assert_eq!(n, cols as usize * 4 + usize::from(first));
            t.app.ed.sel.clear();
            t.app.nest_run(Opts { overflow: true, ..Opts::default() }, false);
            let count = |t: &crate::slots::tests::T| t.app.project.beds.iter().map(Vec::len).collect::<Vec<_>>();
            let was = count(&t);
            assert!(was.len() > 1 && was.iter().sum::<usize>() == n, "{was:?}");
            for b in 0..was.len() {
                t.app.project.set_active(b);
                t.app.ed.sel = [0].into();
                t.app.ed.move_by(&mut t.app.project, 2.0, 0.0);
                assert_eq!(count(&t), was, "Bett {b}");
            }
            t.app.history_to(2);
            assert_eq!(count(&t), [n]);
        }
    }

    /// Ein Projekt mit nur einem Bett verteilt und gespeichert: beim Öffnen liegt jedes Teil wieder auf seinem Bett
    #[test]
    fn spread_parts_are_saved_with_their_beds() {
        let mut seed = 9u64;
        let mut t = crate::slots::tests::app();
        t.app.project = crate::project::Project::empty();
        t.app.project.bed = [200.0, 150.0];
        t.app.project.data.insert("bed".into(), json!({ "w": 200, "h": 150 }));
        *t.app.project.shapes_mut() = (0..5).map(|i| rect(&mut seed, i as f64 * 200.0, 0.0, 80.0, 100.0)).collect();
        t.app.ed.reset();
        let open = |app: &crate::App| crate::project::Project::parse(&app.project.to_text()).unwrap_or_else(|_| panic!("opens"));
        t.app.nest_run(Opts { overflow: true, ..Opts::default() }, false);
        t.app.project.set_bed_field(2, "name", Some(json!("Rest")));
        let p = open(&t.app);
        assert_eq!(p.beds.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!((&p.beds, p.bed_name(2).as_str()), (&t.app.project.beds, "Rest"));
        // zurückgenommen und wiederholt ebenso
        t.app.history_to(0);
        assert_eq!(open(&t.app).beds, t.app.project.beds);
        t.app.history_to(1);
        let p = open(&t.app);
        assert_eq!((p.beds.len(), &p.beds, p.bed_name(2).as_str()), (3, &t.app.project.beds, "Rest"));
    }

    #[test]
    fn nesting_in_its_own_thread() {
        let mut seed = 3u64;
        let mut t = crate::slots::tests::app();
        t.app.project = crate::project::Project::empty();
        t.app.project.bed = [200.0, 150.0];
        *t.app.project.shapes_mut() = (0..30).map(|i| rect(&mut seed, i as f64 * 50.0, 3.0, 30.0 + (i % 7) as f64, 25.0)).collect();
        t.app.ed.reset();
        let before = t.app.project.beds.clone();
        let o = Opts { overflow: true, ..Opts::default() };
        // abgebrochen: keine Antwort
        let ctl = Arc::new(Ctl::default());
        ctl.cancel.store(true, Relaxed);
        assert!(t.app.nest_input(o.clone(), false).run(Some(ctl)).is_none());
        let ctx = egui::Context::default();
        let busy = |app: &crate::App| {
            let (tx, rx) = mpsc::channel();
            (tx, Busy { ctl: Arc::new(Ctl::default()), rx, rev: app.project.beds.rev(), active: app.project.active, list: app.project.data.get("beds").cloned() })
        };
        let frame = |app: &mut crate::App, b: Busy| {
            let (mut b, mut left) = (Some(b), None);
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                if let Some(b) = b.take() {
                    left = app.nest_wait(ui.ctx(), b);
                }
            });
            left
        };
        // solange nichts kommt, bleibt das Fenster
        let (tx, b) = busy(&t.app);
        let b = frame(&mut t.app, b).expect("wartet noch");
        // die Antwort gilt
        let done = t.app.nest_input(o.clone(), false).run(None);
        tx.send(done).unwrap();
        assert!(frame(&mut t.app, b).is_none());
        let made = t.app.project.beds.clone();
        assert!(made != before && made.len() > 1);
        assert!(apart(&made, &[], 3.0).is_ok());
        // inzwischen gezeichnet: die Antwort passt nicht mehr und wird verworfen
        t.app.project.beds = before.clone();
        let (tx, b) = busy(&t.app);
        let ctl = b.ctl.clone();
        tx.send(t.app.nest_input(o, false).run(None)).unwrap();
        t.app.project.shapes_mut().pop();
        assert!(frame(&mut t.app, b).is_none() && ctl.cancel.load(Relaxed));
        assert_eq!(t.app.project.beds.len(), 1);
        assert_eq!(t.app.project.shapes().len(), 29);
    }

    #[test]
    fn remembered_rasters_change_nothing() {
        let mut seed = 8u64;
        let mk = |seed: &mut u64| -> Vec<Value> {
            (0..14).map(|i| if i % 3 == 0 { crate::edit::circle(seed, 80.0 + i as f64 * 100.0, 290.0, 26.0 + (i % 4) as f64) } else { rect(seed, i as f64 * 50.0, 9.0, 34.0 + (i % 5) as f64, 18.0) }).collect()
        };
        let all = mk(&mut seed);
        let env = Env { bed: [160.0, 90.0], plate: None, clearance: &no_clear };
        for rot in ROTS {
            let o = Opts { rotate: rot.into(), ..Opts::default() };
            let mut shared = Work::default();
            for only in [(0..14).collect::<Vec<_>>(), (3..14).collect(), (0..14).step_by(2).collect()] {
                let (mut a, mut b) = (all.clone(), all.clone());
                let ra = nest_with(&mut a, &[only.clone()], &o, 3.0, None, false, &env, &mut shared);
                let rb = nest_with(&mut b, &[only.clone()], &o, 3.0, None, false, &env, &mut Work::default());
                assert_eq!((ra.placed, ra.failed, ra.failed_ids), (rb.placed, rb.failed, rb.failed_ids));
                assert_eq!(a, b, "{rot} {only:?}");
            }
        }
    }

    #[test]
    fn container_and_texts() {
        let mut seed = 9u64;
        let all = vec![rect(&mut seed, 0.0, 0.0, 100.0, 100.0), rect(&mut seed, 10.0, 10.0, 10.0, 10.0)];
        assert_eq!(container(&all, &[0, 1]), Some(0));
        assert_eq!(container(&all, &[0]), None);
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            for k in [
                "nest.inside", "nest.insideTip", "nest.insideDone", "nest.insidePartial", "nest.overflow", "nest.overflowTip", "nest.share", "nest.shareTip", "nest.strips", "nest.stripsTip", "nest.shared", "nest.tooBig",
                "nest.spread", "nest.title", "nest.scopeSel", "nest.scopeAll", "nest.gap", "nest.margin", "nest.rotate", "nest.rotNone", "nest.rotAuto", "nest.holes", "nest.millHint", "nest.start", "nest.dir", "nest.run",
                "nest.empty", "nest.done", "nest.partial", "nest.a.tl", "nest.a.mc", "nest.a.br", "nest.d.right", "nest.d.up", "bed.name", "nest.changed",
            ] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
