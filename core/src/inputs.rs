//! EINGABEN UND KLEINE FORMEN – Zwilling von
//!   `src/editor/typedValues.ts`  getippte Maße: kleiner Rechner, Längen mit Einheit, Winkel, gesperrte Werte
//!   `src/editor/cmdParse.ts`     Befehlszeile: Befehlswörter, Bedingungen, Punkte (absolut, @relativ, polar)
//!   `src/editor/drawShapes.ts`   Stern, Langloch, Ring, Bogen mit Mittelpunkt
//!   `src/stockFit.ts`            passt der Auftrag ins Rohteil (Umrisse, tiefste Z-Stelle im G-Code)
//!   `src/editor/toImage.ts`      Bildgröße für „In Bild umwandeln“
//!   `src/routerDial.ts`          Wählrad der Oberfräse
//!
//! Folgt dem TypeScript Zeile für Zeile, auch bei den Regeln von JavaScript für Text (trim, \s, toLowerCase,
//! reguläre Ausdrücke). Nur Vergleich: was gilt, rechnet weiter das Fenster. Fälle: `tests/fixtures/inputs-cases.json.gz`.

use crate::gcodelint::{js_space, js_trim, utf16_len};
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::shapes::make_rect_points;
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct P {
    x: f64,
    y: f64,
}
fn pj(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}
/// Number(…) von Ziffern wie „12“, „1.5“, „.5“, „7.“
fn num_of(s: &str) -> f64 {
    s.parse::<f64>().unwrap_or(f64::NAN)
}

// =====================================================================
// KLEINER RECHNER (typedValues.ts)
// =====================================================================

/// Rechenausdruck auswerten, NaN bei Fehler
pub fn calc(text: &str) -> f64 {
    let s: String = text
        .chars()
        .filter(|&c| !js_space(c))
        .map(|c| match c {
            ',' => '.',
            '×' | 'x' | 'X' => '*',
            '÷' | ':' => '/',
            c => c,
        })
        .collect();
    if s.is_empty() || utf16_len(&s) > 200 {
        return f64::NAN;
    }
    let c: Vec<char> = s.chars().collect();
    struct Rd<'a> {
        c: &'a [char],
        i: usize,
    }
    impl Rd<'_> {
        fn peek(&self) -> Option<char> {
            self.c.get(self.i).copied()
        }
        fn num(&mut self) -> f64 {
            // /^(\d+\.?\d*|\.\d+)/
            let d = |k: usize| k < self.c.len() && self.c[k].is_ascii_digit();
            let mut j = self.i;
            if d(j) {
                while d(j) {
                    j += 1;
                }
                if j < self.c.len() && self.c[j] == '.' {
                    j += 1;
                    while d(j) {
                        j += 1;
                    }
                }
            } else if j < self.c.len() && self.c[j] == '.' && d(j + 1) {
                j += 1;
                while d(j) {
                    j += 1;
                }
            } else {
                return f64::NAN;
            }
            let t: String = self.c[self.i..j].iter().collect();
            self.i = j;
            num_of(&t)
        }
        fn factor(&mut self) -> f64 {
            match self.peek() {
                Some('-') => {
                    self.i += 1;
                    -self.factor()
                }
                Some('+') => {
                    self.i += 1;
                    self.factor()
                }
                Some('(') => {
                    self.i += 1;
                    let v = self.expr();
                    if self.peek() != Some(')') {
                        return f64::NAN;
                    }
                    self.i += 1;
                    v
                }
                _ => self.num(),
            }
        }
        fn term(&mut self) -> f64 {
            let mut v = self.factor();
            while matches!(self.peek(), Some('*') | Some('/')) {
                let op = self.c[self.i];
                self.i += 1;
                let r = self.factor();
                v = if op == '*' { v * r } else { v / r };
            }
            v
        }
        fn expr(&mut self) -> f64 {
            let mut v = self.term();
            while matches!(self.peek(), Some('+') | Some('-')) {
                let op = self.c[self.i];
                self.i += 1;
                let r = self.term();
                v = if op == '+' { v + r } else { v - r };
            }
            v
        }
    }
    let mut rd = Rd { c: &c, i: 0 };
    let v = rd.expr();
    if rd.i == c.len() && v.is_finite() {
        v
    } else {
        f64::NAN
    }
}

const MM_PER_IN: f64 = 25.4;

/// `/(mm|cm|in|inch|")\s*$/i`: Stelle und Einheit (kleingeschrieben)
fn unit_at_end(s: &str) -> Option<(usize, String)> {
    let c: Vec<char> = s.chars().collect();
    let rest_space = |k: usize| c[k..].iter().all(|&ch| js_space(ch));
    let mut byte = 0;
    for i in 0..c.len() {
        for u in ["mm", "cm", "in", "inch", "\""] {
            let n = u.chars().count();
            if i + n <= c.len() && c[i..i + n].iter().map(|ch| ch.to_ascii_lowercase()).eq(u.chars()) && rest_space(i + n) {
                return Some((byte, u.to_string()));
            }
        }
        byte += c[i].len_utf8();
    }
    None
}

/// `/^\s*(-?)(\d+)[\s-]+(\d+)\s*\/\s*(\d+)\s*$/` – gemischter Bruch „1 1/2“ oder „1-1/2“
fn mixed(s: &str) -> Option<(bool, String, String, String)> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let sp = |i: &mut usize| {
        while *i < c.len() && js_space(c[*i]) {
            *i += 1;
        }
    };
    let digits = |i: &mut usize| -> Option<String> {
        let st = *i;
        while *i < c.len() && c[*i].is_ascii_digit() {
            *i += 1;
        }
        if *i > st {
            Some(c[st..*i].iter().collect())
        } else {
            None
        }
    };
    sp(&mut i);
    let neg = i < c.len() && c[i] == '-';
    if neg {
        i += 1;
    }
    let a = digits(&mut i)?;
    let st = i;
    while i < c.len() && (js_space(c[i]) || c[i] == '-') {
        i += 1;
    }
    if i == st {
        return None;
    }
    let b = digits(&mut i)?;
    sp(&mut i);
    if i >= c.len() || c[i] != '/' {
        return None;
    }
    i += 1;
    sp(&mut i);
    let d = digits(&mut i)?;
    sp(&mut i);
    if i != c.len() {
        return None;
    }
    Some((neg, a, b, d))
}

/// Getippte Länge -> Millimeter (NaN = keine Zahl)
pub fn typed_len(text: &str, inch: bool) -> f64 {
    let mut s = js_trim(text).to_string();
    if s.is_empty() {
        return f64::NAN;
    }
    let mut factor = if inch { MM_PER_IN } else { 1.0 };
    if let Some((at, k)) = unit_at_end(&s) {
        factor = if k == "mm" {
            1.0
        } else if k == "cm" {
            10.0
        } else {
            MM_PER_IN
        };
        s = js_trim(&s[..at]).to_string();
    }
    let v = match mixed(&s) {
        Some((neg, a, b, d)) if num_of(&d) > 0.0 => (num_of(&a) + num_of(&b) / num_of(&d)) * if neg { -1.0 } else { 1.0 },
        _ => calc(&s),
    };
    if v.is_finite() {
        v * factor
    } else {
        f64::NAN
    }
}

/// Getippter Winkel in Grad, „°“ oder „deg“ am Ende erlaubt (`replace(/°|deg\s*$/gi, "")`)
pub fn typed_angle(text: &str) -> f64 {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '°' {
            i += 1;
            continue;
        }
        if i + 3 <= c.len() && c[i..i + 3].iter().map(|ch| ch.to_ascii_lowercase()).eq("deg".chars()) && c[i + 3..].iter().all(|&ch| js_space(ch)) {
            break;
        }
        out.push(c[i]);
        i += 1;
    }
    calc(&out)
}

/// Den Punkt, den die Maus mit den getippten Werten ergibt (lockPoint)
pub fn lock_point(tool: &str, from: P, mouse: P, a: Option<f64>, b: Option<f64>, from_center: bool) -> Value {
    let (dx, dy) = (mouse.x - from.x, mouse.y - from.y);
    let has_a = a.is_some_and(|v| v.is_finite());
    let has_b = b.is_some_and(|v| v.is_finite());
    if !has_a && !has_b {
        return pj(mouse.x, mouse.y);
    }
    if matches!(tool, "line" | "polygon" | "star" | "ring" | "circle") {
        let mouse_ang = if dx != 0.0 || dy != 0.0 { jsmath::atan2(dy, dx) } else { 0.0 };
        let ang = if has_b { b.unwrap() * (PI / 180.0) } else { mouse_ang };
        let len = if tool == "line" {
            if has_a {
                a.unwrap()
            } else {
                dx * jsmath::cos(ang) + dy * jsmath::sin(ang)
            }
        } else if has_a {
            a.unwrap() / 2.0
        } else {
            hypot2(dx, dy)
        };
        return pj(from.x + jsmath::cos(ang) * len, from.y + jsmath::sin(ang) * len);
    }
    let k = if from_center { 0.5 } else { 1.0 };
    let sx = if dx < 0.0 { -1.0 } else { 1.0 };
    let sy = if dy < 0.0 { -1.0 } else { 1.0 };
    pj(from.x + if has_a { sx * a.unwrap() * k } else { dx }, from.y + if has_b { sy * b.unwrap() * k } else { dy })
}

// =====================================================================
// BEFEHLSZEILE (cmdParse.ts)
// =====================================================================

const ALIASES: &[(&str, &str)] = &[
    ("l", "line"), ("line", "line"), ("pl", "line"), ("pline", "line"),
    ("rec", "rect"), ("rect", "rect"), ("rectangle", "rect"), ("rectang", "rect"),
    ("c", "circle"), ("ci", "circle"), ("circle", "circle"),
    ("el", "ellipse"), ("ellipse", "ellipse"),
    ("pol", "polygon"), ("polygon", "polygon"),
    ("star", "star"), ("slot", "slot"), ("ring", "ring"), ("donut", "ring"),
    ("a", "arc"), ("arc", "arc"), ("arcc", "arcCenter"), ("arccenter", "arcCenter"),
    ("spi", "spiral"), ("spiral", "spiral"), ("helix", "spiral"), ("arr", "arrow"), ("arrow", "arrow"),
    ("rec3", "rect3"), ("rect3", "rect3"), ("c3", "circle3"), ("circle3", "circle3"), ("3p", "circle3"),
    ("t", "text"), ("text", "text"), ("dt", "text"), ("mtext", "text"),
    ("di", "measure"), ("dist", "measure"), ("measure", "measure"),
    ("m", "move"), ("move", "move"),
    ("co", "copy"), ("cp", "copy"), ("copy", "copy"),
    ("ro", "rotate"), ("rotate", "rotate"),
    ("e", "erase"), ("erase", "erase"), ("del", "erase"), ("delete", "erase"),
    ("u", "undo"), ("undo", "undo"), ("redo", "redo"),
    ("o", "offset"), ("offset", "offset"),
    ("f", "corner"), ("fillet", "corner"), ("cha", "chamfer"), ("chamfer", "chamfer"),
    ("ex", "extend"), ("extend", "extend"),
    ("ext", "extrude"), ("extrude", "extrude"), ("body", "body"), ("bodies", "body"),
    ("j", "join"), ("join", "join"), ("x", "explode"), ("explode", "explode"), ("s", "stretch"), ("stretch", "stretch"),
    ("sc", "scale"), ("scale", "scale"), ("ortho", "ortho"),
    ("tr", "trim"), ("trim", "trim"),
    ("mi", "mirror"), ("mirror", "mirror"),
    ("z", "zoom"), ("zoom", "zoom"),
    ("v", "select"), ("select", "select"),
    ("?", "help"), ("help", "help"),
];
const CONS: &[(&str, &str)] = &[
    ("hor", "h"), ("horizontal", "h"), ("ver", "v"), ("vertical", "v"), ("par", "par"), ("parallel", "par"), ("perp", "perp"),
    ("perpendicular", "perp"), ("eq", "eq"), ("equal", "eq"), ("len", "len"), ("length", "len"), ("coin", "coin"),
    ("coincident", "coin"), ("ang", "ang"), ("angle", "ang"), ("on", "on"), ("fix", "fix"), ("tan", "tan"), ("tangent", "tan"),
    ("conc", "conc"), ("concentric", "conc"),
];

fn word_key(word: &str) -> String {
    let w = js_trim(word).to_lowercase();
    w.strip_prefix('_').map(str::to_string).unwrap_or(w)
}
pub fn parse_command(word: &str) -> Option<&'static str> {
    let w = word_key(word);
    ALIASES.iter().find(|(k, _)| *k == w).map(|(_, v)| *v)
}
/// Erste Kurzform eines Befehls in Großbuchstaben (Meldung der Befehlszeile „… gestartet“), None = unbekannter Befehl
#[allow(dead_code)] // nur das Fenster (src-ui/cmdl.rs)
pub fn first_alias(cmd: &str) -> Option<String> {
    ALIASES.iter().find(|(_, v)| *v == cmd).map(|(k, _)| k.to_uppercase())
}
pub fn parse_con_kind(word: &str) -> Option<&'static str> {
    let w = word_key(word);
    CONS.iter().find(|(k, _)| *k == w).map(|(_, v)| *v)
}

/// Zwei Zahlen trennen: „;“ zuerst, sonst „,“, sonst Leerzeichen
fn split_pair(s: &str) -> Option<(String, String)> {
    for sep in [Some(';'), Some(','), None] {
        let parts: Vec<String> = match sep {
            Some(ch) => s.split(ch).map(|p| js_trim(p).to_string()).filter(|p| !p.is_empty()).collect(),
            None => s.split(js_space).map(|p| js_trim(p).to_string()).filter(|p| !p.is_empty()).collect(),
        };
        if parts.len() == 2 {
            return Some((parts[0].clone(), parts[1].clone()));
        }
        if let Some(ch) = sep {
            if s.contains(ch) {
                return None;
            }
        }
    }
    None
}

/// Getippten Punkt lesen (mm), None = kein Punkt
pub fn parse_point(text: &str, last: Option<P>, mouse_dir: Option<f64>, inch: bool) -> Option<P> {
    let mut s = js_trim(text).to_string();
    if s.is_empty() {
        return None;
    }
    let mut rel = false;
    if let Some(r) = s.strip_prefix('@') {
        rel = true;
        s = js_trim(r).to_string();
    }
    if rel && last.is_none() {
        return None;
    }
    let base = if rel { last.unwrap() } else { P { x: 0.0, y: 0.0 } };
    if rel && s.is_empty() {
        return last;
    }
    if let Some(lt) = s.find('<') {
        let (len, ang) = (typed_len(&s[..lt], inch), typed_angle(&s[lt + 1..]));
        if !len.is_finite() || !ang.is_finite() {
            return None;
        }
        let a = (ang * PI) / 180.0;
        return Some(P { x: base.x + len * jsmath::cos(a), y: base.y + len * jsmath::sin(a) });
    }
    if let Some((px, py)) = split_pair(&s) {
        let (x, y) = (typed_len(&px, inch), typed_len(&py, inch));
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        return Some(P { x: base.x + x, y: base.y + y });
    }
    let (Some(l), Some(dir)) = (last, mouse_dir) else { return None };
    if rel {
        return None;
    }
    let len = typed_len(&s, inch);
    if !len.is_finite() {
        return None;
    }
    Some(P { x: l.x + len * jsmath::cos(dir), y: l.y + len * jsmath::sin(dir) })
}

// =====================================================================
// ZEICHENFORMEN (drawShapes.ts)
// =====================================================================

pub fn star_points(cx: f64, cy: f64, r: f64, n: f64, inner: f64, start_angle: f64) -> Vec<Value> {
    let tips = mx(3.0, js_round(n));
    let ratio = mx(0.05, mn(0.95, inner));
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < tips * 2.0 {
        let a = start_angle + (i * PI) / tips;
        let q = if (i as i64) % 2 == 1 { r * ratio } else { r };
        out.push(pj(cx + q * jsmath::cos(a), cy + q * jsmath::sin(a)));
        i += 1.0;
    }
    out
}

pub fn slot_points(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Value> {
    let r = mn((x1 - x0).abs(), (y1 - y0).abs()) / 2.0;
    let pts = make_rect_points(x0, y0, x1, y1, r);
    let n = pts.len();
    (0..n).filter(|&i| hypot2(pts[i].x - pts[(i + 1) % n].x, pts[i].y - pts[(i + 1) % n].y) > 1e-9).map(|i| pj(pts[i].x, pts[i].y)).collect()
}

pub fn ring_inner(outer: f64, wall: f64) -> Option<f64> {
    let inner = outer - wall;
    if wall > 0.0 && inner > 1e-6 {
        Some(inner)
    } else {
        None
    }
}

pub fn center_arc(c: P, start: P, mouse: P, ccw: bool, snap_rad: f64) -> Value {
    let radius = hypot2(start.x - c.x, start.y - c.y);
    if radius < 1e-6 {
        return Value::Null;
    }
    let a0 = jsmath::atan2(start.y - c.y, start.x - c.x);
    let mut a1 = jsmath::atan2(mouse.y - c.y, mouse.x - c.x);
    if snap_rad > 0.0 {
        a1 = a0 + js_round((a1 - a0) / snap_rad) * snap_rad;
    }
    let full = PI * 2.0;
    let mut sweep = ((a1 - a0) % full + full) % full;
    if !ccw {
        sweep = if sweep > 0.0 { sweep - full } else { 0.0 };
    }
    if sweep.abs() < 1e-6 {
        return Value::Null;
    }
    let at = |a: f64| pj(c.x + radius * jsmath::cos(a), c.y + radius * jsmath::sin(a));
    json!({ "start": pj(start.x, start.y), "end": at(a0 + sweep), "mid": at(a0 + sweep / 2.0), "radius": radius, "sweep": sweep })
}

// =====================================================================
// ROHTEIL (stockFit.ts)
// =====================================================================

#[derive(Deserialize, Clone, Copy)]
pub struct Box4 {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
#[derive(Deserialize, Clone, Copy)]
pub struct StockRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

pub fn count_outside(boxes: &[Box4], s: StockRect, tol: f64) -> usize {
    boxes.iter().filter(|b| b.x0 < s.x - tol || b.y0 < s.y - tol || b.x1 > s.x + s.w + tol || b.y1 > s.y + s.h + tol).count()
}

/// `G9x(?![.\d])` bzw. `G(…)(?!\d)` irgendwo in der Zeile
fn has_g(l: &[char], codes: &[&str], no_dot: bool) -> bool {
    for i in 0..l.len() {
        if l[i] != 'G' {
            continue;
        }
        for code in codes {
            let cc: Vec<char> = code.chars().collect();
            let end = i + 1 + cc.len();
            if end <= l.len() && l[i + 1..end] == cc[..] {
                let next = l.get(end).copied();
                let blocked = next.is_some_and(|ch| ch.is_ascii_digit() || (no_dot && ch == '.'));
                if !blocked {
                    return true;
                }
            }
        }
    }
    false
}

/// Erstes `Z\s*(-?\d*\.?\d+)` der Zeile
fn first_z(l: &[char]) -> Option<f64> {
    let d = |k: usize| k < l.len() && l[k].is_ascii_digit();
    for i in 0..l.len() {
        if l[i] != 'Z' {
            continue;
        }
        let mut j = i + 1;
        while j < l.len() && js_space(l[j]) {
            j += 1;
        }
        let st = j;
        if j < l.len() && l[j] == '-' {
            j += 1;
        }
        let ds = j;
        while d(j) {
            j += 1;
        }
        let int_end = j;
        let mut end = None;
        if j < l.len() && l[j] == '.' && d(j + 1) {
            let mut k = j + 1;
            while d(k) {
                k += 1;
            }
            end = Some(k);
        } else if int_end > ds {
            end = Some(int_end);
        }
        if let Some(e) = end {
            let t: String = l[st..e].iter().collect();
            return Some(t.parse::<f64>().unwrap_or(f64::NAN));
        }
    }
    None
}

/// Tiefste Z-Stelle eines Fräsprogramms (0 = nie unter der Oberseite)
pub fn deepest_z(gcode: &str) -> f64 {
    let (mut min, mut rel) = (0.0f64, false);
    for raw in gcode.split('\n') {
        // Klammern werden zu einem Leerzeichen, dann der Rest ab „;“ (ohne Zeilenende dahinter), dann groß
        let c: Vec<char> = raw.chars().collect();
        let mut s = String::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '(' {
                if let Some(j) = (i + 1..c.len()).find(|&j| c[j] == ')') {
                    s.push(' ');
                    i = j + 1;
                    continue;
                }
            }
            s.push(c[i]);
            i += 1;
        }
        let s = crate::gcodelint::strip_semicolon(&s).to_uppercase();
        let l: Vec<char> = s.chars().collect();
        if has_g(&l, &["91"], true) {
            rel = true;
        }
        if has_g(&l, &["90"], true) {
            rel = false;
        }
        if rel || has_g(&l, &["38", "53", "10", "92", "28", "30"], false) {
            continue;
        }
        if let Some(z) = first_z(&l) {
            min = mn(min, z);
        }
    }
    min
}

// =====================================================================
// IN BILD UMWANDELN (toImage.ts), WÄHLRAD (routerDial.ts)
// =====================================================================

/// Bildgröße: (Breite, Höhe in mm, Bildpunkte je mm, verkleinert?, Bildpunkte waagerecht, senkrecht)
fn raster_size(min_x: f64, min_y: f64, max_x: f64, max_y: f64, want_dpi: f64, max_px: f64) -> (f64, f64, f64, bool, f64, f64) {
    let px = 2.0;
    let w_mm = mx(0.01, (max_x - min_x) / px);
    let h_mm = mx(0.01, (max_y - min_y) / px);
    let longest = mx(w_mm, h_mm);
    let mut ppm = mx(0.1, want_dpi) / 25.4;
    let limited = longest * ppm > max_px;
    if limited {
        ppm = max_px / longest;
    }
    (w_mm, h_mm, ppm, limited, mx(1.0, js_round(w_mm * ppm)), mx(1.0, js_round(h_mm * ppm)))
}

/// Bildpunkte je Welt-Pixel (x, y): toPixel(x, y) = ((x − minX) · sx, (maxY − y) · sy)
pub fn raster_scale(min_x: f64, min_y: f64, max_x: f64, max_y: f64, want_dpi: f64, max_px: f64) -> (f64, f64) {
    let (w_mm, h_mm, _, _, pw, ph) = raster_size(min_x, min_y, max_x, max_y, want_dpi, max_px);
    (pw / w_mm / 2.0, ph / h_mm / 2.0)
}

pub fn raster_plan(min_x: f64, min_y: f64, max_x: f64, max_y: f64, want_dpi: f64, max_px: f64) -> Value {
    let (w_mm, _, ppm, limited, pw, ph) = raster_size(min_x, min_y, max_x, max_y, want_dpi, max_px);
    let (sx, sy) = raster_scale(min_x, min_y, max_x, max_y, want_dpi, max_px);
    let to_pixel = |x: f64, y: f64| pj((x - min_x) * sx, (max_y - y) * sy);
    json!({ "pw": pw, "ph": ph, "dpi": ppm * 25.4, "intervalMm": w_mm / pw, "limited": limited,
        "corners": [to_pixel(min_x, min_y), to_pixel(max_x, max_y), to_pixel((min_x + max_x) / 2.0, (min_y + max_y) / 2.0)] })
}

/// Felder, die ein Zeichenwerkzeug zum Tippen hat (Schlüssel der Beschriftung, Art); null = kein Tippen möglich
pub fn fields_for(tool: &str) -> Value {
    let f = |list: &[(&str, &str)]| json!(list.iter().map(|(key, kind)| json!({ "key": key, "kind": kind })).collect::<Vec<_>>());
    match tool {
        "line" => f(&[("typed.len", "len"), ("typed.angle", "angle")]),
        "rect" | "ellipse" | "slot" => f(&[("typed.w", "len"), ("typed.h", "len")]),
        "polygon" | "star" | "ring" => f(&[("typed.dia", "len"), ("typed.angle", "angle")]),
        "circle" => f(&[("typed.dia", "len")]),
        _ => Value::Null,
    }
}

/// Fräsrichtung aus Einstellung oder Projektdatei: "climb", "conventional" oder "" (wie bisher)
pub fn clean_mill_dir(v: &Value) -> &'static str {
    match v.as_str() {
        Some("climb") => "climb",
        Some("conventional") => "conventional",
        _ => "",
    }
}

const DIAL_MAKITA: [f64; 6] = [10000.0, 12000.0, 17000.0, 22000.0, 27000.0, 30000.0];
const DIAL_DEWALT: [f64; 6] = [16000.0, 18200.0, 20400.0, 22600.0, 24800.0, 27000.0];

/// Eigene Tabelle aus Text: 2 bis 12 Werte, aufsteigend; sonst None
pub fn parse_dial(text: &str) -> Option<Vec<f64>> {
    let v: Vec<f64> = text.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|p| !p.is_empty()).map(num_of).collect();
    if v.len() < 2 || v.len() > 12 || v.iter().any(|&x| !(x >= 500.0 && x <= 60000.0)) {
        return None;
    }
    for i in 1..v.len() {
        if v[i] <= v[i - 1] {
            return None;
        }
    }
    Some(v)
}

pub fn dial_table(model: &str, own: &str) -> Option<Vec<f64>> {
    match model {
        "makita" => Some(DIAL_MAKITA.to_vec()),
        "dewalt" => Some(DIAL_DEWALT.to_vec()),
        "own" => parse_dial(own),
        _ => None,
    }
}

pub fn dial_for(rpm: f64, table: &[f64]) -> Value {
    let n = table.len();
    let last = table[n - 1];
    if rpm <= table[0] {
        return json!({ "pos": 1, "rpm": table[0], "out": if rpm < table[0] * 0.97 { "low" } else { "" } });
    }
    if rpm >= last {
        return json!({ "pos": n, "rpm": last, "out": if rpm > last * 1.03 { "high" } else { "" } });
    }
    let mut i = 0;
    while table[i + 1] < rpm {
        i += 1;
    }
    let pos = js_round((i as f64 + 1.0 + (rpm - table[i]) / (table[i + 1] - table[i])) * 2.0) / 2.0;
    let k = mn((n - 1) as f64, pos.floor()) as usize;
    let f = pos - pos.floor();
    let out_rpm = if f != 0.0 && k < n { js_round(table[k - 1] + (table[k] - table[k - 1]) * f) } else { table[js_round(pos) as usize - 1] };
    json!({ "pos": pos, "rpm": out_rpm, "out": "" })
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// Befehlszeile nach Enter: alles, was aus dem getippten Text gelesen wird
    #[serde(rename = "cmdLine")]
    CmdLine {
        text: String,
        #[serde(default)]
        last: Option<P>,
        #[serde(rename = "mouseDir", default)]
        mouse_dir: Option<f64>,
        inch: bool,
    },
    #[serde(rename = "lock")]
    Lock {
        tool: String,
        from: P,
        mouse: P,
        #[serde(default)]
        a: Option<f64>,
        #[serde(default)]
        b: Option<f64>,
        #[serde(rename = "fromCenter", default)]
        from_center: bool,
    },
    #[serde(rename = "star")]
    Star { cx: f64, cy: f64, r: f64, n: f64, inner: f64, a: f64 },
    #[serde(rename = "slot")]
    Slot { x0: f64, y0: f64, x1: f64, y1: f64 },
    #[serde(rename = "ring")]
    Ring { outer: f64, wall: f64 },
    #[serde(rename = "centerArc")]
    CenterArc {
        c: P,
        start: P,
        mouse: P,
        ccw: bool,
        #[serde(rename = "snapRad")]
        snap_rad: f64,
    },
    #[serde(rename = "stockFit")]
    StockFit { boxes: Vec<Box4>, stock: StockRect, gcode: String },
    #[serde(rename = "rasterPlan")]
    RasterPlan {
        #[serde(rename = "minX")]
        min_x: f64,
        #[serde(rename = "minY")]
        min_y: f64,
        #[serde(rename = "maxX")]
        max_x: f64,
        #[serde(rename = "maxY")]
        max_y: f64,
        dpi: f64,
        #[serde(rename = "maxPx")]
        max_px: f64,
        /// auch den Maßstab Welt-Pixel → Bildpunkt (sx, sy) mitgeben (toPixel im Fenster)
        #[serde(default)]
        scale: bool,
    },
    /// Felder zum Tippen beim Zeichnen (fieldsFor in typedValues.ts); null = kein Tippen möglich
    #[serde(rename = "fields")]
    Fields {
        #[serde(default)]
        tool: Value,
    },
    /// Fräsrichtung einer Bearbeitung, gesäubert (cleanMillDir in millDir.ts)
    #[serde(rename = "millDir")]
    MillDir {
        #[serde(default)]
        v: Value,
    },
    #[serde(rename = "dial")]
    Dial { model: String, own: String, rpm: f64 },
}

fn num_or_null(v: f64) -> Value {
    if v.is_finite() {
        json!(v)
    } else {
        Value::Null
    }
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::CmdLine { text, last, mouse_dir, inch } => json!({
            "command": parse_command(text), "con": parse_con_kind(text), "len": num_or_null(typed_len(text, *inch)),
            "angle": num_or_null(typed_angle(text)), "calc": num_or_null(calc(text)),
            "point": parse_point(text, *last, *mouse_dir, *inch).map(|p| pj(p.x, p.y)),
        }),
        Job::Lock { tool, from, mouse, a, b, from_center } => lock_point(tool, *from, *mouse, *a, *b, *from_center),
        Job::Star { cx, cy, r, n, inner, a } => json!(star_points(*cx, *cy, *r, *n, *inner, *a)),
        Job::Slot { x0, y0, x1, y1 } => json!(slot_points(*x0, *y0, *x1, *y1)),
        Job::Ring { outer, wall } => json!(ring_inner(*outer, *wall)),
        Job::CenterArc { c, start, mouse, ccw, snap_rad } => center_arc(*c, *start, *mouse, *ccw, *snap_rad),
        Job::StockFit { boxes, stock, gcode } => json!({ "outside": count_outside(boxes, *stock, 0.05), "deepest": deepest_z(gcode) }),
        Job::RasterPlan { min_x, min_y, max_x, max_y, dpi, max_px, scale } => {
            let mut r = raster_plan(*min_x, *min_y, *max_x, *max_y, *dpi, *max_px);
            if *scale {
                let (sx, sy) = raster_scale(*min_x, *min_y, *max_x, *max_y, *dpi, *max_px);
                // keine endliche Zahl als Text wie String() im Fenster
                let t = |v: f64| if v.is_finite() { json!(v) } else { json!(jsmath::js_num(v)) };
                r["sx"] = t(sx);
                r["sy"] = t(sy);
            }
            r
        }
        Job::Fields { tool } => fields_for(tool.as_str().unwrap_or("")),
        Job::MillDir { v } => json!(clean_mill_dir(v)),
        Job::Dial { model, own, rpm } => match dial_table(model, own) {
            Some(t) if *rpm > 0.0 => dial_for(*rpm, &t),
            _ => Value::Null,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn first_alias_of_commands() {
        assert_eq!(first_alias("line").as_deref(), Some("L"));
        assert_eq!(first_alias("rect").as_deref(), Some("REC"));
        assert_eq!(first_alias("arcCenter").as_deref(), Some("ARCC"));
        assert_eq!(first_alias("measure").as_deref(), Some("DI"));
        assert_eq!(first_alias("help").as_deref(), Some("?"));
        assert_eq!(first_alias("nothing"), None);
        // jede Kurzform führt zurück zu ihrem Befehl
        for (_, cmd) in ALIASES {
            assert_eq!(parse_command(&first_alias(cmd).unwrap()), Some(*cmd));
        }
    }

    #[test]
    fn typed_fields_mill_dir_and_raster_scale() {
        assert_eq!(fields_for("line"), json!([{ "key": "typed.len", "kind": "len" }, { "key": "typed.angle", "kind": "angle" }]));
        assert_eq!(fields_for("slot"), json!([{ "key": "typed.w", "kind": "len" }, { "key": "typed.h", "kind": "len" }]));
        assert_eq!(fields_for("circle"), json!([{ "key": "typed.dia", "kind": "len" }]));
        assert_eq!(fields_for("select"), Value::Null);
        assert_eq!(clean_mill_dir(&json!("climb")), "climb");
        assert_eq!(clean_mill_dir(&json!("conventional")), "conventional");
        for v in [json!("Climb"), json!(1), Value::Null, json!({ "x": 1 })] {
            assert_eq!(clean_mill_dir(&v), "");
        }
        // Maßstab: die Ecken landen auf dem Bildrand
        let (sx, sy) = raster_scale(0.0, 0.0, 420.0, 594.0, 254.0, 8000.0);
        let p = raster_plan(0.0, 0.0, 420.0, 594.0, 254.0, 8000.0);
        assert!((420.0 * sx - p["pw"].as_f64().unwrap()).abs() < 1e-9);
        assert!((594.0 * sy - p["ph"].as_f64().unwrap()).abs() < 1e-9);
        let j: Job = serde_json::from_value(json!({ "op": "rasterPlan", "minX": 0, "minY": 0, "maxX": 10, "maxY": 10, "dpi": 254, "maxPx": 8000, "scale": true })).unwrap();
        assert!(run(&j)["sx"].is_number());
    }

    #[test]
    fn same_inputs_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/inputs-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 60, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
