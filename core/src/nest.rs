//! VERSCHACHTELN – Zwilling der Platzsuche in `src/editor/nest.ts`: Hindernisse und verbrauchte Fläche ins Raster
//! eintragen (auch dicker machen), jedes Teil – größtes zuerst – an die unterste, dann linkeste freie Stelle setzen
//! (mit der letzten Fundstelle je Maske, wie im Fenster), die beste Drehung wählen und am Ende mittig schieben, wenn
//! nichts aneckt. Die Raster der Teile zeichnet das Fenster auf seinem Canvas und schickt sie mit (nestRust.ts).
//!
//! Nur Vergleich; benutzt wird, was das Fenster gefunden hat. Fälle: `tests/fixtures/nest-cases.json.gz`.

use crate::jsmath::js_round;
use serde::Deserialize;
#[cfg(test)]
use serde_json::json;
use serde_json::Value;

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct MaskData {
    pub cols: i64,
    pub rows: i64,
    pub runs: Vec<Vec<(i64, i64)>>,
}

#[derive(Deserialize)]
pub struct Obstacle {
    pub mask: usize,
    pub x: i64,
    pub y: i64,
}

#[derive(Deserialize)]
pub struct Area {
    pub cells: Vec<(usize, usize)>,
    pub grow: f64,
}

#[derive(Deserialize)]
pub struct UnitMask {
    pub a: f64,
    pub mask: usize,
    pub ox: f64,
    pub oy: f64,
}

#[derive(Deserialize)]
pub struct Unit {
    pub size: f64,
    pub masks: Vec<UnitMask>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    /// die Formen, die verschachtelt werden (je Satz eine Liste) – daraus bildet Rust die Teile wie buildUnits
    #[serde(default)]
    pub sets: Vec<Vec<Value>>,
    pub cols: i64,
    pub rows: i64,
    pub lo: i64,
    pub hi_x: i64,
    pub hi_y: i64,
    pub cell: f64,
    pub tr: bool,
    pub mx: bool,
    pub my: bool,
    pub cx: bool,
    pub cy: bool,
    pub masks: Vec<MaskData>,
    pub obstacles: Vec<Obstacle>,
    pub stock: Option<Area>,
    pub outline: Option<Area>,
    pub units: Vec<Unit>,
}

/// letzte Fundstelle einer Maske: das Bett wird nur voller, davor kann nichts mehr frei sein
#[derive(Clone, Copy, Default)]
struct Hint {
    x: i64,
    y: i64,
    none: bool,
}

/// Belegtes Bett: je Zeile Summen (schnelle Prüfung) und „letzte belegte Zelle“ (schnell weiterspringen)
struct Bed {
    cols: i64,
    rows: i64,
    occ: Vec<u8>,
    pre: Vec<Vec<i32>>,
    last: Vec<Vec<i32>>,
}

impl Bed {
    fn new(cols: i64, rows: i64) -> Bed {
        let (c, r) = (cols.max(0) as usize, rows.max(0) as usize);
        Bed { cols, rows, occ: vec![0; c * r], pre: vec![vec![0; c + 1]; r], last: vec![vec![-1; c]; r] }
    }
    fn rebuild_all(&mut self) {
        for r in 0..self.rows {
            self.rebuild(r);
        }
    }
    fn rebuild(&mut self, r: i64) {
        let (cols, base) = (self.cols as usize, (r * self.cols) as usize);
        let mut last_on = -1;
        for c in 0..cols {
            let on = self.occ[base + c] as i32;
            self.pre[r as usize][c + 1] = self.pre[r as usize][c] + on;
            if on != 0 {
                last_on = c as i32;
            }
            self.last[r as usize][c] = last_on;
        }
    }
    fn mark(&mut self, m: &MaskData, x: i64, y: i64) {
        for r in 0..m.rows {
            let row = y + r;
            let runs = &m.runs[r as usize];
            if row < 0 || row >= self.rows || runs.is_empty() {
                continue;
            }
            for &(a, b) in runs {
                let mut c = (x + a).max(0);
                while c <= (x + b).min(self.cols - 1) {
                    self.occ[(row * self.cols + c) as usize] = 1;
                    c += 1;
                }
            }
            self.rebuild(row);
        }
    }
    fn hits(&self, m: &MaskData, x: i64, y: i64) -> bool {
        for r in 0..m.rows {
            let row = y + r;
            let runs = &m.runs[r as usize];
            if row < 0 || row >= self.rows {
                if !runs.is_empty() {
                    return true;
                }
                continue;
            }
            for &(a, b) in runs {
                if x + a < 0 || x + b >= self.cols {
                    return true;
                }
                let pre = &self.pre[row as usize];
                if pre[(x + b + 1) as usize] - pre[(x + a) as usize] > 0 {
                    return true;
                }
            }
        }
        false
    }
    /// unterste, dann linkeste freie Stelle im Bereich lo … hi. Höher als `top` (Oberkante der besten Stelle bisher)
    /// lohnt nicht: dann hört die Suche auf, und die nächste macht dort weiter
    fn find(&self, m: &MaskData, h: &mut Hint, lo: i64, hi_x: i64, hi_y: i64, top: i64) -> Option<(i64, i64)> {
        if h.none {
            return None;
        }
        let mut y = lo.max(h.y);
        // Zeile der Maske, an der es zuletzt klemmte: sie zuerst prüfen. Jeder Sprung überspringt nur Stellen, an denen
        // genau dieser Lauf weiter auf Belegtem läge – die Reihenfolge der Zeilen ändert die Fundstelle deshalb nicht
        let mut stuck = 0;
        while y + m.rows <= hi_y {
            if y + m.rows > top {
                if y > h.y {
                    (h.x, h.y) = (lo, y);
                }
                return None;
            }
            let mut x = if y == h.y { lo.max(h.x) } else { lo };
            while x + m.cols <= hi_x {
                let mut jump = -1i64;
                let mut k = 0;
                while k < m.rows && jump < 0 {
                    // erst die Zeile von eben, dann alle der Reihe nach
                    let r = if k == 0 { stuck } else if k <= stuck { k - 1 } else { k };
                    let (pre, last) = (&self.pre[(y + r) as usize], &self.last[(y + r) as usize]);
                    for &(a, b) in &m.runs[r as usize] {
                        if pre[(x + b + 1) as usize] - pre[(x + a) as usize] > 0 {
                            jump = last[(x + b) as usize] as i64 - a + 1;
                            stuck = r;
                            break;
                        }
                    }
                    k += 1;
                }
                if jump < 0 {
                    h.x = x;
                    h.y = y;
                    return Some((x, y));
                }
                x = jump;
            }
            y += 1;
        }
        h.none = true;
        None
    }
}

/// Maske um r Zellen dicker machen (quadratisch, getrennt nach Zeilen und Spalten)
fn dilate(m: &[u8], cols: usize, rows: usize, r: f64) -> Vec<u8> {
    let mut tmp = vec![0u8; m.len()];
    let mut out = vec![0u8; m.len()];
    let near = |d: f64| d <= r;
    for y in 0..rows {
        let mut last: Option<usize> = None;
        for x in 0..cols {
            if m[y * cols + x] != 0 {
                last = Some(x);
            }
            if last.is_some_and(|l| near((x - l) as f64)) {
                tmp[y * cols + x] = 1;
            }
        }
        let mut last: Option<usize> = None;
        for x in (0..cols).rev() {
            if m[y * cols + x] != 0 {
                last = Some(x);
            }
            if last.is_some_and(|l| near((l - x) as f64)) {
                tmp[y * cols + x] = 1;
            }
        }
    }
    for x in 0..cols {
        let mut last: Option<usize> = None;
        for y in 0..rows {
            if tmp[y * cols + x] != 0 {
                last = Some(y);
            }
            if last.is_some_and(|l| near((y - l) as f64)) {
                out[y * cols + x] = 1;
            }
        }
        let mut last: Option<usize> = None;
        for y in (0..rows).rev() {
            if tmp[y * cols + x] != 0 {
                last = Some(y);
            }
            if last.is_some_and(|l| near((l - y) as f64)) {
                out[y * cols + x] = 1;
            }
        }
    }
    out
}

// ---------------- Teile bilden (buildUnits) ----------------

const ROTATABLE: [&str; 5] = ["polyline", "circle", "arc", "line", "rect"];

fn closed_paths<'a>(members: impl Iterator<Item = &'a Value>) -> Vec<Vec<crate::shapes::Pt>> {
    let mut out = Vec::new();
    for s in members {
        for p in crate::shapes::shape_to_paths(s) {
            if p.closed && p.pts.len() >= 3 {
                out.push(p.pts);
            }
        }
    }
    out
}

/// Gruppen bleiben zusammen; ein kleines Teil ganz in einer geschlossenen Kontur eines größeren gehört dazu
pub fn build_units(list: &[Value]) -> Vec<(Vec<Value>, bool)> {
    let refs: Vec<&Value> = list.iter().collect();
    units_at(&refs)
        .into_iter()
        .map(|(m, rot)| (m.into_iter().map(|i| list[i].clone()).collect(), rot))
        .collect()
}
/// wie `build_units`, aber die Stellen in der Liste statt Kopien der Formen (bei großen Zeichnungen viel schneller)
pub fn units_at(list: &[&Value]) -> Vec<(Vec<usize>, bool)> {
    use crate::shapes::{bounds_of, path_area, point_in_path, Bounds};
    let key = |s: &Value| -> Value {
        match s.get("groupId") {
            Some(g) if crate::rules::is_truthy(Some(g)) => g.clone(),
            _ => s.get("id").cloned().unwrap_or(Value::Null),
        }
    };
    let mut keys: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (at, s) in list.iter().enumerate() {
        // Text und Zahl bleiben verschieden: Texte stehen als JSON in Anführungszeichen
        let i = *keys.entry(key(s).to_string()).or_insert(groups.len());
        if i == groups.len() {
            groups.push(Vec::new());
        }
        groups[i].push(at);
    }
    let mut units: Vec<(Vec<usize>, Bounds, f64)> = Vec::new();
    for members in groups {
        if let Some(b) = bounds_of(members.iter().map(|&i| list[i])) {
            let area = (b.max_x - b.min_x) * (b.max_y - b.min_y);
            units.push((members, b, area));
        }
    }
    units.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    let inside = |a: &Bounds, b: &Bounds| a.min_x >= b.min_x && a.max_x <= b.max_x && a.min_y >= b.min_y && a.max_y <= b.max_y;
    let mut merged = vec![false; units.len()];
    for i in 0..units.len() {
        let probe = crate::shapes::shape_to_paths(list[units[i].0[0]])
            .first()
            .and_then(|p| p.pts.first().map(|q| (q.x, q.y)))
            .unwrap_or((units[i].1.min_x, units[i].1.min_y));
        for j in i + 1..units.len() {
            let (ua, ub) = (units[i].2, units[i].1);
            let (va, vb) = (units[j].2, units[j].1);
            if merged[j] || ua >= va * 0.999 || !inside(&ub, &vb) {
                continue;
            }
            let closed = closed_paths(units[j].0.iter().map(|&i| list[i]));
            let max_area = closed.iter().fold(0.0, |m: f64, pts| crate::gcodesim::mx(m, path_area(pts).abs()));
            if max_area <= 0.0 {
                continue;
            }
            if closed.iter().any(|pts| point_in_path(probe.0, probe.1, pts)) {
                let add = units[i].0.clone();
                units[j].0.extend(add);
                merged[i] = true;
                break;
            }
        }
    }
    units
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !merged[*i])
        .map(|(_, (members, _, _))| {
            let rot = members.iter().all(|&i| list[i].get("type").and_then(|t| t.as_str()).is_some_and(|t| ROTATABLE.contains(&t)));
            (members, rot)
        })
        .collect()
}

/// Ein gelegtes (oder nicht gelegtes) Teil: Stelle in Zellen, Drehung und Verschiebung in Welt-Pixeln
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub a: f64,
    pub x: i64,
    pub y: i64,
    pub dx: f64,
    pub dy: f64,
}
/// Block am Ende mittig schieben: Zellen, und die Verschiebung, wenn er dabei nirgends aneckt
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Centre {
    pub sx: i64,
    pub sy: i64,
    pub by: Option<(f64, f64)>,
}

/// Antwort als JSON, wie sie das alte Fenster bekam (für den Vergleich in den Tests)
#[cfg(test)]
pub fn run(job: &Job) -> Value {
    let masks: Vec<&MaskData> = job.masks.iter().collect();
    let (placed, centre) = place(job, &masks, &mut |_| true);
    let placed: Vec<Value> = placed
        .iter()
        .map(|(ui, s)| match s {
            None => json!({ "unit": ui, "placed": false }),
            Some(s) => json!({ "unit": ui, "placed": true, "a": s.a, "x": s.x, "y": s.y, "dx": s.dx, "dy": s.dy }),
        })
        .collect();
    let centre = match centre {
        None => Value::Null,
        Some(Centre { sx, sy, by: None }) => json!({ "sx": sx, "sy": sy, "moved": false }),
        Some(Centre { sx, sy, by: Some((dx, dy)) }) => json!({ "sx": sx, "sy": sy, "moved": true, "dx": dx, "dy": dy }),
    };
    let units: Vec<Value> = job
        .sets
        .iter()
        .flat_map(|set| build_units(set))
        .map(|(members, rot)| json!({ "ids": members.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(), "canRotate": rot }))
        .collect();
    json!({ "placed": placed, "centre": centre, "units": units })
}

/// Plätze suchen; `masks` statt der Masken im Auftrag. `step` wird nach jedem Teil gefragt (true = es liegt),
/// false als Antwort bricht ab.
pub fn place(job: &Job, masks: &[&MaskData], step: &mut dyn FnMut(bool) -> bool) -> (Vec<(usize, Option<Spot>)>, Option<Centre>) {
    let mut grid = Bed::new(job.cols, job.rows);
    let mut obst = Bed::new(job.cols, job.rows);
    let n = grid.occ.len();
    // Hindernisse: auf beiden Nachbarzellen eintragen (lieber etwas zu viel Abstand)
    for o in &job.obstacles {
        let Some(&m) = masks.get(o.mask) else { continue };
        for (ax, ay) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            grid.mark(m, o.x + ax, o.y + ay);
            obst.mark(m, o.x + ax, o.y + ay);
        }
    }
    // verbrauchte Fläche, dann außerhalb der eigenen Kontur
    for area in [&job.stock, &job.outline].into_iter().flatten() {
        let mut used = vec![0u8; n];
        for &(a, len) in &area.cells {
            for i in a..(a + len).min(n) {
                used[i] = 1;
            }
        }
        if area.grow > 0.0 {
            used = dilate(&used, job.cols as usize, job.rows as usize, area.grow);
        }
        for i in 0..n {
            if used[i] != 0 {
                grid.occ[i] = 1;
                obst.occ[i] = 1;
            }
        }
        grid.rebuild_all();
        obst.rebuild_all();
    }

    let back = |dx: f64, dy: f64| {
        let (x, y) = if job.tr { (dy, dx) } else { (dx, dy) };
        (if job.mx { -x } else { x }, if job.my { -y } else { y })
    };
    let mut hints = vec![Hint::default(); masks.len()];
    // größte Teile zuerst (stabil sortiert wie im Fenster)
    let mut order: Vec<usize> = (0..job.units.len()).collect();
    order.sort_by(|&a, &b| job.units[b].size.partial_cmp(&job.units[a].size).unwrap_or(std::cmp::Ordering::Equal));
    let mut placed = Vec::new();
    let mut done: Vec<(usize, i64, i64)> = Vec::new();
    for &ui in &order {
        let u = &job.units[ui];
        let mut best: Option<(usize, i64, i64)> = None; // Index in u.masks, x, y
        for (k, um) in u.masks.iter().enumerate() {
            let Some(&m) = masks.get(um.mask) else { continue };
            let most = best.map_or(i64::MAX, |(bk, _, by)| by + masks[u.masks[bk].mask].rows);
            let Some((x, y)) = grid.find(m, &mut hints[um.mask], job.lo, job.hi_x, job.hi_y, most) else { continue };
            let top = y + m.rows;
            let better = match best {
                None => true,
                Some((bk, bx, by)) => {
                    let bm = masks[u.masks[bk].mask];
                    let best_top = by + bm.rows;
                    top < best_top || (top == best_top && x + m.cols < bx + bm.cols)
                }
            };
            if better {
                best = Some((k, x, y));
            }
        }
        let Some((k, x, y)) = best else {
            placed.push((ui, None));
            if !step(false) {
                break;
            }
            continue;
        };
        let um = &u.masks[k];
        let m = masks[um.mask];
        let (dx, dy) = back(x as f64 * job.cell - um.ox, y as f64 * job.cell - um.oy);
        placed.push((ui, Some(Spot { a: um.a, x, y, dx, dy })));
        grid.mark(m, x, y);
        done.push((um.mask, x, y));
        if !step(true) {
            break;
        }
    }

    // mittig schieben – nur, wenn der Block dabei nirgends aneckt
    let mut centre = None;
    if !done.is_empty() && (job.cx || job.cy) {
        let (mut x0, mut x1, mut y0, mut y1) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
        for &(mi, x, y) in &done {
            let m = masks[mi];
            x0 = x0.min(x);
            x1 = x1.max(x + m.cols);
            y0 = y0.min(y);
            y1 = y1.max(y + m.rows);
        }
        let sx = if job.cx { js_round((job.lo + job.hi_x - x0 - x1) as f64 / 2.0) as i64 } else { 0 };
        let sy = if job.cy { js_round((job.lo + job.hi_y - y0 - y1) as f64 / 2.0) as i64 } else { 0 };
        let free = (sx != 0 || sy != 0) && !done.iter().any(|&(mi, x, y)| obst.hits(masks[mi], x + sx, y + sy));
        centre = Some(Centre { sx, sy, by: free.then(|| back(sx as f64 * job.cell, sy as f64 * job.cell)) });
    }
    (placed, centre)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Job,
        want: Value,
    }

    #[test]
    fn same_nest_placement_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/nest-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 20, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&run(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
