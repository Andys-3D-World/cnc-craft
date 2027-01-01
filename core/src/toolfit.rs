//! PASST DER FRÄSER? Was an einer Zeichnung nicht so gefräst wird, wie sie gezeichnet ist: der Fräser ist dicker als das
//! Loch oder die Kontur, gebohrt wird größer als gezeichnet, oder er kommt in Engstellen nicht hinein.
//!
//! `check` sieht sich eine gezeichnete Form an (Hinweis beim Werkzeug, native/src/fitwin.rs), `rows` fasst zusammen, was die
//! Rechnung des G-Codes ausgelassen hat (`Output::missed` in millgcode.rs). Gleiche Fälle stehen in einer Zeile.
//! Grenzen wie in millgcode.rs; an der Rechnung selbst ändert hier nichts etwas.
use crate::milljob::{self, Lib};
use crate::leftover::{self, Kind};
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
    /// der Fräser kommt nicht überall hin: Lücken, Schlitze, Arme
    Narrow { w: f64, h: f64, d: f64 },
    /// nur in sehr spitzen Ecken bleibt etwas stehen, wie bei jedem runden Fräser
    Tip { w: f64, h: f64, d: f64 },
    /// ein anderer Grund, schon als Text
    Other(String),
}

impl Why {
    /// Bleibt die Form (oder diese Bearbeitung) ganz weg?
    pub fn skipped(&self) -> bool {
        !matches!(self, Why::Drill { .. } | Why::Narrow { .. } | Why::Tip { .. })
    }
}

/// Eine Zeile: gleicher Grund, alle Formen dazu (Kennungen) und eine Stelle der ersten (mm), wenn es nicht die ganze ist
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub why: Why,
    pub ids: Vec<String>,
    pub at: Option<P>,
    /// Engstellen: der dickste übliche Fräser, mit dem es ginge (Ø mm)
    pub fits: Option<f64>,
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

/// Für so viele Zeilen wird ein passender Fräser gesucht: jede Probe kostet eine neue Bahn
pub const TRIES: usize = 20;

/// übliche Fräser (mm), die dicksten zuerst
const COMMON: [f64; 14] = [12.0, 10.0, 8.0, 6.0, 5.0, 4.0, 3.175, 3.0, 2.5, 2.0, 1.5, 1.0, 0.8, 0.5];

/// Kommt ein Fräser von Ø `d` an dieser Kontur überall hin? Err = er passt gar nicht hinein
fn reach(pts: &[P], outside: bool, d: f64) -> Result<Option<Kind>, ()> {
    let loops = offset_polygon(pts, if outside { d / 2.0 } else { -d / 2.0 }, 0.01);
    if loops.is_empty() {
        return Err(());
    }
    let paths: Vec<(&[P], bool)> = loops.iter().map(|l| (l.as_slice(), true)).collect();
    Ok(leftover::worst(&[pts], &paths, d / 2.0, 0.0).map(|w| w.0))
}

/// Der dickste übliche Fräser, der in die Engstellen dieser Kontur passt, wenn `d` zu dick ist
fn thinner(pts: &[P], outside: bool, d: f64) -> Option<f64> {
    // jede Probe ist noch einmal eine ganze Bahn: bei feinen, zittrigen Umrissen dauert schon eine Sekunden
    if pts.len() > 3000 || reach(pts, outside, d) != Ok(Some(Kind::Narrow)) {
        return None;
    }
    COMMON.into_iter().filter(|c| *c < d).find(|c| matches!(reach(pts, outside, *c), Ok(None | Some(Kind::Tip))))
}

/// Punkte einer gezeichneten geschlossenen Linie (mm)
fn outline(s: &Value) -> Option<Vec<P>> {
    if s.get("type").and_then(Value::as_str) != Some("polyline") || s.get("closed").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let pts: Vec<P> = s.get("points")?.as_array()?.iter().map(|p| Some([p.get("x")?.as_f64()? / MM_TO_PX, p.get("y")?.as_f64()? / MM_TO_PX])).collect::<Option<_>>()?;
    Some(if pts.len() < 8 { pts } else { simplify_polygon(&pts, 0.01) })
}

/// Für eine gezeichnete Form mit Engstellen: mit welchem üblichen Fräser ginge es?
pub fn thinner_for(s: &Value, d: f64) -> Option<f64> {
    thinner(&outline(s)?, milljob::mode_of(s).as_str() == Some("outside"), d)
}

/// Breite und Höhe einer gezeichneten Form (mm)
fn size(s: &Value) -> Option<(f64, f64)> {
    shapes::shape_bounds(s).map(|b| (r2((b.max_x - b.min_x) / MM_TO_PX), r2((b.max_y - b.min_y) / MM_TO_PX)))
}

/// Eine Bearbeitung einer gezeichneten Form mit einem Werkzeug vom Ø `d` (mm)
fn one(s: &Value, d: f64, spot: bool) -> Option<Why> {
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
    let pts = outline(s)?;
    let ((w, h), d2) = (size(s)?, r2(d));
    match reach(&pts, mode == "outside", d) {
        Err(()) => (mode != "outside").then_some(Why::Contour { w, h, d: d2 }),
        Ok(Some(Kind::Narrow)) => Some(Why::Narrow { w, h, d: d2 }),
        Ok(Some(Kind::Tip)) => Some(Why::Tip { w, h, d: d2 }),
        Ok(None) => None,
    }
}

/// Diese Werkzeuge schneiden nicht mit ihrem Durchmesser an der Kontur entlang
pub fn odd(kind: &str) -> bool {
    matches!(kind, "dragknife" | "tslot" | "threadmill" | "roundover")
}

/// Hat diese Form Ecken oder eine Fläche, die ein Restmaterial-Werkzeug ausräumt (mill_rest in millgcode.rs)?
pub fn rest_mills(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) != Some("circle") || milljob::mode_of(s).as_str() == Some("pocket")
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
        if odd(kind) {
            continue;
        }
        let big = || one(s, d, matches!(kind, "spotdrill" | "countersink" | "vbit"));
        // Das kleinere Restmaterial-Werkzeug fräst alles, wo das große nicht hinkam: dann geht es nur um dieses
        // (außer bei einem Kreis, den das große abfährt: der hat keinen Rest)
        let rest = lib.rest(s).filter(|_| rest_mills(s)).and_then(|r| lib.t(r).get("diameter").and_then(Value::as_f64));
        let why = match rest.map(|r| one(s, r, false)) {
            None => [big(), None],
            Some(Some(w)) if w.skipped() => [big(), Some(w)],
            Some(w) => [w, None],
        };
        for w in why.into_iter().flatten() {
            if !out.contains(&w) {
                out.push(w);
            }
        }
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
    /// true = damit fängt eine neue Zeile an
    pub fn add(&mut self, why: Why, id: &str, at: Option<P>) -> bool {
        let before = self.list.len();
        let n = *self.at.entry(format!("{why:?}")).or_insert_with(|| {
            self.list.push(Row { why, ids: vec![], at, fits: None });
            self.list.len() - 1
        });
        if self.seen.insert((n, id.to_string())) {
            self.list[n].ids.push(id.to_string());
        }
        self.list.len() > before
    }
    /// zur zuletzt angefangenen Zeile
    pub fn fits(&mut self, d: Option<f64>) {
        if let Some(r) = self.list.last_mut() {
            r.fits = d;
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
    let mut tries = TRIES;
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
            "tip" => Why::Tip { w: r2(w), h: r2(h), d: r2(m.d) },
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
        let narrow = matches!(why, Why::Narrow { .. });
        if out.add(why, s.id.split("#op").next().unwrap_or(""), m.at) && narrow && tries > 0 {
            tries -= 1;
            let pts: Vec<P> = s.points.iter().map(|p| [p[0] / MM_TO_PX, p[1] / MM_TO_PX]).collect();
            out.fits(thinner(&simplify_polygon(&pts, 0.01), s.mode == "outside", m.d));
        }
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
        // gewöhnliche Ecken sind keine Engstelle: Rechteck und Dreieck (60°)
        let star: Vec<P> = (0..10).map(|i| { let (a, r) = (i as f64 * std::f64::consts::PI / 5.0, if i % 2 == 0 { 50.0 } else { 20.0 }); [60.0 + r * a.sin(), 60.0 + r * a.cos()] }).collect();
        for pts in [vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]], vec![[0.0, 0.0], [60.0, 0.0], [30.0, 51.96]]] {
            for m in ["inside", "pocket", "outside"] {
                assert!(say(poly(&pts, m)).is_empty(), "{m} {pts:?}");
            }
        }
        // in den Zacken eines Sterns und in einem spitzen Keil (14°) bleibt viel stehen, mit jedem Fräser
        for pts in [star, vec![[0.0, 0.0], [120.0, 0.0], [0.0, 30.0]]] {
            assert!(matches!(say(poly(&pts, "inside"))[..], [Why::Tip { .. }]), "{pts:?}");
            assert!(say(poly(&pts, "outside")).is_empty(), "{pts:?}");
            assert_eq!(thinner_for(&poly(&pts, "inside"), 8.0), None);
        }
    }

    #[test]
    fn the_gaps_between_gear_teeth() {
        // 40 Zähne, Lücken oben 3,6 und unten 1,3 mm breit, 3,4 mm tief (wie an dem Zahnrad, an dem es auffiel)
        let (r0, r1, n) = (46.0, 49.4, 40);
        let at = |r: f64, a: f64, off: f64| { let b = a + off / r; [60.0 + r * b.cos(), 60.0 + r * b.sin()] };
        let gear: Vec<P> = (0..n).flat_map(|i| { let a = i as f64 * std::f64::consts::TAU / n as f64; [at(r1, a, -1.8), at(r0, a, -0.65), at(r0, a, 0.65), at(r1, a, 1.8)] }).collect();
        let s = poly(&gear, "outside");
        for (id, d) in [("t8", 8.0), ("t3", 3.0)] {
            let mut s = s.clone();
            s["toolId"] = json!(id);
            assert!(matches!(say(s.clone())[..], [Why::Narrow { d: got, .. }] if got == d), "{d}");
            // gleich dazu, womit es geht
            assert_eq!(thinner_for(&s, d), Some(2.0));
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
