//! ZEICHNUNG DES ANSCHLUSSPLANS (wie board_svg + draw_hookup in src-ui/wiringpw.rs, dort als SVG): Platine, Stecker,
//! Pins, Platinen-Optik, Bauteile und Kabel – hier als Liste einfacher Formen in Plan-Einheiten, die der egui-Maler
//! maßstäblich in die linke Fläche der Seite zeichnet. Anordnung der Bauteile (place_parts), Lage der Pins, Kabel-Bögen
//! und Ausschnitt sind Zeile für Zeile aus wiringpw.rs übernommen; die Daten kommen unverändert aus boards.rs.
//! Maus über ein Kabel oder einen Pin hebt die Kabel hervor und zeigt den Hinweis (title) wie in der App;
//! Zoomen (+ / − / ganzer Plan, Strg/⌘ + Mausrad, Doppelklick) und Verschieben wie dort.
use crate::boards;
use crate::setuptab::{comp_color, fn_text, Wiring};
use crate::texts::Texts;
use crate::theme::{self, W};
use eframe::egui::{self, pos2, vec2, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};
use serde::Deserialize;
use std::collections::HashMap;

const BX: f64 = 260.0; // linke obere Ecke der Board-Fläche in der Zeichnung
const BY: f64 = 170.0;
const GAP: f64 = 86.0; // Abstand Bauteile <-> Board
const PIN: f64 = 13.0;
const GAP2: f64 = 74.0; // Abstand erste <-> zweite Reihe
const ZOOM_MAX: f64 = 8.0;

/// Math.max / Math.min (NaN gewinnt)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}
fn tr(o: &Option<String>) -> bool {
    o.as_deref().is_some_and(|s| !s.is_empty())
}
fn ulen(s: &str) -> f64 {
    s.encode_utf16().count() as f64
}

// ------------------------------------------------------------------ Daten (aus boards.rs)

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BPin {
    k: String,
    label: String,
    mcu: Option<String>,
    #[serde(rename = "fn")]
    func: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BConn {
    id: String,
    label: String,
    x: f64,
    y: f64,
    dir: String,
    pins: Vec<BPin>,
    #[serde(rename = "labelPos")]
    label_pos: Option<String>,
    body: Option<String>,
    style: Option<String>,
    #[serde(rename = "pinLbl")]
    pin_lbl: Option<bool>,
    rot: Option<bool>,
    pitch: Option<f64>,
    #[serde(rename = "pinSide")]
    pin_side: Option<String>,
    #[serde(rename = "pinRot")]
    pin_rot: Option<bool>,
}
impl BConn {
    fn style_is(&self, s: &str) -> bool {
        self.style.as_deref() == Some(s)
    }
    fn lp_is(&self, s: &str) -> bool {
        self.label_pos.as_deref() == Some(s)
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Wire {
    from: String,
    to: String,
    color: String,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Part {
    id: String,
    kind: String,
    name: String,
    side: String,
    pins: Vec<String>,
    wires: Vec<Wire>,
    outer: Option<bool>,
    #[serde(rename = "outerPins")]
    outer_pins: Option<Vec<String>>,
}
impl Part {
    fn is_outer(&self) -> bool {
        self.outer == Some(true)
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hookup {
    parts: Vec<Part>,
    unavailable: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Deco {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    label: String,
    kind: String,
    size: Option<f64>,
    cols: Option<f64>,
    rows: Option<f64>,
    gap: Option<f64>,
    oval: Option<bool>,
    align: Option<String>,
    rot: Option<bool>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Pcb {
    fill: String,
    edge: String,
    light: Option<bool>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hole {
    x: f64,
    y: f64,
    r: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Board {
    id: String,
    name: String,
    w: f64,
    h: f64,
    conns: Vec<BConn>,
    deco: Vec<Deco>,
    pcb: Option<Pcb>,
    outline: Option<Vec<(f64, f64)>>,
    holes: Option<Vec<Hole>>,
    hookups: HashMap<String, Hookup>,
}

/// Jumper/DIP-Stellung und A-Klon, die gezeichnet werden (Ansicht „Schrittmotoren“)
struct MsView {
    m: [bool; 3],
    clone_on: bool,
    clone: String,
}

fn parse<T: serde::de::DeserializeOwned + Default>(v: &serde_json::Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ Geometrie (wiringpw.rs)

fn pin_pos(c: &BConn, i: usize) -> (f64, f64) {
    let p = c.pitch.unwrap_or(PIN);
    if c.dir == "h" {
        (BX + c.x + i as f64 * p, BY + c.y)
    } else {
        (BX + c.x, BY + c.y + i as f64 * p)
    }
}
/// "stecker.pin" -> Lage, Stecker, Pin-Nummer
fn board_pin<'a>(b: &'a Board, r: &str) -> Option<(f64, f64, &'a BConn, usize)> {
    let mut it = r.split('.');
    let cid = it.next()?;
    let pk = it.next()?;
    let c = b.conns.iter().find(|x| x.id == cid)?;
    let i = c.pins.iter().position(|p| p.k == pk)?;
    let (x, y) = pin_pos(c, i);
    Some((x, y, c, i))
}

/// Pins eines Bauteils wie ein JavaScript-Objekt: Ganzzahl-Schlüssel zuerst (aufsteigend), dann in Einfüge-Reihenfolge
#[derive(Default, Clone)]
struct PinMap(Vec<(String, (f64, f64))>);
fn array_index(k: &str) -> Option<u64> {
    if k == "0" {
        return Some(0);
    }
    if k.is_empty() || k.len() > 10 || k.starts_with('0') || !k.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    k.parse::<u64>().ok().filter(|v| *v < 4294967295)
}
impl PinMap {
    fn put(&mut self, k: &str, v: (f64, f64)) {
        if let Some(e) = self.0.iter_mut().find(|e| e.0 == k) {
            e.1 = v;
        } else {
            self.0.push((k.to_string(), v));
        }
    }
    fn get(&self, k: &str) -> Option<(f64, f64)> {
        self.0.iter().find(|e| e.0 == k).map(|e| e.1)
    }
    fn entries(&self) -> Vec<(String, (f64, f64))> {
        let mut ints: Vec<(u64, (String, (f64, f64)))> = self.0.iter().filter_map(|e| array_index(&e.0).map(|i| (i, e.clone()))).collect();
        ints.sort_by_key(|e| e.0);
        let mut out: Vec<(String, (f64, f64))> = ints.into_iter().map(|e| e.1).collect();
        out.extend(self.0.iter().filter(|e| array_index(&e.0).is_none()).cloned());
        out
    }
}

struct Placed {
    part: Part,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    pins: PinMap,
    row2: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bx {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// Zusatz-Pins auf der Außenseite (Relais-Kontakte)
fn outer_pins(p: &Part) -> Vec<String> {
    if let Some(o) = &p.outer_pins {
        return o.clone();
    }
    let v: &[&str] = match p.kind.as_str() {
        "relay" => &["COM", "NO"],
        "extdrv" => &["A+", "A−", "B+", "B−", "VCC", "GND"],
        "vfd" => &["+24V", "0V", "AVI", "ACM"],
        "lpsu" => &["AC L", "AC N", "Anode", "Kathode"],
        _ => &[],
    };
    v.iter().map(|s| s.to_string()).collect()
}

fn has_board_wire(p: &Part) -> bool {
    p.wires.iter().any(|w| !w.to.starts_with('@'))
}
fn in_row2(p: &Part) -> bool {
    p.is_outer() && !has_board_wire(p)
}

fn part_size(p: &Part, vertical: bool) -> (f64, f64) {
    let np = jmax(p.pins.len() as f64, outer_pins(p).len() as f64);
    if vertical {
        (150.0, jmax(58.0, np * 16.0 + 26.0))
    } else {
        (jmax(118.0, np * (if p.kind == "selsw" { 42.0 } else { 24.0 }) + 34.0), 62.0)
    }
}

/// Eine Reihe ohne Überlappung verteilen (Anfang je Bauteil)
fn spread(want: &[f64], len: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..want.len()).collect();
    idx.sort_by(|&a, &c| {
        let d = want[a] - want[c];
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let gap = 10.0;
    let mut pos = vec![0.0; want.len()];
    let mut cur = lo;
    for &i in &idx {
        cur = jmax(cur, want[i] - len[i] / 2.0);
        pos[i] = cur;
        cur += len[i] + gap;
    }
    if cur - gap > hi {
        for k in (0..idx.len()).rev() {
            let i = idx[k];
            let next = if k < idx.len() - 1 { pos[idx[k + 1]] - gap - len[i] } else { hi - len[i] };
            pos[i] = jmax(lo, jmin(pos[i], next));
        }
    }
    pos
}

/// Pins der zweiten Reihe entlang der Kante zum Board
fn row2_pin_spots(t: &[Option<f64>], a: f64, z: f64) -> Vec<f64> {
    let m = t.len();
    if m == 0 {
        return Vec::new();
    }
    let (lo, hi) = (a + 18.0, z - 18.0);
    let even = |k: usize| if m == 1 { (lo + hi) / 2.0 } else { lo + (hi - lo) * k as f64 / (m as f64 - 1.0) };
    if (m as f64 - 1.0) * 22.0 > hi - lo {
        return (0..m).map(even).collect();
    }
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&i, &k| {
        let (x, y) = (t[i].unwrap_or(f64::INFINITY), t[k].unwrap_or(f64::INFINITY));
        x.total_cmp(&y).then(i.cmp(&k))
    });
    let mut out = vec![0.0; m];
    let mut prev = f64::NEG_INFINITY;
    for &i in &order {
        let want = t[i].unwrap_or(prev + 22.0);
        let v = jmax(jmax(lo, jmin(hi, want)), prev + 22.0);
        out[i] = v;
        prev = v;
    }
    let mut next = f64::INFINITY;
    for &i in order.iter().rev() {
        let v = jmin(jmin(out[i], hi), next - 22.0);
        out[i] = v;
        next = v;
    }
    out
}

fn place_parts(b: &Board, parts: &[Part]) -> Vec<Placed> {
    let svg_w = BX + b.w + GAP + 174.0;
    let svg_h = BY + b.h + GAP + 76.0;
    let board_target = |p: &Part| p.wires.iter().find(|x| !x.to.starts_with('@')).and_then(|w| board_pin(b, &w.to));
    let target = |p: &Part| -> (f64, f64) {
        let bp = board_target(p).or_else(|| {
            p.wires.iter().filter_map(|w| w.to.strip_prefix('@')).find_map(|t| {
                let id = t.split('.').next().unwrap_or("");
                parts.iter().find(|q| q.id == id).and_then(|q| board_target(q))
            })
        });
        match bp {
            Some((x, y, _, _)) => (x, y),
            None => (BX + b.w / 2.0, BY + b.h / 2.0),
        }
    };
    let mut out = Vec::new();
    for side in ["left", "right", "top", "bottom"] {
        let lst: Vec<&Part> = parts.iter().filter(|p| p.side == side).collect();
        if lst.is_empty() {
            continue;
        }
        let vertical = side == "left" || side == "right";
        let (mut row1, mut row2): (Vec<&Part>, Vec<&Part>) = lst.iter().partition(|p| !in_row2(p));
        if row1.is_empty() {
            row1 = std::mem::take(&mut row2);
        }
        let sizes: Vec<(f64, f64)> = row1.iter().map(|p| part_size(p, vertical)).collect();
        let tg: Vec<f64> = row1.iter().map(|p| if vertical { target(p).1 } else { target(p).0 }).collect();
        let len: Vec<f64> = sizes.iter().map(|s| if vertical { s.1 } else { s.0 }).collect();
        let hi = if vertical { svg_h - 12.0 } else { svg_w - 12.0 };
        let pos = spread(&tg, &len, 12.0, hi);
        let first = out.len();
        for (i, p) in row1.iter().enumerate() {
            let (sw, sh) = sizes[i];
            let x = if side == "left" {
                BX - GAP - sw
            } else if side == "right" {
                BX + b.w + GAP
            } else {
                pos[i]
            };
            let y = if side == "top" {
                BY - GAP - sh
            } else if side == "bottom" {
                BY + b.h + GAP
            } else {
                pos[i]
            };
            let mut pins = PinMap::default();
            let mut put_pins = |names: &[String], inn: bool| {
                let m = names.len();
                for (k, nm) in names.iter().enumerate() {
                    let f = if m == 1 { 0.5 } else { k as f64 / (m as f64 - 1.0) };
                    if vertical {
                        let py = y + 26.0 + (sh - 30.0) * f * 0.8;
                        let at_board = if side == "left" { x + sw } else { x };
                        let px = if inn {
                            at_board
                        } else if side == "left" {
                            x
                        } else {
                            x + sw
                        };
                        pins.put(nm, (px, py));
                    } else {
                        let px = x + 18.0 + (sw - 36.0) * f;
                        let at_board = if side == "top" { y + sh } else { y };
                        let py = if inn {
                            at_board
                        } else if side == "top" {
                            y
                        } else {
                            y + sh
                        };
                        pins.put(nm, (px, py));
                    }
                }
            };
            put_pins(&p.pins, !p.is_outer());
            put_pins(&outer_pins(p), false);
            out.push(Placed { part: (*p).clone(), x, y, w: sw, h: sh, pins, row2: false });
        }
        if row2.is_empty() {
            continue;
        }
        let along = |q: (f64, f64)| if vertical { q.1 } else { q.0 };
        let r1 = &out[first..];
        let pin_targets = |p: &Part| -> Vec<(String, Option<f64>)> {
            let mut names: Vec<String> = p.pins.clone();
            for o in outer_pins(p) {
                if !names.contains(&o) {
                    names.push(o);
                }
            }
            names
                .into_iter()
                .map(|nm| {
                    let mut v: Vec<f64> = Vec::new();
                    for w in p.wires.iter().filter(|w| w.from == nm) {
                        let mut it = w.to.trim_start_matches('@').split('.');
                        let (pid, pn) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                        if let Some(q) = r1.iter().rev().find(|q| q.part.id == pid).and_then(|q| q.pins.get(pn)) {
                            v.push(along(q));
                        }
                    }
                    for q in r1 {
                        for w in &q.part.wires {
                            if w.to == format!("@{}.{nm}", p.id) {
                                if let Some(a) = q.pins.get(&w.from) {
                                    v.push(along(a));
                                }
                            }
                        }
                    }
                    let t = if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) };
                    (nm, t)
                })
                .collect()
        };
        let row1_mid = if r1.is_empty() {
            if vertical {
                BY + b.h / 2.0
            } else {
                BX + b.w / 2.0
            }
        } else {
            r1.iter().map(|q| if vertical { q.y + q.h / 2.0 } else { q.x + q.w / 2.0 }).sum::<f64>() / r1.len() as f64
        };
        let pts: Vec<Vec<(String, Option<f64>)>> = row2.iter().map(|p| pin_targets(p)).collect();
        let mut sizes2: Vec<(f64, f64)> = Vec::new();
        let mut want2: Vec<f64> = Vec::new();
        for (i, p) in row2.iter().enumerate() {
            let (mut sw, mut sh) = part_size(p, vertical);
            let ts: Vec<f64> = pts[i].iter().filter_map(|x| x.1).collect();
            let (mn, mx) = ts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |acc, v| (jmin(acc.0, *v), jmax(acc.1, *v)));
            if ts.is_empty() {
                want2.push(row1_mid);
            } else {
                let span = jmin(480.0, mx - mn + 36.0);
                if vertical {
                    sh = jmax(sh, span);
                } else {
                    sw = jmax(sw, span);
                }
                want2.push((mn + mx) / 2.0);
            }
            sizes2.push((sw, sh));
        }
        let len2: Vec<f64> = sizes2.iter().map(|s| if vertical { s.1 } else { s.0 }).collect();
        let pos2 = spread(&want2, &len2, 12.0, hi);
        for (i, p) in row2.iter().enumerate() {
            let (sw, sh) = sizes2[i];
            let x = match side {
                "left" => BX - GAP - 150.0 - GAP2 - sw,
                "right" => BX + b.w + GAP + 150.0 + GAP2,
                _ => pos2[i],
            };
            let y = match side {
                "top" => BY - GAP - 62.0 - GAP2 - sh,
                "bottom" => BY + b.h + GAP + 62.0 + GAP2,
                _ => pos2[i],
            };
            let t: Vec<Option<f64>> = pts[i].iter().map(|x| x.1).collect();
            let spots = if vertical { row2_pin_spots(&t, y, y + sh) } else { row2_pin_spots(&t, x, x + sw) };
            let mut pins = PinMap::default();
            for (k, (nm, _)) in pts[i].iter().enumerate() {
                let edge = match side {
                    "top" => y + sh,
                    "bottom" => y,
                    "left" => x + sw,
                    _ => x,
                };
                pins.put(nm, if vertical { (edge, spots[k]) } else { (spots[k], edge) });
            }
            out.push(Placed { part: (*p).clone(), x, y, w: sw, h: sh, pins, row2: true });
        }
    }
    out
}

/// Gehäuse-Rand eines Steckers je Bauform
fn conn_pad(c: &BConn) -> (f64, f64) {
    let across = if c.style_is("screw") {
        11.0
    } else if c.style_is("barrel") {
        22.0
    } else if c.style_is("xt") {
        6.0
    } else {
        0.0
    };
    let along = if c.style_is("screw") || c.style_is("xt") {
        4.0
    } else if c.style_is("barrel") {
        12.0
    } else {
        0.0
    };
    if c.dir == "h" {
        (along, across)
    } else {
        (across, along)
    }
}

/// Ausschnitt: Board (+ Beschriftungen) und alle gezeichneten Bauteile (render + draw_hookup)
fn plan_box(b: &Board, placed: &[Placed]) -> Bx {
    let mut bx = Bx { x0: BX - 40.0, y0: BY - 30.0, x1: BX + b.w + 40.0, y1: BY + b.h + 50.0 };
    for pl in placed {
        bx.x0 = jmin(bx.x0, pl.x - 12.0);
        bx.y0 = jmin(bx.y0, pl.y - 12.0);
        bx.x1 = jmax(bx.x1, pl.x + pl.w + 12.0);
        bx.y1 = jmax(bx.y1, pl.y + pl.h + 12.0);
        if !pl.row2 && (pl.part.is_outer() || !outer_pins(&pl.part).is_empty()) {
            match pl.part.side.as_str() {
                "right" => bx.x1 = jmax(bx.x1, pl.x + pl.w + 56.0),
                "left" => bx.x0 = jmin(bx.x0, pl.x - 56.0),
                "bottom" => bx.y1 = jmax(bx.y1, pl.y + pl.h + 56.0),
                "top" => bx.y0 = jmin(bx.y0, pl.y - 56.0),
                _ => {}
            }
        }
    }
    bx
}

/// Steuerpunkte eines Kabels (die d-Pfade in draw_hookup): Anfang, zwei Steuerpunkte, Ende
type Cubic = [(f64, f64); 4];
fn curve(a: (f64, f64), z: (f64, f64), side: &str) -> Cubic {
    let d = 60.0;
    let v = side == "left" || side == "right";
    let sx = if side == "left" {
        d
    } else if side == "right" {
        -d
    } else {
        0.0
    };
    let sy = if side == "top" {
        d
    } else if side == "bottom" {
        -d
    } else {
        0.0
    };
    let c1 = if v { (a.0 + sx, a.1) } else { (a.0, a.1 + sy) };
    let c2 = if v { (z.0 - sx * 0.6, z.1) } else { (z.0, z.1 - sy * 0.6) };
    [a, c1, c2, z]
}

/// Ausschnitt x, y, Breite, Höhe
pub type Vb = (f64, f64, f64, f64);

/// Ausschnitt im ganzen Plan halten: höchstens ZOOM_MAX-fach, nie kleiner als der ganze Plan, gleiches Seitenverhältnis
pub fn clamp_vb(v: Vb, base: Vb) -> Vb {
    let w = jmax(base.2 / ZOOM_MAX, jmin(base.2, v.2));
    let h = w * base.3 / base.2;
    let x = jmax(base.0, jmin(base.0 + base.2 - w, v.0));
    let y = jmax(base.1, jmin(base.1 + base.3 - h, v.1));
    (x, y, w, h)
}
/// um den Faktor f zoomen (größer als 1: näher heran); der Punkt (px, py) bleibt, wo er ist
pub fn zoom_at(cur: Vb, base: Vb, px: f64, py: f64, f: f64) -> Vb {
    let k = 1.0 / f;
    clamp_vb((px - (px - cur.0) * k, py - (py - cur.1) * k, cur.2 * k, cur.3 * k), base)
}

// ------------------------------------------------------------------ Formen

/// Farbe aus CSS (#rgb, #rgba, #rrggbb, #rrggbbaa, rgba(…), transparent)
pub fn css(c: &str) -> Color32 {
    let c = c.trim();
    if let Some(h) = c.strip_prefix('#') {
        let d = |s: &str| u8::from_str_radix(s, 16).ok();
        let one = |i: usize| h.get(i..i + 1).and_then(|s| d(&s.repeat(2)));
        let two = |i: usize| h.get(i..i + 2).and_then(d);
        let v = match h.len() {
            3 => (one(0), one(1), one(2), Some(255)),
            4 => (one(0), one(1), one(2), one(3)),
            6 => (two(0), two(2), two(4), Some(255)),
            8 => (two(0), two(2), two(4), two(6)),
            _ => (None, None, None, None),
        };
        if let (Some(r), Some(g), Some(b), Some(a)) = v {
            return Color32::from_rgba_unmultiplied(r, g, b, a);
        }
        return Color32::from_rgb(0x88, 0x88, 0x88);
    }
    if let Some(inner) = c.strip_prefix("rgba(").or_else(|| c.strip_prefix("rgb(")).and_then(|s| s.strip_suffix(')')) {
        let v: Vec<f64> = inner.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        if v.len() >= 3 {
            let a = v.get(3).copied().unwrap_or(1.0);
            let ch = |x: f64| x.clamp(0.0, 255.0).round() as u8;
            return Color32::from_rgba_unmultiplied(ch(v[0]), ch(v[1]), ch(v[2]), ch(a * 255.0));
        }
    }
    if c == "transparent" || c == "none" {
        return Color32::TRANSPARENT;
    }
    Color32::from_rgb(0x88, 0x88, 0x88)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Face {
    Reg,
    Bold,
    Mono,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PinKind {
    Board,
    Screw,
    Part,
}

#[derive(Clone, Debug)]
pub enum Prim {
    Rect { x: f64, y: f64, w: f64, h: f64, r: f64, fill: Color32, stroke: Color32, sw: f64, dash: bool },
    Circle { cx: f64, cy: f64, r: f64, fill: Color32, stroke: Color32, sw: f64 },
    Ellipse { cx: f64, cy: f64, rx: f64, ry: f64, fill: Color32, stroke: Color32, sw: f64 },
    Line { a: (f64, f64), b: (f64, f64), color: Color32, sw: f64 },
    /// Linienzug; geschlossen und gefüllt über earcut (Platinen-Umriss ist nicht konvex)
    Path { pts: Vec<(f64, f64)>, closed: bool, fill: Color32, stroke: Color32, sw: f64 },
    Text { x: f64, y: f64, s: String, size: f64, color: Color32, anchor: Anchor, rot: bool, face: Face },
    /// Pin mit Kennung „b:stecker.pin“ / „p:teil.pin“ und Hinweis (nur Board-Pins haben einen)
    Pin { x: f64, y: f64, r: f64, kind: PinKind, end: String, tip: Option<String> },
    /// Leuchten um Jumper/DIP (drop-shadow)
    Glow { x: f64, y: f64, w: f64, h: f64, color: Color32 },
}

/// Stecker als Gruppe (wr-conn): blass, wenn nicht benutzt; in der Übersicht anklickbar (data-comp)
pub struct ConnG {
    pub id: String,
    pub comp: Option<String>,
    pub fade: bool,
    pub rect: (f64, f64, f64, f64),
    pub prims: Vec<Prim>,
}
/// Kabel (wr-w)
pub struct WireG {
    pub ends: [String; 2],
    pub tip: String,
    pub cubic: Cubic,
    pub color: Color32,
    pub dot: Option<(f64, f64)>,
}
pub struct PartG {
    pub rect: (f64, f64, f64, f64),
    pub prims: Vec<Prim>,
}
pub struct Scene {
    pub vb: Vb,
    pub base: Vec<Prim>,
    pub conns: Vec<ConnG>,
    pub wires: Vec<WireG>,
    pub parts: Vec<PartG>,
}

fn rect(x: f64, y: f64, w: f64, h: f64, r: f64, fill: &str, stroke: &str, sw: f64) -> Prim {
    Prim::Rect { x, y, w, h, r, fill: css(fill), stroke: css(stroke), sw, dash: false }
}
fn circle(cx: f64, cy: f64, r: f64, fill: &str, stroke: &str) -> Prim {
    Prim::Circle { cx, cy, r, fill: css(fill), stroke: css(stroke), sw: if stroke.is_empty() { 0.0 } else { 1.0 } }
}
fn text(x: f64, y: f64, s: &str, size: f64, color: Color32, anchor: Anchor, face: Face) -> Prim {
    Prim::Text { x, y, s: s.to_string(), size, color, anchor, rot: false, face }
}
fn anchor_of(s: &str) -> Anchor {
    match s {
        "start" => Anchor::Start,
        "end" => Anchor::End,
        _ => Anchor::Middle,
    }
}

/// Farben der Beschriftung auf der Platine (helles Gehäuse: dunkel)
struct Ink {
    light: bool,
}
impl Ink {
    fn silk(&self) -> Color32 {
        if self.light {
            css("#1d2228")
        } else {
            css("#eceef0")
        }
    }
    fn pinlbl(&self) -> Color32 {
        if self.light {
            css("#1d2228")
        } else {
            css("#e8f2ee")
        }
    }
    fn connlbl(&self) -> Color32 {
        if self.light {
            css("#1d2228")
        } else {
            Color32::WHITE
        }
    }
}
/// Grundschrift der Seite (13 px) – Texte ohne eigene Größe
const BASE_FONT: f64 = 13.0;

/// Platinen-Optik (deco_svg)
fn deco_prims(d: &Deco, ms: Option<&MsView>, ink: &Ink, out: &mut Vec<Prim>) {
    let x = BX + d.x;
    let y = BY + d.y;
    let w = d.w;
    let h = d.h;
    let label = |out: &mut Vec<Prim>, color: Color32, size: f64, face: Face, dy: f64| {
        if !d.label.is_empty() {
            out.push(text(x + w / 2.0, y + h / 2.0 + 4.0 + dy, &d.label, size, color, Anchor::Middle, face));
        }
    };
    let metal = css("#3d4248");
    match d.kind.as_str() {
        "socket" => {
            out.push(rect(x, y, w, h, 2.0, "#0d0e10", "#2a2d33", 1.0));
            out.push(rect(x + 1.0, y + 1.0, 11.0, h - 2.0, 0.0, "#3fcf7a", "", 0.0));
            out.push(rect(x + w - 12.0, y + 1.0, 11.0, h - 2.0, 0.0, "#1b1d21", "", 0.0));
            let mut py = y + 9.0;
            while py < y + h - 4.0 {
                out.push(rect(x + 4.0, py - 2.5, 5.0, 5.0, 0.0, "#0d0e10", "", 0.0));
                out.push(circle(x + w - 6.5, py, 2.4, "#8a8f96", ""));
                py += 13.0;
            }
            let (ccx, ccy) = (x + w * 0.38, y + 26.0);
            out.push(circle(ccx, ccy, 13.0, "#c9ccd1", "#7d828a"));
            // Kreisabschnitt unter der Sehne 5 unter der Mitte (Pfad „A13,13 0 0,0“)
            let a0 = 5f64.atan2(-13.0);
            let a1 = 5f64.atan2(13.0);
            let pts: Vec<(f64, f64)> = (0..=16).map(|k| a0 + (a1 - a0) * k as f64 / 16.0).map(|t| (ccx + 13.0 * t.cos(), ccy + 13.0 * t.sin())).collect();
            out.push(Prim::Path { pts, closed: true, fill: css("#2f9e8f"), stroke: Color32::TRANSPARENT, sw: 0.0 });
            let dw = w - 38.0;
            let dx = x + 19.0;
            let dy = y + h - 52.0;
            out.push(rect(dx, dy, dw, 38.0, 2.0, "#d23a3f", "", 0.0));
            for k in 0..3 {
                let sx = dx + 6.0 + k as f64 * (dw - 12.0) / 3.0;
                let sw = (dw - 12.0) / 3.0 - 5.0;
                let Some(mv) = ms else {
                    out.push(rect(sx, dy + 7.0, sw, 16.0, 1.5, "#f4f4f4", "", 0.0));
                    continue;
                };
                out.push(rect(sx, dy + 7.0, sw, 16.0, 1.5, "#7a1418", "", 0.0));
                let sy = if mv.m[k] { dy + 7.0 } else { dy + 16.0 };
                if mv.m[k] {
                    out.push(Prim::Glow { x: sx, y: sy, w: sw, h: 7.0, color: Color32::from_rgba_unmultiplied(80, 160, 255, 242) });
                }
                out.push(rect(sx, sy, sw, 7.0, 1.5, "#f4f4f4", "", 0.0));
            }
            out.push(text(dx + dw / 2.0, dy + 34.0, "ON  1 2 3", 8.0, ink.silk(), Anchor::Middle, Face::Bold));
            out.push(text(x + w - 24.0, y + 24.0, &d.label, 19.0, ink.silk(), Anchor::Middle, Face::Bold));
        }
        "esp" => {
            out.push(rect(x, y, w, h, 3.0, "#0f1012", "#3a3e45", 1.0));
            out.push(rect(x + 6.0, y + h * 0.24, w - 12.0, h * 0.72, 3.0, "#b8bdc4", "#8b9097", 1.0));
            let (ax, ay) = (x + 10.0, y + 14.0);
            let pts = vec![(ax, ay), (ax + w - 30.0, ay), (ax + w - 30.0, ay + 8.0), (ax + 8.0, ay + 8.0), (ax + 8.0, ay + 16.0), (ax + w - 30.0, ay + 16.0)];
            out.push(Prim::Path { pts, closed: false, fill: Color32::TRANSPARENT, stroke: css("#c9a33a"), sw: 2.0 });
            out.push(text(x + w / 2.0, y + h * 0.62, &d.label, 12.0, metal, Anchor::Middle, Face::Bold));
        }
        "usb" => {
            out.push(rect(x, y, w, h, 3.0, "#c3c7cd", "#858a92", 1.0));
            out.push(rect(x + w * 0.22, y + h * 0.3, w * 0.56, h * 0.42, 3.0, "#3b3f45", "", 0.0));
            label(out, metal, 10.0, Face::Bold, -h * 0.3);
        }
        "sd" => {
            out.push(rect(x, y, w, h, 3.0, "#c3c7cd", "#858a92", 1.0));
            out.push(rect(x + 8.0, y + 6.0, w - 16.0, 10.0, 2.0, "#6d727a", "", 0.0));
            label(out, metal, 10.0, Face::Bold, 8.0);
        }
        "fuse" => {
            out.push(rect(x, y, w, h, 4.0, "#d8343ad9", "", 0.0));
            out.push(rect(x + 7.0, y + 10.0, w - 14.0, h - 20.0, 2.0, "#f07a7eb3", "", 0.0));
        }
        "exp" => {
            out.push(rect(x, y, w, h, 3.0, "#0d0e10", "#3a3e45", 1.0));
            out.push(rect(x + w / 2.0 - 10.0, y + h - 5.0, 20.0, 5.0, 0.0, "#2a2d33", "", 0.0));
            for r in 0..2 {
                for k in 0..5 {
                    out.push(circle(x + 28.0 + k as f64 * (w - 56.0) / 4.0, y + h * 0.36 + r as f64 * 16.0, 3.0, "#c9a33a", ""));
                }
            }
            out.push(text(x + w - 4.0, y - 4.0, &d.label, 9.0, ink.silk(), Anchor::End, Face::Bold));
        }
        "rj" => {
            out.push(rect(x, y, w, h, 3.0, "#0d0e10", "#4a4e55", 1.0));
            out.push(rect(x + 8.0, y + 6.0, w - 16.0, 12.0, 0.0, "#8b9097", "", 0.0));
            label(out, ink.silk(), BASE_FONT, Face::Bold, 10.0);
        }
        "text" => {
            let al = d.align.as_deref().filter(|s| !s.is_empty());
            let tx = match al {
                Some("start") => x,
                Some("end") => x + w,
                _ => x + w / 2.0,
            };
            let size = d.size.filter(|s| *s != 0.0 && !s.is_nan()).unwrap_or(12.0);
            let ty = y + h / 2.0 + size * 0.35;
            if d.rot == Some(true) {
                // rotate(-90 tx, y + h/2): Grundlinie (tx, ty) um den Punkt gedreht
                let (cx, cy) = (tx, y + h / 2.0);
                let (dx, dy) = (tx - cx, ty - cy);
                out.push(Prim::Text { x: cx + dy, y: cy - dx, s: d.label.clone(), size, color: ink.silk(), anchor: anchor_of(al.unwrap_or("middle")), rot: true, face: Face::Bold });
            } else {
                out.push(text(tx, ty, &d.label, size, ink.silk(), anchor_of(al.unwrap_or("middle")), Face::Bold));
            }
        }
        "pins" => {
            let g = d.gap.unwrap_or(PIN);
            let rows = d.rows.unwrap_or(1.0);
            let cols = d.cols.unwrap_or(1.0);
            let mut r = 0.0;
            while r < rows {
                let mut k = 0.0;
                while k < cols {
                    let cx = x + k * g;
                    let cy = y + r * g;
                    if d.oval == Some(true) {
                        out.push(Prim::Ellipse { cx, cy, rx: 6.0, ry: 9.5, fill: css("#e3c25a"), stroke: css("#8a6d1c"), sw: 1.0 });
                        out.push(circle(cx, cy, 2.6, "#3a2a10", ""));
                    } else {
                        out.push(rect(cx - 6.0, cy - 6.0, 12.0, 12.0, 0.0, "#1b1b1d", "", 0.0));
                        out.push(rect(cx - 2.6, cy - 2.6, 5.2, 5.2, 0.0, "#d4af37", "", 0.0));
                    }
                    k += 1.0;
                }
                r += 1.0;
            }
        }
        "button" => {
            out.push(rect(x, y, w, h, 3.0, "#e9e9e9", "#999", 1.0));
            out.push(rect(x + w * 0.22, y + h * 0.18, w * 0.56, h * 0.64, 3.0, "#2b2b2d", "", 0.0));
            out.push(circle(x + w / 2.0, y + h / 2.0, jmin(w, h) * 0.2, "#111", ""));
        }
        "shsock" => {
            out.push(rect(x, y, w, h, 2.0, "transparent", "#f5f5f5", 2.0));
            out.push(rect(x + 6.0, y + 6.0, 14.0, h - 12.0, 0.0, "#f2cf1d", "", 0.0));
            out.push(rect(x + w - 20.0, y + 6.0, 14.0, h - 12.0, 0.0, "#f2cf1d", "", 0.0));
            for k in 0..8 {
                let py = y + 16.0 + k as f64 * ((h - 32.0) / 7.0);
                out.push(rect(x + 10.0, py - 3.0, 6.0, 6.0, 0.0, "#222", "", 0.0));
                out.push(rect(x + w - 16.0, py - 3.0, 6.0, 6.0, 0.0, "#222", "", 0.0));
            }
            let jx = x + w / 2.0 - 34.0;
            let jy = y + h - 58.0;
            for k in 0..3 {
                let kx = jx + k as f64 * 24.0;
                out.push(rect(kx, jy, 22.0, 44.0, 0.0, "transparent", "#ffd2d2", 1.6));
                out.push(rect(kx + 7.0, jy + 6.0, 8.0, 8.0, 0.0, "#d4af37", "", 0.0));
                out.push(rect(kx + 7.0, jy + 28.0, 8.0, 8.0, 0.0, "#d4af37", "", 0.0));
                out.push(text(kx + 11.0, jy - 4.0, &format!("M{k}"), 9.0, ink.silk(), Anchor::Middle, Face::Bold));
                if ms.is_some_and(|m| m.m[k]) {
                    jumper(out, kx + 3.0, jy + 3.0, 16.0, 36.0, 3.0);
                }
            }
            out.push(text(x + 28.0, y + 20.0, "EN", 9.0, ink.silk(), Anchor::Start, Face::Bold));
        }
        k => {
            let (fill, stroke) = match k {
                "driver" => ("#1d2a5a", "#4c63c4"),
                "chip" => ("#1b1f24", "#555"),
                _ => ("rgba(0,0,0,0.25)", "rgba(255,255,255,0.18)"),
            };
            out.push(rect(x, y, w, h, 4.0, fill, stroke, 1.0));
            label(out, css("rgba(255,255,255,0.6)"), 12.0, Face::Bold, 0.0);
        }
    }
}
/// gesteckter Jumper (wr-jumper): blau, weißer Rand, Leuchten
fn jumper(out: &mut Vec<Prim>, x: f64, y: f64, w: f64, h: f64, r: f64) {
    out.push(Prim::Glow { x, y, w, h, color: Color32::from_rgba_unmultiplied(80, 160, 255, 230) });
    out.push(rect(x, y, w, h, r, "#1f5fd6", "#fff", 1.4));
}

/// Gehäuse eines Steckers je Bauform (conn_body)
fn conn_body(c: &BConn, x0: f64, y0: f64, w: f64, h: f64, stroke: &str, sw: f64, out: &mut Vec<Prim>) {
    if c.style_is("barrel") {
        out.push(rect(x0, y0, w, h, 4.0, "#111214", stroke, sw));
        out.push(circle(x0 + w / 2.0, y0 + h * 0.3, 9.0, "#2a2d32", "#555a61"));
        return;
    }
    let body = c.body.as_deref().filter(|s| !s.is_empty());
    if c.style_is("screw") {
        out.push(rect(x0, y0, w, h, 3.0, body.unwrap_or("#1c1e22"), stroke, sw));
        return;
    }
    if c.style_is("pads") {
        out.push(Prim::Rect { x: x0, y: y0, w, h, r: 7.0, fill: Color32::TRANSPARENT, stroke: css(stroke), sw, dash: true });
        return;
    }
    let fill = if c.style_is("xt") { "#e0a21e" } else { body.unwrap_or("#15181c") };
    out.push(rect(x0, y0, w, h, 3.0, fill, stroke, sw));
}

fn part_name(tx: &Texts, p: &Part) -> String {
    let base = tx.t(&format!("wr.part.{}", p.kind));
    if p.name.is_empty() {
        base
    } else {
        format!("{base} {}", p.name)
    }
}

/// Zeichen im Bauteil-Kasten (part_glyph); Emoji-Zeichen mit Ersatz, falls die Schrift sie nicht hat
pub fn glyph_text(kind: &str) -> &'static str {
    match kind {
        "probe" => "📍",
        "wls" => "🎯",
        "laser" => "🔦",
        "relay" | "srel" => "🔁",
        "vfd" | "inv" | "at1" => "〰",
        "plasma" | "lpsu" | "yy" => "⚡",
        "thc" => "↕",
        "pump" => "💨",
        "door" => "🚪",
        "extdrv" => "▤",
        "iso" => "⇌",
        "spm" | "router" => "🌀",
        "bldc" => "⚙",
        "pot" => "◔",
        "rsw" => "⇄",
        "tacho" => "123",
        "nvr" => "⏻",
        "selsw" => "⤨",
        "valve" => "⋈",
        "psw" => "bar",
        "vfr" => "⎓",
        "clamp" => "⊐⊏",
        "runc" => "⎍",
        "flow" => "💧",
        "foot" => "🦶",
        "button" | "pbtn" => "🔘",
        "lamp" => "💡",
        "flame" => "🔥",
        "buzzer" => "🔔",
        "lcd" => "🖥️",
        _ => "■",
    }
}

/// Ersatz für Zeichen, die der Schrift des Probestücks fehlen (Emoji, Pfeile): nur Zeichen, die sie sicher hat
pub const STAND_IN: &[(&str, &str)] = &[
    ("📍", "●"),
    ("🎯", "○"),
    ("🔦", "*"),
    ("🔁", "]["),
    ("〰", "≈"),
    ("⚡", "*"),
    ("↕", "^v"),
    ("💨", "≈"),
    ("🚪", "[ ]"),
    ("▤", "■"),
    ("⇌", "<>"),
    ("🌀", "○"),
    ("⚙", "○"),
    ("◔", "○"),
    ("⇄", "<>"),
    ("⏻", "I/O"),
    ("⤨", "<>"),
    ("⋈", "><"),
    ("⎓", "="),
    ("⊐⊏", "]["),
    ("⎍", "■"),
    ("💧", "≈"),
    ("🦶", "▲"),
    ("🔘", "●"),
    ("💡", "○"),
    ("🔥", "▲"),
    ("🔔", "○"),
    ("🖥️", "■"),
    ("→|", "->|"),
];
/// einzelne Zeichen in Beschriftungen (Erde an Netzklemmen)
const CHAR_STAND_IN: &[(char, &str)] = &[('⏚', "PE")];
fn stand_in(s: &str) -> Option<&'static str> {
    STAND_IN.iter().find(|e| e.0 == s).map(|e| e.1)
}

fn part_glyph(pl: &Placed, out: &mut Vec<Prim>) {
    let p = &pl.part;
    let cx = pl.x + pl.w / 2.0;
    let cy = pl.y + pl.h / 2.0 + 4.0;
    let gcol = css("#cfd5dc");
    match p.kind.as_str() {
        "motor" | "rotary" => {
            out.push(rect(cx - 15.0, cy - 13.0, 30.0, 26.0, 4.0, "#3a3f47", "#8a929c", 1.0));
            out.push(circle(cx, cy, 8.0, "#22262b", "#8a929c"));
            out.push(circle(cx, cy, 2.5, "#cfd5dc", ""));
        }
        "switch" => {
            out.push(Prim::Line { a: (cx - 16.0, cy + 6.0), b: (cx + 12.0, cy - 6.0), color: gcol, sw: 2.5 });
            out.push(circle(cx - 16.0, cy + 6.0, 3.0, "#cfd5dc", ""));
            out.push(circle(cx + 16.0, cy + 6.0, 3.0, "#cfd5dc", ""));
        }
        "estop" => {
            out.push(circle(cx, cy, 14.0, "#f5c518", ""));
            out.push(circle(cx, cy, 10.0, "#e5484d", "#8b1d20"));
        }
        "prox" => {
            out.push(rect(cx - 18.0, cy - 7.0, 30.0, 14.0, 2.0, "#b8bdc4", "#7d828a", 1.0));
            for k in 0..5 {
                let lx = cx - 15.0 + k as f64 * 6.0;
                out.push(Prim::Line { a: (lx, cy - 7.0), b: (lx, cy + 7.0), color: css("#7d828a"), sw: 1.0 });
            }
            out.push(rect(cx + 12.0, cy - 6.0, 6.0, 12.0, 2.0, "#2b2b2b", "", 0.0));
            out.push(circle(cx - 21.0, cy, 2.5, "#f08c00", ""));
        }
        "opto" => {
            out.push(rect(cx - 16.0, cy - 9.0, 32.0, 18.0, 2.0, "#1b1d21", "#56606b", 1.0));
            out.push(text(cx, cy + 4.0, "→|", 10.0, gcol, Anchor::Middle, Face::Reg));
        }
        "psu" => out.push(text(cx, cy + 6.0, "⎓", 18.0, gcol, Anchor::Middle, Face::Reg)),
        k => out.push(text(cx, cy + 6.0, glyph_text(k), 18.0, gcol, Anchor::Middle, Face::Reg)),
    }
}

/// Der ganze Plan zur Wahl w (render + board_svg + draw_hookup in wiringpw.rs)
pub fn scene(w: &Wiring, tx: &Texts) -> Scene {
    let comps = boards::COMPS;
    let bv = boards::board(&w.board);
    let b: Board = parse(bv);
    let comp = if w.comp != "overview" && !comps.contains(&w.comp.as_str()) { "overview".to_string() } else { w.comp.clone() };
    let mut hkv = if comp == "overview" { serde_json::Value::Null } else { bv["hookups"][&comp].clone() };
    let mut hk: Option<Hookup> = if hkv.is_null() { None } else { Some(parse(&hkv)) };
    let sen_comp = hk.as_ref().is_some_and(|x| !tr(&x.unavailable)) && (comp == "limits" || comp == "probe");
    if sen_comp && w.sen_type != "mech" {
        hkv = boards::sensor_hookup(bv, &hkv, &w.sen_type, w.sen_volt);
        hk = Some(parse(&hkv));
    }
    let drv = boards::driver(&w.drv);
    let (_, st_m) = drv.ms(w.div);
    let is_shield = b.id == "cnc-shield-v3";
    let has_sockets = b.deco.iter().any(|d| d.kind == "shsock" || d.kind == "socket");
    let ms_view = (comp == "motors" && has_sockets).then(|| MsView {
        m: st_m,
        clone_on: is_shield && !w.clone.is_empty(),
        clone: if is_shield { w.clone.clone() } else { String::new() },
    });
    // aktive Stecker; in der Übersicht: Stecker -> Bauteil
    let mut active: Vec<String> = Vec::new();
    let mut conn_comp: Option<Vec<(String, String)>> = None;
    if let Some(hk) = &hk {
        for p in &hk.parts {
            for wi in &p.wires {
                if !wi.to.starts_with('@') {
                    active.push(wi.to.split('.').next().unwrap_or("").to_string());
                }
            }
        }
    } else {
        let mut m: Vec<(String, String)> = Vec::new();
        for c in comps {
            if let Some(hc) = b.hookups.get(c) {
                for p in &hc.parts {
                    for wi in &p.wires {
                        if !wi.to.starts_with('@') {
                            let id = wi.to.split('.').next().unwrap_or("").to_string();
                            if !m.iter().any(|e| e.0 == id) {
                                m.push((id, c.to_string()));
                            }
                        }
                    }
                }
            }
        }
        conn_comp = Some(m);
    }
    let ink = Ink { light: b.pcb.as_ref().is_some_and(|p| p.light == Some(true)) };

    // ---- board_svg
    let mut base: Vec<Prim> = Vec::new();
    match (&b.pcb, &b.outline) {
        (Some(pcb), Some(outline)) => {
            let pts = outline.iter().map(|(px, py)| (BX + px, BY + py)).collect();
            base.push(Prim::Path { pts, closed: true, fill: css(&pcb.fill), stroke: css(&pcb.edge), sw: 2.0 });
        }
        (Some(pcb), None) => base.push(rect(BX - 8.0, BY - 8.0, b.w + 16.0, b.h + 16.0, 16.0, &pcb.fill, &pcb.edge, 2.0)),
        _ => base.push(rect(BX - 8.0, BY - 8.0, b.w + 16.0, b.h + 16.0, 14.0, "#134e3a", "#2f8f6b", 2.0)),
    }
    base.push(text(BX + b.w / 2.0, BY + b.h + 34.0, &b.name, 15.0, css("rgba(255,255,255,0.55)"), Anchor::Middle, Face::Bold));
    for hl in b.holes.iter().flatten() {
        base.push(circle(BX + hl.x, BY + hl.y, hl.r, "#d5d8dc", ""));
        base.push(circle(BX + hl.x, BY + hl.y, hl.r * 0.55, "#0f1215", ""));
    }
    for d in &b.deco {
        deco_prims(d, ms_view.as_ref(), &ink, &mut base);
    }
    if let Some(mv) = &ms_view {
        if mv.clone_on && b.id == "cnc-shield-v3" {
            let blk = b.deco.iter().find(|d| d.kind == "pins" && d.cols == Some(4.0) && d.rows == Some(4.0));
            let r = "XYZ".find(mv.clone.as_str()).map(|i| i as f64);
            if let (Some(blk), Some(r)) = (blk, r) {
                let g = blk.gap.unwrap_or(PIN);
                let y = BY + blk.y + r * g;
                for c0 in [0.0, 2.0] {
                    jumper(&mut base, BX + blk.x + c0 * g - 9.0, y - 8.0, g + 18.0, 16.0, 4.0);
                }
            }
        }
    }
    let mut conns = Vec::new();
    for c in &b.conns {
        let on = active.iter().any(|a| *a == c.id);
        let cc = conn_comp.as_ref().and_then(|m| m.iter().find(|e| e.0 == c.id)).map(|e| e.1.clone());
        let len = (c.pins.len() as f64 - 1.0) * c.pitch.unwrap_or(PIN);
        let (px, py) = conn_pad(c);
        let x0 = BX + c.x - 7.0 - px;
        let y0 = BY + c.y - 7.0 - py;
        let hz = c.dir == "h";
        let w = (if hz { len + 14.0 } else { 14.0 }) + 2.0 * px;
        let h = (if hz { 14.0 } else { len + 14.0 }) + 2.0 * py;
        let mark = match &cc {
            Some(cc) => comp_color(cc).to_string(),
            None if on => "#6d4aff".to_string(),
            None => String::new(),
        };
        let real = tr(&c.body) || tr(&c.style);
        let stroke = if real {
            "#000a".to_string()
        } else if !mark.is_empty() {
            mark.clone()
        } else {
            "#56606b".to_string()
        };
        let sw = if !real && !mark.is_empty() { 2.0 } else { 1.0 };
        let mut g: Vec<Prim> = Vec::new();
        if real && !mark.is_empty() {
            g.push(rect(x0 - 3.5, y0 - 3.5, w + 7.0, h + 7.0, 5.0, "transparent", &mark, 2.2));
        }
        conn_body(c, x0, y0, w, h, &stroke, sw, &mut g);
        for (i, p) in c.pins.iter().enumerate() {
            let (ppx, ppy) = pin_pos(c, i);
            let mut tip = String::new();
            if !c.label.is_empty() {
                tip += &format!("{} · ", c.label);
            }
            tip += &p.label;
            if tr(&p.mcu) {
                tip += &format!(" · {}", p.mcu.as_deref().unwrap_or(""));
            }
            if tr(&p.func) {
                tip += &format!(" · {}", fn_text(tx, p.func.as_deref().unwrap_or("")));
            }
            let screw = c.style_is("screw");
            g.push(Prim::Pin {
                x: ppx,
                y: ppy,
                r: if screw { 5.6 } else { 4.3 },
                kind: if screw { PinKind::Screw } else { PinKind::Board },
                end: format!("b:{}.{}", c.id, p.k),
                tip: Some(tip),
            });
            if screw {
                g.push(Prim::Line { a: (ppx - 3.5, ppy), b: (ppx + 3.5, ppy), color: css("#555"), sw: 1.4 });
            }
            if c.pin_lbl == Some(false) {
                continue;
            }
            let pl = |x: f64, y: f64, a: Anchor| text(x, y, &p.label, 9.5, ink.pinlbl(), a, Face::Mono);
            if hz && c.pin_rot == Some(true) {
                let below = c.lp_is("above");
                let ty = if below { ppy + 10.0 + py } else { ppy - 10.0 - py };
                let tx0 = ppx + 3.0;
                g.push(Prim::Text { x: tx0, y: ty, s: p.label.clone(), size: 9.5, color: ink.pinlbl(), anchor: if below { Anchor::End } else { Anchor::Start }, rot: true, face: Face::Mono });
            } else if hz {
                g.push(pl(ppx, if c.lp_is("above") { ppy + 18.0 + py } else { ppy - 10.0 - py }, Anchor::Middle));
            } else {
                let right = if tr(&c.pin_side) { c.pin_side.as_deref() == Some("right") } else { !c.lp_is("left") && c.x < b.w / 2.0 };
                let off = 11.0 + px;
                g.push(pl(if right { ppx + off } else { ppx - off }, ppy + 3.5, if right { Anchor::Start } else { Anchor::End }));
            }
        }
        // Stecker-Name
        let lp = c.label_pos.as_deref().filter(|s| !s.is_empty()).unwrap_or("above");
        let cl = |x: f64, y: f64, a: Anchor| text(x, y, &c.label, 10.5, ink.connlbl(), a, Face::Bold);
        if c.rot == Some(true) {
            g.push(Prim::Text { x: x0 - 7.0, y: y0 + h / 2.0, s: c.label.clone(), size: 9.5, color: ink.connlbl(), anchor: Anchor::Middle, rot: true, face: Face::Bold });
        } else if c.label.is_empty() {
        } else if hz && (lp == "left" || lp == "right") {
            g.push(cl(if lp == "left" { x0 - 6.0 } else { x0 + w + 6.0 }, y0 + h / 2.0 + 4.0, if lp == "left" { Anchor::End } else { Anchor::Start }));
        } else if hz {
            let ty = if lp == "below" { y0 + h + (if c.pin_lbl == Some(false) || c.pin_rot == Some(true) { 14.0 } else { 22.0 }) } else { y0 - 6.0 };
            g.push(cl(x0 + w / 2.0, ty, Anchor::Middle));
        } else {
            let right = c.x < b.w / 2.0;
            if lp == "above" {
                g.push(cl(x0 + w / 2.0, y0 - 6.0, Anchor::Middle));
            } else if lp == "below" {
                g.push(cl(x0 + w / 2.0, y0 + h + 14.0, Anchor::Middle));
            } else {
                let longest = c.pins.iter().fold(f64::NEG_INFINITY, |m, p| jmax(m, ulen(&p.label)));
                let off = 20.0 + longest * 5.8;
                g.push(cl(if right { x0 + w + off } else { x0 - off }, y0 + h / 2.0 + 4.0, if right { Anchor::Start } else { Anchor::End }));
            }
        }
        conns.push(ConnG { id: c.id.clone(), fade: !on && cc.is_none(), comp: cc, rect: (x0, y0, w, h), prims: g });
    }

    // ---- draw_hookup
    let mut wires = Vec::new();
    let mut parts = Vec::new();
    let placed = match &hk {
        Some(hk) if !tr(&hk.unavailable) => place_parts(&b, &hk.parts),
        _ => Vec::new(),
    };
    let bx = plan_box(&b, &placed);
    let by_id = |id: &str| placed.iter().rev().find(|p| p.part.id == id);
    for pl in &placed {
        for wi in &pl.part.wires {
            let Some(a) = pl.pins.get(&wi.from) else { continue };
            let at = wi.to.starts_with('@');
            let (z, end_key, end_name) = if at {
                let mut it = wi.to[1..].split('.');
                let pid = it.next().unwrap_or("");
                let pn = it.next().unwrap_or("undefined");
                let other = by_id(pid);
                (
                    other.and_then(|o| o.pins.get(pn)),
                    format!("p:{pid}.{pn}"),
                    match other {
                        Some(o) => format!("{} · {pn}", part_name(tx, &o.part)),
                        None => pn.to_string(),
                    },
                )
            } else {
                let bp = board_pin(&b, &wi.to);
                (
                    bp.map(|(x, y, _, _)| (x, y)),
                    format!("b:{}", wi.to),
                    match bp {
                        Some((_, _, c, i)) => {
                            let first = if c.label.is_empty() { &c.pins[i].label } else { &c.label };
                            format!("{first} · {}", c.pins[i].label)
                        }
                        None => wi.to.clone(),
                    },
                )
            };
            let Some(z) = z else { continue };
            let ends = [format!("p:{}.{}", pl.part.id, wi.from), end_key];
            let tip = format!("{} · {}  →  {end_name}", part_name(tx, &pl.part), wi.from);
            let color = css(&wi.color);
            let explicit_outer = pl.part.outer_pins.as_ref().is_some_and(|o| o.contains(&wi.from));
            let other_row2 = at && by_id(wi.to[1..].split('.').next().unwrap_or("")).is_some_and(|o| o.row2);
            let side = pl.part.side.as_str();
            let cubic = if at && (pl.row2 || other_row2) {
                let (sx, sy) = match side {
                    "top" => (0.0, 1.0),
                    "bottom" => (0.0, -1.0),
                    "left" => (1.0, 0.0),
                    _ => (-1.0, 0.0),
                };
                if pl.row2 && other_row2 {
                    let o = 30.0;
                    [a, (a.0 + sx * o, a.1 + sy * o), (z.0 + sx * o, z.1 + sy * o), z]
                } else {
                    let (p, q) = if pl.row2 { (a, z) } else { (z, a) };
                    let k = GAP2 * 0.55;
                    [p, (p.0 + sx * k, p.1 + sy * k), (q.0 - sx * k, q.1 - sy * k), q]
                }
            } else if at && (pl.part.is_outer() || explicit_outer) {
                let o = 46.0;
                let ox = if side == "left" {
                    -o
                } else if side == "right" {
                    o
                } else {
                    0.0
                };
                let oy = if side == "top" {
                    -o
                } else if side == "bottom" {
                    o
                } else {
                    0.0
                };
                [a, (a.0 + ox, a.1 + oy), (z.0 + ox, z.1 + oy), z]
            } else {
                curve(a, z, side)
            };
            let plain_curve = !(at && (pl.row2 || other_row2)) && !(at && (pl.part.is_outer() || explicit_outer));
            let dot = (plain_curve && !at).then_some(z);
            wires.push(WireG { ends, tip, cubic, color, dot });
        }
    }
    for pl in &placed {
        let mut g = vec![rect(pl.x, pl.y, pl.w, pl.h, 9.0, "#20252b", "#6b7682", 1.2)];
        g.push(text(pl.x + pl.w / 2.0, pl.y + 15.0, &part_name(tx, &pl.part), 11.0, Color32::WHITE, Anchor::Middle, Face::Bold));
        part_glyph(pl, &mut g);
        let ops = outer_pins(&pl.part);
        for (nm, p) in pl.pins.entries() {
            g.push(Prim::Pin { x: p.0, y: p.1, r: 4.0, kind: PinKind::Part, end: format!("p:{}.{}", pl.part.id, nm), tip: None });
            let side = pl.part.side.as_str();
            let outer = !pl.row2 && (ops.contains(&nm) || pl.part.is_outer());
            let (tx0, ty, anchor) = if side == "left" || side == "right" {
                let towards_inside = (side == "left") != outer;
                (if towards_inside { p.0 - 8.0 } else { p.0 + 8.0 }, p.1 + 3.5, if towards_inside { Anchor::End } else { Anchor::Start })
            } else if !pl.row2 && ops.contains(&nm) {
                (p.0, if side == "top" { p.1 - 7.0 } else { p.1 + 14.0 }, Anchor::Middle)
            } else {
                let below = (side == "top") != outer;
                (p.0, if below { p.1 - 7.0 } else { p.1 + 14.0 }, Anchor::Middle)
            };
            g.push(text(tx0, ty, &nm, 9.0, css("#b8c2cc"), anchor, Face::Mono));
        }
        parts.push(PartG { rect: (pl.x, pl.y, pl.w, pl.h), prims: g });
    }
    Scene { vb: (bx.x0, bx.y0, bx.x1 - bx.x0, bx.y1 - bx.y0), base, conns, wires, parts }
}

// ------------------------------------------------------------------ Malen und Maus

/// Plan -> Bildschirm (viewBox „meet“: mittig)
#[derive(Clone, Copy)]
pub struct Tf {
    pub s: f64,
    pub ox: f64,
    pub oy: f64,
    pub vb: Vb,
}
impl Tf {
    pub fn new(area: Rect, vb: Vb) -> Option<Tf> {
        let (w, h) = (f64::from(area.width()), f64::from(area.height()));
        let s = jmin(w / vb.2, h / vb.3);
        if !(s > 0.0) || !s.is_finite() {
            return None;
        }
        Some(Tf { s, ox: f64::from(area.min.x) + (w - vb.2 * s) / 2.0, oy: f64::from(area.min.y) + (h - vb.3 * s) / 2.0, vb })
    }
    pub fn p(&self, x: f64, y: f64) -> Pos2 {
        pos2((self.ox + (x - self.vb.0) * self.s) as f32, (self.oy + (y - self.vb.1) * self.s) as f32)
    }
    pub fn inv(&self, q: Pos2) -> (f64, f64) {
        (self.vb.0 + (f64::from(q.x) - self.ox) / self.s, self.vb.1 + (f64::from(q.y) - self.oy) / self.s)
    }
    fn l(&self, v: f64) -> f32 {
        (v * self.s) as f32
    }
}

/// Was unter der Maus liegt
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Wire(usize),
    Pin { end: String, tip: Option<String> },
    /// Stecker in der Übersicht (zum Anklicken)
    Conn(usize),
    /// Bauteil-Kasten (deckt Kabel darunter ab)
    Part,
}

fn bez(c: &Cubic, t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, cc, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0, a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1)
}
fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}
pub fn wire_dist(c: &Cubic, p: (f64, f64)) -> f64 {
    let mut best = f64::INFINITY;
    let mut prev = c[0];
    for k in 1..=32 {
        let q = bez(c, k as f64 / 32.0);
        best = best.min(seg_dist(p, prev, q));
        prev = q;
    }
    best
}

impl Scene {
    /// Oberstes Ding an der Stelle p (Plan-Einheiten); Reihenfolge wie im SVG: Bauteile über Kabeln über Steckern.
    /// `hl_wires`: hervorgehobene Kabel liegen ganz oben
    pub fn hit(&self, p: (f64, f64), hl_wires: &[usize]) -> Option<Hit> {
        let pin_hit = |prims: &[Prim]| {
            prims.iter().rev().find_map(|q| match q {
                Prim::Pin { x, y, r, end, tip, .. } if ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt() <= r + 1.0 => Some(Hit::Pin { end: end.clone(), tip: tip.clone() }),
                _ => None,
            })
        };
        for &i in hl_wires.iter().rev() {
            if wire_dist(&self.wires[i].cubic, p) <= 7.0 {
                return Some(Hit::Wire(i));
            }
        }
        for g in self.parts.iter().rev() {
            if let Some(h) = pin_hit(&g.prims) {
                return Some(h);
            }
            let (x, y, w, h) = g.rect;
            if p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h {
                return Some(Hit::Part);
            }
        }
        for (i, wg) in self.wires.iter().enumerate().rev() {
            if wire_dist(&wg.cubic, p) <= 7.0 {
                return Some(Hit::Wire(i));
            }
        }
        for (i, g) in self.conns.iter().enumerate().rev() {
            if let Some(h) = pin_hit(&g.prims) {
                return Some(h);
            }
            let (x, y, w, h) = g.rect;
            if g.comp.is_some() && p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h {
                return Some(Hit::Conn(i));
            }
        }
        None
    }

    /// Kabel, die zu einem Treffer gehören (hover in wiringpw.rs): das Kabel selbst oder alle Kabel an diesem Pin
    pub fn hl_wires(&self, h: &Option<Hit>) -> Vec<usize> {
        match h {
            Some(Hit::Wire(i)) => vec![*i],
            Some(Hit::Pin { end, .. }) => self.wires.iter().enumerate().filter(|(_, w)| w.ends.iter().any(|e| e == end)).map(|(i, _)| i).collect(),
            _ => Vec::new(),
        }
    }

    /// alles malen; `hl` = hervorgehobene Kabel, `pick` = Stecker unter der Maus (Übersicht)
    pub fn paint(&self, p: &Painter, tf: &Tf, hl: &[usize], pick: Option<usize>) {
        let ends: Vec<&str> = hl.iter().flat_map(|i| self.wires[*i].ends.iter().map(String::as_str)).collect();
        for q in &self.base {
            paint_prim(p, tf, q, 1.0, &ends, 0.0);
        }
        for (i, g) in self.conns.iter().enumerate() {
            let a = if g.fade { 0.55 } else { 1.0 };
            let thick = if pick == Some(i) { 1.0 } else { 0.0 };
            for q in &g.prims {
                paint_prim(p, tf, q, a, &ends, thick);
            }
        }
        let dim = if hl.is_empty() { 1.0 } else { 0.15 };
        for (i, w) in self.wires.iter().enumerate() {
            if !hl.contains(&i) {
                paint_wire(p, tf, w, dim, false);
            }
        }
        for g in &self.parts {
            for q in &g.prims {
                paint_prim(p, tf, q, 1.0, &ends, 0.0);
            }
        }
        // hervorgehobene Kabel nach vorne (appendChild)
        for &i in hl {
            paint_wire(p, tf, &self.wires[i], 1.0, true);
        }
    }
}

fn fa(c: Color32, a: f32) -> Color32 {
    if a >= 1.0 {
        c
    } else {
        c.gamma_multiply(a)
    }
}

fn paint_wire(p: &Painter, tf: &Tf, w: &WireG, a: f32, hl: bool) {
    let pts = w.cubic.map(|q| tf.p(q.0, q.1));
    let line = |width: f64, col: Color32| {
        p.add(Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(tf.l(width).max(0.5), col))));
    };
    line(if hl { 9.0 } else { 5.0 }, fa(Color32::from_rgba_unmultiplied(0, 0, 0, 136), a));
    if hl {
        // Leuchten (drop-shadow)
        line(11.0, w.color.gamma_multiply(0.25));
        line(8.0, Color32::from_rgba_unmultiplied(255, 255, 255, 60));
    }
    line(if hl { 5.5 } else { 3.0 }, fa(w.color, a));
    // runde Enden
    let r = tf.l(if hl { 2.75 } else { 1.5 });
    p.circle_filled(pts[0], r, fa(w.color, a));
    p.circle_filled(pts[3], r, fa(w.color, a));
    if let Some(d) = w.dot {
        p.circle_filled(tf.p(d.0, d.1), tf.l(3.4), fa(w.color, a));
    }
}

fn corner(tf: &Tf, r: f64) -> egui::CornerRadius {
    egui::CornerRadius::same((r * tf.s).round().clamp(0.0, 255.0) as u8)
}

fn paint_prim(p: &Painter, tf: &Tf, q: &Prim, a: f32, ends: &[&str], thick: f64) {
    match q {
        Prim::Rect { x, y, w, h, r, fill, stroke, sw, dash } => {
            let rr = Rect::from_min_max(tf.p(*x, *y), tf.p(x + w, y + h));
            let swv = if *sw > 0.0 && *stroke != Color32::TRANSPARENT { sw + thick } else { 0.0 };
            let st = Stroke::new(tf.l(swv), fa(*stroke, a));
            if *dash {
                let c = [rr.left_top(), rr.right_top(), rr.right_bottom(), rr.left_bottom(), rr.left_top()];
                p.extend(Shape::dashed_line(&c, st, tf.l(3.0).max(1.0), tf.l(2.0).max(1.0)));
            } else {
                p.rect(rr, corner(tf, *r), fa(*fill, a), if swv > 0.0 { st } else { Stroke::NONE }, StrokeKind::Middle);
            }
        }
        Prim::Circle { cx, cy, r, fill, stroke, sw } => {
            let st = if *sw > 0.0 { Stroke::new(tf.l(*sw), fa(*stroke, a)) } else { Stroke::NONE };
            p.circle(tf.p(*cx, *cy), tf.l(*r), fa(*fill, a), st);
        }
        Prim::Ellipse { cx, cy, rx, ry, fill, stroke, sw } => {
            p.add(Shape::Ellipse(egui::epaint::EllipseShape {
                center: tf.p(*cx, *cy),
                radius: vec2(tf.l(*rx), tf.l(*ry)),
                fill: fa(*fill, a),
                stroke: Stroke::new(tf.l(*sw), fa(*stroke, a)),
                angle: 0.0,
            }));
        }
        Prim::Line { a: p0, b: p1, color, sw } => {
            p.line_segment([tf.p(p0.0, p0.1), tf.p(p1.0, p1.1)], Stroke::new(tf.l(*sw), fa(*color, a)));
        }
        Prim::Path { pts, closed, fill, stroke, sw } => {
            let sp: Vec<Pos2> = pts.iter().map(|q| tf.p(q.0, q.1)).collect();
            if *closed && *fill != Color32::TRANSPARENT && sp.len() >= 3 {
                let flat: Vec<f64> = pts.iter().flat_map(|q| [q.0, q.1]).collect();
                let tri = crate::earcut::earcut(&flat, &[], 2);
                let mut m = egui::Mesh::default();
                let col = fa(*fill, a);
                for v in &sp {
                    m.colored_vertex(*v, col);
                }
                for t in tri.chunks(3) {
                    if t.len() == 3 {
                        m.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32);
                    }
                }
                p.add(Shape::mesh(m));
            }
            if *sw > 0.0 && *stroke != Color32::TRANSPARENT {
                let st = Stroke::new(tf.l(*sw), fa(*stroke, a));
                if *closed {
                    p.add(Shape::closed_line(sp, st));
                } else {
                    p.add(Shape::line(sp, st));
                }
            }
        }
        Prim::Glow { x, y, w, h, color } => {
            let rr = Rect::from_min_max(tf.p(*x, *y), tf.p(x + w, y + h));
            p.rect_filled(rr.expand(tf.l(3.0)), corner(tf, 4.0), fa(color.gamma_multiply(0.35), a));
        }
        Prim::Pin { x, y, r, kind, end, .. } => {
            let (fill, stroke) = match kind {
                PinKind::Board => ("#d4af37", "#6b5512"),
                PinKind::Screw => ("#b9bec5", "#555"),
                PinKind::Part => ("#cfd5dc", "#333"),
            };
            let on = ends.contains(&end.as_str());
            let st = if on { Stroke::new(tf.l(2.5), Color32::WHITE) } else { Stroke::new(tf.l(1.0), fa(css(stroke), a)) };
            p.circle(tf.p(*x, *y), tf.l(*r), fa(css(fill), a), st);
        }
        Prim::Text { x, y, s, size, color, anchor, rot, face } => paint_text(p, tf, (*x, *y), s, *size, fa(*color, a), *anchor, *rot, *face),
    }
}

/// Text wie SVG <text>: (x, y) = Grundlinie am Anker; gedreht = rotate(-90) um diesen Punkt
#[allow(clippy::too_many_arguments)]
fn paint_text(p: &Painter, tf: &Tf, at: (f64, f64), s: &str, size: f64, color: Color32, anchor: Anchor, rot: bool, face: Face) {
    let px = tf.l(size);
    if px < 3.0 || s.is_empty() {
        return;
    }
    let font = match face {
        Face::Mono => theme::mono(px),
        Face::Bold => theme::font(px, W::Bold),
        Face::Reg => theme::font(px, W::Regular),
    };
    // Emoji, die die Schrift nicht hat: Ersatz (part_glyph)
    let mut s = s.to_string();
    if !p.fonts_mut(|f| f.has_glyphs(&font, &s)) {
        if let Some(alt) = stand_in(&s) {
            s = alt.to_string();
        } else {
            for (c, alt) in CHAR_STAND_IN {
                if s.contains(*c) && !p.fonts_mut(|f| f.has_glyph(&font, *c)) {
                    s = s.replace(*c, alt);
                }
            }
        }
    }
    let g = p.layout_no_wrap(s, font, color);
    let w = g.size().x;
    let base = g.rows.first().and_then(|r| r.row.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(px * 0.8);
    let dx = match anchor {
        Anchor::Start => 0.0,
        Anchor::Middle => -w / 2.0,
        Anchor::End => -w,
    };
    let a = tf.p(at.0, at.1);
    let shape = if rot {
        // Versatz (dx, -base) um -90° gedreht: (-base, -dx)
        egui::epaint::TextShape::new(a + vec2(-base, -dx), g, color).with_angle(-std::f32::consts::FRAC_PI_2)
    } else {
        egui::epaint::TextShape::new(a + vec2(dx, -base), g, color)
    };
    p.add(shape);
}

/// Zoom-Zustand (je Plan)
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Zoom {
    pub base: Vb,
    pub cur: Vb,
}

fn zoom_hint(p: &Painter, w: f32, tx: &Texts) -> std::sync::Arc<egui::Galley> {
    p.layout(tx.t("wr.zoom.hint"), theme::font(9.1, W::Regular), theme::MUTED.gamma_multiply(0.75), (w - 132.0).max(60.0))
}

/// Höhe des Kastens bei Breite `w` (.wr-draw): Hinweiszeile, dann die Zeichnung in ihrem Seitenverhältnis – höchstens
/// Fensterhöhe − 250, aber immer mindestens 320 erlaubt
pub fn draw_height(ui: &egui::Ui, w: f32, vb: Vb, win_h: f32, tx: &Texts) -> f32 {
    20.0 + zoom_hint(ui.painter(), w, tx).size().y.max(30.0) + svg_height(w - 12.0, vb, win_h)
}
fn svg_height(w: f32, vb: Vb, win_h: f32) -> f32 {
    let natural = w * (vb.3 / vb.2.max(1.0)) as f32;
    natural.min((win_h - 250.0).max(320.0)).max(60.0)
}

/// Zeichnung samt Knöpfen und Maus in die Fläche r. Rückgabe: angeklicktes Bauteil (Stecker in der Übersicht)
pub fn draw_ui(ui: &mut egui::Ui, r: Rect, sc: &Scene, zoom: &mut Zoom, tx: &Texts) -> Option<String> {
    use crate::theme::{BORDER, MUTED, TEXT};
    if zoom.base != sc.vb {
        *zoom = Zoom { base: sc.vb, cur: sc.vb };
    }
    // die Zeichnung bleibt auch im hellen Thema dunkel: Farben von Board und Kabeln wie in echt
    let from = crate::lighttheme::mark(ui.ctx(), ui.layer_id());
    let p = ui.painter().with_clip_rect(r);
    p.rect(r, 12, css("#0f1215"), Stroke::new(1.0, BORDER), StrokeKind::Inside);
    // Hinweis oben links, Knöpfe oben rechts (wr-zoom-hint, wr-zoom)
    let hint = zoom_hint(&p, r.width(), tx);
    let hint_h = hint.size().y;
    p.galley(r.min + vec2(12.0, 8.0), hint, MUTED);
    let area = Rect::from_min_max(pos2(r.min.x + 6.0, r.min.y + 14.0 + hint_h.max(30.0)), r.max - vec2(6.0, 6.0));
    let resp = ui.interact(area, egui::Id::unique("wr-draw"), Sense::click_and_drag());
    let mut picked = None;
    if let Some(tf) = Tf::new(area, zoom.cur) {
        let zoomed = zoom.cur.2 < zoom.base.2 - 1e-6;
        // Zoomen: Strg/⌘ + Mausrad, zwei Finger; Doppelklick näher heran
        if let Some(hp) = resp.hover_pos() {
            let f = f64::from(ui.input(|i| i.zoom_delta()));
            if (f - 1.0).abs() > 1e-6 {
                let (px, py) = tf.inv(hp);
                zoom.cur = zoom_at(zoom.cur, zoom.base, px, py, f);
            }
        }
        if resp.double_clicked() {
            if let Some(hp) = resp.interact_pointer_pos() {
                let (px, py) = tf.inv(hp);
                zoom.cur = zoom_at(zoom.cur, zoom.base, px, py, 2.0);
            }
        }
        if zoomed && resp.dragged() {
            let d = resp.drag_delta();
            zoom.cur = clamp_vb((zoom.cur.0 - f64::from(d.x) / tf.s, zoom.cur.1 - f64::from(d.y) / tf.s, zoom.cur.2, zoom.cur.3), zoom.base);
        }
        let tf = Tf::new(area, zoom.cur).unwrap_or(tf);
        let hit = if resp.dragged() { None } else { resp.hover_pos().and_then(|hp| sc.hit(tf.inv(hp), &[])) };
        let hl = sc.hl_wires(&hit);
        // über hervorgehobenen Kabeln nochmals (sie liegen oben)
        let hit = match (&hit, resp.hover_pos()) {
            (Some(_), Some(hp)) if !hl.is_empty() => sc.hit(tf.inv(hp), &hl).or(hit),
            _ => hit,
        };
        let pick = match &hit {
            Some(Hit::Conn(i)) => Some(*i),
            _ => None,
        };
        sc.paint(&p.with_clip_rect(area), &tf, &hl, pick);
        let tip = match &hit {
            Some(Hit::Wire(i)) => Some(sc.wires[*i].tip.clone()),
            Some(Hit::Pin { tip, .. }) => tip.clone(),
            _ => None,
        };
        let click_comp = |h: &Option<Hit>| match h {
            Some(Hit::Conn(i)) => sc.conns[*i].comp.clone(),
            Some(Hit::Pin { end, .. }) => {
                let cid = end.strip_prefix("b:").and_then(|e| e.split('.').next()).unwrap_or("");
                sc.conns.iter().find(|c| c.id == cid).and_then(|c| c.comp.clone())
            }
            _ => None,
        };
        if resp.clicked() {
            picked = click_comp(&hit);
        }
        if click_comp(&hit).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        } else if zoomed {
            ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        } else if matches!(hit, Some(Hit::Wire(_))) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
        }
        if let Some(t) = tip {
            let t = crate::emotext::stand_ins(&p, &theme::font(12.0, W::Regular), t);
            resp.clone().on_hover_text_at_pointer(t);
        }
    }
    // Knöpfe + − ⤢ (⤢ fehlt in der Schrift: gemalt)
    let mut x = r.max.x - 10.0;
    for (z, key, sym) in [("fit", "wr.zoom.fit", ""), ("out", "wr.zoom.out", "−"), ("in", "wr.zoom.in", "+")] {
        let br = Rect::from_min_size(pos2(x - 30.0, r.min.y + 10.0), vec2(30.0, 30.0));
        x -= 34.0;
        let b = ui.interact(br, egui::Id::unique(("wr-z", z)), Sense::click());
        p.rect(br, 8, if b.hovered() { Color32::from_rgba_unmultiplied(48, 56, 66, 242) } else { Color32::from_rgba_unmultiplied(27, 32, 38, 235) }, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        if z == "fit" {
            crate::emotext::expand_arrows(&p, br.center(), 5.5, TEXT);
        } else {
            p.text(br.center(), egui::Align2::CENTER_CENTER, sym, theme::font(17.0, W::Regular), TEXT);
        }
        let clicked = b.clicked();
        b.on_hover_text(tx.t(key));
        if clicked {
            let (cx, cy) = (zoom.cur.0 + zoom.cur.2 / 2.0, zoom.cur.1 + zoom.cur.3 / 2.0);
            zoom.cur = match z {
                "in" => zoom_at(zoom.cur, zoom.base, cx, cy, 1.5),
                "out" => zoom_at(zoom.cur, zoom.base, cx, cy, 1.0 / 1.5),
                _ => zoom.base,
            };
        }
    }
    crate::lighttheme::keep(ui.ctx(), ui.layer_id(), from);
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn placed(board: &str, comp: &str) -> (Board, Vec<Placed>) {
        let bv = boards::board(board);
        let b: Board = parse(bv);
        let hk: Hookup = parse(&bv["hookups"][comp]);
        let v = place_parts(&b, &hk.parts);
        (b, v)
    }
    fn find<'a>(v: &'a [Placed], id: &str) -> &'a Placed {
        v.iter().find(|p| p.part.id == id).unwrap()
    }
    fn base_w() -> Wiring {
        Wiring::load(&Settings::from_map(Default::default()))
    }

    // --- dieselben Tests wie in wiringpw.rs

    #[test]
    fn inverter_sits_in_a_second_row_with_straight_wires() {
        let (_, v) = placed("6pack", "vevorSp");
        let (at1, srel, iso) = (find(&v, "at1"), find(&v, "srel"), find(&v, "iso"));
        assert!(at1.row2 && !srel.row2 && !iso.row2);
        assert!(at1.y + at1.h + GAP2 - 0.01 <= srel.y);
        for pn in ["X4", "COM", "VL1"] {
            assert_eq!(at1.pins.get(pn).unwrap().1, at1.y + at1.h);
        }
        assert_eq!(at1.pins.get("X4").unwrap().0, srel.pins.get("14").unwrap().0);
        assert_eq!(at1.pins.get("VL1").unwrap().0, iso.pins.get("OUT+").unwrap().0);
        let com = at1.pins.get("COM").unwrap().0;
        let (a, b) = (iso.pins.get("OUT−").unwrap().0, srel.pins.get("11").unwrap().0);
        assert!(com >= a.min(b) - 0.01 && com <= a.max(b) + 0.01);
        assert!(at1.pins.get("VL1").unwrap().0 < com && com < at1.pins.get("X4").unwrap().0);
    }

    #[test]
    fn parts_with_a_board_wire_stay_in_the_first_row() {
        for (board, comp) in [("6pack", "vevorSp"), ("6pack", "lathe"), ("cnc-shield-v3", "plasma"), ("cnc-shield-v3", "extdrv")] {
            let (_, v) = placed(board, comp);
            for p in &v {
                assert_eq!(p.row2, in_row2(&p.part) && v.iter().any(|q| q.part.side == p.part.side && !in_row2(&q.part)), "{board} {comp} {}", p.part.id);
                if has_board_wire(&p.part) {
                    assert!(!p.row2);
                }
            }
        }
    }

    #[test]
    fn second_row_parts_never_overlap() {
        for b in boards::boards() {
            let id = b["id"].as_str().unwrap();
            for comp in boards::COMPS {
                if b["hookups"][comp].is_null() {
                    continue;
                }
                let (_, v) = placed(id, comp);
                for (i, p) in v.iter().enumerate() {
                    for q in &v[i + 1..] {
                        let apart = p.x + p.w <= q.x + 0.01 || q.x + q.w <= p.x + 0.01 || p.y + p.h <= q.y + 0.01 || q.y + q.h <= p.y + 0.01;
                        assert!(apart || !(p.row2 || q.row2), "{id} {comp}: {} / {}", p.part.id, q.part.id);
                    }
                }
            }
        }
    }

    #[test]
    fn pin_spots_follow_targets_and_keep_apart() {
        assert_eq!(row2_pin_spots(&[Some(100.0), Some(200.0)], 50.0, 300.0), vec![100.0, 200.0]);
        let s = row2_pin_spots(&[Some(110.0), Some(100.0)], 50.0, 300.0);
        assert!(s[1] < s[0] && (s[0] - s[1] - 22.0).abs() < 1e-9);
        let s = row2_pin_spots(&[None, Some(0.0)], 50.0, 300.0);
        assert_eq!(s, vec![90.0, 68.0]);
        assert_eq!(row2_pin_spots(&[Some(1.0), Some(1.0), Some(1.0)], 0.0, 60.0), vec![18.0, 30.0, 42.0]);
    }

    #[test]
    fn zoom_keeps_the_point_and_stays_inside_the_plan() {
        let base: Vb = (0.0, 0.0, 800.0, 400.0);
        let z = zoom_at(base, base, 200.0, 100.0, 2.0);
        assert_eq!(z, (100.0, 50.0, 400.0, 200.0));
        assert_eq!(zoom_at(z, base, 0.0, 0.0, 0.1), base);
        let far = zoom_at(base, base, 400.0, 200.0, 100.0);
        assert!((far.2 - 100.0).abs() < 1e-9 && (far.3 - 50.0).abs() < 1e-9);
        assert_eq!(clamp_vb((-50.0, 900.0, 400.0, 200.0), base), (0.0, 200.0, 400.0, 200.0));
    }

    // --- genau nachgerechnet aus wiringpw.rs (Shield, Netzteil links: pwr x 30 y 373, waagerecht, Abstand 48)

    #[test]
    fn shield_power_supply_sits_exactly_where_the_app_puts_it() {
        let (b, v) = placed("cnc-shield-v3", "psu");
        let (_, _, c, i) = board_pin(&b, "pwr.+").unwrap();
        assert_eq!(pin_pos(c, i), (338.0, 543.0));
        assert_eq!(board_pin(&b, "pwr.-").map(|q| (q.0, q.1)), Some((290.0, 543.0)));
        assert_eq!(v.len(), 1);
        let psu = &v[0];
        // links: x = 260 − 86 − 150; Mitte beim Ziel 543 → 543 − 58/2
        assert_eq!((psu.x, psu.y, psu.w, psu.h, psu.row2), (24.0, 514.0, 150.0, 58.0, false));
        assert_eq!(psu.pins.entries(), vec![("+".to_string(), (174.0, 540.0)), ("-".to_string(), (174.0, 562.4))]);
        assert_eq!(plan_box(&b, &v), Bx { x0: 12.0, y0: 140.0, x1: 940.0, y1: 717.0 });
        let tx = Texts::new("en");
        let sc = scene(&Wiring { comp: "psu".into(), ..base_w() }, &tx);
        assert_eq!(sc.vb, (12.0, 140.0, 928.0, 577.0));
        assert_eq!(sc.wires.len(), 2);
        let w = &sc.wires[0];
        assert_eq!(w.ends, ["p:psu.+".to_string(), "b:pwr.+".to_string()]);
        // Bogen nach links: Steuerpunkte 60 vom Anfang, 0,6 × 60 vor dem Ende
        assert_eq!(w.cubic, [(174.0, 540.0), (234.0, 540.0), (302.0, 543.0), (338.0, 543.0)]);
        assert_eq!(w.dot, Some((338.0, 543.0)));
        assert_eq!(w.tip, format!("{} · +  →  12-36V · +", tx.t("wr.part.psu")));
        assert_eq!(w.color, css("#e5484d"));
        // Plan ohne Bauteile (Übersicht): nur Board und Beschriftung
        let sc = scene(&base_w(), &tx);
        assert_eq!(sc.vb, (220.0, 140.0, 720.0, 577.0));
        assert!(sc.wires.is_empty() && sc.parts.is_empty());
        // Übersicht: Netzteil-Stecker in der Farbe des Netzteils und anklickbar
        let pwr = sc.conns.iter().find(|c| c.id == "pwr").unwrap();
        assert_eq!((pwr.comp.as_deref(), pwr.fade), (Some("psu"), false));
        // Schraubklemme: Rand 4 längs, 11 quer → x0 = 260 + 30 − 7 − 4, Breite 48 + 14 + 8
        assert_eq!(pwr.rect, (279.0, 525.0, 70.0, 36.0));
    }

    #[test]
    fn spread_and_part_sizes_like_the_app() {
        // zwei Teile wollen an dieselbe Stelle: der zweite schließt mit 10 Abstand an; hinten zu lang: zurückschieben
        assert_eq!(spread(&[100.0, 100.0], &[58.0, 58.0], 12.0, 800.0), vec![71.0, 139.0]);
        assert_eq!(spread(&[790.0, 790.0], &[58.0, 58.0], 12.0, 800.0), vec![674.0, 742.0]);
        let p = |kind: &str, n: usize| Part { kind: kind.into(), pins: (0..n).map(|k| k.to_string()).collect(), ..Default::default() };
        assert_eq!(part_size(&p("motor", 4), true), (150.0, 90.0));
        assert_eq!(part_size(&p("motor", 4), false), (130.0, 62.0));
        assert_eq!(part_size(&p("selsw", 3), false), (160.0, 62.0));
        // Relais: Außenklemmen zählen mit
        assert_eq!(part_size(&p("relay", 1), true), (150.0, 58.0));
        assert_eq!(outer_pins(&p("extdrv", 0)).len(), 6);
        // Ganzzahl-Pins zuerst, wie ein JavaScript-Objekt
        let mut m = PinMap::default();
        m.put("B", (0.0, 0.0));
        m.put("10", (1.0, 0.0));
        m.put("2", (2.0, 0.0));
        m.put("01", (3.0, 0.0));
        let order: Vec<String> = m.entries().into_iter().map(|e| e.0).collect();
        assert_eq!(order, vec!["2", "10", "B", "01"]);
    }

    #[test]
    fn colours_from_css() {
        assert_eq!(css("#e5484d"), Color32::from_rgb(0xe5, 0x48, 0x4d));
        assert_eq!(css("#fff"), Color32::WHITE);
        assert_eq!(css("#000a"), Color32::from_rgba_unmultiplied(0, 0, 0, 0xaa));
        assert_eq!(css("rgba(255,255,255,0.55)"), Color32::from_rgba_unmultiplied(255, 255, 255, 140));
        assert_eq!(css("transparent"), Color32::TRANSPARENT);
    }

    /// alle Sensor-Arten (Endschalter/Längensensor haben eigene Pläne)
    fn every_choice() -> Vec<Wiring> {
        let base = base_w();
        let mut v = Vec::new();
        for bv in boards::boards() {
            let id = bv["id"].as_str().unwrap_or("").to_string();
            for comp in std::iter::once("overview").chain(boards::COMPS) {
                for sen in ["mech", "npn", "pnp"] {
                    if sen != "mech" && comp != "limits" && comp != "probe" {
                        continue;
                    }
                    v.push(Wiring { board: id.clone(), comp: comp.into(), sen_type: sen.into(), clone: "Y".into(), ..base.clone() });
                }
            }
        }
        v
    }

    #[test]
    fn every_wire_ends_on_a_pin_that_exists() {
        let tx = Texts::new("en");
        let mut n = 0;
        for w in every_choice() {
            let sc = scene(&w, &tx);
            let bv = boards::board(&w.board);
            let mut hkv = bv["hookups"][&w.comp].clone();
            if hkv.is_null() || hkv["unavailable"].as_str().is_some_and(|s| !s.is_empty()) {
                assert!(sc.wires.is_empty() && sc.parts.is_empty(), "{} {}", w.board, w.comp);
                continue;
            }
            if (w.comp == "limits" || w.comp == "probe") && w.sen_type != "mech" {
                hkv = boards::sensor_hookup(bv, &hkv, &w.sen_type, w.sen_volt);
            }
            let hk: Hookup = parse(&hkv);
            let want: usize = hk.parts.iter().map(|p| p.wires.len()).sum();
            assert_eq!(sc.wires.len(), want, "{} {} {}: a wire has no pin at one end", w.board, w.comp, w.sen_type);
            // beide Enden liegen genau auf einem gezeichneten Pin
            let pins: Vec<(String, (f64, f64))> = sc.conns.iter().flat_map(|c| &c.prims).chain(sc.parts.iter().flat_map(|p| &p.prims)).filter_map(|q| match q {
                Prim::Pin { x, y, end, .. } => Some((end.clone(), (*x, *y))),
                _ => None,
            }).collect();
            for wg in &sc.wires {
                for (e, at) in wg.ends.iter().zip([wg.cubic[0], wg.cubic[3]]) {
                    let hit = pins.iter().any(|(k, p)| k == e && *p == at) || wg.ends.iter().any(|k| pins.iter().any(|(pk, p)| pk == k && *p == at));
                    assert!(hit, "{} {}: {e} {:?}", w.board, w.comp, at);
                }
                n += 1;
            }
            // jedes Bauteil liegt im Ausschnitt
            for p in &sc.parts {
                let (x, y, ww, hh) = p.rect;
                assert!(x >= sc.vb.0 && y >= sc.vb.1 && x + ww <= sc.vb.0 + sc.vb.2 + 1e-9 && y + hh <= sc.vb.1 + sc.vb.3 + 1e-9, "{} {}", w.board, w.comp);
            }
        }
        assert!(n > 500, "{n}");
    }

    #[test]
    fn hovering_a_part_pin_lights_its_wires() {
        let tx = Texts::new("en");
        let sc = scene(&Wiring { comp: "psu".into(), ..base_w() }, &tx);
        let h = sc.hit((174.0, 540.0), &[]);
        assert_eq!(h, Some(Hit::Pin { end: "p:psu.+".into(), tip: None }));
        assert_eq!(sc.hl_wires(&h), vec![0]);
        // mitten auf dem Kabel
        let mid = bez(&sc.wires[1].cubic, 0.5);
        assert_eq!(sc.hit(mid, &[]), Some(Hit::Wire(1)));
        // freier Board-Pin: Hinweis wie title in der App
        let free = sc.conns.iter().flat_map(|c| &c.prims).find_map(|q| match q {
            Prim::Pin { x, y, end, tip, .. } if end.starts_with("b:mx.") => Some(((*x, *y), tip.clone())),
            _ => None,
        });
        let (at, tip) = free.unwrap();
        assert!(matches!(sc.hit(at, &[]), Some(Hit::Pin { tip: Some(t), .. }) if Some(t.clone()) == tip));
        // Bauteil-Kasten deckt ab
        assert_eq!(sc.hit((100.0, 530.0), &[]), Some(Hit::Part));
    }

    #[test]
    fn every_plan_draws_without_a_screen() {
        let tx = Texts::new("pl");
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut z = Zoom::default();
        for w in every_choice() {
            let sc = scene(&w, &tx);
            for size in [vec2(900.0, 600.0), vec2(300.0, 200.0), vec2(0.0, 0.0)] {
                let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let r = Rect::from_min_size(pos2(10.0, 10.0), size);
                    assert_eq!(draw_ui(ui, r, &sc, &mut z, &tx), None, "drawing alone picks nothing");
                });
            }
            assert_eq!(z.base, sc.vb);
        }
    }

    #[test]
    fn drawing_keeps_its_shape_until_the_window_is_too_low() {
        assert_eq!(svg_height(800.0, (0.0, 0.0, 1000.0, 500.0), 900.0), 400.0);
        assert_eq!(svg_height(800.0, (0.0, 0.0, 1000.0, 1000.0), 840.0), 590.0);
        assert_eq!(svg_height(800.0, (0.0, 0.0, 1000.0, 1000.0), 400.0), 320.0);
    }

    #[test]
    fn part_signs_exist_in_the_font_or_have_a_stand_in() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let f = theme::font(18.0, W::Regular);
        let kinds = ["probe", "wls", "laser", "relay", "srel", "vfd", "plasma", "thc", "pump", "door", "extdrv", "iso", "spm", "bldc", "pot", "rsw", "tacho", "nvr", "selsw", "valve", "psw", "vfr", "clamp", "runc", "flow", "foot", "button", "lamp", "flame", "buzzer", "lcd", "x"];
        for g in kinds.iter().map(|k| glyph_text(k)).chain(["⎓", "→|"]) {
            let ok = ctx.fonts_mut(|x| x.has_glyphs(&f, g) || stand_in(g).is_some_and(|alt| x.has_glyphs(&f, alt)));
            assert!(ok, "{g}");
        }
        // alle Beschriftungen der Pläne (Pins, Stecker, Bauteile) in ihrer Schrift; Knöpfe + −
        let mut missing = std::collections::BTreeSet::new();
        let tx = Texts::new("en");
        for w in every_choice() {
            let sc = scene(&w, &tx);
            let all = sc.base.iter().chain(sc.conns.iter().flat_map(|c| &c.prims)).chain(sc.parts.iter().flat_map(|p| &p.prims));
            for q in all {
                if let Prim::Text { s, face, .. } = q {
                    let font = match face {
                        Face::Mono => theme::mono(10.0),
                        Face::Bold => theme::font(10.0, W::Bold),
                        Face::Reg => theme::font(10.0, W::Regular),
                    };
                    if stand_in(s).is_none() {
                        for ch in s.chars() {
                            if !ctx.fonts_mut(|x| x.has_glyph(&font, ch)) && !CHAR_STAND_IN.iter().any(|e| e.0 == ch) {
                                missing.insert((ch, format!("{face:?}")));
                            }
                        }
                    }
                }
            }
        }
        for ch in "+−".chars() {
            if !ctx.fonts_mut(|x| x.has_glyph(&theme::font(17.0, W::Regular), ch)) {
                missing.insert((ch, "button".into()));
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        // jeder Ersatz steht in jeder Schrift der Zeichnung
        for (_, alt) in STAND_IN {
            for font in [theme::font(18.0, W::Regular), theme::font(10.0, W::Regular)] {
                assert!(ctx.fonts_mut(|x| x.has_glyphs(&font, alt)), "{alt}");
            }
        }
    }
}
