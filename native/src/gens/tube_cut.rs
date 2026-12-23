//! ROHR-ZUSCHNITT – Fenster zur Rechnung aus core/src/tubecut.rs: Enden und Löcher eines runden Rohrs, abgewickelt für die
//! Drehachse (Y = 0 unten am Bett) oder als Papierschablone; die 3D-Ansicht zeigt das fertige Rohr mit den Gegenstücken.
use super::boxkit::hint;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::flatkit;
use crate::jsmath::to_fixed;
use crate::tubecut::{Bad, End, Flat, Hole, Tube};
use eframe::egui;
use serde_json::{json, Value};
use std::f64::consts::PI;

const MAKE: [&str; 2] = ["axis", "paper"];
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub make: String,
    pub dia: f64,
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
}
impl Default for Opts {
    fn default() -> Self {
        let h = |x: f64| HoleOpts { x, dia: 20.0, to: 90.0, off: 0.0, turn: 0.0, through: true };
        Opts {
            make: "axis".into(),
            dia: 42.4,
            wall: 2.0,
            len: 200.0,
            ends: [EndOpts::new("saddle"), EndOpts::new("miter")],
            n: 0,
            holes: [h(100.0), h(60.0), h(140.0)],
            play: 0.3,
            kerf: None,
            line: true,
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
}

#[derive(Default)]
pub struct TubeCut {
    pub o: Opts,
}

/// X einer Endlinie an der Stelle `y` (die Punkte liegen gleichmäßig verteilt)
fn at(end: &[XY], around: f64, y: f64) -> f64 {
    let n = end.len() - 1;
    let u = (y / around * n as f64).clamp(0.0, n as f64);
    let k = (u as usize).min(n - 1);
    end[k][0] + (end[k + 1][0] - end[k][0]) * (u - k as f64)
}
/// Umriss der Papierschablone mit Lasche, die unter den Anfang geklebt wird
fn paper(f: &Flat) -> Vec<XY> {
    let flap = |e: usize, y: f64, d: f64| [at(&f.ends[e], f.around, y) + d, f.around + y];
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
            out.extend(super::platelist::panels(self.name, &area, &place, Some(self.tint), &[]).into_iter().map(|mut p| {
                p["clear"] = true.into();
                p
            }));
        }
    }
}
const STEEL: [u8; 3] = [0xb4, 0xba, 0xc4];
const OTHER: [u8; 3] = [0x7c, 0x9c, 0xd8];

/// das fertige Rohr, dahinter die Rohre, auf die es stößt und die hindurchgehen (kurz)
fn view(t: &Tube, f: &Flat) -> Value {
    let mut out = vec![];
    let (x, up, side) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    let ro = t.dia / 2.0;
    Shell { name: "tube", o: [0.0; 3], x, up, side, r: ro, tint: STEEL }.strips(&mut out, |a, b| {
        let (ya, w) = ((a * ro + f.zero_y).rem_euclid(f.around), (b - a) * ro);
        let n = 4;
        let row = |e: usize| (0..=n).map(move |i| w * i as f64 / n as f64).map(move |y| [at(&f.ends[e], f.around, (ya + y).rem_euclid(f.around)), y]);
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
    let mut other = |x0: f64, dia: f64, angle: f64, off: f64, turn: f64, long: f64| {
        let (s, c) = turn.to_radians().sin_cos();
        let (u, v) = (mix(up, c, side, s), mix(up, -s, side, c));
        let (sa, ca) = angle.to_radians().sin_cos();
        let shell = Shell { name: "tubeOther", o: [x0 + off * v[0], off * v[1], off * v[2]], x: mix(x, ca, u, sa), up: mix(x, sa, u, -ca), side: v, r: dia / 2.0, tint: OTHER };
        shell.strips(&mut out, |a, b| flatkit::rect(-long, 0.0, long, (b - a) * dia / 2.0));
    };
    for (e, x0) in [(t.start, 0.0), (t.end, t.len)] {
        if let End::Saddle { dia, angle, off, turn } = e {
            other(x0, dia, angle, off, turn, t.dia * 1.4);
        }
    }
    for h in &t.holes {
        other(h.x, h.dia, h.angle, h.off, h.turn, if h.through { t.dia * 1.1 } else { t.dia * 0.9 });
    }
    Value::Array(out)
}

impl TubeCut {
    fn end_fields(&mut self, ui: &mut egui::Ui, c: &Ctx, i: usize) {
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
        num(ui, tx.t("tbc.turn"), &mut e.turn, -360.0, 360.0, 5.0, "°");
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
        }
        take_num(&s, "play", &mut o.play, 0.0, 5.0);
        o.kerf = s["kerf"].as_f64().filter(|k| (0.0..=5.0).contains(k));
        take_bool(&s, "line", &mut o.line);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let end = |e: &EndOpts| json!({ "kind": e.kind, "angle": e.angle, "to": e.to, "dia": e.dia, "off": e.off, "turn": e.turn });
        let hole = |h: &HoleOpts| json!({ "x": h.x, "dia": h.dia, "to": h.to, "off": h.off, "turn": h.turn, "through": h.through });
        json!({ "make": o.make, "dia": o.dia, "wall": o.wall, "len": o.len, "start": end(&o.ends[0]), "end": end(&o.ends[1]), "n": o.n,
            "holes": o.holes.iter().map(hole).collect::<Vec<_>>(), "play": o.play, "kerf": o.kerf, "line": o.line })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "size");
        pick(ui, tx, "tbc-make", tx.t("tbc.make"), &mut self.o.make, &MAKE, "tbc.make.");
        num(ui, tx.t("tbc.dia"), &mut self.o.dia, 5.0, 1000.0, 0.1, "mm");
        num(ui, tx.t("tbc.wall"), &mut self.o.wall, 0.2, 50.0, 0.1, "mm");
        num(ui, tx.t("tbc.len"), &mut self.o.len, 5.0, 6000.0, 1.0, "mm");
        hint(ui, tx.t("tbc.lenHint"));
        self.end_fields(ui, c, 0);
        self.end_fields(ui, c, 1);
        let o = &mut self.o;
        super::form::card(ui, tx, "holes");
        super::platelist::count(ui, tx.t("tbc.n"), &mut o.n, 0, 3);
        for (i, h) in o.holes[..o.n].iter_mut().enumerate() {
            let name = |k: &str| format!("{} · {}", i + 1, tx.t(k));
            num(ui, name("tbc.x"), &mut h.x, 0.0, 6000.0, 1.0, "mm");
            num(ui, name("tbc.other"), &mut h.dia, 1.0, 1000.0, 0.1, "mm");
            num(ui, name("tbc.to"), &mut h.to, 20.0, 160.0, 1.0, "°");
            num(ui, name("tbc.off"), &mut h.off, -500.0, 500.0, 0.5, "mm");
            num(ui, name("tbc.turn"), &mut h.turn, -360.0, 360.0, 5.0, "°");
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
        hint(ui, tx.t(if o.make == "paper" { "tbc.paperHint" } else if c.mode == "mill" { "tbc.millHint" } else { "tbc.axisHint" }));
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
        let t = Tube { kerf: 0.0, ..self.o.tube(c) };
        Some((t.flat().map_or(json!([]), |f| view(&t, &f)), self.o.wall))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let t = o.tube(c);
        let n = |i: usize| (i + 1).to_string();
        let f = match t.flat() {
            Ok(f) => f,
            Err(e) => {
                let side = |i: usize| tx.t(["gen.sec.tubeLeft", "gen.sec.tubeRight"][i.min(1)]);
                let warn = match e {
                    Bad::Size => tx.t("tbc.badSize"),
                    Bad::Wide(i) => tx.tv("tbc.badWide", &[("end", side(i))]),
                    Bad::Short => tx.t("tbc.badShort"),
                    Bad::HoleWide(i) => tx.tv("tbc.badHoleWide", &[("n", n(i))]),
                    Bad::HoleEnd(i) => tx.tv("tbc.badHoleEnd", &[("n", n(i))]),
                    Bad::HoleHole(i, j) => tx.tv("tbc.badHoleHole", &[("n", n(i)), ("m", n(j))]),
                };
                return Out { warn: vec![warn], ..Default::default() };
            }
        };
        let paper_on = o.make == "paper";
        let mut lines: Vec<Line> = vec![];
        if o.line {
            // Bezugslinie, bei der Schablone auch die Viertel
            let quarter: &[f64] = if paper_on { &[0.0, 0.25, 0.5, 0.75] } else { &[0.0] };
            for q in quarter {
                let y = (f.zero_y + q * f.around).rem_euclid(f.around);
                // auf der Naht läge sie genau am Rand des Bettes
                let y = if y < 0.05 || y > f.around - 0.05 { 0.0 } else { y };
                let (a, b) = (at(&f.ends[0], f.around, y) + 2.0, at(&f.ends[1], f.around, y) - 2.0);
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
            lines.push(Line::open(vec![[at(&f.ends[0], f.around, f.around) + 1.0, f.around], [at(&f.ends[1], f.around, f.around) - 1.0, f.around]], "mark"));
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
            if paper_on { tx.t("tbc.infoPaper") } else { tx.tv("tbc.infoAxis", &[("d", mm(o.dia)), ("l", mm(b[2] - b[0]))]) },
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
            assert!(q[0] > at(&f.ends[0], f.around, y) + 0.9 && q[0] < at(&f.ends[1], f.around, y) - 0.9);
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
