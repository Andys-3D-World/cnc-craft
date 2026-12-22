//! PARTS THAT LIE CLOSE TOGETHER: two calculations for a nested layout.
//!
//! `strips`  holding strips that join neighbouring parts to each other and to the rest of the sheet. Ordinary tabs of
//!           a part can be cut through by the cut around its neighbour; here the tabs of two neighbours face each
//!           other, so a solid strip stays between them. Answer: where along each outline the tabs go (0…1).
//! `snug`    push nested parts together until they are exactly `gap` apart, so that neighbours share one cut
//!           (gap = width of the cut; the laser cuts on the line, so there the parts touch).
//!
//! Everything in world pixels (PX per mm), as the shapes are; sizes in the job are millimetres.

use crate::shapes::{self, shape_to_paths};
use serde_json::{json, Value};

pub const PX: f64 = 2.0;
type P = [f64; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P, b: P, f: f64) -> P {
    [a[0] + b[0] * f, a[1] + b[1] * f]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}
fn area(pts: &[P]) -> f64 {
    let n = pts.len();
    (0..n).map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1]).sum::<f64>() / 2.0
}
fn inside(p: P, poly: &[P]) -> bool {
    let n = poly.len();
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}
fn bbox(pts: &[P]) -> [f64; 4] {
    pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    })
}
fn numf(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).unwrap_or(d)
}

/// Outline tabs hang on, as in tabs.ts: circles and closed polylines
fn outline(s: &Value) -> Option<Vec<P>> {
    let pts: Vec<P> = match s.get("type").and_then(|t| t.as_str()) {
        Some("circle") => {
            let r = shapes::num(s, "w").abs();
            crate::jsmath::with_window(|| shapes::make_ellipse_points(shapes::num(s, "x"), shapes::num(s, "y"), r, r)).iter().map(|q| [q.x, q.y]).collect()
        }
        Some("polyline") if shapes::truthy(s.get("closed")) => {
            s.get("points")?.as_array()?.iter().map(|q| [shapes::num(q, "x"), shapes::num(q, "y")]).collect()
        }
        _ => return None,
    };
    (pts.len() >= 3 && pts.iter().all(|p| p[0].is_finite() && p[1].is_finite())).then_some(pts)
}

// ---------------------------------------------------------------- holding strips

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    /// cut outside: this is the edge of a part
    Outer,
    /// cut inside: a hole, its slug falls out
    Hole,
    /// anything else that is cut or engraved: strips keep clear of it
    Other,
}

struct Contour {
    shape: usize,
    role: Role,
    pts: Vec<P>,
    cum: Vec<f64>,
    bx: [f64; 4],
    /// node of the part this edge belongs to; None = the sheet
    node: Option<usize>,
}

impl Contour {
    fn total(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }
    fn at(&self, s: f64) -> P {
        let l = self.total();
        let s = s.rem_euclid(l);
        let i = self.cum.partition_point(|&c| c <= s).clamp(1, self.pts.len());
        let (a, b) = (self.pts[i - 1], self.pts[i % self.pts.len()]);
        add(a, sub(b, a), (s - self.cum[i - 1]) / (self.cum[i] - self.cum[i - 1]).max(1e-12))
    }
    fn seg(&self, i: usize) -> (P, P) {
        (self.pts[i], self.pts[(i + 1) % self.pts.len()])
    }
    /// distance along the closed outline
    fn apart(&self, a: f64, b: f64) -> f64 {
        let l = self.total();
        let d = (a - b).rem_euclid(l);
        d.min(l - d)
    }
}

/// One possible strip: a tab at `s` on contour `a`, facing a tab on contour `b` (None = the rest of the sheet)
#[derive(Clone, Debug)]
struct Cand {
    a: usize,
    s: f64,
    b: Option<(usize, f64)>,
    /// nodes joined (parts; `n` = the sheet)
    na: usize,
    nb: usize,
    cost: f64,
}

/// First thing a ray meets: (distance, contour, station on it)
fn cast(cs: &[Contour], from: P, dir: P, skip_local: Option<(usize, f64, f64)>) -> Option<(f64, usize, f64)> {
    let mut best: Option<(f64, usize, f64)> = None;
    for (ci, c) in cs.iter().enumerate() {
        // quick: does the ray meet the box at all?
        let (mut t0, mut t1) = (0.0f64, best.map_or(f64::INFINITY, |b| b.0));
        for k in 0..2 {
            let (lo, hi) = (c.bx[k], c.bx[k + 2]);
            if dir[k].abs() < 1e-12 {
                if from[k] < lo - 1e-9 || from[k] > hi + 1e-9 {
                    t1 = -1.0;
                }
            } else {
                let (mut x, mut y) = ((lo - from[k]) / dir[k], (hi - from[k]) / dir[k]);
                if x > y {
                    std::mem::swap(&mut x, &mut y);
                }
                t0 = t0.max(x - 1e-9);
                t1 = t1.min(y + 1e-9);
            }
        }
        if t1 < t0 {
            continue;
        }
        for i in 0..c.pts.len() {
            let (a, b) = c.seg(i);
            let e = sub(b, a);
            let det = e[0] * dir[1] - e[1] * dir[0];
            if det.abs() < 1e-12 {
                continue;
            }
            let r = sub(a, from);
            let t = (e[0] * r[1] - e[1] * r[0]) / det;
            let u = (dir[0] * r[1] - dir[1] * r[0]) / det;
            if t < 1e-6 || !(-1e-9..=1.0 + 1e-9).contains(&u) || best.is_some_and(|b| t >= b.0) {
                continue;
            }
            let s = c.cum[i] + (c.cum[i + 1] - c.cum[i]) * u.clamp(0.0, 1.0);
            if skip_local.is_some_and(|(k, at, w)| k == ci && c.apart(s, at) <= w) {
                continue;
            }
            best = Some((t, ci, s));
        }
    }
    best
}

/// Does a segment touch the corridor: from `o` along `n` between u0 and u1, half as wide as `w`?
fn in_corridor(o: P, n: P, u0: f64, u1: f64, w: f64, a: P, b: P) -> bool {
    if u1 <= u0 {
        return false;
    }
    let t = [-n[1], n[0]];
    let loc = |p: P| {
        let r = sub(p, o);
        [dot(r, n), dot(r, t)]
    };
    let (p, q) = (loc(a), loc(b));
    let d = sub(q, p);
    let (mut s0, mut s1) = (0.0f64, 1.0f64);
    for (k, lo, hi) in [(0, u0, u1), (1, -w, w)] {
        if d[k].abs() < 1e-12 {
            if p[k] < lo || p[k] > hi {
                return false;
            }
        } else {
            let (mut x, mut y) = ((lo - p[k]) / d[k], (hi - p[k]) / d[k]);
            if x > y {
                std::mem::swap(&mut x, &mut y);
            }
            s0 = s0.max(x);
            s1 = s1.min(y);
        }
    }
    s0 < s1
}

struct Opts {
    /// width of a strip, of the cut, how much sheet has to stay beyond the cut (all in pixels)
    strip: f64,
    cut: f64,
    rim: f64,
    /// sheet: left, top, right, bottom
    sheet: [f64; 4],
}

/// The strip that starts at station `s` of contour `a`, if there can be one. Err(true) = too close: the cut around
/// the part would go into its neighbour
fn strip_at(cs: &[Contour], a: usize, s: f64, frame: usize, o: &Opts) -> Result<Cand, bool> {
    let c = &cs[a];
    let na = c.node.ok_or(false)?;
    let half = o.strip / 2.0;
    let (p0, p1, p) = (c.at(s - half), c.at(s + half), c.at(s));
    let chord = sub(p1, p0);
    // straight enough where the tab sits (a corner is not)
    if len(chord) < o.strip * 0.8 {
        return Err(false);
    }
    let t = [chord[0] / len(chord), chord[1] / len(chord)];
    let sign = if area(&c.pts) > 0.0 { 1.0 } else { -1.0 };
    let n = [t[1] * sign, -t[0] * sign]; // away from the part
    for q in [p0, p1, c.at(s - half / 2.0), c.at(s + half / 2.0)] {
        if dot(sub(q, p), n).abs() > 0.3 * o.strip {
            return Err(false);
        }
    }
    let local = o.strip / 2.0 + o.cut + PX;
    let eps = 0.02 * PX;
    // from just inside the own edge: a neighbour may touch it (laser)
    let hit = |q: P| cast(cs, add(q, n, -eps), n, Some((a, s, half + 0.5 * PX))).map(|(t, b, sb)| (t - eps, b, sb));
    let (mid, left, right) = (hit(p), hit(p0), hit(p1));
    let (end, partner) = match mid {
        Some((d, b, sb)) => {
            if b == a {
                return Err(false);
            }
            let same = |h: Option<(f64, usize, f64)>| h.is_some_and(|(e, k, _)| k == b && (e - d).abs() <= 0.6 * o.strip);
            if cs[b].role == Role::Other || !same(left) || !same(right) {
                return Err(false);
            }
            if d < o.cut - 0.1 * PX {
                return Err(true);
            }
            (d, Some((b, sb)))
        }
        None => {
            if left.is_some() || right.is_some() {
                return Err(false);
            }
            // the rest of the sheet: enough of it has to be left beyond the cut
            let e = (0..2)
                .filter(|&k| n[k].abs() > 1e-9)
                .map(|k| (if n[k] > 0.0 { o.sheet[k + 2] } else { o.sheet[k] } - p[k]) / n[k])
                .fold(f64::INFINITY, f64::min);
            if !(e >= o.cut + o.rim) {
                return Err(false);
            }
            (o.cut + o.rim, None)
        }
    };
    // nothing else may cut through the strip
    let w = half + o.cut;
    for (k, c2) in cs.iter().enumerate() {
        if partner.is_some_and(|b| b.0 == k) {
            continue;
        }
        for i in 0..c2.pts.len() {
            let (x, y) = c2.seg(i);
            if !in_corridor(p, n, eps, end - eps, w, x, y) {
                continue;
            }
            // the part's own edge right next to the strip
            if k == a && (c2.apart(c2.cum[i], s) <= local || c2.apart(c2.cum[i + 1], s) <= local || (c2.cum[i] <= s && s <= c2.cum[i + 1])) {
                continue;
            }
            return Err(false);
        }
    }
    let nb = partner.map_or(frame, |(b, _)| cs[b].node.unwrap_or(frame));
    if nb == na {
        return Err(false);
    }
    let cost = match partner {
        Some(_) => end / PX,
        // a strip to the sheet needs a tab on one side only
        None => o.cut / PX * 0.5,
    };
    Ok(Cand { a, s, b: partner, na, nb, cost })
}

/// job: { shapes, roles: ["outer"|"hole"|"other"|"none"|"auto", …], strip, cut, count, sheet: [x, y, w, h] } (mm).
/// "auto" (laser): outside or hole by how deep the outline lies in the others
pub fn strips(job: &Value) -> Result<Value, String> {
    let list = job.get("shapes").and_then(|v| v.as_array()).ok_or("no shapes")?;
    let roles = job.get("roles").and_then(|v| v.as_array()).ok_or("no roles")?;
    let strip = numf(job, "strip", 5.0).clamp(0.2, 50.0) * PX;
    let cut = numf(job, "cut", 0.2).clamp(0.0, 50.0) * PX;
    let count = numf(job, "count", 2.0).clamp(1.0, 12.0).round() as usize;
    let sheet: Vec<f64> = job.get("sheet").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
    let sheet = match sheet[..] {
        [x, y, w, h] => [x * PX, y * PX, (x + w) * PX, (y + h) * PX],
        _ => [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY],
    };
    let o = Opts { strip, cut, rim: 4.0 * PX, sheet };

    let mut cs: Vec<Contour> = vec![];
    for (i, s) in list.iter().enumerate() {
        let role = roles.get(i).and_then(|r| r.as_str()).unwrap_or("none");
        if role == "none" {
            continue;
        }
        let mut push = |pts: Vec<P>, role: Role| {
            // equal neighbours would give a segment without a direction
            let mut clean: Vec<P> = vec![];
            for q in pts {
                if clean.last().is_none_or(|l: &P| len(sub(q, *l)) > 1e-9) {
                    clean.push(q);
                }
            }
            if clean.len() > 1 && len(sub(clean[0], clean[clean.len() - 1])) <= 1e-9 {
                clean.pop();
            }
            if clean.len() < 2 {
                return;
            }
            let mut cum = vec![0.0];
            for k in 0..clean.len() {
                cum.push(cum[k] + len(sub(clean[(k + 1) % clean.len()], clean[k])));
            }
            let bx = bbox(&clean);
            cs.push(Contour { shape: i, role, pts: clean, cum, bx, node: None });
        };
        match (outline(s), role) {
            (Some(p), "outer") => push(p, Role::Outer),
            (Some(p), "hole") => push(p, Role::Hole),
            (Some(p), "auto") => push(p, Role::Outer), // sorted out below
            _ => {
                for p in crate::jsmath::with_window(|| shape_to_paths(s)) {
                    push(p.pts.iter().map(|q| [q.x, q.y]).collect(), Role::Other);
                }
            }
        }
    }
    if cs.len() > 4000 {
        return Err("too many shapes".into());
    }
    // which outline lies in which (by area and one point)
    let areas: Vec<f64> = cs.iter().map(|c| area(&c.pts).abs()).collect();
    let within = |k: usize, j: usize| {
        let (a, b) = (&cs[k].bx, &cs[j].bx);
        j != k && areas[j] > areas[k] && cs[j].role != Role::Other && a[0] >= b[0] - 1e-6 && a[1] >= b[1] - 1e-6 && a[2] <= b[2] + 1e-6 && a[3] <= b[3] + 1e-6 && inside(cs[k].pts[0], &cs[j].pts)
    };
    let holes: Vec<usize> = (0..cs.len())
        .filter(|&k| roles.get(cs[k].shape).and_then(|r| r.as_str()) == Some("auto") && cs[k].role == Role::Outer && (0..cs.len()).filter(|&j| within(k, j)).count() % 2 == 1)
        .collect();
    let parents: Vec<Option<usize>> = (0..cs.len())
        .map(|k| {
            (0..cs.len())
                .filter(|&j| within(k, j) && cs[j].role == Role::Outer && !holes.contains(&j))
                .min_by(|&x, &y| areas[x].total_cmp(&areas[y]))
        })
        .collect();
    for k in holes {
        cs[k].role = Role::Hole;
    }
    let mut parts: Vec<usize> = vec![];
    for k in 0..cs.len() {
        if cs[k].role == Role::Outer {
            cs[k].node = Some(parts.len());
            parts.push(k);
        }
    }
    for k in 0..cs.len() {
        if cs[k].role == Role::Hole {
            cs[k].node = parents[k].and_then(|p| cs[p].node);
        }
    }
    let frame = parts.len();

    // ---- every strip there could be
    let mut cands: Vec<Cand> = vec![];
    let mut close: std::collections::BTreeSet<usize> = Default::default();
    for &a in &parts {
        let c = &cs[a];
        let l = c.total();
        if l < strip * 2.5 {
            continue;
        }
        // the middle of every long side first, then steps along the outline
        let mut at: Vec<(f64, f64)> = (0..c.pts.len())
            .filter(|&i| c.cum[i + 1] - c.cum[i] >= strip)
            .map(|i| ((c.cum[i] + c.cum[i + 1]) / 2.0, -0.5))
            .collect();
        let m = ((l / strip).ceil() as usize * 2).clamp(12, 160);
        at.extend((0..m).map(|k| (l * (k as f64 + 0.5) / m as f64, 0.0)));
        // where a smaller neighbour's side faces this one, its middle is a good place as well: found from its side
        for (s, bonus) in at {
            match strip_at(&cs, a, s, frame, &o) {
                Ok(mut k) => {
                    k.cost += bonus;
                    cands.push(k);
                }
                Err(true) => {
                    close.insert(a);
                }
                Err(false) => {}
            }
        }
    }

    // ---- choose: first join everything, shortest strips first; then more until each part has enough
    let space = strip + 2.0 * cut + 2.0 * PX;
    let mut used: Vec<Vec<f64>> = vec![vec![]; cs.len()];
    let fits = |used: &Vec<Vec<f64>>, k: &Cand| {
        let free = |c: usize, s: f64| used[c].iter().all(|&x| cs[c].apart(x, s) >= space) && cs[c].total() >= space * (used[c].len() + 1) as f64;
        free(k.a, k.s) && k.b.is_none_or(|(b, s)| free(b, s))
    };
    let mut root: Vec<usize> = (0..=frame).collect();
    fn find(r: &mut [usize], mut i: usize) -> usize {
        while r[i] != i {
            r[i] = r[r[i]];
            i = r[i];
        }
        i
    }
    let (mut links, mut to_sheet) = (0usize, 0usize);
    let mut take = |k: &Cand, used: &mut Vec<Vec<f64>>| {
        used[k.a].push(k.s);
        if let Some((b, s)) = k.b {
            used[b].push(s);
        } else {
            to_sheet += 1;
        }
        links += 1;
    };
    cands.sort_by(|x, y| x.cost.total_cmp(&y.cost));
    for k in &cands {
        let (x, y) = (find(&mut root, k.na), find(&mut root, k.nb));
        if x != y && fits(&used, k) {
            take(k, &mut used);
            root[x] = y;
        }
    }
    for &a in &parts {
        let node = cs[a].node.unwrap_or(0);
        while !used[a].is_empty() && used[a].len() < count {
            // as far as possible from the strips the part already has
            let fair = cs[a].total() / count as f64;
            let best = cands
                .iter()
                .filter(|k| (k.na == node && k.a == a) || k.b.is_some_and(|(b, _)| b == a))
                .filter(|k| fits(&used, k))
                .map(|k| {
                    let s = if k.a == a { k.s } else { k.b.map_or(0.0, |b| b.1) };
                    let d = used[a].iter().map(|&x| cs[a].apart(x, s)).fold(f64::INFINITY, f64::min);
                    ((d / fair).min(1.0) - k.cost * 0.004, k)
                })
                .max_by(|x, y| x.0.total_cmp(&y.0));
            match best {
                Some((_, k)) => {
                    let (x, y) = (find(&mut root, k.na), find(&mut root, k.nb));
                    root[x] = y;
                    take(k, &mut used);
                }
                None => break,
            }
        }
    }

    // ---- answer: tabs per shape; parts without a way to the sheet
    let sheet_root = find(&mut root, frame);
    let loose: Vec<usize> = parts.iter().filter(|&&a| used[a].is_empty()).map(|&a| cs[a].shape).collect();
    let island = parts.iter().filter(|&&a| !used[a].is_empty() && find(&mut root, cs[a].node.unwrap_or(0)) != sheet_root).count();
    let mut tabs: std::collections::BTreeMap<usize, Vec<f64>> = Default::default();
    for (k, c) in cs.iter().enumerate() {
        for &s in &used[k] {
            tabs.entry(c.shape).or_default().push((s.rem_euclid(c.total()) / c.total() * 1e6).round() / 1e6);
        }
    }
    let tabs: Vec<Value> = tabs
        .into_iter()
        .map(|(i, mut f)| {
            f.sort_by(|a, b| a.total_cmp(b));
            json!({ "i": i, "pts": f })
        })
        .collect();
    Ok(json!({ "tabs": tabs, "parts": parts.len(), "links": links, "toSheet": to_sheet, "loose": loose, "island": island, "close": close.len() }))
}

// ---------------------------------------------------------------- pushing together

/// How far the point `p` can go along `u` until it is `g` away from the segment a–b
fn reach(p: P, u: P, a: P, b: P, g: f64) -> f64 {
    let mut best = f64::INFINITY;
    let e = sub(b, a);
    let l = len(e);
    if l > 1e-12 {
        let e = [e[0] / l, e[1] / l];
        let n = [-e[1], e[0]];
        let r = sub(p, a);
        let (x, mut y, vx, mut vy) = (dot(r, e), dot(r, n), dot(u, e), dot(u, n));
        if y < 0.0 {
            y = -y;
            vy = -vy;
        }
        if vy < -1e-12 {
            let t = ((g - y) / vy).max(0.0);
            let at = x + vx * t;
            if (0.0..=l).contains(&at) {
                best = best.min(t);
            }
        }
    }
    for c in [a, b] {
        let m = sub(p, c);
        let k = dot(m, u);
        let disc = k * k - (dot(m, m) - g * g);
        if k < 0.0 && disc > 1e-6 {
            best = best.min((-k - disc.sqrt()).max(0.0));
        }
    }
    best
}

struct Unit {
    members: Vec<usize>,
    lines: Vec<Vec<P>>,
    d: P,
}

fn geometry(s: &Value) -> Vec<Vec<P>> {
    let mut out: Vec<Vec<P>> = shape_to_paths(s)
        .iter()
        .filter(|p| p.pts.len() >= 2)
        .map(|p| {
            let mut l: Vec<P> = p.pts.iter().map(|q| [q.x, q.y]).collect();
            if p.closed {
                l.push(l[0]);
            }
            l
        })
        .collect();
    if out.is_empty() {
        if let Some(b) = shapes::shape_bounds(s) {
            out.push(vec![[b.min_x, b.min_y], [b.max_x, b.min_y], [b.max_x, b.max_y], [b.min_x, b.max_y], [b.min_x, b.min_y]]);
        }
    }
    out
}

fn unit_box(u: &Unit) -> [f64; 4] {
    let b = u.lines.iter().map(|l| bbox(l)).fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |x, y| {
        [x[0].min(y[0]), x[1].min(y[1]), x[2].max(y[2]), x[3].max(y[3])]
    });
    [b[0] + u.d[0], b[1] + u.d[1], b[2] + u.d[0], b[3] + u.d[1]]
}

/// job: { shapes (parts that were placed), others (stay where they are), gap, margin, sheet: [x, y, w, h], to: [dx, dy] }.
/// Answer: { moves: [{ i: [shape …], d: [x, y] }] } in pixels
pub fn snug(job: &Value) -> Result<Value, String> {
    let list = job.get("shapes").and_then(|v| v.as_array()).ok_or("no shapes")?;
    let none = vec![];
    let others = job.get("others").and_then(|v| v.as_array()).unwrap_or(&none);
    // never quite zero, so that touching parts still know which side they are on
    let gap = (numf(job, "gap", 0.0).max(0.0) * PX).max(1e-5);
    let margin = numf(job, "margin", 0.0).max(0.0) * PX;
    let nums = |k: &str| -> Vec<f64> { job.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default() };
    let sheet = match nums("sheet")[..] {
        [x, y, w, h] => [x * PX + margin, y * PX + margin, (x + w) * PX - margin, (y + h) * PX - margin],
        _ => return Err("no sheet".into()),
    };
    let to = match nums("to")[..] {
        [x, y] => [if x > 0.0 { 1.0 } else { -1.0 }, if y > 0.0 { 1.0 } else { -1.0 }],
        _ => [-1.0, 1.0],
    };
    let tagged: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut s = s.clone();
            s["__i"] = json!(i);
            s
        })
        .collect();
    let mut units: Vec<Unit> = crate::nest::build_units(&tagged)
        .into_iter()
        .map(|(m, _)| Unit {
            members: m.iter().filter_map(|s| s["__i"].as_u64().map(|i| i as usize)).collect(),
            lines: m.iter().flat_map(geometry).collect(),
            d: [0.0, 0.0],
        })
        .filter(|u| !u.lines.is_empty())
        .collect();
    let fixed: Vec<Unit> = others.iter().map(|s| Unit { members: vec![], lines: geometry(s), d: [0.0, 0.0] }).filter(|u| !u.lines.is_empty()).collect();

    for round in 0..12 {
        let axis = if round % 2 == 0 { 1 } else { 0 };
        let u: P = if axis == 1 { [0.0, to[1]] } else { [to[0], 0.0] };
        let mut order: Vec<usize> = (0..units.len()).collect();
        let front = |k: &Unit| {
            let b = unit_box(k);
            if u[axis] < 0.0 { b[axis] } else { -b[axis + 2] }
        };
        order.sort_by(|&a, &b| front(&units[a]).total_cmp(&front(&units[b])));
        let mut moved = 0.0f64;
        for i in order {
            let b = unit_box(&units[i]);
            let mut far = if u[axis] < 0.0 { b[axis] - sheet[axis] } else { sheet[axis + 2] - b[axis + 2] };
            if !(far > 1e-9) {
                continue;
            }
            for (k, o) in units.iter().chain(&fixed).enumerate() {
                if k == i || !(far > 1e-9) {
                    continue;
                }
                // is it in the way at all?
                let c = unit_box(o);
                let side = 1 - axis;
                let ahead = if u[axis] < 0.0 { c[axis] <= b[axis + 2] + gap && b[axis] - c[axis + 2] <= far + gap } else { c[axis + 2] >= b[axis] - gap && c[axis] - b[axis + 2] <= far + gap };
                if !ahead || c[side] >= b[side + 2] + gap || c[side + 2] <= b[side] - gap {
                    continue;
                }
                let rel = sub(units[i].d, o.d);
                let back = [-u[0], -u[1]];
                for la in &units[i].lines {
                    for lb in &o.lines {
                        for q in la {
                            let q = add(*q, rel, 1.0);
                            for s in lb.windows(2) {
                                far = far.min(reach(q, u, s[0], s[1], gap));
                            }
                        }
                        for q in lb {
                            let q = add(*q, rel, -1.0);
                            for s in la.windows(2) {
                                far = far.min(reach(q, back, s[0], s[1], gap));
                            }
                        }
                    }
                }
            }
            if far > 1e-9 && far.is_finite() {
                units[i].d = add(units[i].d, u, far);
                moved = moved.max(far);
            }
        }
        if round > 1 && moved < 1e-6 {
            break;
        }
    }
    let moves: Vec<Value> = units.iter().filter(|u| u.d != [0.0, 0.0]).map(|u| json!({ "i": u.members, "d": u.d })).collect();
    Ok(json!({ "moves": moves }))
}

pub fn run(a: &Value) -> Result<Value, String> {
    match a.get("op").and_then(|v| v.as_str()) {
        Some("strips") => strips(a),
        Some("snug") => snug(a),
        _ => Err("joinstrips: unknown op".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        let p = |x: f64, y: f64| json!({ "x": x * PX, "y": y * PX });
        json!({ "id": id, "type": "polyline", "closed": true, "x": x * PX, "y": y * PX, "w": w * PX, "h": h * PX, "points": [p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)] })
    }
    fn job(shapes: Vec<Value>, roles: &[&str], cut: f64, count: usize) -> Value {
        strips(&json!({ "shapes": shapes, "roles": roles, "strip": 5.0, "cut": cut, "count": count, "sheet": [0, 0, 400, 300] })).unwrap()
    }
    fn tabs(v: &Value, i: usize) -> Vec<f64> {
        v["tabs"].as_array().unwrap().iter().find(|t| t["i"] == i).map(|t| t["pts"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()).unwrap_or_default()
    }
    /// place along the outline of a rectangle, in mm
    fn spot(x: f64, y: f64, w: f64, h: f64, f: f64) -> P {
        let l = f * 2.0 * (w + h);
        if l <= w {
            [x + l, y]
        } else if l <= w + h {
            [x + w, y + l - w]
        } else if l <= 2.0 * w + h {
            [x + w - (l - w - h), y + h]
        } else {
            [x, y + h - (l - 2.0 * w - h)]
        }
    }

    /// Der Einstieg aus dem Fenster (src-wasm "join_strips") gibt jede Aufgabe genau an ihre Rechnung weiter
    #[test]
    fn run_hands_each_op_to_its_calculation() {
        let shapes = vec![rect("a", 50.0, 50.0, 80.0, 60.0)];
        let s = json!({ "op": "strips", "shapes": shapes, "roles": ["outer"], "strip": 5.0, "cut": 6.0, "count": 2, "sheet": [0, 0, 400, 300] });
        assert_eq!(run(&s).unwrap(), strips(&s).unwrap());
        let n = json!({ "op": "snug", "shapes": shapes, "gap": 1.5, "margin": 5.0, "sheet": [0, 0, 400, 300], "to": [-1, 1] });
        assert_eq!(run(&n).unwrap(), snug(&n).unwrap());
        assert!(run(&n).unwrap()["moves"].is_array());
        for bad in [json!({}), json!({ "op": "nope" }), json!({ "op": 3 })] {
            assert!(run(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_single_part_is_held_by_the_sheet() {
        let v = job(vec![rect("a", 50.0, 50.0, 80.0, 60.0)], &["outer"], 6.0, 2);
        assert_eq!((v["links"].as_u64(), v["toSheet"].as_u64()), (Some(2), Some(2)), "{v}");
        let t = tabs(&v, 0);
        assert_eq!(t.len(), 2);
        // well apart
        assert!((t[1] - t[0]).abs() > 0.3 && (t[1] - t[0]).abs() < 0.7, "{t:?}");
    }

    #[test]
    fn strips_of_neighbours_face_each_other() {
        // three in a row, exactly one cutter apart, the sheet only as big as the row: the middle one has only its neighbours
        let l = vec![rect("a", 2.0, 2.0, 40.0, 30.0), rect("b", 48.0, 2.0, 40.0, 30.0), rect("c", 94.0, 2.0, 40.0, 30.0)];
        let v = strips(&json!({ "shapes": l, "roles": ["outer", "outer", "outer"], "strip": 5.0, "cut": 6.0, "count": 2, "sheet": [0, 0, 136, 34] })).unwrap();
        assert_eq!(v["toSheet"], 0, "{v}");
        assert_eq!(v["island"], 3); // joined to each other, but nothing of the sheet is left around them
        assert_eq!(v["loose"], json!([]));
        let (a, b) = (tabs(&v, 0), tabs(&v, 1));
        // every tab of the left part on its right side has one straight across on the middle part
        for f in &a {
            let p = spot(2.0, 2.0, 40.0, 30.0, *f);
            if (p[0] - 42.0).abs() < 0.01 {
                assert!(b.iter().any(|g| { let q = spot(48.0, 2.0, 40.0, 30.0, *g); (q[0] - 48.0).abs() < 0.01 && (q[1] - p[1]).abs() < 0.01 }), "{v}");
            }
        }
        assert!(b.len() >= 2);
    }

    #[test]
    fn the_inner_part_of_a_tight_block_gets_strips_too() {
        // 3 x 3 block: the middle one has no way to the sheet of its own
        let mut l = vec![];
        for j in 0..3 {
            for i in 0..3 {
                l.push(rect(&format!("r{i}{j}"), 50.0 + i as f64 * 36.0, 50.0 + j as f64 * 36.0, 30.0, 30.0));
            }
        }
        let v = job(l, &["outer"; 9], 6.0, 3);
        assert_eq!((v["loose"].clone(), v["island"].clone(), v["close"].clone()), (json!([]), json!(0), json!(0)), "{v}");
        assert!(tabs(&v, 4).len() >= 3, "{v}");
        assert!((0..9).all(|i| tabs(&v, i).len() >= 2));
    }

    #[test]
    fn too_close_is_said() {
        let v = job(vec![rect("a", 50.0, 50.0, 40.0, 40.0), rect("b", 93.0, 50.0, 40.0, 40.0)], &["outer", "outer"], 6.0, 2);
        assert!(v["close"].as_u64().unwrap() >= 1, "{v}");
    }

    #[test]
    fn a_part_in_the_hole_of_another_hangs_on_its_edge() {
        let l = vec![rect("a", 50.0, 50.0, 120.0, 120.0), rect("h", 60.0, 60.0, 100.0, 100.0), rect("b", 80.0, 80.0, 40.0, 40.0)];
        for roles in [["outer", "hole", "outer"], ["auto", "auto", "auto"]] {
            let v = job(l.clone(), &roles, 3.0, 2);
            assert_eq!(v["parts"], 2, "{v}");
            assert_eq!(v["island"], 0);
            assert!(!tabs(&v, 1).is_empty() && !tabs(&v, 2).is_empty(), "{v}");
        }
    }

    #[test]
    fn touching_parts_of_the_laser_are_joined() {
        let l = vec![rect("a", 50.0, 50.0, 40.0, 30.0), rect("b", 90.00001, 50.0, 40.0, 30.0), rect("c", 130.00002, 50.0, 40.0, 30.0)];
        let v = strips(&json!({ "shapes": l, "roles": ["auto", "auto", "auto"], "strip": 1.0, "cut": 0.05, "count": 4, "sheet": [0, 0, 400, 300] })).unwrap();
        assert_eq!((v["close"].clone(), v["loose"].clone(), v["island"].clone()), (json!(0), json!([]), json!(0)), "{v}");
        let side = |i: usize, x0: f64, x: f64| tabs(&v, i).into_iter().map(|f| spot(x0, 50.0, 40.0, 30.0, f)).filter(|p| (p[0] - x).abs() < 0.01).map(|p| p[1]).collect::<Vec<_>>();
        for y in side(0, 50.0, 90.0) {
            assert!(side(1, 90.0, 90.0).iter().any(|q| (q - y).abs() < 0.01), "{v}");
        }
    }

    #[test]
    fn strips_keep_clear_of_other_cuts() {
        // a cut along the line right below the part: no strip through it
        let cut = json!({ "id": "x", "type": "line", "x": 40.0 * PX, "y": 105.0 * PX, "w": 90.0 * PX, "h": 0.0 });
        let v = job(vec![rect("a", 50.0, 50.0, 60.0, 50.0), cut], &["outer", "other"], 3.0, 4);
        for f in tabs(&v, 0) {
            assert!(spot(50.0, 50.0, 60.0, 50.0, f)[1] < 99.0, "{v}");
        }
        assert!(tabs(&v, 0).len() >= 3);
    }

    #[test]
    fn circles_work_and_tiny_parts_are_named() {
        let c = |x: f64, r: f64| json!({ "id": format!("c{x}"), "type": "circle", "x": x * PX, "y": 100.0 * PX, "w": r * PX });
        let v = job(vec![c(100.0, 20.0), c(146.0, 20.0), c(200.0, 1.5)], &["outer", "outer", "outer"], 6.0, 3);
        assert_eq!(v["loose"], json!([2]));
        assert!(tabs(&v, 0).len() >= 2 && tabs(&v, 1).len() >= 2, "{v}");
    }

    fn snugged(list: &[Value], gap: f64) -> Vec<[f64; 4]> {
        let v = snug(&json!({ "shapes": list, "gap": gap, "margin": 5.0, "sheet": [0, 0, 400, 300], "to": [-1, 1] })).unwrap();
        let mut b: Vec<[f64; 4]> = list
            .iter()
            .map(|s| {
                let p: Vec<P> = s["points"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap() / PX, q["y"].as_f64().unwrap() / PX]).collect();
                bbox(&p)
            })
            .collect();
        for m in v["moves"].as_array().unwrap() {
            for i in m["i"].as_array().unwrap() {
                let i = i.as_u64().unwrap() as usize;
                for k in 0..4 {
                    b[i][k] += m["d"][k % 2].as_f64().unwrap() / PX;
                }
            }
        }
        b
    }

    #[test]
    fn rectangles_end_up_exactly_the_gap_apart() {
        for gap in [0.0, 1.5, 6.0] {
            let l = vec![rect("a", 6.3, 240.0, 60.0, 50.0), rect("b", 76.1, 238.7, 60.0, 50.0), rect("c", 8.0, 170.0, 100.0, 50.0)];
            let b = snugged(&l, gap);
            assert!((b[0][0] - 5.0).abs() < 1e-4 && (b[0][3] - 295.0).abs() < 1e-4, "{b:?}");
            assert!((b[1][0] - b[0][2] - gap).abs() < 1e-4 && (b[1][3] - 295.0).abs() < 1e-4, "{b:?}");
            assert!((b[0][1] - b[2][3] - gap).abs() < 1e-4 && (b[2][0] - 5.0).abs() < 1e-4, "{b:?}");
        }
    }

    #[test]
    fn a_hole_moves_with_its_part() {
        let l = vec![rect("a", 100.0, 100.0, 60.0, 50.0), rect("h", 110.0, 110.0, 10.0, 10.0)];
        let b = snugged(&l, 2.0);
        assert!((b[1][0] - b[0][0] - 10.0).abs() < 1e-9 && (b[1][1] - b[0][1] - 10.0).abs() < 1e-9, "{b:?}");
        assert!((b[0][0] - 5.0).abs() < 1e-6);
    }

    #[test]
    fn round_parts_stop_at_the_gap() {
        let poly = |id: &str, cx: f64, cy: f64, r: f64| {
            let pts: Vec<Value> = (0..90).map(|k| { let a = k as f64 * 4f64.to_radians(); json!({ "x": (cx + r * a.cos()) * PX, "y": (cy + r * a.sin()) * PX }) }).collect();
            json!({ "id": id, "type": "polyline", "closed": true, "x": (cx - r) * PX, "y": (cy - r) * PX, "w": 2.0 * r * PX, "h": 2.0 * r * PX, "points": pts })
        };
        let l = vec![poly("a", 60.0, 200.0, 20.0), poly("b", 160.0, 195.0, 30.0)];
        let b = snugged(&l, 3.0);
        let mid = |q: [f64; 4]| [(q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0];
        let d = len(sub(mid(b[0]), mid(b[1])));
        assert!((d - 53.0).abs() < 0.1, "{d} {b:?}");
    }
}
