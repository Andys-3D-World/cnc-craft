//! STARTPUNKT UND RICHTUNG EINER KONTUR – Rechnung für die Ansicht und die Werkzeuge, vorher in src/cutSetting.ts
//! (gleiche Ergebnisse). Gefahren wird danach so, wie es cutplan.rs (App-Kern) entscheidet; hier nur: welche Richtung gilt
//! (effective_direction), wo der Pfeil steht (cut_mark), welcher Anteil der Kontur am nächsten an einem Punkt liegt
//! (fraction_at) und ob das bei der Fräse Gleichlauf ist (is_climb).
//!
//! Felder an der Form, beide freiwillig: cutStart (Anteil 0..1, nur geschlossene Konturen), cutDir ("cw"/"ccw" geschlossen,
//! "forward"/"reverse" offen). Die Kontur (shapeToPaths(form)[0]) gibt der Aufrufer mit.
use crate::fixw::get;
use js_sys::{Object, Reflect};
use wasm_bindgen::prelude::*;

/// Math.hypot wie im Browser (für `cargo test` ohne Browser die Rechnung von Rust)
#[cfg(target_arch = "wasm32")]
fn hypot(a: f64, b: f64) -> f64 {
    js_sys::Math::hypot(a, b)
}
#[cfg(not(target_arch = "wasm32"))]
fn hypot(a: f64, b: f64) -> f64 {
    a.hypot(b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pt {
    pub x: f64,
    pub y: f64,
}
const fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

/// was an der Form für die Richtung zählt
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Shp<'a> {
    /// cutDir, nur gültige Werte
    pub dir: Option<&'a str>,
    /// cutStart, nur gültige Werte
    pub start: Option<f64>,
    /// millingMode || "outside"
    pub mode: &'a str,
    pub mill_dir: Option<&'a str>,
    pub circle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Eff {
    pub closed: bool,
    pub ccw: bool,
    pub forward: bool,
    pub auto: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mark {
    pub at: Pt,
    pub dir: Pt,
    pub fixed_start: bool,
}

fn area(pts: &[Pt]) -> f64 {
    let mut a = 0.0;
    let n = pts.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
        j = i;
    }
    a / 2.0
}

/// Umlauf ohne doppelten Schlusspunkt
fn open_loop(l: &[Pt]) -> &[Pt] {
    let n = l.len();
    if n > 1 && hypot(l[0].x - l[n - 1].x, l[0].y - l[n - 1].y) < 1e-9 {
        &l[..n - 1]
    } else {
        l
    }
}
fn with_close(pts: &[Pt], closed: bool) -> Vec<Pt> {
    let mut l = pts.to_vec();
    if closed && !pts.is_empty() {
        l.push(pts[0]);
    }
    l
}
/// `Math.max(0, Math.min(1, v))`
fn clamp01(v: f64) -> f64 {
    if v.is_nan() {
        f64::NAN
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// Punkt bei einem Anteil 0..1 entlang der Kontur
pub(crate) fn point_at_fraction(pts: &[Pt], closed: bool, f: f64) -> Pt {
    let list = with_close(pts, closed);
    let mut total = 0.0;
    for i in 1..list.len() {
        total += hypot(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
    }
    let mut left = clamp01(f) * total;
    for i in 1..list.len() {
        let l = hypot(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
        if left <= l && l > 0.0 {
            let u = left / l;
            return p(
                list[i - 1].x + (list[i].x - list[i - 1].x) * u,
                list[i - 1].y + (list[i].y - list[i - 1].y) * u,
            );
        }
        left -= l;
    }
    list.last().copied().unwrap_or(p(f64::NAN, f64::NAN))
}

/// Anteil 0..1 des nächsten Konturpunkts zu `at`
pub(crate) fn fraction_at(pts: &[Pt], closed: bool, at: Pt) -> f64 {
    let list = with_close(pts, closed);
    let (mut total, mut run, mut best, mut best_s) = (0.0, 0.0, f64::INFINITY, 0.0);
    for i in 1..list.len() {
        let (a, b) = (list[i - 1], list[i]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = hypot(dx, dy);
        let u = if l > 0.0 {
            clamp01(((at.x - a.x) * dx + (at.y - a.y) * dy) / (l * l))
        } else {
            0.0
        };
        let d = hypot(a.x + dx * u - at.x, a.y + dy * u - at.y);
        if d < best {
            best = d;
            best_s = run + u * l;
        }
        run += l;
        total += l;
    }
    if total > 0.0 {
        best_s / total
    } else {
        0.0
    }
}

/// In welche Richtung läuft die Form wirklich? Geschlossen: ccw. Offen: forward. auto = Maschinen-Regel, nichts von Hand.
/// path: erste Kontur der Form (Punkte, geschlossen) oder keine
pub(crate) fn effective_direction(sh: &Shp, path: Option<(&[Pt], bool)>, machine: &str) -> Eff {
    let closed = path.is_some_and(|q| q.1);
    let dir = sh.dir;
    if !closed {
        return Eff {
            closed,
            ccw: false,
            forward: dir != Some("reverse"),
            auto: dir.is_none(),
        };
    }
    if dir == Some("cw") || dir == Some("ccw") {
        return Eff {
            closed,
            ccw: dir == Some("ccw"),
            forward: true,
            auto: false,
        };
    }
    let drawn = path.map(|q| area(q.0) > 0.0).unwrap_or(true);
    let mode = sh.mode;
    let side = mode == "outside" || mode == "inside";
    let mut ccw = drawn;
    if machine == "plasma" && side {
        ccw = mode == "inside";
    }
    if machine == "mill" && side {
        ccw = match sh.mill_dir {
            Some(md @ ("climb" | "conventional")) => (mode == "inside") == (md == "climb"),
            _ if sh.circle => false, // Vollkreis ohne Vorgabe: immer G2
            _ => mode == "outside",
        };
    }
    Eff {
        closed,
        ccw,
        forward: true,
        auto: true,
    }
}

/// Fräse: ergibt diese Richtung Gleichlauf? None = keine Seite (auf der Linie)
pub(crate) fn is_climb(mode: &str, ccw: bool) -> Option<bool> {
    (mode == "outside" || mode == "inside").then(|| ccw == (mode == "inside"))
}

/// Geschlossene Kontur so drehen, dass sie am nächsten Punkt zu `target` beginnt. Liegt der auf einer Kante, kommt dort
/// ein Punkt dazu
fn rotate_loop_to(input: &[Pt], target: Pt) -> Vec<Pt> {
    let lp = open_loop(input);
    let n = lp.len();
    if n < 2 {
        return input.to_vec();
    }
    let (mut best, mut edge, mut u) = (f64::INFINITY, 0, 0.0);
    for i in 0..n {
        let (a, b) = (lp[i], lp[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let k = if l2 > 0.0 {
            clamp01(((target.x - a.x) * dx + (target.y - a.y) * dy) / l2)
        } else {
            0.0
        };
        let d = hypot(a.x + dx * k - target.x, a.y + dy * k - target.y);
        if d < best - 1e-12 {
            best = d;
            edge = i;
            u = k;
        }
    }
    let (a, b) = (lp[edge], lp[(edge + 1) % n]);
    let len = hypot(b.x - a.x, b.y - a.y);
    let turn = |k: usize| lp[k..].iter().chain(&lp[..k]).copied().collect::<Vec<_>>();
    if u * len < 1e-6 {
        return turn(edge);
    }
    if (1.0 - u) * len < 1e-6 {
        return turn((edge + 1) % n);
    }
    let q = p(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u);
    std::iter::once(q)
        .chain(lp[edge + 1..].iter().copied())
        .chain(lp[..edge + 1].iter().copied())
        .collect()
}

/// Marke für die Ansicht: wo der Pfeil steht und wohin er zeigt (Welt-Pixel); None = Form hat keine Kontur
pub(crate) fn cut_mark(sh: &Shp, path: Option<(&[Pt], bool)>, machine: &str) -> Option<Mark> {
    let (pts0, _) = path.filter(|q| q.0.len() >= 2)?;
    let eff = effective_direction(sh, path, machine);
    let start = sh.start;
    let mut pts = pts0.to_vec();
    if !eff.closed {
        if !eff.forward {
            pts.reverse();
        }
    } else if (area(&pts) > 0.0) != eff.ccw {
        pts.reverse();
    }
    let at = match start {
        Some(f) if eff.closed => point_at_fraction(pts0, true, f),
        _ => pts[0],
    };
    // Richtung am Startpunkt: nächstes Stück Kontur, das nicht winzig ist
    let list = if eff.closed { rotate_loop_to(&pts, at) } else { pts };
    let (mut dx, mut dy) = (1.0, 0.0);
    for a in list.iter().skip(1) {
        let l = hypot(a.x - at.x, a.y - at.y);
        if l > 1e-6 {
            dx = (a.x - at.x) / l;
            dy = (a.y - at.y) / l;
            break;
        }
    }
    Some(Mark {
        at,
        dir: p(dx, dy),
        fixed_start: eff.closed && start.is_some(),
    })
}

// ------------------------------------------------------------------ aus den Formen der Zeichnung (JS)

fn num(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn pts_of(v: &JsValue) -> Vec<Pt> {
    let a: js_sys::Array = if js_sys::Array::is_array(v) {
        v.clone().into()
    } else {
        js_sys::Array::new()
    };
    a.iter().map(|q| p(num(&get(&q, "x")), num(&get(&q, "y")))).collect()
}
/// cutDir, nur gültige Werte
pub(crate) fn cut_dir_of(s: &JsValue) -> Option<String> {
    get(s, "cutDir")
        .as_string()
        .filter(|d| matches!(d.as_str(), "cw" | "ccw" | "forward" | "reverse"))
}
/// cutStart, nur gültige Werte
pub(crate) fn cut_start_of(s: &JsValue) -> Option<f64> {
    get(s, "cutStart").as_f64().filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
/// Hat die Form Start oder Richtung von Hand?
pub(crate) fn has_cut_setting(s: &JsValue) -> bool {
    cut_dir_of(s).is_some() || cut_start_of(s).is_some()
}
/// Form lesen und mit ihr rechnen. path0 = shapeToPaths(s)[0] (undefined = keine Kontur)
fn with_shape<T>(s: &JsValue, path0: &JsValue, f: impl FnOnce(&Shp, Option<(&[Pt], bool)>) -> T) -> T {
    let dir = cut_dir_of(s);
    let mode = get(s, "millingMode").as_string().filter(|m| !m.is_empty());
    let md = get(s, "millDir").as_string();
    let sh = Shp {
        dir: dir.as_deref(),
        start: cut_start_of(s),
        mode: mode.as_deref().unwrap_or("outside"),
        mill_dir: md.as_deref(),
        circle: get(s, "type").as_string().as_deref() == Some("circle"),
    };
    // `!!p?.closed` – ohne Kontur zählt sie als offen
    let have = path0.is_object();
    let pts = if have { pts_of(&get(path0, "pts")) } else { vec![] };
    let closed = have && get(path0, "closed").is_truthy();
    f(&sh, have.then_some((&pts[..], closed)))
}
fn set(o: &Object, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn pt_js(q: Pt) -> JsValue {
    let o = Object::new();
    set(&o, "x", q.x.into());
    set(&o, "y", q.y.into());
    o.into()
}

/// { closed, ccw, forward, auto }
#[wasm_bindgen]
pub fn cut_effective_direction(s: &JsValue, path0: &JsValue, machine: &str) -> JsValue {
    let e = with_shape(s, path0, |sh, path| effective_direction(sh, path, machine));
    let o = Object::new();
    for (k, v) in [("closed", e.closed), ("ccw", e.ccw), ("forward", e.forward), ("auto", e.auto)] {
        set(&o, k, v.into());
    }
    o.into()
}
/// { at, dir, fixedStart } oder null
#[wasm_bindgen]
pub fn cut_mark_of(s: &JsValue, path0: &JsValue, machine: &str) -> JsValue {
    match with_shape(s, path0, |sh, path| cut_mark(sh, path, machine)) {
        None => JsValue::NULL,
        Some(m) => {
            let o = Object::new();
            set(&o, "at", pt_js(m.at));
            set(&o, "dir", pt_js(m.dir));
            set(&o, "fixedStart", m.fixed_start.into());
            o.into()
        }
    }
}
#[wasm_bindgen]
pub fn cut_fraction_at(pts: &JsValue, closed: bool, at: &JsValue) -> f64 {
    fraction_at(&pts_of(pts), closed, p(num(&get(at, "x")), num(&get(at, "y"))))
}
/// true / false oder null (keine Seite)
#[wasm_bindgen]
pub fn cut_is_climb(mode: &str, ccw: bool) -> JsValue {
    is_climb(mode, ccw).map(JsValue::from).unwrap_or(JsValue::NULL)
}

/// vorher tests/cutSetting.test.ts (der Teil, der jetzt hier rechnet)
#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Pt; 4] = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0), p(0.0, 100.0)]; // gegen den Uhrzeigersinn
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }
    fn outside<'a>() -> Shp<'a> {
        Shp {
            mode: "outside",
            ..Default::default()
        }
    }
    /// das Quadrat in Welt-Pixeln (MM_TO_PIXEL = 2)
    fn px() -> Vec<Pt> {
        SQUARE.iter().map(|q| p(q.x * 2.0, q.y * 2.0)).collect()
    }

    #[test]
    fn fraction_and_point_fit_together_also_around_the_seam() {
        for f in [0.0, 0.1, 0.25, 0.5, 0.8] {
            near(fraction_at(&SQUARE, true, point_at_fraction(&SQUARE, true, f)), f);
        }
        assert_eq!(point_at_fraction(&SQUARE, true, 0.5), p(100.0, 100.0));
    }

    #[test]
    fn automatic_direction_per_machine() {
        let sq = px();
        let path = Some((&sq[..], true));
        let e = |sh: Shp, m: &str| effective_direction(&sh, path, m).ccw;
        assert!(e(outside(), "laser")); // wie gezeichnet
        assert!(!e(outside(), "plasma")); // außen im Uhrzeigersinn
        assert!(e(
            Shp {
                mode: "inside",
                ..outside()
            },
            "plasma"
        ));
        assert!(e(outside(), "mill")); // außen gegen den Uhrzeigersinn (Standard)
        assert!(!e(
            Shp {
                mill_dir: Some("climb"),
                ..outside()
            },
            "mill"
        ));
        // Vollkreis ohne Vorgabe: G2
        let circle: Vec<Pt> = (0..48)
            .map(|i| (i as f64) * std::f64::consts::TAU / 48.0)
            .map(|a| p(5.0 * a.cos(), 5.0 * a.sin()))
            .collect();
        assert!(!effective_direction(&Shp { circle: true, ..outside() }, Some((&circle[..], true)), "mill").ccw);
    }

    #[test]
    fn set_by_hand_wins_over_climb_and_conventional() {
        let sq = px();
        let s = Shp {
            mill_dir: Some("climb"),
            dir: Some("ccw"),
            ..outside()
        };
        let e = effective_direction(&s, Some((&sq[..], true)), "mill");
        assert!(e.ccw);
        assert!(!e.auto);
    }

    #[test]
    fn open_line_and_no_contour() {
        let line = [p(0.0, 0.0), p(10.0, 0.0)];
        let e = effective_direction(
            &Shp {
                dir: Some("reverse"),
                ..outside()
            },
            Some((&line[..], false)),
            "laser",
        );
        assert_eq!(
            e,
            Eff {
                closed: false,
                ccw: false,
                forward: false,
                auto: false
            }
        );
        let e = effective_direction(&outside(), None, "mill");
        assert_eq!(
            e,
            Eff {
                closed: false,
                ccw: false,
                forward: true,
                auto: true
            }
        );
        assert_eq!(cut_mark(&outside(), None, "laser"), None);
        assert_eq!(cut_mark(&outside(), Some((&line[..1], false)), "laser"), None);
    }

    #[test]
    fn climb_outside_clockwise_inside_counterclockwise() {
        assert_eq!(is_climb("outside", false), Some(true));
        assert_eq!(is_climb("inside", true), Some(true));
        assert_eq!(is_climb("outside", true), Some(false));
        assert_eq!(is_climb("on-line", true), None);
    }

    #[test]
    fn mark_arrow_at_the_start_in_cutting_direction() {
        let sq = px();
        let m = cut_mark(
            &Shp {
                start: Some(0.125),
                dir: Some("cw"),
                ..outside()
            },
            Some((&sq[..], true)),
            "laser",
        )
        .unwrap();
        assert_eq!(m.at, p(100.0, 0.0)); // Mitte der Unterkante (in Welt-Pixeln)
        near(m.dir.x, -1.0); // im Uhrzeigersinn läuft die Unterkante nach links
        near(m.dir.y, 0.0);
        assert!(m.fixed_start);
        let line = [p(0.0, 0.0), p(10.0, 0.0)];
        let o = cut_mark(
            &Shp {
                dir: Some("reverse"),
                mode: "on-line",
                ..Default::default()
            },
            Some((&line[..], false)),
            "laser",
        )
        .unwrap();
        assert_eq!(o.at, p(10.0, 0.0));
        near(o.dir.x, -1.0);
    }

    #[test]
    fn loop_turned_to_a_point_or_onto_an_edge() {
        assert_eq!(
            rotate_loop_to(&SQUARE, p(100.0, 100.0)),
            vec![p(100.0, 100.0), p(0.0, 100.0), p(0.0, 0.0), p(100.0, 0.0)]
        );
        let r = rotate_loop_to(&SQUARE, p(40.0, -3.0));
        assert_eq!(r[0], p(40.0, 0.0));
        assert_eq!(r.len(), 5);
        near(area(&r), area(&SQUARE));
        let mut closed = SQUARE.to_vec();
        closed.push(p(0.0, 0.0));
        assert_eq!(rotate_loop_to(&closed, p(100.0, 0.0)).len(), 4);
    }
}
