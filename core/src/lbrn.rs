//! DATEIEN AUS LIGHTBURN LESEN (.lbrn2 und das ältere .lbrn): Formen, Bilder und die Werte ihrer Ebenen.
//!
//! Das Format ist XML mit Maßen in mm und mm/s. Eigener, kleiner Leser (kein DOCTYPE, keine Verweise nach außen, feste
//! Obergrenzen), weil die Zahlen hier als Text in den Elementen stehen und Bilder als sehr lange Eigenschaft.
//! Was das Programm nicht genauso kann (Unter-Ebenen, Punkt-Modus …), steht danach in `Doc::notes`: der Nutzer
//! erfährt es, geraten wird nichts. Formen, die LightBurn nicht lasern würde (Ausgabe aus, Werkzeug-Ebenen T1/T2,
//! ausgeblendet), tragen `Cut::off`.
//!
//! Regeln des Formats, die man der Datei nicht ansieht:
//!  - XForm `a b c d e f`: x' = a·x + c·y + e, y' = b·x + d·y + f; bei Gruppen kommt erst die Form, dann die Gruppe
//!  - Punkte (`VertID`) und Linien (`PrimID`) werden in der ganzen Datei geteilt, unabhängig voneinander
//!  - ein Griff `c0x1` ohne `c0y` heißt „kein Griff“; sonst ist eine fehlende Hälfte 0
//!  - der Umriss eines Textes (`BackupPath`) liegt im Text: seine eigene XForm ist nur eine Kopie und zählt nicht
//!  - Zeile 0 eines Bildes liegt bei −H/2; `MirrorX`/`MirrorY` sagen, in welcher Richtung LightBurn die Achse zeigt
use crate::gcodesim::hypot2;
use crate::importplt::{arc_segments, CURVE_TOL};
use crate::jsmath;
use base64::Engine;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

const MAX_DEPTH: usize = 80;
const MAX_NODES: usize = 3_000_000;
const MAX_SHAPES: usize = 200_000;
const MAX_POINTS: usize = 6_000_000;
/// größter Abstand vom Ursprung (mm), der noch eine Zeichnung sein kann
const FAR: f64 = 1e6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fail {
    /// kein LightBurn oder kaputt
    Broken,
    TooBig,
}

// ===================================================================== XML

struct El<'a> {
    tag: &'a str,
    attrs: Vec<(&'a str, Cow<'a, str>)>,
    text: Cow<'a, str>,
    kids: Vec<usize>,
}

struct Tree<'a>(Vec<El<'a>>);

/// `&lt;` … `&#x41;` auflösen; ein unbekannter Name bleibt stehen
fn plain(s: &str) -> Cow<'_, str> {
    if !s.contains('&') {
        return Cow::Borrowed(s);
    }
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let c = end.and_then(|e| match &rest[1..e] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => {
                let n = n.strip_prefix('#')?;
                let v = match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => n.parse().ok()?,
                };
                char::from_u32(v)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn xml(t: &str) -> Result<Tree<'_>, Fail> {
    let t = t.strip_prefix('\u{feff}').unwrap_or(t);
    let mut els: Vec<El> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut rest = t;
    loop {
        let Some(i) = rest.find('<') else {
            // nach der Wurzel darf nur noch Leerraum kommen
            return if open.is_empty() && !els.is_empty() && rest.trim().is_empty() { Ok(Tree(els)) } else { Err(Fail::Broken) };
        };
        let words = &rest[..i];
        if let Some(&o) = open.last() {
            if els[o].text.trim().is_empty() {
                els[o].text = plain(words);
            }
        } else if !words.trim().is_empty() {
            return Err(Fail::Broken);
        }
        rest = &rest[i + 1..];
        if let Some(r) = rest.strip_prefix("!--") {
            rest = &r[r.find("-->").ok_or(Fail::Broken)? + 3..];
        } else if let Some(r) = rest.strip_prefix('?') {
            rest = &r[r.find("?>").ok_or(Fail::Broken)? + 2..];
        } else if let Some(r) = rest.strip_prefix('/') {
            let e = r.find('>').ok_or(Fail::Broken)?;
            let o = open.pop().ok_or(Fail::Broken)?;
            if els[o].tag != r[..e].trim() {
                return Err(Fail::Broken);
            }
            rest = &r[e + 1..];
        } else if rest.starts_with('!') {
            return Err(Fail::Broken);
        } else {
            if open.is_empty() && !els.is_empty() {
                return Err(Fail::Broken);
            }
            let (el, r, closed) = start_tag(rest)?;
            if els.len() >= MAX_NODES || open.len() >= MAX_DEPTH {
                return Err(Fail::TooBig);
            }
            let n = els.len();
            els.push(el);
            if let Some(&o) = open.last() {
                els[o].kids.push(n);
            }
            if !closed {
                open.push(n);
            }
            rest = r;
        }
    }
}

/// ab dem Namen: Element, Rest hinter `>`, gleich wieder zu?
fn start_tag(t: &str) -> Result<(El<'_>, &str, bool), Fail> {
    let end = t.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').ok_or(Fail::Broken)?;
    if end == 0 {
        return Err(Fail::Broken);
    }
    let mut el = El { tag: &t[..end], attrs: vec![], text: Cow::Borrowed(""), kids: vec![] };
    let mut r = t[end..].trim_start();
    loop {
        if let Some(r) = r.strip_prefix("/>") {
            return Ok((el, r, true));
        }
        if let Some(r) = r.strip_prefix('>') {
            return Ok((el, r, false));
        }
        let eq = r.find('=').ok_or(Fail::Broken)?;
        let name = r[..eq].trim();
        if name.is_empty() || name.contains(['<', '>', '"']) {
            return Err(Fail::Broken);
        }
        r = r[eq + 1..].trim_start();
        let q = r.chars().next().filter(|c| matches!(c, '"' | '\'')).ok_or(Fail::Broken)?;
        r = &r[1..];
        let e = r.find(q).ok_or(Fail::Broken)?;
        el.attrs.push((name, plain(&r[..e])));
        r = r[e + 1..].trim_start();
    }
}

impl<'a> El<'a> {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_ref())
    }
    fn num(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(number)
    }
}

impl<'a> Tree<'a> {
    fn kid(&self, n: usize, tag: &str) -> Option<usize> {
        self.0[n].kids.iter().copied().find(|&k| self.0[k].tag == tag)
    }
    /// `<name Value="…"/>`
    fn val(&self, n: usize, tag: &str) -> Option<&str> {
        self.0[self.kid(n, tag)?].get("Value")
    }
}

fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

// ===================================================================== Lage

/// a b c d e f
type M = [f64; 6];
const ONE: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// erst `k`, dann `p`
fn mul(p: &M, k: &M) -> M {
    [
        p[0] * k[0] + p[2] * k[1],
        p[1] * k[0] + p[3] * k[1],
        p[0] * k[2] + p[2] * k[3],
        p[1] * k[2] + p[3] * k[3],
        p[0] * k[4] + p[2] * k[5] + p[4],
        p[1] * k[4] + p[3] * k[5] + p[5],
    ]
}
fn at(m: &M, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}
/// größte Streckung
fn stretch(m: &M) -> f64 {
    let (p, q) = (hypot2(m[0], m[1]), hypot2(m[2], m[3]));
    p.max(q)
}
/// Kreise bleiben Kreise: gleiche Streckung in beiden Richtungen, rechter Winkel
fn round_stays(m: &M) -> bool {
    let (p, q) = (hypot2(m[0], m[1]), hypot2(m[2], m[3]));
    p > 0.0 && (p - q).abs() <= 1e-5 * p && (m[0] * m[2] + m[1] * m[3]).abs() <= 1e-5 * p * p
}

// ===================================================================== Ergebnis

#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    Line { pts: Vec<[f64; 2]>, closed: bool },
    Circle { c: [f64; 2], r: f64 },
    /// Ecken links unten, rechts unten, rechts oben, links oben (wie das Bild gesehen wird) und Nummer in `Doc::images`
    Image { quad: [[f64; 2]; 4], img: usize, bright: f64, contrast: f64, gamma: f64 },
    /// Text ohne gespeicherten Umriss: Schriftgröße `h` in mm, Ausrichtung 0/1/2, Lage
    Text { text: String, font: String, bold: bool, italic: bool, h: f64, ah: i32, av: i32, m: [f64; 6] },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub geo: Geo,
    /// Nummer in `Doc::cuts`
    pub cut: usize,
    /// Formen mit gleicher Nummer gehören zusammen (oberste Gruppe oder ein Text)
    pub group: Option<usize>,
    pub text: bool,
}

/// Werte einer Ebene, umgerechnet: Leistung in %, Vorschub in mm/min
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub index: i64,
    /// eigener Name in LightBurn, leer = keiner (dort heißt sie dann „C00“)
    pub name: String,
    pub color: String,
    pub image: bool,
    /// line, fill, fill+line
    pub mode: &'static str,
    pub power: f64,
    pub speed: f64,
    pub fill_power: f64,
    pub fill_speed: f64,
    pub passes: f64,
    pub interval: f64,
    pub angle: f64,
    /// lines, cross, rings
    pub fill_kind: &'static str,
    pub air: bool,
    /// wird in LightBurn nicht gelasert
    pub off: bool,
    /// Rasterverfahren eines Bildes
    pub method: &'static str,
    pub invert: bool,
    pub min_power: f64,
    pub material: String,
    pub thickness: f64,
    /// geschlossene Linien so weit nach außen (Löcher nach innen), mm
    pub kerf: f64,
    /// Schnitt und Lücke einer Perforation, mm
    pub perf: Option<[f64; 2]>,
    pub tabs: Option<Tabs>,
    /// Z-Versatz (laut Anleitung von LightBurn: positiv = zum Material hin) und Z je Durchgang, mm
    pub z: [f64; 2],
    order: f64,
}

/// Haltestege, die LightBurn selbst verteilt: feste Anzahl oder alle `spacing` mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tabs {
    pub count: f64,
    pub spacing: f64,
    /// Länge aller Stege einer Form zusammen, mm
    pub size: f64,
}

impl Tabs {
    /// Anzahl und Länge je Steg für eine Kontur. Nie kürzer als ein einzelner Steg in LightBurn (0,5 mm): lieber hält ein Teil
    /// zu fest, als dass es beim Schneiden kippt
    pub fn on(&self, length: f64) -> (f64, f64) {
        let n = if self.spacing > 0.0 { (length / self.spacing).floor() } else { self.count }.clamp(1.0, 100.0);
        (n, ((self.size / n).max(0.5) * 100.0).round() / 100.0)
    }
}

impl Cut {
    /// „C00“ … „T2“
    pub fn code(&self) -> String {
        match self.index {
            30 => "T1".into(),
            31 => "T2".into(),
            i => format!("C{i:02}"),
        }
    }
}

#[derive(Default, Debug)]
pub struct Doc {
    pub cuts: Vec<Cut>,
    pub items: Vec<Item>,
    /// Bild-Dateien (PNG, JPG …), wie sie in der Datei stecken
    pub images: Vec<Vec<u8>>,
    /// Nicht übernommen: Art → Ebenen (kerf, tabs, sub, z, perf, missing)
    pub notes: BTreeMap<&'static str, Vec<String>>,
    /// Anzahl ausgelassener Formen: Bilder ohne Inhalt (image), unbekannte Arten (kind), kaputte Maße (bad)
    pub left: BTreeMap<&'static str, usize>,
    mirror: [bool; 2],
}

// ===================================================================== Farben

const COLORS: [&str; 30] = [
    "#000000", "#0000ff", "#ff0000", "#00e000", "#d0d000", "#ff8000", "#00e0e0", "#ff00ff", "#b4b4b4", "#0000a0", "#a00000", "#00a000", "#a0a000", "#c08000", "#00a0ff", "#a000a0",
    "#808080", "#7d87b9", "#bb7784", "#4a6fe3", "#d33f6a", "#8cd78c", "#f0b98d", "#f6c4e1", "#fa9ed4", "#500a78", "#b45a00", "#004754", "#86fa88", "#ffdb66",
];

/// Farbe der Ebene; dunkle Farben so weit aufgehellt, dass sie auch auf dunklem Grund zu sehen sind
fn color(index: i64) -> String {
    let c = match index {
        0 => return "#9a9a9a".into(),
        30 => "#f36926",
        31 => "#0077c0",
        i => COLORS[i.rem_euclid(30) as usize],
    };
    let v = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64;
    let rgb = [v(1), v(3), v(5)];
    let light = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    let t = ((70.0 - light) / (255.0 - light)).max(0.0);
    let [r, g, b] = rgb.map(|x| (x + (255.0 - x) * t).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

// ===================================================================== Ebenen

/// Einstellung lesen: im Unter-Eintrag, sonst im Haupt-Eintrag
struct Set<'t, 'a> {
    t: &'t Tree<'a>,
    own: usize,
    main: usize,
}
impl Set<'_, '_> {
    fn s(&self, k: &str) -> Option<&str> {
        self.t.val(self.own, k).or_else(|| self.t.val(self.main, k))
    }
    fn n(&self, k: &str) -> Option<f64> {
        self.s(k).and_then(number)
    }
    fn on(&self, k: &str) -> bool {
        self.n(k).is_some_and(|v| v != 0.0)
    }
    /// line, fill, rings oder tool
    fn kind(&self) -> &'static str {
        match self.t.0[self.own].get("type").unwrap_or("Cut") {
            "Scan" => "fill",
            "Offset" => "rings",
            "Tool" => "tool",
            "Scan+Cut" => "both",
            _ => "line",
        }
    }
}

fn default_cut(index: i64, image: bool) -> Cut {
    Cut {
        index,
        name: String::new(),
        color: color(index),
        image,
        mode: "line",
        power: 20.0,
        speed: 6000.0,
        fill_power: 20.0,
        fill_speed: 6000.0,
        passes: 1.0,
        interval: 0.1,
        angle: 0.0,
        fill_kind: "lines",
        air: true,
        off: index >= 30 && !image,
        method: "jarvis",
        invert: false,
        min_power: 0.0,
        material: String::new(),
        thickness: 0.0,
        kerf: 0.0,
        perf: None,
        tabs: None,
        z: [0.0; 2],
        order: index as f64,
    }
}

/// Eine Ebene mit ihren Unter-Ebenen. `note(art)`: was nicht übernommen wird
fn cut_of(t: &Tree, n: usize, image: bool, note: &mut dyn FnMut(&'static str)) -> Cut {
    let main = Set { t, own: n, main: n };
    let mut c = default_cut(main.n("index").unwrap_or(0.0).clamp(0.0, 1000.0) as i64, image);
    let name = main.s("name").unwrap_or("").trim();
    if name != c.code() {
        c.name = name.chars().filter(|x| !x.is_control()).take(80).collect();
    }
    c.order = main.n("priority").unwrap_or(c.order);
    let subs: Vec<usize> = t.0[n].kids.iter().copied().filter(|&k| t.0[k].tag == "SubLayer").collect();
    let all: Vec<Set> = std::iter::once(n).chain(subs).map(|own| Set { t, own, main: n }).collect();
    // eine Unter-Ebene ohne Ausgabe wird nicht gelasert
    let live = |s: &&Set| s.t.val(s.own, "doOutput").and_then(number) != Some(0.0) && s.kind() != "tool";
    let used: Vec<&Set> = all.iter().filter(live).collect();
    c.off = used.is_empty() || main.on("hide") || c.off;
    let first = used.first().copied().unwrap_or(&all[0]);
    let power = |s: &Set| s.n("maxPower").unwrap_or(20.0).clamp(0.0, 100.0);
    let speed = |s: &Set| (s.n("speed").unwrap_or(100.0) * 60.0).clamp(1.0, 100_000.0);
    let is_line = |s: &&&Set| s.kind() == "line";
    let line = used.iter().find(is_line).copied();
    let fill = used.iter().find(|s| !is_line(s)).copied();
    // eine Füllung und eine Linie zusammen kann eine Ebene; alles andere nur mit dem ersten Eintrag
    let (line, fill) = match (line, fill) {
        (Some(l), Some(f)) if used.len() == 2 && f.kind() != "both" && !image => (Some(l), Some(f)),
        _ => {
            if used.len() > 1 {
                note("sub");
            }
            match first.kind() {
                "line" => (Some(first), None),
                "both" => (Some(first), Some(first)),
                _ => (None, Some(first)),
            }
        }
    };
    let (l, f) = (line.or(fill).unwrap_or(first), fill.or(line).unwrap_or(first));
    c.mode = match (line.is_some(), fill.is_some()) {
        (true, true) => "fill+line",
        (false, true) => "fill",
        _ => "line",
    };
    (c.power, c.speed, c.fill_power, c.fill_speed) = (power(l), speed(l), power(f), speed(f));
    c.passes = l.n("numPasses").unwrap_or(1.0).round().clamp(1.0, 100.0);
    c.interval = f.n("interval").filter(|v| *v > 0.0).unwrap_or(0.1);
    c.angle = f.n("angle").map_or(0.0, |a| if a.abs() > 180.0 { a.rem_euclid(180.0) } else { a });
    c.fill_kind = if f.kind() == "rings" {
        "rings"
    } else if f.on("crossHatch") {
        "cross"
    } else {
        "lines"
    };
    c.air = first.n("runBlower") != Some(0.0);
    if image {
        c.method = match first.s("ditherMode").unwrap_or("") {
            "grayscale" => "gray",
            "threshold" => "threshold",
            "stucki" => "stucki",
            "atkinson" => "atkinson",
            "dithered" => "floyd",
            "ordered" => "bayer",
            "halftone" | "newsprint" => "halftone",
            _ => "jarvis",
        };
        c.invert = first.on("negativeImage") || first.on("negative");
        c.min_power = if c.method == "gray" { first.n("minPower").unwrap_or(0.0).clamp(0.0, c.power) } else { 0.0 };
        c.mode = "fill";
    }
    if let Some(l) = line.filter(|_| !c.off && !image) {
        c.kerf = l.n("kerf").unwrap_or(0.0).clamp(-2.0, 2.0);
        let mm = |k: &str| l.n(k).filter(|v| *v > 0.0);
        if l.on("perforate") {
            // beide Werte stehen nur in der Datei, wenn sie nicht 0,1 mm sind
            c.perf = Some([mm("perfLen").unwrap_or(0.1).max(0.05), mm("perfSkip").unwrap_or(0.1).max(0.05)]);
        }
        if l.on("tabsEnabled") {
            let spacing = mm("tabSpacing").filter(|_| l.on("tabsUseSpacing")).unwrap_or(0.0);
            let count = l.n("tabCount").unwrap_or(1.0).round();
            // Anzahl 1 steht auch dann da, wenn die Stege von Hand gesetzt sind (oder keine da sind): nicht raten
            if spacing > 0.0 || count > 1.0 {
                c.tabs = Some(Tabs { count, spacing, size: mm("tabSize").unwrap_or(0.5) });
            } else {
                note("tabs");
            }
        }
    }
    if !c.off {
        let z = |k: &str| used.iter().filter_map(|s| s.n(k)).find(|v| *v != 0.0).unwrap_or(0.0).clamp(-1000.0, 1000.0);
        c.z = [z("zOffset"), z("zPerPass")];
        if used.iter().any(|s| s.on("dotMode")) {
            note("dot");
        }
    }
    c
}

// ===================================================================== Formen

#[derive(Clone, Copy, Debug, PartialEq)]
struct Vert {
    p: [f64; 2],
    /// Griff zur nächsten und zur vorigen Linie
    c0: Option<[f64; 2]>,
    c1: Option<[f64; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Prim {
    curve: bool,
    a: usize,
    b: usize,
}
#[derive(Clone, Debug, PartialEq)]
enum Prims {
    /// alle Punkte der Reihe nach
    Row { closed: bool },
    List(Vec<Prim>),
}

fn handle(x: Option<f64>, y: Option<f64>) -> Option<[f64; 2]> {
    match (x, y) {
        (None, None) => None,
        (Some(x), None) if x == 1.0 => None,
        (x, y) => Some([x.unwrap_or(0.0), y.unwrap_or(0.0)]),
    }
}

/// `V0 0c0x1c1x-3c1y2V10 0…`
fn verts(s: &str) -> Option<Vec<Vert>> {
    let b = s.as_bytes();
    let mut i = 0;
    let num = |i: &mut usize| -> Option<f64> {
        while b.get(*i).is_some_and(u8::is_ascii_whitespace) {
            *i += 1;
        }
        let from = *i;
        while let Some(c) = b.get(*i) {
            let exp = matches!(c, b'e' | b'E') && b.get(*i + 1).is_some_and(|n| n.is_ascii_digit() || matches!(n, b'-' | b'+'));
            let sign = matches!(c, b'-' | b'+') && (*i == from || matches!(b[*i - 1], b'e' | b'E'));
            if !(c.is_ascii_digit() || *c == b'.' || exp || sign) {
                break;
            }
            *i += 1;
        }
        number(&s[from..*i])
    };
    let mut out: Vec<Vert> = Vec::new();
    // c0x c0y c1x c1y des letzten Punktes
    let mut h: [Option<f64>; 4] = [None; 4];
    let close = |out: &mut Vec<Vert>, h: &mut [Option<f64>; 4]| {
        if let Some(v) = out.last_mut() {
            (v.c0, v.c1) = (handle(h[0], h[1]), handle(h[2], h[3]));
        }
        *h = [None; 4];
    };
    while i < b.len() {
        match b[i] {
            b'V' => {
                close(&mut out, &mut h);
                i += 1;
                let x = num(&mut i)?;
                out.push(Vert { p: [x, num(&mut i)?], c0: None, c1: None });
            }
            b'c' => {
                let k = match b.get(i + 1..i + 3)? {
                    b"0x" => 0,
                    b"0y" => 1,
                    b"1x" => 2,
                    b"1y" => 3,
                    _ => return None,
                };
                i += 3;
                h[k] = Some(num(&mut i)?);
            }
            // Merker (glatter Punkt) und Leerraum
            c if c.is_ascii_alphabetic() || c.is_ascii_whitespace() => i += 1,
            _ => return None,
        }
    }
    close(&mut out, &mut h);
    Some(out)
}

/// `LineClosed`, `LineOpen` oder `L0 1B1 2…`
fn prims(s: &str) -> Option<Prims> {
    match s.trim() {
        "LineClosed" => return Some(Prims::Row { closed: true }),
        "LineOpen" => return Some(Prims::Row { closed: false }),
        _ => {}
    }
    let mut out = Vec::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let curve = match rest.as_bytes()[0] {
            b'L' => false,
            b'B' => true,
            _ => return None,
        };
        rest = &rest[1..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c.is_ascii_whitespace())).unwrap_or(rest.len());
        let mut n = rest[..end].split_ascii_whitespace().map(|x| x.parse::<usize>().ok());
        out.push(Prim { curve, a: n.next()??, b: n.next()?? });
        rest = &rest[end..];
    }
    Some(Prims::List(out))
}

/// Anzahl Stücke, damit die Kurve höchstens CURVE_TOL daneben liegt (Wang)
fn curve_steps(p: &[[f64; 2]; 4]) -> usize {
    let bend = |a: usize| hypot2(p[a][0] - 2.0 * p[a + 1][0] + p[a + 2][0], p[a][1] - 2.0 * p[a + 1][1] + p[a + 2][1]);
    let n = (0.75 * bend(0).max(bend(1)) / CURVE_TOL).sqrt().ceil();
    if n.is_finite() { n.clamp(1.0, 400.0) as usize } else { 1 }
}

fn trace(v: &[Vert], pr: &Prims, m: &M, out: &mut Vec<(Vec<[f64; 2]>, bool)>) {
    let w = |p: [f64; 2]| at(m, p[0], p[1]);
    let list = match pr {
        Prims::Row { closed } => {
            out.push((v.iter().map(|q| w(q.p)).collect(), *closed));
            return;
        }
        Prims::List(l) => l,
    };
    let mut cur: Vec<[f64; 2]> = Vec::new();
    let (mut first, mut last) = (0, usize::MAX);
    let mut done = |cur: &mut Vec<[f64; 2]>, closed: bool| {
        if closed {
            cur.pop();
        }
        if cur.len() > 1 {
            out.push((std::mem::take(cur), closed));
        }
        cur.clear();
    };
    for q in list {
        let (Some(a), Some(b)) = (v.get(q.a), v.get(q.b)) else { continue };
        if q.a != last || cur.is_empty() {
            done(&mut cur, false);
            cur.push(w(a.p));
            first = q.a;
        }
        if q.curve {
            let p = [w(a.p), w(a.c0.unwrap_or(a.p)), w(b.c1.unwrap_or(b.p)), w(b.p)];
            let n = curve_steps(&p);
            for k in 1..n {
                let t = k as f64 / n as f64;
                let u = 1.0 - t;
                let f = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                cur.push([0, 1].map(|i| (0..4).map(|j| f[j] * p[j][i]).sum()));
            }
        }
        cur.push(w(b.p));
        last = q.b;
        if q.b == first {
            done(&mut cur, true);
            last = usize::MAX;
        }
    }
    done(&mut cur, false);
}

fn rect(w: f64, h: f64, cr: f64, m: &M) -> Vec<[f64; 2]> {
    let (x, y) = (w / 2.0, h / 2.0);
    let r = cr.abs().min(x).min(y);
    if r <= 0.0 {
        return [[-x, -y], [x, -y], [x, y], [-x, y]].iter().map(|p| at(m, p[0], p[1])).collect();
    }
    let n = arc_segments(r * stretch(m), PI / 2.0, CURVE_TOL) as usize;
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(4 * n + 4);
    // Ecken gegen den Uhrzeiger, ab rechts unten; negativer Radius = nach innen gerundet
    for (k, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
        let inner = cr < 0.0;
        let c = if inner { [sx * x, sy * y] } else { [sx * (x - r), sy * (y - r)] };
        let from = (k as f64 - 1.0) * PI / 2.0;
        for i in 0..=n {
            let f = i as f64 / n as f64 * PI / 2.0;
            let a = if inner { from - PI / 2.0 - f } else { from + f };
            out.push(at(m, c[0] + r * jsmath::cos(a), c[1] + r * jsmath::sin(a)));
        }
    }
    let near = |a: &[f64; 2], b: &[f64; 2]| hypot2(a[0] - b[0], a[1] - b[1]) < 1e-9;
    out.dedup_by(|a, b| near(a, b));
    if out.len() > 1 && near(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}

struct Reader<'t, 'a> {
    t: &'t Tree<'a>,
    verts: HashMap<&'t str, Vec<Vert>>,
    prims: HashMap<&'t str, Prims>,
    /// SourceHash → Nummer in Doc::images
    pics: HashMap<&'t str, usize>,
    /// (Bild?, Nummer) → Stelle in Doc::cuts
    cuts: HashMap<(bool, i64), usize>,
    doc: Doc,
    groups: usize,
    points: usize,
}

impl<'t, 'a> Reader<'t, 'a> {
    /// Punkte und Linien eines Elements (neue oder alte Schreibweise)
    fn lists(&self, n: usize) -> (Option<Vec<Vert>>, Option<Prims>) {
        let t = self.t;
        let v = match t.kid(n, "VertList") {
            Some(k) => verts(&t.0[k].text),
            None => {
                let l: Vec<Vert> = t.0[n]
                    .kids
                    .iter()
                    .map(|&k| &t.0[k])
                    .filter(|e| e.tag == "V")
                    .filter_map(|e| Some(Vert { p: [e.num("vx")?, e.num("vy")?], c0: handle(e.num("c0x"), e.num("c0y")), c1: handle(e.num("c1x"), e.num("c1y")) }))
                    .collect();
                (!l.is_empty()).then_some(l)
            }
        };
        let p = match t.kid(n, "PrimList") {
            Some(k) => prims(&t.0[k].text),
            None => {
                let ix = |e: &El, k: &str| e.num(k).filter(|v| *v >= 0.0).map(|v| v as usize);
                let l: Vec<Prim> = t.0[n]
                    .kids
                    .iter()
                    .map(|&k| &t.0[k])
                    .filter(|e| e.tag == "P")
                    .filter_map(|e| Some(Prim { curve: e.get("T") == Some("B"), a: ix(e, "p0")?, b: ix(e, "p1")? }))
                    .collect();
                (!l.is_empty()).then_some(Prims::List(l))
            }
        };
        (v, p)
    }

    /// geteilte Listen und Bilder einsammeln: ein Verweis darf auch nach vorn zeigen
    fn shared(&mut self) {
        let t = self.t;
        for n in 0..t.0.len() {
            let e = &t.0[n];
            let (vid, pid) = (e.get("VertID"), e.get("PrimID"));
            if vid.is_some() || pid.is_some() {
                let (v, p) = self.lists(n);
                if let (Some(id), Some(v)) = (vid, v) {
                    self.verts.entry(id).or_insert(v);
                }
                if let (Some(id), Some(p)) = (pid, p) {
                    self.prims.entry(id).or_insert(p);
                }
            }
            if let (Some(id), Some(d)) = (e.get("SourceHash"), e.get("Data")) {
                if !self.pics.contains_key(id) {
                    if let Some(i) = self.picture(d) {
                        self.pics.insert(id, i);
                    }
                }
            }
        }
    }

    fn picture(&mut self, d: &str) -> Option<usize> {
        let raw: Vec<u8> = d.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let b = base64::engine::general_purpose::STANDARD.decode(raw).ok().filter(|b| !b.is_empty())?;
        self.doc.images.push(b);
        Some(self.doc.images.len() - 1)
    }

    fn cut(&mut self, image: bool, index: i64) -> usize {
        if let Some(&i) = self.cuts.get(&(image, index)) {
            return i;
        }
        // die Datei nennt eine Ebene, ohne ihre Werte zu sagen
        let c = default_cut(index, image);
        if !c.off {
            self.doc.notes.entry("missing").or_default().push(c.code());
        }
        self.doc.cuts.push(c);
        self.cuts.insert((image, index), self.doc.cuts.len() - 1);
        self.doc.cuts.len() - 1
    }

    fn skip(&mut self, why: &'static str) {
        *self.doc.left.entry(why).or_insert(0) += 1;
    }

    fn push(&mut self, geo: Geo, cut: usize, group: Option<usize>, text: bool) -> Result<(), Fail> {
        let ok = |p: &[f64; 2]| p.iter().all(|v| v.is_finite() && v.abs() < FAR);
        let good = match &geo {
            Geo::Line { pts, closed } => pts.len() > if *closed { 2 } else { 1 } && pts.iter().all(ok),
            Geo::Circle { c, r } => ok(c) && *r > 1e-6 && *r < FAR,
            Geo::Image { quad, .. } => quad.iter().all(ok),
            Geo::Text { h, m, .. } => *h > 0.0 && m.iter().all(|v| v.is_finite() && v.abs() < FAR),
        };
        if !good {
            self.skip("bad");
            return Ok(());
        }
        if let Geo::Line { pts, .. } = &geo {
            self.points += pts.len();
        }
        if self.doc.items.len() >= MAX_SHAPES || self.points > MAX_POINTS {
            return Err(Fail::TooBig);
        }
        self.doc.items.push(Item { geo, cut, group, text });
        Ok(())
    }

    fn shape(&mut self, n: usize, up: &M, group: Option<usize>) -> Result<(), Fail> {
        let t = self.t;
        let e = &t.0[n];
        let own = match t.kid(n, "XForm") {
            Some(k) => {
                let v: Vec<f64> = t.0[k].text.split_ascii_whitespace().filter_map(number).collect();
                match <M>::try_from(v) {
                    Ok(m) => m,
                    Err(_) => {
                        self.skip("bad");
                        return Ok(());
                    }
                }
            }
            None => ONE,
        };
        let m = mul(up, &own);
        let kind = e.get("Type").unwrap_or("");
        let index = e.num("CutIndex").unwrap_or(0.0).clamp(0.0, 1000.0) as i64;
        let len = |k: &str| e.num(k).map(f64::abs).filter(|v| *v > 0.0);
        match kind {
            "Group" => {
                let g = group.unwrap_or_else(|| {
                    self.groups += 1;
                    self.groups
                });
                let Some(k) = t.kid(n, "Children") else { return Ok(()) };
                for &c in t.0[k].kids.iter().filter(|&&c| t.0[c].tag == "Shape") {
                    self.shape(c, &m, Some(g))?;
                }
                Ok(())
            }
            "Rect" => {
                let cut = self.cut(false, index);
                let (Some(w), Some(h)) = (len("W"), len("H")) else {
                    self.skip("bad");
                    return Ok(());
                };
                self.push(Geo::Line { pts: rect(w, h, e.num("Cr").unwrap_or(0.0), &m), closed: true }, cut, group, false)
            }
            "Ellipse" | "Polygon" => {
                let cut = self.cut(false, index);
                let (Some(rx), Some(ry)) = (len("Rx"), len("Ry")) else {
                    self.skip("bad");
                    return Ok(());
                };
                let sides = e.num("N").filter(|n| (3.0..=10_000.0).contains(n)).map(|n| n as usize);
                if kind == "Ellipse" && (rx - ry).abs() <= 1e-5 * rx && round_stays(&m) {
                    return self.push(Geo::Circle { c: [m[4], m[5]], r: rx * stretch(&m) }, cut, group, false);
                }
                let n = match kind {
                    "Ellipse" => 4 * (arc_segments(rx.max(ry) * stretch(&m), PI / 2.0, CURVE_TOL).max(6.0) as usize),
                    _ => sides.unwrap_or(0),
                };
                let pts = (0..n)
                    .map(|i| {
                        let a = 2.0 * PI * i as f64 / n as f64;
                        at(&m, rx * jsmath::cos(a), ry * jsmath::sin(a))
                    })
                    .collect();
                self.push(Geo::Line { pts, closed: true }, cut, group, false)
            }
            "Bitmap" => {
                let cut = self.cut(true, index);
                let img = match e.get("SourceHash").and_then(|h| self.pics.get(h).copied()) {
                    Some(i) => Some(i),
                    None => e.get("Data").and_then(|d| self.picture(d)),
                };
                let (Some(w), Some(h), Some(img)) = (len("W"), len("H"), img) else {
                    self.skip("image");
                    return Ok(());
                };
                let (x, y) = (w / 2.0, h / 2.0);
                let quad = [[-x, y], [x, y], [x, -y], [-x, -y]].map(|p| at(&m, p[0], p[1]));
                let v = |k: &str, d: f64| e.num(k).unwrap_or(d);
                self.push(Geo::Image { quad, img, bright: v("Brightness", 0.0), contrast: v("Contrast", 0.0), gamma: v("Gamma", 1.0) }, cut, group, false)
            }
            "Path" => {
                let cut = self.cut(false, index);
                self.path(n, &m, cut, group, false)
            }
            _ => {
                // Text und was sonst seinen Umriss mitbringt
                let text = kind == "Text";
                let cut = self.cut(false, index);
                let mine = group.unwrap_or_else(|| {
                    self.groups += 1;
                    self.groups
                });
                if let Some(b) = t.kid(n, "BackupPath") {
                    let inner = t.kid(b, "Shape").unwrap_or(b);
                    let before = self.doc.items.len();
                    self.path(inner, &m, cut, Some(mine), text)?;
                    if self.doc.items.len() > before {
                        return Ok(());
                    }
                }
                let words = e.get("Str").unwrap_or("");
                if !text {
                    self.skip("kind");
                    return Ok(());
                }
                if words.trim().is_empty() {
                    return Ok(());
                }
                let font = e.get("Font").unwrap_or("");
                let part: Vec<&str> = font.split(',').collect();
                // Qt-Schrift: Name, Größe, Pixel, Art, Stärke, kursiv …; Stärke 50 oder 400 = normal, 75 oder 700 = fett
                let weight = part.get(4).and_then(|s| number(s)).unwrap_or(50.0);
                let geo = Geo::Text {
                    text: words.chars().filter(|c| *c == '\n' || !c.is_control()).take(2000).collect(),
                    font: part.first().unwrap_or(&"").trim().chars().take(80).collect(),
                    bold: e.get("Bold") == Some("1") || (weight > 60.0 && weight < 100.0) || weight >= 600.0,
                    italic: e.get("Italic") == Some("1") || part.get(5).is_some_and(|s| s.trim() == "1"),
                    h: e.num("H").unwrap_or(0.0),
                    ah: e.num("Ah").unwrap_or(0.0) as i32,
                    av: e.num("Av").unwrap_or(0.0) as i32,
                    m,
                };
                self.push(geo, cut, Some(mine), true)
            }
        }
    }

    fn path(&mut self, n: usize, m: &M, cut: usize, group: Option<usize>, text: bool) -> Result<(), Fail> {
        let (v, p) = self.lists(n);
        let e = &self.t.0[n];
        let v = v.or_else(|| self.verts.get(e.get("VertID")?).cloned());
        let p = p.or_else(|| self.prims.get(e.get("PrimID")?).cloned());
        let (Some(v), Some(p)) = (v, p) else {
            self.skip("bad");
            return Ok(());
        };
        let mut out = Vec::new();
        trace(&v, &p, m, &mut out);
        for (mut pts, closed) in out {
            // doppelte Punkte (Linie der Länge 0) stören beim Lasern
            pts.dedup_by(|a, b| a[0] == b[0] && a[1] == b[1]);
            // zurück auf den ersten Punkt: dann ist die Linie zu
            let back = !closed && pts.len() > 3 && pts.first() == pts.last();
            if back || (closed && pts.len() > 2 && pts.first() == pts.last()) {
                pts.pop();
            }
            self.push(Geo::Line { pts, closed: closed || back }, cut, group, text)?;
        }
        Ok(())
    }
}

fn is_true(v: Option<&str>) -> bool {
    v.is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

/// Projekt lesen (Maße wie in der Datei; danach `place`)
pub fn read(text: &str) -> Result<Doc, Fail> {
    let t = xml(text)?;
    let root = &t.0[0];
    if root.tag != "LightBurnProject" {
        return Err(Fail::Broken);
    }
    let mut r = Reader { t: &t, verts: HashMap::new(), prims: HashMap::new(), pics: HashMap::new(), cuts: HashMap::new(), doc: Doc::default(), groups: 0, points: 0 };
    r.doc.mirror = [is_true(root.get("MirrorX")), is_true(root.get("MirrorY"))];
    for &n in &root.kids {
        let image = match t.0[n].tag {
            "CutSetting" => false,
            "CutSetting_Img" => true,
            _ => continue,
        };
        let mut what: Vec<&'static str> = Vec::new();
        let c = cut_of(&t, n, image, &mut |k| what.push(k));
        what.dedup();
        for k in what {
            let l = r.doc.notes.entry(k).or_default();
            let name = if c.name.is_empty() { c.code() } else { c.name.clone() };
            if !l.contains(&name) {
                l.push(name);
            }
        }
        if let std::collections::hash_map::Entry::Vacant(v) = r.cuts.entry((image, c.index)) {
            v.insert(r.doc.cuts.len());
            r.doc.cuts.push(c);
        }
    }
    r.shared();
    for &n in root.kids.iter().filter(|&&n| t.0[n].tag == "Shape") {
        r.shape(n, &ONE, None)?;
    }
    let mut d = r.doc;
    d.tidy();
    Ok(d)
}

impl Doc {
    /// nur benutzte Ebenen, in der Reihenfolge von LightBurn (so wird auch gelasert)
    fn tidy(&mut self) {
        let mut used: Vec<usize> = (0..self.cuts.len()).filter(|&i| self.items.iter().any(|s| s.cut == i)).collect();
        used.sort_by(|&a, &b| self.cuts[a].order.total_cmp(&self.cuts[b].order));
        let to: HashMap<usize, usize> = used.iter().enumerate().map(|(n, &o)| (o, n)).collect();
        for s in &mut self.items {
            s.cut = to[&s.cut];
        }
        self.cuts = used.iter().map(|&i| self.cuts[i].clone()).collect();
        // Hinweise nur zu Ebenen, die auch benutzt werden
        let names: Vec<String> = self.cuts.iter().flat_map(|c| [c.code(), c.name.clone()]).collect();
        for l in self.notes.values_mut() {
            l.retain(|n| names.contains(n));
        }
        self.notes.retain(|_, l| !l.is_empty());
    }

    fn each_point(&mut self, f: &dyn Fn(&mut [f64; 2])) {
        for s in &mut self.items {
            match &mut s.geo {
                Geo::Line { pts, .. } => pts.iter_mut().for_each(f),
                Geo::Circle { c, .. } => f(c),
                Geo::Image { quad, .. } => quad.iter_mut().for_each(f),
                Geo::Text { .. } => {}
            }
        }
    }

    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut add = |p: [f64; 2], r: f64| {
            b = [b[0].min(p[0] - r), b[1].min(p[1] - r), b[2].max(p[0] + r), b[3].max(p[1] + r)];
        };
        for s in &self.items {
            match &s.geo {
                Geo::Line { pts, .. } => pts.iter().for_each(|p| add(*p, 0.0)),
                Geo::Circle { c, r } => add(*c, *r),
                Geo::Image { quad, .. } => quad.iter().for_each(|p| add(*p, 0.0)),
                Geo::Text { m, .. } => add([m[4], m[5]], 0.0),
            }
        }
        (b[0] <= b[2]).then_some(b)
    }

    fn apply(&mut self, k: &M) {
        self.each_point(&|p| *p = at(k, p[0], p[1]));
        for s in &mut self.items {
            if let Geo::Text { m, .. } = &mut s.geo {
                *m = mul(k, m);
            }
        }
    }

    /// Auf das Bett legen (mm, Nullpunkt unten links), so herum, wie LightBurn die Zeichnung zeigt. Passt sie dort nicht hin,
    /// wo sie lag, kommt sie mit 10 mm Abstand in die Ecke. true = verschoben
    pub fn place(&mut self, bed: [f64; 2]) -> bool {
        let [mx, my] = self.mirror;
        // Text ohne Umriss wird erst später gezeichnet: seine Buchstaben sind in einer gespiegelten Datei nicht gespiegelt
        for s in &mut self.items {
            if let Geo::Text { m, .. } = &mut s.geo {
                *m = mul(m, &[if mx { -1.0 } else { 1.0 }, 0.0, 0.0, if my { -1.0 } else { 1.0 }, 0.0, 0.0]);
            }
        }
        if mx || my {
            self.apply(&[if mx { -1.0 } else { 1.0 }, 0.0, 0.0, if my { -1.0 } else { 1.0 }, if mx { bed[0] } else { 0.0 }, if my { bed[1] } else { 0.0 }]);
            self.mirror = [false; 2];
        }
        let Some(b) = self.bounds() else { return false };
        let slack = 1e-6;
        if b[0] >= -slack && b[1] >= -slack && b[2] <= bed[0] + slack && b[3] <= bed[1] + slack {
            return false;
        }
        self.apply(&[1.0, 0.0, 0.0, 1.0, 10.0 - b[0], 10.0 - b[1]]);
        true
    }
}

// ===================================================================== Material-Bibliothek (.clb)

/// Einträge einer LightBurn-Bibliothek: Material, Dicke und die Werte einer Ebene
pub fn library(text: &str) -> Result<Vec<Cut>, Fail> {
    let t = xml(text)?;
    if t.0[0].tag != "LightBurnLibrary" {
        return Err(Fail::Broken);
    }
    let clean = |s: Option<&str>, n: usize| s.unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(n).collect::<String>();
    let mut out = Vec::new();
    for &m in t.0[0].kids.iter().filter(|&&m| t.0[m].tag == "Material") {
        let material = clean(t.0[m].get("name").or(t.0[m].get("Name")), 60);
        for &e in t.0[m].kids.iter().filter(|&&e| t.0[e].tag == "Entry") {
            let el = &t.0[e];
            let (desc, title) = (clean(el.get("Desc"), 60), clean(el.get("NoThickTitle"), 60));
            for &c in &el.kids {
                if !t.0[c].tag.starts_with("CutSetting") || out.len() >= 5000 {
                    continue;
                }
                let mut k = cut_of(&t, c, t.0[c].tag == "CutSetting_Img", &mut |_| {});
                k.name = [material.as_str(), title.as_str(), desc.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" – ");
                k.material = material.clone();
                k.thickness = el.num("Thickness").filter(|v| *v > 0.0 && *v <= 200.0).unwrap_or(0.0);
                out.push(k);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(body: &str) -> Doc {
        read(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<LightBurnProject AppVersion=\"2.0\" FormatVersion=\"1\" MirrorX=\"False\" MirrorY=\"False\">{body}</LightBurnProject>")).unwrap()
    }
    fn line(d: &Doc, i: usize) -> &[[f64; 2]] {
        match &d.items[i].geo {
            Geo::Line { pts, .. } => pts,
            g => panic!("{g:?}"),
        }
    }
    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn rectangle_layer_values_and_order() {
        let d = doc(r#"
            <CutSetting type="Cut"><index Value="0"/><name Value="C00"/><maxPower Value="20"/><speed Value="100"/><priority Value="1"/></CutSetting>
            <CutSetting type="Scan"><index Value="2"/><name Value="Gravur &amp; Bild"/><maxPower Value="35.5"/><speed Value="150"/><interval Value="0.08"/><angle Value="45"/><crossHatch Value="1"/><runBlower Value="0"/><numPasses Value="2"/><priority Value="0"/></CutSetting>
            <CutSetting type="Cut"><index Value="5"/><name Value="C05"/></CutSetting>
            <Shape Type="Rect" CutIndex="0" W="60" H="40" Cr="0"><XForm>1 0 0 1 50 30</XForm></Shape>
            <Shape Type="Rect" CutIndex="2" W="10" H="4" Cr="0"><XForm>0 1 -1 0 50 30</XForm></Shape>"#);
        // Reihenfolge nach priority, unbenutzte Ebene C05 fehlt
        assert_eq!(d.cuts.iter().map(|c| c.code()).collect::<Vec<_>>(), ["C02", "C00"]);
        let g = &d.cuts[0];
        assert_eq!((g.name.as_str(), g.mode, g.fill_kind, g.fill_power, g.fill_speed, g.interval, g.angle, g.passes, g.air), ("Gravur & Bild", "fill", "cross", 35.5, 9000.0, 0.08, 45.0, 2.0, false));
        let c = &d.cuts[1];
        assert_eq!((c.name.as_str(), c.mode, c.power, c.speed, c.air, c.off, c.color.as_str()), ("", "line", 20.0, 6000.0, true, false, "#9a9a9a"));
        assert_eq!(line(&d, 0), [[20.0, 10.0], [80.0, 10.0], [80.0, 50.0], [20.0, 50.0]]);
        // um 90° gedreht: 10 × 4 wird 4 breit und 10 hoch
        assert_eq!((d.items[0].cut, d.items[1].cut), (1, 0));
        assert!(line(&d, 1).iter().all(|p| (p[0] - 50.0).abs() == 2.0 && (p[1] - 30.0).abs() == 5.0));
        assert!(d.notes.is_empty() && d.left.is_empty());
    }

    #[test]
    fn curves_handles_and_open_lines() {
        // Viertelkreis r = 10 als Bezier (Griff 5,522847), danach gerade zurück
        let d = doc(r#"<CutSetting type="Cut"><index Value="0"/></CutSetting>
            <Shape Type="Path" CutIndex="0"><XForm>1 0 0 1 0 0</XForm><VertList>V10 0c0x10c0y5.522847c1x1V0 10c0x1c1x5.522847c1y10SV0 0c0x1c1x1</VertList><PrimList>B0 1L1 2L2 0</PrimList></Shape>
            <Shape Type="Path" CutIndex="0"><XForm>1 0 0 1 0 0</XForm><VertList>V0 0V5 0V5 5</VertList><PrimList>L0 1L1 2</PrimList></Shape>
            <Shape Type="Path" CutIndex="0"><VertList>V1.5e1 -2V0 3</VertList><PrimList>LineOpen</PrimList></Shape>
            <Shape Type="Path" CutIndex="0"><VertList>V0 0c0x4c1x1V10 0c0x1c1y7</VertList><PrimList>B0 1</PrimList></Shape>"#);
        let q = line(&d, 0);
        let Geo::Line { closed, .. } = &d.items[0].geo else { panic!() };
        assert!(*closed && q.len() > 8, "{}", q.len());
        assert!(q[..q.len() - 1].iter().all(|p| ((p[0].powi(2) + p[1].powi(2)).sqrt() - 10.0).abs() < 0.02), "{q:?}");
        assert_eq!(q[q.len() - 1], [0.0, 0.0]);
        assert_eq!(d.items[1].geo, Geo::Line { pts: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]], closed: false });
        assert_eq!(d.items[2].geo, Geo::Line { pts: vec![[15.0, -2.0], [0.0, 3.0]], closed: false });
        // halbe Griffe: c0 = (4, 0), c1 = (0, 7) → Mitte (1/8)(0 + 3·4 + 3·0 + 10 | 0 + 0 + 3·7 + 0) = (2,75 | 2,625)
        assert!(line(&d, 3).windows(2).any(|w| (w[0][0] - 2.75).abs() < 0.3 && (w[0][1] - 2.625).abs() < 0.2));
    }

    #[test]
    fn shared_points_and_lines_are_found_in_both_directions() {
        let d = doc(r#"<CutSetting type="Cut"><index Value="0"/></CutSetting>
            <Shape Type="Path" CutIndex="0" VertID="7" PrimID="1"><XForm>1 0 0 1 100 0</XForm></Shape>
            <Shape Type="Path" CutIndex="0" VertID="7" PrimID="3"><XForm>1 0 0 1 0 0</XForm><VertList>V0 0V4 0V4 3</VertList><PrimList>LineOpen</PrimList></Shape>
            <Shape Type="Path" CutIndex="0" VertID="8" PrimID="1"><XForm>1 0 0 1 0 0</XForm><VertList>V0 0V1 0V1 1</VertList><PrimList>LineClosed</PrimList></Shape>"#);
        assert_eq!(d.items[0].geo, Geo::Line { pts: vec![[100.0, 0.0], [104.0, 0.0], [104.0, 3.0]], closed: true });
        assert_eq!(d.items[1].geo, Geo::Line { pts: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0]], closed: false });
    }

    #[test]
    fn groups_turn_their_parts_and_belong_together() {
        // Gruppe um 90° gedreht und nach 100/0 geschoben: innen (10, 0) → (100, 10)
        let d = doc(r#"<CutSetting type="Cut"><index Value="1"/></CutSetting>
            <Shape Type="Group"><XForm>0 1 -1 0 100 0</XForm><Children>
              <Shape Type="Ellipse" CutIndex="1" Rx="3" Ry="3"><XForm>1 0 0 1 10 0</XForm></Shape>
              <Shape Type="Group"><XForm>1 0 0 1 5 5</XForm><Children><Shape Type="Ellipse" CutIndex="1" Rx="4" Ry="2"><XForm>1 0 0 1 0 0</XForm></Shape></Children></Shape>
            </Children></Shape>
            <Shape Type="Ellipse" CutIndex="1" Rx="2" Ry="2"><XForm>2 0 0 2 50 50</XForm></Shape>
            <Shape Type="Polygon" CutIndex="1" N="6" Rx="10" Ry="10"><XForm>1 0 0 1 0 0</XForm></Shape>"#);
        let Geo::Circle { c, r } = d.items[0].geo else { panic!() };
        assert!(close(c, [100.0, 10.0]) && (r - 3.0).abs() < 1e-9);
        // Ellipse 4 × 2 steht jetzt hochkant um (95, 5)
        let e = line(&d, 1);
        let (w, h) = e.iter().fold((0f64, 0f64), |a, p| (a.0.max((p[0] - 95.0).abs()), a.1.max((p[1] - 5.0).abs())));
        assert!((w - 2.0).abs() < 1e-3 && (h - 4.0).abs() < 1e-3);
        assert_eq!((d.items[0].group, d.items[1].group, d.items[2].group), (Some(1), Some(1), None));
        assert_eq!(d.items[2].geo, Geo::Circle { c: [50.0, 50.0], r: 4.0 });
        assert!(close(line(&d, 3)[0], [10.0, 0.0]) && close(line(&d, 3)[1], [5.0, 75f64.sqrt()]));
    }

    #[test]
    fn rounded_corners_in_and_out() {
        let d = doc(r#"<CutSetting type="Cut"><index Value="0"/></CutSetting>
            <Shape Type="Rect" CutIndex="0" W="40" H="20" Cr="5"/><Shape Type="Rect" CutIndex="0" W="40" H="20" Cr="-5"/><Shape Type="Rect" CutIndex="0" W="20" H="20" Cr="99"/>"#);
        let area = |p: &[[f64; 2]]| (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() / 2.0;
        // außen rund: 800 − (4 − π)·25; nach innen rund: 800 − π·25; Radius größer als die Hälfte: Kreis mit r = 10
        assert!((area(line(&d, 0)) - (800.0 - (4.0 - PI) * 25.0)).abs() < 0.2);
        assert!((area(line(&d, 1)) - (800.0 - PI * 25.0)).abs() < 0.2);
        assert!((area(line(&d, 2)) - PI * 100.0).abs() < 0.5);
    }

    #[test]
    fn text_uses_its_outline_in_the_text_and_not_the_copied_place() {
        let d = doc(r#"<CutSetting type="Scan"><index Value="0"/></CutSetting>
            <Shape Type="Group"><XForm>1 0 0 1 400 0</XForm><Children>
              <Shape Type="Text" CutIndex="0" Font="Inter,-1,100,5,50,0,0,0,0,0" H="10" Str="I" HasBackupPath="1">
                <BackupPath Type="Path" CutIndex="0"><XForm>1 0 0 1 407 3</XForm><VertList>V0 0V2 0V2 9V0 9</VertList><PrimList>L0 1L1 2L2 3L3 0</PrimList></BackupPath>
                <XForm>1 0 0 1 7 3</XForm></Shape></Children></Shape>
            <Shape Type="Text" CutIndex="0" Font="Arial,-1,100,5,75,1,0,0,0,0" H="12" Ah="1" Av="1" Str="A&lt;B"><XForm>1 0 0 1 20 30</XForm></Shape>"#);
        assert_eq!(line(&d, 0), [[407.0, 3.0], [409.0, 3.0], [409.0, 12.0], [407.0, 12.0]]);
        assert!(d.items[0].text && d.items[0].group == Some(1));
        let Geo::Text { text, font, bold, italic, h, ah, av, m } = &d.items[1].geo else { panic!() };
        assert_eq!((text.as_str(), font.as_str(), *bold, *italic, *h, *ah, *av, m[4], m[5]), ("A<B", "Arial", true, true, 12.0, 1, 1, 20.0, 30.0));
        assert_eq!(d.items[1].group, Some(2));
    }

    #[test]
    fn pictures_share_their_data_and_stand_the_right_way() {
        let d = doc(r#"<CutSetting_Img type="Image"><index Value="0"/><name Value="C00"/><minPower Value="5"/><maxPower Value="40"/><speed Value="50"/><interval Value="0.12"/><ditherMode Value="grayscale"/><negativeImage Value="1"/></CutSetting_Img>
            <CutSetting type="Cut"><index Value="0"/><maxPower Value="90"/></CutSetting>
            <Shape Type="Bitmap" CutIndex="0" W="20" H="10" SourceHash="0"><XForm>1 0 0 1 100 50</XForm></Shape>
            <Shape Type="Bitmap" CutIndex="0" W="20" H="10" SourceHash="0" Data="aGFs bG8="><XForm>1 0 0 1 0 50</XForm></Shape>
            <Shape Type="Bitmap" CutIndex="0" W="20" H="10" SourceHash="4"><XForm>1 0 0 1 0 50</XForm></Shape>"#);
        assert_eq!(d.images, [b"hallo".to_vec()]);
        assert_eq!((d.items.len(), d.left["image"]), (2, 1));
        let Geo::Image { quad, img: 0, .. } = &d.items[0].geo else { panic!() };
        // Zeile 0 (oben im Bild) liegt bei y = 45: ohne gespiegelte Achse steht das Bild auf dem Kopf, wie in LightBurn gespeichert
        assert_eq!(*quad, [[90.0, 55.0], [110.0, 55.0], [110.0, 45.0], [90.0, 45.0]]);
        let c = &d.cuts[0];
        assert_eq!((c.image, c.method, c.invert, c.min_power, c.fill_power, c.fill_speed, c.interval), (true, "gray", true, 5.0, 40.0, 3000.0, 0.12));
    }

    #[test]
    fn what_is_not_lasered_and_what_is_left_out_is_told() {
        let d = doc(r#"<CutSetting type="Cut"><index Value="0"/><kerf Value="0.1"/><tabsEnabled Value="1"/><doOutput Value="0"/></CutSetting>
            <CutSetting type="Cut"><index Value="1"/><name Value="Rand"/><kerf Value="0.1"/><zPerPass Value="0.5"/><zOffset Value="-2"/><perforate Value="1"/><perfLen Value="2"/><dotMode Value="1"/><tabsEnabled Value="1"/><tabCount Value="1"/></CutSetting>
            <CutSetting type="Scan"><index Value="2"/><maxPower Value="30"/><speed Value="200"/><interval Value="0.2"/><SubLayer type="Cut" index="1"><maxPower Value="80"/><speed Value="5"/></SubLayer></CutSetting>
            <CutSetting type="Cut"><index Value="3"/><hide Value="1"/></CutSetting>
            <CutSetting type="Cut"><index Value="4"/><kerf Value="0.3"/></CutSetting>
            <CutSetting type="Cut"><index Value="6"/><SubLayer type="Cut" index="1"/><SubLayer type="Scan" index="2"/></CutSetting>
            <CutSetting type="Offset"><index Value="8"/></CutSetting>
            <Shape Type="Rect" CutIndex="0" W="1" H="1"/><Shape Type="Rect" CutIndex="1" W="1" H="1"/><Shape Type="Rect" CutIndex="2" W="1" H="1"/><Shape Type="Rect" CutIndex="3" W="1" H="1"/>
            <Shape Type="Rect" CutIndex="6" W="1" H="1"/><Shape Type="Rect" CutIndex="8" W="1" H="1"/>
            <Shape Type="Rect" CutIndex="30" W="1" H="1"/><Shape Type="Rect" CutIndex="7" W="1" H="1"/><Shape Type="QrCode" CutIndex="1" W="9" H="9" Content="x"/><Shape Type="Rect" CutIndex="1" W="0" H="1"/>"#);
        let by = |i: i64| d.cuts.iter().find(|c| c.index == i).unwrap();
        assert_eq!([0, 1, 2, 3, 30, 7].map(|i| by(i).off), [true, false, false, true, true, false]);
        let c = by(2);
        assert_eq!((c.mode, c.power, c.speed, c.fill_power, c.fill_speed, c.interval), ("fill+line", 80.0, 300.0, 30.0, 12000.0, 0.2));
        assert_eq!((by(8).mode, by(8).fill_kind), ("fill", "rings"));
        // C04 ist nicht benutzt, C00 wird nicht gelasert: zu beiden kein Hinweis
        assert_eq!(d.notes, BTreeMap::from([("dot", vec!["Rand".to_string()]), ("missing", vec!["C07".into()]), ("sub", vec!["C06".into()]), ("tabs", vec!["Rand".into()])]));
        assert_eq!((by(1).kerf, by(1).perf, by(1).tabs, by(1).z), (0.1, Some([2.0, 0.1]), None, [-2.0, 0.5]));
        assert_eq!((by(0).kerf, by(0).tabs), (0.0, None));
        assert_eq!(d.left, BTreeMap::from([("bad", 1), ("kind", 1)]));
    }

    #[test]
    fn both_kinds_of_files_give_the_same_drawing() {
        let file = |e: &str| read(&std::fs::read_to_string(format!("{}/../tests/fixtures/lightburn-shapes.{e}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        let (a, b) = (file("lbrn2"), file("lbrn"));
        assert_eq!((&a.cuts, &a.items), (&b.cuts, &b.items));
        // mm/s in der Datei, mm/min hier: 150 → 9000, 20 → 1200, 5 → 300
        let v: Vec<_> = a.cuts.iter().map(|c| (c.code(), c.name.as_str(), c.mode, c.power, c.speed, c.fill_speed, c.passes)).collect();
        assert_eq!(v, [("C01".into(), "", "fill", 25.0, 9000.0, 9000.0, 1.0), ("C02".into(), "", "fill+line", 40.0, 1200.0, 1200.0, 1.0), ("C00".into(), "Outline", "line", 80.0, 300.0, 300.0, 2.0)]);
        assert_eq!((a.cuts[0].interval, a.cuts[2].kerf), (0.08, 0.1));
        assert_eq!(line(&a, 0), [[10.0, 10.0], [110.0, 10.0], [110.0, 70.0], [10.0, 70.0]]);
        assert_eq!(a.items[1].geo, Geo::Circle { c: [30.0, 40.0], r: 8.0 });
        // Kurve von (90, 35) nach (90, 45), beide Griffe bei x = 90: gerade, also nur ihre Enden wichtig
        let c = line(&a, 2);
        assert!(close(c[0], [70.0, 35.0]) && c.iter().any(|p| close(*p, [90.0, 45.0])) && close(c[c.len() - 1], [70.0, 45.0]));
        // Gruppe um 90° gedreht: 6 × 2 bei (10, 0) wird 2 × 6 bei (60, 50)
        let r = line(&a, 3);
        assert!(r.iter().all(|p| ((p[0] - 60.0).abs() - 1.0).abs() < 1e-9 && ((p[1] - 50.0).abs() - 3.0).abs() < 1e-9));
        assert_eq!(line(&a, 4), [[60.0, 40.0], [60.0, 44.0], [57.0, 44.0]]);
        assert!(a.items[3].group.is_some() && a.items[3].group == a.items[4].group && a.items[0].group.is_none());
        assert!(matches!(&a.items[5].geo, Geo::Text { text, font, h, ah: 1, av: 1, .. } if text == "A1" && font == "Arial" && *h == 10.0));
        // Unbekanntes wird übersprungen und gezählt
        assert_eq!((a.items.len(), a.left.get("kind")), (6, Some(&1)));
    }

    #[test]
    fn tabs_by_number_or_distance() {
        let t = |x: &str| doc(&format!(r#"<CutSetting type="Cut"><index Value="0"/><tabsEnabled Value="1"/>{x}</CutSetting><Shape Type="Rect" CutIndex="0" W="60" H="40"/>"#)).cuts[0].tabs;
        // vier Stege, zusammen 4 mm: je 1 mm
        assert_eq!(t(r#"<tabCount Value="4"/><tabSize Value="4"/>"#).unwrap().on(200.0), (4.0, 1.0));
        // alle 50 mm auf 200 mm: vier; mit 0,5 mm zusammen wären sie zu dünn
        assert_eq!(t(r#"<tabCount Value="1"/><tabsUseSpacing Value="1"/><tabSpacing Value="50"/>"#).unwrap().on(200.0), (4.0, 0.5));
        assert_eq!(t(r#"<tabCount Value="1"/>"#), None);
    }

    #[test]
    fn mirrored_projects_look_like_on_the_screen_of_lightburn() {
        let t = |mx: &str, my: &str| {
            read(&format!(
                r#"<LightBurnProject MirrorX="{mx}" MirrorY="{my}"><CutSetting type="Cut"><index Value="0"/></CutSetting><Shape Type="Path" CutIndex="0"><VertList>V20 10V60 10V60 30</VertList><PrimList>LineOpen</PrimList></Shape></LightBurnProject>"#
            ))
            .unwrap()
        };
        let mut d = t("False", "False");
        assert!(!d.place([300.0, 200.0]));
        assert_eq!(line(&d, 0), [[20.0, 10.0], [60.0, 10.0], [60.0, 30.0]]);
        let mut d = t("True", "True");
        assert!(!d.place([300.0, 200.0]));
        assert_eq!(line(&d, 0), [[280.0, 190.0], [240.0, 190.0], [240.0, 170.0]]);
        // zu weit draußen: 10 mm vom Rand
        let mut d = t("False", "True");
        assert!(d.place([50.0, 200.0]));
        assert_eq!(line(&d, 0), [[10.0, 30.0], [50.0, 30.0], [50.0, 10.0]]);
    }

    #[test]
    fn old_files_with_single_points() {
        let d = doc(r#"<CutSetting type="Scan+Cut"><index Value="0"/><maxPower Value="50"/></CutSetting>
            <Shape Type="Path" CutIndex="0"><XForm>1 0 0 1 1 1</XForm><V vx="0" vy="0" c0x="1" c1x="1"/><V vx="8" vy="0" c0x="1" c1x="1"/><V vx="8" vy="6" c0x="1" c1x="1"/><P T="L" p0="0" p1="1"/><P T="L" p0="1" p1="2"/><P T="L" p0="2" p1="0"/></Shape>"#);
        assert_eq!(d.items[0].geo, Geo::Line { pts: vec![[1.0, 1.0], [9.0, 1.0], [9.0, 7.0]], closed: true });
        assert_eq!((d.cuts[0].mode, d.cuts[0].power, d.cuts[0].fill_power), ("fill+line", 50.0, 50.0));
    }

    #[test]
    fn broken_files_do_no_harm() {
        for t in ["", "x", "<a/>", "<LightBurnProject>", "<LightBurnProject></x>", "<!DOCTYPE a [<!ENTITY b \"c\">]><LightBurnProject/>", "<LightBurnProject><Shape Type=></LightBurnProject>", "<LightBurnProject/><b/>", "<LightBurnProject a=\"1/>"] {
            assert_eq!(read(t).err(), Some(Fail::Broken), "{t}");
        }
        assert_eq!(read(&format!("<LightBurnProject>{}</LightBurnProject>", "<Shape Type=\"Group\"><Children>".repeat(5000))).err(), Some(Fail::TooBig));
        let d = doc(r#"<Shape Type="Path" CutIndex="0"><VertList>V0 0Vx</VertList><PrimList>L0 1</PrimList></Shape><Shape Type="Path"><VertList>V0 0V1 1</VertList><PrimList>L0 9L</PrimList></Shape>
            <Shape Type="Rect" W="NaN" H="1"/><Shape Type="Rect" W="1" H="1"><XForm>1 0 0</XForm></Shape><Shape Type="Rect" W="1" H="1"><XForm>1 0 0 1 1e300 0</XForm></Shape><Shape/>"#);
        assert!(d.items.is_empty());
        assert_eq!((d.left["bad"], d.left["kind"]), (5, 1));
        assert_eq!(plain("&#x41;&amp;&nix;&"), "A&&nix;&");
    }

    #[test]
    fn material_library() {
        let l = library(r#"<LightBurnLibrary DisplayName="x"><Material name="Pappel"><Entry Thickness="3.0000" Desc="Schneiden"><CutSetting type="Cut"><index Value="0"/><name Value=""/><maxPower Value="95"/><speed Value="3.75"/><numPasses Value="2"/></CutSetting></Entry>
            <Entry Thickness="-1.0000" Desc="Matt" NoThickTitle="Oberfläche"><CutSetting type="Scan"><maxPower Value="20"/><speed Value="100"/></CutSetting></Entry></Material></LightBurnLibrary>"#)
        .unwrap();
        assert_eq!((l[0].name.as_str(), l[0].thickness, l[0].power, l[0].speed, l[0].passes), ("Pappel – Schneiden", 3.0, 95.0, 225.0, 2.0));
        assert_eq!((l[1].name.as_str(), l[1].thickness, l[1].mode, l[1].fill_speed), ("Pappel – Oberfläche – Matt", 0.0, "fill", 6000.0));
        assert!(library("<LightBurnProject/>").is_err());
    }
}
