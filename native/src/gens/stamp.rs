//! SYMBOLE AUF DEM TEIL: Jeder Generator (außer Namen, QR-Code und Testkarten) hat eine Karte „Symbole und Text“. Ein Klick
//! legt das Symbol, einen Text oder eine eigene Zeichnung an die freieste Stelle des größten Teils; in der flachen Vorschau
//! wird es gezogen, ausgewählt, in Größe und Drehung geändert. Gerechnet wird NACH dem Generator: die Linien kommen zu den
//! fertigen Teilen dazu, ohne Symbole bleibt jedes Ergebnis Zeichen für Zeichen wie vorher.
//! Muster, Zierlinie, Löcher, Nummern und mehrere Stück kommen danach (`more.rs`).
//!
//! Ein Symbol hängt an einem Teil (Nummer) und liegt dort in Anteilen der Breite und Höhe: ändert sich das Maß, wandert es
//! mit. Gravuren enden am Rand des Teils, Ausschnitte lassen `BRIDGE` mm stehen und verlieren ihre Löcher (sonst fiele der
//! Kern heraus). Gespeichert wird im Feld `stamps` der Generator-Werte – nur wenn es Symbole gibt.
use super::tiles::{self, Pick};
use super::more::More;
use super::{form, look, Layers, Line, Out, Part, XY};
use crate::nameconnect::ScoreLine;
use crate::polyclip::{self, Multi, Op};
use crate::texts::Texts;
use crate::theme;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Feld in den gespeicherten Werten
pub const FIELD: &str = "stamps";
/// so viel bleibt zwischen Ausschnitt und Rand stehen (mm)
const BRIDGE: f64 = 1.5;
pub const MODES: [&str; 3] = ["fill", "line", "cut"];
/// Bahn-Arten der Gravuren (`place_all_by` gibt ihnen eigene Ebenen, auch wo der Generator sonst nur schneidet)
pub const FILL: &str = "stampFill";
pub const LINE: &str = "stampLine";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    pub id: String,
    /// Nummer des Teils
    pub part: usize,
    /// Mitte in Anteilen der Breite und Höhe des Teils
    pub x: f64,
    pub y: f64,
    /// längere Seite in mm
    pub size: f64,
    pub rot: f64,
    pub flip: bool,
    pub mode: String,
    /// Text (`id` = TEXT); `size` ist dann die Höhe der Großbuchstaben
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    /// eigene Zeichnung (`id` = OWN): geschlossene Konturen, Y nach oben
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<Vec<XY>>,
}
impl Default for Stamp {
    fn default() -> Self {
        Stamp { id: String::new(), part: 0, x: 0.5, y: 0.5, size: 20.0, rot: 0.0, flip: false, mode: "fill".into(), text: String::new(), font: String::new(), bold: false, own: Vec::new() }
    }
}
pub const TEXT: &str = "text";
pub const OWN: &str = "own";
/// so hoch rechnet `build3d::Words` die Großbuchstaben
const CAPS: f64 = 40.0;

/// Generatoren ohne diese Karte: eigene Symbole, Code, Karten mit fester Aufteilung
pub fn allowed(key: &str) -> bool {
    !matches!(key, "nameGen" | "qrCode" | "testCard" | "materialTest")
}
/// … und ohne „Verzieren“ und „Mehrere Stück“
pub fn allowed_more(key: &str) -> bool {
    !matches!(key, "qrCode" | "testCard" | "materialTest")
}

/// Symbole aus gespeicherten Werten (Unbekanntes fällt weg)
pub fn read(saved: &str) -> Vec<Stamp> {
    let v: Value = serde_json::from_str(saved).unwrap_or(Value::Null);
    let list = v.get(FIELD).and_then(Value::as_array).cloned().unwrap_or_default();
    list.into_iter()
        .filter_map(|s| serde_json::from_value::<Stamp>(s).ok())
        .filter(|s| (tiles::find(&s.id).is_some() || s.id == TEXT || s.id == OWN && fits(&s.own)) && [s.x, s.y, s.size, s.rot].iter().all(|v| v.is_finite()))
        .map(|s| Stamp { x: s.x.clamp(0.0, 1.0), y: s.y.clamp(0.0, 1.0), size: s.size.clamp(2.0, 2000.0), mode: if MODES.contains(&s.mode.as_str()) { s.mode } else { "fill".into() }, text: s.text.chars().take(60).collect(), ..s })
        .take(200)
        .collect()
}
/// eigene Zeichnung aus einer Datei oder aus gespeicherten Werten: höchstens so viel wie `name_gen::svg_rings` liefert
pub fn fits(own: &[Vec<XY>]) -> bool {
    (1..=200).contains(&own.len()) && own.iter().all(|r| (3..=800).contains(&r.len()) && r.iter().flatten().all(|v| v.is_finite() && v.abs() < 1e6)) && size_of(&own_area(own)) > 0.0
}
/// Konturen → Fläche (gerade/ungerade: was innen liegt, ist ein Loch)
pub fn own_area(own: &[Vec<XY>]) -> Multi {
    let l: Vec<Multi> = own.iter().filter(|r| r.len() > 2).map(|r| vec![vec![r.clone()]]).collect();
    match l.len() {
        0 => Vec::new(),
        1 => l.into_iter().next().unwrap_or_default(),
        _ => op(Op::Xor, &l),
    }
}
/// Werte mit den Symbolen darin; ohne Symbole unverändert
pub fn with(saved: String, list: &[Stamp]) -> String {
    if list.is_empty() {
        return saved;
    }
    match serde_json::from_str::<Value>(&saved) {
        Ok(Value::Object(mut o)) => {
            o.insert(FIELD.into(), serde_json::to_value(list).unwrap_or(Value::Null));
            Value::Object(o).to_string()
        }
        _ => saved,
    }
}

pub fn box_of(lines: &[Line]) -> Option<[f64; 4]> {
    let b = lines.iter().flat_map(|l| &l.pts).filter(|q| q[0].is_finite() && q[1].is_finite()).fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| {
        [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]
    });
    (b[2] - b[0] > 0.0 && b[3] - b[1] > 0.0).then_some(b)
}
pub fn op(o: Op, l: &[Multi]) -> Multi {
    if l[0].is_empty() {
        return if o == Op::Union { l[1..].iter().find(|m| !m.is_empty()).cloned().unwrap_or_default() } else { Vec::new() };
    }
    polyclip::run(o, l).unwrap_or_default()
}
pub fn size_of(m: &Multi) -> f64 {
    let ring = |r: &Vec<XY>| (0..r.len()).map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1]).sum::<f64>().abs() / 2.0;
    m.iter().map(|p| ring(&p[0]) - p[1..].iter().map(ring).sum::<f64>()).sum()
}
pub fn inside(m: &Multi, q: XY) -> bool {
    let mut on = false;
    for r in m.iter().flatten() {
        let mut j = r.len().wrapping_sub(1);
        for i in 0..r.len() {
            let (a, b) = (r[j], r[i]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                on = !on;
            }
            j = i;
        }
    }
    on
}
/// zu welcher Linie gehört der Umriss eines Teils? Mit `outside` ist es klar, sonst sind es die geschlossenen Schnitte
pub fn outline(p: &Part) -> impl Fn(&Line) -> bool {
    let plain = !p.lines.iter().any(|l| l.closed && l.pts.len() > 2 && l.mode == "outside");
    let loose = plain && !p.lines.iter().any(|l| l.mode == "inside");
    move |l| l.closed && l.pts.len() > 2 && if plain { loose && look::role(l.mode, true) == look::Role::Line } else { l.mode == "outside" }
}
/// Holz eines Teils (Umriss ohne Löcher); `None`, wenn es nur aus Löchern oder Linien besteht
pub fn body(p: &Part) -> Option<Multi> {
    let ring = |l: &Line| -> Multi { vec![vec![l.pts.clone()]] };
    let is = outline(p);
    let out: Vec<Multi> = p.lines.iter().filter(|l| is(l)).map(ring).collect();
    if out.is_empty() {
        return None;
    }
    let solid = op(Op::Union, &out);
    let holes: Vec<Multi> = p.lines.iter().filter(|l| l.closed && l.pts.len() > 2 && l.mode == "inside").map(ring).collect();
    Some(if holes.is_empty() { solid } else { op(Op::Difference, &[vec![solid], holes].concat()) }).filter(|m| !m.is_empty())
}
/// Fläche und einzelne Striche (Schrift nur aus Strichen), noch ohne Lage. Beim Ausschneiden halten Stege die Mitte von O und A
fn drawn(s: &Stamp, tx: &Texts, warn: &mut Vec<String>) -> (Multi, Vec<ScoreLine>) {
    match s.id.as_str() {
        TEXT if s.text.trim().is_empty() => Default::default(),
        TEXT => {
            let font = if s.font.is_empty() { crate::textshape::FALLBACK_FONT } else { &s.font };
            let t = super::orn::trace_wide(tx, s.text.trim(), font, s.bold, 130.0, [CAPS, 0.0], warn);
            if s.mode != "cut" {
                return (t.area, t.lines);
            }
            if t.area.is_empty() && !t.lines.is_empty() {
                warn.push(tx.t("osg.warnLines"));
            }
            (bridged(t.area, (s.size * 0.08).clamp(1.2, 4.0) * CAPS / s.size), vec![])
        }
        OWN => (own_area(&s.own), vec![]),
        id => (tiles::area(id), vec![]),
    }
}
/// Schrift zum Ausschneiden: Stege (`link` breit), damit nichts herausfällt
fn bridged(a: Multi, link: f64) -> Multi {
    use crate::flatkit::{rect, span};
    if a.iter().all(|p| p.len() < 2) {
        return a;
    }
    let b = span(&a);
    let frame = rect(b[0] - CAPS, b[1] - CAPS, b[2] + CAPS, b[3] + CAPS);
    match crate::letterstencil::hold(op(Op::Difference, &[frame.clone(), a.clone()]), link, true, CAPS * 1.5) {
        Ok((plate, _, _)) => op(Op::Difference, &[frame, plate]),
        Err(_) => a,
    }
}
/// Symbol an seiner Stelle (mm, im Teil mit dem Rahmen `b`)
fn at_place(s: &Stamp, b: [f64; 4], (m, l): (Multi, Vec<ScoreLine>)) -> (Multi, Vec<ScoreLine>) {
    let all = m.iter().flatten().flatten().chain(l.iter().flat_map(|l| &l.pts));
    let e = all.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |e, q| [e[0].min(q[0]), e[1].min(q[1]), e[2].max(q[0]), e[3].max(q[1])]);
    let k = if s.id == TEXT { s.size / CAPS } else { s.size / (e[2] - e[0]).max(e[3] - e[1]).max(1e-9) };
    let (sn, cs) = s.rot.to_radians().sin_cos();
    let c = [b[0] + s.x * (b[2] - b[0]), b[1] + s.y * (b[3] - b[1])];
    let f = |q: &XY| {
        let (mut x, y) = ((q[0] - (e[0] + e[2]) / 2.0) * k, (q[1] - (e[1] + e[3]) / 2.0) * k);
        if s.flip {
            x = -x;
        }
        [c[0] + x * cs - y * sn, c[1] + x * sn + y * cs]
    };
    (m.iter().map(|p| p.iter().map(|r| r.iter().map(f).collect()).collect()).collect(), l.iter().map(|l| ScoreLine { pts: l.pts.iter().map(f).collect(), closed: l.closed }).collect())
}
/// Umriss eines Strichs zum Anfassen (1 mm um die Schrift herum als Rechteck)
fn frame_of(l: &[ScoreLine]) -> Multi {
    let b = crate::flatkit::span(&vec![l.iter().map(|l| l.pts.clone()).collect()]);
    if b[2] < b[0] { Vec::new() } else { vec![vec![vec![[b[0] - 1.0, b[1] - 1.0], [b[2] + 1.0, b[1] - 1.0], [b[2] + 1.0, b[3] + 1.0], [b[0] - 1.0, b[3] + 1.0]]]] }
}
/// `a` ohne alles, was näher als `d` am Rand von `solid` liegt
fn keep_off(a: &Multi, solid: &Multi, d: f64) -> Multi {
    let b = a.iter().flatten().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
    let pad = d * 3.0 + 1.0;
    let near: Multi = vec![vec![vec![[b[0] - pad, b[1] - pad], [b[2] + pad, b[1] - pad], [b[2] + pad, b[3] + pad], [b[0] - pad, b[3] + pad]]]];
    let air = op(Op::Difference, &[near, solid.clone()]);
    if air.is_empty() {
        return a.clone();
    }
    op(Op::Difference, &[a.clone(), crate::nameconnect::grow(&air, d, true)])
}

/// die Symbole eines Generators samt Auswahl in der Vorschau
#[derive(Default)]
pub struct Stamps {
    pub list: Vec<Stamp>,
    /// Muster, Zierlinie, Löcher, Nummern, mehrere Stück
    pub more: More,
    pub sel: Option<usize>,
    /// gezogenes Symbol, Anfang in mm
    drag: Option<(usize, XY)>,
    /// Knopf in der Vorschau: zur Karte rollen
    jump: bool,
    /// in der letzten SVG-Datei war keine geschlossene Form
    own_none: bool,
}

/// Ergebnis mit Symbolen
#[derive(Clone, Default)]
pub struct Done {
    pub out: Out,
    /// ganzer Umriss jedes Symbols (Auswahl und Ziehen)
    pub shown: Vec<Multi>,
    /// was dazugekommen ist: Nummer des Teils, Linie
    pub added: Vec<(usize, Line)>,
    /// mehrere Stück: wohin jeder Satz geschoben ist (leer = ein Stück) und wohin vorher jedes Teil eines Satzes
    pub sets: Vec<XY>,
    pub laid: Vec<XY>,
}
impl Done {
    /// Teile in einem Satz
    pub fn per(&self) -> usize {
        self.out.parts.len() / self.sets.len().max(1)
    }
    /// Bilder des Generators zu allen Sätzen
    pub fn images(&self, list: Vec<super::ImgPlace>) -> Vec<super::ImgPlace> {
        if self.sets.is_empty() {
            return list;
        }
        let per = self.per();
        let put = |k: usize, s: &XY, im: &super::ImgPlace| {
            let q = self.laid.get(im.part).copied().unwrap_or_default();
            let d = [s[0] + q[0], s[1] + q[1]];
            super::ImgPlace { part: im.part + k * per, x: im.x + d[0], y: im.y + d[1], mask: im.mask.as_ref().map(|m| m.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()), ..im.clone() }
        };
        self.sets.iter().enumerate().flat_map(|(k, s)| list.iter().map(move |im| put(k, s, im))).collect()
    }
}

impl Stamps {
    pub fn set(&mut self, list: Vec<Stamp>) {
        *self = Stamps { list, ..Default::default() };
    }
    /// alles aus den gespeicherten Werten des Generators `key`
    pub fn load(&mut self, key: &str, saved: &str) {
        self.set(if allowed(key) { read(saved) } else { Vec::new() });
        self.more = if allowed_more(key) { More::read(saved) } else { More::default() };
    }
    /// die Werte des Generators und alles von hier; ohne etwas davon unverändert
    pub fn saved(&self, values: String) -> String {
        self.more.with(with(values, &self.list))
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.more.is_plain()
    }
    pub fn cache_key(&self) -> String {
        if self.is_empty() { String::new() } else { self.saved("{}".into()) }
    }
    /// wird etwas graviert (nicht nur ausgeschnitten)?
    pub fn burns(&self) -> bool {
        self.list.iter().any(|s| s.mode != "cut") || self.more.burns()
    }

    /// Symbole, dann Verzierung und mehrere Stück in die fertigen Teile rechnen. `one` = nur ein Stück
    pub fn finish(&self, out: &Out, tx: &Texts, mode: &str, bed: XY, one: bool) -> Done {
        let n = if one { 1 } else { self.more.sets };
        let (base, laid) = if n > 1 { super::more::one_set(out, bed) } else { (None, Vec::new()) };
        let mut d = self.apply(base.as_ref().unwrap_or(out), tx);
        self.more.apply(&mut d, tx, mode);
        if n > 1 {
            super::more::repeat(&mut d, n, bed, tx);
            d.laid = laid;
        }
        d
    }
    /// Symbole in die fertigen Teile rechnen
    pub fn apply(&self, out: &Out, tx: &Texts) -> Done {
        let mut d = Done { out: out.clone(), shown: vec![Vec::new(); self.list.len()], ..Default::default() };
        let mut notes: Vec<String> = Vec::new();
        let (mut gone, mut edge, mut over) = (false, false, false);
        for (pi, part) in out.parts.iter().enumerate().filter(|(i, _)| self.list.iter().any(|s| s.part == *i)) {
            let Some(b) = box_of(&part.lines) else { continue };
            let solid = body(part);
            let mut add: Vec<Line> = Vec::new();
            // schon gravierte Flächen: nicht zweimal, sonst höbe sich beides auf
            let old: Vec<Multi> = part.lines.iter().filter(|l| look::role(l.mode, l.closed) == look::Role::Area).map(|l| vec![vec![l.pts.clone()]]).collect();
            let mut busy = match old.len() {
                0 => Vec::new(),
                1 => old[0].clone(),
                _ => op(Op::Xor, &old),
            };
            let mut cuts: Multi = Vec::new();
            for (k, s) in self.list.iter().enumerate().filter(|(_, s)| s.part == pi) {
                let (mut a, strokes) = at_place(s, b, drawn(s, tx, &mut notes));
                if s.mode == "cut" {
                    a.iter_mut().for_each(|p| p.truncate(1));
                }
                d.shown[k] = if a.is_empty() { frame_of(&strokes) } else { a.clone() };
                if !strokes.is_empty() {
                    let kept = solid.as_ref().map_or_else(|| strokes.clone(), |w| crate::adorn::Guard::new(w, &[], &[]).clipped(&strokes));
                    let total = |l: &[ScoreLine]| l.iter().map(|l| l.pts.windows(2).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum::<f64>()).sum::<f64>();
                    edge |= total(&kept) < total(&strokes) * 0.995;
                    add.extend(kept.into_iter().map(|l| Line { pts: l.pts, closed: l.closed, mode: LINE }));
                }
                let want = size_of(&a);
                if let Some(w) = &solid {
                    a = if s.mode == "cut" { keep_off(&op(Op::Intersection, &[a, w.clone()]), w, BRIDGE) } else { op(Op::Intersection, &[a, w.clone()]) };
                }
                edge |= size_of(&a) < want * 0.995;
                match s.mode.as_str() {
                    "cut" => {
                        over |= part.lines.iter().any(|l| look::role(l.mode, l.closed) != look::Role::Body && l.pts.iter().any(|q| inside(&a, *q)));
                        cuts = op(Op::Union, &[cuts, a]);
                    }
                    "line" => add.extend(a.into_iter().flatten().map(|r| Line::closed(r, LINE))),
                    _ => {
                        if !busy.is_empty() {
                            a = op(Op::Difference, &[a, busy.clone()]);
                        }
                        add.extend(a.iter().flatten().map(|r| Line::closed(r.clone(), FILL)));
                        busy = op(Op::Union, &[busy, a]);
                    }
                }
            }
            // ausgeschnitten wird nur der Umriss: was innen stünde, fiele heraus
            add.extend(cuts.into_iter().filter_map(|p| p.into_iter().next()).map(|r| Line::closed(r, "inside")));
            for l in &mut add {
                l.pts.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-4);
                while l.pts.len() > 1 && (l.pts[0][0] - l.pts[l.pts.len() - 1][0]).hypot(l.pts[0][1] - l.pts[l.pts.len() - 1][1]) < 1e-4 {
                    l.pts.pop();
                }
            }
            add.retain(|l| l.pts.len() > if l.closed { 2 } else { 1 });
            d.out.parts[pi].lines.extend(add.iter().cloned());
            d.added.extend(add.into_iter().map(|l| (pi, l)));
        }
        // ein Text ohne Buchstaben ist kein Fehler
        gone |= d.shown.iter().zip(&self.list).any(|(m, s)| m.is_empty() && (s.id != TEXT || s.part >= out.parts.len()));
        notes.dedup();
        d.out.warn.extend(notes);
        for (on, key) in [(gone, "st.warnGone"), (edge, "st.warnEdge"), (over, "st.warnOver")] {
            if on {
                d.out.warn.push(tx.t(key));
            }
        }
        d
    }

    /// neues Symbol an die freieste Stelle des größten Teils, so groß, dass es dort hineinpasst
    pub fn add(&mut self, id: &str, now: &Out, mode: &str) {
        self.put(Stamp { id: id.into(), mode: mode.into(), ..Default::default() }, 1.0, now);
    }
    /// neuer Text, möglichst groß
    pub fn add_text(&mut self, text: &str, now: &Out, mode: &str, tx: &Texts) {
        let s = Stamp { id: TEXT.into(), text: text.into(), mode: mode.into(), ..Default::default() };
        let b = crate::flatkit::span(&drawn(&Stamp { mode: "fill".into(), ..s.clone() }, tx, &mut Vec::new()).0);
        self.put(s, if b[2] > b[0] { ((b[2] - b[0]) / CAPS).max(1.0) } else { 4.0 }, now);
    }
    /// `long` = wie viel breiter als hoch: dafür wird die Breite gestaucht gemessen
    fn put(&mut self, new: Stamp, long: f64, now: &Out) {
        let boxes: Vec<Option<[f64; 4]>> = now.parts.iter().map(|p| box_of(&p.lines)).collect();
        let area = |i: usize| boxes[i].map_or(0.0, |b| (b[2] - b[0]) * (b[3] - b[1]) * if body(&now.parts[i]).is_some() { 1e6 } else { 1.0 });
        // bei gleich großen Teilen das erste; ist ein Symbol gewählt, dessen Teil
        let part = self.sel.and_then(|k| self.list.get(k)).map(|s| s.part).filter(|p| *p < boxes.len()).or_else(|| (0..boxes.len()).rev().max_by(|&a, &b| area(a).total_cmp(&area(b))));
        let Some((part, b)) = part.and_then(|p| Some((p, boxes[p]?))) else { return };
        let solid = body(&now.parts[part]);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let flat = |q: XY| [q[0] / long, q[1]];
        let seg: Vec<(XY, XY)> = now.parts[part]
            .lines
            .iter()
            .flat_map(|l| (0..if l.closed { l.pts.len() } else { l.pts.len().saturating_sub(1) }).map(move |i| (flat(l.pts[i]), flat(l.pts[(i + 1) % l.pts.len()]))))
            .collect();
        let full: Vec<Multi> = now.parts[part].lines.iter().filter(|l| look::role(l.mode, l.closed) == look::Role::Area).map(|l| vec![vec![l.pts.clone()]]).collect();
        let free = |q: XY| {
            seg.iter()
                .map(|(a, c)| {
                    let d = [c[0] - a[0], c[1] - a[1]];
                    let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
                    (q[0] - a[0] - d[0] * t).hypot(q[1] - a[1] - d[1] * t)
                })
                .fold(f64::INFINITY, f64::min)
        };
        const N: usize = 30;
        let mut best = ([0.5, 0.5], 0.0);
        for i in 1..N {
            for j in 1..N {
                let f = [i as f64 / N as f64, j as f64 / N as f64];
                let q = [b[0] + f[0] * w, b[1] + f[1] * h];
                if solid.as_ref().is_some_and(|s| !inside(s, q)) || full.iter().filter(|m| inside(m, q)).count() % 2 == 1 {
                    continue;
                }
                // bei fast gleich viel Platz lieber in die Mitte
                let d = free(flat(q)) * (1.0 - 0.06 * (f[0] - 0.5).hypot(f[1] - 0.5));
                if d > best.1 {
                    best = (f, d);
                }
            }
        }
        let size = (best.1 * if new.id == TEXT { 1.2 } else { 1.35 }).min(w.min(h) * 0.6).clamp(4.0, 120.0);
        self.list.push(Stamp { part, x: best.0[0], y: best.0[1], size: (size * 2.0).round() / 2.0, ..new });
        self.sel = Some(self.list.len() - 1);
    }

    /// Karte mit Kacheln und den Feldern des gewählten Symbols
    pub fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, now: &Out, mode: &str) {
        form::card(ui, tx, "symbols");
        if std::mem::take(&mut self.jump) {
            ui.scroll_to_cursor(Some(egui::Align::Center));
        }
        // Plasma und Schneideplotter gravieren nicht
        let last = self.sel.and_then(|i| self.list.get(i)).or(self.list.last()).map(|s| s.mode.clone());
        let how = last.unwrap_or_else(|| if matches!(mode, "plasma" | "plotter") { "cut" } else { "fill" }.into());
        if let Some(Pick::Id(id)) = form::wide(ui, "stamps", |ui| tiles::picker(ui, tx, false)) {
            self.add(&id, now, &how);
        }
        let (text, own) = form::wide(ui, "stamps-more", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = form::GAP;
                let size = egui::vec2(form::COL, 26.0);
                (ui.add_sized(size, egui::Button::new(tx.t("st.addText"))).clicked(), ui.add_sized(size, egui::Button::new(tx.t("st.addOwn"))).on_hover_text(tx.t("ng.ownSym")).clicked())
            })
            .inner
        });
        if text {
            self.add_text(&tx.t("st.textNew"), now, &how, tx);
        }
        if own {
            if let Some(file) = super::name_gen::pick_svg() {
                self.add_own(&file, now, &how);
            }
        }
        if self.own_none {
            form::note(ui, tx.t("ng.ownNone"), theme::WARNING, false);
        }
        self.sel = self.sel.filter(|&i| i < self.list.len());
        let Some(i) = self.sel else {
            super::boxkit::hint(ui, tx.t("st.hint"));
            return;
        };
        let s = &mut self.list[i];
        super::pick(ui, tx, "st-mode", tx.t("st.mode"), &mut s.mode, &MODES, "st.mode.");
        if s.id == TEXT {
            super::deco_text(ui, tx, tx.t("st.text"), &mut s.text, 60, &tx.t("st.textNew"));
            if s.font.is_empty() {
                s.font = crate::textshape::FALLBACK_FONT.into();
            }
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "st-font", &mut s.font);
            ui.end_row();
            super::check(ui, tx.t("text.bold"), &mut s.bold);
        }
        super::num(ui, tx.t(if s.id == TEXT { "st.high" } else { "ng.symSize" }), &mut s.size, 2.0, 2000.0, 0.5, "mm");
        super::num(ui, tx.t("ng.symRot"), &mut s.rot, -360.0, 360.0, 15.0, "°");
        super::check(ui, tx.t("st.flip"), &mut s.flip);
        // dasselbe Symbol noch einmal: als Muster über das ganze Teil
        let mut spread = false;
        if s.id == TEXT {
            ui.label("");
        } else {
            spread = ui.add_sized([form::COL, 24.0], egui::Button::new(tx.t("st.spread"))).on_hover_text(tx.t("st.spreadTip")).clicked();
        }
        let gone = form::right(ui, |ui| ui.button(tx.t("ng.symDel")).clicked());
        ui.end_row();
        if gone || spread {
            let s = self.list.remove(i);
            self.sel = None;
            if spread {
                self.more.spread(&s);
            }
        }
        super::boxkit::hint(ui, tx.t("ng.symHint"));
    }

    /// eigene Zeichnung aus dem Inhalt einer SVG-Datei
    fn add_own(&mut self, file: &str, now: &Out, mode: &str) {
        let own = super::name_gen::svg_rings(file);
        self.own_none = !fits(&own);
        if !self.own_none {
            self.put(Stamp { id: OWN.into(), own, mode: mode.into(), ..Default::default() }, 1.0, now);
        }
    }

    fn hit(&self, d: &Done, q: XY) -> Option<usize> {
        (0..d.shown.len().min(self.list.len())).rev().find(|&i| inside(&d.shown[i], q))
    }
    /// gehört die Maus gerade einem Symbol?
    pub fn takes(&self, d: &Done, r: &egui::Response, m: &look::MapMm) -> bool {
        self.drag.is_some() || r.ctx.input(|i| i.pointer.press_origin()).is_some_and(|q| self.hit(d, m.mm(q)).is_some())
    }
    /// anklicken = auswählen, ziehen = verschieben (auch auf ein anderes Teil)
    pub fn overlay(&mut self, d: &Done, p: &egui::Painter, r: &egui::Response, m: &look::MapMm) {
        if r.drag_started_by(egui::PointerButton::Primary) {
            let at = r.ctx.input(|i| i.pointer.press_origin()).map(|q| m.mm(q));
            self.drag = at.and_then(|q| self.hit(d, q).map(|i| (i, q)));
        } else if r.clicked() {
            self.sel = r.interact_pointer_pos().and_then(|q| self.hit(d, m.mm(q)));
        }
        let here = r.hover_pos().or(r.interact_pointer_pos()).map(|q| m.mm(q));
        let mut by = [0.0, 0.0];
        if let Some((i, a)) = self.drag {
            self.sel = Some(i);
            if let Some(q) = here {
                by = [q[0] - a[0], q[1] - a[1]];
            }
            if r.drag_stopped() {
                self.drag = None;
                self.shift(i, by, d);
                return;
            }
            if !r.dragged() {
                self.drag = None;
            }
        }
        if self.drag.is_some() || here.is_some_and(|q| self.hit(d, q).is_some()) {
            r.ctx.set_cursor_icon(egui::CursorIcon::Move);
        }
        let Some(area) = self.sel.and_then(|i| d.shown.get(i)) else { return };
        let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(0x4e, 0xa8, 0xff));
        for ring in area.iter().flatten().filter(|r| r.len() > 2) {
            let mut v: Vec<egui::Pos2> = ring.iter().map(|q| m.to([q[0] + by[0], q[1] + by[1]])).collect();
            v.push(v[0]);
            p.extend(egui::Shape::dashed_line(&v, stroke, 5.0, 3.0));
        }
    }
    /// Symbol `i` um `by` mm verschieben; liegt seine Mitte dann über einem anderen Teil, gehört es dorthin
    fn shift(&mut self, i: usize, by: XY, d: &Done) {
        let out = &d.out;
        let Some(s) = self.list.get_mut(i) else { return };
        let boxes: Vec<Option<[f64; 4]>> = out.parts.iter().map(|p| box_of(&p.lines)).collect();
        let Some(Some(b)) = boxes.get(s.part).copied() else { return };
        let c = [b[0] + s.x * (b[2] - b[0]) + by[0], b[1] + s.y * (b[3] - b[1]) + by[1]];
        let over = |k: usize| body(&out.parts[k]).map_or_else(|| boxes[k].is_some_and(|b| c[0] >= b[0] && c[0] <= b[2] && c[1] >= b[1] && c[1] <= b[3]), |m| inside(&m, c));
        let mut to = s.part;
        if !over(to) {
            if let Some(k) = (0..boxes.len()).find(|&k| k != to && boxes[k].is_some() && over(k)) {
                to = k;
            }
        }
        let Some(Some(b)) = boxes.get(to).copied() else { return };
        // auf einem zweiten Stück: dasselbe Teil im ersten
        s.part = to % d.per().max(1);
        s.x = ((c[0] - b[0]) / (b[2] - b[0])).clamp(0.0, 1.0);
        s.y = ((c[1] - b[1]) / (b[3] - b[1])).clamp(0.0, 1.0);
    }

    /// Knopf „Symbol“ oben links in der Zeichenfläche: rollt zur Karte
    pub fn button(&mut self, ui: &mut egui::Ui, rect: egui::Rect, tx: &Texts) {
        let g = ui.painter().layout_no_wrap(tx.t("st.add"), egui::FontId::proportional(12.5), egui::Color32::PLACEHOLDER);
        let r = egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 10.0), egui::vec2(g.size().x + 44.0, 30.0));
        let resp = ui.interact(r, ui.scope_id().with("stamp-button"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = tx.t("st.add");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let edge = if resp.hovered() || resp.has_focus() { theme::ACCENT } else { theme::BORDER };
        ui.painter().rect(r, 9, theme::BG_PANEL, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
        if let Some(t) = tiles::find("heart") {
            t.paint(ui.painter(), egui::Rect::from_center_size(r.left_center() + egui::vec2(18.0, 0.0), egui::Vec2::splat(17.0)), theme::ACCENT);
        }
        ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0), g, theme::TEXT);
        if resp.clicked() {
            self.jump = true;
        }
    }
}

/// Ebenen der Symbole nach dem Einfügen: Flächen auf die erste Füll-Ebene, Linien auf die schwächste Linien-Ebene. Gibt es
/// nur die Schnitt-Ebene, nehmen Linien die Füll-Ebene – sonst würden sie durchgeschnitten
pub fn layers(made: &mut [Value], l: &Layers) {
    for s in made {
        let Some(kind) = s.as_object_mut().and_then(|o| o.remove("stamp")) else { continue };
        let soft = l.last.clone().filter(|x| Some(x) != l.cut.as_ref());
        let to = if kind == "line" { soft.or(l.fill.clone()) } else { l.fill.clone().or(soft) };
        if let Some(id) = to {
            s["laserLayerId"] = id.into();
        }
    }
}

/// Symbole auf den Platten der 3D-Kiste: Ausschnitte als Löcher, Gravuren als Flächen außen. Teil und Platte gehören über
/// die Nummer zusammen, die Lage über den Anteil an Breite und Höhe (die Platten der 3D-Ansicht sind ohne Schnittspalt)
pub fn on_panels(panels: &mut Value, d: &Done) {
    let Some(list) = panels.as_array_mut() else { return };
    if list.len() != d.per() {
        return;
    }
    for (i, p) in list.iter_mut().enumerate() {
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        let pts: Vec<XY> = p["pts"].as_array().into_iter().flatten().map(|q| [n(&q["x"]), n(&q["y"])]).collect();
        let (Some(a), Some(b)) = (box_of(&d.out.parts[i].lines), box_of(&[Line::closed(pts, "outside")])) else { continue };
        let f = |q: &XY| serde_json::json!({ "x": b[0] + (q[0] - a[0]) / (a[2] - a[0]) * (b[2] - b[0]), "y": b[1] + (q[1] - a[1]) / (a[3] - a[1]) * (b[3] - b[1]) });
        for (_, l) in d.added.iter().filter(|(k, _)| *k == i) {
            let key = if l.mode == "inside" { "holes" } else { "marks" };
            if !p[key].is_array() {
                p[key] = Value::Array(Vec::new());
            }
            // Linien sind in der 3D-Ansicht schmale Streifen
            let rings = if l.mode == LINE { super::build3d::strokes(&[ScoreLine { pts: l.pts.clone(), closed: l.closed }], 0.4) } else { vec![l.pts.clone()] };
            if let Some(v) = p[key].as_array_mut() {
                v.extend(rings.iter().map(|r| Value::from(r.iter().map(f).collect::<Vec<_>>())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x0: f64, y0: f64, s: f64) -> Vec<XY> {
        vec![[x0, y0], [x0 + s, y0], [x0 + s, y0 + s], [x0, y0 + s]]
    }
    fn plate() -> Out {
        Out { parts: vec![Part { lines: vec![Line::closed(sq(0.0, 0.0, 100.0), "outside"), Line::closed(sq(10.0, 10.0, 30.0), "inside")], label: "A".into() }, Part { lines: vec![Line::closed(sq(200.0, 0.0, 50.0), "outside")], label: "B".into() }], ..Default::default() }
    }
    fn one(id: &str, x: f64, y: f64, size: f64, mode: &str) -> Stamp {
        Stamp { id: id.into(), x, y, size, mode: mode.into(), ..Default::default() }
    }
    fn run(list: Vec<Stamp>) -> Done {
        Stamps { list, ..Default::default() }.apply(&plate(), &Texts::new("de"))
    }
    fn span(p: &[XY]) -> [f64; 4] {
        p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
    }

    #[test]
    fn nothing_changes_without_symbols() {
        let d = run(vec![]);
        assert_eq!((d.out.parts, d.out.warn.len(), d.added.len()), (plate().parts, 0, 0));
        let s = r#"{"b":1,"a":[2]}"#;
        assert_eq!(with(s.into(), &[]), s);
        assert!(read(s).is_empty());
    }

    #[test]
    fn saved_symbols_come_back_and_junk_does_not() {
        let a = vec![one("bear", 0.25, 0.75, 12.0, "cut"), Stamp { rot: 45.0, flip: true, part: 1, ..one("heart", 0.5, 0.5, 8.0, "line") }];
        let t = with(r#"{"w":5}"#.into(), &a);
        assert_eq!(read(&t), a);
        assert!(t.contains(r#""w":5"#));
        let r = read(r#"{"stamps":[{"id":"nope"},3,{"id":"bear","x":9,"size":-4,"mode":"burn"},{"id":"bear","x":"a"}]}"#);
        assert_eq!(r, vec![one("bear", 1.0, 0.5, 2.0, "fill")]);
    }

    #[test]
    fn engraving_stays_on_the_wood_and_is_not_doubled() {
        // in the free corner: the whole heart, 20 mm on its longer side
        let d = run(vec![one("heart", 0.7, 0.7, 20.0, "fill")]);
        assert!(d.out.warn.is_empty(), "{:?}", d.out.warn);
        let b = span(&d.added[0].1.pts);
        assert!(((b[2] - b[0]).max(b[3] - b[1]) - 20.0).abs() < 1e-6 && ((b[0] + b[2]) / 2.0 - 70.0).abs() < 1e-6, "{b:?}");
        // over the edge and over the hole: cut off there, with a note
        for (x, y) in [(1.0, 0.6), (0.4, 0.3)] {
            let d = run(vec![one("dice", x, y, 20.0, "fill")]);
            assert_eq!(d.out.warn, vec![Texts::new("de").t("st.warnEdge")]);
            assert!(d.added.iter().all(|(_, l)| l.pts.iter().all(|q| q[0] <= 100.0 + 1e-6 && !(q[0] > 10.01 && q[0] < 39.99 && q[1] > 10.01 && q[1] < 39.99))));
        }
        // the same symbol twice at one place burns once
        let d = run(vec![one("egg", 0.7, 0.7, 20.0, "fill"), one("egg", 0.7, 0.7, 20.0, "fill")]);
        assert_eq!(d.added.len(), 1);
    }

    #[test]
    fn cut_symbols_leave_a_bridge_and_no_loose_core() {
        // a bear has eyes: cut out it is one opening
        let d = run(vec![one("bear", 0.7, 0.7, 30.0, "cut")]);
        assert_eq!((d.added.len(), d.added[0].1.mode), (1, "inside"));
        let d = run(vec![one("dice", 0.95, 0.7, 20.0, "cut")]);
        assert!(span(&d.added[0].1.pts)[2] <= 100.0 - BRIDGE + 0.02, "{:?}", span(&d.added[0].1.pts));
        assert!(!d.out.warn.is_empty());
        // two that overlap become one opening
        let d = run(vec![one("egg", 0.7, 0.7, 20.0, "cut"), one("egg", 0.75, 0.7, 20.0, "cut")]);
        assert_eq!(d.added.len(), 1);
    }

    #[test]
    fn new_symbols_find_free_room_and_follow_the_part() {
        let mut s = Stamps::default();
        s.add("bear", &plate(), "fill");
        let a = s.list[0].clone();
        assert_eq!((a.part, s.sel), (0, Some(0)));
        let d = s.apply(&plate(), &Texts::new("de"));
        assert!(d.out.warn.is_empty() && !d.added.is_empty());
        // the next one keeps away from the first
        s.sel = None;
        s.add("heart", &d.out, "fill");
        let d = s.apply(&plate(), &Texts::new("de"));
        assert!(op(Op::Intersection, &[d.shown[0].clone(), d.shown[1].clone()]).is_empty());
        // dragged onto the other part it belongs there
        s.shift(0, [225.0 - 100.0 * a.x, 25.0 - 100.0 * a.y], &Done { out: plate(), ..Default::default() });
        assert_eq!(s.list[0].part, 1);
        assert!((s.list[0].x - 0.5).abs() < 1e-9 && (s.list[0].y - 0.5).abs() < 1e-9);
        // a part that is gone: a note, no line
        let d = run(vec![Stamp { part: 7, ..one("bear", 0.5, 0.5, 9.0, "fill") }]);
        assert_eq!((d.added.len(), d.out.warn.len()), (0, 1));
    }

    /// every generator with the card: a symbol finds a place, whole and without a note, and the rest stays as it was
    #[test]
    fn every_generator_takes_a_symbol() {
        let tx = Texts::new("de");
        let c = super::super::Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        for g in super::super::all().iter().filter(|g| allowed(g.key())) {
            let out = g.build(&c);
            for mode in MODES {
                let mut s = Stamps::default();
                s.add("heart", &out, mode);
                assert_eq!(s.list.len(), 1, "{}", g.key());
                let d = s.apply(&out, &tx);
                assert!(!d.added.is_empty(), "{} {mode} {:?}", g.key(), s.list);
                for (i, (a, b)) in out.parts.iter().zip(&d.out.parts).enumerate() {
                    assert_eq!(a.lines[..], b.lines[..a.lines.len()], "{} {i}", g.key());
                }
                let t = with(g.save(), &s.list);
                assert_eq!(read(&t), s.list, "{}", g.key());
                if mode != "cut" && d.out.warn.len() > out.warn.len() {
                    println!("{} {mode}: {:?}", g.key(), d.out.warn.last());
                }
            }
        }
    }

    /// own text: as high as asked, on one line; cut out it keeps the middle of O and A; without letters nothing happens
    #[test]
    fn own_text_and_own_drawings() {
        let tx = Texts::new("de");
        let text = |t: &str, mode: &str| Stamp { text: t.into(), ..one(TEXT, 0.7, 0.75, 8.0, mode) };
        let d = run(vec![text("HE", "fill")]);
        assert!(d.out.warn.is_empty(), "{:?}", d.out.warn);
        let b = crate::flatkit::span(&d.shown[0]);
        assert!((b[3] - b[1] - 8.0).abs() < 0.4 && b[2] - b[0] > 8.0, "{b:?}");
        // the O and the A: one ring each for the letter, none loose inside
        let d = run(vec![Stamp { x: 0.6, y: 0.7, size: 20.0, ..text("OA", "cut") }]);
        let holes: Vec<&Line> = d.added.iter().map(|a| &a.1).collect();
        assert!(!holes.is_empty() && holes.iter().all(|l| l.mode == "inside"));
        for (i, a) in holes.iter().enumerate() {
            for (k, b) in holes.iter().enumerate() {
                assert!(i == k || !inside(&vec![vec![b.pts.clone()]], a.pts[0]), "loose middle");
            }
        }
        let d = run(vec![text("  ", "fill")]);
        assert!(d.added.is_empty() && d.out.warn.is_empty());
        // new text as large as the free place allows, wider than high
        let mut s = Stamps::default();
        s.add_text("Dein Text", &plate(), "fill", &tx);
        let d = s.apply(&plate(), &tx);
        assert!(d.out.warn.is_empty() && !d.added.is_empty() && s.list[0].size >= 4.0, "{:?} {:?}", s.list, d.out.warn);
        // own drawing: a square with a hole stays a ring; saved and read again
        let own = vec![sq(0.0, 0.0, 10.0), sq(3.0, 3.0, 4.0)];
        let o = Stamp { own: own.clone(), ..one(OWN, 0.7, 0.7, 20.0, "fill") };
        let d = run(vec![o.clone()]);
        assert!((size_of(&d.shown[0]) - (400.0 - 64.0)).abs() < 1e-6);
        assert_eq!(read(&with("{}".into(), &[o.clone(), text("Öl", "line")])), vec![o, text("Öl", "line")]);
        // junk: too few points, no numbers, no area
        for bad in [r#"[[[0,0],[1,1]]]"#, r#"[[[0,0],[1,null],[2,2]]]"#, r#"[[[0,0],[1,1],[2,2]]]"#, "[]"] {
            assert!(read(&format!(r#"{{"stamps":[{{"id":"own","own":{bad}}}]}}"#)).is_empty(), "{bad}");
        }
    }

    #[test]
    fn engraved_symbols_never_land_on_the_cut_layer_when_there_is_another() {
        let v = |k: &str| serde_json::json!({ "stamp": k, "laserLayerId": "c" });
        let l = |last: &str, fill: Option<&str>| Layers { cut: Some("c".into()), last: Some(last.into()), asc: None, fill: fill.map(String::from) };
        let go = |k: &str, l: &Layers| {
            let mut m = vec![v(k)];
            layers(&mut m, l);
            assert!(m[0].get("stamp").is_none());
            m[0]["laserLayerId"].as_str().unwrap().to_string()
        };
        assert_eq!((go("line", &l("e", Some("f"))), go("fill", &l("e", Some("f")))), ("e".into(), "f".into()));
        assert_eq!((go("line", &l("c", Some("f"))), go("fill", &l("e", None))), ("f".into(), "e".into()));
    }
}
