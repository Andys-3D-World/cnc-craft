//! 3D-MODELL EINLESEN UND ALS 2D-KONTUREN EINFÜGEN – die Rechnung des 3D-Import-Fensters ohne Oberfläche, Schritt für
//! Schritt wie in der App (src-ui/stlins.rs + src-ui/stlw.rs):
//! - Lesen: STL (stlslice.rs), 3MF und OBJ (meshimport.rs), PLY und GLB (meshmore.rs) – unverändert aus der App; Fehler als übersetzter Text wie
//!   parseStl (stlLoader.ts) und meshErrorText (meshRust.ts)
//! - STEP: OpenCascade als WebAssembly wie in der App (public/occt, stepocct.rs), gerechnet im Hintergrund (stepjob.rs)
//! - Ansicht, Schnitthöhe, „Automatisch“ (größter Umriss), „Automatisch zerlegen“ (Taschen mit Tiefe) und das Einfügen:
//!   Teil 10 mm vom Nullpunkt, Maßstab, Löcher an/aus, jedes Teil eine Gruppe, dieselben Meldungen
//! Herkunfts-Stempel für „Zeichnung neu einlesen“ wie die App (`imp` mit Schnitt-Einstellungen `m`, reimport.rs);
//! beim Neu-Einlesen bleiben die Konturen in Modell-Koordinaten (raw, Lauf "file"). Zwillings-Test: `tests/fixtures/model-import-twins.json` (native/tests/model-import-fixtures.ts).
use crate::edit::polyline;
use crate::jsmath::js_num;
use crate::shapes;
use crate::stlslice::{self, Slab, Slice, View, Welded};
use crate::texts::Texts;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{atomic::AtomicBool, Arc};

/// Welt-Pixel je Millimeter (MM_TO_PIXEL)
const MM: f64 = 2.0;
/// Abstand zum Nullpunkt (MARGIN_MM in stlins.rs)
const MARGIN_MM: f64 = 10.0;
/// Blickrichtungen in der Reihenfolge der Knöpfe
pub const VIEWS: [&str; 6] = ["top", "front", "left", "bottom", "back", "right"];
/// Endungen der 3D-Modelle (MODEL_EXTENSIONS)
pub const EXTS: [&str; 8] = ["stl", "3mf", "obj", "ply", "glb", "gltf", "step", "stp"];

/// gelesenes Modell
pub struct Model {
    pub name: String,
    /// Dreiecke, 9 Zahlen je Dreieck (für 3D-Fräsen, Bearbeiten, Schichten)
    pub positions: Vec<f32>,
    pub welded: Welded,
    /// Größe X, Y, Z wie im Kopf des Fensters (`toFixed(1)`)
    pub size: [String; 3],
}

/// `x.toFixed(n)`
fn fixed(x: f64, n: usize) -> String {
    crate::jsmath::to_fixed(x, n)
}

/// Endung klein, ohne Punkt
fn ext(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_lowercase()
}

pub fn is_model(name: &str) -> bool {
    EXTS.contains(&ext(name).as_str())
}

/// Grenze der Dreiecke: OBJ_MAX_TRIANGLES.toLocaleString() – 5.000.000 mit dem Tausender-Zeichen der Sprache
fn limit(tx: &Texts) -> String {
    let sep = match tx.lang.as_str() {
        "en" => ",",
        "fr" | "pl" => "\u{a0}",
        _ => ".",
    };
    ["5", "000", "000"].join(sep)
}

/// Fehler aus meshimport.rs → Meldung (meshErrorText in meshRust.ts)
fn mesh_error(tx: &Texts, kind: &str, e: &str) -> String {
    let words = ["tooBigFile", "tooMany", "badNumber", "badIndex", "noVertices", "noFaces"];
    let (head, line) = match e.split_once(" line ") {
        Some((h, l)) if l.chars().all(|c| c.is_ascii_digit()) && !l.is_empty() => (h, l.to_string()),
        _ => (e, "0".to_string()),
    };
    if words.contains(&head) {
        return tx.tv(&format!("m3d.errObj.{head}"), &[("line", line), ("n", limit(tx))]);
    }
    if e == "noTriangles" {
        return tx.t("stl.errNoTriangles");
    }
    if let Some(m) = e.strip_prefix("zip: method ").filter(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_digit())) {
        return tx.tv("m3d.errZipMethod", &[("m", m.to_string())]);
    }
    let word = |p: &str| e.strip_prefix(p).is_some_and(|r| r.is_empty() || !r.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_'));
    if word("zip") || word("inflate") {
        return tx.t("m3d.errZip");
    }
    tx.t(if kind == "3mf" { "m3d.err3mf" } else { "imp.error" })
}

/// Fehler aus meshmore.rs (PLY, GLB, GLTF) → Meldung
fn more_error(tx: &Texts, kind: &str, e: &str) -> String {
    let fmt = [("fmt", kind.to_uppercase())];
    match e {
        "noVertices" | "noFaces" => tx.tv("m3d.errNoFaces", &fmt),
        "tooMany" => tx.tv("m3d.errMany", &[("n", limit(tx))]),
        "packed" => tx.t("m3d.errPacked"),
        "otherFile" => tx.t("m3d.errTwoFiles"),
        "oldGlb" => tx.t("m3d.errOldGlb"),
        _ => tx.tv("m3d.errBroken", &fmt),
    }
}

/// Datei lesen und zusammenfügen. Ok: Modell und die Meldungen danach (Einheit bei OBJ, Größe). Err: fertiger Text
/// für `stl.loadError`. Die Zeile „Lese …“ schreibt der Aufrufer vorher.
pub fn read(tx: &Texts, name: &str, bytes: &[u8]) -> Result<(Model, Vec<String>), String> {
    read_step(tx, name, bytes, &Default::default())
}

/// wie `read`, eine STEP-Datei kann dabei abgebrochen werden (dauert lange: nur im Hintergrund rufen)
pub fn read_step(tx: &Texts, name: &str, bytes: &[u8], cancel: &Arc<AtomicBool>) -> Result<(Model, Vec<String>), String> {
    let e = ext(name);
    let mut lines = Vec::new();
    let (positions, min, max, fmt) = match e.as_str() {
        "step" | "stp" => {
            let s = crate::stepocct::read(bytes.to_vec(), cancel).map_err(|f| crate::stepjob::fail_text(tx, &f))?;
            let m = crate::meshimport::summary(&s.positions);
            (s.positions, m.min, m.max, "STEP".into())
        }
        "3mf" | "obj" => {
            let p = if e == "3mf" { crate::meshimport::parse_3mf(bytes) } else { crate::meshimport::parse_obj(bytes) };
            let p = p.map_err(|er| mesh_error(tx, &e, &er))?;
            // positionsFromRaw: ganze Dreiecke, nur endliche Zahlen
            if p.is_empty() || p.len() % 9 != 0 || !p.iter().all(|v| v.is_finite()) {
                return Err(mesh_error(tx, &e, "noTriangles"));
            }
            let s = crate::meshimport::summary(&p);
            if e == "obj" {
                lines.push(tx.t("m3d.objUnits"));
            }
            (p, s.min, s.max, e.to_uppercase())
        }
        "ply" | "glb" | "gltf" => {
            let ply = e == "ply";
            let p = if ply { crate::meshmore::parse_ply(bytes) } else { crate::meshmore::parse_glb(bytes) };
            let p = p.map_err(|er| more_error(tx, &e, &er))?;
            if p.is_empty() {
                return Err(more_error(tx, &e, "noFaces"));
            }
            let s = crate::meshimport::summary(&p);
            lines.push(tx.t(if ply { "m3d.plyUnits" } else { "m3d.glbUnits" }));
            (p, s.min, s.max, e.to_uppercase())
        }
        _ => {
            let m = stlslice::read_stl(bytes).map_err(|er| tx.t(if er == "small" { "stl.errSmall" } else { "stl.errNoTriangles" }))?;
            let f = tx.t(if stlslice::is_binary(bytes) { "stl.binary" } else { "stl.ascii" });
            (m.positions, m.min, m.max, f)
        }
    };
    let mesh = stlslice::Mesh { positions, min, max };
    let welded = stlslice::weld_mesh(&mesh);
    let size = [0, 1, 2].map(|i| fixed(max[i] - min[i], 1));
    let n = mesh.positions.len() / 9;
    lines.push(tx.tv(
        "stl.loaded",
        &[("n", n.to_string()), ("fmt", fmt), ("x", size[0].clone()), ("y", size[1].clone()), ("z", size[2].clone())],
    ));
    Ok((Model { name: name.to_string(), positions: mesh.positions, welded, size }, lines))
}

/// Modell aus fertigen Dreiecken (nach „Reparieren und bearbeiten“, reopen in stlins.rs): Format „3D“
pub fn from_positions(tx: &Texts, name: &str, pos: Vec<f32>) -> (Model, String) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (i, v) in pos.iter().enumerate() {
        lo[i % 3] = lo[i % 3].min(*v as f64);
        hi[i % 3] = hi[i % 3].max(*v as f64);
    }
    let mesh = stlslice::Mesh { positions: pos, min: lo, max: hi };
    let welded = stlslice::weld_mesh(&mesh);
    let size = [0, 1, 2].map(|i| fixed(hi[i] - lo[i], 1));
    let line = tx.tv(
        "stl.loaded",
        &[("n", (mesh.positions.len() / 9).to_string()), ("fmt", "3D".into()), ("x", size[0].clone()), ("y", size[1].clone()), ("z", size[2].clone())],
    );
    (Model { name: name.to_string(), positions: mesh.positions, welded, size }, line)
}

/// Ansichten eines Modells (je Blickrichtung einmal gerechnet, wie `with_vc` im Fenster)
#[derive(Default)]
pub struct Views {
    map: HashMap<String, (View, Slab)>,
    feats: HashMap<String, Value>,
}

impl Views {
    pub fn get<'a>(&'a mut self, m: &Welded, view: &str) -> Option<&'a (View, Slab)> {
        if !self.map.contains_key(view) {
            let vc = stlslice::view_coords(m, view).ok()?;
            let slab = stlslice::slab_index(m, &vc);
            self.map.insert(view.to_string(), (vc, slab));
        }
        self.map.get(view)
    }
    /// (min_w, max_w) der Ansicht
    pub fn range(&mut self, m: &Welded, view: &str) -> (f64, f64) {
        self.get(m, view).map(|(vc, _)| (vc.min_w, vc.max_w)).unwrap_or((0.0, 0.0))
    }
    pub fn best(&mut self, m: &Welded, view: &str) -> f64 {
        self.get(m, view).map(|(vc, slab)| stlslice::find_best_height(m, vc, slab, 40)).unwrap_or(f64::NAN)
    }
    pub fn slice(&mut self, m: &Welded, view: &str, h: f64) -> Option<Slice> {
        self.get(m, view).map(|(vc, slab)| stlslice::slice_mesh(m, vc, slab, h))
    }
    /// „Automatisch zerlegen“: einmal je Ansicht
    pub fn features(&mut self, m: &Welded, view: &str) -> Value {
        if let Some(f) = self.feats.get(view) {
            return f.clone();
        }
        let f = self.get(m, view).map(|(vc, slab)| stlslice::recognize_features(m, vc, slab)).unwrap_or(Value::Null);
        self.feats.insert(view.to_string(), f.clone());
        f
    }
}

/// Höhe aus dem Regler (0…1000)
pub fn height_of(slider: f64, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * (slider.trunc() / 1000.0)
}
/// Regler zur Höhe (set_slider_to_height)
pub fn slider_of(h: f64, lo: f64, hi: f64) -> f64 {
    let span = hi - lo;
    if span > 0.0 {
        crate::jsmath::js_round(((h - lo) / span) * 1000.0)
    } else {
        500.0
    }
}

/// Zahl aus einem Eingabefeld (`parseFloat(v) || d`)
pub fn pf_or(s: &str, d: f64) -> f64 {
    let v = crate::importdxf::parse_float(s.trim());
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

fn num_or(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d)
}

/// Punkte (u, v) → Bett-Pixel
fn place(pts: &[(f64, f64)], min_u: f64, min_v: f64, factor: f64) -> Vec<shapes::Pt> {
    pts.iter()
        .map(|(u, v)| shapes::Pt { x: ((u - min_u) * factor + MARGIN_MM) * MM, y: ((v - min_v) * factor + MARGIN_MM) * MM })
        .collect()
}

/// Herkunft der eingefügten Formen (stampImport): run = Import-Lauf (newId; beim Neu-Einlesen "file"), cut = Ansicht,
/// Höhe, Maßstab, Löcher, Erkennung (MeshCut), raw = in Modell-Koordinaten lassen (Neu-Einlesen)
pub struct Origin {
    pub run: String,
    pub cut: Value,
    pub raw: bool,
}

/// MeshCut {v, h, p, holes, feat} wie im Fenster der App
pub fn cut_of(view: &str, h: f64, pct: f64, holes: bool, feat: bool) -> Value {
    serde_json::json!({ "v": view, "h": crate::picture::jn(h), "p": crate::picture::jn(pct), "holes": holes, "feat": feat })
}

/// Bett → Modell (file_frame in stlins.rs): nur verschoben
fn file_frame(min_u: f64, min_v: f64, factor: f64) -> [f64; 6] {
    [1.0, 0.0, 0.0, 1.0, (min_u * factor - MARGIN_MM) * MM, (min_v * factor - MARGIN_MM) * MM]
}

/// Punkte aufs Bett, bei raw weiter in den Modell-Rahmen (on_model)
fn place_for(pts: &[(f64, f64)], min_u: f64, min_v: f64, factor: f64, o: &Origin) -> Vec<shapes::Pt> {
    let m = file_frame(min_u, min_v, factor);
    place(pts, min_u, min_v, factor)
        .into_iter()
        .map(|q| if o.raw { shapes::Pt { x: m[0] * q.x + m[2] * q.y + m[4], y: m[1] * q.x + m[3] * q.y + m[5] } } else { q })
        .collect()
}

/// stampImport mit to_file (beim Neu-Einlesen ohne: die Form liegt schon im Modell-Rahmen)
fn stamp(sh: &mut Value, m: &[f64; 6], o: &Origin, depth: Option<Value>) {
    let mut meta = serde_json::json!({ "f": o.run, "m": o.cut });
    if let Some(d) = depth {
        meta["d"] = d;
    }
    crate::reimport::stamp_import(sh, if o.raw { None } else { Some(m) }, &meta);
}

/// Schnitt → Formen (slice_to_shapes): Außenkontur „außen“, Loch „innen“, offene Linie „auf der Linie“
pub fn slice_shapes(s: &Slice, factor: f64, holes: bool, file: &str, seed: &mut u64, o: &Origin) -> Vec<Value> {
    let m = file_frame(s.min_u, s.min_v, factor);
    let mut out = Vec::new();
    for l in &s.loops {
        if l.is_hole && !holes {
            continue;
        }
        let mode = if !l.closed {
            "on-line"
        } else if l.is_hole {
            "inside"
        } else {
            "outside"
        };
        let pts: Vec<(f64, f64)> = l.points.iter().map(|p| (p.u, p.v)).collect();
        let mut sh = polyline(seed, &place_for(&pts, s.min_u, s.min_v, factor, o), l.closed, mode);
        sh["source"] = file.into();
        stamp(&mut sh, &m, o, None);
        out.push(sh);
    }
    crate::import::assign_parts(&mut out, seed);
    out
}

/// Erkannte Formen → Fräs-Formen mit Art und Tiefe (features_to_shapes): Taschen, Löcher, Umriss; je Art flach zuerst
pub fn feature_shapes(f: &Value, factor: f64, file: &str, seed: &mut u64, o: &Origin) -> Vec<Value> {
    let (min_u, min_v) = (num_or(f, "minU", f64::INFINITY), num_or(f, "minV", f64::INFINITY));
    let m = file_frame(min_u, min_v, factor);
    let mut list: Vec<&Value> = f.get("features").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let order = |x: &Value| match x.get("kind").and_then(Value::as_str) {
        Some("pocket") => 0.0,
        Some("inside") => 1.0,
        Some("outside") => 2.0,
        _ => f64::NAN,
    };
    // `order[a.kind] - order[b.kind] || a.depth - b.depth` (stabil wie Array.prototype.sort)
    list.sort_by(|a, b| {
        let d = order(a) - order(b);
        let d = if d != 0.0 && !d.is_nan() { d } else { num_or(a, "depth", f64::NAN) - num_or(b, "depth", f64::NAN) };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out = Vec::new();
    for x in list {
        let pts: Vec<(f64, f64)> = x
            .get("points")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|p| (num_or(p, "u", f64::NAN), num_or(p, "v", f64::NAN))).collect())
            .unwrap_or_default();
        let kind = x.get("kind").and_then(Value::as_str).unwrap_or("");
        let mut sh = polyline(seed, &place_for(&pts, min_u, min_v, factor, o), true, kind);
        // -+(depth * factor).toFixed(3)
        let d: f64 = fixed(num_or(x, "depth", f64::NAN) * factor, 3).parse().unwrap_or(f64::NAN);
        sh["millingDepth"] = crate::picture::jn(-d);
        sh["source"] = file.into();
        let md = sh["millingDepth"].clone();
        stamp(&mut sh, &m, o, Some(md));
        out.push(sh);
    }
    crate::import::assign_parts(&mut out, seed);
    out
}

/// Meldung nach dem Einfügen eines Schnitts (stl.inserted + stl.insertedOpen)
pub fn inserted_text(tx: &Texts, view: &str, s: &Slice, min_w: f64, pct: f64, holes: bool) -> String {
    let hv = s.height - min_w;
    let mut msg = tx.tv(
        "stl.inserted",
        &[
            ("view", tx.t(&format!("stl.view.{view}"))),
            ("h", fixed(hv, 2)),
            ("pct", js_num(pct)),
            ("outer", s.outer_count.to_string()),
            ("holes", if holes { s.hole_count.to_string() } else { "0".into() }),
        ],
    );
    if s.open_count > 0 {
        msg.push(' ');
        msg.push_str(&tx.tv("stl.insertedOpen", &[("n", s.open_count.to_string())]));
    }
    msg
}

/// Meldung nach dem Einfügen der erkannten Formen
pub fn feat_inserted_text(tx: &Texts, shapes: &[Value]) -> String {
    let n = |k: &str| shapes.iter().filter(|s| s.get("millingMode").and_then(Value::as_str) == Some(k)).count().to_string();
    tx.tv("stl.featInserted", &[("o", n("outside")), ("h", n("inside")), ("p", n("pocket"))])
}

/// `<…>`-Auszeichnungen weg, `<br>` = neue Zeile (Texte mit Farben wie stl.featInfo)
pub fn untag(s: &str) -> String {
    let s = s.replace("<br>", "\n");
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Info-Zeilen unter dem 2D-Bild beim Schnitt (update in stlw.rs); None = keine Kontur
pub fn slice_info(tx: &Texts, s: &Slice, pct: f64) -> Option<String> {
    if s.loops.is_empty() {
        return None;
    }
    let f = pct / 100.0;
    let open = if s.open_count > 0 { format!(", {} {}", s.open_count, tx.t("stl.open")) } else { String::new() };
    Some(format!(
        "{} {}, {} {}{}\n{}: {} × {} mm",
        s.outer_count,
        tx.t("stl.outer"),
        s.hole_count,
        tx.t("stl.holesCount"),
        open,
        tx.t("stl.size"),
        fixed((s.max_u - s.min_u) * f, 2),
        fixed((s.max_v - s.min_v) * f, 2)
    ))
}

/// Info und Warnungen bei „Automatisch zerlegen“ (update_features in stlw.rs)
pub fn feature_info(tx: &Texts, f: &Value, pct: f64) -> (Option<String>, String) {
    let k = pct / 100.0;
    let feats: Vec<&Value> = f.get("features").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let kind = |x: &Value| x.get("kind").and_then(Value::as_str).unwrap_or("").to_string();
    let n = |k2: &str| feats.iter().filter(|x| kind(x) == k2).count().to_string();
    let mut depths: Vec<f64> = vec![];
    for x in feats.iter().filter(|x| kind(x) == "pocket") {
        let d: f64 = fixed(num_or(x, "depth", f64::NAN) * k, 2).parse().unwrap_or(f64::NAN);
        if !depths.iter().any(|e| *e == d || (e.is_nan() && d.is_nan())) {
            depths.push(d);
        }
    }
    depths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let info = if feats.is_empty() {
        None
    } else {
        let mut s = untag(&tx.tv(
            "stl.featInfo",
            &[("o", n("outside")), ("h", n("inside")), ("p", n("pocket")), ("t", fixed(num_or(f, "thickness", f64::NAN) * k, 2))],
        ));
        if !depths.is_empty() {
            let d: Vec<String> = depths.iter().map(|x| js_num(*x)).collect();
            s += &format!("\n{}", tx.tv("stl.featDepths", &[("d", d.join(" / "))]));
        }
        Some(s)
    };
    let cnt = |k: &str| num_or(f, k, 0.0);
    let warn: Vec<String> = [
        (cnt("steps") != 0.0).then(|| tx.tv("stl.featSteps", &[("n", js_num(cnt("steps")))])),
        (cnt("fromBelow") != 0.0).then(|| tx.tv("stl.featBelow", &[("n", js_num(cnt("fromBelow")))])),
        (cnt("open") != 0.0).then(|| tx.tv("stl.openWarning", &[("n", js_num(cnt("open")))])),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect();
    (info, warn.join(" "))
}

/// Dreiecke in der gewählten Blickrichtung (cam3d in stlins.rs): an das 3D-Fräsen
pub fn view_positions(m: &Welded, view: &str) -> Result<Vec<f32>, String> {
    let vc = stlslice::view_coords(m, view)?;
    let at = |a: &Vec<f64>, i: usize| a.get(i).copied().unwrap_or(f64::NAN) as f32;
    Ok(m.tris.iter().flat_map(|&t| [at(&vc.u, t as usize), at(&vc.v, t as usize), at(&vc.w, t as usize)]).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Binäre STL aus Dreiecken (9 Zahlen je Dreieck)
    pub fn stl_bytes(tris: &[[f32; 9]]) -> Vec<u8> {
        let mut b = vec![0u8; 80];
        b.extend((tris.len() as u32).to_le_bytes());
        for t in tris {
            b.extend([0u8; 12]);
            for v in t {
                b.extend(v.to_le_bytes());
            }
            b.extend([0u8; 2]);
        }
        b
    }
    /// Quader als Dreiecke
    pub fn cube(x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32) -> Vec<[f32; 9]> {
        let p = |i: usize| -> [f32; 3] { [if i & 1 == 0 { x0 } else { x1 }, if i & 2 == 0 { y0 } else { y1 }, if i & 4 == 0 { z0 } else { z1 }] };
        let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let mut out = vec![];
        for q in quads {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                out.push([a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
            }
        }
        out
    }

    #[test]
    fn reads_a_cube_and_slices_it() {
        let tx = Texts::new("en");
        let (m, lines) = read(&tx, "box.stl", &stl_bytes(&cube(0.0, 0.0, 0.0, 20.0, 10.0, 5.0))).unwrap();
        assert_eq!(lines, vec!["[3D] 12 triangles (binary STL), size X 20.0 × Y 10.0 × Z 5.0 mm".to_string()]);
        let mut v = Views::default();
        let (lo, hi) = v.range(&m.welded, "top");
        assert_eq!((lo, hi), (0.0, 5.0));
        let s = v.slice(&m.welded, "top", 2.5).unwrap();
        assert_eq!(s.outer_count, 1);
        let mut seed = 7;
        let sh = slice_shapes(&s, 0.5, true, "box.stl", &mut seed, &Origin { run: "r".into(), cut: Value::Null, raw: false });
        assert_eq!(sh.len(), 1);
        assert_eq!(sh[0]["millingMode"], "outside");
        assert_eq!(sh[0]["w"].as_f64(), Some(20.0));
        assert_eq!(sh[0]["x"].as_f64(), Some(20.0));
        assert_eq!(inserted_text(&tx, "top", &s, lo, 50.0, true), "[STL] Inserted (view Top, height 2.50 mm, scale 50%): 1 outer contour(s), 0 hole(s).");
    }

    /// PLY (Millimeter) und GLTF (Meter, Y nach oben) gehen durch denselben Weg wie STL: gleiche Größe, Hinweis zur Einheit
    #[test]
    fn reads_ply_and_gltf() {
        use base64::Engine;
        use serde_json::json;
        let tx = Texts::new("en");
        let ply = "ply\nformat ascii 1.0\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\nelement face 6\nproperty list uchar int vertex_indices\nend_header\n\
            0 0 0\n20 0 0\n20 10 0\n0 10 0\n0 0 5\n20 0 5\n20 10 5\n0 10 5\n\
            4 0 3 2 1\n4 4 5 6 7\n4 0 1 5 4\n4 1 2 6 5\n4 2 3 7 6\n4 3 0 4 7\n";
        let (m, lines) = read(&tx, "Box.PLY", ply.as_bytes()).unwrap();
        assert!(lines.contains(&tx.t("m3d.plyUnits")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("PLY") && l.contains("X 20.0 × Y 10.0 × Z 5.0")), "{lines:?}");
        assert_eq!(Views::default().range(&m.welded, "top"), (0.0, 5.0));
        // derselbe Quader als GLTF: 0,02 × 0,01 × 0,005 m, die Höhe steht dort in Y
        let data: Vec<u8> = cube(0.0, 0.0, 0.0, 0.02, 0.005, 0.01).iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let g = json!({ "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 36, "type": "VEC3" }],
            "bufferViews": [{ "buffer": 0, "byteLength": data.len() }],
            "buffers": [{ "byteLength": data.len(), "uri": format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&data)) }] });
        let (_, lines) = read(&tx, "box.gltf", g.to_string().as_bytes()).unwrap();
        assert!(lines.contains(&tx.t("m3d.glbUnits")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("X 20.0 × Y 10.0 × Z 5.0")), "{lines:?}");
        // Fehler sind Sätze, keine Kürzel
        let tv = |k: &str, f: &str| Some(tx.tv(k, &[("fmt", f.to_string())]));
        assert_eq!(read(&tx, "a.ply", b"hello").err(), tv("m3d.errBroken", "PLY"));
        assert_eq!(read(&tx, "a.glb", b"hello").err(), tv("m3d.errBroken", "GLB"));
        assert_eq!(read(&tx, "a.ply", b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n").err(), tv("m3d.errNoFaces", "PLY"));
        for (word, key) in [("packed", "m3d.errPacked"), ("otherFile", "m3d.errTwoFiles"), ("oldGlb", "m3d.errOldGlb")] {
            assert_eq!(more_error(&tx, "glb", word), tx.t(key));
        }
    }

    #[test]
    fn errors_are_texts() {
        let tx = Texts::new("en");
        assert_eq!(read(&tx, "a.stl", b"x").err(), Some(tx.t("stl.errSmall")));
        assert_eq!(read(&tx, "a.step", b"x").err(), Some(tx.t("m3d.errStep")));
        assert_eq!(mesh_error(&tx, "obj", "badIndex line 3"), tx.tv("m3d.errObj.badIndex", &[("line", "3".into()), ("n", "5,000,000".into())]));
        assert_eq!(mesh_error(&tx, "3mf", "zip: method 9"), tx.tv("m3d.errZipMethod", &[("m", "9".into())]));
        assert_eq!(mesh_error(&tx, "3mf", "zip broken"), tx.t("m3d.errZip"));
        assert_eq!(mesh_error(&tx, "3mf", "huh"), tx.t("m3d.err3mf"));
        assert_eq!(untag("<b style=\"x\">1</b> a<br>b"), "1 a\nb");
    }

    /// Zahlen als Kommazahl vergleichen (0 und 0.0, −0 und 0 sind gleich)
    pub fn same(a: &Value, b: &Value, at: &str) -> Result<(), String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => Ok(()),
            (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
                for (i, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{i}]"))?;
                }
                Ok(())
            }
            (Value::Object(x), Value::Object(y)) if x.len() == y.len() => {
                for (k, p) in x {
                    same(p, y.get(k).ok_or(format!("{at}.{k} missing"))?, &format!("{at}.{k}"))?;
                }
                Ok(())
            }
            _ if a == b => Ok(()),
            _ => Err(format!("{at}: native {a} vs app {b}")),
        }
    }

    /// Kennungen in der Reihenfolge des Auftretens (#1 …, Gruppen g#1 …), wie im Skript
    pub fn number_ids(list: &mut [Value]) {
        let mut groups: Vec<String> = vec![];
        for (i, s) in list.iter_mut().enumerate() {
            s["id"] = format!("#{}", i + 1).into();
            if let Some(g) = s.get("groupId").and_then(Value::as_str).map(String::from) {
                let k = groups.iter().position(|x| *x == g).unwrap_or_else(|| {
                    groups.push(g.clone());
                    groups.len() - 1
                });
                s["groupId"] = format!("g#{}", k + 1).into();
            }
        }
    }

    /// Zwilling: Lesen, Ansicht, Höhe, Schnitt bzw. Erkennung, Formen und Meldungen wie die App
    #[test]
    fn same_import_as_the_app() {
        use base64::Engine;
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/model-import-twins.json")).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 10);
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let file = c["file"].as_str().unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode(c["data"].as_str().unwrap()).unwrap();
            let log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let (m, mut lines) = match read(&tx, file, &bytes) {
                Ok(x) => x,
                Err(e) => {
                    assert_eq!(Some(tx.tv("stl.loadError", &[("e", e)]).as_str()), c["error"].as_str(), "{name}");
                    continue;
                }
            };
            let view = c["view"].as_str().unwrap();
            let mut v = Views::default();
            let (lo, hi) = v.range(&m.welded, view);
            assert_eq!((lo, hi), (c["lo"].as_f64().unwrap(), c["hi"].as_f64().unwrap()), "{name}");
            let slider = match c["height"].as_str() {
                Some(_) => slider_of(v.best(&m.welded, view), lo, hi),
                None => c["height"].as_f64().unwrap(),
            };
            assert_eq!(slider, c["slider"].as_f64().unwrap(), "{name}");
            let pct = c["pct"].as_f64().unwrap();
            let holes = c["holes"].as_bool().unwrap();
            let raw = c["re"].as_bool().unwrap_or(false);
            let run = if raw { "file" } else { "RUN" }.to_string();
            let mut seed = 5;
            let mut shapes = if c["feat"].as_bool().unwrap() {
                let f = v.features(&m.welded, view);
                let o = Origin { run, cut: cut_of(view, 0.0, pct, true, true), raw };
                let sh = feature_shapes(&f, pct / 100.0, file, &mut seed, &o);
                if !sh.is_empty() {
                    lines.push(feat_inserted_text(&tx, &sh));
                }
                sh
            } else {
                let h = height_of(slider, lo, hi);
                assert_eq!(h, c["cutAt"].as_f64().unwrap(), "{name}");
                let s = v.slice(&m.welded, view, h).unwrap();
                if s.loops.is_empty() {
                    vec![]
                } else {
                    let o = Origin { run, cut: cut_of(view, s.height - lo, pct, holes, false), raw };
                    let sh = slice_shapes(&s, pct / 100.0, holes, file, &mut seed, &o);
                    lines.push(inserted_text(&tx, view, &s, lo, pct, holes));
                    sh
                }
            };
            assert_eq!(lines, log, "{name}");
            number_ids(&mut shapes);
            if let Err(e) = same(&Value::Array(shapes), &c["shapes"], name) {
                panic!("{e}");
            }
        }
    }
}
