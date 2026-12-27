//! ROHR-ZUSCHNITT – Fenster zur Rechnung aus core/src/tubecut.rs (rund) und boxtube.rs (eckig): Enden und Löcher eines Rohrs,
//! abgewickelt für die Drehachse (Y = 0 unten am Bett) oder als Papierschablone; die 3D-Ansicht zeigt das fertige Rohr mit den
//! Gegenstücken. Beim Einfügen kann die Drehachse gleich passend eingestellt werden (`axis_patch`, genpost.rs).
use super::boxkit::hint;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::boxtube::{self, x_at, BoxTube};
use crate::flatkit;
use crate::jsmath::to_fixed;
use crate::rotarystock::BEND_MIN;
use crate::tubecut::{Bad, End, Flat, Hole, Tube};
use eframe::egui;
use serde_json::{json, Value};
use std::f64::consts::PI;

const MAKE: [&str; 2] = ["axis", "paper"];
const SHAPES: [&str; 2] = ["round", "box"];
const ENDS: [&str; 3] = ["straight", "miter", "saddle"];
/// Klebelasche der Papierschablone und Streifen in der 3D-Ansicht
const FLAP: f64 = 10.0;
const STRIPS: usize = 72;

#[derive(Clone, Debug, PartialEq)]
pub struct EndOpts {
    kind: String,
    angle: f64,
    /// Winkel zwischen den Rohren, Ø des anderen Rohrs, seitlicher Versatz
    to: f64,
    dia: f64,
    off: f64,
    turn: f64,
}
impl EndOpts {
    fn new(kind: &str) -> Self {
        EndOpts { kind: kind.into(), angle: 45.0, to: 90.0, dia: 48.3, off: 0.0, turn: 0.0 }
    }
    fn end(&self) -> End {
        match self.kind.as_str() {
            "miter" => End::Miter { angle: self.angle, turn: self.turn },
            "saddle" => End::Saddle { dia: self.dia, angle: self.to, off: self.off, turn: self.turn },
            _ => End::Straight,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleOpts {
    x: f64,
    dia: f64,
    to: f64,
    off: f64,
    turn: f64,
    through: bool,
    /// eckiges Rohr: Fläche 1 … 4 statt `turn`; Teil rund (`dia`) oder eckig (längs × quer)
    face: usize,
    round: bool,
    long: f64,
    wide: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub make: String,
    pub shape: String,
    pub dia: f64,
    /// eckig: Breite von Fläche 1, Höhe, äußerer Eckenradius (`None` = doppelte Wandstärke, üblich bei Stahlrohr)
    pub w: f64,
    pub h: f64,
    pub corner: Option<f64>,
    pub wall: f64,
    pub len: f64,
    /// linkes und rechtes Ende
    pub ends: [EndOpts; 2],
    pub n: usize,
    pub holes: [HoleOpts; 3],
    pub play: f64,
    /// Schnittbreite von Laser und Plasma; `None` = üblich für die Maschine
    pub kerf: Option<f64>,
    pub line: bool,
    /// beim Einfügen die Drehachse einschalten und auf dieses Rohr einstellen
    pub set_axis: bool,
}
impl Default for Opts {
    fn default() -> Self {
        let h = |x: f64| HoleOpts { x, dia: 20.0, to: 90.0, off: 0.0, turn: 0.0, through: true, face: 1, round: true, long: 20.0, wide: 20.0 };
        Opts {
            make: "axis".into(),
            shape: "round".into(),
            dia: 42.4,
            w: 40.0,
            h: 40.0,
            corner: None,
            wall: 2.0,
            len: 200.0,
            ends: [EndOpts::new("saddle"), EndOpts::new("miter")],
            n: 0,
            holes: [h(100.0), h(60.0), h(140.0)],
            play: 0.3,
            kerf: None,
            line: true,
            set_axis: true,
        }
    }
}
impl Opts {
    fn kerf(&self, c: &Ctx) -> f64 {
        match c.mode {
            _ if self.make == "paper" => 0.0,
            "mill" => c.tool_d.unwrap_or(0.0),
            "plasma" => self.kerf.unwrap_or(1.5),
            _ => self.kerf.unwrap_or(0.2),
        }
    }
    fn tube(&self, c: &Ctx) -> Tube {
        let hole = |h: &HoleOpts| Hole { x: h.x, dia: h.dia, angle: h.to, off: h.off, turn: h.turn, play: self.play, through: h.through };
        Tube { dia: self.dia, wall: self.wall, len: self.len, start: self.ends[0].end(), end: self.ends[1].end(), holes: self.holes[..self.n].iter().map(hole).collect(), kerf: self.kerf(c) }
    }
    fn boxy(&self) -> bool {
        self.shape == "box"
    }
    fn corner(&self) -> f64 {
        self.corner.unwrap_or(2.0 * self.wall).min(self.w.min(self.h) / 2.0)
    }
    fn box_tube(&self, c: &Ctx) -> BoxTube {
        let hole = |h: &HoleOpts| boxtube::Hole {
            x: h.x,
            face: h.face.clamp(1, 4) - 1,
            off: h.off,
            along: if h.round { h.dia } else { h.long },
            across: h.wide,
            round: h.round,
            angle: h.to,
            play: self.play,
            through: h.through,
        };
        // die Drehachse rechnet auch bei scharfen Ecken mit einem kleinen Bogen: gleicher Umfang auf dem Bett
        let r = if self.make == "paper" { self.corner() } else { self.corner().max(BEND_MIN) };
        BoxTube { w: self.w, h: self.h, r, wall: self.wall, len: self.len, start: self.ends[0].end(), end: self.ends[1].end(), holes: self.holes[..self.n].iter().map(hole).collect(), kerf: self.kerf(c) }
    }
    fn flat(&self, c: &Ctx) -> Result<Flat, Bad> {
        if self.boxy() { self.box_tube(c).flat() } else { self.tube(c).flat() }
    }
    /// was die Drehachse für dieses Rohr braucht (null = nichts einstellen). Rund bleiben Futter oder Rollen und die Achse, wie sie
    /// sind; eckig geht nur im Futter mit eigener A-Achse
    pub fn axis_patch(&self) -> Value {
        match (self.set_axis && self.make == "axis", self.boxy()) {
            (false, _) => Value::Null,
            (_, false) => json!({ "on": true, "along": "x", "shape": "round", "diameter": self.dia }),
            _ => json!({ "on": true, "axis": "a", "kind": "chuck", "along": "x", "shape": "rect", "width": self.w, "height": self.h, "around": true, "corner": self.corner() }),
        }
    }
}

#[derive(Default)]
pub struct TubeCut {
    pub o: Opts,
}

/// Umriss der Papierschablone mit Lasche, die unter den Anfang geklebt wird
fn paper(f: &Flat) -> Vec<XY> {
    let flap = |e: usize, y: f64, d: f64| [x_at(&f.ends[e], y) + d, f.around + y];
    let mut out = f.ends[0].clone();
    // so weit gehen die Schrägen der Lasche nach innen
    let steps: Vec<f64> = (0..=8).map(|k| FLAP * k as f64 / 8.0).collect();
    out.extend(steps.iter().map(|y| flap(0, *y, 1.0 + 0.3 * y)));
    out.extend(steps.iter().rev().map(|y| flap(1, *y, -1.0 - 0.3 * y)));
    out.extend(f.ends[1].iter().rev());
    out
}

type V3 = [f64; 3];
fn mix(a: V3, k: f64, b: V3, l: f64) -> V3 {
    [0, 1, 2].map(|i| a[i] * k + b[i] * l)
}
/// Rohr aus geraden Streifen: Achse durch `o` in Richtung `x`, Winkel 0 zeigt nach `up`, 90° nach `side`.
/// `f` gibt den Streifen zwischen zwei Winkeln als Fläche (entlang, Bogenlänge ab dem ersten Winkel)
struct Shell<'a> {
    name: &'a str,
    o: V3,
    x: V3,
    up: V3,
    side: V3,
    r: f64,
    tint: [u8; 3],
}
impl Shell<'_> {
    fn strips(&self, out: &mut Vec<Value>, f: impl Fn(f64, f64) -> crate::polyclip::Multi) {
        let h = PI / STRIPS as f64;
        for k in 0..STRIPS {
            let a = 2.0 * h * k as f64;
            let (e, m) = (mix(self.up, a.cos(), self.side, a.sin()), a + h);
            let o = [0, 1, 2].map(|i| self.o[i] + self.r * e[i]);
            let place = json!({ "o": o, "u": self.x, "v": mix(self.up, -m.sin(), self.side, m.cos()), "n": mix(self.up, -m.cos(), self.side, -m.sin()) });
            // Bogen auf die Sehne
            let short = h.sin() / h;
            let area = f(a, a + 2.0 * h).into_iter().map(|p| p.into_iter().map(|r| r.into_iter().map(|q| [q[0], q[1] * short]).collect()).collect()).collect();
            glass(out, self.name, &area, &place, self.tint);
        }
    }
}
const STEEL: [u8; 3] = [0xb4, 0xba, 0xc4];
const OTHER: [u8; 3] = [0x7c, 0x9c, 0xd8];

const X: V3 = [1.0, 0.0, 0.0];
const UP: V3 = [0.0, 0.0, 1.0];
const SIDE: V3 = [0.0, 1.0, 0.0];

/// kurzes Gegenstück: rund (`dia`) oder eckig (`sizes` = längs und quer zum Rohr)
struct Mate {
    x0: f64,
    dia: f64,
    sizes: Option<XY>,
    angle: f64,
    off: f64,
    turn: f64,
    long: f64,
}
impl Mate {
    fn draw(&self, out: &mut Vec<Value>) {
        let (s, c) = self.turn.to_radians().sin_cos();
        let (u, v) = (mix(UP, c, SIDE, s), mix(UP, -s, SIDE, c));
        let (sa, ca) = self.angle.to_radians().sin_cos();
        let (o, x, up, l) = ([self.x0 + self.off * v[0], self.off * v[1], self.off * v[2]], mix(X, ca, u, sa), mix(X, sa, u, -ca), self.long);
        let Some([a, b]) = self.sizes else {
            return Shell { name: "tubeOther", o, x, up, side: v, r: self.dia / 2.0, tint: OTHER }.strips(out, |a, b| flatkit::rect(-l, 0.0, l, (b - a) * self.dia / 2.0));
        };
        for (e, w, far, wide) in [(up, v, a, b), (v, up, b, a)] {
            for sign in [1.0, -1.0] {
                let at = json!({ "o": mix(mix(o, 1.0, e, sign * far / 2.0), 1.0, w, -wide / 2.0), "u": x, "v": w, "n": e.map(|q| -sign * q) });
                glass(out, "tubeOther", &flatkit::rect(-l, 0.0, l, wide), &at, OTHER);
            }
        }
    }
}
/// Fläche als durchscheinende Platte
fn glass(out: &mut Vec<Value>, name: &str, area: &crate::polyclip::Multi, at: &Value, tint: [u8; 3]) {
    out.extend(super::platelist::panels(name, area, at, Some(tint), &[]).into_iter().map(|mut p| {
        p["clear"] = true.into();
        p
    }));
}
fn ends_of(out: &mut Vec<Value>, start: End, end: End, len: f64, long: f64) {
    for (e, x0) in [(start, 0.0), (end, len)] {
        if let End::Saddle { dia, angle, off, turn } = e {
            Mate { x0, dia, sizes: None, angle, off, turn, long }.draw(out);
        }
    }
}

/// das eckige Rohr: vier ebene Flächen, jede Ecke aus schmalen Streifen
fn view_box(t: &BoxTube, f: &Flat) -> Value {
    const BENT: usize = 10;
    let mut out = vec![];
    let mut strip = |ya: f64, yb: f64, n: usize| {
        let mid = t.spot((ya + yb) / 2.0).1;
        // die Enden eine Spur innen, damit `spot` auf der eigenen Seite einer scharfen Kante bleibt
        let e = (yb - ya) * 1e-6;
        let (p, q) = (t.spot(ya + e).0, t.spot(yb - e).0);
        let (w, long) = (yb - ya, (q[0] - p[0]).hypot(q[1] - p[1]));
        if long < 1e-3 {
            return;
        }
        let flat = |s: f64, u: f64| mix(SIDE, s, UP, u);
        let at = json!({ "o": flat(p[0], p[1]), "u": X, "v": flat((q[0] - p[0]) / long, (q[1] - p[1]) / long), "n": flat(-mid[0], -mid[1]) });
        let row = |e: usize| (0..=n).map(move |i| w * i as f64 / n as f64).map(move |y| [x_at(&f.ends[e], ya + y), y * long / w]);
        let area = flatkit::area_of(row(0).chain(row(1).collect::<Vec<_>>().into_iter().rev()).collect());
        let near: Vec<_> = f.holes.iter().filter(|h| h.iter().all(|q| q[1] > ya && q[1] < yb)).map(|h| flatkit::area_of(h.iter().map(|q| [q[0], (q[1] - ya) * long / w]).collect())).collect();
        glass(&mut out, "tube", &flatkit::cut(area.clone(), &near).unwrap_or(area), &at, STEEL);
    };
    for k in 0..4 {
        let (a, [flat, _], arc) = (t.from(k), t.face(k), t.arc());
        strip(a, a + flat, 40);
        for i in 0..BENT {
            let s = |i: usize| a + flat + arc * i as f64 / BENT as f64;
            strip(s(i), s(i + 1), 2);
        }
    }
    let big = t.w.max(t.h);
    ends_of(&mut out, t.start, t.end, t.len, big * 1.4);
    for h in &t.holes {
        Mate { x0: h.x, dia: h.along, sizes: (!h.round).then_some([h.along, h.across]), angle: h.angle, off: h.off, turn: 90.0 * h.face as f64, long: big * if h.through { 1.1 } else { 0.9 } }.draw(&mut out);
    }
    Value::Array(out)
}

/// das fertige Rohr, dahinter die Rohre, auf die es stößt und die hindurchgehen (kurz)
fn view(t: &Tube, f: &Flat) -> Value {
    let mut out = vec![];
    let ro = t.dia / 2.0;
    Shell { name: "tube", o: [0.0; 3], x: X, up: UP, side: SIDE, r: ro, tint: STEEL }.strips(&mut out, |a, b| {
        let (ya, w) = ((a * ro + f.zero_y).rem_euclid(f.around), (b - a) * ro);
        let n = 4;
        let row = |e: usize| (0..=n).map(move |i| w * i as f64 / n as f64).map(move |y| [x_at(&f.ends[e], (ya + y).rem_euclid(f.around)), y]);
        let area = flatkit::area_of(row(0).chain(row(1).collect::<Vec<_>>().into_iter().rev()).collect());
        // ein Streifen kann über die Naht laufen: Löcher auch um einen Umfang versetzt
        let near: Vec<_> = f
            .holes
            .iter()
            .flat_map(|h| [0.0, f.around].map(|d| h.iter().map(|q| [q[0], q[1] - ya + d]).collect::<Vec<XY>>()))
            .filter(|h| h.iter().any(|q| q[1] > 0.0) && h.iter().any(|q| q[1] < w))
            .map(flatkit::area_of)
            .collect();
        flatkit::cut(area.clone(), &near).unwrap_or(area)
    });
    ends_of(&mut out, t.start, t.end, t.len, t.dia * 1.4);
    for h in &t.holes {
        Mate { x0: h.x, dia: h.dia, sizes: None, angle: h.angle, off: h.off, turn: h.turn, long: t.dia * if h.through { 1.1 } else { 0.9 } }.draw(&mut out);
    }
    Value::Array(out)
}

impl TubeCut {
    fn end_fields(&mut self, ui: &mut egui::Ui, c: &Ctx, i: usize) {
        let boxy = self.o.boxy();
        let (tx, e) = (c.tx, &mut self.o.ends[i]);
        super::form::card(ui, tx, if i == 0 { "tubeLeft" } else { "tubeRight" });
        pick(ui, tx, ["tbc-start", "tbc-end"][i], tx.t("tbc.kind"), &mut e.kind, &ENDS, "tbc.end.");
        match e.kind.as_str() {
            "miter" => {
                num(ui, tx.t("tbc.angle"), &mut e.angle, 0.0, 75.0, 1.0, "°");
            }
            "saddle" => {
                num(ui, tx.t("tbc.other"), &mut e.dia, 5.0, 1000.0, 0.1, "mm");
                num(ui, tx.t("tbc.to"), &mut e.to, 20.0, 160.0, 1.0, "°");
                num(ui, tx.t("tbc.off"), &mut e.off, -500.0, 500.0, 0.5, "mm");
            }
            _ => return,
        }
        num(ui, tx.t("tbc.turn"), &mut e.turn, -360.0, 360.0, if boxy { 90.0 } else { 5.0 }, "°");
    }
}

impl Generator for TubeCut {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "tubeCut"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_tube_cut"
    }
    fn title_key(&self) -> &'static str {
        "tbc.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tbc.desc")
    }
    fn place_key(&self) -> &'static str {
        "tbc.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        let o = &mut self.o;
        take_enum(&s, "make", &mut o.make, &MAKE);
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_num(&s, "w", &mut o.w, 5.0, 1000.0);
        take_num(&s, "h", &mut o.h, 5.0, 1000.0);
        o.corner = s["corner"].as_f64().filter(|k| (0.0..=100.0).contains(k));
        take_num(&s, "dia", &mut o.dia, 5.0, 1000.0);
        take_num(&s, "wall", &mut o.wall, 0.2, 50.0);
        take_num(&s, "len", &mut o.len, 5.0, 6000.0);
        for (k, e) in ["start", "end"].iter().zip(&mut o.ends) {
            let v = &s[k];
            take_enum(v, "kind", &mut e.kind, &ENDS);
            take_num(v, "angle", &mut e.angle, 0.0, 75.0);
            take_num(v, "to", &mut e.to, 20.0, 160.0);
            take_num(v, "dia", &mut e.dia, 5.0, 1000.0);
            take_num(v, "off", &mut e.off, -500.0, 500.0);
            take_num(v, "turn", &mut e.turn, -360.0, 360.0);
        }
        super::platelist::take_count(&s, "n", &mut o.n, 0, 3);
        for (i, h) in o.holes.iter_mut().enumerate() {
            let v = &s["holes"][i];
            take_num(v, "x", &mut h.x, 0.0, 6000.0);
            take_num(v, "dia", &mut h.dia, 1.0, 1000.0);
            take_num(v, "to", &mut h.to, 20.0, 160.0);
            take_num(v, "off", &mut h.off, -500.0, 500.0);
            take_num(v, "turn", &mut h.turn, -360.0, 360.0);
            take_bool(v, "through", &mut h.through);
            super::platelist::take_count(v, "face", &mut h.face, 1, 4);
            take_bool(v, "round", &mut h.round);
            take_num(v, "long", &mut h.long, 1.0, 1000.0);
            take_num(v, "wide", &mut h.wide, 1.0, 1000.0);
        }
        take_num(&s, "play", &mut o.play, 0.0, 5.0);
        o.kerf = s["kerf"].as_f64().filter(|k| (0.0..=5.0).contains(k));
        take_bool(&s, "line", &mut o.line);
        take_bool(&s, "setAxis", &mut o.set_axis);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let end = |e: &EndOpts| json!({ "kind": e.kind, "angle": e.angle, "to": e.to, "dia": e.dia, "off": e.off, "turn": e.turn });
        let hole = |h: &HoleOpts| json!({ "x": h.x, "dia": h.dia, "to": h.to, "off": h.off, "turn": h.turn, "through": h.through, "face": h.face, "round": h.round, "long": h.long, "wide": h.wide });
        json!({ "make": o.make, "shape": o.shape, "dia": o.dia, "w": o.w, "h": o.h, "corner": o.corner, "wall": o.wall, "len": o.len, "start": end(&o.ends[0]), "end": end(&o.ends[1]), "n": o.n,
            "holes": o.holes.iter().map(hole).collect::<Vec<_>>(), "play": o.play, "kerf": o.kerf, "line": o.line, "setAxis": o.set_axis })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "size");
        pick(ui, tx, "tbc-make", tx.t("tbc.make"), &mut self.o.make, &MAKE, "tbc.make.");
        pick(ui, tx, "tbc-shape", tx.t("tbc.shape"), &mut self.o.shape, &SHAPES, "tbc.shape.");
        let boxy = self.o.boxy();
        if boxy {
            num(ui, tx.t("tbc.w"), &mut self.o.w, 5.0, 1000.0, 0.1, "mm");
            num(ui, tx.t("tbc.h"), &mut self.o.h, 5.0, 1000.0, 0.1, "mm");
        } else {
            num(ui, tx.t("tbc.dia"), &mut self.o.dia, 5.0, 1000.0, 0.1, "mm");
        }
        num(ui, tx.t("tbc.wall"), &mut self.o.wall, 0.2, 50.0, 0.1, "mm");
        if boxy {
            let mut r = self.o.corner();
            if num(ui, tx.t("tbc.corner"), &mut r, 0.0, 100.0, 0.5, "mm") {
                self.o.corner = Some(r);
            }
            hint(ui, tx.t("tbc.cornerHint"));
        }
        num(ui, tx.t("tbc.len"), &mut self.o.len, 5.0, 6000.0, 1.0, "mm");
        hint(ui, tx.t("tbc.lenHint"));
        self.end_fields(ui, c, 0);
        self.end_fields(ui, c, 1);
        if boxy {
            hint(ui, tx.t("tbc.boxEnds"));
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "holes");
        super::platelist::count(ui, tx.t("tbc.n"), &mut o.n, 0, 3);
        for (i, h) in o.holes[..o.n].iter_mut().enumerate() {
            let name = |k: &str| format!("{} · {}", i + 1, tx.t(k));
            num(ui, name("tbc.x"), &mut h.x, 0.0, 6000.0, 1.0, "mm");
            if boxy {
                super::platelist::count(ui, name("tbc.face"), &mut h.face, 1, 4);
                check(ui, name("tbc.round"), &mut h.round);
            }
            if boxy && !h.round {
                num(ui, name("tbc.long"), &mut h.long, 1.0, 1000.0, 0.1, "mm");
                num(ui, name("tbc.wide"), &mut h.wide, 1.0, 1000.0, 0.1, "mm");
            } else {
                num(ui, name("tbc.other"), &mut h.dia, 1.0, 1000.0, 0.1, "mm");
            }
            num(ui, name("tbc.to"), &mut h.to, 20.0, 160.0, 1.0, "°");
            num(ui, name("tbc.off"), &mut h.off, -500.0, 500.0, 0.5, "mm");
            if !boxy {
                num(ui, name("tbc.turn"), &mut h.turn, -360.0, 360.0, 5.0, "°");
            }
            check(ui, name("tbc.through"), &mut h.through);
        }
        super::form::card(ui, tx, "fit");
        if o.n > 0 {
            num(ui, tx.t("tbc.play"), &mut o.play, 0.0, 5.0, 0.05, "mm");
        }
        if o.make == "axis" && c.mode != "mill" {
            let mut k = o.kerf(c);
            if num(ui, tx.t("tbc.kerf"), &mut k, 0.0, 5.0, 0.05, "mm") {
                o.kerf = Some(k);
            }
        }
        check(ui, tx.t("tbc.line"), &mut o.line);
        if o.make == "paper" {
            return hint(ui, tx.t("tbc.paperHint"));
        }
        if c.mode != "plasma" {
            check(ui, tx.t("tbc.setAxis"), &mut o.set_axis);
        }
        hint(ui, tx.t(if o.set_axis { "tbc.setAxisHint" } else { "tbc.axisHint" }));
        if c.mode == "mill" {
            hint(ui, tx.t("tbc.millHint"));
        }
        if boxy {
            hint(ui, tx.t("tbc.boxHint"));
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "tbc.view"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.5, elev: 0.45, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let v = if self.o.boxy() {
            // wie das Rohr wirklich aussieht: scharfe Ecken bleiben scharf
            let t = BoxTube { kerf: 0.0, r: self.o.corner(), ..self.o.box_tube(c) };
            t.flat().map(|f| view_box(&t, &f))
        } else {
            let t = Tube { kerf: 0.0, ..self.o.tube(c) };
            t.flat().map(|f| view(&t, &f))
        };
        Some((v.unwrap_or(json!([])), self.o.wall))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let n = |i: usize| (i + 1).to_string();
        let f = match o.flat(c) {
            Ok(f) => f,
            Err(e) => {
                let side = |i: usize| tx.t(["gen.sec.tubeLeft", "gen.sec.tubeRight"][i.min(1)]);
                let warn = match e {
                    Bad::Size => tx.t(if o.boxy() { "tbc.badSizeBox" } else { "tbc.badSize" }),
                    Bad::Wide(i) => tx.tv("tbc.badWide", &[("end", side(i))]),
                    Bad::Short => tx.t("tbc.badShort"),
                    Bad::HoleWide(i) => tx.tv(if o.boxy() { "tbc.badHoleFace" } else { "tbc.badHoleWide" }, &[("n", n(i))]),
                    Bad::HoleEnd(i) => tx.tv("tbc.badHoleEnd", &[("n", n(i))]),
                    Bad::HoleHole(i, j) => tx.tv("tbc.badHoleHole", &[("n", n(i)), ("m", n(j))]),
                };
                return Out { warn: vec![warn], ..Default::default() };
            }
        };
        let paper_on = o.make == "paper";
        let mut lines: Vec<Line> = vec![];
        if o.line {
            // Bezugslinie (Mitte von Fläche 1), bei der Schablone die Viertel; eckig: Mitten der Ecken, dort knickt das Papier
            let at: Vec<f64> = match (paper_on, o.boxy()) {
                (false, _) => vec![f.zero_y],
                (_, false) => (0..4).map(|q| f.zero_y + 0.25 * q as f64 * f.around).collect(),
                _ => {
                    let t = o.box_tube(c);
                    (0..4).map(|k| t.from(k) + t.face(k)[0] + t.arc() / 2.0).filter(|y| f.around - y > 0.05).collect()
                }
            };
            for y in at {
                let y = y.rem_euclid(f.around);
                // auf der Naht läge sie genau am Rand des Bettes
                let y = if y < 0.05 || y > f.around - 0.05 { 0.0 } else { y };
                let (a, b) = (x_at(&f.ends[0], y) + 2.0, x_at(&f.ends[1], y) - 2.0);
                // am Rohr nur kurze Striche an den Enden, auf Papier durchgehend – außer durch ein Loch
                let crossed = f.holes.iter().any(|h| h.iter().any(|q| q[1] > y) && h.iter().any(|q| q[1] < y));
                if paper_on && !crossed {
                    lines.push(Line::open(vec![[a, y], [b, y]], "mark"));
                } else {
                    let l = (0.2 * (b - a)).min(8.0);
                    lines.push(Line::open(vec![[a, y], [a + l, y]], "mark"));
                    lines.push(Line::open(vec![[b - l, y], [b, y]], "mark"));
                }
            }
        }
        // erst die Löcher, dann das rechte Ende, zuletzt das linke (dort sitzt meist das Futter)
        lines.extend(f.holes.iter().map(|h| Line::closed(h.clone(), if paper_on { "inside" } else { "on-line" })));
        if paper_on {
            lines.push(Line::open(vec![[x_at(&f.ends[0], f.around) + 1.0, f.around], [x_at(&f.ends[1], f.around) - 1.0, f.around]], "mark"));
            lines.push(Line::closed(paper(&f), "outside"));
        } else {
            lines.push(Line::open(f.ends[1].clone(), "on-line"));
            lines.push(Line::open(f.ends[0].clone(), "on-line"));
        }
        let b = super::bounds(&lines).unwrap_or([0.0; 4]);
        let mm = |v: f64| to_fixed(v, 1);
        let mut warn = vec![];
        let high = if paper_on { f.around + FLAP } else { f.around };
        if b[2] - b[0] > c.bed[0] + 1e-6 || high > c.bed[1] + 1e-6 {
            warn.push(tx.tv("tbc.warnBed", &[("w", mm(b[2] - b[0])), ("h", mm(high))]));
        }
        if !paper_on && c.mode == "plasma" {
            warn.push(tx.t("tbc.warnPlasma"));
        }
        let info = vec![
            tx.tv("tbc.info", &[("c", mm(f.around)), ("a", mm(f.short)), ("b", mm(f.long))]),
            match (paper_on, o.boxy()) {
                (true, false) => tx.t("tbc.infoPaper"),
                (true, true) => tx.t("tbc.infoPaperBox"),
                (_, false) => tx.tv("tbc.infoAxis", &[("d", mm(o.dia)), ("l", mm(b[2] - b[0]))]),
                _ => tx.tv("tbc.infoAxisBox", &[("w", mm(o.w)), ("h", mm(o.h)), ("r", mm(o.corner())), ("l", mm(b[2] - b[0]))]),
            },
        ];
        // Rohr: Y = 0 liegt unten am Bett, dort fängt die Drehachse an; Papier in die Mitte
        let layout = if paper_on { Layout::Keep } else { Layout::Offset([((c.bed[0] - b[2] + b[0]) / 2.0).clamp(0.0, 10.0) - b[0], 0.0]) };
        Out { layout, info, warn, done: tx.t("tbc.done"), parts: vec![Part { lines, label: tx.t("tbc.title") }] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx<'a>(tx: &'a Texts, mode: &'a str) -> Ctx<'a> {
        Ctx { tx, bed: [300.0, 300.0], mode, tool_d: (mode == "mill").then_some(2.0) }
    }

    #[test]
    fn lines_start_at_the_bottom_of_the_bed_and_go_once_around() {
        let tx = Texts::new("en");
        let mut g = TubeCut::default();
        g.o.n = 1;
        for mode in ["laser", "mill"] {
            let o = g.build(&ctx(&tx, mode));
            assert!(o.warn.is_empty(), "{:?}", o.warn);
            let Layout::Offset(d) = o.layout else { panic!() };
            let cuts: Vec<_> = o.parts[0].lines.iter().filter(|l| l.mode == "on-line").collect();
            // zwei Wände des Lochs, dann die Enden
            assert_eq!(cuts.iter().map(|l| l.closed).collect::<Vec<_>>(), [true, true, false, false]);
            let around = PI * 42.4;
            for e in &cuts[2..] {
                assert!(e.pts[0][1] == 0.0 && (e.pts.last().unwrap()[1] - around).abs() < 1e-9 && (e.pts[0][0] - e.pts.last().unwrap()[0]).abs() < 1e-6);
            }
            assert!(cuts[2].pts[0][0] > cuts[3].pts[0][0] && d[1] == 0.0);
            assert!(o.parts[0].lines.iter().flat_map(|l| &l.pts).all(|q| q[0] + d[0] >= 9.99 && q[1] >= 0.0 && q[1] <= around + 1e-9));
            assert!(o.info[1].contains("42.4"), "{:?}", o.info);
        }
        assert_eq!(g.build(&ctx(&tx, "plasma")).warn.len(), 1);
    }

    #[test]
    fn the_paper_template_closes_with_a_flap() {
        let tx = Texts::new("en");
        let mut g = TubeCut::default();
        g.load(r#"{"make":"paper","n":1}"#);
        let o = g.build(&ctx(&tx, "laser"));
        let out: Vec<_> = o.parts[0].lines.iter().filter(|l| l.mode == "outside").collect();
        assert_eq!((out.len(), o.parts[0].lines.iter().filter(|l| l.mode == "inside").count(), o.layout), (1, 2, Layout::Keep));
        let top = out[0].pts.iter().map(|q| q[1]).fold(0.0, f64::max);
        assert!((top - PI * 42.4 - FLAP).abs() < 1e-9 && crate::polyoffset::polygon_area(&out[0].pts).abs() > 100.0 * PI * 42.4);
        // die Lasche liegt nach dem Wickeln unter dem Papier: überall innerhalb der Enden
        let t = g.o.tube(&ctx(&tx, "laser"));
        let f = t.flat().unwrap();
        for q in out[0].pts.iter().filter(|q| q[1] > f.around + 1e-9) {
            let y = q[1] - f.around;
            assert!(q[0] > x_at(&f.ends[0], y) + 0.9 && q[0] < x_at(&f.ends[1], y) - 0.9);
        }
    }

    #[test]
    fn what_does_not_fit_is_named() {
        let tx = Texts::new("en");
        for (set, key) in [
            (r#"{"wall":30}"#, "tbc.badSize"),
            (r#"{"start":{"kind":"saddle","dia":30}}"#, "tbc.badWide"),
            (r#"{"len":20}"#, "tbc.badShort"),
            (r#"{"n":1,"holes":[{"dia":40}]}"#, "tbc.badHoleWide"),
            (r#"{"n":1,"holes":[{"x":190}]}"#, "tbc.badHoleEnd"),
            (r#"{"n":2,"holes":[{"x":100},{"x":110}]}"#, "tbc.badHoleHole"),
            (r#"{"len":900}"#, "tbc.warnBed"),
        ] {
            let mut g = TubeCut::default();
            g.load(set);
            let w = g.build(&ctx(&tx, "laser")).warn;
            let end: String = tx.t(key).rsplit('}').next().unwrap().into();
            assert!(w.len() == 1 && w[0].ends_with(&end), "{set}: {w:?}");
        }
        let mut g = TubeCut::default();
        g.load(r#"{"make":"x","dia":-3,"n":9,"kerf":"a","start":5,"holes":{"0":1}}"#);
        assert!(g.o == Opts::default());
        g.load(&TubeCut { o: Opts { n: 2, kerf: Some(0.4), ..Default::default() } }.save());
        assert!(g.o.n == 2 && g.o.kerf == Some(0.4));
    }

    /// eckig: gleicher Umfang wie die Drehachse, die der Haken einstellt; Papier mit den echten Ecken
    #[test]
    fn a_square_tube_fits_the_rotary_axis_it_sets_up() {
        let tx = Texts::new("en");
        for (set, r) in [(r#"{"shape":"box","w":60,"h":30,"start":{"kind":"saddle","dia":80},"n":1,"holes":[{"face":2,"dia":12}]}"#, 4.0), (r#"{"shape":"box","w":60,"h":30,"start":{"kind":"saddle","dia":80},"corner":0}"#, 0.0)] {
            let mut g = TubeCut::default();
            g.load(set);
            assert_eq!(g.o.corner(), r);
            for mode in ["laser", "mill"] {
                let o = g.build(&ctx(&tx, mode));
                assert!(o.warn.is_empty(), "{:?}", o.warn);
                let mut rot = json!({ "sides": 6, "flats": 30, "d0": 60, "d1": 30, "coneLen": 100 });
                let patch = crate::genpost::tube_axis_patch("tubeCut", &g.save(), mode).unwrap();
                rot.as_object_mut().unwrap().extend(patch.into_iter().chain([("diameter".into(), json!(1))]));
                assert!(rot["on"] == true && rot["axis"] == "a" && rot["kind"] == "chuck");
                let stock: crate::rotarystock::RotaryStock = serde_json::from_value(rot).unwrap();
                let per = crate::rotarystock::perimeter(&stock);
                let cuts: Vec<_> = o.parts[0].lines.iter().filter(|l| l.mode == "on-line").collect();
                assert_eq!(cuts.len(), 2 + 2 * g.o.n);
                for e in &cuts[2 * g.o.n..] {
                    assert!(e.pts[0][1] == 0.0 && (e.pts.last().unwrap()[1] - per).abs() < 1e-9);
                }
                // die Löcher liegen auf Fläche 2 und gegenüber auf 4
                let fs = crate::rotarystock::faces(&stock);
                for (l, k) in cuts[..2 * g.o.n].iter().zip([1, 3]) {
                    let b = super::super::bounds(&[(*l).clone()]).unwrap();
                    assert!(((b[1] + b[3]) / 2.0 - fs[k].center).abs() < 1e-6, "{b:?}");
                }
                assert!(o.info[1].contains("60.0 × 30.0"), "{:?}", o.info);
            }
            // Papier: Linien an den Ecken, der letzte Strich ist die Naht; keine Drehachse
            g.o.make = "paper".into();
            let o = g.build(&ctx(&tx, "laser"));
            let marks: Vec<f64> = o.parts[0].lines.iter().filter(|l| l.mode == "mark" && !l.closed).map(|l| l.pts[0][1]).collect();
            let q = PI * r / 4.0;
            let want = if r > 0.0 { vec![52.0 + q, 52.0 + 22.0 + 3.0 * q, 126.0 + 5.0 * q, 148.0 + 7.0 * q, 148.0 + 8.0 * q] } else { vec![60.0, 90.0, 150.0, 180.0] };
            let mut got = marks.clone();
            got.dedup();
            assert!(got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-6), "{marks:?} {want:?}");
            assert!(crate::genpost::tube_axis_patch("tubeCut", &g.save(), "laser").is_none());
        }
        // rund: nur Durchmesser und Form; ohne Haken und bei Plasma gar nichts
        let g = TubeCut::default();
        assert_eq!(Value::Object(crate::genpost::tube_axis_patch("tubeCut", &g.save(), "laser").unwrap()), json!({ "on": true, "along": "x", "shape": "round", "diameter": 42.4 }));
        assert!(crate::genpost::tube_axis_patch("tubeCut", &g.save(), "plasma").is_none() && crate::genpost::tube_axis_patch("tray", "{}", "laser").is_none());
        assert!(crate::genpost::tube_axis_patch("tubeCut", r#"{"setAxis":false}"#, "laser").is_none());
        for (set, key) in [(r#"{"shape":"box","wall":25}"#, "tbc.badSizeBox"), (r#"{"shape":"box","n":1,"holes":[{"dia":38}]}"#, "tbc.badHoleFace"), (r#"{"shape":"box"}"#, "")] {
            let mut g = TubeCut::default();
            g.load(set);
            let w = g.build(&ctx(&tx, "laser")).warn;
            assert_eq!(w, if key.is_empty() { vec![] } else { vec![tx.t(key).replace("{n}", "1")] }, "{set}");
        }
    }

    /// Ansicht eines eckigen Rohrs: nirgends steckt es im Gegenstück, aber es berührt es
    #[test]
    fn the_square_view_touches_the_other_parts() {
        let tx = Texts::new("en");
        let c = ctx(&tx, "laser");
        let vec3 = |p: &Value, k: &str| -> V3 { [0, 1, 2].map(|i| p["at"][k][i].as_f64().unwrap()) };
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for (set, sizes) in [
            (r#"{"shape":"box","w":50,"h":30,"start":{"kind":"saddle","dia":80,"to":60,"off":6,"turn":90},"end":{"kind":"straight"}}"#, None),
            (r#"{"shape":"box","w":50,"h":30,"start":{"kind":"straight"},"end":{"kind":"straight"},"play":0,"n":1,"holes":[{"face":1,"round":false,"long":20,"wide":12,"to":60,"off":5}]}"#, Some([20.0, 12.0])),
            (r#"{"shape":"box","w":50,"h":30,"start":{"kind":"straight"},"end":{"kind":"straight"},"play":0,"n":1,"holes":[{"face":4,"round":true,"dia":14,"to":60,"off":2}]}"#, None),
        ] {
            let mut g = TubeCut::default();
            g.load(set);
            let (v, wall) = g.panels3d(&c).unwrap();
            let v = v.as_array().unwrap();
            let part = |n: &str| v.iter().filter(|p| p["name"] == n).collect::<Vec<_>>();
            let others = part("tubeOther");
            let mid = others.iter().map(|p| if sizes.is_some() { mix(vec3(p, "o"), 1.0, vec3(p, "v"), p["pts"].as_array().unwrap().iter().map(|q| q["y"].as_f64().unwrap()).fold(0.0, f64::max) / 2.0) } else { vec3(p, "o") }).fold([0.0; 3], |m, q| mix(m, 1.0, q, 1.0 / others.len() as f64));
            let dir = vec3(others[0], "u");
            let mut close = f64::MAX;
            for p in part("tube") {
                let (o, u, w, n) = (vec3(p, "o"), vec3(p, "u"), vec3(p, "v"), vec3(p, "n"));
                assert!((dot(n, n) - 1.0).abs() < 1e-9 && dot(n, w).abs() < 1e-6 && dot(n, u).abs() < 1e-9);
                let holes = p["holes"].as_array().cloned().unwrap_or_default();
                for q in p["pts"].as_array().unwrap().iter().chain(holes.iter().flat_map(|h| h.as_array().unwrap())) {
                    for s in [0.0, wall] {
                        let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
                        let r = [0, 1, 2].map(|i| o[i] + u[i] * x + w[i] * y + n[i] * s - mid[i]);
                        let d = match sizes {
                            // eckiges Teil: Abstand außerhalb seiner Seiten (negativ = drin)
                            Some([a, b]) => {
                                let (e, f) = (vec3(others[0], "n"), vec3(others[0], "v"));
                                (dot(r, e).abs() - a / 2.0).max(dot(r, f).abs() - b / 2.0)
                            }
                            None => (dot(r, r) - dot(r, dir).powi(2)).max(0.0).sqrt() - if set.contains("saddle") { 40.0 } else { 7.0 },
                        };
                        close = close.min(d);
                    }
                }
            }
            assert!(close.abs() < 0.15, "{set}: {close}");
        }
        // gerade Enden: die Flächen stehen im richtigen Abstand zur Achse
        let mut g = TubeCut::default();
        g.load(r#"{"shape":"box","w":50,"h":30,"corner":0,"start":{"kind":"straight"},"end":{"kind":"straight"}}"#);
        let v = g.panels3d(&c).unwrap().0;
        assert_eq!(v.as_array().unwrap().iter().map(|p| (-dot(vec3(p, "o"), vec3(p, "n"))).round()).collect::<Vec<_>>(), [15.0, 25.0, 15.0, 25.0]);
    }

    /// Ansicht: Das Rohr endet, wo das andere anfängt – kein Punkt des Rohrs steckt im Gegenstück
    #[test]
    fn the_view_puts_the_other_tube_where_the_cut_expects_it() {
        let tx = Texts::new("en");
        let c = ctx(&tx, "laser");
        for (kind, other) in [(r#"{"start":{"kind":"saddle","dia":60,"to":60,"off":6,"turn":40},"end":{"kind":"straight"}}"#, 1), (r#"{"start":{"kind":"straight"},"end":{"kind":"saddle","dia":60,"to":60,"off":6,"turn":40}}"#, 1)] {
            let mut g = TubeCut::default();
            g.load(kind);
            let (v, wall) = g.panels3d(&c).unwrap();
            let v = v.as_array().unwrap();
            assert_eq!((v.len(), wall), (STRIPS * (1 + other), 2.0));
            let vec3 = |p: &Value, k: &str| -> V3 { [0, 1, 2].map(|i| p["at"][k][i].as_f64().unwrap()) };
            let part = |n: &str| v.iter().filter(|p| p["name"] == n).collect::<Vec<_>>();
            let others = part("tubeOther");
            // Achse des Gegenstücks: Mittel aller Streifen-Anfänge
            let mid = others.iter().map(|p| vec3(p, "o")).fold([0.0; 3], |m, q| mix(m, 1.0, q, 1.0 / STRIPS as f64));
            let dir = vec3(others[0], "u");
            let mut close = f64::MAX;
            for p in part("tube") {
                let (o, u, w, n) = (vec3(p, "o"), vec3(p, "u"), vec3(p, "v"), vec3(p, "n"));
                for q in p["pts"].as_array().unwrap() {
                    for s in [0.0, wall] {
                        let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
                        let r = [0, 1, 2].map(|i| o[i] + u[i] * x + w[i] * y + n[i] * s - mid[i]);
                        let l = r[0] * dir[0] + r[1] * dir[1] + r[2] * dir[2];
                        let d = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] - l * l).max(0.0).sqrt();
                        close = close.min(d);
                    }
                }
            }
            assert!((close - 30.0).abs() < 0.15, "{kind}: {close}");
        }
    }
}
