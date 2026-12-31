//! 3D-ANSICHT DER KISTEN, DES VOGELHAUSES UND DER FORMBOX wie src-ui/box3d.rs + box3dv.rs der App: aus den Platten
//! (Lage in der fertigen Kiste: `at`, gebogene Wand: `wrap`) werden Flächen (oben, unten, jede Stirnseite); „Auseinander“
//! schiebt jede Platte von der Kistenmitte weg. Je Bild werden die Flächen in den Blick gedreht, ihr Licht gerechnet
//! und von hinten nach vorne gemalt (Holz hell, Stirnseiten dunkler). Ziehen = drehen, Rad = zoomen, Doppelklick =
//! zurück – wie im Fenster der App. Nur Anzeige; die Rechnung ist Zeile für Zeile die der App.
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use serde::Deserialize;
use serde_json::Value;

type V3 = [f64; 3];

#[derive(Deserialize)]
struct P {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
struct Place {
    o: V3,
    u: V3,
    v: V3,
    n: V3,
}

#[derive(Deserialize)]
struct Wrap {
    #[serde(rename = "loop")]
    ring: Vec<P>,
    z0: f64,
    z1: f64,
    /// quer gebogen (Deckel der Schatzkiste): `ring` ist ein offener Weg in (y, z), gestreckt entlang x von z0 bis z1
    #[serde(default, rename = "alongX")]
    along_x: bool,
    /// voller Stab statt Blech: beide Enden sind zu (Rundstab des Trägers; `ring` ist dann geschlossen gegeben)
    #[serde(default)]
    caps: bool,
    /// Wand mit Lochmuster: so weit hinter dem Anfang des Rings beginnt der Streifen, in dessen Maßen die Löcher stehen
    #[serde(default)]
    seam: Option<f64>,
}

impl Wrap {
    /// Punkt `q` des Wegs an der Stelle `s` (Höhe bzw. bei quer gebogen x)
    fn at(&self, q: &P, s: f64) -> V3 {
        if self.along_x { [s, q.x, q.y] } else { [q.x, q.y, s] }
    }
    /// Abschnitte des Wegs: ein Ring ist geschlossen, quer gebogen ist er offen
    fn segments(&self) -> usize {
        if self.along_x { self.ring.len().saturating_sub(1) } else { self.ring.len() }
    }
}

#[derive(Deserialize)]
struct Panel {
    /// Name der Platte (bottom, left, divX …) – für die Anzeige beim Anklicken
    #[serde(default)]
    name: String,
    #[serde(default)]
    pts: Vec<P>,
    #[serde(default)]
    holes: Option<Vec<Vec<P>>>,
    /// gravierte Symbole (stamp.rs)
    #[serde(default)]
    marks: Vec<Vec<P>>,
    #[serde(default)]
    at: Option<Place>,
    #[serde(default)]
    wrap: Option<Wrap>,
    /// nur "faces" (Ober- und Unterseite) oder nur "edges" (Stirnseiten) – Steckmodelle malen ihre Flächen in Feldern
    #[serde(default)]
    only: Option<String>,
    /// Bezugspunkt fürs Auseinanderziehen statt der Mitte der Punkte (alle Felder einer Platte gehen gemeinsam)
    #[serde(default)]
    pivot: Option<P>,
    /// Gravur immer auf der Oberseite (s = t, nicht gespiegelt) – Grundplatte des Schicht-Anhängers: der Himmel ist innen
    #[serde(default, rename = "marksTop")]
    marks_top: bool,
    /// eigene Farbe der Fläche (Farbe je Schicht), mit Werkstoff als Farbe × Maserung
    #[serde(default)]
    tint: Option<[u8; 3]>,
    /// Gravur so dunkel wie Fläche × Faktor (hell / mittel / dunkel)
    #[serde(default, rename = "markK")]
    mark_k: Option<f32>,
    /// Acryl oder Glas: `tint` ohne Maserung, auch an den Kanten
    #[serde(default)]
    clear: bool,
    /// eigene Dicke, wenn nicht alle Platten gleich dick sind (Tablett aus einem Stück: Boden und Rand)
    #[serde(default)]
    t: Option<f64>,
    /// bleibt beim Auseinanderziehen stehen (gehört fest zu den anderen)
    #[serde(default)]
    still: bool,
}

struct Face {
    pts: Vec<Vec<V3>>,
    /// Gravur auf dieser Fläche
    marks: Vec<Vec<V3>>,
    nrm: V3,
    edge: bool,
    /// Nummer der Platte, zu der die Fläche gehört
    panel: usize,
    /// Lage der Punkte des äußeren Rings auf der Platte in mm (für die Oberfläche des Materials)
    uv: Vec<[f64; 2]>,
    /// Richtung nach außen (Gravur liegt ein Stück davor, damit sie nicht mit der Fläche flimmert)
    out: V3,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn len(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Länge 1 (Länge 0 bleibt wie sie ist)
fn norm(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Punkt der Platte in der Kiste: Ecke + u·x + v·y + n·s
fn world(a: &Place, x: f64, y: f64, s: f64) -> V3 {
    [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y + a.n[k] * s)
}

/// wie sich eine Platte beim Öffnen bewegt (nur Anzeige, nach dem Namen der Platte aus boxgen.rs)
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    Still,
    /// Drehen um die Achse durch `a` in Richtung `dir` um `ang` (Bogenmaß, ganz offen)
    Turn { a: V3, dir: V3, ang: f64 },
    /// Schieben um `by` (ganz offen)
    Shift(V3),
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, k: f64) -> V3 {
    a.map(|v| v * k)
}

/// `v` um die Achse `dir` (Länge 1) durch den Ursprung drehen (Rodrigues)
fn rot(v: V3, dir: V3, ang: f64) -> V3 {
    let (c, s) = (ang.cos(), ang.sin());
    let d = dir[0] * v[0] + dir[1] * v[1] + dir[2] * v[2];
    let x = cross(dir, v);
    [0, 1, 2].map(|k| v[k] * c + x[k] * s + dir[k] * d * (1.0 - c))
}

impl Move {
    /// Punkt bei Öffnung `k` (0 = zu, 1 = offen)
    fn at(&self, v: V3, k: f64) -> V3 {
        match *self {
            Move::Still => v,
            Move::Turn { a, dir, ang } => add(a, rot(sub(v, a), dir, ang * k)),
            Move::Shift(by) => add(v, scale(by, k)),
        }
    }
    /// Richtung (Normale) bei Öffnung `k`
    fn dir(&self, n: V3, k: f64) -> V3 {
        match *self {
            Move::Turn { dir, ang, .. } => rot(n, dir, ang * k),
            _ => n,
        }
    }
}

/// Bewegung einer Platte: Klappdeckel drehen um ihren Zapfen (vordere Kante geht hoch), Schiebedeckel gleiten nach
/// vorne heraus, Stülpdeckel und Tablett heben sich, Schubladen im Schrank fahren nach vorne heraus
fn motion(p: &Panel, at: &Place, t: f64, lo: V3, hi: V3) -> Move {
    let size = |f: fn(&P) -> f64| p.pts.iter().map(f).fold(f64::MIN, f64::max) - p.pts.iter().map(f).fold(f64::MAX, f64::min);
    match p.name.as_str() {
        "hingeLid" | "kitDoor" => {
            // Zapfen = die Ohren ganz rechts: ihre mittlere Höhe auf der Platte
            let xr = p.pts.iter().fold(f64::MIN, |m, q| m.max(q.x));
            let ears: Vec<f64> = p.pts.iter().filter(|q| q.x > xr - 1e-6).map(|q| q.y).collect();
            if ears.is_empty() {
                return Move::Still;
            }
            let ye = ears.iter().sum::<f64>() / ears.len() as f64;
            let (a, dir) = (world(at, 0.0, ye, t / 2.0), norm(at.u));
            // die Kante weg vom Zapfen soll nach oben gehen
            let far = world(at, 0.0, if ye > size(|q| q.y) / 2.0 { 0.0 } else { size(|q| q.y) }, t / 2.0);
            // Deckel: freie Kante nach oben; Schranktür: nach vorne heraus (kleineres y)
            let ang = 1.85;
            let moved = add(a, rot(sub(far, a), dir, ang));
            let ok = if p.name == "kitDoor" { moved[1] <= far[1] } else { moved[2] >= far[2] };
            Move::Turn { a, dir, ang: if ok { ang } else { -ang } }
        }
        "chestCap" => {
            // Schatzkiste: um das Stiftloch im Auge hinten, die Vorderkante geht hoch
            let Some(hole) = p.holes.as_ref().and_then(|h| h.first()).filter(|h| !h.is_empty()) else {
                return Move::Still;
            };
            let k = hole.len() as f64;
            let (cx, cy) = (hole.iter().map(|q| q.x).sum::<f64>() / k, hole.iter().map(|q| q.y).sum::<f64>() / k);
            let (a, dir) = (world(at, cx, cy, t / 2.0), norm(at.n));
            let far = world(at, 0.0, 0.0, t / 2.0);
            let ang = 1.75;
            let ok = add(a, rot(sub(far, a), dir, ang))[2] >= far[2];
            Move::Turn { a, dir, ang: if ok { ang } else { -ang } }
        }
        // Stift des Verschlusses: seitlich herausgezogen
        "lockPin" => Move::Shift(scale(norm(at.u), -1.6 * size(|q| q.x))),
        "slideLid" => Move::Shift(scale(norm(at.v), -0.85 * size(|q| q.y))),
        "lidOuter" | "lidInner" | "caseLid" => Move::Shift([0.0, 0.0, 0.55 * (hi[2] - lo[2]) + 2.0 * t]),
        // Tablett: gerade nach oben, bis kurz unter den angehobenen Deckel
        "ltBottom" | "ltEnd" | "ltSide" | "ltDiv" => Move::Shift([0.0, 0.0, 0.5 * (hi[2] - lo[2])]),
        // Einsätze im liegenden Baukasten: nach oben heraus, ihr Deckel noch etwas höher
        "itBottom" | "itEnd" | "itSide" | "itDiv" => Move::Shift([0.0, 0.0, 0.35 * (hi[2] - lo[2])]),
        "itLid" => Move::Shift([0.0, 0.0, 0.5 * (hi[2] - lo[2])]),
        "drBottom" | "drEnd" | "drSide" | "drDiv" | "drPlate" => Move::Shift([0.0, -0.7 * (hi[1] - lo[1]), 0.0]),
        _ => Move::Still,
    }
}

/// Gruppen, die zusammen aufgehen: jeder Klappdeckel und Schiebedeckel für sich, Stülpdeckel außen + innen zusammen,
/// je Schrank-Schublade, je Tablett und je Einsatz (mit seinem Deckel) ihre Platten (sie kommen nacheinander: 1 Boden, 2 Stirnseiten, 2 Seiten, beliebig
/// viele Trennwände, 1 Blende)
fn groups(ps: &[Panel], t: f64) -> (Vec<Option<usize>>, usize) {
    let mut out = Vec::with_capacity(ps.len());
    let mut n = 0;
    let mut lid: Option<usize> = None;
    // die Schublade, das Tablett und der Einsatz, deren Platten gerade kommen
    let mut trays: [Option<(usize, std::collections::HashMap<String, usize>)>; 3] = [None, None, None];
    let tray = |name: &str| ["dr", "lt", "it"].iter().position(|k| name.starts_with(k));
    let mut chest: Option<usize> = None;
    for p in ps {
        // Fach nur mit Deckel: der Deckel gehört nicht zum Einsatz davor
        if p.name == "itRail" {
            trays[2] = None;
        }
        let moves = p.name == "chestLid" || p.at.as_ref().is_some_and(|a| motion(p, a, t, [0.0; 3], [1.0; 3]) != Move::Still);
        if !moves || p.name == "lockPin" {
            out.push(None);
            continue;
        }
        let g = match p.name.as_str() {
            "lidOuter" | "lidInner" => *lid.get_or_insert_with(|| {
                n += 1;
                n - 1
            }),
            "chestCap" | "chestLid" => *chest.get_or_insert_with(|| {
                n += 1;
                n - 1
            }),
            name if tray(name).is_some() => {
                let drawer = &mut trays[tray(name).unwrap_or(0)];
                let most = match &name[2..] {
                    "End" | "Side" => 2,
                    "Div" => usize::MAX,
                    _ => 1,
                };
                let full = drawer.as_ref().is_none_or(|(_, c)| c.get(name).copied().unwrap_or(0) >= most);
                if full {
                    *drawer = Some((n, Default::default()));
                    n += 1;
                }
                let (g, c) = drawer.as_mut().expect("eben gesetzt");
                *c.entry(name.to_string()).or_default() += 1;
                *g
            }
            _ => {
                n += 1;
                n - 1
            }
        };
        out.push(Some(g));
    }
    // Verschluss: die Lasche am Deckel und der Stift gehen mit dem Deckel, die Sichtscheibe auch
    for i in 0..ps.len() {
        if matches!(ps[i].name.as_str(), "lockLid" | "lockPin" | "windowPane") {
            out[i] = lid_of(ps, i).and_then(|k| out[k]);
        }
    }
    (out, n)
}

/// der Deckel, zu dem Platte `i` gehört (Biegestreifen, Lasche oder Stift des Verschlusses, Sichtscheibe). Zwei Klappdeckel:
/// die erste Lasche gehört zum ersten, die zweite zum zweiten
fn lid_of(ps: &[Panel], i: usize) -> Option<usize> {
    if ps[i].name == "windowPane" {
        return ps.iter().position(|p| matches!(p.name.as_str(), "lidOuter" | "hingeLid" | "slideLid"));
    }
    let k = if ps[i].name == "lockLid" { ps[..i].iter().filter(|p| p.name == "lockLid").count() } else { 0 };
    ps.iter().enumerate().filter(|(_, p)| p.name == "chestCap" || p.name == "hingeLid").map(|(j, _)| j).nth(k)
}

/// Flächen aller Platten; Mitte und Größe aus den nicht verschobenen Punkten (build in box3d.rs der App);
/// `open` je Gruppe 0 … 1 = Deckel bzw. Schublade geöffnet
fn build(panels: &[Panel], t: f64, explode: f64, open: &[f64]) -> (Vec<Face>, V3, f64, [V3; 2]) {
    let (group, _) = groups(panels, t);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    let mut take = |v: V3| {
        any = true;
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    };
    for p in panels {
        let t = p.t.unwrap_or(t);
        if let Some(a) = &p.at {
            for q in &p.pts {
                take(world(a, q.x, q.y, t / 2.0));
            }
        }
        if let Some(w) = &p.wrap {
            for q in &w.ring {
                take(w.at(q, w.z0));
                take(w.at(q, w.z1));
            }
        }
    }
    if !any {
        return (vec![], [0.0; 3], 1.0, [[0.0; 3]; 2]);
    }
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let size = len(sub(hi, lo)) / 2.0;

    // der Biegestreifen des Schatzkisten-Deckels dreht sich mit den Seitenteilen
    // (ebenso die Lasche des Verschlusses, auch am Klappdeckel)
    let lid_move = |i: usize| lid_of(panels, i).and_then(|k| panels[k].at.as_ref().map(|a| motion(&panels[k], a, t, lo, hi)));
    // der Stift muss heraus, sobald einer der Deckel aufgeht
    let lids_open = panels.iter().zip(&group).filter(|(p, _)| p.name == "chestCap" || p.name == "hingeLid").filter_map(|(_, g)| g.and_then(|g| open.get(g)).copied()).fold(0.0, f64::max);
    let mut faces = vec![];
    for (pi, p) in panels.iter().enumerate() {
        let t = p.t.unwrap_or(t);
        if let Some(w) = &p.wrap {
            // gebogene Wand: nur die Fläche (ohne Biegeschnitte)
            let n = w.ring.len();
            let open = group[pi].and_then(|g| open.get(g)).copied().unwrap_or(0.0);
            let mv = if p.name == "chestLid" && open > 0.0 { lid_move(pi).unwrap_or(Move::Still) } else { Move::Still };
            let mut along = 0.0;
            // Löcher der Wand mit ihrer Stelle auf dem Ring (nur in den geraden Stücken, je Loch die Mitte)
            let round: f64 = (0..w.segments()).map(|i| (w.ring[(i + 1) % n].x - w.ring[i].x).hypot(w.ring[(i + 1) % n].y - w.ring[i].y)).sum();
            let holes: Vec<(f64, Vec<[f64; 2]>)> = w.seam.filter(|_| round > 0.0).map_or(vec![], |seam| {
                p.holes.iter().flatten().filter(|h| !h.is_empty()).map(|h| {
                    let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
                    let mid = (a + b) / 2.0;
                    ((seam + mid).rem_euclid(round), h.iter().map(|q| [q.x - mid, q.y]).collect())
                }).collect()
            });
            for i in 0..w.segments() {
                let (a, b) = (&w.ring[i], &w.ring[(i + 1) % n]);
                let l = (b.x - a.x).hypot(b.y - a.y);
                let uv = vec![[along, w.z0], [along + l, w.z0], [along + l, w.z1], [along, w.z1]];
                let dir = if l > 0.0 { [(b.x - a.x) / l, (b.y - a.y) / l] } else { [0.0; 2] };
                let cut: Vec<Vec<V3>> = holes.iter().filter(|(s, _)| *s >= along && *s < along + l).map(|(s, h)| {
                    h.iter().map(|q| { let k = (s - along + q[0]).clamp(0.0, l); mv.at(w.at(&P { x: a.x + dir[0] * k, y: a.y + dir[1] * k }, w.z0 + q[1]), open) }).collect()
                }).collect();
                along += l;
                // nach außen: der Ring läuft links herum (Normale rechts), der quer gebogene Weg von vorne über oben
                // nach hinten (Normale links)
                let nrm = if w.along_x { [0.0, a.y - b.y, b.x - a.x] } else { [b.y - a.y, a.x - b.x, 0.0] };
                let pts = [w.at(a, w.z0), w.at(b, w.z0), w.at(b, w.z1), w.at(a, w.z1)].map(|v| mv.at(v, open));
                faces.push(Face { pts: std::iter::once(pts.to_vec()).chain(cut).collect(), marks: vec![], nrm: norm(mv.dir(nrm, open)), edge: false, panel: pi, uv, out: [0.0; 3] });
            }
            if w.caps && w.along_x {
                for (s, x) in [(w.z0, -1.0), (w.z1, 1.0)] {
                    let uv = w.ring.iter().map(|q| [q.x, q.y]).collect();
                    faces.push(Face { pts: vec![w.ring.iter().map(|q| w.at(q, s)).collect()], marks: vec![], nrm: [x, 0.0, 0.0], edge: false, panel: pi, uv, out: [0.0; 3] });
                }
            }
            continue;
        }
        let Some(at) = &p.at else { continue };
        if p.pts.is_empty() {
            continue;
        }
        // Verschiebung beim Auseinanderziehen: von der Kistenmitte zur Plattenmitte
        let n = p.pts.len() as f64;
        let (cx, cy) = match &p.pivot {
            Some(q) => (q.x, q.y),
            None => (p.pts.iter().fold(0.0, |s, q| s + q.x) / n, p.pts.iter().fold(0.0, |s, q| s + q.y) / n),
        };
        let dir = sub(world(at, cx, cy, t / 2.0), center);
        let dl = len(dir);
        let dl = if dl == 0.0 || dl.is_nan() { 1.0 } else { dl };
        let off = if explode > 0.0 && !p.still { dir.map(|v| (v / dl) * explode * size * 0.6) } else { [0.0; 3] };
        let open = if p.name == "lockPin" { lids_open } else { group[pi].and_then(|g| open.get(g)).copied().unwrap_or(0.0) };
        let mv = match p.name.as_str() {
            _ if open <= 0.0 => Move::Still,
            "lockLid" | "windowPane" => lid_move(pi).unwrap_or(Move::Still),
            _ => motion(p, at, t, lo, hi),
        };
        let w = |x: f64, y: f64, s: f64| {
            let v = mv.at(world(at, x, y, s), open);
            [v[0] + off[0], v[1] + off[1], v[2] + off[2]]
        };
        let n_now = norm(mv.dir(at.n, open));
        let mut rings: Vec<&Vec<P>> = vec![&p.pts];
        if let Some(h) = &p.holes {
            rings.extend(h.iter());
        }
        // die Gravur liegt außen: auf der Seite weiter weg von der Kistenmitte, dort von außen lesbar
        let up = cross(at.u, at.v);
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let far = dot(dir, at.n) >= 0.0;
        let turned = dot(up, at.n) * if far { 1.0 } else { -1.0 } < 0.0;
        let (lo, hi) = p.pts.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.x), h.max(q.x)));
        // umdrehen geht nur bei einer Platte, die links und rechts gleich ist – sonst käme die Gravur nach innen
        // (jeder Punkt mit jedem verglichen: nur nachsehen, wenn es darauf ankommt)
        let same = || rings.iter().flat_map(|r| r.iter()).all(|q| rings.iter().flat_map(|r| r.iter()).any(|r| (lo + hi - q.x - r.x).abs() < 0.05 && (q.y - r.y).abs() < 0.05));
        let (outside, turned) = if p.marks_top || p.marks.is_empty() { (true, false) } else if turned && !same() { (!far, false) } else { (far, turned) };
        let (faces_too, edges_too) = match p.only.as_deref() {
            Some("faces") => (true, false),
            Some("edges") => (false, true),
            _ => (true, true),
        };
        for s in [0.0, t].into_iter().filter(|_| faces_too) {
            let mine = (s > 0.0) == outside;
            let marks = p.marks.iter().filter(|_| mine).map(|r| r.iter().map(|q| w(if turned { lo + hi - q.x } else { q.x }, q.y, s)).collect()).collect();
            faces.push(Face { marks, pts: rings.iter().map(|r| r.iter().map(|q| w(q.x, q.y, s)).collect()).collect(), nrm: n_now, edge: false, panel: pi, uv: p.pts.iter().map(|q| [q.x, q.y]).collect(), out: if s > 0.0 { n_now } else { scale(n_now, -1.0) } });
        }
        // Kanten (Stirnseiten) jeder Kontur
        for r in rings.iter().filter(|_| edges_too) {
            let m = r.len();
            for i in 0..m {
                let (a, b) = (&r[i], &r[(i + 1) % m]);
                let (a0, b0) = (w(a.x, a.y, 0.0), w(b.x, b.y, 0.0));
                let (b1, a1) = (w(b.x, b.y, t), w(a.x, a.y, t));
                faces.push(Face { marks: vec![], pts: vec![vec![a0, b0, b1, a1]], nrm: norm(cross(sub(b0, a0), n_now)), edge: true, panel: pi, uv: vec![], out: [0.0; 3] });
            }
        }
    }
    // was offen steht, gehört mit ins Bild (weich, denn die Bewegung ist weich); geschlossen bleibt alles, wie es war
    let (mut a, mut b) = (lo, hi);
    if open.iter().any(|k| *k > 0.0) {
        for q in faces.iter().filter(|_| explode <= 0.0).flat_map(|f| f.pts.iter().flatten()) {
            for k in 0..3 {
                a[k] = a[k].min(q[k] + t);
                b[k] = b[k].max(q[k] - t);
            }
        }
    }
    let center = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    (faces, center, len(sub(b, a)) / 2.0 * (1.0 + explode * 0.6), [lo, hi])
}

/// Teile, die in der Kiste stehen (Einsatz mit Fächern oder Löchern, Wände von Stufen-Organizer und Spender, Einsätze und
/// Leisten im liegenden Baukasten)
const INNER: [&str; 16] = ["itBottom", "itEnd", "itSide", "itDiv", "itLid", "itRail", "duoRail", "insX", "insY", "rackPlate", "rackSide", "stepWall", "stepDiv", "feedRamp", "feedDiv", "feedFront"];

/// fertige Flächen einer Kiste (Box3dScene der App)
pub struct Scene3 {
    faces: Vec<Face>,
    center: V3,
    radius: f64,
    /// Ausdehnung der zusammengebauten Kiste (für den Schatten)
    bounds: [V3; 2],
    /// Rand aller Flächen, wie sie jetzt stehen (geöffnet, auseinandergezogen)
    reach: [V3; 2],
    /// Name, Breite, Höhe jeder Platte
    names: Vec<(String, f64, f64)>,
    /// je Platte die Gruppe, die zusammen aufgeht (Deckel, Schublade), und deren Anzahl
    group: Vec<Option<usize>>,
    ngroups: usize,
    /// je Platte eigene Farbe und Gravur-Faktor
    paints: Vec<(Option<Color32>, Option<f32>)>,
    /// Platten aus Acryl (ohne Maserung)
    clear: Vec<bool>,
    /// lässt sich etwas auseinanderziehen?
    pub apart: bool,
}

/// eine Fläche im Blick: Stirnseite?, Licht 0 … 1, Ringe in Pixeln (von der Mitte der Fläche aus)
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub edge: bool,
    pub shade: f64,
    pub rings: Vec<Vec<[f64; 2]>>,
    pub marks: Vec<Vec<[f64; 2]>>,
    /// Nummer der Platte
    pub panel: usize,
    /// große Fläche der Platte auf der Seite des Betrachters
    top: bool,
    /// Lage der Punkte von `rings[0]` auf der Platte in mm
    pub uv: Vec<[f64; 2]>,
}

impl Scene3 {
    /// Platten als JSON-Liste (pts, holes, at, wrap wie boxgen.rs), Dicke t, Auseinander 0 … 1
    pub fn new(panels: &Value, t: f64, explode: f64) -> Scene3 {
        Scene3::new_open(panels, t, explode, &[])
    }

    /// wie `new`, dazu `open` je Gruppe (Deckel, Schublade) 0 … 1 = geöffnet
    pub fn new_open(panels: &Value, t: f64, explode: f64, open: &[f64]) -> Scene3 {
        let ps: Vec<Panel> = Vec::deserialize(panels).unwrap_or_default();
        let (group, ngroups) = groups(&ps, t);
        let (faces, center, radius, bounds) = build(&ps, t, explode, open);
        let reach = faces.iter().flat_map(|f| f.pts.iter().flatten()).fold([[f64::MAX; 3], [f64::MIN; 3]], |[lo, hi], q| [std::array::from_fn(|k| lo[k].min(q[k])), std::array::from_fn(|k| hi[k].max(q[k]))]);
        let names = ps
            .iter()
            .map(|p| {
                let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                for q in p.wrap.as_ref().map(|w| &w.ring).unwrap_or(&p.pts) {
                    lo = [lo[0].min(q.x), lo[1].min(q.y)];
                    hi = [hi[0].max(q.x), hi[1].max(q.y)];
                }
                let (w, h) = if lo[0] <= hi[0] { (hi[0] - lo[0], hi[1] - lo[1]) } else { (0.0, 0.0) };
                (p.name.clone(), w, h)
            })
            .collect();
        let paints = ps.iter().map(|p| (p.tint.map(|c| Color32::from_rgb(c[0], c[1], c[2])), p.mark_k)).collect();
        let clear = ps.iter().map(|p| p.clear && p.tint.is_some()).collect();
        let apart = ps.iter().any(|p| !p.still);
        Scene3 { apart, faces, center, radius: if radius == 0.0 || radius.is_nan() { 1.0 } else { radius }, bounds, reach, names, group, ngroups, paints, clear }
    }

    /// Mitte und halbe Diagonale des Bildausschnitts (für Tests)
    #[cfg(test)]
    pub fn view_ball(&self) -> (V3, f64) {
        (self.center, self.radius)
    }

    /// höchster Punkt der Flächen einer Platte (für Tests)
    #[cfg(test)]
    pub fn top_of(&self, panel: usize) -> f64 {
        self.faces.iter().filter(|f| f.panel == panel).flat_map(|f| f.pts.iter().flatten()).fold(f64::MIN, |m, v| m.max(v[2]))
    }

    /// gibt es etwas zum Öffnen (Deckel, Schubladen)?
    pub fn movable(&self) -> bool {
        self.ngroups > 0
    }

    /// Anzahl Gruppen, die aufgehen
    pub fn groups(&self) -> usize {
        self.ngroups
    }

    /// Gruppe (Deckel, Schublade), zu der die Platte gehört
    pub fn group_of(&self, panel: usize) -> Option<usize> {
        self.group.get(panel).copied().flatten()
    }

    /// eigene Farbe und Gravur-Faktor der Platte `i`
    fn paint_of(&self, i: usize) -> (Option<Color32>, Option<f32>) {
        self.paints.get(i).copied().unwrap_or((None, None))
    }

    /// Farbe eines Teils, das rundum gefärbt ist (`clear`: Rolle, Rundholz, Scheibe)
    pub fn all_over(&self, i: usize) -> Option<Color32> {
        self.paint_of(i).0.filter(|_| self.clear.get(i) == Some(&true))
    }

    /// Name, Breite und Höhe der Platte `i`
    pub fn panel_info(&self, i: usize) -> Option<&(String, f64, f64)> {
        self.names.get(i)
    }

    /// Platte unter dem Punkt `at` (Pixel in der Fläche w × h): die vorderste Fläche, die ihn enthält
    pub fn pick(&self, cam: Cam, w: f64, h: f64, at: [f64; 2]) -> Option<usize> {
        // genau wie der Tiefenpuffer: unter dem Punkt die Fläche, die dort am nächsten liegt (nicht nach Mitte sortiert)
        let (cy, sy, ce, se) = (cam.yaw.cos(), cam.yaw.sin(), cam.elev.cos(), cam.elev.sin());
        let s = (w.min(h) / (2.15 * self.radius)) * cam.zoom;
        let [mx, my, mz] = self.center;
        let view = |v: V3| -> V3 {
            let (x, y, z) = (v[0] - mx, v[1] - my, v[2] - mz);
            let (xr, yr) = (x * cy - y * sy, x * sy + y * cy);
            [xr, yr * se + z * ce, yr * ce - z * se]
        };
        let (x, y) = ((at[0] - w / 2.0) / s, (h / 2.0 - at[1]) / s);
        let mut best: Option<(f64, usize)> = None;
        for f in &self.faces {
            let vp: Vec<Vec<V3>> = f.pts.iter().map(|r| r.iter().map(|q| view(*q)).collect()).collect();
            let rings: Vec<Vec<[f64; 2]>> = vp.iter().map(|r| r.iter().map(|q| [w / 2.0 + q[0] * s, h / 2.0 - q[1] * s]).collect()).collect();
            if !inside(&rings, at) {
                continue;
            }
            let Some(p0) = vp.first().and_then(|r| r.first()).copied() else { continue };
            let n0 = view([f.nrm[0] + mx, f.nrm[1] + my, f.nrm[2] + mz]);
            let z = if n0[2].abs() > 1e-6 { p0[2] - (n0[0] * (x - p0[0]) + n0[1] * (y - p0[1])) / n0[2] } else { p0[2] };
            if best.is_none_or(|(b, _)| z < b - 1e-9) {
                best = Some((z, f.panel));
            }
        }
        best.map(|b| b.1)
    }

    /// Boden unter der Kiste: Gitterlinien (Anfang, Ende, Deckkraft 0 … 1) und weicher Schatten (Ringe von außen nach
    /// innen). Nichts, wenn man von unten schaut
    pub fn ground(&self, cam: Cam, w: f64, h: f64) -> (Vec<([f64; 2], [f64; 2], f32)>, Vec<[[f64; 2]; 4]>) {
        if cam.elev < 0.08 || self.faces.is_empty() {
            return (vec![], vec![]);
        }
        // Boden knapp unter dem tiefsten Punkt (auch auseinandergezogen)
        let z = self.reach[0][2] - self.radius * 0.01;
        let to = self.viewer(cam.yaw, cam.elev, cam.zoom, w, h);
        let r = self.radius * 1.7;
        let step = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 500.0, 1000.0].into_iter().find(|s| r / s <= 7.0).unwrap_or(2000.0);
        let [cx, cy, _] = self.center;
        let mut lines = vec![];
        let n = (r / step).ceil() as i64;
        let (gx, gy) = ((cx / step).round() * step, (cy / step).round() * step);
        // je Linie kurze Stücke, damit sie zum Rand hin ausblenden
        for k in -n..=n {
            for along_x in [true, false] {
                let c = k as f64 * step;
                for j in 0..16 {
                    let (a, b) = (-r + 2.0 * r * j as f64 / 16.0, -r + 2.0 * r * (j + 1) as f64 / 16.0);
                    let (p, q) = if along_x { ([gx + a, gy + c], [gx + b, gy + c]) } else { ([gx + c, gy + a], [gx + c, gy + b]) };
                    let mid = [(p[0] + q[0]) / 2.0 - cx, (p[1] + q[1]) / 2.0 - cy];
                    let fade = (1.0 - (mid[0] * mid[0] + mid[1] * mid[1]) / (r * r)).max(0.0);
                    if fade > 0.0 {
                        lines.push((to([p[0], p[1], z]), to([q[0], q[1], z]), fade as f32));
                    }
                }
            }
        }
        // Schatten: Grundfläche, nach außen immer schwächer (die Ringe überdecken sich innen)
        let [lo, hi] = self.bounds;
        let grow = self.radius * 0.05;
        let shade = (0..7)
            .map(|i| {
                let g = grow * (6 - i) as f64 - grow;
                [[lo[0] - g, lo[1] - g], [hi[0] + g, lo[1] - g], [hi[0] + g, hi[1] + g], [lo[0] - g, hi[1] + g]].map(|c| to([c[0], c[1], z]))
            })
            .collect();
        (lines, shade)
    }

    /// Pixel je mm im Bild
    pub fn px_per_mm(&self, cam: Cam, w: f64, h: f64) -> f64 {
        (w.min(h) / (2.15 * self.radius)) * cam.zoom
    }

    /// Punkt der Kiste → Pixel (wie in `project`)
    fn viewer(&self, yaw: f64, elev: f64, zoom: f64, w: f64, h: f64) -> impl Fn(V3) -> [f64; 2] {
        let (cy, sy, ce, se) = (yaw.cos(), yaw.sin(), elev.cos(), elev.sin());
        let s = (w.min(h) / (2.15 * self.radius)) * zoom;
        let [mx, my, mz] = self.center;
        move |v: V3| {
            let (x, y, z) = (v[0] - mx, v[1] - my, v[2] - mz);
            let (xr, yr) = (x * cy - y * sy, x * sy + y * cy);
            [w / 2.0 + xr * s, h / 2.0 - (yr * se + z * ce) * s]
        }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Flächen im Blick, von hinten nach vorne (project in box3d.rs der App); w, h: Größe der Fläche in Pixeln
    pub fn project(&self, yaw: f64, elev: f64, zoom: f64, w: f64, h: f64) -> Vec<Shown> {
        let (cy, sy, ce, se) = (yaw.cos(), yaw.sin(), elev.cos(), elev.sin());
        let s = (w.min(h) / (2.15 * self.radius)) * zoom;
        let [mx, my, mz] = self.center;
        // erst um die Hochachse drehen, dann von schräg oben schauen: rechts, oben, Tiefe (größer = weiter weg)
        let view = |v: V3| -> V3 {
            let (x, y, z) = (v[0] - mx, v[1] - my, v[2] - mz);
            let (xr, yr) = (x * cy - y * sy, x * sy + y * cy);
            [xr, yr * se + z * ce, yr * ce - z * se]
        };
        let light = norm([-0.45, 0.75, -0.5]);
        let mut list: Vec<(&Face, Vec<Vec<V3>>, f64, f64)> = self
            .faces
            .iter()
            .map(|f| {
                let vp: Vec<Vec<V3>> = f.pts.iter().map(|r| r.iter().map(|q| view(*q)).collect()).collect();
                let n = view([f.nrm[0] + mx, f.nrm[1] + my, f.nrm[2] + mz]);
                let (mut d, mut k) = (0.0, 0.0);
                for r in &vp {
                    for q in r {
                        d += q[2];
                        k += 1.0;
                    }
                }
                let shade = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).abs();
                (f, vp, d / k, shade)
            })
            .collect();
        // weiter weg zuerst; gleich weit: Reihenfolge bleibt (stabil wie sort im Fenster)
        list.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        // Was innen steht, kommt vor die Wände auf der Seite des Betrachters: nach der Tiefe allein landeten kleine
        // Kanten (Löcher, Zapfen) des Einsatzes auf der Vorderwand
        let name = |f: &Face| self.names.get(f.panel).map_or("", |n| n.0.as_str());
        let wall = |f: &Face, d: f64| elev >= 0.0 && d < 0.0 && !f.edge && matches!(name(f), "front" | "back" | "left" | "right");
        let level = |vp: &[Vec<V3>]| {
            // Tiefe ohne den Anteil der Höhe: liegt die Wand vor der Mitte der Kiste?
            let (n, sum) = vp.iter().flatten().fold((0.0, 0.0), |(n, s), q| (n + 1.0, s + q[1] * se + q[2] * ce));
            sum / f64::max(n, 1.0)
        };
        if let Some(i) = list.iter().position(|(f, vp, ..)| wall(f, level(vp))) {
            let late = list.split_off(i);
            let (inner, rest): (Vec<_>, Vec<_>) = late.into_iter().partition(|(f, ..)| INNER.contains(&name(f)));
            // Stufen-Organizer: Reihe für Reihe von hinten nach vorne, sonst schienen die Trennwände durch die Zwischenwände
            // (beim Spender: erst die Rampe, dann die Trennwände, davor die Wand des Vorrats)
            let step = |f: &Face| name(f).starts_with("step") || name(f).starts_with("feed");
            let (mut steps, far): (Vec<_>, Vec<_>) = list.into_iter().partition(|(f, ..)| step(f));
            let (more, inner): (Vec<_>, Vec<_>) = inner.into_iter().partition(|(f, ..)| step(f));
            steps.extend(more);
            let row = |f: &Face| {
                if let Some(k) = ["feedFront", "feedDiv", "feedRamp"].iter().position(|n| *n == name(f)) {
                    return k as f64 * cy.signum();
                }
                let of = self.faces.iter().filter(|g| g.panel == f.panel).flat_map(|g| g.pts.iter().flatten());
                let (n, y) = of.fold((0.0, 0.0), |(n, y), q| (n + 1.0, y + q[1]));
                y / f64::max(n, 1.0) * cy
            };
            steps.sort_by_cached_key(|(f, ..)| std::cmp::Reverse((row(f) * 100.0).round() as i64));
            list = far;
            list.extend(steps);
            list.extend(inner);
            list.extend(rest);
        }
        let px = |r: Vec<V3>| -> Vec<[f64; 2]> { r.into_iter().map(|q| [w / 2.0 + q[0] * s, h / 2.0 - q[1] * s]).collect() };
        list.into_iter()
            .map(|(f, vp, _, shade)| Shown { edge: f.edge, shade, panel: f.panel, top: view([f.out[0] + mx, f.out[1] + my, f.out[2] + mz])[2] < 0.0, uv: f.uv.clone(), rings: vp.into_iter().map(px).collect(), marks: f.marks.iter().map(|r| px(r.iter().map(|q| view(*q)).collect())).collect() })
            .collect()
    }
}

impl Scene3 {
    /// wie `project`, aber Teil für Teil gemalt: was auf der Seite des Betrachters vor einer Platte liegt, kommt nach
    /// ihr. Nach der mittleren Entfernung allein verschwanden Haken am fernen Ende hinter ihrem Brett. Für gesteckte
    /// Teile (kit.rs); Zapfen dürfen durch die Platte reichen, sich kreuzende Teile bleiben nach der Entfernung sortiert
    pub fn project_parts(&self, yaw: f64, elev: f64, zoom: f64, w: f64, h: f64) -> Vec<Shown> {
        let shown = self.project(yaw, elev, zoom, w, h);
        let toward = [-yaw.sin() * elev.cos(), -yaw.cos() * elev.cos(), elev.sin()];
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        struct Part {
            pts: Vec<V3>,
            nrm: V3,
            /// Rechteck im Bild
            at: [f64; 4],
            faces: Vec<Shown>,
        }
        let mut parts: Vec<Part> = self.names.iter().map(|_| Part { pts: vec![], nrm: [0.0; 3], at: [f64::MAX, f64::MAX, f64::MIN, f64::MIN], faces: vec![] }).collect();
        for f in &self.faces {
            let p = &mut parts[f.panel];
            p.pts.extend(f.pts.iter().flatten());
            if !f.edge {
                p.nrm = if dot(f.nrm, toward) < 0.0 { scale(f.nrm, -1.0) } else { f.nrm };
            }
        }
        // die fernste Platte steht vorn in der Liste: so bleibt es, wo nichts anderes gilt
        let mut order: Vec<usize> = vec![];
        for f in shown {
            if !order.contains(&f.panel) {
                order.push(f.panel);
            }
            let p = &mut parts[f.panel];
            for q in f.rings.iter().flatten() {
                p.at = [p.at[0].min(q[0]), p.at[1].min(q[1]), p.at[2].max(q[0]), p.at[3].max(q[1])];
            }
            p.faces.push(f);
        }
        let range = |a: &Part, of: &Part| of.pts.iter().map(|q| dot(*q, a.nrm)).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        // liegt `b` vor (Some(true)) oder hinter (Some(false)) der Platte `a`?
        let before = |a: &Part, b: &Part, through: bool| -> Option<bool> {
            let ((lo, hi), (b0, b1)) = (range(a, a), range(a, b));
            let tol = if through { hi - lo + 0.5 } else { 0.05 };
            match (b0 >= hi - tol, b1 <= lo + tol) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            }
        };
        // first[k]: Platten, die vor k gemalt werden müssen
        let mut first: Vec<Vec<usize>> = vec![vec![]; parts.len()];
        for (i, &a) in order.iter().enumerate() {
            for &b in &order[i + 1..] {
                let (p, q) = (&parts[a], &parts[b]);
                if p.at[0] >= q.at[2] || q.at[0] >= p.at[2] || p.at[1] >= q.at[3] || q.at[1] >= p.at[3] {
                    continue;
                }
                let a_first = [false, true].into_iter().find_map(|k| before(p, q, k).or_else(|| before(q, p, k).map(|v| !v)));
                match a_first {
                    Some(true) => first[b].push(a),
                    Some(false) => first[a].push(b),
                    None => {}
                }
            }
        }
        let mut out = vec![];
        while !order.is_empty() {
            // beißt sich die Reihenfolge (Teile im Kreis), kommt die fernste zuerst
            let k = order.iter().position(|a| first[*a].iter().all(|b| !order.contains(b))).unwrap_or(0);
            let mut faces = std::mem::take(&mut parts[order.remove(k)].faces);
            // eine Platte: hintere Fläche, Kanten, vordere Fläche
            faces.sort_by_key(|f| if f.edge { 1 } else { 2 * f.top as u8 });
            out.extend(faces);
        }
        out
    }
}

/// Punkt in den Ringen (gerade-ungerade wie die Füllung)
fn inside(rings: &[Vec<[f64; 2]>], at: [f64; 2]) -> bool {
    let mut odd = false;
    for r in rings {
        let n = r.len();
        for i in 0..n {
            let (a, b) = (r[i], r[(i + n - 1) % n]);
            if (a[1] > at[1]) != (b[1] > at[1]) && at[0] < (b[0] - a[0]) * (at[1] - a[1]) / (b[1] - a[1]) + a[0] {
                odd = !odd;
            }
        }
    }
    odd
}

/// `hsl(h, s%, l%)` → Farbe (CSS-Regel)
fn hsl(h: f64, s: f64, l: f64, a: u8) -> Color32 {
    let (s, l) = (s / 100.0, l / 100.0);
    let k = |n: f64| (n + h / 30.0) % 12.0;
    let q = s * l.min(1.0 - l);
    let f = |n: f64| l - q * (-1.0f64).max((k(n) - 3.0).min((9.0 - k(n)).min(1.0)));
    let c = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(f(0.0)), c(f(8.0)), c(f(4.0)), a)
}
/// Holz: Flächen hell, Stirnseiten (Kanten) dunkler wie gelaserte Schnittkanten (fill_of in box3dv.rs)
pub fn fill_of(edge: bool, shade: f64) -> Color32 {
    let l = if edge { 22.0 + 22.0 * shade } else { 42.0 + 30.0 * shade };
    hsl(30.0, if edge { 40.0 } else { 48.0 }, l, 255)
}

/// Blick auf die Kiste (wie im Fenster der App: yaw −0,6, Höhe 0,55, Zoom 1)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub yaw: f64,
    pub elev: f64,
    pub zoom: f64,
}
/// Blick nach einem Wechsel der Vorlage: `now` = jetzt, `start` = zuletzt vorgegeben, `want` = Vorgabe der neuen Vorlage.
/// Wer selbst gedreht oder gezoomt hat, behält seinen Blick
pub fn follow(now: Cam, start: &mut Cam, want: Cam) -> Cam {
    let old = std::mem::replace(start, want);
    if now == old { want } else { now }
}
impl Default for Cam {
    fn default() -> Self {
        Cam { yaw: -0.6, elev: 0.55, zoom: 1.0 }
    }
}
impl Cam {
    /// ziehen = drehen, Rad = zoomen, Doppelklick = zurück (Ereignisse der Leinwand in box3dv.rs)
    pub fn input(&mut self, resp: &egui::Response, ui: &egui::Ui) {
        if resp.dragged() {
            let d = resp.drag_delta();
            self.yaw -= d.x as f64 * 0.01;
            self.elev = (self.elev + d.y as f64 * 0.01).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        }
        if resp.hovered() {
            // je Rad-Ereignis ein Schritt (wie das wheel-Ereignis im Fenster); nach oben = näher
            let steps: Vec<f32> = ui.input(|i| i.raw.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).filter(|d| *d != 0.0).collect());
            for dy in steps {
                let k = if dy > 0.0 { 1.15 } else { 1.0 / 1.15 };
                self.zoom = (self.zoom * k).clamp(0.3, 6.0);
            }
        }
        if resp.double_clicked() {
            *self = Cam::default();
        }
    }
}

/// höchstens so viele Ecken je Bild (etwa 40 MB)
const MAX_VERTICES: usize = 2_000_000;

/// Kiste in das Rechteck malen (mit Boden, ohne Auswahl)
pub fn paint(p: &egui::Painter, rect: Rect, sc: &Scene3, cam: Cam) {
    paint_ex(p, rect, sc, cam, None, None, None);
}

/// Material der Vorschau: Farbe der Fläche, der Schnittkante und der Gravur, dazu die Oberfläche als Textur-Stufen
/// (Textur, Seite in Punkten; eine Kachel = `TILE_MM`) wie in der Simulation (mattex.rs)
#[derive(Clone, Debug)]
pub struct Surf {
    /// Kennung in der Materialliste
    pub id: String,
    pub face: Color32,
    pub cut: Color32,
    pub area: Color32,
    pub tex: Vec<(egui::TextureId, usize)>,
}

/// Größe einer Kachel in mm
pub const TILE_MM: f64 = 200.0;

impl Surf {
    /// passende Stufe: kleinste Textur mit mindestens so vielen Punkten wie die Kachel im Bild Pixel hat
    pub fn level(&self, px_per_mm: f64) -> Option<egui::TextureId> {
        let want = TILE_MM * px_per_mm;
        let mut best = self.tex.first()?;
        for t in &self.tex {
            if t.1 as f64 >= want && t.1 < best.1 {
                best = t;
            }
        }
        Some(best.0)
    }
}

/// Licht als Grauwert (Textur × Farbe): 1 = Textur wie sie ist
pub fn gray(k: f32) -> Color32 {
    let v = (255.0 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(v, v, v)
}

/// Bildpunkt → Lage auf der Platte: aus drei Punkten, die nicht auf einer Linie liegen (Parallelprojektion = affin)
fn affine(px: &[[f64; 2]], uv: &[[f64; 2]]) -> Option<impl Fn([f64; 2]) -> [f64; 2]> {
    let n = px.len().min(uv.len());
    if n < 3 {
        return None;
    }
    let (mut best, mut pick) = (0.0, (0, 1, 2));
    let a = 0;
    // erster Punkt fest, dazu das Paar mit der größten Fläche (wenige Versuche reichen)
    let stepn = (n / 24).max(1);
    for i in (1..n).step_by(stepn) {
        for j in (i + 1..n).step_by(stepn) {
            let ar = ((px[i][0] - px[a][0]) * (px[j][1] - px[a][1]) - (px[j][0] - px[a][0]) * (px[i][1] - px[a][1])).abs();
            if ar > best {
                best = ar;
                pick = (a, i, j);
            }
        }
    }
    if best < 1e-6 {
        return None;
    }
    let (i0, i1, i2) = pick;
    let (p0, p1, p2) = (px[i0], px[i1], px[i2]);
    let (e1, e2) = ([p1[0] - p0[0], p1[1] - p0[1]], [p2[0] - p0[0], p2[1] - p0[1]]);
    let det = e1[0] * e2[1] - e2[0] * e1[1];
    let (u0, u1, u2) = (uv[i0], uv[i1], uv[i2]);
    Some(move |q: [f64; 2]| {
        let d = [q[0] - p0[0], q[1] - p0[1]];
        let s = (d[0] * e2[1] - e2[0] * d[1]) / det;
        let t = (e1[0] * d[1] - d[0] * e1[1]) / det;
        [0, 1].map(|k| u0[k] + s * (u1[k] - u0[k]) + t * (u2[k] - u0[k]))
    })
}

/// Farbe heller (k > 1) oder dunkler (k < 1)
fn times(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

/// Farbe `a` zu `t` Teilen in Richtung `b`
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Kiste malen: Boden mit Gitter und weichem Schatten, Holz oben etwas heller als unten (Licht von oben), die
/// ausgewählte Platte `sel` in Akzentfarbe, die Platte unter der Maus `hover` etwas heller; `mat` = Material mit Oberfläche
pub fn paint_ex(p: &egui::Painter, rect: Rect, sc: &Scene3, cam: Cam, sel: Option<usize>, hover: Option<usize>, mat: Option<&Surf>) {
    let (w, h) = (rect.width().max(10.0) as f64, rect.height().max(10.0) as f64);
    let to = |q: [f64; 2]| Pos2::new(rect.min.x + q[0] as f32, rect.min.y + q[1] as f32);
    paint_floor(p, rect, sc, cam);
    paint_faces(p, rect, sc, cam, sel, hover, mat, w, h, &to);
}

/// Boden: Schatten, dann Gitter
pub fn paint_floor(p: &egui::Painter, rect: Rect, sc: &Scene3, cam: Cam) {
    let (w, h) = (rect.width().max(10.0) as f64, rect.height().max(10.0) as f64);
    let to = |q: [f64; 2]| Pos2::new(rect.min.x + q[0] as f32, rect.min.y + q[1] as f32);
    let (grid, shade) = sc.ground(cam, w, h);
    let mut m = egui::Mesh::default();
    for q in &shade {
        let base = m.vertices.len() as u32;
        for c in q {
            m.colored_vertex(to(*c), Color32::from_black_alpha(26));
        }
        m.add_triangle(base, base + 1, base + 2);
        m.add_triangle(base, base + 2, base + 3);
    }
    p.add(egui::Shape::mesh(m));
    let mut lines = egui::Mesh::default();
    for (a, b, f) in &grid {
        line(&mut lines, to(*a), to(*b), Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 150, 170, (f * 80.0) as u8)));
    }
    p.add(egui::Shape::mesh(lines));
}

/// Flächen von hinten nach vorne mit egui (wenn die Grafikkarte nicht geht)
#[allow(clippy::too_many_arguments)]
fn paint_faces(p: &egui::Painter, _rect: Rect, sc: &Scene3, cam: Cam, sel: Option<usize>, hover: Option<usize>, mat: Option<&Surf>, w: f64, h: f64, to: &dyn Fn([f64; 2]) -> Pos2) {
    let accent = crate::theme::ACCENT;
    let tex = mat.and_then(|m| m.level(sc.px_per_mm(cam, w, h)));
    // Schutz: zu viele Ecken sprengen den Puffer der Grafikkarte (256 MB) und beenden das Programm – dann nur ein Teil
    let mut budget: usize = MAX_VERTICES;
    for f in sc.project(cam.yaw, cam.elev, cam.zoom, w, h) {
        let need = 3 * f.rings.iter().chain(&f.marks).map(Vec::len).sum::<usize>() + 4 * f.rings.iter().map(Vec::len).sum::<usize>();
        if need > budget {
            break;
        }
        budget -= need;
        let (tint, mk) = sc.paint_of(f.panel);
        let mut fill = match mat {
            _ if tint.is_some() && !f.edge => times(tint.unwrap_or(Color32::WHITE), 0.66 + 0.42 * f.shade as f32),
            Some(m) if f.edge => times(m.cut, 0.75 + 0.4 * f.shade as f32),
            Some(m) => times(m.face, 0.66 + 0.42 * f.shade as f32),
            None => fill_of(f.edge, f.shade),
        };
        let base = tint.unwrap_or(mat.map_or(fill_of(false, 1.0), |m| m.face));
        let mark_c = mk.map_or(mat.map_or(super::look::BURN, |m| m.area), |k| super::look::scaled(base, k));
        if sel == Some(f.panel) {
            fill = mix(fill, accent, if f.edge { 0.55 } else { 0.42 });
        } else if hover == Some(f.panel) {
            fill = times(fill, 1.12);
        }
        // Fläche mit Oberfläche des Materials: Textur × Licht
        let surf = tex.filter(|_| !f.edge && tint.is_none()).and_then(|t| affine(&f.rings[0], &f.uv).map(|a| (t, a)));
        if let Some((t, at)) = &surf {
            let lit = 0.66 + 0.42 * f.shade as f32;
            let mut m = egui::Mesh::with_texture(*t);
            for tri in super::look::even_odd(&f.rings.iter().map(|r| r.as_slice()).collect::<Vec<_>>()) {
                let base = m.vertices.len() as u32;
                for q in tri {
                    let k = lit * (1.06 - 0.14 * (q[1] / h).clamp(0.0, 1.0) as f32);
                    let c = if sel == Some(f.panel) { mix(gray(k), accent, 0.5) } else if hover == Some(f.panel) { gray(k * 1.12) } else { gray(k) };
                    let uv = at(q);
                    m.vertices.push(egui::epaint::Vertex { pos: to(q), uv: egui::pos2((uv[0] / TILE_MM) as f32, (uv[1] / TILE_MM) as f32), color: c });
                }
                m.add_triangle(base, base + 1, base + 2);
            }
            p.add(egui::Shape::mesh(m));
        }
        let mut m = egui::Mesh::default();
        let body: &[Vec<[f64; 2]>] = if surf.is_some() { &[] } else { &f.rings };
        for (list, color) in [(body, fill), (f.marks.as_slice(), mark_c)] {
            if list.is_empty() {
                continue;
            }
            for t in super::look::even_odd(&list.iter().map(|r| r.as_slice()).collect::<Vec<_>>()) {
                let base = m.vertices.len() as u32;
                for q in t {
                    // oben etwas heller, unten etwas dunkler: wirkt wie Licht von oben
                    let k = 1.06 - 0.14 * (q[1] / h).clamp(0.0, 1.0) as f32;
                    m.colored_vertex(to(q), times(color, k));
                }
                m.add_triangle(base, base + 1, base + 2);
            }
        }
        p.add(egui::Shape::mesh(m));
        let stroke = if f.edge { Stroke::new(0.6, fill) } else if sel == Some(f.panel) { Stroke::new(1.2, accent) } else { Stroke::new(0.8, Color32::from_rgba_unmultiplied(40, 22, 8, 150)) };
        let mut lines = egui::Mesh::default();
        for r in &f.rings {
            if r.len() > 1 {
                let pts: Vec<Pos2> = r.iter().map(|q| to(*q)).collect();
                outline(&mut lines, &pts, stroke);
            }
        }
        p.add(egui::Shape::mesh(lines));
    }
}

// ------------------------------------------------------------------ auf der Grafikkarte (mit Tiefenpuffer)

fn f3(c: Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0)
}

impl Scene3 {
    /// Kamera der Grafikkarten-Ansicht (sim3d), die genau so abbildet wie `project`
    pub fn gpu_cam(&self, cam: Cam, w: f64, h: f64) -> crate::sim3d::Cam {
        crate::sim3d::Cam {
            yaw: cam.yaw as f32,
            pitch: (std::f64::consts::FRAC_PI_2 - cam.elev) as f32,
            scale: self.px_per_mm(cam, w, h) as f32,
            pan: egui::Vec2::ZERO,
            center: self.center.map(|v| v as f32),
        }
    }

    /// Rand aller Flächen (min x, y, z, max x, y, z)
    pub fn bounds6(&self) -> Option<[f64; 6]> {
        let [a, b] = self.reach;
        (a[0] <= b[0]).then_some([a[0], a[1], a[2], b[0], b[1], b[2]])
    }

    /// Netz für die Grafikkarte, Teile: 0 Flächen, 1 Kanten, 2 Gravur, 3 Flächen der ausgewählten Platte, 4 Flächen mit
    /// eigener Farbe, 5 klare Platten (Acryl).
    /// `face`/`cut`/`area`/`selc` = Farben (bei „Normale Ansicht“; mit Material zählt dessen Aussehen)
    pub fn gpu_mesh(&self, key: u64, sel: Option<usize>, face: Color32, cut: Color32, area: Color32, selc: Color32) -> crate::mesh3d::GpuMesh {
        let mut parts: [Vec<crate::mesh3d::Vtx>; 6] = Default::default();
        for f in &self.faces {
            // Ebene der Fläche: Achsen e1, e2 in ihr
            let Some(r0) = f.pts.first() else { continue };
            let n = norm(f.nrm);
            let Some(e1) = r0.windows(2).map(|w| sub(w[1], w[0])).find(|d| len(*d) > 1e-9).map(norm) else { continue };
            let e2 = cross(n, e1);
            let o = r0[0];
            let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let flat = |ring: &Vec<V3>| -> Vec<[f64; 2]> { ring.iter().map(|q| [dot(sub(*q, o), e1), dot(sub(*q, o), e2)]).collect() };
            let back = |q: [f64; 2]| add(o, add(scale(e1, q[0]), scale(e2, q[1])));
            // Lage auf der Platte (mm) für die Maserung: aus den ersten Punkten (eben = affin)
            let rings: Vec<Vec<[f64; 2]>> = f.pts.iter().map(flat).collect();
            let uv_of = affine(&rings[0], &f.uv);
            let (tint, mk) = self.paint_of(f.panel);
            let clear = tint.filter(|_| self.clear.get(f.panel) == Some(&true));
            let (bucket, color) = match tint {
                _ if clear.is_some() && f.edge => (5, super::look::scaled(tint.unwrap_or(cut), 0.62)),
                _ if f.edge => (1, cut),
                _ if sel == Some(f.panel) => (3, selc),
                Some(c) if clear.is_some() => (5, c),
                Some(c) => (4, c),
                None => (0, face),
            };
            let mark_c = mk.map_or(area, |k| super::look::scaled(tint.unwrap_or(face), k));
            for t in super::look::even_odd(&rings.iter().map(|r| r.as_slice()).collect::<Vec<_>>()) {
                for q in t {
                    let uv = uv_of.as_ref().map_or([q[0] as f32, q[1] as f32], |a| a(q).map(|v| v as f32));
                    parts[bucket].push(crate::mesh3d::Vtx { p: back(q).map(|v| v as f32), n: n.map(|v| v as f32), c: f3(color), uv });
                }
            }
            if !f.marks.is_empty() {
                let lift = scale(f.out, 0.04);
                let mr: Vec<Vec<[f64; 2]>> = f.marks.iter().map(flat).collect();
                for t in super::look::even_odd(&mr.iter().map(|r| r.as_slice()).collect::<Vec<_>>()) {
                    for q in t {
                        parts[2].push(crate::mesh3d::Vtx { p: add(back(q), lift).map(|v| v as f32), n: n.map(|v| v as f32), c: f3(mark_c), uv: [0.0; 2] });
                    }
                }
            }
        }
        let mut verts = vec![];
        let mut list = vec![];
        for p in parts {
            list.push((verts.len() as u32, p.len() as u32));
            verts.extend(p);
        }
        crate::mesh3d::GpuMesh { key, verts, parts: list, map: None }
    }
}

/// Richtung zum Betrachter (Welt) für das Licht der Grafikkarte
pub fn gpu_eye(cam: Cam) -> [f32; 3] {
    let (cy, sy, ce, se) = (cam.yaw.cos(), cam.yaw.sin(), cam.elev.cos(), cam.elev.sin());
    [(-ce * sy) as f32, (-ce * cy) as f32, se as f32]
}

/// Aussehen der Teile von `gpu_mesh`: mit Material wie die Simulation (Fläche, Schnittkante), sonst Farbe
pub fn gpu_styles(mat: Option<&Surf>) -> Vec<crate::mesh3d::Style> {
    use crate::mesh3d::Style;
    let look = |kind: u8| mat.and_then(|m| crate::matlook::look(&m.id, kind, 0.0, 1.0, 0.0, 0.0)).map_or(Style::Plain, Style::Look);
    let edge = mat.and_then(|m| crate::matlook::look(&m.id, 1, 0.0, 1.0, 0.0, 0.0)).map_or(Style::Plain, Style::Tinted);
    let tinted = mat.and_then(|m| crate::matlook::look(&m.id, 2, 0.0, 1.0, 0.0, 0.0)).map_or(Style::Plain, Style::Tinted);
    vec![look(2), edge, Style::Plain, Style::Plain, tinted, Style::Plain]
}

/// eine Strecke als Viereck
fn line(m: &mut egui::Mesh, a: Pos2, b: Pos2, s: Stroke) {
    let d = b - a;
    let l = d.length();
    if !(l > 1e-3) {
        return;
    }
    let k = egui::vec2(-d.y, d.x) / l * (s.width / 2.0);
    let base = m.vertices.len() as u32;
    for q in [a + k, b + k, b - k, a - k] {
        m.colored_vertex(q, s.color);
    }
    m.add_triangle(base, base + 1, base + 2);
    m.add_triangle(base, base + 2, base + 3);
}

/// Umriss als einzelne Striche (je Kante ein Viereck): eine geschlossene Linie mit Gehrung zieht an sehr spitzen Ecken
/// (schmale Schlitze, Platten fast von der Kante gesehen) lange Spitzen quer durchs Bild
fn outline(m: &mut egui::Mesh, pts: &[Pos2], s: Stroke) {
    let n = pts.len();
    for i in 0..n {
        line(m, pts[i], pts[(i + 1) % n], s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// a board with a hook at each end: both hooks are painted after the board, from the left and from the right,
    /// and before it when you look at the back. Sorted by distance alone the far hook ends up behind the board
    #[test]
    fn parts_in_front_are_painted_after_the_board() {
        let r = |w: f64, h: f64| json!([{ "x": 0, "y": 0 }, { "x": w, "y": 0 }, { "x": w, "y": h }, { "x": 0, "y": h }]);
        // the board stands in y 0…4 and the hooks reach from its back (4) forward to -20
        let hook = |x: f64| json!({ "name": "hook", "pts": r(24.0, 20.0), "at": { "o": [x, 4, 10], "u": [0, -1, 0], "v": [0, 0, 1], "n": [-1, 0, 0] } });
        let ps = json!([{ "name": "board", "pts": r(300.0, 60.0), "at": { "o": [0, 4, 0], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] } }, hook(10.0), hook(286.0)]);
        let sc = Scene3::new(&ps, 4.0, 0.0);
        let turns = |yaw: f64| {
            let all = sc.project_parts(yaw, 0.4, 1.0, 100.0, 100.0);
            assert_eq!(all.len(), sc.faces.len());
            let mut seen: Vec<usize> = all.iter().map(|f| f.panel).collect();
            seen.dedup();
            assert_eq!(seen.len(), 3, "{yaw}: each part in one go, {seen:?}");
            // the last face of a part is the one you see
            assert!(all.iter().rfind(|f| f.panel == 0).is_some_and(|f| f.top && !f.edge));
            seen
        };
        assert_eq!((turns(-0.6)[0], turns(0.6)[0]), (0, 0));
        assert_eq!(turns(std::f64::consts::PI)[2], 0);
        let by_distance = sc.project(-0.6, 0.4, 1.0, 100.0, 100.0);
        let board = by_distance.iter().rposition(|f| f.panel == 0 && !f.edge).unwrap();
        assert!(by_distance[..board].iter().any(|f| f.panel != 0));
    }

    /// the organizer in steps is painted row by row from the back: a divider never over the wall in front of it
    #[test]
    fn steps_are_painted_row_by_row() {
        let o: crate::boxgen::BoxOptions = serde_json::from_value(json!({ "w": 200, "d": 130, "h": 110, "t": 3, "finger": 10, "kerf": 0, "lid": false, "inner": false, "type": "steps" })).unwrap();
        let ps = crate::boxgen::box_panels(&o);
        let sc = Scene3::new(&serde_json::to_value(&ps).unwrap(), 3.0, 0.0);
        let all = sc.project(-0.6, 0.55, 1.0, 100.0, 100.0);
        assert_eq!(all.len(), sc.faces.len());
        let ys: Vec<f64> = all.iter().filter(|f| ps[f.panel].name.starts_with("step")).map(|f| { let p = &ps[f.panel]; p.at.unwrap().o[1] + if p.name == "stepDiv" { p.w / 2.0 } else { 1.5 } }).collect();
        assert!(ys.len() > 50 && ys.windows(2).all(|a| a[0] >= a[1] - 0.2), "{ys:?}");
        let last = all.iter().rposition(|f| ps[f.panel].name.starts_with("step")).unwrap();
        for (n, k) in [("front", 2), ("right", 2), ("back", 0), ("left", 0), ("bottom", 0)] {
            assert_eq!(all[last..].iter().filter(|f| ps[f.panel].name == n && !f.edge).count(), k, "{n}");
        }
    }

    /// in the simple pictures nothing of the insert is painted over the walls on the near side
    #[test]
    fn inserts_stay_behind_the_near_walls() {
        for more in [json!({ "rack": [14, 6, 45] }), json!({ "insCols": 3, "insRows": 2 })] {
            let mut o = json!({ "w": 150, "d": 110, "h": 60, "t": 3, "finger": 10, "kerf": 0, "lid": false, "inner": false, "type": "open" });
            o.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let o: crate::boxgen::BoxOptions = serde_json::from_value(o).unwrap();
            let ps = serde_json::to_value(crate::boxgen::box_panels(&o)).unwrap();
            let sc = Scene3::new(&ps, 3.0, 0.0);
            let all = sc.project(-0.6, 0.55, 1.0, 100.0, 100.0);
            assert_eq!(all.len(), sc.faces.len());
            let name = |f: &Shown| sc.names[f.panel].0.as_str();
            let last = all.iter().rposition(|f| INNER.contains(&name(f))).unwrap();
            for n in ["front", "right"] {
                assert_eq!(all[last..].iter().filter(|f| name(f) == n && !f.edge).count(), 2, "{n}");
            }
            for n in ["back", "left", "bottom"] {
                assert_eq!(all[last..].iter().filter(|f| name(f) == n && !f.edge).count(), 0, "{n}");
            }
        }
    }

    /// the closure: the ear on the lid turns with the lid, the pin comes out, the ear on the box stays
    #[test]
    fn lock_opens_with_the_lid() {
        for kind in ["hingetop", "chest", "jewel"] {
            let o: crate::boxgen::BoxOptions = serde_json::from_value(json!({ "w": 160, "d": 120, "h": 150, "t": 3, "finger": 10, "kerf": 0, "lid": false, "inner": false, "type": kind, "lock": 6 })).unwrap();
            let raw = crate::boxgen::box_panels(&o);
            let ps: Vec<Panel> = serde_json::from_value(serde_json::to_value(&raw).unwrap()).unwrap();
            let (g, n) = groups(&ps, 3.0);
            assert_eq!(n, 1, "{kind}");
            let of = |name: &str| ps.iter().position(|p| p.name == name).unwrap();
            assert_eq!((g[of("lockLid")], g[of("lockPin")], g[of("lockBase")]), (Some(0), Some(0), None));
            let mid = |name: &str, open: f64| {
                let (f, ..) = build(&ps, 3.0, 0.0, &[open]);
                let v: Vec<V3> = f.iter().filter(|f| f.panel == of(name)).flat_map(|f| f.pts[0].clone()).collect();
                [0, 1, 2].map(|k| v.iter().map(|q| q[k]).sum::<f64>() / v.len() as f64)
            };
            assert_eq!(mid("lockBase", 0.0), mid("lockBase", 1.0));
            assert!(mid("lockLid", 1.0)[2] > mid("lockLid", 0.0)[2] + 60.0, "{kind}");
            let (a, b) = (mid("lockPin", 0.0), mid("lockPin", 1.0));
            assert!(b[0] < a[0] - 20.0 && (b[2] - a[2]).abs() < 1e-9, "{kind}");
        }
    }

    /// two hinged lids: each one takes its own ear along, and the pin comes out as soon as one of them opens
    #[test]
    fn two_lids_open_with_their_own_ears() {
        let o: crate::boxgen::BoxOptions = serde_json::from_value(json!({ "w": 160, "d": 150, "h": 100, "t": 3, "finger": 10, "kerf": 0, "lid": false, "inner": false, "type": "hingeduo", "lock": 6 })).unwrap();
        let ps: Vec<Panel> = serde_json::from_value(serde_json::to_value(crate::boxgen::box_panels(&o)).unwrap()).unwrap();
        let (g, n) = groups(&ps, 3.0);
        assert_eq!(n, 2);
        let all = |name: &str| (0..ps.len()).filter(|&i| ps[i].name == name).collect::<Vec<_>>();
        let (lids, ears, pin) = (all("hingeLid"), all("lockLid"), all("lockPin")[0]);
        assert_eq!([g[ears[0]], g[ears[1]]], [g[lids[0]], g[lids[1]]]);
        let mid = |i: usize, open: &[f64]| {
            let (f, ..) = build(&ps, 3.0, 0.0, open);
            let v: Vec<V3> = f.iter().filter(|f| f.panel == i).flat_map(|f| f.pts[0].clone()).collect();
            [0, 1, 2].map(|k| v.iter().map(|q| q[k]).sum::<f64>() / v.len() as f64)
        };
        for k in 0..2 {
            let open = [[1.0, 0.0], [0.0, 1.0]][k];
            // the ear stays the same distance from the middle of its lid, the other pair does not move
            let gap = |o: &[f64]| len(sub(mid(ears[k], o), mid(lids[k], o)));
            assert!((gap(&open) - gap(&[0.0, 0.0])).abs() < 1e-6 && len(sub(mid(ears[k], &open), mid(ears[k], &[0.0, 0.0]))) > 30.0);
            assert_eq!((mid(ears[1 - k], &open), mid(lids[1 - k], &open)), (mid(ears[1 - k], &[0.0, 0.0]), mid(lids[1 - k], &[0.0, 0.0])));
            assert!(mid(pin, &open)[0] < mid(pin, &[0.0, 0.0])[0] - 20.0);
        }
    }

    /// Würfel aus einer liegenden Platte: zwei Flächen + vier Stirnseiten, Licht und Lage wie die Rechnung der App
    #[test]
    fn one_plate_gives_top_bottom_and_four_edges() {
        let ps = json!([{ "pts": [{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }],
            "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] } }]);
        let sc = Scene3::new(&ps, 2.0, 0.0);
        assert_eq!(sc.faces.len(), 6);
        assert_eq!(sc.center, [5.0, 5.0, 1.0]);
        // halbe Diagonale der Punkte auf halber Dicke (Höhe 0): √200 / 2
        assert!((sc.radius - 200f64.sqrt() / 2.0).abs() < 1e-12);
        let v = sc.project(0.0, 0.0, 1.0, 200.0, 100.0);
        assert_eq!(v.len(), 6);
        // von vorne (Höhe 0) ohne Drehung: Maßstab 100 / (2,15 · r)
        let s = 100.0 / (2.15 * sc.radius);
        let top = v.iter().find(|f| !f.edge && f.rings[0][0][1] < 50.0).unwrap();
        assert!((top.rings[0][0][0] - (100.0 - 5.0 * s)).abs() < 1e-9);
        // Auseinander schiebt nichts, wenn die Platte in der Mitte liegt, vergrößert aber den Blick
        let ex = Scene3::new(&ps, 2.0, 1.0);
        assert!((ex.radius - sc.radius * 1.6).abs() < 1e-12);
        // gebogene Wand: je Strecke eine Fläche, Normale nach außen
        let wr = json!([{ "wrap": { "loop": [{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }], "z0": 0, "z1": 5 } }]);
        let s2 = Scene3::new(&wr, 2.0, 0.0);
        assert_eq!(s2.faces.len(), 3);
        assert_eq!(s2.faces[0].nrm, [0.0, -1.0, 0.0]);
        assert!(Scene3::new(&json!([]), 2.0, 0.0).is_empty());
    }

    /// engraved symbols sit on one side only: outside, or inside when the plate cannot be turned around
    #[test]
    fn own_colour_and_mark_shade_per_panel() {
        let sq = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }]);
        let mk = json!([[{ "x": 2, "y": 2 }, { "x": 4, "y": 2 }, { "x": 4, "y": 4 }]]);
        let at = |z: f64| json!({ "o": [0, 0, z], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
        let ps = json!([
            { "pts": sq, "marks": mk, "marksTop": true, "at": at(0.0), "tint": [200, 10, 10], "markK": 0.5 },
            { "pts": sq, "at": at(3.0) },
            { "pts": sq, "at": at(6.0), "tint": [100, 200, 200], "clear": true },
        ]);
        let sc = Scene3::new(&ps, 3.0, 0.0);
        let (face, area) = (Color32::from_rgb(100, 100, 100), Color32::from_rgb(1, 2, 3));
        let m = sc.gpu_mesh(1, None, face, Color32::BLACK, area, Color32::WHITE);
        assert_eq!(m.parts.len(), 6);
        // the tinted panel's faces go to part 4 in its colour, the other one stays in part 0
        assert!(m.parts[4].1 > 0 && m.parts[0].1 > 0);
        let v4 = &m.verts[m.parts[4].0 as usize];
        assert_eq!(v4.c, f3(Color32::from_rgb(200, 10, 10)));
        // engraving: tint × 0.5
        let v2 = &m.verts[m.parts[2].0 as usize];
        assert_eq!(v2.c, f3(Color32::from_rgb(100, 5, 5)));
        // clear panel: faces and edges without grain, none of its edges with the wood
        assert_eq!((m.parts[5].1, m.parts[1].1), (6 * 2 + 4 * 6, 2 * 4 * 6));
        assert_eq!(m.verts[m.parts[5].0 as usize].c, f3(Color32::from_rgb(100, 200, 200)));
        assert_eq!(gpu_styles(None).len(), 6);
    }

    #[test]
    fn marks_go_to_the_side_they_end_up_on() {
        let side = |pts: Value, n: f64| {
            // two plates, so that the box has a middle between them
            let ps = json!([{ "pts": pts, "marks": [[{ "x": 1, "y": 1 }, { "x": 3, "y": 1 }, { "x": 3, "y": 3 }]], "at": { "o": [0, 0, 20], "u": [1, 0, 0], "v": [0, n, 0], "n": [0, 0, 1] } },
                { "pts": pts, "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, n, 0], "n": [0, 0, 1] } }]);
            let sc = Scene3::new(&ps, 2.0, 0.0);
            let f: Vec<&Face> = sc.faces.iter().filter(|f| !f.marks.is_empty()).collect();
            assert_eq!(f.len(), 1);
            (f[0].marks[0][0][0], f[0].marks[0][0][2])
        };
        let even = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }]);
        let odd = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }]);
        assert_eq!(side(even.clone(), 1.0), (1.0, 22.0));
        // drawn from the inside: turned over, mirrored, still on top
        assert_eq!(side(even, -1.0), (9.0, 22.0));
        assert_eq!(side(odd, -1.0), (1.0, 20.0));
    }

    /// clicking picks the front-most plate; the floor lies under the box and is hidden from below
    #[test]
    fn pick_finds_the_front_plate_and_the_floor_sits_below() {
        let sq = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }]);
        let ps = json!([{ "name": "bottom", "pts": sq, "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] } },
            { "name": "top", "pts": sq, "at": { "o": [0, 0, 10], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] } }]);
        let sc = Scene3::new(&ps, 1.0, 0.0);
        assert_eq!(sc.panel_info(1), Some(&("top".to_string(), 10.0, 10.0)));
        // straight from above: the top plate covers the bottom one
        let cam = Cam { yaw: 0.0, elev: std::f64::consts::FRAC_PI_2, zoom: 1.0 };
        assert_eq!(sc.pick(cam, 200.0, 200.0, [100.0, 100.0]), Some(1));
        assert_eq!(sc.pick(cam, 200.0, 200.0, [2.0, 2.0]), None);
        // from the side and a bit above: floor lines exist and lie lower on screen than the box centre
        let side = Cam::default();
        let (grid, shade) = sc.ground(side, 200.0, 200.0);
        assert!(!grid.is_empty() && shade.len() == 7);
        assert!(shade[6].iter().all(|q| q[1] > 100.0));
        assert!(sc.ground(Cam { elev: -0.3, ..side }, 200.0, 200.0).0.is_empty());
    }

    /// another template brings its own starting view, but a view turned by hand stays
    #[test]
    fn the_view_follows_the_template_until_it_is_turned() {
        let (a, b) = (Cam::default(), Cam { yaw: 0.4, elev: -0.55, zoom: 1.0 });
        let mut start = a;
        assert_eq!(follow(a, &mut start, a), a);
        assert_eq!((follow(a, &mut start, b), start), (b, b));
        let own = Cam { yaw: 1.0, ..b };
        assert_eq!((follow(own, &mut start, a), start), (own, a));
    }

    /// a hinged lid swings up around its pin, a sliding lid moves out, fixed plates stay
    #[test]
    fn lids_open_without_moving_the_rest() {
        // lid 0..20 deep, pin ears at the right end around y = 15
        let lid = json!([{ "x": 0, "y": 0 }, { "x": 30, "y": 0 }, { "x": 30, "y": 14 }, { "x": 32, "y": 14 }, { "x": 32, "y": 16 }, { "x": 30, "y": 16 }, { "x": 30, "y": 20 }, { "x": 0, "y": 20 }]);
        let sq = json!([{ "x": 0, "y": 0 }, { "x": 30, "y": 0 }, { "x": 30, "y": 20 }, { "x": 0, "y": 20 }]);
        let flat = |z: f64| json!({ "o": [0, 0, z], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
        let ps = json!([{ "name": "hingeLid", "pts": lid, "at": flat(20.0) }, { "name": "bottom", "pts": sq, "at": flat(0.0) }]);
        let shut = Scene3::new_open(&ps, 2.0, 0.0, &[0.0]);
        let open = Scene3::new_open(&ps, 2.0, 0.0, &[1.0]);
        assert!(shut.movable());
        let top = |sc: &Scene3, panel: usize| sc.faces.iter().filter(|f| f.panel == panel).flat_map(|f| f.pts.iter().flatten()).fold(f64::MIN, |m, q| m.max(q[2]));
        // the front edge (y = 0) rises far above the closed lid; the bottom does not move
        assert!(top(&open, 0) > top(&shut, 0) + 10.0);
        assert_eq!(top(&open, 1), top(&shut, 1));
        // nothing to open in a plain plate
        assert!(!Scene3::new_open(&json!([{ "name": "bottom", "pts": sq, "at": flat(0.0) }]), 2.0, 0.0, &[1.0]).movable());
        let slide = Scene3::new_open(&json!([{ "name": "slideLid", "pts": sq, "at": flat(0.0) }]), 2.0, 0.0, &[1.0]);
        let ymin = slide.faces.iter().flat_map(|f| f.pts.iter().flatten()).fold(f64::MAX, |m, q| m.min(q[1]));
        assert!((ymin + 17.0).abs() < 1e-9);
    }

    /// the pane of a window opens with its lid, whatever kind it is; under a fixed lid nothing opens
    #[test]
    fn the_window_pane_moves_with_its_lid() {
        for (kind, lid) in [("hingetop", "hingeLid"), ("slide", "slideLid"), ("lidbox", "lidOuter"), ("jewel", "hingeLid"), ("closed", "top")] {
            let o: crate::boxgen::BoxOptions = serde_json::from_value(json!({ "w": 160, "d": 120, "h": 90, "t": 3, "finger": 10, "kerf": 0, "lid": kind == "closed", "inner": false, "type": kind, "window": 15 })).unwrap();
            let raw = crate::boxgen::box_panels(&o);
            let ps: Vec<Panel> = serde_json::from_value(serde_json::to_value(&raw).unwrap()).unwrap();
            let (g, n) = groups(&ps, 3.0);
            let find = |n: &str| ps.iter().position(|p| p.name == n).unwrap();
            let (l, w) = (find(lid), find("windowPane"));
            assert_eq!((g[w], g[w].is_some()), (g[l], kind != "closed"), "{kind}");
            // open: the distance between lid and pane stays the same
            let open = build(&ps, 3.0, 0.0, &vec![1.0; n]).0;
            let mid = |f: &[Face], i: usize| { let q: Vec<V3> = f.iter().filter(|f| f.panel == i && !f.edge).flat_map(|f| f.pts[0].iter().copied()).collect(); [0, 1, 2].map(|k| q.iter().map(|v| v[k]).fold(f64::MAX, f64::min) / 2.0 + q.iter().map(|v| v[k]).fold(f64::MIN, f64::max) / 2.0) };
            let shut = build(&ps, 3.0, 0.0, &vec![0.0; n]).0;
            let moved = |i: usize| len(sub(mid(&open, i), mid(&shut, i)));
            assert!(if kind == "closed" { moved(w) < 1e-9 } else { moved(w) > 20.0 && (moved(w) - moved(l)).abs() < 12.0 }, "{kind}: {} {}", moved(w), moved(l));
        }
    }

    /// holes in the bent wall of the cup show up in the straight pieces of the ring
    #[test]
    fn holes_in_a_bent_wall_are_drawn() {
        let o: crate::boxgen::BoxOptions = serde_json::from_value(json!({ "w": 160, "d": 110, "h": 100, "t": 3, "finger": 10, "kerf": 0, "lid": false, "inner": false, "type": "flexcup", "radius": 20, "pattern": "circles", "patternOn": "ends", "patternSize": 10, "patternWeb": 3 })).unwrap();
        let raw = crate::boxgen::box_panels(&o);
        let wall = raw.iter().position(|p| p.name == "flexWall").unwrap();
        let want = raw[wall].holes.as_ref().unwrap().len();
        let sc = Scene3::new(&serde_json::to_value(&raw).unwrap(), 3.0, 0.0);
        let cut: Vec<&Vec<V3>> = sc.faces.iter().filter(|f| f.panel == wall).flat_map(|f| f.pts.iter().skip(1)).collect();
        assert_eq!(cut.len(), want);
        for h in cut {
            // on the left or right side, on its plane, 10 mm wide and high
            assert!(h.iter().all(|q| (q[0] - 1.5).abs() < 1e-6) || h.iter().all(|q| (q[0] - 158.5).abs() < 1e-6));
            for k in [1, 2] {
                let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[k]), b.max(q[k])));
                assert!((b - a - 10.0).abs() < 0.2 && a > 5.0, "{a} {b}");
            }
        }
    }

    /// an open lid stays inside the picture: the view grows with it, softly from the closed state on
    #[test]
    fn the_view_grows_with_what_is_open() {
        let flat = |z: f64| json!({ "o": [0, 0, z], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
        let sq = json!([{ "x": 0, "y": 0 }, { "x": 30, "y": 0 }, { "x": 30, "y": 20 }, { "x": 0, "y": 20 }]);
        let ps = json!([{ "name": "hingeLid", "pts": sq, "at": flat(20.0) }, { "name": "bottom", "pts": sq, "at": flat(0.0) }]);
        let at = |k: f64| Scene3::new_open(&ps, 2.0, 0.0, &[k]);
        let (c0, r0) = at(0.0).view_ball();
        // the first tiny step changes nothing by a jump
        let (c1, r1) = at(1e-6).view_ball();
        assert!((r1 - r0).abs() < 1e-3 && c0.iter().zip(&c1).all(|(a, b)| (a - b).abs() < 1e-3));
        let open = at(1.0);
        let (c, r) = open.view_ball();
        assert!(r > r0);
        // every point lies in the ball around the middle (t = tolerance of the plate thickness)
        for q in open.faces.iter().flat_map(|f| f.pts.iter().flatten()) {
            assert!(len(sub(*q, c)) <= r + 2.0 * 3f64.sqrt(), "{q:?}");
        }
    }

    /// every cabinet drawer is its own group (with its dividers); two lid halves of a lift-off lid share one; the rest stays fixed
    #[test]
    fn drawers_and_lids_open_one_by_one() {
        let sq = json!([{ "x": 0, "y": 0 }, { "x": 30, "y": 0 }, { "x": 30, "y": 20 }, { "x": 0, "y": 20 }]);
        let at = json!({ "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
        let names = ["left", "drBottom", "drEnd", "drEnd", "drSide", "drSide", "drDiv", "drDiv", "drDiv", "drPlate", "drBottom", "drEnd", "drEnd", "drSide", "drSide", "drPlate", "lidOuter", "lidInner", "liftRail", "ltBottom", "ltEnd", "ltEnd", "ltSide", "ltSide", "ltDiv", "ltBottom", "ltEnd", "ltEnd", "ltSide", "ltSide"];
        let ps = Value::Array(names.iter().map(|n| json!({ "name": n, "pts": sq, "at": at })).collect());
        let sc = Scene3::new_open(&ps, 2.0, 0.0, &[0.0, 1.0, 0.0]);
        assert_eq!(sc.groups(), 5);
        let g: Vec<Option<usize>> = (0..names.len()).map(|i| sc.group_of(i)).collect();
        assert_eq!(g[0], None);
        // the dividers of the first drawer go with it
        assert!(g[1..10].iter().all(|x| *x == Some(0)));
        assert!(g[10..16].iter().all(|x| *x == Some(1)));
        assert_eq!((g[16], g[17]), (Some(2), Some(2)));
        // two lift-out trays: each for itself, their supports stay where they are
        assert_eq!(g[18], None);
        assert!(g[19..25].iter().all(|x| *x == Some(3)) && g[25..30].iter().all(|x| *x == Some(4)));
        // only the second drawer moved out (towards -y)
        let ymin = |panel: usize| sc.faces.iter().filter(|f| f.panel == panel).flat_map(|f| f.pts.iter().flatten()).fold(f64::MAX, |m, q| m.min(q[1]));
        assert!(ymin(1) > -1e-9);
        assert!(ymin(7) > -1e-9);
        assert!(ymin(10) < -1.0);
    }

    /// a click picks the plate nearest to the eye at that point, not the one whose middle is nearest:
    /// a long floor reaching far forward must not win over a small upright plate standing on it
    #[test]
    fn pick_takes_the_nearest_plate_under_the_mouse() {
        let floor = json!([{ "x": 0, "y": -200 }, { "x": 40, "y": -200 }, { "x": 40, "y": 40 }, { "x": 0, "y": 40 }]);
        let wall = json!([{ "x": 0, "y": 0 }, { "x": 40, "y": 0 }, { "x": 40, "y": 30 }, { "x": 0, "y": 30 }]);
        let ps = json!([
            { "name": "bottom", "pts": floor, "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] } },
            { "name": "front", "pts": wall, "at": { "o": [0, 20, 0], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, 1, 0] } }
        ]);
        let sc = Scene3::new(&ps, 2.0, 0.0);
        let cam = Cam::default();
        let to = sc.viewer(cam.yaw, cam.elev, cam.zoom, 800.0, 600.0);
        // middle of the upright plate's front face
        let at = to([20.0, 20.0, 15.0]);
        assert_eq!(sc.pick(cam, 800.0, 600.0, at), Some(1));
    }

    #[test]
    fn wood_colours_like_css_hsl() {
        // hsl(30, 48%, 72%) und hsl(30, 40%, 22%)
        assert_eq!(fill_of(false, 1.0), Color32::from_rgb(218, 184, 149));
        assert_eq!(fill_of(true, 0.0), Color32::from_rgb(79, 56, 34));
    }
}
