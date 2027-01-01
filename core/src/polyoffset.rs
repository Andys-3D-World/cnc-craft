//! KONTUR-VERSATZ (Zwilling von src/polyOffset.ts): Werkzeugradius-Korrektur für geschlossene Konturen
//!
//!   1. Jede Kante um d verschieben; an Ecken mit Lücke einen Bogen einfügen.
//!   2. Alle Selbst-Kreuzungen suchen und die Linie dort aufteilen.
//!   3. Nur die Stücke behalten, die überall mindestens |d| von der Originalkontur entfernt sind.
//! Dazu: Fläche, Punkt-in-Kontur und das Vereinfachen von Konturen und Linien (Douglas-Peucker).
//!
//! Die Rechnung folgt dem TypeScript Schritt für Schritt. Geprüft mit denselben Fällen auf beiden Seiten:
//! tests/fixtures/polyoffset-cases.json und polyoffset-expected.json (tests/polyOffsetRust.test.ts und die Tests unten).
//! Die Bögen brauchen Sinus und Kosinus (jsmath.rs) – dort kann die letzte Stelle anders sein als im Fenster,
//! darum wird mit einer kleinen Toleranz verglichen (gleiche Konturen, gleiche Punktzahl, Lage auf 1e-9 mm).
//!
//! Noch nicht gerufen: der Fräs-G-Code (cam.ts, pocket.ts, vcarve.ts) entsteht im Fenster und kann dort nicht auf
//! eine Antwort von hier warten. Zieht dieser Teil um, ruft er die Funktionen direkt.
#![allow(dead_code)]

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;

pub type P = [f64; 2];

pub fn polygon_area(pts: &[P]) -> f64 {
    let mut a = 0.0;
    let n = pts.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += pts[j][0] * pts[i][1] - pts[i][0] * pts[j][1];
        j = i;
    }
    a / 2.0
}

pub fn point_in_poly(px: f64, py: f64, poly: &[P]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (xi, yi, xj, yj) = (poly[i][0], poly[i][1], poly[j][0], poly[j][1]);
        if ((yi > py) != (yj > py)) && (px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `polygon`: geschlossene Kontur in mm (letzter Punkt != erster Punkt). `d` > 0 nach außen, < 0 nach innen.
/// `arc_tol`: größte Abweichung der Bögen in mm (im TypeScript 0,01, wenn nichts angegeben ist).
/// Antwort: Konturen, gegen den Uhrzeigersinn; keine, wenn das Werkzeug zu dick für die Form ist.
pub fn offset_polygon(polygon: &[P], d: f64, arc_tol: f64) -> Vec<Vec<P>> {
    if let Some(res) = slow_known(polygon, d, arc_tol) {
        return res;
    }
    let res = offset_once(polygon, d, arc_tol);
    if d.abs() < 1e-9 {
        return res;
    }
    if !res.is_empty() && complete(polygon, d, arc_tol, &res) {
        return without_doubles(polygon, d, arc_tol, res);
    }
    let mut again = offset_again(polygon, d, arc_tol, !res.is_empty());
    if again.is_empty() {
        again = res;
    }
    again = without_doubles(polygon, d, arc_tol, again);
    slow_keep(polygon, d, arc_tol, &again);
    again
}

/// Nur der schnelle Weg: None, wenn dabei etwas fehlt. Wer es mit einem Tausendstel mehr noch einmal versuchen kann, ist damit
/// viel schneller fertig als mit der gründlichen Suche
pub fn offset_quick(polygon: &[P], d: f64, arc_tol: f64) -> Option<Vec<Vec<P>>> {
    let res = offset_once(polygon, d, arc_tol);
    let b = polygon.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [mn(b[0], q[0]), mn(b[1], q[1]), mx(b[2], q[0]), mx(b[3], q[1])]);
    // so schmal, dass nichts übrig bleibt
    let gone = d < 0.0 && res.is_empty() && mn(b[2] - b[0], b[3] - b[1]) <= -2.0 * d;
    if gone || d.abs() < 1e-9 {
        return Some(res);
    }
    (!res.is_empty() && complete(polygon, d, arc_tol, &res)).then(|| without_doubles(polygon, d, arc_tol, res))
}

/// So nah neben einer größeren Bahn (in Bogen-Toleranzen) ist ein Ring überflüssig
const BESIDE: f64 = 3.0;
/// Zittrige Umrisse (nachgezeichnete Bilder) lassen neben der richtigen Bahn Reste übrig: Eingefügte Bögen dürfen etwas zu nah am
/// Rand liegen, und was davon nicht gebraucht wird, schließt sich zu haarfeinen Ringen. Selten läuft ein Ring auch mehrmals herum.
/// Beides fällt weg, wenn es überall dicht neben einer Bahn liegt, die bleibt: Dort ist das Werkzeug ohnehin. Alles andere bleibt,
/// wie es ist, auch die Reihenfolge. Fehlt danach etwas, gilt das Ergebnis von vorher
fn without_doubles(polygon: &[P], d: f64, arc_tol: f64, rings: Vec<Vec<P>>) -> Vec<Vec<P>> {
    let near = BESIDE * arc_tol;
    let once: Vec<Option<Vec<P>>> = rings.iter().map(|r| one_round(r, near)).collect();
    let cut = once.iter().any(Option::is_some);
    if rings.len() < 2 && !cut {
        return rings;
    }
    let list: Vec<&[P]> = rings.iter().zip(&once).map(|(r, o)| o.as_deref().unwrap_or(r)).collect();
    // die größten zuerst: Nur neben einem größeren fällt ein Ring weg
    let mut order: Vec<(f64, usize)> = list.iter().enumerate().map(|(i, r)| (polygon_area(r), i)).collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(&[P], [f64; 4])> = Vec::with_capacity(list.len());
    let mut keep = vec![true; list.len()];
    for (_, i) in order {
        if beside(list[i], &kept, near) {
            keep[i] = false;
        } else {
            kept.push((list[i], around(list[i], near)));
        }
    }
    if !cut && keep.iter().all(|k| *k) {
        return rings;
    }
    let out: Vec<Vec<P>> = list.iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| r.to_vec()).collect();
    if complete(polygon, d, arc_tol, &out) {
        out
    } else {
        rings
    }
}
/// Kasten um alle Punkte, rundherum `more` größer
fn around(r: &[P], more: f64) -> [f64; 4] {
    let b = r.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [mn(b[0], q[0]), mn(b[1], q[1]), mx(b[2], q[0]), mx(b[3], q[1])]);
    [b[0] - more, b[1] - more, b[2] + more, b[3] + more]
}
/// Liegt die geschlossene Linie `r` überall höchstens `near` neben einer der anderen (je mit Kasten aus `around`)?
fn beside(r: &[P], others: &[(&[P], [f64; 4])], near: f64) -> bool {
    let close = |p: P| {
        others.iter().any(|(o, b)| {
            p[0] >= b[0] && p[1] >= b[1] && p[0] <= b[2] && p[1] <= b[3] && (0..o.len()).any(|k| seg_dist(p[0], p[1], o[k], o[(k + 1) % o.len()]) <= near)
        })
    };
    !others.is_empty()
        && (0..r.len()).all(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            // auch zwischen den Ecken nachsehen
            let n = (hypot2(b[0] - a[0], b[1] - a[1]) / (10.0 * near)).ceil().clamp(1.0, 1e5) as usize;
            (0..n).all(|k| {
                let t = k as f64 / n as f64;
                close([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
            })
        })
}
/// Wie oft läuft der Ring herum? Gezählt neben der längsten Strecke jedes Drittels, ein Stück links davon (innen)
fn rounds(r: &[P], inside: f64) -> i32 {
    let n = r.len();
    let end = |i: usize| r[(i + 1) % n];
    let long = |i: usize| (end(i)[0] - r[i][0]).powi(2) + (end(i)[1] - r[i][1]).powi(2);
    (0..3)
        .filter_map(|k| (k * n / 3..(k + 1) * n / 3).max_by(|&i, &j| long(i).total_cmp(&long(j))))
        .filter(|&i| long(i) > 1e-12)
        .map(|i| {
            let (a, b, l) = (r[i], end(i), long(i).sqrt());
            let (x, y) = ((a[0] + b[0]) / 2.0 - (b[1] - a[1]) / l * inside, (a[1] + b[1]) / 2.0 + (b[0] - a[0]) / l * inside);
            (0..n)
                .filter(|&k| (r[k][1] > y) != (end(k)[1] > y) && r[k][0] + (end(k)[0] - r[k][0]) * (y - r[k][1]) / (end(k)[1] - r[k][1]) > x)
                .map(|k| if end(k)[1] > r[k][1] { 1 } else { -1 })
                .sum()
        })
        .max()
        .unwrap_or(0)
}
/// Läuft ein Ring mehrmals (fast) denselben Weg herum: nur die erste Runde. None: Er läuft nur einmal, oder die Runden liegen
/// nicht dicht genug nebeneinander
fn one_round(r: &[P], near: f64) -> Option<Vec<P>> {
    if rounds(r, 2.0 * near) < 2 {
        return None;
    }
    let n = r.len();
    // Der Anfang kann selbst auf einem Zacken liegen, an dem die nächste Runde nicht vorbeikommt: dann woanders anfangen
    (0..12).map(|k| k * n / 12).find_map(|s| {
        let turned: Vec<P> = r[s..].iter().chain(&r[..s]).copied().collect();
        let (p, mut away) = (turned[0], false);
        (1..n - 1).find_map(|j| {
            let (a, b) = (turned[j], turned[j + 1]);
            away |= hypot2(a[0] - p[0], a[1] - p[1]) > 10.0 * near;
            if !away || seg_dist(p[0], p[1], a, b) > near {
                return None;
            }
            let first = &turned[..=j];
            (polygon_area(first) > 0.0 && rounds(first, 2.0 * near) == 1 && beside(&turned[j + 1..], &[(first, around(first, near))], near)).then(|| first.to_vec())
        })
    })
}

/// Linien quer durch die Form, an denen `complete` nachmisst
const LINES: usize = 64;
/// Fehlt etwas? Bei Umrissen mit vielen Kreuzungen kann sich die große Kontur nicht schließen, und es bleiben nur Krümel übrig.
/// Auf waagerechten Linien wird darum nachgemessen: nach innen muss alles da sein, was weiter als |d| vom Rand weg liegt, nach
/// außen die Form und alles, was näher als d liegt. Die Bögen sind Sehnen, daher zwei Toleranzen Luft
fn complete(polygon: &[P], d: f64, arc_tol: f64, out: &[Vec<P>]) -> bool {
    let r = if d > 0.0 { d - 2.0 * arc_tol - 1e-3 } else { -d + 2.0 * arc_tol + 1e-3 };
    let n = polygon.len();
    if n < 3 || r <= 0.0 {
        return true;
    }
    let (mut y0, mut y1) = (f64::MAX, f64::MIN);
    for p in polygon {
        (y0, y1) = (mn(y0, p[1]), mx(y1, p[1]));
    }
    if d > 0.0 {
        (y0, y1) = (y0 - r, y1 + r);
    }
    let step = (y1 - y0) / LINES as f64;
    if !(step > 0.0 && step.is_finite()) {
        return true;
    }
    // Linien krumm zum Raster der Zeichnung, damit sie keine Ecken treffen
    let line = |l: usize| y0 + (l as f64 + 0.381966) * step;
    let from = |y: f64| ((y - y0) / step - 0.381966).ceil().clamp(0.0, LINES as f64) as usize;
    // je Linie: x und was sich dort ändert (Form, Nähe zum Rand +1/−1, Ergebnis)
    let mut hits: Vec<Vec<(f64, [i32; 3])>> = vec![vec![]; LINES];
    let mut ring = |pts: &[P], kind: usize| {
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let (lo, hi) = if a[1] < b[1] { (a, b) } else { (b, a) };
            for (l, list) in hits.iter_mut().enumerate().take(from(hi[1])).skip(from(lo[1])) {
                let mut c = [0; 3];
                c[kind] = 1;
                list.push((lo[0] + (hi[0] - lo[0]) * (line(l) - lo[1]) / (hi[1] - lo[1]), c));
            }
        }
    };
    ring(polygon, 0);
    out.iter().for_each(|o| ring(o, 2));
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let len = hypot2(b[0] - a[0], b[1] - a[1]);
        let o = if len > 1e-12 { [(b[1] - a[1]) / len * r, -(b[0] - a[0]) / len * r] } else { [0.0; 2] };
        for (l, list) in hits.iter_mut().enumerate().take(from(mx(a[1], b[1]) + r)).skip(from(mn(a[1], b[1]) - r)) {
            // Streifen der Breite 2 r mit runden Enden: von wo bis wo schneidet ihn die Linie?
            let y = line(l);
            let (mut x0, mut x1) = (f64::MAX, f64::MIN);
            for c in [a, b] {
                let h = r * r - (y - c[1]) * (y - c[1]);
                if h >= 0.0 {
                    (x0, x1) = (mn(x0, c[0] - h.sqrt()), mx(x1, c[0] + h.sqrt()));
                }
            }
            for s in [1.0, -1.0] {
                let (p, q) = ([a[0] + s * o[0], a[1] + s * o[1]], [b[0] + s * o[0], b[1] + s * o[1]]);
                if (p[1] > y) != (q[1] > y) {
                    let x = p[0] + (q[0] - p[0]) * (y - p[1]) / (q[1] - p[1]);
                    (x0, x1) = (mn(x0, x), mx(x1, x));
                }
            }
            if x1 > x0 {
                list.push((x0, [0, 1, 0]));
                list.push((x1, [0, -1, 0]));
            }
        }
    }
    for list in &mut hits {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut now, mut last, mut lost) = ([0i32; 3], f64::MIN, 0.0);
        for (x, c) in list.iter() {
            let (shape, near, made) = (now[0] % 2 == 1, now[1] > 0, now[2] % 2 == 1);
            if !made && (if d > 0.0 { shape || near } else { shape && !near }) {
                lost += x - last;
            }
            last = *x;
            now = [0, 1, 2].map(|k| now[k] + c[k]);
        }
        if lost > 0.02 {
            return false;
        }
    }
    true
}

/// Die seltenen Konturen, die sich beim ersten Versuch nicht schließen, kosten bei tausend Ecken eine halbe Sekunde. Der G-Code
/// wird für dieselbe Zeichnung aber mehrmals gerechnet (Zeit, Simulation, „Zur Maschine“): Die letzten solchen Ergebnisse bleiben
struct Slow {
    pts: Vec<P>,
    d: f64,
    tol: f64,
    res: Vec<Vec<P>>,
}
static SLOW: std::sync::Mutex<std::collections::VecDeque<Slow>> = std::sync::Mutex::new(std::collections::VecDeque::new());
const SLOW_MAX: usize = 200;

fn slow_known(pts: &[P], d: f64, tol: f64) -> Option<Vec<Vec<P>>> {
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits();
    let l = SLOW.lock().unwrap_or_else(|e| e.into_inner());
    let hit = l.iter().find(|s| s.pts.len() == pts.len() && same(s.d, d) && same(s.tol, tol) && s.pts.iter().zip(pts).all(|(a, b)| same(a[0], b[0]) && same(a[1], b[1])))?;
    Some(hit.res.clone())
}
fn slow_keep(pts: &[P], d: f64, tol: f64, res: &[Vec<P>]) {
    // kleine Konturen sind sofort neu gerechnet, riesige kosten Speicher
    if !(200..=50_000).contains(&pts.len()) {
        return;
    }
    let mut l = SLOW.lock().unwrap_or_else(|e| e.into_inner());
    if l.len() >= SLOW_MAX {
        l.pop_front();
    }
    l.push_back(Slow { pts: pts.to_vec(), d, tol, res: res.to_vec() });
}

/// Mit feineren Bögen: Ein Bogen aus Sehnen liegt bis arc_tol neben dem Kreis. Hinter einer ganz kurzen Kante verfehlt er
/// deshalb die Nachbarlinie, die der Kreis gerade noch schneidet, und die Kontur behält eine Lücke
fn offset_fine(polygon: &[P], d: f64, arc_tol: f64, finer: &[f64]) -> Option<Vec<Vec<P>>> {
    finer.iter().map(|f| offset_once(polygon, d, arc_tol * f)).find(|l| !l.is_empty() && complete(polygon, d, arc_tol, l))
}

/// Haarfeine Stacheln weg: Ecken, an denen die Kontur (fast) auf demselben Weg zurückläuft und eine der beiden Kanten kürzer als
/// `len` ist
fn no_spikes(pts: &[P], len: f64) -> Vec<P> {
    let mut p = clean_polygon(pts);
    for _ in 0..20 {
        let n = p.len();
        if n < 4 {
            break;
        }
        let spike = |i: usize| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let (lu, lv) = (hypot2(u[0], u[1]), hypot2(v[0], v[1]));
            mn(lu, lv) < len && u[0] * v[0] + u[1] * v[1] < -0.9 * lu * lv
        };
        // von zwei Ecken nebeneinander nur die erste, danach nochmal schauen
        let (mut q, mut gone) = (Vec::with_capacity(n), false);
        for i in 0..n {
            gone = !gone && spike(i);
            if !gone {
                q.push(p[i]);
            }
        }
        if q.len() == n {
            break;
        }
        p = clean_polygon(&q);
    }
    p
}
/// Mit geglättetem Umriss: Zickzack-Kanten von Zehntausendstel mm und haarfeine Stacheln (Reste eines früheren Versatzes) werfen
/// den verschobenen Linienzug quer durch die Form, und die Kontur schließt sich nirgends. Sie fallen weg, wenn man den Umriss um
/// weniger als die Bogen-Toleranz glättet. Um genauso viel mehr Abstand, also nicht näher am Rand
fn offset_smooth(polygon: &[P], d: f64, arc_tol: f64) -> Option<Vec<Vec<P>>> {
    let e = arc_tol * 0.4;
    let l = offset_once(&no_spikes(&simplify_polygon(polygon, e), arc_tol * 4.0), d + e * d.signum(), arc_tol);
    (!l.is_empty() && complete(polygon, d, arc_tol, &l)).then_some(l)
}

/// So viele Paare von Ecken, deren Kreise sich schneiden, schafft die Flächen-Rechnung noch in etwa einer Sekunde
const CROWD: usize = 12_000;
/// Treffen sich zu viele Kreise um die Ecken? Im Innersten von Zahnrädern, Sternen und feinen Kreisen schneidet jeder jeden
fn crowded(polygon: &[P], d: f64) -> bool {
    // Zellen so groß wie der Durchmesser: Was sich schneidet, liegt in derselben oder einer Nachbarzelle
    let (mut cells, reach, mut pairs) = (std::collections::HashMap::<(i64, i64), Vec<P>>::new(), 2.0 * d.abs(), 0);
    for a in polygon {
        let (x, y) = ((a[0] / reach).floor() as i64, (a[1] / reach).floor() as i64);
        for (i, j) in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (i, j))) {
            if let Some(l) = cells.get(&(x + i, y + j)) {
                pairs += l.iter().filter(|b| (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) < reach * reach).count();
            }
        }
        if pairs > CROWD {
            return true;
        }
        cells.entry((x, y)).or_default().push(*a);
    }
    false
}
/// Versatz ohne Schnittpunkte: die Linie, die genau |d| vom Rand entfernt liegt (levelline.rs). Dauert auch im größten Gedränge
/// nur einen Augenblick. Ecken werden um höchstens `arc_tol` abgeschnitten, nach innen zur sicheren Seite hin.
/// None: die Form ist dafür zu groß
fn level_offset(polygon: &[P], d: f64, arc_tol: f64) -> Option<Vec<Vec<P>>> {
    let pts = clean_polygon(polygon);
    if pts.len() < 3 {
        return Some(vec![]);
    }
    let (r, grid) = (d.abs(), SegmentGrid::new(&pts));
    let f = |p: P, need: f64| -> f64 {
        if d > 0.0 {
            let gap = grid.distance(p[0], p[1]);
            return if gap > r && point_in_poly(p[0], p[1], &pts) { r + gap } else { r - gap };
        }
        // näher am Rand, als es hier wichtig ist: der genaue Abstand ist gleich
        if need < r && grid.nearer_than(p[0], p[1], r - need * (1.0 + 1e-9)) {
            return -2.0 * need;
        }
        let gap = grid.distance(p[0], p[1]);
        if gap >= r && !point_in_poly(p[0], p[1], &pts) { -r - gap } else { gap - r }
    };
    let [x0, y0, x1, y1] = grid.bounds;
    let area = [x0 - d, y0 - d, x1 + d, y1 + d];
    if area[0] > area[2] || area[1] > area[3] {
        return Some(vec![]);
    }
    let rings = crate::levelline::rings(f, area, arc_tol)?;
    Some(rings.iter().map(|l| clean_polygon(&simplify_polygon(l, arc_tol * 0.1))).filter(|l| l.len() >= 3 && polygon_area(l) > 1e-6).collect())
}

/// `lost`: der erste Versuch hat etwas ergeben, aber es fehlt ein Stück
fn offset_again(polygon: &[P], d: f64, arc_tol: f64, lost: bool) -> Vec<Vec<P>> {
    let crowd = crowded(polygon, d);
    // ganz innen angekommen: dann gleich aufhören, jeder weitere Versuch dauert im Gedränge eine Sekunde
    if crowd && !lost && nothing_left(&clean_polygon(polygon), d, arc_tol) {
        return vec![];
    }
    // Sonderfall: liegt ein Kreuzungspunkt genau auf einem Streckenende, wird er übersehen und die Kontur
    // schließt sich nicht. Mit winzig anderem Abstand nochmal.
    for f in [1.0 + 1e-6, 1.0 - 1e-6] {
        let again = offset_once(polygon, d * f, arc_tol);
        if !again.is_empty() && complete(polygon, d * f, arc_tol, &again) {
            return again;
        }
    }
    let finer = [0.1, 0.01, 0.001];
    if lost {
        if let Some(res) = offset_fine(polygon, d, arc_tol, &finer[..if crowd { 2 } else { 3 }]) {
            return res;
        }
    }
    // Im Gedränge dauern die feinsten Bögen und die Flächen-Rechnung viele Sekunden: zuerst, was sofort fertig ist
    if crowd {
        if let Some(res) = offset_smooth(polygon, d, arc_tol).or_else(|| level_offset(polygon, d, arc_tol)) {
            return res;
        }
    }
    // Schließt sich die Kontur trotzdem nicht (zwei Linien verfehlen sich um Tausendstel, statt sich zu kreuzen),
    // rechnet die Flächen-Rechnung (polyclip) nach: Form plus/minus ein Band der Breite |d| um jede Kante.
    // Leer bleibt es nur, wenn das Werkzeug wirklich nicht hineinpasst.
    if let Some(res) = band_offset(polygon, d, arc_tol) {
        return res;
    }
    if let Some(res) = offset_smooth(polygon, d, arc_tol) {
        return res;
    }
    if let Some(res) = offset_fine(polygon, d, arc_tol, &finer) {
        return res;
    }
    // Auch die Flächen-Rechnung kann abbrechen (eine Engstelle ist auf den Mikrometer genau so breit wie das Werkzeug). Das heißt
    // nicht „passt nicht hinein“: mit bis zu einem Tausendstel mehr Abstand nochmal, also nie näher an den Rand
    for f in [1.0 + 1e-5, 1.0 + 1e-4, 1.0 + 1e-3] {
        let again = offset_once(polygon, d * f, arc_tol);
        if !again.is_empty() && complete(polygon, d * f, arc_tol, &again) {
            return again;
        }
        if let Some(res) = band_offset(polygon, d * f, arc_tol) {
            return res;
        }
    }
    vec![]
}

/// Ecken eines Kreises mit Radius |d| um eine Ecke, damit er höchstens `arc_tol` vom runden abweicht
fn circle_steps(d: f64, arc_tol: f64) -> usize {
    let r = d.abs();
    let max_step = if r > arc_tol { 2.0 * jsmath::acos(1.0 - arc_tol / r) } else { std::f64::consts::PI / 4.0 };
    mx(8.0, (2.0 * std::f64::consts::PI / max_step).ceil()) as usize
}
/// Nach innen: Ist das Werkzeug überall zu dick?
fn nothing_left(pts: &[P], d: f64, arc_tol: f64) -> bool {
    d < 0.0 && surely_covered(pts, -d * (std::f64::consts::PI / circle_steps(d, arc_tol) as f64).cos() - 1e-9)
}

/// Versatz über Flächen: Band = Vereinigung aus Rechtecken entlang der Kanten und Kreisen um die Ecken (Radius |d|).
/// d > 0: Form ∪ Band (nur die Außenränder), d < 0: Form − Band. Kreise als Vielecke innen (Abweichung ≤ arc_tol).
/// `None`: die Flächen-Rechnung ist gescheitert, über das Ergebnis ist also nichts bekannt.
fn band_offset(polygon: &[P], d: f64, arc_tol: f64) -> Option<Vec<Vec<P>>> {
    use crate::polyclip::{self, Multi, Op};
    let mut pts = clean_polygon(polygon);
    if pts.len() < 3 || d.abs() < 1e-9 {
        return Some(vec![]);
    }
    if polygon_area(&pts) < 0.0 {
        pts.reverse();
    }
    let (r, steps) = (d.abs(), circle_steps(d, arc_tol));
    // Nach innen: Bleibt nachweislich nichts übrig (kein Punkt weiter als der Band-Rand von der Kontur weg), gleich leer
    // zurück. Sonst gerät die Flächen-Rechnung bei vielen Ecken, deren Kreise sich fast in einem Punkt treffen
    // (Kreis knapp kleiner als das Werkzeug), in eine endlose Zerlegung und das Programm hängt.
    // Die Kreise sind Vielecke innen im Kreis: sicher gedeckt ist nur bis r·cos(π/steps).
    if nothing_left(&pts, d, arc_tol) {
        return Some(vec![]);
    }
    let ring = |q: Vec<P>| -> Vec<Vec<P>> {
        let mut q = q;
        q.push(q[0]);
        vec![q]
    };
    let n = pts.len();
    let mut band: Vec<Multi> = Vec::with_capacity(2 * n);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let len = hypot2(b[0] - a[0], b[1] - a[1]);
        if len > 1e-9 {
            let (nx, ny) = ((b[1] - a[1]) / len * r, -(b[0] - a[0]) / len * r);
            band.push(vec![ring(vec![[a[0] - nx, a[1] - ny], [b[0] - nx, b[1] - ny], [b[0] + nx, b[1] + ny], [a[0] + nx, a[1] + ny]])]);
        }
        let circle: Vec<P> = (0..steps)
            .map(|k| {
                let t = 2.0 * std::f64::consts::PI * k as f64 / steps as f64;
                [a[0] + r * jsmath::cos(t), a[1] + r * jsmath::sin(t)]
            })
            .collect();
        band.push(vec![ring(circle)]);
    }
    let band = polyclip::run(Op::Union, &band).ok()?;
    let shape: Multi = vec![ring(pts)];
    let res = if d > 0.0 { polyclip::run(Op::Union, &[shape, band]) } else { polyclip::run(Op::Difference, &[shape, band]) };
    let out = res
        .ok()?
        .iter()
        .filter_map(|poly| {
            let mut l: Vec<P> = poly.first()?.clone();
            if l.len() > 1 && l[0] == l[l.len() - 1] {
                l.pop();
            }
            if polygon_area(&l) < 0.0 {
                l.reverse();
            }
            let l = clean_polygon(&l);
            (l.len() >= 3 && polygon_area(&l) > 1e-6).then_some(l)
        })
        .collect();
    Some(out)
}

/// Liegt jeder Punkt der Form höchstens `reach` vom Rand entfernt? Suche in immer kleineren Kästchen (wie „polylabel“):
/// Der Abstand zum Rand ändert sich höchstens so schnell wie der Weg, also ist Abstand(Mitte) + halbe Diagonale eine
/// obere Grenze für das ganze Kästchen. `true` nur, wenn das für alle Kästchen bewiesen ist; im Zweifel `false`.
fn surely_covered(pts: &[P], reach: f64) -> bool {
    if pts.len() < 3 || reach.is_nan() || reach <= 0.0 {
        return false;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        (x0, y0, x1, y1) = (mn(x0, p[0]), mn(y0, p[1]), mx(x1, p[0]), mx(y1, p[1]));
    }
    if !(x1 - x0).is_finite() || !(y1 - y0).is_finite() {
        return false;
    }
    let grid = SegmentGrid::new(pts);
    let mut cells: Vec<(f64, f64, f64)> = vec![((x0 + x1) / 2.0, (y0 + y1) / 2.0, mx(x1 - x0, y1 - y0) / 2.0)];
    let mut budget = 40_000;
    while let Some((cx, cy, h)) = cells.pop() {
        let (dc, diag) = (grid.distance(cx, cy), h * std::f64::consts::SQRT_2);
        if dc + diag <= reach {
            continue; // ganzes Kästchen nah genug am Rand
        }
        // nah am Rand entscheidet die Seite noch nichts
        let inside = (dc > diag || dc > reach) && point_in_poly(cx, cy, pts);
        if !inside && dc > diag {
            continue; // ganzes Kästchen außerhalb der Form
        }
        if inside && dc > reach {
            return false; // hier bleibt etwas übrig
        }
        budget -= 1;
        if budget == 0 || h < 1e-7 {
            return false;
        }
        let q = h / 2.0;
        cells.extend([(cx - q, cy - q, q), (cx + q, cy - q, q), (cx - q, cy + q, q), (cx + q, cy + q, q)]);
    }
    true
}

fn offset_once(polygon: &[P], d: f64, arc_tol: f64) -> Vec<Vec<P>> {
    let mut pts = clean_polygon(polygon);
    if pts.len() < 3 {
        return vec![];
    }
    if polygon_area(&pts) < 0.0 {
        pts.reverse();
    }
    if d.abs() < 1e-9 {
        return vec![pts];
    }

    let (raw, arc) = build_raw_offset(&pts, d, arc_tol);

    // Nur Stücke behalten, die weit genug weg liegen. Eingefügte Bögen sind nur Sehnen (bis arc_tol zu nah),
    // verschobene Kanten liegen genau auf |d| – für sie gilt die enge Grenze
    let arc_min = d.abs() - (arc_tol * 2.0 + 1e-6);
    let edge_min = d.abs() * (1.0 - 1e-9) - 1e-9;
    let grid = SegmentGrid::new(&pts);
    let limit = |is_arc: bool| if is_arc { arc_min } else { edge_min };
    // Liegt alles bis `half` um den Punkt herum zu nah? Solche Abschnitte fallen auf jeden Fall weg
    let gone = |m: P, half: f64, is_arc: bool| grid.nearer_than(m[0], m[1], limit(is_arc) - half - 1e-5);
    // Was dem einen Stück zu nah war, ist es meist auch dem nächsten: damit anfangen
    let mut last = 0;
    let kept = split_at_intersections(&raw, &arc, &gone, |pc| {
        let (mx_, my_) = ((pc.a[0] + pc.b[0]) / 2.0, (pc.a[1] + pc.b[1]) / 2.0);
        !grid.near_from(&mut last, mx_, my_, limit(pc.arc))
    });

    // Eine fertige Kontur liegt komplett auf einer Seite -> ein Test pro Kontur reicht
    let mut loops: Vec<Vec<P>> = chain_pieces(&kept, mx(arc_tol * 4.0, d.abs() * 0.05))
        .into_iter()
        .filter(|l| {
            if l.len() < 3 || polygon_area(l) <= 1e-6 {
                return false;
            }
            let (mx_, my_) = ((l[0][0] + l[1][0]) / 2.0, (l[0][1] + l[1][1]) / 2.0);
            let inside = point_in_poly(mx_, my_, &pts);
            if d > 0.0 {
                !inside
            } else {
                inside
            }
        })
        .collect();
    // Der Versatz EINER Kontur liefert nie ineinanderliegende Konturen – liegt eine in einer anderen,
    // ist sie eine (fast) doppelte Kopie und fliegt raus
    loops.sort_by(|a, b| {
        let v = polygon_area(b) - polygon_area(a);
        if v < 0.0 {
            std::cmp::Ordering::Less
        } else if v > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let centre = |l: &[P]| -> P {
        let n = l.len() as f64;
        [l.iter().fold(0.0, |s, p| s + p[0]) / n, l.iter().fold(0.0, |s, p| s + p[1]) / n]
    };
    let mut out: Vec<Vec<P>> = Vec::with_capacity(loops.len());
    for i in 0..loops.len() {
        let c = centre(&loops[i]);
        if !loops[..i].iter().any(|o| point_in_poly(c[0], c[1], o)) {
            out.push(loops[i].clone());
        }
    }
    out
}

/// Douglas-Peucker auf einem Abschnitt-Stapel (gemeinsamer Teil von simplify_polygon und simplify_polyline)
fn peucker(pts: &[P], keep: &mut [bool], mut stack: Vec<(usize, usize)>, tol: f64) {
    let n = pts.len();
    let tol2 = tol * tol;
    while let Some((s, e)) = stack.pop() {
        let (a, b) = (pts[s], pts[e % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let (mut max_d, mut idx) = (0.0f64, None);
        for i in s + 1..e {
            let p = pts[i];
            let mut t = if l2 > 0.0 { ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2 } else { 0.0 };
            t = if t < 0.0 {
                0.0
            } else if t > 1.0 {
                1.0
            } else {
                t
            };
            let (ex, ey) = (p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
            let d2 = ex * ex + ey * ey;
            if d2 > max_d {
                max_d = d2;
                idx = Some(i);
            }
        }
        if let Some(i) = idx {
            if max_d > tol2 {
                keep[i] = true;
                stack.push((s, i));
                stack.push((i, e));
            }
        }
    }
}

/// Geschlossene Kontur vereinfachen: Punkte, die weniger als tol von der Verbindungslinie ihrer Nachbarn
/// abweichen, fallen weg. Antwort: die Nummern der Punkte, die bleiben.
pub fn simplify_polygon_idx(pts: &[P], tol: f64) -> Vec<usize> {
    let n = pts.len();
    if n < 8 {
        return (0..n).collect();
    }
    // am weitesten vom ersten Punkt entfernten Punkt teilen, beide Hälften vereinfachen
    let (mut far, mut far_d) = (0, -1.0f64);
    for i in 1..n {
        let dd = (pts[i][0] - pts[0][0]) * (pts[i][0] - pts[0][0]) + (pts[i][1] - pts[0][1]) * (pts[i][1] - pts[0][1]);
        if dd > far_d {
            far_d = dd;
            far = i;
        }
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[far] = true;
    peucker(pts, &mut keep, vec![(0, far), (far, n)], tol);
    let out: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    if out.len() >= 3 {
        out
    } else {
        (0..n).collect()
    }
}

/// Offene Linie vereinfachen: Anfang und Ende bleiben, Abweichung höchstens tol. Antwort: Nummern der Punkte, die bleiben.
pub fn simplify_polyline_idx(pts: &[P], tol: f64) -> Vec<usize> {
    let n = pts.len();
    if n < 3 {
        return (0..n).collect();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    peucker(pts, &mut keep, vec![(0, n - 1)], tol);
    (0..n).filter(|&i| keep[i]).collect()
}

pub fn simplify_polygon(pts: &[P], tol: f64) -> Vec<P> {
    simplify_polygon_idx(pts, tol).into_iter().map(|i| pts[i]).collect()
}
pub fn simplify_polyline(pts: &[P], tol: f64) -> Vec<P> {
    simplify_polyline_idx(pts, tol).into_iter().map(|i| pts[i]).collect()
}

// ---------------------------------------------------------------------

fn clean_polygon(input: &[P]) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(input.len());
    for &p in input {
        match out.last() {
            Some(last) if !(hypot2(p[0] - last[0], p[1] - last[1]) > 1e-7) => {}
            _ => out.push(p),
        }
    }
    while out.len() > 1 && hypot2(out[0][0] - out[out.len() - 1][0], out[0][1] - out[out.len() - 1][1]) <= 1e-7 {
        out.pop();
    }
    out
}

/// raw: verschobener Linienzug; arc[k]: Strecke raw[k] → raw[k+1] gehört zu einem eingefügten Eckbogen
fn build_raw_offset(pts: &[P], d: f64, arc_tol: f64) -> (Vec<P>, Vec<bool>) {
    let n = pts.len();
    let pi = std::f64::consts::PI;
    // Normale nach außen (rechts der Fahrtrichtung bei gegen-Uhrzeigersinn-Kontur)
    let normals: Vec<P> = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let len = hypot2(b[0] - a[0], b[1] - a[1]);
            [(b[1] - a[1]) / len, -(b[0] - a[0]) / len]
        })
        .collect();

    let r = d.abs();
    let max_step = if r > arc_tol { 2.0 * jsmath::acos(1.0 - arc_tol / r) } else { pi / 4.0 };

    let mut raw: Vec<P> = Vec::new();
    let mut arc: Vec<bool> = Vec::new();
    fn add(raw: &mut Vec<P>, arc: &mut Vec<bool>, q: P, is_arc: bool) {
        if let Some(last) = raw.last() {
            if hypot2(q[0] - last[0], q[1] - last[1]) <= 1e-7 {
                let k = arc.len() - 1;
                arc[k] = is_arc;
                return;
            }
        }
        raw.push(q);
        arc.push(is_arc);
    }
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let p = pts[i];
        let (n0, n1) = (normals[prev], normals[i]);
        let v0 = [n0[0] * d, n0[1] * d];
        let v1 = [n1[0] * d, n1[1] * d];

        let e0 = [p[0] - pts[prev][0], p[1] - pts[prev][1]];
        let e1 = [pts[(i + 1) % n][0] - p[0], pts[(i + 1) % n][1] - p[1]];
        let turn = e0[0] * e1[1] - e0[1] * e1[0]; // > 0 = Linkskurve (konvexe Ecke)

        let gap = turn * d > 1e-12;
        add(&mut raw, &mut arc, [p[0] + v0[0], p[1] + v0[1]], gap);
        if gap {
            // Lücke an der Ecke -> mit Bogen um den Eckpunkt füllen
            let ang = jsmath::atan2(v0[0] * v1[1] - v0[1] * v1[0], v0[0] * v1[0] + v0[1] * v1[1]);
            let steps = (ang.abs() / max_step).ceil();
            let mut s = 1.0f64;
            while s < steps {
                let t = ang * s / steps;
                let (c, sn) = (jsmath::cos(t), jsmath::sin(t));
                add(&mut raw, &mut arc, [p[0] + v0[0] * c - v0[1] * sn, p[1] + v0[0] * sn + v0[1] * c], true);
                s += 1.0;
            }
        }
        add(&mut raw, &mut arc, [p[0] + v1[0], p[1] + v1[1]], false);
    }
    while raw.len() > 1 && hypot2(raw[0][0] - raw[raw.len() - 1][0], raw[0][1] - raw[raw.len() - 1][1]) <= 1e-7 {
        raw.pop();
        arc.pop();
    }
    (raw, arc)
}

#[derive(Clone)]
struct Piece {
    a: P,
    b: P,
    a_id: usize,
    b_id: usize,
    arc: bool,
}

/// Kreuzung auf einer Strecke: (Stelle auf der Strecke, Kennung, Punkt)
type Cut = (f64, usize, P);

/// Ab so vielen Kreuzungen auf einer Strecke lohnt sich das Aufräumen
const TRIM: usize = 1024;
/// Abschnitte einer Strecke a–b (Anteile von 0 bis 1, der Reihe nach), die ganz zu nah am Umriss liegen und sicher wegfallen
fn gone_parts(a: P, b: P, gone: &dyn Fn(P, f64) -> bool) -> Vec<(f64, f64)> {
    let len = hypot2(b[0] - a[0], b[1] - a[1]);
    let mut out: Vec<(f64, f64)> = vec![];
    let mut todo = vec![(0.0, 1.0, 0)];
    while let Some((t0, t1, depth)) = todo.pop() {
        let tm = (t0 + t1) / 2.0;
        if gone([a[0] + (b[0] - a[0]) * tm, a[1] + (b[1] - a[1]) * tm], (t1 - t0) / 2.0 * len) {
            match out.last_mut() {
                Some(l) if l.1 == t0 => l.1 = t1,
                _ => out.push((t0, t1)),
            }
        } else if depth < 5 {
            todo.extend([(tm, t1, depth + 1), (t0, tm, depth + 1)]);
        }
    }
    out
}
/// Kreuzungen weglassen, die nur Stücke begrenzen, die ohnehin wegfallen: Von jedem der Abschnitte `parts` zählt nur die erste und
/// die letzte. In der Mitte feiner Kreise kreuzt jede Strecke jede andere, und die Millionen Kreuzungen brauchten sonst Gigabytes
fn trim_cuts(list: &mut Vec<Cut>, a: P, b: P, parts: &[(f64, f64)]) {
    let part = |c: &Cut| {
        let k = parts.partition_point(|p| p.1 <= c.0);
        let on = [a[0] + (b[0] - a[0]) * c.0, a[1] + (b[1] - a[1]) * c.0];
        // (fast parallele Strecken: der Punkt kann neben der Strecke liegen, dann bleibt er)
        (k < parts.len() && c.0 > parts[k].0 && hypot2(c.2[0] - on[0], c.2[1] - on[1]) < 1e-6).then_some(k)
    };
    let mut ends: Vec<Option<(usize, usize)>> = vec![None; parts.len()];
    for (i, c) in list.iter().enumerate() {
        if let Some(k) = part(c) {
            // bei gleicher Stelle gilt die Reihenfolge in der Liste
            let (first, last) = ends[k].unwrap_or((i, i));
            ends[k] = Some((if c.0 < list[first].0 { i } else { first }, if c.0 >= list[last].0 { i } else { last }));
        }
    }
    let mut i = 0;
    list.retain(|c| {
        i += 1;
        part(c).is_none_or(|k| ends[k].is_some_and(|e| e.0 == i - 1 || e.1 == i - 1))
    });
}

/// Zerlegt den geschlossenen Linienzug an allen Selbst-Kreuzungen. Antwort: die Stücke, die `keep` behält. `gone(Punkt, Umkreis,
/// Bogen?)`: `keep` verwirft sicher alles in diesem Umkreis
fn split_at_intersections(raw: &[P], arc: &[bool], gone: &dyn Fn(P, f64, bool) -> bool, mut keep: impl FnMut(&Piece) -> bool) -> Vec<Piece> {
    let n = raw.len();
    let mut cuts: Vec<Vec<Cut>> = vec![vec![]; n];
    // so lang darf die Liste werden, bevor sie aufgeräumt wird; die Abschnitte dafür werden erst dann gesucht
    let mut most: Vec<usize> = vec![TRIM; n];
    let mut parts: Vec<Option<Vec<(f64, f64)>>> = vec![None; n];
    // Strecken, die ganz wegfallen: für sie sind keine Kreuzungen nötig
    let dead: Vec<bool> = (0..n)
        .map(|i| {
            let (a, b) = (raw[i], raw[(i + 1) % n]);
            gone([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], hypot2(b[0] - a[0], b[1] - a[1]) / 2.0, arc[i])
        })
        .collect();
    let mut next_id = n; // 0..n-1 = Original-Punkte, ab n = Kreuzungspunkte

    let grid = SegmentGrid::new(raw);
    let mut cand: Vec<usize> = Vec::new();
    let mut seen = vec![usize::MAX; n];
    for i in 0..n {
        let (a, b) = (raw[i], raw[(i + 1) % n]);
        grid.candidates(a, b, i, &mut seen, &mut cand);
        for &j in &cand {
            if j <= i {
                continue;
            }
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue; // Nachbarn teilen nur einen Punkt
            }
            if dead[i] && dead[j] {
                continue;
            }
            let (c, dd) = (raw[j], raw[(j + 1) % n]);
            let Some((t, u, p)) = seg_intersect(a, b, c, dd) else { continue };
            let id = next_id;
            next_id += 1;
            for (k, t) in [(i, t), (j, u)] {
                if dead[k] {
                    continue;
                }
                cuts[k].push((t, id, p));
                if cuts[k].len() >= most[k] {
                    let (a, b) = (raw[k], raw[(k + 1) % n]);
                    trim_cuts(&mut cuts[k], a, b, parts[k].get_or_insert_with(|| gone_parts(a, b, &|m, half| gone(m, half, arc[k]))));
                    most[k] = 2 * cuts[k].len() + TRIM;
                }
            }
        }
    }

    let mut pieces: Vec<Piece> = Vec::new();
    let mut add = |pc: Piece| {
        if keep(&pc) {
            pieces.push(pc);
        }
    };
    for i in (0..n).filter(|&i| !dead[i]) {
        cuts[i].sort_by(|x, y| {
            let v = x.0 - y.0;
            if v < 0.0 {
                std::cmp::Ordering::Less
            } else if v > 0.0 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        let (mut cur_p, mut cur_id) = (raw[i], i);
        for c in &cuts[i] {
            add(Piece { a: cur_p, b: c.2, a_id: cur_id, b_id: c.1, arc: arc[i] });
            cur_p = c.2;
            cur_id = c.1;
        }
        let end_idx = (i + 1) % n;
        add(Piece { a: cur_p, b: raw[end_idx], a_id: cur_id, b_id: end_idx, arc: arc[i] });
    }
    pieces
}

fn seg_intersect(a: P, b: P, c: P, d: P) -> Option<(f64, f64, P)> {
    let (rx, ry, sx, sy) = (b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]);
    let den = rx * sy - ry * sx;
    if den.abs() < 1e-14 {
        return None; // parallel
    }
    let (qx, qy) = (c[0] - a[0], c[1] - a[1]);
    let t = (qx * sy - qy * sx) / den;
    let u = (qx * ry - qy * rx) / den;
    let eps = 1e-9;
    if t <= eps || t >= 1.0 - eps || u <= eps || u >= 1.0 - eps {
        return None;
    }
    Some((t, u, [a[0] + t * rx, a[1] + t * ry]))
}

/// Welche Stücke beginnen an einem Punkt? Alle Listen hintereinander, je Punkt nach der Nummer
struct ByStart {
    from: Vec<u32>,
    list: Vec<usize>,
}
impl ByStart {
    fn new(pieces: &[Piece]) -> Self {
        let ids = pieces.iter().map(|p| p.a_id.max(p.b_id) + 1).max().unwrap_or(0);
        let mut from = vec![0u32; ids + 1];
        for p in pieces {
            from[p.a_id + 1] += 1;
        }
        for k in 1..from.len() {
            from[k] += from[k - 1];
        }
        let (mut at, mut list) = (from.clone(), vec![0; pieces.len()]);
        for (i, p) in pieces.iter().enumerate() {
            list[at[p.a_id] as usize] = i;
            at[p.a_id] += 1;
        }
        ByStart { from, list }
    }
    fn at(&self, id: usize) -> &[usize] {
        &self.list[self.from[id] as usize..self.from[id + 1] as usize]
    }
}

/// Anfangspunkte der noch freien Stücke in einem Raster. Jede Zelle ist ein Abschnitt von `list`, vorne die freien Stücke, dahinter
/// die verbrauchten: So kostet Nehmen und Zurückgeben nur einen Tausch, und gesucht wird nur unter den freien
struct StartGrid {
    size: f64,
    min: [f64; 2],
    n: [i64; 2],
    from: Vec<u32>,
    /// so viele Stücke der Zelle sind frei
    free: Vec<u32>,
    list: Vec<u32>,
    /// Stelle in `list` und Zelle je Stück
    at: Vec<u32>,
    cell: Vec<u32>,
}
impl StartGrid {
    /// Zellen von etwa `want` mm
    fn new(pieces: &[Piece], used: &[bool], want: f64) -> Self {
        let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in pieces {
            for k in 0..2 {
                min[k] = min[k].min(p.a[k]);
                max[k] = max[k].max(p.a[k]);
            }
        }
        let (w, h) = (max[0] - min[0], max[1] - min[1]);
        // nie zu viele Zellen
        let most = 2.0 * pieces.len().max(64) as f64;
        let size = want.max((w * h / most).sqrt()).max(w.max(h) / most).max(1e-9);
        let n = [(w / size).floor() as i64 + 1, (h / size).floor() as i64 + 1];
        let mut g = StartGrid { size, min, n, from: vec![0; (n[0] * n[1]) as usize + 1], free: vec![], list: vec![0; pieces.len()], at: vec![0; pieces.len()], cell: vec![] };
        g.cell = pieces.iter().map(|p| { let (x, y) = g.key(p.a); (x.clamp(0, n[0] - 1) * n[1] + y.clamp(0, n[1] - 1)) as u32 }).collect();
        for &c in &g.cell {
            g.from[c as usize + 1] += 1;
        }
        for k in 1..g.from.len() {
            g.from[k] += g.from[k - 1];
        }
        g.free = vec![0; g.from.len() - 1];
        for (i, &c) in g.cell.iter().enumerate() {
            let q = g.from[c as usize] + g.free[c as usize];
            g.free[c as usize] += 1;
            (g.list[q as usize], g.at[i]) = (i as u32, q);
        }
        used.iter().enumerate().filter(|u| *u.1).for_each(|(i, _)| g.take(i));
        g
    }
    fn key(&self, p: P) -> (i64, i64) {
        (((p[0] - self.min[0]) / self.size).floor() as i64, ((p[1] - self.min[1]) / self.size).floor() as i64)
    }
    fn swap(&mut self, k: usize, to: u32) {
        let (here, other) = (self.at[k], self.list[to as usize]);
        self.list.swap(here as usize, to as usize);
        (self.at[k], self.at[other as usize]) = (to, here);
    }
    /// Stück verbraucht
    fn take(&mut self, k: usize) {
        let c = self.cell[k] as usize;
        self.free[c] -= 1;
        self.swap(k, self.from[c] + self.free[c]);
    }
    /// Stück wieder frei
    fn give(&mut self, k: usize) {
        let c = self.cell[k] as usize;
        self.swap(k, self.from[c] + self.free[c]);
        self.free[c] += 1;
    }
    /// freie Stücke der Zelle (x, y)
    fn cell_free(&self, x: i64, y: i64) -> &[u32] {
        if x < 0 || y < 0 || x >= self.n[0] || y >= self.n[1] {
            return &[];
        }
        let c = (x * self.n[1] + y) as usize;
        &self.list[self.from[c] as usize..(self.from[c] + self.free[c]) as usize]
    }
    /// Das freie Stück, das am nächsten bei `p` beginnt (höchstens `tol` entfernt); bei gleichem Abstand das mit der größten Nummer
    fn nearest(&self, pieces: &[Piece], p: P, tol: f64) -> Option<usize> {
        let (kx, ky) = self.key(p);
        let (mut best, mut found) = (tol, None);
        let mut r = 0i64;
        // alles in Ring r ist mindestens (r − 1) Zellen entfernt
        while (r - 1) as f64 * self.size <= best * (1.0 + 1e-9) {
            for x in kx - r..=kx + r {
                let step = if x == kx - r || x == kx + r { 1 } else { (2 * r).max(1) };
                let mut y = ky - r;
                while y <= ky + r {
                    for &k in self.cell_free(x, y) {
                        let k = k as usize;
                        let dd = hypot2(pieces[k].a[0] - p[0], pieces[k].a[1] - p[1]);
                        if dd < best || (dd == best && found.is_none_or(|n| k > n)) {
                            (best, found) = (dd, Some(k));
                        }
                    }
                    y += step;
                }
            }
            r += 1;
        }
        found
    }
    /// Alle freien Stücke, die höchstens `tol` von `p` entfernt beginnen (in beliebiger Reihenfolge)
    fn near(&self, pieces: &[Piece], p: P, tol: f64, mut each: impl FnMut(usize)) {
        let (kx, ky) = self.key(p);
        let r = (tol / self.size).floor() as i64 + 1;
        for x in kx - r..=kx + r {
            for y in ky - r..=ky + r {
                for &k in self.cell_free(x, y) {
                    let a = pieces[k as usize].a;
                    if hypot2(a[0] - p[0], a[1] - p[1]) <= tol {
                        each(k as usize);
                    }
                }
            }
        }
    }
}

/// Dieselben Stücke in einem groben Raster (Zellen etwa `tol` groß: ist überhaupt etwas in der Nähe?) und in einem feinen (liegen
/// Hunderte in der Nähe, findet es das nächste schnell)
struct Starts {
    wide: StartGrid,
    fine: StartGrid,
}
impl Starts {
    fn new(pieces: &[Piece], used: &[bool], tol: f64) -> Self {
        Starts { wide: StartGrid::new(pieces, used, tol * 1.01), fine: StartGrid::new(pieces, used, tol / 40.0) }
    }
    fn take(&mut self, k: usize) {
        self.wide.take(k);
        self.fine.take(k);
    }
    fn give(&mut self, k: usize) {
        self.wide.give(k);
        self.fine.give(k);
    }
    fn nearest(&self, pieces: &[Piece], p: P, tol: f64) -> Option<usize> {
        let (x, y) = self.wide.key(p);
        let many: usize = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))).map(|(x, y)| self.wide.cell_free(x, y).len()).sum();
        match many {
            0 => None,
            1..=60 => self.wide.nearest(pieces, p, tol),
            _ => self.fine.nearest(pieces, p, tol),
        }
    }
}

/// Von welchen Stücken aus kann ein Weg überhaupt wieder am eigenen Anfang ankommen? Weitergehen darf er höchstens an ein
/// Stück, das am selben Punkt beginnt oder höchstens tol entfernt. Was keinen Vorgänger oder keinen Nachfolger hat, liegt auf
/// keinem Rundweg; es fällt weg, danach das nächste usw. Übrig bleibt mindestens jedes Stück, das auf einem Rundweg liegt.
/// Bereits verbrauchte Stücke zählen nicht mehr mit. Liegen so viele Anfänge dicht beieinander, dass sich das Aussortieren nicht
/// lohnt, bleibt alles stehen
fn on_a_loop(pieces: &[Piece], used: &[bool], by_start: &ByStart, grid: Option<&Starts>, tol: f64) -> Vec<bool> {
    let n = pieces.len();
    let mut next: Vec<Vec<usize>> = vec![vec![]; n];
    let mut prev: Vec<Vec<usize>> = vec![vec![]; n];
    let mut ways = 0;
    for (i, pc) in pieces.iter().enumerate().filter(|(i, _)| !used[*i]) {
        next[i].extend(by_start.at(pc.b_id).iter().filter(|&&k| !used[k]));
        if let Some(g) = grid {
            g.wide.near(pieces, pc.b, tol, |k| {
                if pieces[k].a_id != pc.b_id {
                    next[i].push(k);
                }
            });
        }
        ways += next[i].len();
        if ways > 50 * n {
            return used.iter().map(|u| !u).collect();
        }
        for &k in &next[i] {
            prev[k].push(i);
        }
    }
    let (mut outs, mut ins): (Vec<usize>, Vec<usize>) = (next.iter().map(Vec::len).collect(), prev.iter().map(Vec::len).collect());
    let mut keep = vec![true; n];
    let mut gone: Vec<usize> = (0..n).filter(|&i| outs[i] == 0 || ins[i] == 0).collect();
    while let Some(i) = gone.pop() {
        if !std::mem::replace(&mut keep[i], false) {
            continue;
        }
        for &k in &next[i] {
            ins[k] -= 1;
            if ins[k] == 0 {
                gone.push(k);
            }
        }
        for &k in &prev[i] {
            outs[k] -= 1;
            if outs[k] == 0 {
                gone.push(k);
            }
        }
    }
    keep
}

/// Nach so vielen vergeblichen Schritten (und 100 je Stück) hört das Verbinden auf. Die richtigen Bahnen sind dann längst gefunden;
/// übrig sind Tausende kurze Reste eines zittrigen Umrisses, die sich nicht schließen und jeden Weg probieren ließen (Minuten).
/// Fehlt doch etwas, merkt es `complete`
const VAIN: usize = 2_000_000;
/// Behaltene Stücke wieder zu geschlossenen Konturen verbinden.
/// tol: liegen zwei Kreuzungspunkte fast aufeinander, fällt das winzige Stück dazwischen weg – dann darf am
/// nächsten Stück weitergemacht werden, das höchstens tol entfernt beginnt.
fn chain_pieces(pieces: &[Piece], tol: f64) -> Vec<Vec<P>> {
    let by_start = ByStart::new(pieces);
    // erst bauen, wenn ein Weg wirklich in einer Sackgasse endet
    let mut grid: Option<Starts> = None;
    let mut may_close: Option<Vec<bool>> = None;
    // Schritte auf gescheiterten Wegen und ob seit dem letzten Aussortieren eine Kontur fertig wurde
    let (mut lost, mut newer) = (0usize, false);
    let mut vain = 0usize;
    let mut used = vec![false; pieces.len()];
    let mut loops: Vec<Vec<P>> = Vec::new();

    for s in 0..pieces.len() {
        // Ein gescheiterter Weg ändert nichts (seine Stücke werden wieder frei). Darum darf ein Start, der sicher scheitert, entfallen:
        // Bei einer Kontur mit Lücke liefe sonst jedes der tausend Stücke denselben Weg bis zur Lücke
        if used[s] || may_close.as_ref().is_some_and(|m| !m[s]) {
            continue;
        }
        let start_id = pieces[s].a_id;
        // Weg als Stapel: (Stück, andere Stücke, die am selben Punkt weitergingen). Endet ein Weg in einer Sackgasse,
        // geht es zurück zur letzten Gabelung (Kreuzungspunkt mit mehreren Stücken) und dort den anderen Weg entlang
        let mut walk: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut cur: Option<usize> = Some(s);
        let mut alts: Vec<usize> = Vec::new();
        let mut back = 0;
        let mut steps = 0;
        let mut ok = false;
        loop {
            if let Some(c) = cur.filter(|&c| !used[c]) {
                used[c] = true;
                if let Some(g) = &mut grid {
                    g.take(c);
                }
                walk.push((c, std::mem::take(&mut alts)));
                steps += 1;
                let (end_id, end_p) = (pieces[c].b_id, pieces[c].b);
                if end_id == start_id {
                    ok = true;
                    break;
                }
                let mut free = by_start.at(end_id).iter().copied().filter(|&k| !used[k]);
                let mut next = free.next();
                let others: Vec<usize> = free.collect();
                if next.is_none() && tol > 0.0 {
                    if walk.len() > 2 && hypot2(end_p[0] - pieces[s].a[0], end_p[1] - pieces[s].a[1]) <= tol {
                        ok = true;
                        break;
                    }
                    next = grid.get_or_insert_with(|| Starts::new(pieces, &used, tol)).nearest(pieces, end_p, tol);
                }
                if next.is_some() {
                    cur = next;
                    alts = others;
                    continue;
                }
            }
            // Sackgasse: zurück bis zu einer Gabelung mit einem noch freien anderen Stück (höchstens 64-mal je Kontur)
            let mut resumed = false;
            while back < 64 && walk.len() > 1 {
                let (c, mut other) = walk.pop().unwrap_or((s, Vec::new()));
                used[c] = false;
                if let Some(g) = &mut grid {
                    g.give(c);
                }
                other.retain(|&k| !used[k]);
                if !other.is_empty() {
                    cur = Some(other.remove(0));
                    alts = other;
                    back += 1;
                    resumed = true;
                    break;
                }
            }
            if !resumed {
                break;
            }
        }
        if ok {
            newer = true;
            loops.push(clean_polygon(&walk.iter().map(|(c, _)| pieces[*c].a).collect::<Vec<P>>()));
        } else {
            // gescheiterter Weg: seine Stücke bleiben für die anderen Konturen frei (als Start wird jedes Stück nur einmal versucht)
            for (c, _) in &walk {
                used[*c] = false;
                if let Some(g) = &mut grid {
                    g.give(*c);
                }
            }
            vain += steps;
            if vain > VAIN + 100 * pieces.len() {
                break;
            }
            // einmal nach dem ersten gescheiterten Weg, danach wieder, wenn sich bei vielen gescheiterten Wegen etwas geändert hat
            lost += walk.len();
            if may_close.is_none() || (newer && lost > 20 * pieces.len()) {
                if tol > 0.0 && grid.is_none() {
                    grid = Some(Starts::new(pieces, &used, tol));
                }
                may_close = Some(on_a_loop(pieces, &used, &by_start, grid.as_ref(), tol));
                (lost, newer) = (0, false);
            }
        }
    }
    loops
}

/// Einfaches Raster, damit die Suche auch bei vielen Punkten schnell bleibt. Die Strecken der Zellen liegen spaltenweise
/// hintereinander: `from[Spalte * ny + Zeile]` ist der Anfang einer Zelle in `list`, übereinander liegende Zellen sind also
/// ein einziges Stück, und leere kosten nichts
struct SegmentGrid<'a> {
    from: Vec<u32>,
    list: Vec<u32>,
    nx: i64,
    ny: i64,
    /// Nummer der ersten Spalte und Zeile
    first: [f64; 2],
    size: f64,
    /// Kasten um alle Punkte (kleinstes X, Y, größtes X, Y): Außerhalb gibt es keine Zellen
    bounds: [f64; 4],
    pts: &'a [P],
}

impl<'a> SegmentGrid<'a> {
    fn new(pts: &'a [P]) -> Self {
        let inf = f64::INFINITY;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (inf, -inf, inf, -inf);
        for p in pts {
            min_x = mn(min_x, p[0]);
            max_x = mx(max_x, p[0]);
            min_y = mn(min_y, p[1]);
            max_y = mx(max_y, p[1]);
        }
        let span = mx(mx(max_x - min_x, max_y - min_y), 1e-6);
        let size = mx(span / mx(4.0, (pts.len() as f64).sqrt() * 2.0), 1e-4);
        let first = [(min_x / size).floor(), (min_y / size).floor()];
        // höchstens etwa 2·√n Spalten und Zeilen; Unsinn (NaN, unendlich) ergibt ein leeres Raster
        let count = |hi: f64, lo: f64| ((hi / size).floor() - lo + 1.0).clamp(0.0, 1e5) as i64;
        let (nx, ny) = (count(max_x, first[0]), count(max_y, first[1]));
        let mut g = SegmentGrid { from: vec![0; (nx * ny) as usize + 1], list: vec![], nx, ny, first, size, bounds: [min_x, min_y, max_x, max_y], pts };
        let n = pts.len();
        // erst zählen, dann einsortieren
        for i in 0..n {
            let [x0, x1, y0, y1] = g.cells(pts[i], pts[(i + 1) % n]);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    g.from[(x * g.ny + y) as usize + 1] += 1;
                }
            }
        }
        for k in 1..g.from.len() {
            g.from[k] += g.from[k - 1];
        }
        g.list = vec![0; g.from.last().map_or(0, |&n| n as usize)];
        let mut at = g.from.clone();
        for i in 0..n {
            let [x0, x1, y0, y1] = g.cells(pts[i], pts[(i + 1) % n]);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    let k = &mut at[(x * g.ny + y) as usize];
                    g.list[*k as usize] = i as u32;
                    *k += 1;
                }
            }
        }
        g
    }

    /// Spalten und Zeilen (erste, letzte), die das Rechteck um a und b berührt
    fn cells(&self, a: P, b: P) -> [i64; 4] {
        let at = |v: f64, k: usize, n: i64| ((v / self.size).floor() - self.first[k]).clamp(-1.0, n as f64) as i64;
        [
            at(mn(a[0], b[0]), 0, self.nx).max(0),
            at(mx(a[0], b[0]), 0, self.nx).min(self.nx - 1),
            at(mn(a[1], b[1]), 1, self.ny).max(0),
            at(mx(a[1], b[1]), 1, self.ny).min(self.ny - 1),
        ]
    }

    /// Strecken in den Zellen y0 … y1 einer Spalte
    fn column(&self, x: i64, y0: i64, y1: i64) -> &[u32] {
        if y0 > y1 {
            return &[];
        }
        &self.list[self.from[(x * self.ny + y0) as usize] as usize..self.from[(x * self.ny + y1) as usize + 1] as usize]
    }

    /// Strecken in den Zellen um a–b, jede einmal, in der Reihenfolge des ersten Auftretens
    /// (`seen` merkt je Strecke, für welches `tag` sie schon genannt wurde)
    fn candidates(&self, a: P, b: P, tag: usize, seen: &mut [usize], out: &mut Vec<usize>) {
        out.clear();
        let [x0, x1, y0, y1] = self.cells(a, b);
        for x in x0..=x1 {
            for &i in self.column(x, y0, y1) {
                let i = i as usize;
                if seen[i] != tag {
                    seen[i] = tag;
                    out.push(i);
                }
            }
        }
    }

    /// Abstand des Punkts zur nächsten Strecke: Ring für Ring um seine Zelle, bis die nächsten Zellen weiter weg sind
    fn distance(&self, px: f64, py: f64) -> f64 {
        let (n, s) = (self.pts.len(), self.size);
        let at = |v: f64, k: usize, n: i64| ((v / s).floor() - self.first[k]).clamp(0.0, (n - 1).max(0) as f64) as i64;
        let (cx, cy) = (at(px, 0, self.nx), at(py, 1, self.ny));
        let mut best = f64::INFINITY;
        for r in 0..=self.nx.max(self.ny) {
            if (r - 1) as f64 * s > best * (1.0 + 1e-9) + s * 1e-3 {
                break;
            }
            for x in (cx - r).max(0)..=(cx + r).min(self.nx - 1) {
                let whole = x == cx - r || x == cx + r;
                let rows = if whole { [(cy - r, cy + r), (1, 0)] } else { [(cy - r, cy - r), (cy + r, cy + r)] };
                for (y0, y1) in rows {
                    for &i in self.column(x, y0.max(0), y1.min(self.ny - 1)) {
                        let i = i as usize;
                        best = mn(best, seg_dist(px, py, self.pts[i], self.pts[(i + 1) % n]));
                    }
                }
            }
        }
        best
    }

    /// Liegt irgendein Teil der Kontur näher als "limit" am Punkt?
    fn nearer_than(&self, px: f64, py: f64, limit: f64) -> bool {
        self.near_from(&mut 0, px, py, limit)
    }
    /// Dasselbe, aber zuerst mit der Strecke `last`; die gefundene steht danach dort. Nebeneinander liegenden Punkten ist oft
    /// dieselbe Strecke zu nah, und die Suche entfällt
    fn near_from(&self, last: &mut usize, px: f64, py: f64, limit: f64) -> bool {
        let n = self.pts.len();
        // Nur der Teil des Suchkastens über der Kontur: Bei einer winzigen Form und einem großen Werkzeug wären es sonst
        // Milliarden leere Zellen, und das Programm hängt (Kreis Ø 0,1 mm um 49,9 mm nach innen).
        // Liegt der Kasten ganz daneben, sind es keine Zellen (lo > hi). Eine Zelle Luft, damit die letzte Stelle nicht zählt.
        let (b, s) = (self.bounds, self.size);
        let lo = [mx(px - limit, b[0] - s), mx(py - limit, b[1] - s)];
        let hi = [mn(px + limit, b[2] + s), mn(py + limit, b[3] + s)];
        if limit.is_nan() || limit < 0.0 || lo[0] > hi[0] || lo[1] > hi[1] {
            return false;
        }
        let near = |i: usize| {
            let [dx, dy] = seg_way(px, py, self.pts[i], self.pts[(i + 1) % n]);
            // die Wurzel ist nur an der Grenze nötig
            let (d2, l2) = (dx * dx + dy * dy, limit * limit);
            d2 < l2 * (1.0 + 1e-9) && (d2 < l2 * (1.0 - 1e-9) || hypot2(dx, dy) < limit)
        };
        if *last < n && near(*last) {
            return true;
        }
        let [x0, x1, _, _] = self.cells(lo, hi);
        // von der Spalte des Punktes nach außen: Liegt etwas zu nah, dann meist dort. Je Spalte nur die Zeilen im Kreis
        let mid = (((px / s).floor() - self.first[0]).clamp(-1.0, self.nx as f64) as i64).clamp(x0, x1.max(x0));
        let air = s * 1e-3 + limit * 1e-9;
        for k in 0..=(x1 - x0) {
            for x in [mid - k, mid + k].into_iter().take(if k == 0 { 1 } else { 2 }) {
                if x < x0 || x > x1 {
                    continue;
                }
                let left = (self.first[0] + x as f64) * s;
                let side = mx(mx(left - px, px - (left + s)), 0.0) - air;
                if side > limit {
                    continue;
                }
                let half = if side > 0.0 { (limit * limit - side * side).sqrt() } else { limit } + air;
                let [_, _, y0, y1] = self.cells([px, py - half], [px, py + half]);
                if let Some(&i) = self.column(x, y0, y1).iter().find(|&&i| near(i as usize)) {
                    *last = i as usize;
                    return true;
                }
            }
        }
        false
    }
}

fn seg_dist(px: f64, py: f64, a: P, b: P) -> f64 {
    let [dx, dy] = seg_way(px, py, a, b);
    hypot2(dx, dy)
}
/// Weg vom Punkt zur nächsten Stelle der Strecke
fn seg_way(px: f64, py: f64, a: P, b: P) -> P {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let mut t = if l2 > 0.0 { ((px - a[0]) * dx + (py - a[1]) * dy) / l2 } else { 0.0 };
    t = mx(0.0, mn(1.0, t));
    [px - (a[0] + t * dx), py - (a[1] + t * dy)]
}


/// Für das Fenster (WebAssembly polyoffset_parts), Punkte als {x, y}: op "offset" { pts, d, tol } → [[P]],
/// "simplify" { pts, tol, closed } → Nummern der Punkte, die bleiben
#[allow(dead_code)]
pub fn parts(a: &serde_json::Value) -> Result<serde_json::Value, String> {
    use serde_json::{json, Value};
    let pt = |v: &Value| -> P { [v.get("x").and_then(|x| x.as_f64()).unwrap_or(f64::NAN), v.get("y").and_then(|x| x.as_f64()).unwrap_or(f64::NAN)] };
    let pts: Vec<P> = a["pts"].as_array().map(|l| l.iter().map(pt).collect()).unwrap_or_default();
    let out = |l: &[P]| -> Value { json!(l.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>()) };
    let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
    match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "offset" => Ok(json!(offset_polygon(&pts, num("d"), num("tol")).iter().map(|l| out(l)).collect::<Vec<_>>())),
        // Nummern der Punkte, die bleiben (das Fenster nimmt seine eigenen Punkte – mit allem, was daran hängt)
        "simplify" => Ok(json!(if a["closed"].as_bool().unwrap_or(true) { simplify_polygon_idx(&pts, num("tol")) } else { simplify_polyline_idx(&pts, num("tol")) })),
        o => Err(format!("polyoffset_parts: unknown op {o}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::HashMap;

    fn square(s: f64) -> Vec<P> {
        vec![[0.0, 0.0], [s, 0.0], [s, s], [0.0, s]]
    }

    /// Früher Milliarden leere Zellen: das Programm blieb hängen
    /// Flügelrippe mit einem Schlitz: die Engstelle ist genau so breit wie das Werkzeug. Früher kam hier „passt nicht hinein“
    #[test]
    fn a_neck_as_wide_as_the_tool() {
        let rib: Vec<P> = include_str!("../../native/tests/fixtures/neck_outline.txt").lines().map(|l| l.split_once(' ').map(|(x, y)| [x.parse().unwrap(), y.parse().unwrap()]).unwrap()).collect();
        let area = |d: f64| offset_polygon(&rib, d, 0.01).iter().map(|r| polygon_area(r)).sum::<f64>();
        let mut last = area(-3.4);
        for k in 1..=40 {
            let now = area(-3.4 - 0.005 * k as f64);
            // die Fläche nimmt gleichmäßig ab: Randlänge (höchstens 300 mm) mal 0,005 mm, dazu höchstens ein Tausendstel Abstand
            assert!(now > 800.0 && now <= last + 0.05 && last - now < 2.6, "{k}: {last} {now}");
            last = now;
        }
        // zu dickes Werkzeug: weiterhin keine Bahn, auch wenn nur Tausendstel fehlen
        for (w, d, n) in [(10.0, -4.9, 1), (10.0, -5.001, 0), (10.0, -6.0, 0)] {
            assert_eq!(offset_polygon(&[[0.0, 0.0], [40.0, 0.0], [40.0, w], [0.0, w]], d, 0.01).len(), n, "{w} {d}");
        }
    }

    /// Umrisse von Bäumen (Schmuckständer) nach einem Versatz nach außen: winzige Zickzack-Kanten und ein Stachel von 0,007 mm
    /// darin ließen den Weg zurück nirgends zugehen, und vom ganzen Baum blieb nichts übrig
    #[test]
    fn zigzags_and_spikes_do_not_lose_the_shape() {
        for (file, d, area) in [
            (include_str!("../../native/tests/fixtures/tree_outline.txt"), 5.2, 7901.7),
            (include_str!("../../native/tests/fixtures/tree_outline_spike.txt"), 7.8, 15100.0),
        ] {
            let tree: Vec<P> = file.lines().map(|l| l.split_once(' ').map(|(x, y)| [x.parse().unwrap(), y.parse().unwrap()]).unwrap()).collect();
            let back = offset_polygon(&tree, -d, 0.005);
            assert_eq!(back.len(), 1, "{d}");
            assert!((polygon_area(&back[0]) - area).abs() < 0.02 * area, "{d}: {}", polygon_area(&back[0]));
            assert!(complete(&tree, -d, 0.005, &back));
            // nicht näher am Rand: ein Bogen aus Sehnen höchstens 0,005 mm
            let edge = SegmentGrid::new(&tree);
            assert!(back[0].iter().all(|q| !edge.nearer_than(q[0], q[1], d - 0.005)), "{d}");
        }
        // von Hand: ein Stachel von 0,01 mm am Quadrat verschwindet, eine Ecke mit spitzem Winkel und langen Kanten bleibt
        let q = no_spikes(&[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [10.01, 5.0], [10.0, 5.0 + 1e-6], [10.0, 10.0], [0.0, 10.0]], 0.02);
        assert_eq!(q.iter().map(|p| p[0]).fold(0.0, f64::max), 10.0);
        assert_eq!(no_spikes(&[[0.0, 0.0], [50.0, 1.0], [0.0, 2.0], [-5.0, 1.0]], 0.02).len(), 4);
    }

    /// the middle of fine circles, gears and stars, where hundreds of circles around the corners meet almost in one point: this took
    /// half a minute per ring, now the line at exactly this distance is followed
    #[test]
    fn a_crowded_centre_is_finished_at_once() {
        let round = |n: usize, r: &dyn Fn(f64) -> f64| -> Vec<P> {
            (0..n).map(|i| i as f64 / n as f64 * std::f64::consts::TAU).map(|a| [50.0 + r(a) * a.cos(), 40.0 + r(a) * a.sin()]).collect()
        };
        let circle = round(1000, &|_| 20.0);
        let inner = 20.0 * (std::f64::consts::PI / 1000.0).cos();
        assert!(crowded(&circle, -19.0) && !crowded(&circle, -0.1) && !crowded(&circle[..120], -19.0), "small shapes keep the old way");
        assert!(offset_polygon(&circle, -(inner + 1e-7), 0.01).is_empty(), "the tool is a hair too big");
        assert!(offset_polygon(&circle, -(inner + 1.0), 0.01).is_empty());
        for rest in [2.0, 0.02] {
            let (l, e) = (level_offset(&circle, rest - inner, 0.01).unwrap(), rest * rest * std::f64::consts::PI);
            // the ring is simplified by a thousandth of a millimetre, so its edge may be off by that much
            let off = (polygon_area(&l[0]) - e).abs() / (rest * std::f64::consts::TAU);
            assert!(l.len() == 1 && off < 0.0012, "{rest}: {} {} {off}", l.len(), polygon_area(&l[0]));
        }
        // ein Stern mit 90 Spitzen: dort fehlte dem ersten Versuch ein Stück, und die Flächen-Rechnung gab nach 12 s auf
        let star = round(1000, &|a| 62.0 * (0.75 + 0.2 * (90.0 * a).sin()));
        let mut last = f64::MAX;
        for k in 20..32 {
            let now: f64 = offset_polygon(&star, -(1.5 + 1.2 * k as f64), 0.01).iter().map(|l| polygon_area(l)).sum();
            assert!(now < last || (now == 0.0 && last == 0.0), "{k}: every ring is smaller than the one before: {last} {now}");
            last = now;
        }
        assert_eq!(last, 0.0);
    }

    /// leaving out the crossings that only border dropped pieces does not change a single kept piece
    /// An ellipse drawn with 1000 points that all shake a little, like the outline of a traced picture
    fn shaky(points: usize, by: f64, seed: u64) -> Vec<P> {
        let mut x = seed;
        let mut r = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % 20_001) as f64 / 10_000.0 - 1.0
        };
        (0..points)
            .map(|i| {
                let a = i as f64 / points as f64 * std::f64::consts::TAU;
                [100.0 + 40.0 * a.cos() + by * r(), 70.0 + 33.0 * a.sin() + by * r()]
            })
            .collect()
    }

    /// Next to the real path there were up to dozens of rings as thin as a hair: the machine lifted and plunged for each of them
    #[test]
    fn a_shaky_outline_gives_one_path() {
        let mut before = 0;
        for (k, by) in [0.002, 0.01, 0.03, 0.01, 0.03].into_iter().enumerate() {
            let p = shaky(1000, by, 77 + k as u64);
            for d in [-15.9, -8.7, 8.0] {
                before += offset_once(&p, d, 0.01).len();
                let l = offset_polygon(&p, d, 0.01);
                assert_eq!(l.len(), 1, "{by} {d}");
                // an ellipse at this distance: all the way round, and only once
                assert!(complete(&p, d, 0.01, &l) && rounds(&l[0], 0.06) == 1, "{by} {d}");
            }
        }
        assert!(before > 40, "{before}: the rings this test is about are not there any more");
    }

    #[test]
    fn only_rings_right_beside_a_larger_one_go() {
        let at = |x: f64, y: f64, w: f64, h: f64| vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        // Not the result of a real outline: with a tool this thin everything is allowed to be missing
        let tidy = |rings: &[Vec<P>]| without_doubles(&[[0.0, 0.0], [1e-9, 0.0], [0.0, 1e-9]], -1e-3, 0.01, rings.to_vec());
        let (big, other) = (at(0.0, 0.0, 50.0, 30.0), at(50.2, 0.0, 4.0, 30.0));
        // as thin as the others, but 0.1 mm away: there the tool has not been
        let apart = at(10.0, 30.1, 3.0, 0.004);
        let hair = at(20.0, 30.01, 3.0, 0.004);
        // starts beside the large ring and leads away from it
        let away = at(50.01, 10.0, 0.5, 0.004);
        assert_eq!(tidy(&[hair.clone(), big.clone(), apart.clone(), other.clone(), away.clone()]), vec![big.clone(), apart, other, away]);
        assert_eq!(tidy(&[hair.clone()]), vec![hair.clone()], "alone it is the path");
        assert_eq!(tidy(&[hair.clone(), hair.clone()]).len(), 1);
    }

    #[test]
    fn a_path_goes_round_only_once() {
        let round = |by: f64| -> Vec<P> { (0..90).map(|i| (i as f64 * 4.0).to_radians()).map(|a| [(20.0 + by) * a.cos(), (12.0 + by) * a.sin()]).collect() };
        let twice = [round(0.0), round(0.01)].concat();
        assert_eq!((rounds(&round(0.0), 0.06), rounds(&twice, 0.06)), (1, 2));
        assert_eq!(one_round(&round(0.0), 0.03), None);
        let l = one_round(&twice, 0.03).unwrap();
        assert!((89..=91).contains(&l.len()) && rounds(&l, 0.06) == 1, "{}", l.len());
        // rounds that are further apart than that are a path of their own
        assert_eq!(one_round(&[round(0.0), round(1.0)].concat(), 0.03), None);
    }

    /// Thousands of short leftovers that do not join: every start tried every way, for minutes
    #[test]
    fn hopeless_leftovers_do_not_take_minutes() {
        let t = std::time::Instant::now();
        for (by, d, tol) in [(0.01, 10.666, 0.02), (0.01, 11.838, 0.01), (0.002, -10.558, 0.01)] {
            let p = shaky(1000, by, 5);
            let l = offset_polygon(&p, d, tol);
            assert!(!l.is_empty() && complete(&p, d, tol, &l), "{d}");
        }
        assert!(t.elapsed().as_secs() < 60);
    }

    #[test]
    fn trimmed_crossings_keep_the_same_pieces() {
        let n = 560;
        let pts: Vec<P> = (0..n).map(|i| i as f64 / n as f64 * std::f64::consts::TAU).map(|a| [50.0 + 20.0 * a.cos(), 40.0 + 19.99 * a.sin()]).collect();
        let d = -19.9;
        let (raw, arc) = build_raw_offset(&pts, d, 0.01);
        let (grid, limit) = (SegmentGrid::new(&pts), -d * (1.0 - 1e-9) - 1e-9);
        let keep = |p: &Piece| !grid.nearer_than((p.a[0] + p.b[0]) / 2.0, (p.a[1] + p.b[1]) / 2.0, limit);
        let plain = split_at_intersections(&raw, &arc, &|_, _, _| false, keep);
        let quick = split_at_intersections(&raw, &arc, &|m, half, _| grid.nearer_than(m[0], m[1], limit - half - 1e-5), keep);
        assert!(plain.len() > 100 && raw.len() > TRIM, "{} {}", plain.len(), raw.len());
        assert!(plain.len() == quick.len() && plain.iter().zip(&quick).all(|(x, y)| x.a == y.a && x.b == y.b && x.arc == y.arc));
    }

    /// outside, inside, with the corners the other way round: the same area as the normal way, and never nearer to the edge
    #[test]
    fn the_line_at_one_distance_is_the_offset() {
        let l_shape = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 12.0], [14.0, 12.0], [14.0, 25.0], [0.0, 25.0]];
        for pts in [l_shape.clone(), l_shape.iter().rev().copied().collect()] {
            for d in [-5.9, -3.0, -0.5, 0.5, 4.0] {
                let (a, b) = (offset_polygon(&pts, d, 0.01), level_offset(&pts, d, 0.01).unwrap());
                let sum = |l: &[Vec<P>]| l.iter().map(|r| polygon_area(r)).sum::<f64>();
                assert!(a.len() == b.len() && (sum(&a) - sum(&b)).abs() < 0.5, "{d}: {} {} / {} {}", a.len(), sum(&a), b.len(), sum(&b));
                let grid = SegmentGrid::new(&pts);
                assert!(b.iter().flatten().all(|p| (grid.distance(p[0], p[1]) - d.abs()).abs() < 1e-5), "{d}: every point has this distance");
            }
        }
    }

    #[test]
    fn a_tiny_shape_far_inward_is_simply_gone() {
        let c: Vec<P> = (0..64).map(|k| 2.0 * std::f64::consts::PI * k as f64 / 64.0).map(|t| [0.05 * t.cos(), 0.05 * t.sin()]).collect();
        assert!(offset_polygon(&c, -49.9, 0.01).is_empty());
    }

    /// Der Suchkasten ist nur verkleinert: dieselbe Antwort wie der Vergleich mit jeder Strecke
    /// So stand das Ketten vorher da: jeder Start läuft seinen Weg, und die nächsten Stücke sucht eine Schleife über alle
    fn chain_plain(pieces: &[Piece], tol: f64) -> Vec<Vec<P>> {
        let mut by_start: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, pc) in pieces.iter().enumerate() {
            by_start.entry(pc.a_id).or_default().push(i);
        }
        let mut used = vec![false; pieces.len()];
        let mut loops: Vec<Vec<P>> = Vec::new();

        for s in 0..pieces.len() {
            if used[s] {
                continue;
            }
            let start_id = pieces[s].a_id;
            // Weg als Stapel: (Stück, andere Stücke, die am selben Punkt weitergingen). Endet ein Weg in einer Sackgasse,
            // geht es zurück zur letzten Gabelung (Kreuzungspunkt mit mehreren Stücken) und dort den anderen Weg entlang
            let mut walk: Vec<(usize, Vec<usize>)> = Vec::new();
            let mut cur: Option<usize> = Some(s);
            let mut alts: Vec<usize> = Vec::new();
            let mut back = 0;
            let mut ok = false;
            loop {
                if let Some(c) = cur.filter(|&c| !used[c]) {
                    used[c] = true;
                    walk.push((c, std::mem::take(&mut alts)));
                    let (end_id, end_p) = (pieces[c].b_id, pieces[c].b);
                    if end_id == start_id {
                        ok = true;
                        break;
                    }
                    let mut next: Vec<usize> = by_start.get(&end_id).map(|n| n.iter().copied().filter(|&k| !used[k]).collect()).unwrap_or_default();
                    if next.is_empty() && tol > 0.0 {
                        if walk.len() > 2 && hypot2(end_p[0] - pieces[s].a[0], end_p[1] - pieces[s].a[1]) <= tol {
                            ok = true;
                            break;
                        }
                        let mut best = tol;
                        for k in 0..pieces.len() {
                            if used[k] {
                                continue;
                            }
                            let dd = hypot2(pieces[k].a[0] - end_p[0], pieces[k].a[1] - end_p[1]);
                            if dd <= best {
                                best = dd;
                                next = vec![k];
                            }
                        }
                    }
                    if !next.is_empty() {
                        cur = Some(next.remove(0));
                        alts = next;
                        continue;
                    }
                }
                // Sackgasse: zurück bis zu einer Gabelung mit einem noch freien anderen Stück (höchstens 64-mal je Kontur)
                let mut resumed = false;
                while back < 64 && walk.len() > 1 {
                    let (c, mut other) = walk.pop().unwrap_or((s, Vec::new()));
                    used[c] = false;
                    other.retain(|&k| !used[k]);
                    if !other.is_empty() {
                        cur = Some(other.remove(0));
                        alts = other;
                        back += 1;
                        resumed = true;
                        break;
                    }
                }
                if !resumed {
                    break;
                }
            }
            if ok {
                loops.push(clean_polygon(&walk.iter().map(|(c, _)| pieces[*c].a).collect::<Vec<P>>()));
            } else {
                // gescheiterter Weg: seine Stücke bleiben für die anderen Konturen frei (als Start wird jedes Stück nur einmal versucht)
                for (c, _) in &walk {
                    used[*c] = false;
                }
            }
        }
        loops
    }

    /// Viele zufällige Kontur-Reste mit Lücken, Gabelungen und fast gleichen Punkten: dieselben Konturen wie ohne Abkürzung
    #[test]
    fn chains_with_gaps_are_the_same_as_without_the_shortcut() {
        let mut seed = 7u64;
        let mut rnd = |n: usize| -> usize {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % n
        };
        let (mut closed, mut open) = (0, 0);
        for case in 0..400 {
            let n = 6 + rnd(60);
            let mut pcs: Vec<Piece> = Vec::new();
            // ein paar Kreise aus Stücken, dazu Sprünge auf andere Punkte (Gabelungen)
            let p = |i: usize| -> P { let a = i as f64 * std::f64::consts::TAU / n as f64; [10.0 * a.cos(), 10.0 * a.sin()] };
            for i in 0..n {
                pcs.push(Piece { a: p(i), b: p((i + 1) % n), a_id: i, b_id: (i + 1) % n, arc: false });
            }
            for _ in 0..rnd(6) {
                let (i, k) = (rnd(n), rnd(n));
                pcs.push(Piece { a: p(i), b: p(k), a_id: i, b_id: k, arc: false });
            }
            // Lücken: Stücke fehlen, oder ihr Ende hat eine andere Kennung (knapp daneben)
            for _ in 0..rnd(4) {
                let k = rnd(pcs.len());
                pcs.remove(k);
            }
            for g in 0..rnd(5) {
                let k = rnd(pcs.len());
                pcs[k].b_id = 1000 + g;
                pcs[k].b[0] += rnd(5) as f64 * 0.03;
            }
            for _ in 0..rnd(20) {
                let (i, k) = (rnd(pcs.len()), rnd(pcs.len()));
                pcs.swap(i, k);
            }
            for tol in [0.0, 0.05, 0.4, 2.5] {
                let (new, old) = (chain_pieces(&pcs, tol), chain_plain(&pcs, tol));
                assert_eq!(new, old, "case {case}, tol {tol}");
                if old.is_empty() { open += 1 } else { closed += 1 }
            }
        }
        assert!(closed > 200 && open > 200, "{closed} closed, {open} open");
    }

    #[test]
    fn a_slow_contour_is_remembered_exactly() {
        let ring: Vec<P> = (0..300).map(|i| (i as f64 * std::f64::consts::TAU / 300.0).sin_cos()).map(|(s, c)| [77.0 * c, 77.0 * s]).collect();
        assert!(slow_known(&ring, -3.0, 0.01).is_none());
        slow_keep(&ring, -3.0, 0.01, &[ring.clone()]);
        assert_eq!(slow_known(&ring, -3.0, 0.01), Some(vec![ring.clone()]));
        // andere Tiefe, Genauigkeit oder ein Punkt in der letzten Stelle anders: nicht dieselbe Kontur
        let mut other = ring.clone();
        other[299][1] = f64::from_bits(other[299][1].to_bits() + 1);
        assert!(slow_known(&ring, -3.1, 0.01).is_none() && slow_known(&ring, -3.0, 0.02).is_none() && slow_known(&other, -3.0, 0.01).is_none());
        // nie mehr als SLOW_MAX davon
        for i in 0..SLOW_MAX + 5 {
            slow_keep(&ring, i as f64, 0.5, &[]);
        }
        assert!(SLOW.lock().unwrap().len() <= SLOW_MAX);
    }

    #[test]
    fn near_points_are_found_like_without_the_grid() {
        let sq = square(3.0);
        let g = SegmentGrid::new(&sq);
        for i in 0..2000 {
            let (x, y) = ((i * 37 % 400) as f64 * 0.05 - 8.0, (i * 91 % 400) as f64 * 0.05 - 8.0);
            let limit = (i * 13 % 120) as f64 * 0.1;
            let want = (0..4).any(|k| seg_dist(x, y, sq[k], sq[(k + 1) % 4]) < limit);
            assert_eq!(g.nearer_than(x, y, limit), want, "{x} {y} {limit}");
        }
        // krumme Umrisse, kleine und riesige Abstände, Punkte genau auf dem Abstand
        let mut r = 5u64;
        let mut rnd = |a: f64, b: f64| {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            a + (b - a) * ((r >> 33) as f64 / (1u64 << 31) as f64)
        };
        for case in 0..60 {
            let n = 3 + case * 7;
            let (cx, cy, big) = (rnd(-500.0, 500.0), rnd(-500.0, 500.0), rnd(0.05, 90.0));
            let pts: Vec<P> = (0..n).map(|i| { let (a, q) = (i as f64 / n as f64 * std::f64::consts::TAU, big * rnd(0.4, 1.0)); [cx + q * a.cos(), cy + q * a.sin() * 0.3] }).collect();
            let g = SegmentGrid::new(&pts);
            for i in 0..300 {
                let (x, y) = (cx + rnd(-1.5, 1.5) * big, cy + rnd(-1.0, 1.0) * big);
                let d = (0..n).map(|k| seg_dist(x, y, pts[k], pts[(k + 1) % n])).fold(f64::MAX, f64::min);
                let limit = match i % 4 { 0 => d, 1 => d * (1.0 + 1e-12), 2 => rnd(0.0, 1.2) * big, _ => d * rnd(0.98, 1.02) };
                assert_eq!(g.nearer_than(x, y, limit), d < limit, "{case} {i}: {d} {limit}");
                assert_eq!(g.distance(x, y), d, "{case} {i}");
            }
        }
    }

    /// Kamm mit vielen feinen Zacken: Hunderte Stücke beginnen dicht beieinander, viele Wege scheitern. Dasselbe Ergebnis wie die
    /// einfache Suche über alle Stücke (die brauchte bei 1500 Punkten über 20 Sekunden)
    #[test]
    fn a_comb_is_joined_like_before() {
        let (mut some, mut none) = (0, 0);
        for (k, big, high, d) in [(6, 9.0, 0.8, 0.4), (14, 4.0, 0.3, 0.38), (30, 2.0, 0.7, 0.35), (30, 40.0, 0.2, 1.1), (45, 20.0, 0.5, -0.9), (45, 3.0, 0.1, 0.2)] {
            let comb: Vec<P> = (0..k * 2)
                .flat_map(|i| {
                    let (x, y) = (f64::from(i) * big / f64::from(k), if i % 2 == 0 { 0.0 } else { big * high });
                    [[x, y], [x + big / f64::from(k), y]]
                })
                .chain([[2.0 * big, -big], [0.0, -big]])
                .collect();
            let mut pts = clean_polygon(&comb);
            if polygon_area(&pts) < 0.0 {
                pts.reverse();
            }
            let (raw, arc) = build_raw_offset(&pts, d, 0.05);
            let all = split_at_intersections(&raw, &arc, &|_, _, _| false, |_| true);
            let grid = SegmentGrid::new(&pts);
            for part in [1.0, 0.98, 0.6] {
                let kept: Vec<Piece> = all.iter().filter(|p| !grid.nearer_than((p.a[0] + p.b[0]) / 2.0, (p.a[1] + p.b[1]) / 2.0, d.abs() * part - 1e-6)).cloned().collect();
                for tol in [0.0, 0.02, 0.2] {
                    let (new, old) = (chain_pieces(&kept, tol), chain_plain(&kept, tol));
                    assert_eq!(new, old, "{k} {d} {part} {tol}");
                    if old.is_empty() { none += 1 } else { some += 1 }
                }
            }
        }
        assert!(some > 20, "{some} {none}");
    }

    #[test]
    fn inside_offset_of_a_square_is_a_smaller_square() {
        let r = offset_polygon(&square(20.0), -3.0, 0.01);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].len(), 4);
        assert!((polygon_area(&r[0]) - 14.0 * 14.0).abs() < 1e-9);
    }

    #[test]
    fn outside_offset_rounds_the_corners() {
        let r = offset_polygon(&square(20.0), 3.0, 0.01);
        assert_eq!(r.len(), 1);
        let want = 400.0 + 4.0 * 20.0 * 3.0 + std::f64::consts::PI * 9.0;
        // (die Bögen sind Sehnen: etwas weniger Fläche als der genaue Kreis)
        assert!((polygon_area(&r[0]) - want).abs() < 0.2, "{}", polygon_area(&r[0]));
        // jeder Punkt liegt 3 mm (± Bogen-Toleranz) von der Kontur entfernt
        let sq = square(20.0);
        let g = SegmentGrid::new(&sq);
        for p in &r[0] {
            assert!(!g.nearer_than(p[0], p[1], 3.0 - 1e-6));
        }
    }

    #[test]
    fn tool_too_big_gives_nothing_and_narrow_part_splits() {
        assert!(offset_polygon(&square(4.0), -2.5, 0.01).is_empty());
        // Hantel: zwei Quadrate, verbunden durch einen 2 mm breiten Steg
        let bone = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [20.0, 4.0], [20.0, 0.0], [30.0, 0.0], [30.0, 10.0], [20.0, 10.0], [20.0, 6.0], [10.0, 6.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(offset_polygon(&bone, -1.5, 0.01).len(), 2);
    }

    #[test]
    fn clockwise_input_and_zero_distance() {
        let mut sq = square(10.0);
        sq.reverse();
        let r = offset_polygon(&sq, 0.0, 0.01);
        assert!(polygon_area(&r[0]) > 0.0);
        assert_eq!(offset_polygon(&[[0.0, 0.0], [1.0, 1.0]], 1.0, 0.01).len(), 0);
    }

    #[test]
    fn simplify_keeps_ends_and_corners() {
        let line: Vec<P> = (0..=100).map(|i| [i as f64, if i == 50 { 5.0 } else { 0.0 }]).collect();
        assert_eq!(simplify_polyline_idx(&line, 0.01), vec![0, 49, 50, 51, 100]);
        assert_eq!(simplify_polygon_idx(&square(5.0), 1.0), vec![0, 1, 2, 3]);
    }

    // ---- Vergleich mit dem TypeScript: dieselben Fälle ----

    fn fixture(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures").join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }
    fn pts(v: &Value) -> Vec<P> {
        v.as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()
    }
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

    /// Lutscher: Kreis (Radius 5) an einem Stiel. Der Kreis beginnt hinter der Ecke mit einer ganz kurzen Kante, der Bogen um die
    /// Ecke verfehlte dann die Nachbarlinie, und vom Umriss blieb nichts oder nur ein Krümel übrig
    #[test]
    fn short_edges_at_a_corner_lose_nothing() {
        let (mut first, mut n) = (0, 0);
        for k in 1..40 {
            let from = -std::f64::consts::FRAC_PI_2 + 0.45;
            let step = 0.1208;
            let mut p: Vec<P> = vec![[-5.0 * from.cos(), -40.0], [5.0 * from.cos(), -40.0]];
            // die erste Ecke des Kreises liegt k Hundertstel hinter dem Stiel
            p.push([5.0 * from.cos(), 5.0 * from.sin()]);
            let mut a = from + k as f64 * 0.002;
            let end = std::f64::consts::PI - from;
            while a < end - 1e-3 {
                p.push([5.0 * a.cos(), 5.0 * a.sin()]);
                a += step;
            }
            p.push([5.0 * end.cos(), 5.0 * end.sin()]);
            for d in [-1.0, -1.5, -1.9, 1.0, 3.175] {
                let once = offset_once(&p, d, 0.01);
                first += usize::from(once.is_empty() || !complete(&p, d, 0.01, &once));
                let got = offset_polygon(&p, d, 0.01);
                n += 1;
                assert!(complete(&p, d, 0.01, &got), "{k} {d}");
                // Fläche = Fläche ± Umfang · d, dazu die Bögen: hier genügt, dass sie stetig mit d geht
                let (a0, len): (f64, f64) = (polygon_area(&p), (0..p.len()).map(|i| hypot2(p[i][0] - p[(i + 1) % p.len()][0], p[i][1] - p[(i + 1) % p.len()][1])).sum());
                let area: f64 = got.iter().map(|l| polygon_area(l)).sum();
                assert!((area - a0 - len * d).abs() < 4.2 * d * d + 1.0, "{k} {d}: {area} instead of about {}", a0 + len * d);
            }
        }
        println!("{first} of {n} not closed at the first try");
        assert!(first > 0);
    }

    #[test]
    fn same_result_as_typescript() {
        let cases: Value = serde_json::from_str(&fixture("polyoffset-cases.json")).unwrap();
        let expected: Value = serde_json::from_str(&fixture("polyoffset-expected.json")).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() >= 40);
        let (mut numbers, mut exact, mut worst, mut repaired) = (0usize, 0usize, 0.0f64, 0);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let want = expected.get(name).unwrap_or_else(|| panic!("{name}: no expected result"));
            let poly = pts(&c["pts"]);
            if let Some(tol) = c["simplify"].as_f64() {
                // Vereinfachen: keine Winkelfunktionen -> dieselben Punkte, genau
                let idx: Vec<usize> = if c["closed"].as_bool().unwrap() { simplify_polygon_idx(&poly, tol) } else { simplify_polyline_idx(&poly, tol) };
                let wanted: Vec<usize> = serde_json::from_value(want["keep"].clone()).unwrap();
                assert_eq!(idx, wanted, "{name}: kept points");
                continue;
            }
            let (d, arc_tol) = (c["d"].as_f64().unwrap(), c["arcTol"].as_f64().unwrap_or(0.01));
            let got = offset_polygon(&poly, d, arc_tol);
            let sizes: Vec<usize> = serde_json::from_value(want["loops"].clone()).unwrap();
            // Bewusst anders als das alte Programm: Ihm fehlte bei wenigen Formen fast die ganze Fläche, übrig waren nur Krümel
            if got.iter().map(|l| l.len()).ne(sizes.iter().copied()) {
                let nums: Vec<f64> = base64(want["xy"].as_str().unwrap()).chunks(8).map(|q| f64::from_le_bytes(q.try_into().unwrap())).collect();
                let old: Vec<P> = nums.chunks(2).map(|q| [q[0], q[1]]).collect();
                let mut from = 0;
                let old: Vec<Vec<P>> = sizes.iter().map(|n| { from += n; old[from - n..from].to_vec() }).collect();
                assert!(complete(&poly, d, arc_tol, &got) && !complete(&poly, d, arc_tol, &old), "{name}: {:?} instead of {sizes:?}", got.iter().map(|l| l.len()).collect::<Vec<_>>());
                println!("{name}: {:.1} mm² instead of {:.1} mm²", got.iter().map(|l| polygon_area(l)).sum::<f64>(), old.iter().map(|l| polygon_area(l)).sum::<f64>());
                repaired += 1;
                continue;
            }
            assert_eq!(got.iter().map(|l| l.len()).collect::<Vec<_>>(), sizes, "{name}: contours and their point counts");
            let bytes = base64(want["xy"].as_str().unwrap());
            let mut wanted = bytes.chunks(8).map(|q| f64::from_le_bytes(q.try_into().unwrap()));
            for (li, l) in got.iter().enumerate() {
                for (pi, p) in l.iter().enumerate() {
                    for k in 0..2 {
                        let w = wanted.next().unwrap();
                        numbers += 1;
                        if p[k].to_bits() == w.to_bits() {
                            exact += 1;
                        }
                        let diff = (p[k] - w).abs();
                        worst = worst.max(diff);
                        assert!(diff <= 1e-9, "{name}: contour {li}, point {pi}: {} != {w}", p[k]);
                    }
                }
            }
            assert!((polygon_area(&poly) - want["area"].as_f64().unwrap()).abs() <= 1e-9 * polygon_area(&poly).abs().max(1.0), "{name}: area");
            let inside: Vec<bool> = serde_json::from_value(want["inside"].clone()).unwrap();
            let probes = pts(&c["probes"]);
            assert_eq!(probes.iter().map(|q| point_in_poly(q[0], q[1], &poly)).collect::<Vec<_>>(), inside, "{name}: point in contour");
        }
        assert!(repaired <= 6, "{repaired}");
        println!("{} cases, {numbers} coordinates: {exact} identical to the last bit, largest difference {worst:e} mm", cases.len());
    }

    /// V-Carve auf einem kleinen Kreis (42 Ecken, Radius 3,5 mm) mit Versatz 3,52 mm nach innen: passt nicht mehr hinein.
    /// Früher fiel das in die Flächen-Rechnung, die sich endlos weiter zerlegte (Programm hing).
    #[test]
    fn inward_offset_past_a_small_circle_is_empty_and_quick() {
        let (cx, cy, r) = (18.180379466237678, 118.2282667924782, 3.4959962361008223);
        let circle: Vec<P> = (0..42).map(|k| {
            let a = k as f64 * std::f64::consts::TAU / 42.0;
            [cx + r * a.cos(), cy + r * a.sin()]
        }).collect();
        let t = std::time::Instant::now();
        assert!(offset_polygon(&circle, -3.52, 0.01).is_empty());
        assert!(offset_polygon(&circle, -5.0, 0.01).is_empty());
        assert_eq!(offset_polygon(&circle, -3.3, 0.01).len(), 1);
        assert!(t.elapsed().as_secs_f64() < 5.0, "took {:?}", t.elapsed());
        // die Abkürzung greift nur, wenn wirklich nichts übrig bleibt
        assert!(surely_covered(&circle, 3.51));
        assert!(!surely_covered(&circle, 3.45));
    }
}
