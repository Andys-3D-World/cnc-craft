//! POLYGONE VERKNÜPFEN – Zwilling der Bibliothek `polygon-clipping` 0.15.7 (union, intersection, xor, difference),
//! die fast alle Generatoren im Fenster benutzen. Dazu `splaytree` 3.2.3 (gleiche Drehungen, gleiche Reihenfolge der
//! Vergleiche) und `orient2d` aus `robust-predicates` 3.
//!
//! Folgt dem JavaScript Zeile für Zeile. Wichtig: der Vergleich zweier Sweep-Ereignisse verbindet nebenbei Punkte mit
//! gleichen Koordinaten und lässt deckungsgleiche Kanten verschmelzen. Deshalb muss auch der Splay-Baum genau so oft
//! und in derselben Reihenfolge vergleichen wie in JavaScript. Fehler (die Bibliothek wirft bei kaputter Geometrie)
//! kommen als Text zurück: dieselbe Meldung, ohne die laufende Nummer der Kante; Zugriffe auf null heißen "TypeError".
//!
//! `run` prüft das Ergebnis nach, wenn sich Koordinaten nur um Rechenreste unterscheiden (`NEAR`), und versucht es nach
//! einem Abbruch noch einmal. Der Vergleich mit der Bibliothek läuft ohne beides: `tests/fixtures/polyclip-cases.json.gz`.

use crate::jsmath::{atan2, cos, js_num, sin};
use serde::Deserialize;
use serde_json::{json, Value};

const EPS: f64 = f64::EPSILON; // Number.EPSILON
const EPS_SQ: f64 = EPS * EPS;
const MAX_QUEUE: usize = 1_000_000; // POLYGON_CLIPPING_MAX_QUEUE_SIZE
const MAX_SEGMENTS: usize = 1_000_000; // POLYGON_CLIPPING_MAX_SWEEPLINE_SEGMENTS
const INVALID: &str = "Input geometry is not a valid Polygon or MultiPolygon";
const TYPE_ERROR: &str = "TypeError";
const DEEP: &str = "RangeError"; // JavaScript: Maximum call stack size exceeded

pub type Ring = Vec<[f64; 2]>;
pub type Poly = Vec<Ring>;
pub type Multi = Vec<Poly>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Union,
    Intersection,
    Xor,
    Difference,
}

impl Op {
    pub fn parse(s: &str) -> Option<Op> {
        Some(match s {
            "union" => Op::Union,
            "intersection" => Op::Intersection,
            "xor" => Op::Xor,
            "difference" => Op::Difference,
            _ => return None,
        })
    }
}

// =====================================================================
// orient2d (robust-predicates)
// =====================================================================

const R_EPS: f64 = 1.1102230246251565e-16;
const SPLITTER: f64 = 134217729.0;
const RESULTERRBOUND: f64 = (3.0 + 8.0 * R_EPS) * R_EPS;
const CCWERRBOUND_A: f64 = (3.0 + 16.0 * R_EPS) * R_EPS;
const CCWERRBOUND_B: f64 = (2.0 + 12.0 * R_EPS) * R_EPS;
const CCWERRBOUND_C: f64 = (9.0 + 64.0 * R_EPS) * R_EPS * R_EPS;

/// Lesen hinter dem Ende eines Float64Array gibt undefined; verglichen wird es nur in Ausdrücken, die dann false sind
fn at(e: &[f64], i: usize) -> f64 {
    e.get(i).copied().unwrap_or(f64::NAN)
}

/// fast_expansion_sum_zeroelim (util.js `sum`)
fn sum(elen: usize, e: &[f64], flen: usize, f: &[f64], h: &mut [f64]) -> usize {
    let (mut q, mut qnew, mut hh, mut bvirt);
    let mut enow = at(e, 0);
    let mut fnow = at(f, 0);
    let (mut ei, mut fi) = (0usize, 0usize);
    if (fnow > enow) == (fnow > -enow) {
        q = enow;
        ei += 1;
        enow = at(e, ei);
    } else {
        q = fnow;
        fi += 1;
        fnow = at(f, fi);
    }
    let mut hi = 0usize;
    if ei < elen && fi < flen {
        if (fnow > enow) == (fnow > -enow) {
            qnew = enow + q;
            hh = q - (qnew - enow);
            ei += 1;
            enow = at(e, ei);
        } else {
            qnew = fnow + q;
            hh = q - (qnew - fnow);
            fi += 1;
            fnow = at(f, fi);
        }
        q = qnew;
        if hh != 0.0 {
            h[hi] = hh;
            hi += 1;
        }
        while ei < elen && fi < flen {
            if (fnow > enow) == (fnow > -enow) {
                qnew = q + enow;
                bvirt = qnew - q;
                hh = q - (qnew - bvirt) + (enow - bvirt);
                ei += 1;
                enow = at(e, ei);
            } else {
                qnew = q + fnow;
                bvirt = qnew - q;
                hh = q - (qnew - bvirt) + (fnow - bvirt);
                fi += 1;
                fnow = at(f, fi);
            }
            q = qnew;
            if hh != 0.0 {
                h[hi] = hh;
                hi += 1;
            }
        }
    }
    while ei < elen {
        qnew = q + enow;
        bvirt = qnew - q;
        hh = q - (qnew - bvirt) + (enow - bvirt);
        ei += 1;
        enow = at(e, ei);
        q = qnew;
        if hh != 0.0 {
            h[hi] = hh;
            hi += 1;
        }
    }
    while fi < flen {
        qnew = q + fnow;
        bvirt = qnew - q;
        hh = q - (qnew - bvirt) + (fnow - bvirt);
        fi += 1;
        fnow = at(f, fi);
        q = qnew;
        if hh != 0.0 {
            h[hi] = hh;
            hi += 1;
        }
    }
    if q != 0.0 || hi == 0 {
        h[hi] = q;
        hi += 1;
    }
    hi
}

fn estimate(elen: usize, e: &[f64]) -> f64 {
    let mut q = e[0];
    for v in e.iter().take(elen).skip(1) {
        q += v;
    }
    q
}

/// Produkt a·b als zwei Zahlen (Two-Product mit Splitter), wie im JavaScript ausgeschrieben
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let s1 = a * b;
    let mut c = SPLITTER * a;
    let ahi = c - (c - a);
    let alo = a - ahi;
    c = SPLITTER * b;
    let bhi = c - (c - b);
    let blo = b - bhi;
    (s1, alo * blo - (s1 - ahi * bhi - alo * bhi - ahi * blo))
}

/// a·b − c·d genau als vier Zahlen
fn two_two_diff(a: f64, b: f64, c: f64, d: f64) -> [f64; 4] {
    let (s1, s0) = two_prod(a, b);
    let (t1, t0) = two_prod(c, d);
    let mut out = [0.0; 4];
    let mut i = s0 - t0;
    let mut bvirt = s0 - i;
    out[0] = s0 - (i + bvirt) + (bvirt - t0);
    let j = s1 + i;
    bvirt = j - s1;
    let z = s1 - (j - bvirt) + (i - bvirt);
    i = z - t1;
    bvirt = z - i;
    out[1] = z - (i + bvirt) + (bvirt - t1);
    let u3 = j + i;
    bvirt = u3 - j;
    out[2] = j - (u3 - bvirt) + (i - bvirt);
    out[3] = u3;
    out
}

fn orient2d_adapt(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, detsum: f64) -> f64 {
    let acx = ax - cx;
    let bcx = bx - cx;
    let acy = ay - cy;
    let bcy = by - cy;
    let b = two_two_diff(acx, bcy, acy, bcx);
    let mut det = estimate(4, &b);
    let mut errbound = CCWERRBOUND_B * detsum;
    if det >= errbound || -det >= errbound {
        return det;
    }
    let mut bvirt = ax - acx;
    let acxtail = ax - (acx + bvirt) + (bvirt - cx);
    bvirt = bx - bcx;
    let bcxtail = bx - (bcx + bvirt) + (bvirt - cx);
    bvirt = ay - acy;
    let acytail = ay - (acy + bvirt) + (bvirt - cy);
    bvirt = by - bcy;
    let bcytail = by - (bcy + bvirt) + (bvirt - cy);
    if acxtail == 0.0 && acytail == 0.0 && bcxtail == 0.0 && bcytail == 0.0 {
        return det;
    }
    errbound = CCWERRBOUND_C * detsum + RESULTERRBOUND * det.abs();
    det += (acx * bcytail + bcy * acxtail) - (acy * bcxtail + bcx * acytail);
    if det >= errbound || -det >= errbound {
        return det;
    }
    let (mut c1, mut c2, mut d) = ([0.0f64; 8], [0.0f64; 12], [0.0f64; 16]);
    let u = two_two_diff(acxtail, bcy, acytail, bcx);
    let c1len = sum(4, &b, 4, &u, &mut c1);
    let u = two_two_diff(acx, bcytail, acy, bcxtail);
    let c2len = sum(c1len, &c1, 4, &u, &mut c2);
    let u = two_two_diff(acxtail, bcytail, acytail, bcxtail);
    let dlen = sum(c2len, &c2, 4, &u, &mut d);
    d[dlen - 1]
}

pub fn orient2d(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    let detleft = (ay - cy) * (bx - cx);
    let detright = (ax - cx) * (by - cy);
    let det = detleft - detright;
    let detsum = (detleft + detright).abs();
    if det.abs() >= CCWERRBOUND_A * detsum {
        return det;
    }
    -orient2d_adapt(ax, ay, bx, by, cx, cy, detsum)
}

// =====================================================================
// Splay-Baum (splaytree 3.2.3) – Knoten in einer Liste, Vergleich von außen
// =====================================================================

struct Node<K> {
    key: K,
    left: Option<usize>,
    right: Option<usize>,
}

pub(crate) struct Splay<K> {
    nodes: Vec<Node<K>>,
    root: Option<usize>,
    size: usize,
}

impl<K: Copy> Splay<K> {
    fn new() -> Self {
        Splay { nodes: Vec::new(), root: None, size: 0 }
    }

    fn node(&mut self, key: K) -> usize {
        self.nodes.push(Node { key, left: None, right: None });
        self.nodes.len() - 1
    }

    fn key(&self, n: usize) -> K {
        self.nodes[n].key
    }

    /// `u` in splaytree.js: von oben nach unten spreizen
    fn splay<C: FnMut(K, K) -> i32>(&mut self, key: K, mut t: usize, cmp: &mut C) -> usize {
        // (dl, dr) = linkes/rechtes Kind des Hilfsknotens, l/i = None steht für den Hilfsknoten
        let (mut dl, mut dr): (Option<usize>, Option<usize>) = (None, None);
        let (mut l, mut i): (Option<usize>, Option<usize>) = (None, None);
        loop {
            let o = cmp(key, self.nodes[t].key);
            if o < 0 {
                let Some(tl) = self.nodes[t].left else { break };
                if cmp(key, self.nodes[tl].key) < 0 {
                    self.nodes[t].left = self.nodes[tl].right;
                    self.nodes[tl].right = Some(t);
                    t = tl;
                    if self.nodes[t].left.is_none() {
                        break;
                    }
                }
                match i {
                    None => dl = Some(t),
                    Some(x) => self.nodes[x].left = Some(t),
                }
                i = Some(t);
                t = self.nodes[t].left.unwrap();
            } else if o > 0 {
                let Some(tr) = self.nodes[t].right else { break };
                if cmp(key, self.nodes[tr].key) > 0 {
                    self.nodes[t].right = self.nodes[tr].left;
                    self.nodes[tr].left = Some(t);
                    t = tr;
                    if self.nodes[t].right.is_none() {
                        break;
                    }
                }
                match l {
                    None => dr = Some(t),
                    Some(x) => self.nodes[x].right = Some(t),
                }
                l = Some(t);
                t = self.nodes[t].right.unwrap();
            } else {
                break;
            }
        }
        let (tl, tr) = (self.nodes[t].left, self.nodes[t].right);
        match l {
            None => dr = tl,
            Some(x) => self.nodes[x].right = tl,
        }
        match i {
            None => dl = tr,
            Some(x) => self.nodes[x].left = tr,
        }
        self.nodes[t].left = dr;
        self.nodes[t].right = dl;
        t
    }

    /// Einfügen, auch doppelt
    fn insert<C: FnMut(K, K) -> i32>(&mut self, key: K, cmp: &mut C) -> usize {
        self.size += 1;
        let l = self.node(key);
        let Some(e) = self.root else {
            self.root = Some(l);
            return l;
        };
        let e = self.splay(key, e, cmp);
        let i = cmp(key, self.nodes[e].key);
        if i < 0 {
            self.nodes[l].left = self.nodes[e].left;
            self.nodes[l].right = Some(e);
            self.nodes[e].left = None;
        } else {
            self.nodes[l].right = self.nodes[e].right;
            self.nodes[l].left = Some(e);
            self.nodes[e].right = None;
        }
        self.root = Some(l);
        l
    }

    /// Einfügen, wenn noch nicht da; gibt den Knoten (die neue Wurzel) zurück
    fn add<C: FnMut(K, K) -> i32>(&mut self, key: K, cmp: &mut C) -> usize {
        let r = self.node(key);
        if self.root.is_none() {
            self.size += 1;
            self.root = Some(r);
        }
        let i = self.splay(key, self.root.unwrap(), cmp);
        let o = cmp(key, self.nodes[i].key);
        if o == 0 {
            self.root = Some(i);
        } else {
            if o < 0 {
                self.nodes[r].left = self.nodes[i].left;
                self.nodes[r].right = Some(i);
                self.nodes[i].left = None;
            } else {
                self.nodes[r].right = self.nodes[i].right;
                self.nodes[r].left = Some(i);
                self.nodes[i].right = None;
            }
            self.size += 1;
            self.root = Some(r);
        }
        self.root.unwrap()
    }

    fn remove<C: FnMut(K, K) -> i32>(&mut self, key: K, cmp: &mut C) {
        self.root = self.remove_from(key, self.root, cmp);
    }

    fn remove_from<C: FnMut(K, K) -> i32>(&mut self, key: K, e: Option<usize>, cmp: &mut C) -> Option<usize> {
        let e = e?;
        let e = self.splay(key, e, cmp);
        if cmp(key, self.nodes[e].key) == 0 {
            let l = match self.nodes[e].left {
                None => self.nodes[e].right,
                Some(el) => {
                    let l = self.splay(key, el, cmp);
                    self.nodes[l].right = self.nodes[e].right;
                    Some(l)
                }
            };
            self.size -= 1;
            l
        } else {
            Some(e)
        }
    }

    /// Kleinsten Schlüssel herausnehmen
    fn pop<C: FnMut(K, K) -> i32>(&mut self, cmp: &mut C) -> Option<K> {
        let mut t = self.root?;
        while let Some(l) = self.nodes[t].left {
            t = l;
        }
        let key = self.nodes[t].key;
        let root = self.splay(key, self.root.unwrap(), cmp);
        self.root = Some(root);
        self.root = self.remove_from(key, self.root, cmp);
        Some(key)
    }

    fn find<C: FnMut(K, K) -> i32>(&mut self, key: K, cmp: &mut C) -> Option<usize> {
        let root = self.root?;
        let r = self.splay(key, root, cmp);
        self.root = Some(r);
        if cmp(key, self.nodes[r].key) != 0 {
            None
        } else {
            Some(r)
        }
    }

    fn next<C: FnMut(K, K) -> i32>(&self, t: usize, cmp: &mut C) -> Option<usize> {
        if let Some(mut r) = self.nodes[t].right {
            while let Some(l) = self.nodes[r].left {
                r = l;
            }
            return Some(r);
        }
        let (mut e, mut r) = (self.root, None);
        let key = self.nodes[t].key;
        while let Some(x) = e {
            let i = cmp(key, self.nodes[x].key);
            if i == 0 {
                break;
            }
            if i < 0 {
                r = Some(x);
                e = self.nodes[x].left;
            } else {
                e = self.nodes[x].right;
            }
        }
        r
    }

    fn prev<C: FnMut(K, K) -> i32>(&self, t: usize, cmp: &mut C) -> Option<usize> {
        if let Some(mut r) = self.nodes[t].left {
            while let Some(x) = self.nodes[r].right {
                r = x;
            }
            return Some(r);
        }
        let (mut e, mut r) = (self.root, None);
        let key = self.nodes[t].key;
        while let Some(x) = e {
            let i = cmp(key, self.nodes[x].key);
            if i == 0 {
                break;
            }
            if i < 0 {
                e = self.nodes[x].left;
            } else {
                r = Some(x);
                e = self.nodes[x].right;
            }
        }
        r
    }
}

// =====================================================================
// Runden (PtRounder / CoordRounder)
// =====================================================================

/// Vergleich mit Toleranz (`cmp` in polygon-clipping)
fn flp_cmp(a: f64, b: f64) -> i32 {
    if -EPS < a && a < EPS && -EPS < b && b < EPS {
        return 0;
    }
    let ab = a - b;
    if ab * ab < EPS_SQ * a * b {
        return 0;
    }
    if a < b {
        -1
    } else {
        1
    }
}

/// Standardvergleich des Splay-Baums für Zahlen
fn num_cmp(a: f64, b: f64) -> i32 {
    if a > b {
        1
    } else if a < b {
        -1
    } else {
        0
    }
}

struct CoordRounder {
    tree: Splay<f64>,
    /// so nah beieinander gilt als gleich (0 = nur der Vergleich der Bibliothek)
    near: f64,
    /// gab es Werte, die näher als `NEAR` beieinander liegen und trotzdem zwei geblieben sind?
    close: bool,
}

impl CoordRounder {
    fn new(near: f64) -> Self {
        let mut r = CoordRounder { tree: Splay::new(), near, close: false };
        r.round(0.0);
        r
    }

    /// Fast gleiche Werte rasten auf einen schon gesehenen ein
    fn round(&mut self, coord: f64) -> f64 {
        let node = self.tree.add(coord, &mut num_cmp);
        let nk = self.tree.key(node);
        if let Some(p) = self.tree.prev(node, &mut num_cmp) {
            let pk = self.tree.key(p);
            if flp_cmp(nk, pk) == 0 || (nk - pk).abs() < self.near {
                self.tree.remove(coord, &mut num_cmp);
                return pk;
            }
            self.close |= nk != pk && (nk - pk).abs() < NEAR;
        }
        if let Some(n) = self.tree.next(node, &mut num_cmp) {
            let nn = self.tree.key(n);
            if flp_cmp(nk, nn) == 0 || (nk - nn).abs() < self.near {
                self.tree.remove(coord, &mut num_cmp);
                return nn;
            }
            self.close |= nk != nn && (nk - nn).abs() < NEAR;
        }
        coord
    }
}

// =====================================================================
// Bausteine
// =====================================================================

type XY = (f64, f64);

#[derive(Clone, Copy)]
struct BBox {
    ll: XY,
    ur: XY,
}

fn in_bbox(b: BBox, p: XY) -> bool {
    b.ll.0 <= p.0 && p.0 <= b.ur.0 && b.ll.1 <= p.1 && p.1 <= b.ur.1
}

fn bbox_overlap(b1: BBox, b2: BBox) -> Option<BBox> {
    if b2.ur.0 < b1.ll.0 || b1.ur.0 < b2.ll.0 || b2.ur.1 < b1.ll.1 || b1.ur.1 < b2.ll.1 {
        return None;
    }
    let lx = if b1.ll.0 < b2.ll.0 { b2.ll.0 } else { b1.ll.0 };
    let ux = if b1.ur.0 < b2.ur.0 { b1.ur.0 } else { b2.ur.0 };
    let ly = if b1.ll.1 < b2.ll.1 { b2.ll.1 } else { b1.ll.1 };
    let uy = if b1.ur.1 < b2.ur.1 { b1.ur.1 } else { b2.ur.1 };
    Some(BBox { ll: (lx, ly), ur: (ux, uy) })
}

fn cross(a: XY, b: XY) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn dot(a: XY, b: XY) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn compare_vector_angles(base: XY, e1: XY, e2: XY) -> i32 {
    let res = orient2d(base.0, base.1, e1.0, e1.1, e2.0, e2.1);
    if res > 0.0 {
        -1
    } else if res < 0.0 {
        1
    } else {
        0
    }
}

fn length(v: XY) -> f64 {
    dot(v, v).sqrt()
}

fn sine_of_angle(shared: XY, base: XY, angle: XY) -> f64 {
    let vb = (base.0 - shared.0, base.1 - shared.1);
    let va = (angle.0 - shared.0, angle.1 - shared.1);
    cross(va, vb) / length(va) / length(vb)
}

fn cosine_of_angle(shared: XY, base: XY, angle: XY) -> f64 {
    let vb = (base.0 - shared.0, base.1 - shared.1);
    let va = (angle.0 - shared.0, angle.1 - shared.1);
    dot(va, vb) / length(va) / length(vb)
}

fn horizontal_intersection(pt: XY, v: XY, y: f64) -> Option<XY> {
    if v.1 == 0.0 {
        return None;
    }
    Some((pt.0 + v.0 / v.1 * (y - pt.1), y))
}

fn vertical_intersection(pt: XY, v: XY, x: f64) -> Option<XY> {
    if v.0 == 0.0 {
        return None;
    }
    Some((x, pt.1 + v.1 / v.0 * (x - pt.0)))
}

fn intersection(pt1: XY, v1: XY, pt2: XY, v2: XY) -> Option<XY> {
    if v1.0 == 0.0 {
        return vertical_intersection(pt2, v2, pt1.0);
    }
    if v2.0 == 0.0 {
        return vertical_intersection(pt1, v1, pt2.0);
    }
    if v1.1 == 0.0 {
        return horizontal_intersection(pt2, v2, pt1.1);
    }
    if v2.1 == 0.0 {
        return horizontal_intersection(pt1, v1, pt2.1);
    }
    let kross = cross(v1, v2);
    if kross == 0.0 {
        return None;
    }
    let ve = (pt2.0 - pt1.0, pt2.1 - pt1.1);
    let d1 = cross(ve, v1) / kross;
    let d2 = cross(ve, v2) / kross;
    let (x1, x2) = (pt1.0 + d2 * v1.0, pt2.0 + d1 * v2.0);
    let (y1, y2) = (pt1.1 + d2 * v1.1, pt2.1 + d1 * v2.1);
    Some(((x1 + x2) / 2.0, (y1 + y2) / 2.0))
}

fn cmp_xy(a: XY, b: XY) -> i32 {
    if a.0 < b.0 {
        return -1;
    }
    if a.0 > b.0 {
        return 1;
    }
    if a.1 < b.1 {
        return -1;
    }
    if a.1 > b.1 {
        return 1;
    }
    0
}

/// Array.prototype.sort in V8 für kurze Listen (unter 64): erst ein Lauf, dann binäres Einsortieren
pub(crate) fn v8_sort<T: Copy>(v: &mut [T], mut cmp: impl FnMut(T, T) -> i32) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let desc = cmp(v[1], v[0]) < 0;
    let mut run = 2;
    let mut prev = v[1];
    for idx in 2..n {
        let cur = v[idx];
        let o = cmp(cur, prev);
        if desc {
            if o >= 0 {
                break;
            }
        } else if o < 0 {
            break;
        }
        prev = cur;
        run += 1;
    }
    if desc {
        v[..run].reverse();
    }
    let mut start = run;
    while start < n {
        let (mut left, mut right) = (0, start);
        let pivot = v[start];
        while left < right {
            let mid = left + ((right - left) >> 1);
            if cmp(pivot, v[mid]) < 0 {
                right = mid;
            } else {
                left = mid + 1;
            }
        }
        let mut p = start;
        while p > left {
            v[p] = v[p - 1];
            p -= 1;
        }
        v[left] = pivot;
        start += 1;
    }
}

// =====================================================================
// Punkte, Ereignisse, Kanten
// =====================================================================

struct Pt {
    x: f64,
    y: f64,
    events: Option<Vec<usize>>,
}

struct Ev {
    point: usize,
    left: bool,
    seg: usize,
    other: usize,
    consumed: Option<usize>,
}

struct Seg {
    id: usize,
    l: usize,
    r: usize,
    rings: Option<Vec<usize>>,
    wind: Option<Vec<i64>>,
    ring_out: Option<usize>,
    consumed: Option<usize>,
    prev: Option<usize>,
    pir: Option<Option<usize>>,
    before: Option<usize>,
    after: Option<usize>,
    inres: Option<bool>,
}

struct RingIn {
    poly: usize,
    exterior: bool,
}

struct State {
    rings: Vec<usize>,
    wind: Vec<i64>,
    mps: Vec<usize>,
}

/// `_enclosingRing`: null, undefined (Kante ohne Ring) oder ein Ring
#[derive(Clone, Copy, PartialEq, Debug)]
enum Encl {
    Null,
    Undef,
    Ring(usize),
}

struct RingOut {
    events: Vec<usize>,
    poly: Option<usize>,
    exterior: Option<bool>,
    encl: Option<Encl>,
}

struct PolyOut {
    ext: usize,
    ints: Vec<usize>,
}

struct World {
    op: Op,
    num_mp: usize,
    rx: CoordRounder,
    ry: CoordRounder,
    pts: Vec<Pt>,
    evs: Vec<Ev>,
    segs: Vec<Seg>,
    rings: Vec<RingIn>,
    poly_mp: Vec<usize>,
    mp_subject: Vec<bool>,
    states: Vec<State>,
    outs: Vec<RingOut>,
    pouts: Vec<PolyOut>,
    next_id: usize,
}

impl World {
    fn new(op: Op, near: f64) -> Self {
        World {
            op,
            num_mp: 0,
            rx: CoordRounder::new(near),
            ry: CoordRounder::new(near),
            pts: Vec::new(),
            evs: Vec::new(),
            segs: Vec::new(),
            rings: Vec::new(),
            poly_mp: Vec::new(),
            mp_subject: Vec::new(),
            states: Vec::new(),
            outs: Vec::new(),
            pouts: Vec::new(),
            next_id: 0,
        }
    }

    fn new_pt(&mut self, x: f64, y: f64) -> usize {
        self.pts.push(Pt { x, y, events: None });
        self.pts.len() - 1
    }

    fn round(&mut self, x: f64, y: f64) -> usize {
        let x = self.rx.round(x);
        let y = self.ry.round(y);
        self.new_pt(x, y)
    }

    fn xy(&self, p: usize) -> XY {
        (self.pts[p].x, self.pts[p].y)
    }

    fn ev_xy(&self, e: usize) -> XY {
        self.xy(self.evs[e].point)
    }

    fn lp(&self, s: usize) -> XY {
        self.ev_xy(self.segs[s].l)
    }

    fn rp(&self, s: usize) -> XY {
        self.ev_xy(self.segs[s].r)
    }

    // ---------- SweepEvent ----------

    fn new_ev(&mut self, p: usize, left: bool) -> usize {
        let id = self.evs.len();
        self.evs.push(Ev { point: p, left, seg: usize::MAX, other: usize::MAX, consumed: None });
        self.pts[p].events.get_or_insert_with(Vec::new).push(id);
        id
    }

    /// SweepEvent.compare – verbindet nebenbei Ereignisse an gleichen Koordinaten
    fn ev_compare(&mut self, a: usize, b: usize) -> i32 {
        let (pa, pb) = (self.evs[a].point, self.evs[b].point);
        let c = cmp_xy(self.xy(pa), self.xy(pb));
        if c != 0 {
            return c;
        }
        if pa != pb {
            self.link(a, b);
        }
        if self.evs[a].left != self.evs[b].left {
            return if self.evs[a].left { 1 } else { -1 };
        }
        self.seg_compare(self.evs[a].seg, self.evs[b].seg)
    }

    fn link(&mut self, this: usize, other: usize) {
        let tp = self.evs[this].point;
        let op = self.evs[other].point;
        let others = self.pts[op].events.clone().unwrap_or_default();
        for evt in others {
            self.pts[tp].events.get_or_insert_with(Vec::new).push(evt);
            self.evs[evt].point = tp;
        }
        self.check_consuming(this);
    }

    fn check_consuming(&mut self, this: usize) {
        let p = self.evs[this].point;
        let evs = self.pts[p].events.clone().unwrap_or_default();
        let n = evs.len();
        for i in 0..n {
            let e1 = evs[i];
            if self.segs[self.evs[e1].seg].consumed.is_some() {
                continue;
            }
            for &e2 in &evs[i + 1..n] {
                if self.evs[e2].consumed.is_some() {
                    continue;
                }
                if self.evs[self.evs[e1].other].point != self.evs[self.evs[e2].other].point {
                    continue;
                }
                self.consume(self.evs[e1].seg, self.evs[e2].seg);
            }
        }
    }

    fn available_linked(&mut self, event: usize) -> Result<Vec<usize>, String> {
        let p = self.evs[event].point;
        let evs = self.pts[p].events.clone().unwrap_or_default();
        let mut out = Vec::new();
        for e in evs {
            let s = self.evs[e].seg;
            if e != event && self.segs[s].ring_out.is_none() && self.is_in_result(s)? {
                out.push(e);
            }
        }
        Ok(out)
    }

    // ---------- Segment ----------

    fn new_seg(&mut self, l: usize, r: usize, rings: Vec<usize>, wind: Vec<i64>) -> usize {
        self.next_id += 1;
        let s = self.segs.len();
        self.segs.push(Seg {
            id: self.next_id,
            l,
            r,
            rings: Some(rings),
            wind: Some(wind),
            ring_out: None,
            consumed: None,
            prev: None,
            pir: None,
            before: None,
            after: None,
            inres: None,
        });
        self.evs[l].seg = s;
        self.evs[l].other = r;
        self.evs[r].seg = s;
        self.evs[r].other = l;
        s
    }

    fn from_ring(&mut self, p1: usize, p2: usize, ring: usize) -> Result<usize, String> {
        let c = cmp_xy(self.xy(p1), self.xy(p2));
        let (lp, rp, w) = if c < 0 {
            (p1, p2, 1)
        } else if c > 0 {
            (p2, p1, -1)
        } else {
            let (x, y) = self.xy(p1);
            return Err(format!("Tried to create degenerate segment at [{}, {}]", js_num(x), js_num(y)));
        };
        let le = self.new_ev(lp, true);
        let re = self.new_ev(rp, false);
        Ok(self.new_seg(le, re, vec![ring], vec![w]))
    }

    fn replace_right(&mut self, s: usize, ne: usize) {
        self.segs[s].r = ne;
        self.evs[ne].seg = s;
        let l = self.segs[s].l;
        self.evs[ne].other = l;
        self.evs[l].other = ne;
    }

    fn bbox(&self, s: usize) -> BBox {
        let (l, r) = (self.lp(s), self.rp(s));
        let (y1, y2) = (l.1, r.1);
        BBox { ll: (l.0, if y1 < y2 { y1 } else { y2 }), ur: (r.0, if y1 > y2 { y1 } else { y2 }) }
    }

    fn vector(&self, s: usize) -> XY {
        let (l, r) = (self.lp(s), self.rp(s));
        (r.0 - l.0, r.1 - l.1)
    }

    fn is_endpoint(&self, s: usize, p: XY) -> bool {
        let (l, r) = (self.lp(s), self.rp(s));
        (p.0 == l.0 && p.1 == l.1) || (p.0 == r.0 && p.1 == r.1)
    }

    /// 1 = Punkt über der Kante, 0 = auf ihr, −1 = darunter
    fn compare_point(&self, s: usize, p: XY) -> i32 {
        if self.is_endpoint(s, p) {
            return 0;
        }
        let (l, r) = (self.lp(s), self.rp(s));
        let v = self.vector(s);
        if l.0 == r.0 {
            if p.0 == l.0 {
                return 0;
            }
            return if p.0 < l.0 { 1 } else { -1 };
        }
        let y_dist = (p.1 - l.1) / v.1;
        let x_from = l.0 + y_dist * v.0;
        if p.0 == x_from {
            return 0;
        }
        let x_dist = (p.0 - l.0) / v.0;
        let y_from = l.1 + x_dist * v.1;
        if p.1 == y_from {
            return 0;
        }
        if p.1 < y_from {
            -1
        } else {
            1
        }
    }

    /// Segment.compare: Reihenfolge auf der Sweep-Linie
    fn seg_compare(&self, a: usize, b: usize) -> i32 {
        let (al, ar, bl, br) = (self.lp(a), self.rp(a), self.lp(b), self.rp(b));
        let (alx, blx, arx, brx) = (al.0, bl.0, ar.0, br.0);
        if brx < alx {
            return 1;
        }
        if arx < blx {
            return -1;
        }
        let (aly, bly, ary, bry) = (al.1, bl.1, ar.1, br.1);
        if alx < blx {
            if bly < aly && bly < ary {
                return 1;
            }
            if bly > aly && bly > ary {
                return -1;
            }
            let a_cmp_bl = self.compare_point(a, bl);
            if a_cmp_bl < 0 {
                return 1;
            }
            if a_cmp_bl > 0 {
                return -1;
            }
            let b_cmp_ar = self.compare_point(b, ar);
            if b_cmp_ar != 0 {
                return b_cmp_ar;
            }
            return -1;
        }
        if alx > blx {
            if aly < bly && aly < bry {
                return -1;
            }
            if aly > bly && aly > bry {
                return 1;
            }
            let b_cmp_al = self.compare_point(b, al);
            if b_cmp_al != 0 {
                return b_cmp_al;
            }
            let a_cmp_br = self.compare_point(a, br);
            if a_cmp_br < 0 {
                return 1;
            }
            if a_cmp_br > 0 {
                return -1;
            }
            return 1;
        }
        if aly < bly {
            return -1;
        }
        if aly > bly {
            return 1;
        }
        if arx < brx {
            let c = self.compare_point(b, ar);
            if c != 0 {
                return c;
            }
        }
        if arx > brx {
            let c = self.compare_point(a, br);
            if c < 0 {
                return 1;
            }
            if c > 0 {
                return -1;
            }
        }
        if arx != brx {
            let (ay, ax, by, bx) = (ary - aly, arx - alx, bry - bly, brx - blx);
            if ay > ax && by < bx {
                return 1;
            }
            if ay < ax && by > bx {
                return -1;
            }
        }
        if arx > brx {
            return 1;
        }
        if arx < brx {
            return -1;
        }
        if ary < bry {
            return -1;
        }
        if ary > bry {
            return 1;
        }
        let (ai, bi) = (self.segs[a].id, self.segs[b].id);
        if ai < bi {
            return -1;
        }
        if ai > bi {
            return 1;
        }
        0
    }

    /// Erster echter Schnittpunkt zweier Kanten (ein vorhandener Punkt oder ein neuer, gerundeter)
    fn get_intersection(&mut self, t: usize, o: usize) -> Option<usize> {
        let tb = self.bbox(t);
        let ob = self.bbox(o);
        let ov = bbox_overlap(tb, ob)?;
        let tlp = self.evs[self.segs[t].l].point;
        let trp = self.evs[self.segs[t].r].point;
        let olp = self.evs[self.segs[o].l].point;
        let orp = self.evs[self.segs[o].r].point;
        let (tl, tr, ol, or) = (self.xy(tlp), self.xy(trp), self.xy(olp), self.xy(orp));
        let touches_other_lse = in_bbox(tb, ol) && self.compare_point(t, ol) == 0;
        let touches_this_lse = in_bbox(ob, tl) && self.compare_point(o, tl) == 0;
        let touches_other_rse = in_bbox(tb, or) && self.compare_point(t, or) == 0;
        let touches_this_rse = in_bbox(ob, tr) && self.compare_point(o, tr) == 0;
        if touches_this_lse && touches_other_lse {
            if touches_this_rse && !touches_other_rse {
                return Some(trp);
            }
            if !touches_this_rse && touches_other_rse {
                return Some(orp);
            }
            return None;
        }
        if touches_this_lse {
            if touches_other_rse && tl.0 == or.0 && tl.1 == or.1 {
                return None;
            }
            return Some(tlp);
        }
        if touches_other_lse {
            if touches_this_rse && tr.0 == ol.0 && tr.1 == ol.1 {
                return None;
            }
            return Some(olp);
        }
        if touches_this_rse && touches_other_rse {
            return None;
        }
        if touches_this_rse {
            return Some(trp);
        }
        if touches_other_rse {
            return Some(orp);
        }
        let pt = intersection(tl, self.vector(t), ol, self.vector(o))?;
        if !in_bbox(ov, pt) {
            return None;
        }
        Some(self.round(pt.0, pt.1))
    }

    fn split(&mut self, s: usize, point: usize) -> Result<Vec<usize>, String> {
        let already = self.pts[point].events.is_some();
        let nl = self.new_ev(point, true);
        let nr = self.new_ev(point, false);
        let old_r = self.segs[s].r;
        self.replace_right(s, nr);
        let rings = self.segs[s].rings.clone().ok_or(TYPE_ERROR)?;
        let wind = self.segs[s].wind.clone().ok_or(TYPE_ERROR)?;
        let ns = self.new_seg(nl, old_r, rings, wind);
        if cmp_xy(self.lp(ns), self.rp(ns)) > 0 {
            self.swap_events(ns);
        }
        if cmp_xy(self.lp(s), self.rp(s)) > 0 {
            self.swap_events(s);
        }
        if already {
            self.check_consuming(nl);
            self.check_consuming(nr);
        }
        Ok(vec![nr, nl])
    }

    fn swap_events(&mut self, s: usize) {
        let (l, r) = (self.segs[s].l, self.segs[s].r);
        self.segs[s].l = r;
        self.segs[s].r = l;
        self.evs[r].left = true;
        self.evs[l].left = false;
        if let Some(w) = self.segs[s].wind.as_mut() {
            for v in w.iter_mut() {
                *v = -*v;
            }
        }
    }

    /// Deckungsgleiche Kante übernehmen
    fn consume(&mut self, a: usize, b: usize) {
        let (mut consumer, mut consumee) = (a, b);
        while let Some(c) = self.segs[consumer].consumed {
            consumer = c;
        }
        while let Some(c) = self.segs[consumee].consumed {
            consumee = c;
        }
        let c = self.seg_compare(consumer, consumee);
        if c == 0 {
            return;
        }
        if c > 0 {
            std::mem::swap(&mut consumer, &mut consumee);
        }
        if self.segs[consumer].prev == Some(consumee) {
            std::mem::swap(&mut consumer, &mut consumee);
        }
        let rings = self.segs[consumee].rings.take().unwrap_or_default();
        let wind = self.segs[consumee].wind.take().unwrap_or_default();
        for (ring, w) in rings.into_iter().zip(wind) {
            let cr = self.segs[consumer].rings.get_or_insert_with(Vec::new);
            match cr.iter().position(|&r| r == ring) {
                None => {
                    cr.push(ring);
                    self.segs[consumer].wind.get_or_insert_with(Vec::new).push(w);
                }
                Some(i) => {
                    if let Some(v) = self.segs[consumer].wind.as_mut().and_then(|v| v.get_mut(i)) {
                        *v += w;
                    }
                }
            }
        }
        self.segs[consumee].consumed = Some(consumer);
        let (cl, cr) = (self.segs[consumer].l, self.segs[consumer].r);
        let (el, er) = (self.segs[consumee].l, self.segs[consumee].r);
        self.evs[el].consumed = Some(cl);
        self.evs[er].consumed = Some(cr);
    }

    fn empty_state(&mut self) -> usize {
        self.states.push(State { rings: Vec::new(), wind: Vec::new(), mps: Vec::new() });
        self.states.len() - 1
    }

    /// afterState ohne Rekursion: die Kette der Vorgänger bis zu einem bekannten Stand, dann von unten nach oben
    fn after_state(&mut self, s0: usize) -> Result<usize, String> {
        let mut stack: Vec<usize> = Vec::new();
        let mut s = s0;
        let mut carry: Option<usize> = None;
        loop {
            if let Some(a) = self.segs[s].after {
                carry = Some(a);
                break;
            }
            stack.push(s);
            if stack.len() > self.segs.len() + 2 {
                return Err(DEEP.into());
            }
            if self.segs[s].before.is_some() {
                break;
            }
            match self.segs[s].prev {
                None => {
                    let e = self.empty_state();
                    self.segs[s].before = Some(e);
                    break;
                }
                Some(p) => s = self.segs[p].consumed.unwrap_or(p),
            }
        }
        while let Some(x) = stack.pop() {
            let before = match self.segs[x].before {
                Some(b) => b,
                None => {
                    let b = carry.ok_or(TYPE_ERROR)?;
                    self.segs[x].before = Some(b);
                    b
                }
            };
            let a = self.compute_after(x, before)?;
            self.segs[x].after = Some(a);
            carry = Some(a);
        }
        carry.ok_or_else(|| TYPE_ERROR.into())
    }

    fn compute_after(&mut self, x: usize, before: usize) -> Result<usize, String> {
        let mut rings_after = self.states[before].rings.clone();
        let mut wind_after = self.states[before].wind.clone();
        let rings = self.segs[x].rings.as_ref().ok_or(TYPE_ERROR)?;
        let wind = self.segs[x].wind.as_ref().ok_or(TYPE_ERROR)?;
        for (i, &ring) in rings.iter().enumerate() {
            let w = wind.get(i).copied().ok_or(TYPE_ERROR)?;
            match rings_after.iter().position(|&r| r == ring) {
                None => {
                    rings_after.push(ring);
                    wind_after.push(w);
                }
                Some(k) => wind_after[k] += w,
            }
        }
        let mut polys_after: Vec<usize> = Vec::new();
        let mut polys_exclude: Vec<usize> = Vec::new();
        for (i, &ring) in rings_after.iter().enumerate() {
            if wind_after[i] == 0 {
                continue;
            }
            let poly = self.rings[ring].poly;
            if polys_exclude.contains(&poly) {
                continue;
            }
            if self.rings[ring].exterior {
                polys_after.push(poly);
            } else {
                if !polys_exclude.contains(&poly) {
                    polys_exclude.push(poly);
                }
                if let Some(k) = polys_after.iter().position(|&p| p == poly) {
                    polys_after.remove(k);
                }
            }
        }
        let mut mps: Vec<usize> = Vec::new();
        for p in polys_after {
            let mp = self.poly_mp[p];
            if !mps.contains(&mp) {
                mps.push(mp);
            }
        }
        self.states.push(State { rings: rings_after, wind: wind_after, mps });
        Ok(self.states.len() - 1)
    }

    fn before_state(&mut self, s: usize) -> Result<usize, String> {
        if let Some(b) = self.segs[s].before {
            return Ok(b);
        }
        let b = match self.segs[s].prev {
            None => self.empty_state(),
            Some(p) => {
                let q = self.segs[p].consumed.unwrap_or(p);
                self.after_state(q)?
            }
        };
        self.segs[s].before = Some(b);
        Ok(b)
    }

    fn is_in_result(&mut self, s: usize) -> Result<bool, String> {
        if self.segs[s].consumed.is_some() {
            return Ok(false);
        }
        if let Some(v) = self.segs[s].inres {
            return Ok(v);
        }
        let b = self.before_state(s)?;
        let a = self.after_state(s)?;
        let (nb, na) = (self.states[b].mps.len(), self.states[a].mps.len());
        let v = match self.op {
            Op::Union => (nb == 0) != (na == 0),
            Op::Intersection => {
                let (least, most) = if nb < na { (nb, na) } else { (na, nb) };
                most == self.num_mp && least < most
            }
            Op::Xor => nb.abs_diff(na) % 2 == 1,
            Op::Difference => {
                let just = |st: &State| st.mps.len() == 1 && self.mp_subject[st.mps[0]];
                just(&self.states[b]) != just(&self.states[a])
            }
        };
        self.segs[s].inres = Some(v);
        Ok(v)
    }

    /// prevInResult ohne Rekursion: alle Glieder der Kette bekommen dasselbe Ergebnis
    fn prev_in_result(&mut self, s0: usize) -> Result<Option<usize>, String> {
        let mut chain = Vec::new();
        let mut s = s0;
        let val;
        loop {
            if let Some(v) = self.segs[s].pir {
                val = v;
                break;
            }
            chain.push(s);
            if chain.len() > self.segs.len() + 2 {
                return Err(DEEP.into());
            }
            match self.segs[s].prev {
                None => {
                    val = None;
                    break;
                }
                Some(p) => {
                    if self.is_in_result(p)? {
                        val = Some(p);
                        break;
                    }
                    s = p;
                }
            }
        }
        for c in chain {
            self.segs[c].pir = Some(val);
        }
        Ok(val)
    }

    // ---------- Ringe aus dem Ergebnis ----------

    fn new_ring_out(&mut self, events: Vec<usize>) -> usize {
        let id = self.outs.len();
        for &e in &events {
            let s = self.evs[e].seg;
            self.segs[s].ring_out = Some(id);
        }
        self.outs.push(RingOut { events, poly: None, exterior: None, encl: None });
        id
    }

    fn factory(&mut self, all: &[usize]) -> Result<Vec<usize>, String> {
        let mut out = Vec::new();
        for &segment in all {
            if !self.is_in_result(segment)? || self.segs[segment].ring_out.is_some() {
                continue;
            }
            let mut event = self.segs[segment].l;
            let mut next_ev = self.segs[segment].r;
            let mut events = vec![event];
            let starting = self.evs[event].point;
            let mut inter: Vec<(usize, usize)> = Vec::new(); // (index, point)
            loop {
                let prev_ev = event;
                event = next_ev;
                events.push(event);
                if self.evs[event].point == starting {
                    break;
                }
                loop {
                    let mut avail = self.available_linked(event)?;
                    if avail.is_empty() {
                        let f = self.ev_xy(events[0]);
                        let l = self.ev_xy(*events.last().unwrap());
                        return Err(format!(
                            "Unable to complete output ring starting at [{}, {}]. Last matching segment found ends at [{}, {}].",
                            js_num(f.0),
                            js_num(f.1),
                            js_num(l.0),
                            js_num(l.1)
                        ));
                    }
                    if avail.len() == 1 {
                        next_ev = self.evs[avail[0]].other;
                        break;
                    }
                    let ep = self.evs[event].point;
                    if let Some(j) = inter.iter().position(|&(_, p)| p == ep) {
                        let index = inter[j].0;
                        inter.truncate(j);
                        let mut ring_events = if index <= events.len() { events.split_off(index) } else { Vec::new() };
                        let first = *ring_events.first().ok_or(TYPE_ERROR)?;
                        ring_events.insert(0, self.evs[first].other);
                        ring_events.reverse();
                        out.push(self.new_ring_out(ring_events));
                        continue;
                    }
                    inter.push((events.len(), ep));
                    self.sort_leftmost(&mut avail, event, prev_ev);
                    next_ev = self.evs[avail[0]].other;
                    break;
                }
            }
            out.push(self.new_ring_out(events));
        }
        Ok(out)
    }

    /// getLeftmostComparator: möglichst scharf links abbiegen
    fn sort_leftmost(&self, avail: &mut [usize], event: usize, base: usize) {
        let p = self.ev_xy(event);
        let b = self.ev_xy(base);
        let keys: Vec<(usize, f64, f64)> = avail
            .iter()
            .map(|&e| {
                let n = self.ev_xy(self.evs[e].other);
                (e, sine_of_angle(p, b, n), cosine_of_angle(p, b, n))
            })
            .collect();
        let key = |e: usize| keys.iter().find(|k| k.0 == e).map(|k| (k.1, k.2)).unwrap();
        v8_sort(avail, |x, y| {
            let ((asine, acos), (bsine, bcos)) = (key(x), key(y));
            if asine >= 0.0 && bsine >= 0.0 {
                return if acos < bcos {
                    1
                } else if acos > bcos {
                    -1
                } else {
                    0
                };
            }
            if asine < 0.0 && bsine < 0.0 {
                return if acos < bcos {
                    -1
                } else if acos > bcos {
                    1
                } else {
                    0
                };
            }
            if bsine < asine {
                -1
            } else if bsine > asine {
                1
            } else {
                0
            }
        });
    }

    fn ring_ref(&self, s: usize) -> Encl {
        match self.segs[s].ring_out {
            Some(r) => Encl::Ring(r),
            None => Encl::Undef,
        }
    }

    fn is_exterior(&mut self, r: usize, depth: usize) -> Result<bool, String> {
        if let Some(v) = self.outs[r].exterior {
            return Ok(v);
        }
        if depth > 4000 {
            return Err(DEEP.into());
        }
        let v = match self.enclosing(r, depth + 1)? {
            Encl::Ring(e) => !self.is_exterior(e, depth + 1)?,
            _ => true,
        };
        self.outs[r].exterior = Some(v);
        Ok(v)
    }

    fn enclosing(&mut self, r: usize, depth: usize) -> Result<Encl, String> {
        if let Some(e) = self.outs[r].encl {
            if e != Encl::Undef {
                return Ok(e);
            }
        }
        if depth > 4000 {
            return Err(DEEP.into());
        }
        let e = self.calc_enclosing(r, depth + 1)?;
        self.outs[r].encl = Some(e);
        Ok(e)
    }

    fn calc_enclosing(&mut self, r: usize, depth: usize) -> Result<Encl, String> {
        let evs = self.outs[r].events.clone();
        let mut lm = *evs.first().ok_or(TYPE_ERROR)?;
        for &e in &evs[1..] {
            if self.ev_compare(lm, e) > 0 {
                lm = e;
            }
        }
        let mut prev_seg = self.prev_in_result(self.evs[lm].seg)?;
        let mut pp = match prev_seg {
            Some(p) => self.prev_in_result(p)?,
            None => None,
        };
        let mut guard = 0usize;
        loop {
            let Some(ps) = prev_seg else { return Ok(Encl::Null) };
            let ps_ro = self.ring_ref(ps);
            let Some(pps) = pp else { return Ok(ps_ro) };
            let pps_ro = self.ring_ref(pps);
            if pps_ro != ps_ro {
                let Encl::Ring(ppr) = pps_ro else { return Err(TYPE_ERROR.into()) };
                let e = self.enclosing(ppr, depth + 1)?;
                if e != ps_ro {
                    return Ok(ps_ro);
                }
                let Encl::Ring(psr) = ps_ro else { return Err(TYPE_ERROR.into()) };
                return self.enclosing(psr, depth + 1);
            }
            prev_seg = self.prev_in_result(pps)?;
            pp = match prev_seg {
                Some(p) => self.prev_in_result(p)?,
                None => None,
            };
            guard += 1;
            if guard > self.segs.len() + 2 {
                return Err(DEEP.into());
            }
        }
    }

    fn ring_geom(&mut self, r: usize) -> Result<Option<Ring>, String> {
        let evs = self.outs[r].events.clone();
        let mut prev = self.ev_xy(*evs.first().ok_or(TYPE_ERROR)?);
        let mut points = vec![prev];
        for i in 1..evs.len().saturating_sub(1) {
            let pt = self.ev_xy(evs[i]);
            let next = self.ev_xy(evs[i + 1]);
            if compare_vector_angles(pt, prev, next) == 0 {
                continue;
            }
            points.push(pt);
            prev = pt;
        }
        if points.len() == 1 {
            return Ok(None);
        }
        let (pt, next) = (points[0], points[1]);
        if compare_vector_angles(pt, prev, next) == 0 {
            points.remove(0);
        }
        points.push(points[0]);
        if !self.is_exterior(r, 0)? {
            points.reverse();
        }
        Ok(Some(points.into_iter().map(|p| [p.0, p.1]).collect()))
    }

    fn compose_polys(&mut self, rings: &[usize]) -> Result<Vec<usize>, String> {
        let mut polys = Vec::new();
        for &ring in rings {
            if self.outs[ring].poly.is_some() {
                continue;
            }
            if self.is_exterior(ring, 0)? {
                polys.push(self.new_poly_out(ring));
            } else {
                let Encl::Ring(enc) = self.enclosing(ring, 0)? else { return Err(TYPE_ERROR.into()) };
                if self.outs[enc].poly.is_none() {
                    polys.push(self.new_poly_out(enc));
                }
                let p = self.outs[enc].poly.unwrap();
                self.pouts[p].ints.push(ring);
                self.outs[ring].poly = Some(p);
            }
        }
        Ok(polys)
    }

    fn new_poly_out(&mut self, ext: usize) -> usize {
        self.pouts.push(PolyOut { ext, ints: Vec::new() });
        let id = self.pouts.len() - 1;
        self.outs[ext].poly = Some(id);
        id
    }

    fn ring_in(&mut self, ring: &[[f64; 2]], poly: usize, exterior: bool, segs: &mut Vec<usize>) -> Result<BBox, String> {
        if ring.is_empty() {
            return Err(INVALID.into());
        }
        let rid = self.rings.len();
        self.rings.push(RingIn { poly, exterior });
        let first = self.round(ring[0][0], ring[0][1]);
        let f = self.xy(first);
        let mut bbox = BBox { ll: f, ur: f };
        let mut prev = first;
        for p in &ring[1..] {
            let point = self.round(p[0], p[1]);
            let (x, y) = self.xy(point);
            let pv = self.xy(prev);
            if x == pv.0 && y == pv.1 {
                continue;
            }
            segs.push(self.from_ring(prev, point, rid)?);
            if x < bbox.ll.0 {
                bbox.ll.0 = x;
            }
            if y < bbox.ll.1 {
                bbox.ll.1 = y;
            }
            if x > bbox.ur.0 {
                bbox.ur.0 = x;
            }
            if y > bbox.ur.1 {
                bbox.ur.1 = y;
            }
            prev = point;
        }
        let pv = self.xy(prev);
        if f.0 != pv.0 || f.1 != pv.1 {
            segs.push(self.from_ring(prev, first, rid)?);
        }
        Ok(bbox)
    }
}

fn split_safely(w: &mut World, queue: &mut Splay<usize>, tree: &mut Splay<usize>, seg: usize, pt: usize) -> Result<Vec<usize>, String> {
    tree.remove(seg, &mut |a, b| w.seg_compare(a, b));
    let r = w.segs[seg].r;
    queue.remove(r, &mut |a, b| w.ev_compare(a, b));
    let mut ne = w.split(seg, pt)?;
    ne.push(r);
    if w.segs[seg].consumed.is_none() {
        tree.add(seg, &mut |a, b| w.seg_compare(a, b));
    }
    Ok(ne)
}

fn process(w: &mut World, queue: &mut Splay<usize>, tree: &mut Splay<usize>, segments: &mut Vec<usize>, ev: usize) -> Result<Vec<usize>, String> {
    let seg = w.evs[ev].seg;
    let mut out = Vec::new();
    if w.evs[ev].consumed.is_some() {
        if w.evs[ev].left {
            let o = w.evs[ev].other;
            queue.remove(o, &mut |a, b| w.ev_compare(a, b));
        } else {
            tree.remove(seg, &mut |a, b| w.seg_compare(a, b));
        }
        return Ok(out);
    }
    let node = if w.evs[ev].left {
        Some(tree.add(seg, &mut |a, b| w.seg_compare(a, b)))
    } else {
        tree.find(seg, &mut |a, b| w.seg_compare(a, b))
    };
    let Some(node) = node else {
        let (l, r) = (w.lp(seg), w.rp(seg));
        return Err(format!(
            "Unable to find segment # [{}, {}] -> [{}, {}] in SweepLine tree.",
            js_num(l.0),
            js_num(l.1),
            js_num(r.0),
            js_num(r.1)
        ));
    };
    let (mut prev_node, mut next_node) = (node, node);
    // Bei fast gleichen Punkten kann die Reihenfolge im Baum widersprüchlich werden, und die Suche nach dem Nachbarn läuft für
    // immer im Kreis (das Programm hinge). Mehr Schritte, als der Baum Kanten hat, gibt es sonst nie
    let mut left = 2 * tree.size + 2;
    let mut step = || {
        left -= 1;
        if left == 0 { Err("Infinite loop when looking for the next segment in the SweepLine tree.".to_string()) } else { Ok(()) }
    };
    let prev_seg = loop {
        step()?;
        match tree.prev(prev_node, &mut |a, b| w.seg_compare(a, b)) {
            None => break None,
            Some(n) => {
                prev_node = n;
                let k = tree.key(n);
                if w.segs[k].consumed.is_none() {
                    break Some(k);
                }
            }
        }
    };
    let next_seg = loop {
        step()?;
        match tree.next(next_node, &mut |a, b| w.seg_compare(a, b)) {
            None => break None,
            Some(n) => {
                next_node = n;
                let k = tree.key(n);
                if w.segs[k].consumed.is_none() {
                    break Some(k);
                }
            }
        }
    };
    if w.evs[ev].left {
        let mut prev_split = None;
        if let Some(ps) = prev_seg {
            if let Some(pi) = w.get_intersection(ps, seg) {
                let p = w.xy(pi);
                if !w.is_endpoint(seg, p) {
                    prev_split = Some(pi);
                }
                if !w.is_endpoint(ps, p) {
                    out.extend(split_safely(w, queue, tree, ps, pi)?);
                }
            }
        }
        let mut next_split = None;
        if let Some(ns) = next_seg {
            if let Some(ni) = w.get_intersection(ns, seg) {
                let p = w.xy(ni);
                if !w.is_endpoint(seg, p) {
                    next_split = Some(ni);
                }
                if !w.is_endpoint(ns, p) {
                    out.extend(split_safely(w, queue, tree, ns, ni)?);
                }
            }
        }
        if prev_split.is_some() || next_split.is_some() {
            let my = match (prev_split, next_split) {
                (None, Some(n)) => n,
                (Some(p), None) => p,
                (Some(p), Some(n)) => {
                    if cmp_xy(w.xy(p), w.xy(n)) <= 0 {
                        p
                    } else {
                        n
                    }
                }
                (None, None) => unreachable!(),
            };
            let r = w.segs[seg].r;
            queue.remove(r, &mut |a, b| w.ev_compare(a, b));
            out.push(r);
            out.extend(w.split(seg, my)?);
        }
        if !out.is_empty() {
            tree.remove(seg, &mut |a, b| w.seg_compare(a, b));
            out.push(ev);
        } else {
            segments.push(seg);
            w.segs[seg].prev = prev_seg;
        }
    } else {
        if let (Some(ps), Some(ns)) = (prev_seg, next_seg) {
            if let Some(i) = w.get_intersection(ps, ns) {
                let p = w.xy(i);
                if !w.is_endpoint(ps, p) {
                    out.extend(split_safely(w, queue, tree, ps, i)?);
                }
                if !w.is_endpoint(ns, p) {
                    out.extend(split_safely(w, queue, tree, ns, i)?);
                }
            }
        }
        tree.remove(seg, &mut |a, b| w.seg_compare(a, b));
    }
    Ok(out)
}

/// So nah beieinander gelten Koordinaten als gleich (Zeichen-Einheiten). Die Bibliothek verbindet nur Werte, die sich in der
/// letzten Stelle unterscheiden; nach Drehen und Verschieben sind es schnell ein paar Stellen mehr. Dann steht eine
/// senkrechte Kante „ein wenig“ schräg, und die Rechnung bricht ab oder lässt still ein Stück weg
const NEAR: f64 = 1e-9;

/// Flächen verknüpfen. `geoms`: jede Geometrie schon als MultiPolygon (ein Polygon hat das Fenster in eine Liste gepackt).
/// Es zählt genau das Ergebnis der Bibliothek, solange es stimmt. Nur wenn fast gleiche Koordinaten dabei waren oder schräge
/// Kanten aufeinander liegen, rechnet ein zweiter Weg nach. Sind sich die zwei nicht einig oder brach einer ab, stimmen
/// mehrere Wege ab (`vote`)
pub fn run(op: Op, geoms: &[Multi]) -> Result<Multi, String> {
    let (first, close) = run_near(op, geoms, 0.0);
    // kaputte und viel zu große Eingaben („queue size too big“) werden mit anderen Punkten nicht besser
    if !close && first.is_ok() && !shared_slant(geoms) || first.as_ref().is_err_and(|e| e == INVALID || e.contains(" too ")) {
        return first;
    }
    vote(op, geoms, first)
}

/// so viel dürfen sich die Flächen zweier Läufe unterscheiden (Rechenreste entlang der Kanten)
const SAME_AREA: f64 = 1e-3;

/// Derselbe Auftrag auf mehreren Wegen: wie die Bibliothek (schon gerechnet), so gedreht, dass die meisten Kanten
/// gerade liegen, mit `NEAR` und mit gerundeten Punkten (höchstens ein halbes Tausendstel daneben). Ein Weg, der ein Stück
/// verliert, steht mit seiner Fläche allein da: Es gilt das erste Ergebnis, dem die meisten anderen recht geben
fn vote(op: Op, geoms: &[Multi], first: Result<Multi, String>) -> Result<Multi, String> {
    let each = |f: &dyn Fn([f64; 2]) -> [f64; 2]| -> Vec<Multi> { geoms.iter().map(|m| turned(m, f)).collect() };
    // Länge aller Kanten: so weit wandert der Rand beim Runden
    let edge: f64 = geoms.iter().flatten().flatten().flat_map(|r| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]))).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
    let (mut err, mut all): (String, Vec<(Multi, f64, f64, usize)>) = (String::new(), vec![]);
    let mut add = |r: Result<Multi, String>, slack: f64| -> bool {
        let m = match r {
            Ok(m) => m,
            Err(e) => {
                if err.is_empty() {
                    err = e;
                }
                return false;
            }
        };
        let (a, slack, mut agree) = (area(&m), slack + SAME_AREA, 0);
        for o in all.iter_mut().filter(|o| (o.1 - a).abs() <= slack + o.2) {
            o.3 += 1;
            agree += 1;
        }
        all.push((m, a, slack, agree));
        agree > 0 && (all.len() == 2 || agree > 1)
    };
    add(first, 0.0);
    let straight = || {
        let a = main_angle(geoms)?;
        let (c, s) = (cos(a), sin(a));
        let g = each(&|q| [q[0] * c + q[1] * s, q[1] * c - q[0] * s]);
        Some(run_near(op, &g, NEAR).0.map(|m| turned(&m, &|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c])))
    };
    // der gedrehte Weg zuerst: er rechnet mit ganz anderen Zahlen und macht kaum denselben Fehler wie die Bibliothek
    let ways: [&dyn Fn() -> Option<Result<Multi, String>>; 2] = [&straight, &|| Some(run_near(op, geoms, NEAR).0)];
    let done = ways.iter().any(|w| w().is_some_and(|r| add(r, 0.0)));
    if !done {
        let _ = [1e6, 1e5, 1e4, 1e3].into_iter().any(|g: f64| add(run_near(op, &each(&|q| q.map(|v| (v * g).round() / g)), NEAR).0, edge * 0.5 / g));
    }
    let best = all.iter().map(|o| o.3).max();
    all.into_iter().find(|o| Some(o.3) == best).map(|o| o.0).ok_or(err)
}

/// Liegen schräge Kanten zweier Ringe auf derselben Geraden? Ob ein Punkt „auf“ so einer Kante liegt, entscheidet in der
/// Bibliothek die letzte Stelle – dabei geht selten ein Stück verloren, ohne dass sie es merkt
fn shared_slant(geoms: &[Multi]) -> bool {
    let mut all: Vec<(f64, f64, usize)> = vec![];
    for (k, r) in geoms.iter().flatten().flatten().enumerate() {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            if dx != 0.0 && dy != 0.0 {
                // Richtung ohne Vorzeichen und Abstand der Geraden vom Nullpunkt
                let (len, up) = (dx.hypot(dy), dy.signum());
                all.push((atan2(dy * up, dx * up), (a[0] * dy - a[1] * dx) * up / len, k));
            }
        }
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.chunk_by_mut(|a, b| b.0 - a.0 < 1e-9).any(|g| {
        g.sort_by(|a, b| a.1.total_cmp(&b.1));
        g.windows(2).any(|w| w[0].2 != w[1].2 && w[1].1 - w[0].1 < 1e-6)
    })
}

fn turned(m: &Multi, f: &dyn Fn([f64; 2]) -> [f64; 2]) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| f(*q)).collect()).collect()).collect()
}

/// Winkel (bis 90°), in dem oder quer zu dem die meisten Kanten liegen; None, wenn das schon waagerecht und senkrecht ist
fn main_angle(geoms: &[Multi]) -> Option<f64> {
    const STEP: f64 = 1e-6;
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut sums: std::collections::BTreeMap<i64, (f64, f64)> = Default::default();
    for r in geoms.iter().flatten().flatten() {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let (len, t) = (dx.hypot(dy), atan2(dy, dx).rem_euclid(quarter));
            if len > 1e-6 {
                let e = sums.entry((t / STEP).round() as i64).or_insert((0.0, t));
                e.0 += len;
            }
        }
    }
    let t = sums.values().fold((0.0, 0.0), |m, v| if v.0 > m.0 { *v } else { m }).1;
    (t > STEP && t < quarter - STEP).then_some(t)
}

/// Fläche: Außenringe ohne ihre Löcher
fn area(m: &Multi) -> f64 {
    let one = |r: &Ring| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0;
    m.iter().filter(|p| !p.is_empty()).map(|p| one(&p[0]) - p[1..].iter().map(one).sum::<f64>()).sum()
}

/// Ein Lauf wie in der Bibliothek; `near`: so nah beieinander gelten Koordinaten als gleich (0 = genau wie die Bibliothek).
/// Dazu, ob es Koordinaten gab, die fast gleich sind und trotzdem getrennt blieben
fn run_near(op: Op, geoms: &[Multi], near: f64) -> (Result<Multi, String>, bool) {
    let mut w = World::new(op, near);
    let r = sweep(&mut w, op, geoms);
    (r, w.rx.close || w.ry.close)
}

/// Operation.run der Bibliothek
fn sweep(w: &mut World, op: Op, geoms: &[Multi]) -> Result<Multi, String> {
    // MultiPolyIn: Ringe runden und Kanten bauen
    let mut mps: Vec<(usize, BBox, Vec<usize>)> = Vec::new();
    for (gi, g) in geoms.iter().enumerate() {
        let mp = w.mp_subject.len();
        w.mp_subject.push(gi == 0);
        let mut bbox = BBox { ll: (f64::INFINITY, f64::INFINITY), ur: (f64::NEG_INFINITY, f64::NEG_INFINITY) };
        let mut segs = Vec::new();
        for poly in g {
            let pid = w.poly_mp.len();
            w.poly_mp.push(mp);
            let Some(ext) = poly.first() else { return Err(INVALID.into()) };
            let mut pb = w.ring_in(ext, pid, true, &mut segs)?;
            for ring in &poly[1..] {
                let rb = w.ring_in(ring, pid, false, &mut segs)?;
                if rb.ll.0 < pb.ll.0 {
                    pb.ll.0 = rb.ll.0;
                }
                if rb.ll.1 < pb.ll.1 {
                    pb.ll.1 = rb.ll.1;
                }
                if rb.ur.0 > pb.ur.0 {
                    pb.ur.0 = rb.ur.0;
                }
                if rb.ur.1 > pb.ur.1 {
                    pb.ur.1 = rb.ur.1;
                }
            }
            if pb.ll.0 < bbox.ll.0 {
                bbox.ll.0 = pb.ll.0;
            }
            if pb.ll.1 < bbox.ll.1 {
                bbox.ll.1 = pb.ll.1;
            }
            if pb.ur.0 > bbox.ur.0 {
                bbox.ur.0 = pb.ur.0;
            }
            if pb.ur.1 > bbox.ur.1 {
                bbox.ur.1 = pb.ur.1;
            }
        }
        mps.push((mp, bbox, segs));
    }
    w.num_mp = mps.len();
    if op == Op::Difference && !mps.is_empty() {
        let subject = mps[0].1;
        let mut i = 1;
        while i < mps.len() {
            if bbox_overlap(mps[i].1, subject).is_some() {
                i += 1;
            } else {
                mps.remove(i);
            }
        }
    }
    if op == Op::Intersection {
        for i in 0..mps.len() {
            for j in i + 1..mps.len() {
                if bbox_overlap(mps[i].1, mps[j].1).is_none() {
                    return Ok(Vec::new());
                }
            }
        }
    }
    // Kantenenden in die Warteschlange
    let mut queue: Splay<usize> = Splay::new();
    for (_, _, segs) in &mps {
        for &s in segs {
            for e in [w.segs[s].l, w.segs[s].r] {
                queue.insert(e, &mut |a, b| w.ev_compare(a, b));
                if queue.size > MAX_QUEUE {
                    return Err("Infinite loop when putting segment endpoints in a priority queue (queue size too big).".into());
                }
            }
        }
    }
    // Sweep-Linie
    let mut tree: Splay<usize> = Splay::new();
    let mut segments: Vec<usize> = Vec::new();
    let mut prev_size = queue.size;
    let mut node = queue.pop(&mut |a, b| w.ev_compare(a, b));
    while let Some(evt) = node {
        if queue.size == prev_size {
            let s = evt_seg(w, evt);
            let (p, l, r) = (w.ev_xy(evt), w.lp(s), w.rp(s));
            return Err(format!(
                "Unable to pop() {} SweepEvent [{}, {}] from segment # [{}, {}] -> [{}, {}] from queue.",
                if w.evs[evt].left { "left" } else { "right" },
                js_num(p.0),
                js_num(p.1),
                js_num(l.0),
                js_num(l.1),
                js_num(r.0),
                js_num(r.1)
            ));
        }
        if queue.size > MAX_QUEUE {
            return Err("Infinite loop when passing sweep line over endpoints (queue size too big).".into());
        }
        if segments.len() > MAX_SEGMENTS {
            return Err("Infinite loop when passing sweep line over endpoints (too many sweep line segments).".into());
        }
        let new_events = process(w, &mut queue, &mut tree, &mut segments, evt)?;
        for e in new_events {
            if w.evs[e].consumed.is_none() {
                queue.insert(e, &mut |a, b| w.ev_compare(a, b));
            }
        }
        prev_size = queue.size;
        node = queue.pop(&mut |a, b| w.ev_compare(a, b));
    }
    // Ergebnis zusammensetzen
    let rings = w.factory(&segments)?;
    let polys = w.compose_polys(&rings)?;
    let mut geom = Vec::new();
    for p in polys {
        let ext = w.pouts[p].ext;
        let Some(eg) = w.ring_geom(ext)? else { continue };
        let mut pg = vec![eg];
        for k in 0..w.pouts[p].ints.len() {
            let ring = w.pouts[p].ints[k];
            if let Some(g) = w.ring_geom(ring)? {
                pg.push(g);
            }
        }
        geom.push(pg);
    }
    Ok(geom)
}

fn evt_seg(w: &World, e: usize) -> usize {
    w.evs[e].seg
}

// =====================================================================
// Aufruf aus dem Fenster: Rohdaten (polyClipRust.ts)
// =====================================================================

#[derive(Deserialize)]
struct Call {
    op: String,
    /// je Geometrie, je Polygon die Anzahl Punkte jedes Rings
    geoms: Vec<Vec<Vec<usize>>>,
}

#[derive(Deserialize)]
struct Head {
    calls: Vec<Call>,
}

fn result_json(r: &Result<Multi, String>) -> Value {
    match r {
        Ok(m) => json!({ "ok": m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| json!([q[0], q[1]])).collect::<Vec<_>>()).collect::<Vec<_>>()).collect::<Vec<_>>() }),
        Err(e) => json!({ "err": e }),
    }
}

/// Kopf (4 Byte Länge, JSON) und dann alle Koordinaten als f64; Antwort je Aufruf {ok} oder {err}
pub fn run_body(body: &[u8]) -> Result<Value, String> {
    let hl = u32::from_le_bytes(body.get(..4).ok_or("short body")?.try_into().map_err(|_| "short body")?) as usize;
    let head: Head = serde_json::from_slice(body.get(4..4 + hl).ok_or("short body")?).map_err(|e| e.to_string())?;
    let data = body.get(4 + hl..).ok_or("short body")?;
    if data.len() % 8 != 0 {
        return Err("coordinates are not whole f64".into());
    }
    let nums: Vec<f64> = data.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let mut at = 0usize;
    let mut out = Vec::new();
    for call in &head.calls {
        let op = Op::parse(&call.op).ok_or("unknown operation")?;
        let mut geoms: Vec<Multi> = Vec::new();
        for g in &call.geoms {
            let mut mp = Vec::new();
            for p in g {
                let mut poly = Vec::new();
                for &n in p {
                    let end = at.checked_add(n * 2).ok_or("too big")?;
                    let pts = nums.get(at..end).ok_or("short body")?;
                    poly.push(pts.chunks_exact(2).map(|c| [c[0], c[1]]).collect::<Ring>());
                    at = end;
                }
                mp.push(poly);
            }
            geoms.push(mp);
        }
        out.push(result_json(&run_near(op, &geoms, 0.0).0));
    }
    if at != nums.len() {
        return Err(format!("{} coordinates left over", nums.len() - at));
    }
    Ok(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn base64(s: &str) -> Vec<u8> {
        let val = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        } as u32;
        let mut out = Vec::with_capacity(s.len() / 4 * 3);
        for q in s.as_bytes().chunks(4) {
            let pad = q.iter().filter(|&&c| c == b'=').count();
            let n = q.iter().fold(0u32, |a, &c| (a << 6) | if c == b'=' { 0 } else { val(c) });
            out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
        }
        out
    }

    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            // nur + − · / und Wurzel: Rust rechnet bit für bit wie JavaScript, also ohne Toleranz
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!(x == y, "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn orient2d_like_robust_predicates() {
        // Werte aus robust-predicates (node): fast auf einer Linie, genau auf einer Linie, deutlich daneben
        assert_eq!(orient2d(0.0, 0.0, 1.0, 1.0, 2.0, 2.0), 0.0);
        assert!(orient2d(0.0, 0.0, 1.0, 0.0, 0.0, 1.0) < 0.0);
        assert!(orient2d(0.1, 0.1, 0.3, 0.3, 0.7, 0.70000000000000001) == 0.0);
        let v = orient2d(0.5, 0.5, 12.0, 12.0, 24.0, 24.000000000000004);
        assert!(v != 0.0);
    }

    /// an edge that is upright except for the last digits: the library leaves out the second slot without a word
    #[test]
    fn a_slot_is_not_lost_because_of_the_last_digits() {
        let part: Multi = vec![vec![vec![[0.0, -64.14041320523856], [82.44430061401528, 134.375], [-82.44430061401525, 134.375]]]];
        let up = |x: f64, d: f64| -> Multi { vec![vec![vec![[x, 55.61000000000001], [x + d, 146.575], [x + d - 5.1, 146.575], [x - 5.1, 55.61000000000001]]]] };
        let side: Multi = vec![vec![vec![[-12.515115232453493, 2.550000000000001], [-38.83778808113372, 2.5500000000000047], [-38.83778808113372, -2.549999999999995], [-12.515115232453493, -2.5499999999999985]]]];
        let crooked = [part.clone(), vec![vec![vec![[2.5500000000000034, 55.61000000000001], [2.5500000000000087, 146.575], [-2.549999999999991, 146.575], [-2.5499999999999963, 55.61000000000001]]]], side.clone()];
        let straight = [part, up(2.55, 0.0), side];
        let want = area(&run(Op::Difference, &straight).unwrap());
        assert!((area(&run(Op::Difference, &crooked).unwrap()) - want).abs() < 1e-6);
        // the library itself: a whole slot is missing
        assert!(area(&run_near(Op::Difference, &crooked, 0.0).0.unwrap()) - want > 50.0);
    }

    /// as long as the library is right, its result stays exactly the same, also with nearly equal corners
    #[test]
    fn a_right_result_stays_point_for_point() {
        let bar = |mid: [f64; 2], a: f64| -> Multi { vec![vec![[[-30.0, -5.0], [30.0, -5.0], [30.0, 5.0], [-30.0, 5.0]].iter().map(|q: &[f64; 2]| [mid[0] + q[0] * a.cos() - q[1] * a.sin(), mid[1] + q[0] * a.sin() + q[1] * a.cos()]).collect()]] };
        let mut close = 0;
        for k in 0..60 {
            // a bar, one across it and one turned round that makes it 20 longer: 80 × 10 + 60 × 10 − 10 × 10
            let a = f64::from(k) * 15f64.to_radians();
            let g = [bar([0.0, 0.0], a), bar([0.0, 0.0], a + std::f64::consts::FRAC_PI_2), bar([-20.0 * a.cos(), -20.0 * a.sin()], a + std::f64::consts::PI)];
            let all = run(Op::Union, &g).unwrap();
            assert!((area(&all) - 1300.0).abs() < 1e-3, "{k}: {}", area(&all));
            let (first, c) = run_near(Op::Union, &g, 0.0);
            if let Some(first) = first.ok().filter(|m| (area(m) - 1300.0).abs() < 1e-6) {
                close += usize::from(c);
                assert_eq!(all, first, "{k}");
            }
        }
        assert!(close > 5, "{close}");
    }

    /// rectangles on a 5 mm grid, all turned together: many slanted edges lie on top of each other. The library gives up
    /// or returns a wrong area without noticing, sometimes two ways make the same mistake
    #[test]
    fn slanted_edges_on_top_of_each_other_lose_nothing() {
        let cases: [(Op, f64, &[[i32; 4]]); 4] = [
            (Op::Union, 7.0, &[[6, 0, 8, 6], [9, 7, 13, 13], [4, 8, 10, 13], [2, 8, 4, 9]]),
            (Op::Difference, 8.0, &[[7, 3, 9, 4], [0, 5, 6, 12], [7, 2, 10, 10], [0, 7, 5, 15]]),
            (Op::Union, 13.0, &[[9, 6, 15, 8], [2, 9, 4, 10], [3, 6, 4, 9], [8, 6, 10, 8], [9, 1, 12, 6]]),
            (Op::Difference, 41.0, &[[0, 1, 5, 6], [2, 5, 7, 6], [6, 6, 7, 13], [7, 7, 8, 10], [3, 7, 10, 12], [8, 5, 10, 9], [1, 6, 3, 9]]),
        ];
        for (op, deg, boxes) in cases {
            for more in 0..90 {
                let (sin, cos) = (deg + f64::from(more)).to_radians().sin_cos();
                let g: Vec<Multi> = boxes.iter().map(|q| {
                    let [x0, y0, x1, y1] = q.map(|v| f64::from(v) * 5.0);
                    vec![vec![[[x0, y0], [x1, y0], [x1, y1], [x0, y1]].iter().map(|p: &[f64; 2]| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]).collect()]]
                }).collect();
                let inside = |q: &[i32; 4], x: i32, y: i32| x >= q[0] && x < q[2] && y >= q[1] && y < q[3];
                let cells = (0..400).filter(|i| {
                    let mut all = boxes.iter().map(|q| inside(q, i % 20, i / 20));
                    if op == Op::Union { all.any(|v| v) } else { all.next().unwrap() && !all.any(|v| v) }
                }).count();
                let got = area(&run(op, &g).unwrap());
                assert!((got - cells as f64 * 25.0).abs() < 1e-3, "{op:?} {deg}+{more}: {got} instead of {}", cells * 25);
            }
        }
    }

    /// edges that cross so badly that the library gives up
    #[test]
    fn a_calculation_that_gives_up_is_tried_again() {
        let tri = |p: &[[f64; 2]]| -> Multi { vec![vec![p.to_vec()]] };
        let g = [
            tri(&[[-18.938386898483728, 52.223183780033594], [-16.245913682726876, 65.23130803611942], [-32.82453033755212, 45.733895522835354]]),
            tri(&[[-7.221837665983807, 278.70816181718106], [-111.2580012703613, 148.9703308888191], [45.017113256983805, 23.65404291081893]]),
            tri(&[[-30.027733678227484, 51.9489935210075], [-41.822396689043735, -13.228346456849993], [120.07882452819678, 21.95048757516658], [2.7769192717929987, 64.92623361621382]]),
        ];
        assert!(run_near(Op::Union, &g, 0.0).0.is_err() && run_near(Op::Union, &g, NEAR).0.is_err());
        let all = run(Op::Union, &g).unwrap();
        // union = the sum without what two or all three have in common
        let both = |i: usize, j: usize| area(&run(Op::Intersection, &[g[i].clone(), g[j].clone()]).unwrap());
        let want = g.iter().map(area).sum::<f64>() - both(0, 1) - both(0, 2) - both(1, 2) + area(&run(Op::Intersection, &g).unwrap());
        assert!((area(&all) - want).abs() < 0.2, "{} {want}", area(&all));
        // broken input stays an error
        assert_eq!(run(Op::Union, &[vec![vec![]]]), Err(INVALID.into()));
    }

    #[test]
    fn same_polygon_clipping_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("polyclip-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 100);
        let (mut calls, mut errs, mut orients) = (0, 0, 0);
        for c in &cases {
            if let Some(list) = c.get("orient") {
                // orient2d allein: Werte aus robust-predicates (node), auch die genaue Rechnung bei fast geraden Linien
                for v in list.as_array().unwrap() {
                    let a: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                    assert_eq!(orient2d(a[0], a[1], a[2], a[3], a[4], a[5]), a[6], "orient2d {a:?}");
                    orients += 1;
                }
                continue;
            }
            let got = run_body(&base64(c["body"].as_str().unwrap())).unwrap();
            same(&got, &c["want"], &format!("{}", c["name"]));
            for r in got.as_array().unwrap() {
                calls += 1;
                errs += usize::from(r.get("err").is_some());
            }
        }
        assert!(orients >= 400);
        println!("{} cases, {calls} operations ({errs} with an error) and {orients} orient2d the same as polygon-clipping", cases.len());
    }
}
