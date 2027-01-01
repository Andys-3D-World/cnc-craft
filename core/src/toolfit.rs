//! PASST DER FRÄSER? Was an einer Zeichnung nicht so gefräst wird, wie sie gezeichnet ist: der Fräser ist dicker als das
//! Loch oder die Kontur, gebohrt wird größer als gezeichnet, oder er kommt in Engstellen nicht hinein.
//!
//! `check` sieht sich eine gezeichnete Form an (Hinweis beim Werkzeug, native/src/fitwin.rs), `rows` fasst zusammen, was die
//! Rechnung des G-Codes ausgelassen hat (`Output::missed` in millgcode.rs). Gleiche Fälle stehen in einer Zeile.
//! Grenzen wie in millgcode.rs; an der Rechnung selbst ändert hier nichts etwas.
use crate::milljob::{self, Lib};
use crate::polyoffset::{offset_polygon, simplify_polygon};
use crate::shapes;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

type P = [f64; 2];
const MM_TO_PX: f64 = 2.0;
/// kleiner kann kein Kreis gefahren werden (mill_circle)
const LEAST_R: f64 = 0.05;

/// Was nicht passt (Maße in mm, auf Hundertstel gerundet)
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// Kreis: Loch Ø, Fräser Ø
    Hole { h: f64, d: f64 },
    /// Kreis genau so groß wie der Fräser
    Same { d: f64 },
    /// andere Form: Breite, Höhe, Fräser Ø
    Contour { w: f64, h: f64, d: f64 },
    /// gebohrt wird deutlich größer als gezeichnet: Loch Ø, Werkzeug Ø
    Drill { h: f64, d: f64 },
    /// der Fräser kommt nicht überall hin
    Narrow { w: f64, h: f64, d: f64 },
    /// ein anderer Grund, schon als Text
    Other(String),
}

impl Why {
    /// Bleibt die Form (oder diese Bearbeitung) ganz weg?
    pub fn skipped(&self) -> bool {
        !matches!(self, Why::Drill { .. } | Why::Narrow { .. })
    }
}

/// Eine Zeile: gleicher Grund, alle Formen dazu (Kennungen) und eine Stelle der ersten (mm), wenn es nicht die ganze ist
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub why: Why,
    pub ids: Vec<String>,
    pub at: Option<P>,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Gebohrt wird mit diesem Ø: Ist das Loch danach deutlich größer als gezeichnet? Ein Zehntel dicker ist üblich (Spiel)
pub fn drills_bigger(hole: f64, d: f64) -> bool {
    d > hole * 1.1 + 0.1
}

/// Passt ein Fräser von Ø `d` nicht in ein Loch Ø `hole`? (mm; gleich groß passt auch nicht: er müsste kreisen)
pub fn too_thick(hole: f64, d: f64) -> bool {
    (hole - d) / 2.0 <= LEAST_R
}

/// Grund für einen Kreis mit diesem Ø, in den der Fräser nicht passt
fn hole(h: f64, d: f64) -> Why {
    if (h - d).abs() <= 2.0 * LEAST_R + 1e-9 { Why::Same { d: r2(d) } } else { Why::Hole { h: r2(h), d: r2(d) } }
}

/// Stelle in einem Schlitz oder Arm, in den der Fräser nicht hineinkommt (Maße in mm): Sie liegt mehr als drei Radien weiter
/// weg, als er reicht, und gegenüber läuft eine zweite Wand fast gleich, näher als der Fräser dick ist. Spitze Ecken sind
/// nicht gemeint: dort lässt jeder runde Fräser etwas stehen. `paths` = Bahnen und ob sie geschlossen sind; `allow` = so weit
/// bleiben sie noch von der Kontur weg
pub fn unreached(lines: &[&[P]], paths: &[(&[P], bool)], r: f64, allow: f64) -> Option<P> {
    if !(r > 0.0) || paths.is_empty() {
        return None;
    }
    let (thr, step) = (4.0 * r + allow.max(0.0), (r / 2.0).max(0.1));
    let near = Near::of(paths, thr);
    // so viele Stellen werden auf eine Wand gegenüber angesehen (jede kostet einen Gang über alle Linien)
    let mut looks = 400;
    for l in lines {
        // alle `step` mm eine Stelle, auch über viele kurze Strecken hinweg
        let mut left = 0.0;
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            while left < len {
                let t = left / len;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                if !near.any(p) {
                    if walls_face(lines, p, [(b[0] - a[0]) / len, (b[1] - a[1]) / len], 2.0 * r) {
                        return Some(p);
                    }
                    looks -= 1;
                    if looks == 0 {
                        return None;
                    }
                }
                left += step;
            }
            left -= len;
        }
    }
    None
}

/// Läuft an der Stelle `p` (Wand in Richtung `u`) gegenüber eine andere Wand fast gleich (höchstens 12° schräg), weniger
/// als `d` weit weg?
fn walls_face(lines: &[&[P]], p: P, u: P, d: f64) -> bool {
    lines.iter().any(|l| {
        (0..l.len()).any(|i| {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            if len < 1e-9 || (dx * u[0] + dy * u[1]).abs() < 0.978 * len {
                return false;
            }
            // senkrechter Abstand, und die Stelle liegt neben der Strecke
            let (px, py) = (p[0] - a[0], p[1] - a[1]);
            let (along, off) = ((px * dx + py * dy) / len, (px * dy - py * dx).abs() / len);
            (-0.1..=len + 0.1).contains(&along) && off > 0.05 && off < d
        })
    })
}

/// Linien in einem Gitter: liegt eine davon höchstens `dist` weg?
struct Near {
    dist: f64,
    grid: HashMap<(i64, i64), Vec<(P, P)>>,
}
impl Near {
    fn key(&self, p: P) -> (i64, i64) {
        ((p[0] / self.dist).floor() as i64, (p[1] / self.dist).floor() as i64)
    }
    fn of(paths: &[(&[P], bool)], dist: f64) -> Near {
        let mut n = Near { dist, grid: HashMap::new() };
        for (l, closed) in paths {
            // an Inseln sind es offene Stücke: zwischen Ende und Anfang fährt der Fräser nicht
            for i in 0..if *closed { l.len() } else { l.len().saturating_sub(1) } {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                // lange Strecken in Stücken eintragen: eine schräge läge sonst in jedem Feld ihres ganzen Rechtecks
                let parts = ((b[0] - a[0]).hypot(b[1] - a[1]) / dist).ceil().max(1.0) as usize;
                let at = |k: usize| [a[0] + (b[0] - a[0]) * k as f64 / parts as f64, a[1] + (b[1] - a[1]) * k as f64 / parts as f64];
                for k in 0..parts {
                    let (a, b) = (at(k), at(k + 1));
                    let (lo, hi) = (n.key([a[0].min(b[0]), a[1].min(b[1])]), n.key([a[0].max(b[0]), a[1].max(b[1])]));
                    for x in lo.0..=hi.0 {
                        for y in lo.1..=hi.1 {
                            n.grid.entry((x, y)).or_default().push((a, b));
                        }
                    }
                }
            }
        }
        n
    }
    fn any(&self, p: P) -> bool {
        let close = |(a, b): &(P, P)| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 1e-12 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            (a[0] + dx * t - p[0]).hypot(a[1] + dy * t - p[1]) <= self.dist
        };
        let (kx, ky) = self.key(p);
        (kx - 1..=kx + 1).any(|x| (ky - 1..=ky + 1).any(|y| self.grid.get(&(x, y)).is_some_and(|v| v.iter().any(close))))
    }
}

/// Breite und Höhe einer gezeichneten Form (mm)
fn size(s: &Value) -> Option<(f64, f64)> {
    shapes::shape_bounds(s).map(|b| (r2((b.max_x - b.min_x) / MM_TO_PX), r2((b.max_y - b.min_y) / MM_TO_PX)))
}

/// Eine Bearbeitung einer gezeichneten Form mit einem Werkzeug vom Ø `d` (mm)
fn one(s: &Value, d: f64, spot: bool, rest: bool) -> Option<Why> {
    let kind = s.get("type").and_then(Value::as_str)?;
    let mode = milljob::mode_of(s);
    let mode = mode.as_str()?;
    if !(d > 0.0) {
        return None;
    }
    let circle = (kind == "circle").then(|| s.get("w").and_then(Value::as_f64)).flatten().map(|w| 2.0 * w.abs() / MM_TO_PX);
    if mode == "drill" {
        let h = match circle {
            Some(h) => h,
            None => size(s).map(|(w, h)| w.max(h))?,
        };
        return (!spot && drills_bigger(h, d)).then(|| Why::Drill { h: r2(h), d: r2(d) });
    }
    if !matches!(mode, "inside" | "pocket" | "outside") {
        return None;
    }
    if let Some(h) = circle {
        return (mode != "outside" && too_thick(h, d)).then(|| hole(h, d));
    }
    if kind != "polyline" || s.get("closed").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let pts: Vec<P> = s.get("points")?.as_array()?.iter().map(|p| Some([p.get("x")?.as_f64()? / MM_TO_PX, p.get("y")?.as_f64()? / MM_TO_PX])).collect::<Option<_>>()?;
    let pts = if pts.len() < 8 { pts } else { simplify_polygon(&pts, 0.01) };
    let (w, h) = size(s)?;
    let loops = offset_polygon(&pts, if mode == "outside" { d / 2.0 } else { -d / 2.0 }, 0.01);
    if loops.is_empty() {
        // das kleinere Restmaterial-Werkzeug fräst dann die ganze Form, wenn wenigstens das passt
        return (mode != "outside" && !rest).then_some(Why::Contour { w, h, d: r2(d) });
    }
    let paths: Vec<(&[P], bool)> = loops.iter().map(|l| (l.as_slice(), true)).collect();
    (!rest && unreached(&[&pts], &paths, d / 2.0, 0.0).is_some()).then_some(Why::Narrow { w, h, d: r2(d) })
}

/// Was an einer gezeichneten Form nicht so gefräst wird (auch ihre weiteren Bearbeitungen). Inseln kennt nur die Rechnung
pub fn check(s: &Value, lib: &Lib) -> Vec<Why> {
    let on = |k: &str| s.get(k).is_some_and(|v| !v.is_null() && v.as_bool() != Some(false));
    if s.get("type").and_then(Value::as_str) == Some("image") || on("keepOut") || on("noMill") {
        return vec![];
    }
    let mut out: Vec<Why> = vec![];
    for s in &milljob::expand_ops(std::slice::from_ref(s)).0 {
        let tool = lib.for_shape(s).map(|i| lib.t(i));
        let d = tool.map_or(3.0, |t| t.get("diameter").and_then(Value::as_f64).unwrap_or(0.0));
        let kind = tool.and_then(|t| t.get("type")).and_then(Value::as_str).unwrap_or("");
        // Spitze und Form-Fräser gehen anders hinein; ein Schleppmesser schneidet auf der Linie
        if matches!(kind, "dragknife" | "tslot" | "threadmill" | "roundover") {
            continue;
        }
        let rest = lib.rest(s).and_then(|r| lib.t(r).get("diameter").and_then(Value::as_f64));
        let why = one(s, d, matches!(kind, "spotdrill" | "countersink" | "vbit"), rest.is_some_and(|r| one(s, r, false, false).is_none()));
        out.extend(why.filter(|w| !out.contains(w)));
    }
    out
}

/// Zeilen sammeln: gleiche Gründe kommen zusammen, jede Form steht je Zeile einmal
#[derive(Default)]
pub struct Rows {
    list: Vec<Row>,
    at: HashMap<String, usize>,
    seen: HashSet<(usize, String)>,
}
impl Rows {
    pub fn add(&mut self, why: Why, id: &str, at: Option<P>) {
        let n = *self.at.entry(format!("{why:?}")).or_insert_with(|| {
            self.list.push(Row { why, ids: vec![], at });
            self.list.len() - 1
        });
        if self.seen.insert((n, id.to_string())) {
            self.list[n].ids.push(id.to_string());
        }
    }
    /// erst das ganz Fehlende
    pub fn done(mut self) -> Vec<Row> {
        self.list.sort_by_key(|r| !r.why.skipped());
        self.list
    }
}

/// „Form 3: Für die Fase …“ ohne die Nummer: so stehen gleiche Gründe in einer Zeile (das Fenster zeigt die Form ja)
fn headless(t: &str) -> String {
    let Some(at) = t.find([':', '：']).filter(|&i| t[..i].chars().count() < 24 && t[..i].contains(|c: char| c.is_ascii_digit())) else { return t.to_string() };
    let rest = t[at..].trim_start_matches([':', '：']).trim_start();
    let mut c = rest.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Was die Rechnung ausgelassen hat, für das Fenster
pub fn rows(job: &crate::millgcode::Job, missed: &[crate::millgcode::Missed]) -> Vec<Row> {
    let mut out = Rows::default();
    for m in missed {
        let Some(s) = job.shapes.get(m.shape) else { continue };
        let circle = s.kind == "circle";
        let dia = 2.0 * s.w.abs() / MM_TO_PX;
        let (w, h) = if s.points.is_empty() {
            (s.w.abs() / MM_TO_PX, s.h.abs() / MM_TO_PX)
        } else {
            let of = |i: usize| s.points.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p[i]), m.1.max(p[i])));
            let (x, y) = (of(0), of(1));
            ((x.1 - x.0) / MM_TO_PX, (y.1 - y.0) / MM_TO_PX)
        };
        let why = match m.key.as_str() {
            "gcw.circleTooSmall" => hole(dia, m.d),
            "gcw.toolTooBig" if circle => hole(dia, m.d),
            "gcw.toolTooBig" => Why::Contour { w: r2(w), h: r2(h), d: r2(m.d) },
            "narrow" => Why::Narrow { w: r2(w), h: r2(h), d: r2(m.d) },
            "gcw.drillSize" => {
                let h = if circle { dia } else { w.max(h) };
                if !drills_bigger(h, m.d) {
                    continue;
                }
                Why::Drill { h: r2(h), d: r2(m.d) }
            }
            _ => Why::Other(headless(&m.text)),
        };
        // weitere Bearbeitungen derselben Form heißen „id#op2“ (milljob.rs)
        out.add(why, s.id.split("#op").next().unwrap_or(""), m.at);
    }
    out.done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tools() -> Vec<Value> {
        vec![json!({ "id": "t8", "type": "endmill", "diameter": 8 }), json!({ "id": "t3", "type": "endmill", "diameter": 3 }), json!({ "id": "v", "type": "vbit", "diameter": 12, "angle": 60 })]
    }
    fn say(s: Value) -> Vec<Why> {
        let t = tools();
        check(&s, &Lib { list: &t, len: t.len(), active: Some(0) })
    }
    /// Kreis mit Ø in mm
    fn circle(dia: f64, mode: &str) -> Value {
        json!({ "id": "c", "type": "circle", "x": 80, "y": 80, "w": dia, "h": dia, "millingMode": mode })
    }
    fn poly(pts: &[P], mode: &str) -> Value {
        let mut s = json!({ "id": "p", "type": "polyline", "closed": true, "millingMode": mode, "points": pts.iter().map(|p| json!({ "x": p[0] * 2.0, "y": p[1] * 2.0 })).collect::<Vec<_>>() });
        shapes::update_polyline_bounds(&mut s);
        s
    }

    #[test]
    fn a_4_mm_hole_and_an_8_mm_cutter() {
        for m in ["inside", "pocket"] {
            assert_eq!(say(circle(4.0, m)), [Why::Hole { h: 4.0, d: 8.0 }], "{m}");
            assert_eq!(say(circle(8.0, m)), [Why::Same { d: 8.0 }], "{m}");
            assert!(say(circle(8.2, m)).is_empty() && say(circle(20.0, m)).is_empty(), "{m}");
        }
        // außen herum und auf der Linie geht es
        assert!(say(circle(4.0, "outside")).is_empty() && say(circle(4.0, "on-line")).is_empty());
        let mut thin = circle(4.0, "inside");
        thin["toolId"] = json!("t3");
        assert!(say(thin.clone()).is_empty());
        // die zweite Bearbeitung zählt mit
        thin["ops"] = json!([{ "kind": "pocket", "toolId": "t8", "depth": -2 }]);
        assert_eq!(say(thin.clone()), [Why::Hole { h: 4.0, d: 8.0 }]);
        thin["noMill"] = json!(true);
        assert!(say(thin).is_empty());
    }

    #[test]
    fn drilling_says_it_only_when_the_hole_gets_clearly_bigger() {
        assert_eq!(say(circle(4.0, "drill")), [Why::Drill { h: 4.0, d: 8.0 }]);
        assert!(!Why::Drill { h: 4.0, d: 8.0 }.skipped() && Why::Hole { h: 4.0, d: 8.0 }.skipped());
        // etwas Spiel, oder kleiner vorbohren: gewollt
        for h in [7.5, 8.0, 10.0] {
            assert!(say(circle(h, "drill")).is_empty(), "{h}");
        }
        let mut v = circle(4.0, "drill");
        v["toolId"] = json!("v");
        assert!(say(v).is_empty(), "eine Spitze senkt an");
    }

    #[test]
    fn slots_and_narrow_arms() {
        let slot = [[0.0, 0.0], [30.0, 0.0], [30.0, 5.0], [0.0, 5.0]];
        assert_eq!(say(poly(&slot, "inside")), [Why::Contour { w: 30.0, h: 5.0, d: 8.0 }]);
        assert!(say(poly(&slot, "outside")).is_empty());
        // mit kleinerem Restwerkzeug wird der Schlitz doch gefräst
        let mut r = poly(&slot, "pocket");
        r["restToolId"] = json!("t3");
        assert!(say(r).is_empty());
        // 40 × 40 mit einem 5 mm breiten, 30 mm langen Arm
        let arm = [[0.0, 0.0], [40.0, 0.0], [40.0, 17.0], [70.0, 17.0], [70.0, 22.0], [40.0, 22.0], [40.0, 40.0], [0.0, 40.0]];
        for m in ["inside", "pocket"] {
            assert_eq!(say(poly(&arm, m)), [Why::Narrow { w: 70.0, h: 40.0, d: 8.0 }], "{m}");
        }
        // derselbe Arm als Schlitz in einem Teil, außen herum gefräst
        let notch = [[0.0, 0.0], [80.0, 0.0], [80.0, 17.0], [50.0, 17.0], [50.0, 22.0], [80.0, 22.0], [80.0, 40.0], [0.0, 40.0]];
        assert_eq!(say(poly(&notch, "outside")), [Why::Narrow { w: 80.0, h: 40.0, d: 8.0 }]);
        // gewöhnliche Ecken sind keine Engstelle: Rechteck, Dreieck (60°) und ein Stern
        let star: Vec<P> = (0..10).map(|i| { let (a, r) = (i as f64 * std::f64::consts::PI / 5.0, if i % 2 == 0 { 50.0 } else { 20.0 }); [60.0 + r * a.sin(), 60.0 + r * a.cos()] }).collect();
        // auch ein spitzer Keil (14°) nicht: dort bleibt immer etwas stehen
        let wedge = vec![[0.0, 0.0], [120.0, 0.0], [0.0, 30.0]];
        for pts in [vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], vec![[0.0, 0.0], [60.0, 0.0], [30.0, 51.96]], star, wedge] {
            for m in ["inside", "pocket", "outside"] {
                assert!(say(poly(&pts, m)).is_empty(), "{m} {pts:?}");
            }
        }
    }

    #[test]
    fn equal_cases_share_a_row() {
        let mut r = Rows::default();
        r.add(Why::Drill { h: 4.0, d: 8.0 }, "d", None);
        for id in ["a", "b", "a"] {
            r.add(Why::Hole { h: 4.0, d: 8.0 }, id, None);
        }
        r.add(Why::Hole { h: 5.0, d: 8.0 }, "c", None);
        let r = r.done();
        assert_eq!(r.iter().map(|r| r.ids.join(" ")).collect::<Vec<_>>(), ["a b", "c", "d"], "what is missing comes first");
        for (t, want) in [("Form 3: Für die Fase", "Für die Fase"), ("Forme 12 : la fraise", "La fraise"), ("形状 1：倒角", "倒角"), ("Form 1 wird nicht geschnitten: Ein Messer", "Form 1 wird nicht geschnitten: Ein Messer"), ("Ohne Nummer: bleibt", "Ohne Nummer: bleibt")] {
            assert_eq!(headless(t), want);
        }
    }
}
