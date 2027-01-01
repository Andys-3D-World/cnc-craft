//! VERZIEREN UND MEHRERE STÜCK: die Karten nach „Symbole und Text“ in jedem Generator. Ein Muster über ein Teil, eine Zierlinie am
//! Rand, Löcher zum Aufhängen, Nummern auf den Teilen und der ganze Satz mehrmals. Gerechnet wird NACH dem Generator und nach
//! den Symbolen (stamp.rs), die Abstände kommen aus core/src/adorn.rs. Gespeichert wird im Feld `adorn` der Generator-Werte –
//! nur wenn etwas davon an ist; sonst bleibt jedes Ergebnis Zeichen für Zeichen wie vorher.
use super::stamp::{self, Done, Stamp, FILL, LINE};
use super::{form, look, tiles, Layout, Line, Out, Part, XY};
use crate::adorn::{self, Guard};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use crate::texts::Texts;
use crate::theme::{ACCENT, BG_PANEL2, BORDER, MUTED, TEXT};
use eframe::egui::{self, Rect, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Feld in den gespeicherten Werten
pub const FIELD: &str = "adorn";
/// höchstens so viele Formen eines Musters auf einem Teil und so viele Sätze
const MAX: usize = 4000;
pub const MAX_SETS: usize = 50;
/// Muster aus einem Symbol der Bibliothek: "sym:bear"
const SYM: &str = "sym:";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct More {
    /// Muster: "none", ein Thema aus boxpattern.rs, eine Linien-Art aus adorn.rs, "sym:<Symbol>" oder "own"
    pub pat: String,
    /// auf welches Teil: "big", "all" oder die Nummer
    pub pat_on: String,
    /// Fläche, Linie oder Loch wie bei den Symbolen
    pub pat_mode: String,
    /// Größe einer Form, bei Linien der Abstand
    pub pat_size: f64,
    pub pat_web: f64,
    pub pat_rim: f64,
    pub pat_turn: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pat_own: Vec<Vec<XY>>,
    pub line: String,
    pub line_on: String,
    pub line_gap: f64,
    pub hole: String,
    pub hole_on: String,
    pub hole_d: f64,
    pub hole_gap: f64,
    pub num: bool,
    pub num_h: f64,
    pub sets: usize,
}
impl Default for More {
    fn default() -> Self {
        More {
            pat: "none".into(),
            pat_on: "big".into(),
            pat_mode: "fill".into(),
            pat_size: 10.0,
            pat_web: 3.0,
            pat_rim: 6.0,
            pat_turn: 0.0,
            pat_own: Vec::new(),
            line: "none".into(),
            line_on: "big".into(),
            line_gap: 5.0,
            hole: "none".into(),
            hole_on: "big".into(),
            hole_d: 4.0,
            hole_gap: 8.0,
            num: false,
            num_h: 5.0,
            sets: 1,
        }
    }
}

/// was in welchem Feld stehen darf, samt den Vorgaben (für die KI-Anbindung)
pub fn choices() -> Value {
    let on = "\"big\" (largest part), \"all\" or the number of a part as text, from \"0\"";
    let pats: Vec<&str> = crate::boxpattern::THEMES.iter().map(|t| t.0).chain(adorn::LINES).chain(["sym:<symbol>"]).collect();
    serde_json::json!({ "defaults": More::default(), "options": { "pat": pats, "patOn": on, "patMode": stamp::MODES, "line": adorn::BORDERS, "lineOn": on, "hole": adorn::HOLES, "holeOn": on, "sets": { "min": 1, "max": MAX_SETS } } })
}

fn is_lines(pat: &str) -> bool {
    adorn::LINES.contains(&pat)
}
/// graviert diese Maschine überhaupt?
fn soft(mode: &str) -> bool {
    !matches!(mode, "plasma" | "plotter")
}

impl More {
    pub fn read(saved: &str) -> More {
        let v: Value = serde_json::from_str(saved).unwrap_or(Value::Null);
        let n = More::default();
        let Some(m) = v.get(FIELD).cloned().and_then(|m| serde_json::from_value::<More>(m).ok()) else { return n };
        let num = |v: f64, lo: f64, hi: f64, or: f64| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let on = |s: String| if s == "big" || s == "all" || s.parse::<usize>().is_ok_and(|k| k < 1000) { s } else { "big".into() };
        let known = |s: String, l: &[&str]| if l.contains(&s.as_str()) { s } else { "none".into() };
        let pat = match m.pat.as_str() {
            p if is_lines(p) || crate::boxpattern::theme(p).is_some() => m.pat,
            p if p.strip_prefix(SYM).is_some_and(|id| tiles::find(id).is_some()) => m.pat,
            "own" if stamp::fits(&m.pat_own) => m.pat,
            _ => "none".into(),
        };
        More {
            pat_own: if pat == "own" { m.pat_own } else { Vec::new() },
            pat,
            pat_on: on(m.pat_on),
            pat_mode: if stamp::MODES.contains(&m.pat_mode.as_str()) { m.pat_mode } else { n.pat_mode },
            pat_size: num(m.pat_size, 2.0, 200.0, n.pat_size),
            pat_web: num(m.pat_web, 1.0, 100.0, n.pat_web),
            pat_rim: num(m.pat_rim, 1.0, 200.0, n.pat_rim),
            pat_turn: num(m.pat_turn, -180.0, 180.0, 0.0),
            line: known(m.line, &adorn::BORDERS),
            line_on: on(m.line_on),
            line_gap: num(m.line_gap, 1.0, 200.0, n.line_gap),
            hole: known(m.hole, &adorn::HOLES),
            hole_on: on(m.hole_on),
            hole_d: num(m.hole_d, 0.5, 100.0, n.hole_d),
            hole_gap: num(m.hole_gap, 1.0, 300.0, n.hole_gap),
            num: m.num,
            num_h: num(m.num_h, 2.0, 50.0, n.num_h),
            sets: m.sets.clamp(1, MAX_SETS),
        }
    }
    /// Werte mit diesem Feld darin; ist alles aus, unverändert
    pub fn with(&self, saved: String) -> String {
        if self.is_plain() {
            return saved;
        }
        match serde_json::from_str::<Value>(&saved) {
            Ok(Value::Object(mut o)) => {
                o.insert(FIELD.into(), serde_json::to_value(self).unwrap_or(Value::Null));
                Value::Object(o).to_string()
            }
            _ => saved,
        }
    }
    /// ist etwas an?
    pub fn is_plain(&self) -> bool {
        self.pat == "none" && self.line == "none" && self.hole == "none" && !self.num && self.sets <= 1
    }
    pub fn burns(&self) -> bool {
        self.pat != "none" && (self.pat_mode != "cut" || is_lines(&self.pat)) || self.line != "none" || self.num
    }
    /// ein Symbol oder eine eigene Zeichnung als Muster über ihr Teil
    pub fn spread(&mut self, s: &Stamp) {
        self.pat = if s.id == stamp::OWN { "own".into() } else { format!("{SYM}{}", s.id) };
        self.pat_own = s.own.clone();
        self.pat_on = s.part.to_string();
        self.pat_mode = s.mode.clone();
        self.pat_size = s.size.clamp(4.0, 25.0);
    }

    /// die Formen des Musters im Wechsel: jede passt in einen Kreis mit Ø 1 um 0
    fn shapes(&self) -> Vec<Multi> {
        if let Some((ids, _)) = crate::boxpattern::theme(&self.pat) {
            return ids.iter().filter_map(|s| crate::boxpattern::tile(s)).map(|r| vec![vec![r]]).collect();
        }
        let m = match self.pat.strip_prefix(SYM) {
            Some(id) => tiles::area(id),
            None => stamp::own_area(&self.pat_own),
        };
        let e = crate::flatkit::span(&m);
        let c = [(e[0] + e[2]) / 2.0, (e[1] + e[3]) / 2.0];
        let r = m.iter().flatten().flatten().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0.0, f64::max);
        if r > 0.0 { vec![m.iter().map(|p| p.iter().map(|l| l.iter().map(|q| [(q[0] - c[0]) / (2.0 * r), (q[1] - c[1]) / (2.0 * r)]).collect()).collect()).collect()] } else { Vec::new() }
    }

    /// alles in die Teile rechnen
    pub fn apply(&self, d: &mut Done, tx: &Texts, mode: &str) {
        let soft = soft(mode);
        let pat = self.pat != "none" && (soft || !is_lines(&self.pat));
        let (line, num, hole) = (self.line != "none" && soft, self.num && soft, self.hole != "none");
        if !(pat || line || num || hole) {
            return;
        }
        let wood: Vec<Option<Multi>> = d.out.parts.iter().map(stamp::body).collect();
        let size: Vec<f64> = wood.iter().map(|w| w.as_ref().map_or(0.0, stamp::size_of)).collect();
        // bei gleich großen Teilen das erste
        let big = (0..size.len()).rev().max_by(|a, b| (size[*a] * 100.0).round().total_cmp(&(size[*b] * 100.0).round()));
        let on = |s: &str, i: usize| match s {
            "all" => true,
            "big" => big == Some(i),
            n => n.parse() == Ok(i),
        };
        let shapes = if pat && !is_lines(&self.pat) { self.shapes() } else { Vec::new() };
        let names = if num { numbers(&d.out.parts, &wood) } else { Vec::new() };
        let (mut none, mut many, mut no_line, mut no_hole, mut no_num) = (pat, false, line, hole, false);
        for i in 0..d.out.parts.len() {
            let Some(w) = &wood[i] else { continue };
            let (p, l, h) = (pat && on(&self.pat_on, i), line && on(&self.line_on, i), hole && on(&self.hole_on, i));
            if !(p || l || h || num) {
                continue;
            }
            let part = &d.out.parts[i];
            let mut g = guard(part, w);
            let mut add: Vec<Line> = Vec::new();
            if h {
                for q in adorn::holes(&g, &self.hole, self.hole_d, self.hole_gap.max(self.hole_d / 2.0 + 1.0)) {
                    no_hole = false;
                    let ring = crate::flatkit::circle(q, self.hole_d / 2.0);
                    g.block(&[(ring.clone(), true)]);
                    add.push(Line::closed(ring, "inside"));
                }
            }
            if l {
                let is = stamp::outline(part);
                let outer: Vec<Vec<XY>> = match part.lines.iter().filter(|l| is(l)).count() {
                    1 => part.lines.iter().filter(|l| is(l)).map(|l| l.pts.clone()).collect(),
                    _ => w.iter().filter_map(|p| p.first()).map(|r| crate::flatkit::tidy(r[..r.len().saturating_sub(1)].to_vec())).collect(),
                };
                let (lines, dots) = adorn::border(&g, &outer, &self.line, self.line_gap);
                no_line &= lines.is_empty() && dots.is_empty();
                g.block(&lines.iter().map(|l| (l.pts.clone(), l.closed)).chain(dots.iter().map(|r| (r.clone(), true))).collect::<Vec<_>>());
                add.extend(lines.into_iter().map(marked));
                add.extend(dots.into_iter().map(|r| Line::closed(r, FILL)));
            }
            if let Some(k) = names.get(i).copied().flatten() {
                let l = digits(k, self.num_h);
                let b = crate::flatkit::span(&vec![l.iter().map(|l| l.pts.clone()).collect()]);
                match adorn::spot(&g, b[2] - b[0], b[3] - b[1], 1.5, 1.5) {
                    Some(q) => {
                        let m = [q[0] - (b[0] + b[2]) / 2.0, q[1] - (b[1] + b[3]) / 2.0];
                        let l: Vec<ScoreLine> = l.into_iter().map(|l| ScoreLine { pts: l.pts.iter().map(|q| [q[0] + m[0], q[1] + m[1]]).collect(), closed: l.closed }).collect();
                        // das Muster hält Abstand zum ganzen Feld, nicht nur zu den Strichen
                        g.block(&[(vec![[b[0] + m[0], b[1] + m[1]], [b[2] + m[0], b[1] + m[1]], [b[2] + m[0], b[3] + m[1]], [b[0] + m[0], b[3] + m[1]]], true)]);
                        g.block(&l.iter().map(|l| (l.pts.clone(), l.closed)).collect::<Vec<_>>());
                        add.extend(l.into_iter().map(marked));
                    }
                    None => no_num = true,
                }
            }
            if p && is_lines(&self.pat) {
                let l = adorn::lines(&g, &self.pat, self.pat_size, self.pat_turn, self.pat_rim, 2.0);
                none &= l.is_empty();
                add.extend(l.into_iter().map(marked));
            } else if p {
                let (at, much) = adorn::spots(&g, self.pat_size, self.pat_web, self.pat_rim, shapes.len(), MAX);
                many |= much;
                none &= at.is_empty() && !much;
                let how = if soft { self.pat_mode.as_str() } else { "cut" };
                for (q, k) in at {
                    for p in &shapes[k] {
                        // ausgeschnitten wird nur der Umriss: was innen stünde, fiele heraus
                        let rings = if how == "cut" { &p[..1] } else { &p[..] };
                        let kind = match how {
                            "cut" => "inside",
                            "line" => LINE,
                            _ => FILL,
                        };
                        add.extend(rings.iter().map(|r| Line::closed(r.iter().map(|v| [q[0] + v[0] * self.pat_size, q[1] + v[1] * self.pat_size]).collect(), kind)));
                    }
                }
            }
            for l in &mut add {
                while l.closed && l.pts.len() > 1 && l.pts[0] == l.pts[l.pts.len() - 1] {
                    l.pts.pop();
                }
            }
            d.out.parts[i].lines.extend(add.iter().cloned());
            d.added.extend(add.into_iter().map(|l| (i, l)));
        }
        for (on, key) in [(none, "ad.warnPat"), (many, "ad.warnMany"), (no_line, "ad.warnLine"), (no_hole, "ad.warnHole"), (no_num, "ad.warnNum")] {
            if on {
                d.out.warn.push(tx.t(key));
            }
        }
        if num {
            let list = legend(&d.out.parts, &names, tx);
            if !list.is_empty() {
                d.out.info.push(tx.tv("ad.infoNum", &[("list", list)]));
            }
        }
    }
}
fn marked(l: ScoreLine) -> Line {
    Line { pts: l.pts, closed: l.closed, mode: LINE }
}

/// was auf einem Teil schon liegt
fn guard(p: &Part, wood: &Multi) -> Guard {
    let is = stamp::outline(p);
    let b = crate::flatkit::span(wood);
    let small = |l: &Line| stamp::box_of(std::slice::from_ref(l)).is_some_and(|q| (q[2] - q[0]) * (q[3] - q[1]) < 0.5 * (b[2] - b[0]) * (b[3] - b[1]));
    let (mut areas, mut lines) = (Vec::new(), Vec::new());
    for l in p.lines.iter().filter(|l| l.pts.len() > 1 && !is(l) && !(l.closed && l.mode == "inside")) {
        match look::role(l.mode, l.closed) {
            look::Role::Area => areas.push(l.pts.clone()),
            // geschlossene Schnitte (Schlitz) und kleine geritzte Umrisse (Buchstaben): auch innen kein Muster
            look::Role::Line if l.closed => areas.push(l.pts.clone()),
            look::Role::Mark if l.closed && small(l) => areas.push(l.pts.clone()),
            _ => lines.push((l.pts.clone(), l.closed)),
        }
    }
    Guard::new(wood, &areas, &lines)
}

/// Nummer je Teil (ab 1); gleiche Teile bekommen dieselbe, Teile ohne Holz keine
fn numbers(parts: &[Part], wood: &[Option<Multi>]) -> Vec<Option<usize>> {
    let mut seen: Vec<(String, [i64; 4], usize)> = Vec::new();
    let round = |v: f64| (v * 10.0).round() as i64;
    parts
        .iter()
        .zip(wood)
        .map(|(p, w)| {
            let w = w.as_ref()?;
            let b = stamp::box_of(&p.lines)?;
            let (x, y) = (round(b[2] - b[0]), round(b[3] - b[1]));
            // auf dem Bett gedreht ist es dasselbe Teil
            let key = [x.min(y), x.max(y), round(stamp::size_of(w) / 10.0), p.lines.len() as i64];
            let k = seen.iter().position(|s| s.0 == p.label && s.1 == key).unwrap_or_else(|| {
                seen.push((p.label.clone(), key, 0));
                seen.len() - 1
            });
            Some(k + 1)
        })
        .collect()
}
/// „1 = Boden, 2 = Seite (2×)“
fn legend(parts: &[Part], names: &[Option<usize>], tx: &Texts) -> String {
    let last = names.iter().flatten().max().copied().unwrap_or(0);
    let mut out: Vec<String> = (1..=last.min(24))
        .filter_map(|k| {
            let i = names.iter().position(|n| *n == Some(k))?;
            let n = names.iter().filter(|n| **n == Some(k)).count();
            let mut name = if parts[i].label.is_empty() { tx.tv("gen.3d.part", &[("n", k.to_string())]) } else { parts[i].label.clone() };
            // heißen verschiedene Teile gleich (alle Platten einer Kiste), hilft nur das Maß weiter
            let same = |j: usize| parts[j].label == parts[i].label;
            if !parts[i].label.is_empty() && names.iter().enumerate().any(|(j, m)| m.is_some() && *m != Some(k) && same(j)) {
                if let Some(b) = stamp::box_of(&parts[i].lines) {
                    let (w, h) = (b[2] - b[0], b[3] - b[1]);
                    let size = format!("{:.0} × {:.0} mm", w.max(h), w.min(h));
                    let all = names.iter().enumerate().all(|(j, m)| m.is_none() || same(j));
                    name = if all { size } else { format!("{name} {size}") };
                }
            }
            Some(if n > 1 { format!("{k} = {name} ({n}×)") } else { format!("{k} = {name}") })
        })
        .collect();
    if last > 24 {
        out.push("…".into());
    }
    out.join(", ")
}
/// Zahl in Einzellinien-Schrift, `h` hoch
fn digits(k: usize, h: f64) -> Vec<ScoreLine> {
    let mut text = k.to_string();
    // 6 und 9 sind auf losen Teilen sonst dasselbe
    if text.chars().all(|c| "0689".contains(c)) {
        text.push('.');
    }
    let t = crate::singleline::trace(&crate::singleline::TextParams { text, height_mm: h, italic: false, align: String::new(), line_spacing: 120.0, letter_spacing: 0.0, width_mm: 0.0 });
    t.loops.into_iter().zip(t.closed).filter(|(l, _)| l.len() > 1).map(|(pts, closed)| ScoreLine { pts, closed }).collect()
}

/// ein Satz in seiner Lage untereinander: Teile „nebeneinander“ kommen in Reihen, die auf das Bett passen. Zweiter Wert: Verschiebung je Teil
pub fn one_set(out: &Out, bed: XY) -> (Option<Out>, Vec<XY>) {
    if out.layout != Layout::Row {
        return (None, Vec::new());
    }
    let boxes: Vec<[f64; 4]> = out.parts.iter().map(|p| stamp::box_of(&p.lines).unwrap_or_default()).collect();
    let wide = boxes.iter().map(|b| b[2] - b[0]).fold(bed[0], f64::max);
    let at = super::boxkit::rows(&boxes.iter().map(|b| (b[2] - b[0], b[3] - b[1])).collect::<Vec<_>>(), super::slat_wall::GAP, wide);
    let by: Vec<XY> = boxes.iter().zip(at).map(|(b, q)| [q[0] - b[0], q[1] - b[1]]).collect();
    let parts = out.parts.iter().zip(&by).map(|(p, d)| moved(p, *d)).collect();
    (Some(Out { parts, layout: Layout::Keep, ..out.clone() }), by)
}
fn moved(p: &Part, d: XY) -> Part {
    Part { lines: p.lines.iter().map(|l| Line { pts: l.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), closed: l.closed, mode: l.mode }).collect(), label: p.label.clone() }
}
/// den ganzen Satz `n`-mal: so viele wie möglich auf ein Bett, dann auf das nächste rechts daneben
pub fn repeat(d: &mut Done, n: usize, bed: XY, tx: &Texts) {
    let all: Vec<Line> = d.out.parts.iter().flat_map(|p| p.lines.iter().cloned()).collect();
    let Some(b) = stamp::box_of(&all) else { return };
    let gap = super::slat_wall::GAP;
    let (w, h, pitch) = (b[2] - b[0], b[3] - b[1], bed[0] + 4.0 * gap);
    let before = tx.tv("sw.warn.bed", &[("n", ((w + gap) / pitch).ceil().max(1.0).to_string())]);
    let beds;
    if w <= bed[0] + 1e-6 && h <= bed[1] + 1e-6 {
        let fit = |l: f64, room: f64| (((room + gap + 1e-6) / (l + gap)).floor() as usize).max(1);
        let (cols, rows) = (fit(w, bed[0]), fit(h, bed[1]));
        let per = cols * rows;
        beds = n.div_ceil(per);
        d.sets = (0..n).map(|k| [(k % per % cols) as f64 * (w + gap) + (k / per) as f64 * pitch, (k % per / cols) as f64 * (h + gap)]).collect();
        let (c, r) = (n.min(cols) as f64, n.min(per).div_ceil(cols) as f64);
        d.out.layout = Layout::Offset([(bed[0] - c * (w + gap) + gap) / 2.0 - b[0], (bed[1] - r * (h + gap) + gap) / 2.0 - b[1]]);
    } else {
        // braucht schon allein mehr als ein Bett
        let m = ((w + gap) / pitch).ceil().max(1.0);
        beds = n * m as usize;
        d.sets = (0..n).map(|k| [k as f64 * m * pitch, 0.0]).collect();
        if !matches!(d.out.layout, Layout::Offset(_)) {
            d.out.layout = Layout::Offset([bed[0] / 2.0 - (b[0] + b[2]) / 2.0, bed[1] / 2.0 - (b[1] + b[3]) / 2.0]);
        }
    }
    let one = std::mem::take(&mut d.out.parts);
    d.out.parts = d.sets.iter().flat_map(|s| one.iter().map(|p| moved(p, *s))).collect();
    if beds > 1 {
        d.out.warn.retain(|t| *t != before);
        d.out.warn.push(tx.tv("sw.warn.bed", &[("n", beds.to_string())]));
    }
    d.out.info.push(tx.tv("ad.infoSets", &[("n", n.to_string()), ("m", d.out.parts.len().to_string())]));
}

// ------------------------------------------------------------------ Karten

/// kleines Bild einer Auswahl (100er-Feld, Y nach oben)
#[derive(Default)]
pub(super) struct Pic {
    edge: Vec<XY>,
    lines: Vec<ScoreLine>,
    tris: Vec<[XY; 3]>,
}
pub(super) fn pics() -> &'static HashMap<&'static str, Pic> {
    static P: OnceLock<HashMap<&'static str, Pic>> = OnceLock::new();
    P.get_or_init(|| {
        let fill = |r: &[Vec<XY>]| look::even_odd(&r.iter().map(Vec::as_slice).collect::<Vec<_>>());
        // Platte in mm, danach auf das 100er-Feld gebracht
        let world = |mm: f64| (crate::flatkit::area_of(crate::flatkit::round_rect(0.0, 0.0, mm, mm, mm * 0.08)), 100.0 / mm);
        let big = |l: Vec<ScoreLine>, k: f64| -> Vec<ScoreLine> { l.into_iter().map(|l| ScoreLine { pts: l.pts.iter().map(|q| [q[0] * k, q[1] * k]).collect(), closed: l.closed }).collect() };
        let zoom = |r: &[Vec<XY>], k: f64| -> Vec<Vec<XY>> { r.iter().map(|r| r.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect() };
        let mut out = HashMap::new();
        let (w, _) = world(100.0);
        let g = Guard::new(&w, &[], &[]);
        for (id, ids, _) in crate::boxpattern::THEMES {
            let t: Vec<Vec<XY>> = ids.iter().filter_map(|s| crate::boxpattern::tile(s)).collect();
            let rings: Vec<Vec<XY>> = adorn::spots(&g, 38.0, 6.0, 2.0, t.len(), 100).0.iter().map(|(q, k)| t[*k].iter().map(|v| [q[0] + 38.0 * v[0], q[1] + 38.0 * v[1]]).collect()).collect();
            out.insert(id, Pic { tris: fill(&rings), ..Default::default() });
        }
        // Flammen, Fenster mit Sprossen (Feuerkorb, Lampe) und „alles gemischt“
        let at = |s: &str, x: f64, y: f64, d: f64| crate::boxpattern::tile(s).unwrap_or_default().iter().map(|v| [x + d * v[0], y + d * v[1]]).collect::<Vec<XY>>();
        let pane = |x: f64, y: f64| vec![[x, y], [x + 34.0, y], [x + 34.0, y + 34.0], [x, y + 34.0]];
        for (id, rings) in [
            ("flames", vec![at("flame", 50.0, 54.0, 84.0), at("flame", 18.0, 30.0, 44.0), at("flame", 82.0, 30.0, 44.0)]),
            ("window", vec![pane(13.0, 13.0), pane(53.0, 13.0), pane(13.0, 53.0), pane(53.0, 53.0)]),
            ("all", vec![at("heart", 27.0, 73.0, 44.0), at("star", 73.0, 73.0, 46.0), at("leaf", 27.0, 27.0, 46.0), at("egg", 73.0, 27.0, 42.0)]),
        ] {
            out.insert(id, Pic { tris: fill(&rings), ..Default::default() });
        }
        for id in adorn::LINES {
            out.insert(id, Pic { lines: adorn::lines(&g, id, if id == "rays" { 12.0 } else { 19.0 }, 0.0, 3.0, 0.0), ..Default::default() });
        }
        let (w, k) = world(26.0);
        let g = Guard::new(&w, &[], &[]);
        for id in adorn::BORDERS {
            let (l, dots) = adorn::border(&g, &[w[0][0][..w[0][0].len() - 1].to_vec()], id, 4.5);
            out.insert(id, Pic { edge: zoom(&w[0], k).remove(0), lines: big(l, k), tris: fill(&zoom(&dots, k)) });
        }
        for id in adorn::HOLES {
            let r: Vec<Vec<XY>> = adorn::holes(&g, id, 4.0, 5.5).into_iter().map(|q| crate::flatkit::circle(q, 2.0)).collect();
            out.insert(id, Pic { edge: zoom(&w[0], k).remove(0), tris: fill(&zoom(&r, k)), ..Default::default() });
        }
        out
    })
}
/// sind das Motive oder Anlässe, zu denen es Bilder gibt?
pub fn are_motifs(opts: &[(String, String)]) -> bool {
    opts.iter().filter(|o| crate::boxpattern::theme(&o.0).is_some()).count() > 4
}
/// Auswahl mit Motiven: kleine Bilder über beide Spalten, der Name steht rechts in der Zeile darüber
pub fn motifs(ui: &mut egui::Ui, id: &str, label: String, v: &mut String, opts: &[(String, String)]) {
    ui.label(label);
    let name = opts.iter().find(|o| o.0 == *v).map(|o| o.1.clone()).unwrap_or_default();
    form::right(ui, |ui| ui.add(egui::Label::new(egui::RichText::new(name).color(TEXT).strong()).truncate()));
    ui.end_row();
    form::wide(ui, id, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            let side = ((form::FULL - 4.0 * 9.0) / 10.0).floor();
            for (k, name) in opts {
                if tile(ui, side, v == k, name, |p, r, c| draw(p, r, c, k)) {
                    *v = k.clone();
                }
            }
        });
    });
}
/// eine Kachel; `true` = angeklickt
fn tile(ui: &mut egui::Ui, side: f32, on: bool, name: &str, paint: impl FnOnce(&egui::Painter, Rect, egui::Color32)) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
    let edge = if on || resp.hovered() || resp.has_focus() { ACCENT } else { BORDER };
    ui.painter().rect(r, 6, if on { ACCENT.gamma_multiply(0.28) } else { BG_PANEL2 }, egui::Stroke::new(if on { 1.6 } else { 1.0 }, edge), egui::StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    paint(&ui.painter_at(r), r.shrink(side * 0.13), if on { TEXT } else { TEXT.gamma_multiply(0.85) });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked()
}
fn draw(p: &egui::Painter, r: Rect, c: egui::Color32, id: &str) {
    let Some(pic) = pics().get(id) else {
        if id == "own" {
            p.text(r.center(), egui::Align2::CENTER_CENTER, "SVG", egui::FontId::proportional(11.0), c);
            return;
        }
        // „keins“
        p.line_segment([r.center() - Vec2::new(r.width() * 0.22, 0.0), r.center() + Vec2::new(r.width() * 0.22, 0.0)], egui::Stroke::new(1.6, MUTED));
        return;
    };
    let k = r.width() / 100.0;
    let at = |q: &XY| egui::pos2(r.left() + q[0] as f32 * k, r.bottom() - q[1] as f32 * k);
    if !pic.edge.is_empty() {
        p.add(egui::Shape::closed_line(pic.edge.iter().map(at).collect(), egui::Stroke::new(1.0, MUTED)));
    }
    for l in &pic.lines {
        let v: Vec<egui::Pos2> = l.pts.iter().map(at).collect();
        p.add(if l.closed { egui::Shape::closed_line(v, egui::Stroke::new(1.0, c)) } else { egui::Shape::line(v, egui::Stroke::new(1.0, c)) });
    }
    let mut m = egui::Mesh::default();
    pic.tris.iter().flatten().for_each(|q| m.colored_vertex(at(q), c));
    m.indices = (0..m.vertices.len() as u32).collect();
    p.add(egui::Shape::mesh(m));
}
/// kurze Reihe Kacheln in der rechten Spalte
fn row(ui: &mut egui::Ui, tx: &Texts, label: &str, v: &mut String, ids: &[&str], prefix: &str) {
    // passt nicht in eine Reihe: Kacheln über beide Spalten
    if ids.len() > 5 {
        let opts: Vec<(String, String)> = std::iter::once(&"none").chain(ids).map(|id| (id.to_string(), tx.t(&format!("{prefix}{id}")))).collect();
        return motifs(ui, label, tx.t(label), v, &opts);
    }
    ui.label(tx.t(label));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for id in std::iter::once(&"none").chain(ids) {
            if tile(ui, 31.0, v == id, &tx.t(&format!("{prefix}{id}")), |p, r, c| draw(p, r, c, id)) {
                *v = id.to_string();
            }
        }
    });
    ui.end_row();
}

impl More {
    /// Karten „Verzieren“ und „Mehrere Stück“. `one` = dieser Generator kann nur ein Stück
    pub fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, now: &Done, mode: &str, one: bool) {
        let soft = soft(mode);
        let per = now.per();
        let opts: Vec<(String, String)> = [("big", "ad.on.big"), ("all", "ad.on.all")]
            .into_iter()
            .map(|(k, t)| (k.to_string(), tx.t(t)))
            .chain(now.out.parts[..per].iter().enumerate().map(|(i, p)| {
                let n = (i + 1).to_string();
                (i.to_string(), if p.label.is_empty() { tx.tv("gen.3d.part", &[("n", n)]) } else { format!("{n} · {}", p.label) })
            }))
            .collect();
        let place = |ui: &mut egui::Ui, id: &str, v: &mut String| {
            if per > 1 {
                super::choose(ui, id, tx.t("ad.on"), v, &opts);
            }
        };
        form::card(ui, tx, "adorn");
        form::note(ui, tx.t("ad.pat"), TEXT, false);
        form::wide(ui, "ad-pat", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                let side = ((form::FULL - 4.0 * 9.0) / 10.0).floor();
                let themes = crate::boxpattern::THEMES.iter().map(|t| (t.0, "box.pat."));
                let lines = adorn::LINES.iter().filter(|_| soft).map(|t| (*t, "ad.pat."));
                for (id, prefix) in std::iter::once(("none", "box.pat.")).chain(themes).chain(lines) {
                    if tile(ui, side, self.pat == id, &tx.t(&format!("{prefix}{id}")), |p, r, c| draw(p, r, c, id)) {
                        self.pat = id.into();
                        self.pat_own.clear();
                    }
                }
                // das gewählte Symbol (über „Als Muster verteilen“)
                let sym = self.pat.strip_prefix(SYM).and_then(tiles::find);
                if sym.is_some() || self.pat == "own" {
                    tile(ui, side, true, &sym.map_or_else(|| tx.t("st.addOwn"), |t| tx.t(&t.key)), |p, r, c| match sym {
                        Some(t) => t.paint(p, r, c),
                        None => {
                            p.text(r.center(), egui::Align2::CENTER_CENTER, "SVG", egui::FontId::proportional(11.0), c);
                        }
                    });
                }
            });
        });
        if self.pat != "none" {
            place(ui, "ad-pat-on", &mut self.pat_on);
            if is_lines(&self.pat) {
                super::num(ui, tx.t("ad.step"), &mut self.pat_size, 2.0, 200.0, 0.5, "mm");
                if !matches!(self.pat.as_str(), "rings") {
                    super::num(ui, tx.t("ng.symRot"), &mut self.pat_turn, -180.0, 180.0, 15.0, "°");
                }
            } else {
                if soft {
                    super::pick(ui, tx, "ad-pat-mode", tx.t("st.mode"), &mut self.pat_mode, &stamp::MODES, "st.mode.");
                }
                super::num(ui, tx.t("box.patSize"), &mut self.pat_size, 2.0, 200.0, 0.5, "mm");
                super::num(ui, tx.t("ad.web"), &mut self.pat_web, 1.0, 100.0, 0.5, "mm");
            }
            super::num(ui, tx.t("ad.rim"), &mut self.pat_rim, 1.0, 200.0, 0.5, "mm");
            if !soft || self.pat_mode == "cut" && !is_lines(&self.pat) {
                super::boxkit::hint(ui, tx.t("ad.cutHint"));
            }
        }
        if soft {
            row(ui, tx, "ad.line", &mut self.line, &adorn::BORDERS, "ad.line.");
            if self.line != "none" {
                place(ui, "ad-line-on", &mut self.line_on);
                super::num(ui, tx.t("ad.rim"), &mut self.line_gap, 1.0, 200.0, 0.5, "mm");
            }
        }
        row(ui, tx, "ad.hole", &mut self.hole, &adorn::HOLES, "ad.hole.");
        if self.hole != "none" {
            place(ui, "ad-hole-on", &mut self.hole_on);
            super::num(ui, tx.t("rnd.d"), &mut self.hole_d, 0.5, 100.0, 0.5, "mm");
            super::num(ui, tx.t("ad.rim"), &mut self.hole_gap, 1.0, 300.0, 0.5, "mm");
        }
        if soft && per > 1 {
            super::check(ui, tx.t("ad.num"), &mut self.num);
            if self.num {
                super::num(ui, tx.t("st.high"), &mut self.num_h, 2.0, 50.0, 0.5, "mm");
                super::boxkit::hint(ui, tx.t("ad.numHint"));
            }
        }
        if !one {
            form::card(ui, tx, "sets");
            super::platelist::count(ui, tx.t("ad.sets"), &mut self.sets, 1, MAX_SETS);
            super::boxkit::hint(ui, tx.t("ad.setsHint"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stamp::Stamps;

    const BED: XY = [600.0, 400.0];
    fn sq(x: f64, y: f64, w: f64, h: f64) -> Vec<XY> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }
    fn plate() -> Out {
        let p = |x: f64, label: &str| Part { lines: vec![Line::closed(sq(x, 0.0, 100.0, 80.0), "outside"), Line::closed(sq(x + 40.0, 30.0, 20.0, 20.0), "inside")], label: label.into() };
        Out { parts: vec![p(0.0, "Seite"), p(110.0, "Seite"), Part { lines: vec![Line::closed(sq(220.0, 0.0, 50.0, 50.0), "outside")], label: "Boden".into() }], layout: Layout::Keep, ..Default::default() }
    }
    fn go(m: More, out: &Out, mode: &str) -> Done {
        let mut s = Stamps::default();
        s.more = m;
        s.finish(out, &Texts::new("de"), mode, BED, false)
    }
    fn more(json: &str) -> More {
        More::read(&format!(r#"{{"adorn":{json}}}"#))
    }

    #[test]
    fn nothing_changes_when_all_is_off() {
        let d = go(More::default(), &plate(), "laser");
        assert_eq!((d.out.parts, d.out.warn.len(), d.out.info.len(), d.added.len(), d.sets.len()), (plate().parts, 0, 0, 0, 0));
        let s = r#"{"b":1,"a":[2]}"#;
        assert_eq!(More::default().with(s.into()), s);
        assert_eq!(more("{}"), More::default());
    }

    #[test]
    fn saved_values_come_back_and_junk_does_not() {
        let m = More { pat: "sym:bear".into(), pat_on: "3".into(), line: "wave".into(), hole: "four".into(), num: true, sets: 7, ..Default::default() };
        let t = m.with(r#"{"w":5}"#.into());
        assert_eq!((More::read(&t), t.contains(r#""w":5"#)), (m, true));
        let m = more(r#"{"pat":"nope","patOn":"-3","patMode":"burn","patSize":1e9,"line":"x","hole":7,"sets":0}"#);
        assert_eq!(m, More::default()); // a wrong kind of value drops the whole field
        let m = more(r#"{"pat":"sym:nope","patOn":"-3","patMode":"burn","patSize":1e9,"line":"x","hole":"y","sets":9999}"#);
        assert_eq!(m, More { pat_size: 200.0, sets: MAX_SETS, ..Default::default() });
        assert_eq!(more(r#"{"pat":"own","patOwn":[[[0,0],[1,1]]]}"#).pat, "none");
    }

    /// the pattern keeps clear of the edge, the window and what else is on the part
    #[test]
    fn pattern_border_holes_and_numbers_keep_out_of_each_others_way() {
        let m = more(r#"{"pat":"circles","patOn":"0","patSize":6,"patWeb":2,"patRim":5,"line":"line","lineOn":"0","lineGap":3,"hole":"four","holeOn":"0","num":true}"#);
        let d = go(m, &plate(), "laser");
        assert!(d.out.warn.is_empty(), "{:?}", d.out.warn);
        let on: Vec<&Line> = d.added.iter().filter(|a| a.0 == 0).map(|a| &a.1).collect();
        assert_eq!(on.iter().filter(|l| l.mode == "inside").count(), 4);
        let dots: Vec<[f64; 4]> = on.iter().filter(|l| l.mode == FILL).filter_map(|l| stamp::box_of(std::slice::from_ref(*l))).collect();
        assert!(dots.len() > 40, "{}", dots.len());
        for b in &dots {
            assert!(b[0] >= 4.98 && b[1] >= 4.98 && b[2] <= 95.02 && b[3] <= 75.02, "{b:?}");
            let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
            let far = [(c[0] - 50.0).abs() - 10.0, (c[1] - 40.0).abs() - 10.0];
            assert!(far[0].max(0.0).hypot(far[1].max(0.0)) > 3.0, "{b:?} on the window");
            for h in on.iter().filter(|l| l.mode == "inside").filter_map(|l| stamp::box_of(std::slice::from_ref(*l))) {
                assert!((c[0] - (h[0] + h[2]) / 2.0).hypot(c[1] - (h[1] + h[3]) / 2.0) > 5.0);
            }
        }
        // both sides are the same part
        assert!(d.out.info[0].contains("1 = Seite (2×), 2 = Boden"), "{:?}", d.out.info);
        // on the largest part means the first of two equal ones
        let d = go(more(r#"{"pat":"love"}"#), &plate(), "laser");
        assert!(!d.added.is_empty() && d.added.iter().all(|a| a.0 == 0));
        // no room: a note, no line
        let d = go(more(r#"{"pat":"love","patOn":"2","patSize":60}"#), &plate(), "laser");
        assert_eq!((d.added.len(), d.out.warn.len()), (0, 1));
    }

    /// plasma and vinyl cutter do not engrave: no lines, no numbers, the pattern becomes holes
    #[test]
    fn plasma_only_cuts() {
        let m = more(r#"{"pat":"love","patOn":"all","line":"double","num":true}"#);
        let d = go(m, &plate(), "plasma");
        assert!(!d.added.is_empty() && d.added.iter().all(|a| a.1.mode == "inside"));
        assert!(go(more(r#"{"pat":"waves"}"#), &plate(), "plotter").added.is_empty());
        // cut out: no loose core
        let d = go(more(r#"{"pat":"sym:bear","patMode":"cut"}"#), &plate(), "laser");
        let r: Vec<&Line> = d.added.iter().map(|a| &a.1).collect();
        assert!(r.len() > 3 && r.iter().all(|a| !r.iter().any(|b| !std::ptr::eq(*a, *b) && stamp::inside(&vec![vec![b.pts.clone()]], a.pts[0]))));
    }

    #[test]
    fn copies_fill_one_bed_and_go_on_with_the_next() {
        // 270 × 80 on 600 × 400: two next to each other, four rows
        let d = go(more(r#"{"sets":10}"#), &plate(), "laser");
        assert_eq!((d.out.parts.len(), d.per(), d.sets.len()), (30, 3, 10));
        let boxes: Vec<[f64; 4]> = d.out.parts.iter().filter_map(|p| stamp::box_of(&p.lines)).collect();
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[..i] {
                assert!(a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3], "{a:?} on {b:?}");
            }
        }
        let Layout::Offset(o) = d.out.layout else { panic!() };
        let on = |k: usize| boxes[k * 3..k * 3 + 3].iter().all(|b| b[0] + o[0] >= -1e-6 && b[1] + o[1] >= -1e-6 && b[2] + o[0] <= BED[0] + 1e-6 && b[3] + o[1] <= BED[1] + 1e-6);
        assert!((0..8).all(on) && !on(8));
        assert!(d.out.warn.iter().any(|w| w.contains('2')), "{:?}", d.out.warn);
        // the numbers are the same on each copy, the list counts one set
        let d = go(more(r#"{"sets":2,"num":true}"#), &plate(), "laser");
        assert!(d.out.info[0].contains("(2×)"), "{:?}", d.out.info);
        // pictures come along
        let pic = std::sync::Arc::new(crate::picture::Loaded { img: crate::picture::Rgba { w: 1, h: 1, px: vec![255; 4] } });
        let im = super::super::ImgPlace { part: 1, name: String::new(), pic, w: 9.0, x: 5.0, y: 6.0, mask: None };
        let l = d.images(vec![im]);
        assert_eq!((l.len(), l[1].part, l[1].x - l[0].x), (2, 4, d.sets[1][0]));
    }

    /// every generator: all of it at once finds its place, what was there stays as it was, and it is stored
    #[test]
    fn every_generator_can_be_decorated() {
        let tx = Texts::new("de");
        let gens = super::super::all();
        let todo: Vec<&Box<dyn super::super::Generator>> = gens.iter().filter(|g| stamp::allowed_more(g.key())).collect();
        for g in todo {
            let c = super::super::Ctx { tx: &tx, bed: BED, mode: "laser", tool_d: None };
            let out = g.build(&c);
            for json in [r#"{"pat":"love","patOn":"all","line":"dash","lineOn":"all","hole":"two","num":true,"sets":2}"#, r#"{"pat":"waves","patOn":"all","patSize":8}"#, r#"{"pat":"sea","patMode":"cut","patSize":12}"#] {
                let m = more(json);
                let d = go(m.clone(), &out, "laser");
                let per = out.parts.len();
                assert_eq!(d.out.parts.len(), per * m.sets, "{}", g.key());
                for (i, (a, b)) in out.parts.iter().zip(&d.out.parts).enumerate() {
                    assert!(b.lines.len() >= a.lines.len(), "{} {i}", g.key());
                    if m.sets == 1 {
                        assert_eq!(a.lines[..], b.lines[..a.lines.len()], "{} {i}", g.key());
                    }
                }
                // nothing is off its part
                for (i, l) in &d.added {
                    assert!(l.pts.len() > 1 && l.pts.iter().flatten().all(|v| v.is_finite()), "{} {i}", g.key());
                }
                if d.added.is_empty() {
                    println!("{} {json}: {:?}", g.key(), d.out.warn);
                }
                assert_eq!(More::read(&m.with(g.save())), m, "{}", g.key());
            }
        }
    }
}
