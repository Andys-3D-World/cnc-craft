//! WAS HAT EIN RÜCKGÄNGIG-SCHRITT GEÄNDERT? – für die Verlauf-Leiste unter der Zeichenfläche (histbar.rs).
//!
//! Verglichen werden die Formen vor und nach dem Schritt: Anzahl und
//! Kennungen der Formen, ihre Lage (Punkte, Ecken, Mittelpunkt) und die übrigen Felder (Ebene, Farbe, Einstellungen).
//!  - nur neue Formen = hinzugefügt, nur weggefallene = gelöscht; neue und weggefallene zusammen oder eine Form mit
//!    neuer Gestalt daneben = bearbeitet (Verbinden, Vereinen, Auflösen …)
//!  - alle Punkte einer Form gemeinsam verschoben, gedreht, skaliert oder gespiegelt = verschoben
//!  - einzelne Punkte, Radius, Art der Form = bearbeitet
//!  - nur andere Felder = Eigenschaften; nur Gruppe oder Reihenfolge = anderes
//! Reine Rechnung ohne Fenster (cargo test). Nur Anzeige – nichts geht an die Maschine.

use serde_json::{Map, Value};
use std::collections::HashMap;

/// Felder, die Lage und Gestalt einer Form beschreiben (Text- und QR-Inhalt bestimmen die Gestalt mit)
const GEO: [&str; 17] = [
    "type", "x", "y", "w", "h", "midX", "midY", "rotation", "points", "closed", "bez", "textPath", "linkFrame", "cropMm",
    "textData", "qrData", "warp",
];
/// Gestalt-Felder, deren Änderung allein noch keine neue Gestalt ist (gedreht bzw. als Kopie mitgeführt)
const TURN: [&str; 2] = ["rotation", "linkFrame"];
/// Geht beim Spiegeln mit (Fräsrichtung): zählt nicht extra, wenn sich die Gestalt ändert
const FOLLOW: [&str; 1] = ["cutDir"];
/// Aufbau statt Eigenschaft (Gruppieren, Auflösen)
const STRUCT: [&str; 1] = ["groupId"];

/// Art eines Schritts
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Add,
    Del,
    Move,
    Edit,
    Props,
    #[default]
    Other,
}

impl Kind {
    /// Kurzname (Feld `k` am Schritt, CSS-Klasse, Schlüssel `hist.k.*`)
    pub fn code(self) -> &'static str {
        match self {
            Kind::Add => "add",
            Kind::Del => "del",
            Kind::Move => "move",
            Kind::Edit => "edit",
            Kind::Props => "props",
            Kind::Other => "other",
        }
    }
    pub fn from_code(s: &str) -> Kind {
        match s {
            "add" => Kind::Add,
            "del" => Kind::Del,
            "move" => Kind::Move,
            "edit" => Kind::Edit,
            "props" => Kind::Props,
            _ => Kind::Other,
        }
    }
}

/// Ergebnis: Art und wie viele Formen betroffen sind (0 = nicht zählbar, z. B. nur die Reihenfolge unklar)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: Kind,
    pub n: usize,
}

/// Eine Form, kurz gefasst
struct Sig {
    /// Feld → Prüfsumme des Werts, nach Namen sortiert
    fields: Vec<(String, u64)>,
    /// Merkpunkte (Punkte, Ecken, Mittelpunkt); fehlende Zahlen als NaN
    pts: Vec<(f64, f64)>,
}

/// Ein Stand: die Formen nach ihren Kennungen
struct Snap<'a> {
    /// Kennungen in Zeichen-Reihenfolge
    order: Vec<String>,
    by_id: HashMap<String, &'a Map<String, Value>>,
}

// ------------------------------------------------------------------ Prüfsumme (schnell, nur zum Vergleichen)

struct Fx(u64);
impl Fx {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn bytes(&mut self, b: &[u8]) {
        let mut it = b.chunks_exact(8);
        for c in &mut it {
            self.add(u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]));
        }
        let mut w = [0u8; 8];
        let r = it.remainder();
        w[..r.len()].copy_from_slice(r);
        self.add(u64::from_le_bytes(w));
        self.add(b.len() as u64);
    }
    fn val(&mut self, v: &Value) {
        match v {
            Value::Null => self.add(1),
            Value::Bool(b) => self.add(2 + u64::from(*b)),
            Value::Number(n) => {
                self.add(4);
                self.add(n.as_f64().map(f64::to_bits).unwrap_or(0));
            }
            Value::String(s) => {
                self.add(5);
                self.bytes(s.as_bytes());
            }
            Value::Array(a) => {
                self.add(6);
                self.add(a.len() as u64);
                for x in a {
                    self.val(x);
                }
            }
            Value::Object(o) => {
                self.add(7);
                self.add(o.len() as u64);
                for (k, x) in o {
                    self.bytes(k.as_bytes());
                    self.val(x);
                }
            }
        }
    }
}
fn hash(v: &Value) -> u64 {
    let mut h = Fx(0);
    h.val(v);
    h.0
}

// ------------------------------------------------------------------ Stand zusammenfassen

/// Zahl eines Felds wie im Fenster: fehlt = NaN, null = 0
fn num(o: &Map<String, Value>, k: &str) -> f64 {
    match o.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}
/// Ecken eines Rechtecks in derselben Reihenfolge wie beim Umwandeln in eine Polylinie (shapes.rs make_rect_points),
/// damit ein gedrehtes Rechteck (danach Polylinie) als dieselben vier Punkte erkannt wird
fn corners(x: f64, y: f64, w: f64, h: f64) -> Vec<(f64, f64)> {
    let (x0, x1) = (x.min(x + w), x.max(x + w));
    let (y0, y1) = (y.min(y + h), y.max(y + h));
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}
fn key_points(s: &Map<String, Value>) -> Vec<(f64, f64)> {
    let (x, y, w, h) = (num(s, "x"), num(s, "y"), num(s, "w"), num(s, "h"));
    match s.get("type").and_then(Value::as_str).unwrap_or("") {
        "polyline" | "image" => match s.get("points") {
            Some(Value::Array(p)) => p.iter().map(|q| q.as_object().map_or((f64::NAN, f64::NAN), |q| (num(q, "x"), num(q, "y")))).collect(),
            _ => corners(x, y, w, h),
        },
        "circle" => vec![(x, y)],
        "line" => vec![(x, y), (x + w, y + h)],
        "arc" => vec![(x, y), (x + w, y + h), (num(s, "midX"), num(s, "midY"))],
        _ => corners(x, y, w, h),
    }
}
fn sig(s: &Map<String, Value>) -> Sig {
    let mut fields: Vec<(String, u64)> = s.iter().map(|(k, x)| (k.clone(), hash(x))).collect();
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    Sig { fields, pts: key_points(s) }
}

/// Dieselbe Form? Genau so streng wie die Prüfsummen (5 und 5.0 sind gleich, die Reihenfolge der Felder zählt erst innen),
/// aber ohne sie zu rechnen: fast alle Formen sind bei einem Schritt unverändert
fn unchanged(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.len() == b.len() && a.iter().all(|(k, x)| b.get(k).is_some_and(|y| same_value(x, y)))
}
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64().map(f64::to_bits) == y.as_f64().map(f64::to_bits),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_value(x, y)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((k, x), (l, y))| k == l && same_value(x, y)),
        _ => a == b,
    }
}

fn snap<'a>(list: impl IntoIterator<Item = &'a Value>) -> Snap<'a> {
    let mut out = Snap { order: vec![], by_id: HashMap::new() };
    for (i, s) in list.into_iter().enumerate() {
        let Value::Object(o) = s else {
            continue;
        };
        let base = match o.get("id") {
            Some(Value::String(t)) => t.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => format!("@{i}"),
        };
        // doppelte Kennungen (sollte es nicht geben) zählen getrennt
        let mut key = base.clone();
        let mut k = 1;
        while out.by_id.contains_key(&key) {
            k += 1;
            key = format!("{base}#{k}");
        }
        out.by_id.insert(key.clone(), o);
        out.order.push(key);
    }
    out
}

// ------------------------------------------------------------------ Lage vergleichen

fn same(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    let eq = |p: f64, q: f64| (p.is_nan() && q.is_nan()) || (p - q).abs() <= tol;
    eq(a.0, b.0) && eq(a.1, b.1)
}
/// Toleranz: winzig gegen die Größe der Form (Rundung beim Drehen), aber jede echte Verschiebung zählt
fn tolerance(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    let (mut lo_x, mut hi_x, mut lo_y, mut hi_y) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in a.iter().chain(b) {
        if x.is_finite() && y.is_finite() {
            lo_x = lo_x.min(x);
            hi_x = hi_x.max(x);
            lo_y = lo_y.min(y);
            hi_y = hi_y.max(y);
        }
    }
    let span = (hi_x - lo_x).max(hi_y - lo_y);
    1e-7 * if span.is_finite() { span.max(1.0) } else { 1.0 }
}

/// Lässt sich `b` aus `a` mit einer gemeinsamen Abbildung gewinnen? Ab vier Punkten jede lineare Abbildung (auch
/// Scheren), bei drei Punkten (die immer passen würden) nur Drehen/Skalieren/Spiegeln oder Strecken entlang der Achsen
fn fits(a: &[(f64, f64)], b: &[(f64, f64)], tol: f64) -> bool {
    let mut pairs = vec![];
    for (&p, &q) in a.iter().zip(b) {
        let (pf, qf) = (p.0.is_finite() && p.1.is_finite(), q.0.is_finite() && q.1.is_finite());
        if pf != qf {
            return false; // Zahl verloren oder dazugekommen
        }
        if pf {
            pairs.push((p, q));
        }
    }
    let m = pairs.len();
    if m == 0 {
        return false;
    }
    let mf = m as f64;
    let (cax, cay) = pairs.iter().fold((0.0, 0.0), |s, (p, _)| (s.0 + p.0 / mf, s.1 + p.1 / mf));
    let (cbx, cby) = pairs.iter().fold((0.0, 0.0), |s, (_, q)| (s.0 + q.0 / mf, s.1 + q.1 / mf));
    let d: Vec<((f64, f64), (f64, f64))> = pairs.iter().map(|(p, q)| ((p.0 - cax, p.1 - cay), (q.0 - cbx, q.1 - cby))).collect();
    let ok = |m: [f64; 4]| d.iter().all(|((px, py), (qx, qy))| (m[0] * px + m[1] * py - qx).hypot(m[2] * px + m[3] * py - qy) <= tol * 10.0);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    let (mut qxx, mut qxy, mut qyx, mut qyy) = (0.0, 0.0, 0.0, 0.0);
    for ((px, py), (qx, qy)) in &d {
        sxx += px * px;
        sxy += px * py;
        syy += py * py;
        qxx += qx * px;
        qxy += qx * py;
        qyx += qy * px;
        qyy += qy * py;
    }
    let spp = sxx + syy;
    if spp <= tol * tol {
        return ok([1.0, 0.0, 0.0, 1.0]); // alle Punkte an einer Stelle: nur verschoben
    }
    // drehen + gleichmäßig skalieren
    let (s, t) = ((qxx + qyy) / spp, (qyx - qxy) / spp);
    if ok([s, -t, t, s]) {
        return true;
    }
    // gespiegelt
    let (s, t) = ((qxx - qyy) / spp, (qxy + qyx) / spp);
    if ok([s, t, t, -s]) {
        return true;
    }
    // entlang der Achsen strecken
    let sx = if sxx > 0.0 { qxx / sxx } else { 0.0 };
    let sy = if syy > 0.0 { qyy / syy } else { 0.0 };
    if ok([sx, 0.0, 0.0, sy]) {
        return true;
    }
    if m < 4 {
        return false;
    }
    let det = sxx * syy - sxy * sxy;
    if det <= 1e-12 * spp * spp {
        return false; // alle Punkte auf einer Linie: das hätten die Fälle oben schon gefunden
    }
    let ma = (qxx * syy - qxy * sxy) / det;
    let mb = (qxy * sxx - qxx * sxy) / det;
    let mc = (qyx * syy - qyy * sxy) / det;
    let md = (qyy * sxx - qyx * sxy) / det;
    ok([ma, mb, mc, md])
}

/// Gestalt geändert: als Ganzes bewegt (verschoben/gedreht/skaliert/gespiegelt) oder bearbeitet?
fn geo_kind(a: &[(f64, f64)], b: &[(f64, f64)], only_turn: bool) -> Kind {
    if a.len() != b.len() {
        return Kind::Edit; // Punkte dazu oder weg, andere Art der Form
    }
    let n = a.len();
    let tol = tolerance(a, b);
    let kept = a.iter().zip(b).filter(|(p, q)| same(**p, **q, tol)).count();
    if kept == n {
        // Punkte gleich: nur der Drehwinkel = gedreht, sonst Radius, Bogen, Art der Form … = bearbeitet
        return if only_turn { Kind::Move } else { Kind::Edit };
    }
    if n <= 2 {
        // eine Linie mit festem Ende ist ein gezogener Endpunkt
        return if kept > 0 { Kind::Edit } else { Kind::Move };
    }
    if kept * 2 > n {
        return Kind::Edit; // die meisten Punkte blieben: Knoten bearbeitet
    }
    if fits(a, b, tol) {
        Kind::Move
    } else {
        Kind::Edit
    }
}

/// Namen der Felder, die sich unterscheiden (beide Listen sind nach Namen sortiert)
fn changed_fields<'a>(a: &'a Sig, b: &'a Sig) -> Vec<&'a str> {
    let mut out = vec![];
    let (mut i, mut j) = (0, 0);
    loop {
        match (a.fields.get(i), b.fields.get(j)) {
            (Some(x), Some(y)) if x.0 == y.0 => {
                if x.1 != y.1 {
                    out.push(x.0.as_str());
                }
                i += 1;
                j += 1;
            }
            (Some(x), Some(y)) if x.0 < y.0 => {
                out.push(x.0.as_str());
                i += 1;
            }
            (Some(x), None) => {
                out.push(x.0.as_str());
                i += 1;
            }
            (_, Some(y)) => {
                out.push(y.0.as_str());
                j += 1;
            }
            (None, None) => return out,
        }
    }
}

/// Art der Änderung an einer Form (die Felder unterscheiden sich)
fn shape_kind(a: &Sig, b: &Sig) -> Kind {
    let diff = changed_fields(a, b);
    let is = |list: &[&str], k: &&str| list.contains(k);
    let geo = diff.iter().any(|k| is(&GEO, k));
    let turn_only = diff.iter().filter(|k| is(&GEO, k)).all(|k| is(&TURN, k));
    let structure = diff.iter().any(|k| is(&STRUCT, k));
    let follow = diff.iter().any(|k| is(&FOLLOW, k));
    let prop = diff.iter().any(|k| !is(&GEO, k) && !is(&STRUCT, k) && !is(&FOLLOW, k));
    if !geo {
        // nur gruppiert/aufgelöst = anderes; Fräsrichtung allein von Hand umgestellt = Eigenschaft
        return if structure && !prop && !follow { Kind::Other } else { Kind::Props };
    }
    let g = geo_kind(&a.pts, &b.pts, turn_only);
    if prop || structure {
        // neue Gestalt mit Begleitfeldern bleibt bearbeitet; Bewegen und zugleich Ebene ändern ist gemischt
        return if g == Kind::Edit { Kind::Edit } else { Kind::Other };
    }
    g
}

/// Wie viele Formen sind in der Reihenfolge gewandert? (Anzahl minus längste gleich gebliebene Folge)
fn moved_in_order(a: &Snap, b: &Snap) -> usize {
    let pos: HashMap<&str, usize> = a.order.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    let seq: Vec<usize> = b.order.iter().filter_map(|k| pos.get(k.as_str()).copied()).collect();
    let mut tails: Vec<usize> = vec![];
    for v in &seq {
        let at = tails.partition_point(|t| t < v);
        if at == tails.len() {
            tails.push(*v);
        } else {
            tails[at] = *v;
        }
    }
    seq.len() - tails.len()
}

/// Was hat der Schritt von den Formen `a` zu den Formen `b` gemacht?
pub fn classify<'a>(a: impl IntoIterator<Item = &'a Value>, b: impl IntoIterator<Item = &'a Value>) -> Change {
    let (a, b) = (&snap(a), &snap(b));
    let added = b.order.iter().filter(|k| !a.by_id.contains_key(*k)).count();
    let removed = a.order.iter().filter(|k| !b.by_id.contains_key(*k)).count();
    let kinds: Vec<Kind> = b
        .order
        .iter()
        .filter_map(|k| match (a.by_id.get(k), b.by_id.get(k)) {
            (Some(x), Some(y)) if !unchanged(x, y) => Some(shape_kind(&sig(x), &sig(y))),
            _ => None,
        })
        .collect();
    let changed = kinds.len();
    if added > 0 || removed > 0 {
        // eine Form mit neuer Gestalt daneben (Verbinden, Vereinen, Teilen behalten eine Kennung) = bearbeitet
        let reshaped = kinds.contains(&Kind::Edit);
        if !reshaped && removed == 0 {
            return Change { kind: Kind::Add, n: added };
        }
        if !reshaped && added == 0 {
            return Change { kind: Kind::Del, n: removed };
        }
        let n = if added + changed > 0 { added + changed } else { removed };
        return Change { kind: Kind::Edit, n };
    }
    if changed == 0 {
        return Change { kind: Kind::Other, n: moved_in_order(a, b) };
    }
    let all = |f: &dyn Fn(Kind) -> bool| kinds.iter().all(|k| f(*k));
    let kind = if all(&|k| k == Kind::Props) {
        Kind::Props
    } else if all(&|k| k == Kind::Move) {
        Kind::Move
    } else if all(&|k| k == Kind::Move || k == Kind::Edit) {
        Kind::Edit
    } else {
        Kind::Other
    };
    Change { kind, n: changed }
}

/// Erster gezeigter Schritt: die letzten `max` Schritte; liegt der jetzige Stand weiter vorne (viel zurückgenommen),
/// dann ein Fenster um ihn herum
pub fn window(total: usize, cur: usize, max: usize) -> usize {
    if total <= max {
        0
    } else if cur + max >= total {
        total - max
    } else {
        cur.saturating_sub(max / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn classify_json(before: &str, after: &str) -> Change {
        let list = |t: &str| serde_json::from_str::<Vec<Value>>(t);
        match (list(before), list(after)) {
            (Ok(a), Ok(b)) => classify(&a, &b),
            _ => Change { kind: Kind::Other, n: 0 },
        }
    }
    fn k(a: &Value, b: &Value) -> Change {
        classify_json(&a.to_string(), &b.to_string())
    }
    fn poly(id: &str, pts: &[(f64, f64)]) -> Value {
        let p: Vec<Value> = pts.iter().map(|(x, y)| json!({ "x": x, "y": y })).collect();
        json!({ "id": id, "type": "polyline", "points": p, "closed": true, "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0,
                "millingMode": "outside", "millingDepth": -2 })
    }
    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({ "id": id, "type": "rect", "x": x, "y": y, "w": w, "h": h, "rotation": 0, "millingMode": "outside", "millingDepth": -2 })
    }
    fn circle(id: &str, x: f64, y: f64, r: f64) -> Value {
        json!({ "id": id, "type": "circle", "x": x, "y": y, "w": r, "h": r, "rotation": 0, "millingMode": "outside", "millingDepth": -2 })
    }
    const STAR: [(f64, f64); 5] = [(10.0, 0.0), (30.0, 5.0), (25.0, 25.0), (5.0, 30.0), (0.0, 12.0)];
    fn map(pts: &[(f64, f64)], f: impl Fn(f64, f64) -> (f64, f64)) -> Vec<(f64, f64)> {
        pts.iter().map(|&(x, y)| f(x, y)).collect()
    }

    #[test]
    fn added_and_deleted() {
        let one = json!([rect("a", 0.0, 0.0, 10.0, 10.0)]);
        let three = json!([rect("a", 0.0, 0.0, 10.0, 10.0), circle("b", 5.0, 5.0, 3.0), poly("c", &STAR)]);
        assert_eq!(k(&json!([]), &one), Change { kind: Kind::Add, n: 1 });
        assert_eq!(k(&one, &three), Change { kind: Kind::Add, n: 2 });
        assert_eq!(k(&three, &one), Change { kind: Kind::Del, n: 2 });
        assert_eq!(k(&one, &json!([])), Change { kind: Kind::Del, n: 1 });
    }

    #[test]
    fn moved_rotated_scaled_mirrored() {
        let before = json!([poly("p", &STAR), rect("r", 0.0, 0.0, 20.0, 10.0)]);
        // verschoben
        let moved = json!([poly("p", &map(&STAR, |x, y| (x + 7.5, y - 3.0))), rect("r", 7.5, -3.0, 20.0, 10.0)]);
        assert_eq!(k(&before, &moved), Change { kind: Kind::Move, n: 2 });
        // gedreht um 30° (Rechteck wird dabei zur Polylinie, wie rotate_shape)
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let rot = |x: f64, y: f64| (100.0 + (x - 100.0) * c - (y - 50.0) * s, 50.0 + (x - 100.0) * s + (y - 50.0) * c);
        let r_pts = map(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)], rot);
        let mut r_poly = poly("r", &r_pts);
        r_poly["closed"] = json!(true);
        let turned = json!([poly("p", &map(&STAR, rot)), r_poly]);
        assert_eq!(k(&before, &turned), Change { kind: Kind::Move, n: 2 });
        // ungleich skaliert an der linken unteren Ecke (eine Ecke bleibt)
        let scaled = json!([poly("p", &map(&STAR, |x, y| (x * 1.5, y * 0.5))), rect("r", 0.0, 0.0, 30.0, 5.0)]);
        assert_eq!(k(&before, &scaled), Change { kind: Kind::Move, n: 2 });
        // gespiegelt: die Fräsrichtung geht mit und zählt nicht extra
        let mut a = poly("p", &STAR);
        a["cutDir"] = json!("cw");
        let mut b = poly("p", &map(&STAR, |x, y| (40.0 - x, y)));
        b["cutDir"] = json!("ccw");
        assert_eq!(k(&json!([a]), &json!([b])), Change { kind: Kind::Move, n: 1 });
        // Kreis um einen fremden Punkt skaliert: Mittelpunkt wandert, Radius wächst
        assert_eq!(k(&json!([circle("c", 10.0, 10.0, 5.0)]), &json!([circle("c", 20.0, 20.0, 10.0)])).kind, Kind::Move);
        // geschert (vier Punkte und mehr)
        let sheared = json!([poly("p", &map(&STAR, |x, y| (x + 0.4 * y, y)))]);
        assert_eq!(k(&json!([poly("p", &STAR)]), &sheared).kind, Kind::Move);
    }

    #[test]
    fn edited_points_and_size() {
        // ein Knoten verschoben
        let mut pts = STAR.to_vec();
        pts[2] = (27.0, 22.0);
        assert_eq!(k(&json!([poly("p", &STAR)]), &json!([poly("p", &pts)])), Change { kind: Kind::Edit, n: 1 });
        // Punkt dazu
        let mut more = STAR.to_vec();
        more.push((2.0, 2.0));
        assert_eq!(k(&json!([poly("p", &STAR)]), &json!([poly("p", &more)])).kind, Kind::Edit);
        // Radius um den eigenen Mittelpunkt
        assert_eq!(k(&json!([circle("c", 10.0, 10.0, 5.0)]), &json!([circle("c", 10.0, 10.0, 8.0)])).kind, Kind::Edit);
        // Endpunkt einer Linie gezogen
        let line = |w: f64, h: f64| json!([{ "id": "l", "type": "line", "x": 0, "y": 0, "w": w, "h": h }]);
        assert_eq!(k(&line(10.0, 0.0), &line(12.0, 4.0)).kind, Kind::Edit);
        // Bogen: nur der Mittelpunkt gezogen
        let arc = |mx: f64| json!([{ "id": "a", "type": "arc", "x": 0, "y": 0, "w": 20, "h": 0, "midX": mx, "midY": 6 }]);
        assert_eq!(k(&arc(10.0), &arc(12.0)).kind, Kind::Edit);
        // Rechteck in Pfad umgewandelt: gleiche Ecken, andere Art
        let as_path = json!([poly("r", &[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)])]);
        assert_eq!(k(&json!([rect("r", 0.0, 0.0, 20.0, 10.0)]), &as_path).kind, Kind::Edit);
        // Dreieck: ein Punkt gezogen ist kein Drehen/Skalieren
        let tri = [(0.0, 0.0), (10.0, 0.0), (5.0, 8.0)];
        let tri2 = [(0.0, 0.0), (14.0, 3.0), (2.0, 9.0)];
        assert_eq!(k(&json!([poly("t", &tri)]), &json!([poly("t", &tri2)])).kind, Kind::Edit);
    }

    #[test]
    fn properties_group_order_mixed() {
        let a = poly("p", &STAR);
        let mut layer = a.clone();
        layer["laserLayerId"] = json!("L2");
        assert_eq!(k(&json!([a.clone()]), &json!([layer.clone()])), Change { kind: Kind::Props, n: 1 });
        let mut depth = rect("r", 0.0, 0.0, 5.0, 5.0);
        depth["millingDepth"] = json!(-4);
        depth["color"] = json!("#ff0000");
        assert_eq!(
            k(&json!([a.clone(), rect("r", 0.0, 0.0, 5.0, 5.0)]), &json!([layer.clone(), depth])),
            Change { kind: Kind::Props, n: 2 }
        );
        // gruppiert
        let mut g1 = a.clone();
        g1["groupId"] = json!("g1");
        let mut g2 = rect("r", 0.0, 0.0, 5.0, 5.0);
        g2["groupId"] = json!("g1");
        assert_eq!(k(&json!([a.clone(), rect("r", 0.0, 0.0, 5.0, 5.0)]), &json!([g1, g2])), Change { kind: Kind::Other, n: 2 });
        // nach vorne geholt: nur die Reihenfolge
        let list = json!([rect("a", 0.0, 0.0, 1.0, 1.0), rect("b", 2.0, 0.0, 1.0, 1.0), rect("c", 4.0, 0.0, 1.0, 1.0)]);
        let front = json!([rect("b", 2.0, 0.0, 1.0, 1.0), rect("c", 4.0, 0.0, 1.0, 1.0), rect("a", 0.0, 0.0, 1.0, 1.0)]);
        assert_eq!(k(&list, &front), Change { kind: Kind::Other, n: 1 });
        // eine Form verschoben, eine andere umgefärbt
        let moved = json!([poly("p", &map(&STAR, |x, y| (x + 1.0, y))), depth_of(&rect("r", 0.0, 0.0, 5.0, 5.0))]);
        assert_eq!(k(&json!([a.clone(), rect("r", 0.0, 0.0, 5.0, 5.0)]), &moved), Change { kind: Kind::Other, n: 2 });
        // verschoben und zugleich auf eine andere Ebene
        let mut both = poly("p", &map(&STAR, |x, y| (x + 1.0, y)));
        both["laserLayerId"] = json!("L2");
        assert_eq!(k(&json!([a]), &json!([both])).kind, Kind::Other);
    }
    fn depth_of(r: &Value) -> Value {
        let mut r = r.clone();
        r["millingDepth"] = json!(-6);
        r
    }

    #[test]
    fn replaced_shapes_are_edits() {
        // zwei Formen vereint zu einer neuen
        let two = json!([rect("a", 0.0, 0.0, 10.0, 10.0), rect("b", 5.0, 5.0, 10.0, 10.0)]);
        let union = json!([poly("u", &[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (15.0, 5.0), (15.0, 15.0), (5.0, 15.0), (5.0, 10.0), (0.0, 10.0)])]);
        assert_eq!(k(&two, &union), Change { kind: Kind::Edit, n: 1 });
        // Linien verbunden: die erste behält ihre Kennung und bekommt neue Punkte, die zweite fällt weg
        let lines = json!([poly("a", &[(0.0, 0.0), (10.0, 0.0)]), poly("b", &[(10.0, 0.0), (10.0, 10.0)])]);
        let joined = json!([poly("a", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)])]);
        assert_eq!(k(&lines, &joined), Change { kind: Kind::Edit, n: 1 });
        // verknüpfte Kopie: das Original bekommt nur einen Vermerk, die Kopie kommt dazu
        let mut orig = rect("a", 0.0, 0.0, 10.0, 10.0);
        let before = json!([orig.clone()]);
        orig["linkSrc"] = json!(true);
        let mut copy = rect("b", 20.0, 0.0, 10.0, 10.0);
        copy["link"] = json!({ "of": "a" });
        assert_eq!(k(&before, &json!([orig, copy])), Change { kind: Kind::Add, n: 1 });
    }

    #[test]
    fn broken_or_equal_states() {
        assert_eq!(classify_json("not json", "[]"), Change { kind: Kind::Other, n: 0 });
        assert_eq!(classify_json("[]", "null"), Change { kind: Kind::Other, n: 0 });
        let a = json!([rect("a", 0.0, 0.0, 1.0, 1.0)]).to_string();
        assert_eq!(classify_json(&a, &a), Change { kind: Kind::Other, n: 0 });
        // ohne Kennung und doppelt: zählen trotzdem einzeln
        let no_id = json!([{ "type": "rect", "x": 0, "y": 0, "w": 1, "h": 1 }]);
        let dup = json!([rect("a", 0.0, 0.0, 1.0, 1.0), rect("a", 3.0, 0.0, 1.0, 1.0)]);
        assert_eq!(k(&json!([]), &no_id).kind, Kind::Add);
        assert_eq!(k(&json!([rect("a", 0.0, 0.0, 1.0, 1.0)]), &dup), Change { kind: Kind::Add, n: 1 });
    }

    #[test]
    fn codes_round_trip() {
        for kd in [Kind::Add, Kind::Del, Kind::Move, Kind::Edit, Kind::Props, Kind::Other] {
            assert_eq!(Kind::from_code(kd.code()), kd);
        }
        assert_eq!(Kind::from_code("???"), Kind::Other);
    }

    #[test]
    fn shown_window() {
        assert_eq!(window(10, 10, 40), 0);
        assert_eq!(window(100, 100, 40), 60);
        assert_eq!(window(100, 70, 40), 60); // jetziger Stand liegt im letzten Fenster
        assert_eq!(window(100, 30, 40), 10); // viel zurückgenommen: Fenster um den Stand
        assert_eq!(window(100, 5, 40), 0);
    }
}
