//! EIGENE GENERATOREN: eine Vorlage ist ein kurzer Text mit Reglern und Formen – eine kleine, eigene Sprache, kein
//! JavaScript. Reine Rechnung: Text + Reglerwerte rein, Formen (mm) raus. Vorlagen können fremd sein (aus einer Datei):
//! sie können nichts lesen, nichts schreiben und nicht ewig laufen (Schritte, Formen und Punkte sind begrenzt).
//! Die eingebauten Teile (Lochkreis, Riemenform …) sind Vorlagen derselben Sprache: src-tauri/src/parts/*.txt.
//!
//!   # Bemerkung
//!   title "Lochplatte"
//!   slider d = 80, 10, 500, 1, "Durchmesser"     Vorgabe, kleinster, größter Wert, Schritt, Beschriftung
//!   switch disc = 1, "Scheibe"                   an (1) / aus (0)
//!   choice art = 1, "Art|rund|eckig"             Auswahlliste: Beschriftung, dann die Namen; art ist 1, 2 …
//!   r = d / 2                                    rechnen (calc.rs)
//!   if disc = 1 … else … end
//!   for i = 1 to 6 … end                         auch: to 10 step 2; jeder Durchgang beginnt wieder am alten Platz
//!   group … end                                  Verschieben und Drehen gilt nur bis end
//!   move x, y      turn winkel
//!   outside / inside / online / engrave          allein: für alles danach; vor einer Form: nur für sie
//!   rect x, y, w, h [, eckenradius]              x und y sind immer die MITTE
//!   circle x, y, d      ellipse x, y, w, h       polygon x, y, d, ecken [, winkel]     star x, y, d, innen, zacken [, winkel]
//!   slot x1, y1, x2, y2, d                       ring x, y, außen, innen [, von, bis]
//!   line x1, y1, x2, y2                          arc x, y, d, von, bis
//!   path / open path … end                       darin: to x, y   bend x, y, radius (+ links, - rechts)   curve x1, y1, x2, y2, x, y
//!   text x, y, höhe, "Text {d}"
//!   join … end                                   alles darin wird eine Fläche; minus form = weg davon; round r = Ecken runden
//!   warn "Text"
use crate::calc;
use crate::polyclip::{self, Multi, Op, Ring};
use crate::polyoffset;
use serde::Serialize;
use std::collections::HashMap;

pub const MAX_TEXT: usize = 24_000;
const MAX_LINES: usize = 600;
const MAX_LINE: usize = 400;
const MAX_NEST: usize = 12;
const MAX_STEPS: usize = 50_000;
const MAX_SHAPES: usize = 2_000;
const MAX_POINTS: usize = 150_000;
const MAX_JOIN: usize = 400;
const MAX_SLIDERS: usize = 40;
/// größtes Maß einer Form in mm (gegen Unsinn aus fremden Vorlagen)
const MAX_MM: f64 = 20_000.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fault {
    /// Zeile, ab 1
    pub line: usize,
    /// syntax, unknown, math, command, args, end, long, steps, many, size, path, join, sliders, name
    pub code: &'static str,
    pub what: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slider {
    pub name: String,
    pub label: String,
    pub switch: bool,
    /// Auswahlliste (choice): die Namen, der Wert ist 1, 2 …; sonst leer
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    pub def: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shape {
    pub pts: Vec<[f64; 2]>,
    pub closed: bool,
    /// outside, inside, on-line; engrave (= auf der Linie, schwächere Ebene)
    pub mode: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Out {
    pub title: String,
    pub sliders: Vec<Slider>,
    pub shapes: Vec<Shape>,
    pub warnings: Vec<String>,
    pub fault: Option<Fault>,
}

// =====================================================================
// LESEN: Zeilen → Baum
// =====================================================================

#[derive(Debug)]
struct Stmt {
    line: usize,
    what: What,
}
#[derive(Debug)]
enum What {
    Title(String),
    Slider { name: String, args: Vec<String>, label: String, switch: bool, options: Vec<String> },
    Set(String, String),
    If(String, Vec<Stmt>, Vec<Stmt>),
    For { name: String, from: String, to: String, step: String, body: Vec<Stmt> },
    Group(Vec<Stmt>),
    Join(Vec<Stmt>, &'static str),
    Path(Vec<Stmt>, bool, &'static str, bool),
    Mode(&'static str),
    /// Befehl, Werte, Text, Art (leer: die geltende), minus
    Cmd(String, Vec<String>, String, &'static str, bool),
}

const CMDS: [&str; 18] = [
    "move", "turn", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "line", "arc", "text", "to", "bend", "curve", "round",
    "warn", "minus",
];

fn fault(line: usize, code: &'static str, what: &str) -> Fault {
    Fault { line, code, what: what.chars().take(60).collect() }
}

/// Text in "…" am Ende der Zeile abtrennen
fn split_text(s: &str) -> Result<(String, Option<String>), ()> {
    let Some(a) = s.find('"') else { return Ok((s.trim().to_string(), None)) };
    let rest = &s[a + 1..];
    let Some(b) = rest.find('"') else { return Err(()) };
    if !rest[b + 1..].trim().is_empty() {
        return Err(());
    }
    Ok((s[..a].trim().trim_end_matches(',').trim().to_string(), Some(rest[..b].to_string())))
}
/// Bemerkung weg (# außerhalb von "…")
fn no_comment(s: &str) -> &str {
    let mut q = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => q = !q,
            '#' if !q => return &s[..i],
            _ => {}
        }
    }
    s
}
/// Werte, getrennt durch Komma außerhalb von Klammern
fn split_args(s: &str) -> Vec<String> {
    if s.trim().is_empty() {
        return vec![];
    }
    let (mut v, mut depth, mut cur) = (vec![], 0i32, String::new());
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' | ';' if depth == 0 => {
                v.push(std::mem::take(&mut cur).trim().to_string());
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    v.push(cur.trim().to_string());
    v
}
fn word(s: &str) -> (&str, &str) {
    let e = s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    (&s[..e], s[e..].trim_start())
}
fn mode_of(w: &str) -> Option<&'static str> {
    Some(match w {
        "outside" => "outside",
        "inside" => "inside",
        "online" => "on-line",
        "engrave" => "engrave",
        _ => return None,
    })
}
/// `name = rest`, aber nicht `name == …`
fn assign(s: &str) -> Option<(String, String)> {
    let (w, rest) = word(s);
    let r = rest.strip_prefix('=')?;
    (!w.is_empty() && !r.starts_with('=')).then(|| (w.to_lowercase(), r.trim().to_string()))
}

struct Reader<'a> {
    lines: Vec<(usize, &'a str)>,
    i: usize,
}
impl Reader<'_> {
    /// bis „end“ (bzw. „else“); sagt, womit es aufhörte
    fn block(&mut self, nest: usize, top: bool) -> Result<(Vec<Stmt>, bool), Fault> {
        let mut out = vec![];
        let open = self.i.checked_sub(1).map(|k| self.lines[k].0).unwrap_or(1);
        if nest > MAX_NEST {
            return Err(fault(open, "many", ""));
        }
        while let Some(&(line, raw)) = self.lines.get(self.i) {
            self.i += 1;
            let low = raw.to_lowercase();
            if low == "end" || low == "else" {
                if top {
                    return Err(fault(line, "end", &low));
                }
                return Ok((out, low == "else"));
            }
            let what = self.stmt(line, raw, nest)?;
            out.push(Stmt { line, what });
        }
        if top {
            Ok((out, false))
        } else {
            Err(fault(open, "end", self.lines[self.i.min(self.lines.len()) - 1].1))
        }
    }
    fn body(&mut self, line: usize, nest: usize) -> Result<Vec<Stmt>, Fault> {
        let (b, els) = self.block(nest + 1, false)?;
        if els {
            return Err(fault(line, "end", "else"));
        }
        Ok(b)
    }
    fn stmt(&mut self, line: usize, raw: &str, nest: usize) -> Result<What, Fault> {
        let bad = |w: &str| fault(line, "syntax", w);
        if let Some((n, e)) = assign(raw) {
            if !calc::name_ok(&n) || CMDS.contains(&n.as_str()) {
                return Err(fault(line, "name", &n));
            }
            return Ok(What::Set(n, e));
        }
        let (w, rest) = word(raw);
        let mut w = w.to_lowercase();
        let mut rest = rest.to_string();
        let mut mode = "";
        if let Some(m) = mode_of(&w) {
            if rest.is_empty() {
                return Ok(What::Mode(m));
            }
            mode = m;
            let (w2, r2) = word(&rest);
            (w, rest) = (w2.to_lowercase(), r2.to_string());
        }
        let mut minus = false;
        if w == "minus" {
            minus = true;
            let (w2, r2) = word(&rest);
            (w, rest) = (w2.to_lowercase(), r2.to_string());
        }
        let mut closed = true;
        if w == "open" {
            closed = false;
            let (w2, r2) = word(&rest);
            (w, rest) = (w2.to_lowercase(), r2.to_string());
            if w != "path" {
                return Err(bad(raw));
            }
        }
        match w.as_str() {
            "title" => {
                let (_, t) = split_text(&rest).map_err(|_| bad(raw))?;
                Ok(What::Title(t.ok_or_else(|| bad(raw))?))
            }
            "slider" | "switch" | "choice" => {
                let (n, r) = assign(&rest).ok_or_else(|| bad(raw))?;
                if !calc::name_ok(&n) || CMDS.contains(&n.as_str()) {
                    return Err(fault(line, "name", &n));
                }
                let (r, label) = split_text(&r).map_err(|_| bad(raw))?;
                let args = split_args(&r);
                let switch = w == "switch";
                let choice = w == "choice";
                if args.len() != if switch || choice { 1 } else { 4 } {
                    return Err(fault(line, "args", &w));
                }
                let mut label = label.unwrap_or_else(|| n.clone());
                let mut options = vec![];
                if choice {
                    let mut all = label.split('|').map(|t| t.trim().to_string());
                    let first = all.next().unwrap_or_default();
                    options = all.collect();
                    label = first;
                    if options.is_empty() || options.iter().any(String::is_empty) {
                        return Err(fault(line, "args", &w));
                    }
                }
                Ok(What::Slider { label, name: n, args, switch, options })
            }
            "if" => {
                let (a, els) = self.block(nest + 1, false)?;
                let b = if els { self.body(line, nest)? } else { vec![] };
                Ok(What::If(rest, a, b))
            }
            "for" => {
                let (n, r) = assign(&rest).ok_or_else(|| bad(raw))?;
                if !calc::name_ok(&n) {
                    return Err(fault(line, "name", &n));
                }
                let low = r.to_lowercase();
                let (from, r) = low.split_once(" to ").ok_or_else(|| bad(raw))?;
                let (to, step) = r.split_once(" step ").unwrap_or((r, "1"));
                let (from, to, step) = (from.to_string(), to.to_string(), step.to_string());
                Ok(What::For { name: n, from, to, step, body: self.body(line, nest)? })
            }
            "group" => Ok(What::Group(self.body(line, nest)?)),
            "join" => Ok(What::Join(self.body(line, nest)?, mode)),
            "path" => Ok(What::Path(self.body(line, nest)?, closed, mode, minus)),
            c if CMDS.contains(&c) && c != "minus" => {
                let (r, text) = split_text(&rest).map_err(|_| bad(raw))?;
                Ok(What::Cmd(w, split_args(&r), text.unwrap_or_default(), mode, minus))
            }
            _ => Err(fault(line, "command", if w.is_empty() { raw } else { &w })),
        }
    }
}

// =====================================================================
// RECHNEN
// =====================================================================

/// Verschieben und Drehen: x' = a·x − b·y + dx, y' = b·x + a·y + dy
#[derive(Clone, Copy)]
struct Place {
    a: f64,
    b: f64,
    dx: f64,
    dy: f64,
}
impl Place {
    fn at(&self, x: f64, y: f64) -> [f64; 2] {
        [self.a * x - self.b * y + self.dx, self.b * x + self.a * y + self.dy]
    }
}

struct Run<'a> {
    vars: HashMap<String, f64>,
    given: &'a HashMap<String, f64>,
    out: Out,
    steps: usize,
    points: usize,
    place: Place,
    mode: &'static str,
    /// gerade offener Pfad (eigene Koordinaten, erst am Ende gesetzt)
    path: Option<Vec<[f64; 2]>>,
    /// gerade offene Fläche (join): Fläche, Anzahl der Formen
    join: Option<(Multi, usize)>,
    /// Einzellinien-Schrift: (Text, Höhe) → Linien
    font: &'a dyn Fn(&str, f64) -> Vec<(Vec<[f64; 2]>, bool)>,
}

const DEG: f64 = std::f64::consts::PI / 180.0;
/// Bogenschritte: höchstens 0,01 mm neben dem echten Kreis
fn arc_steps(r: f64, sweep: f64) -> usize {
    let per = 2.0 * (1.0 - (0.01 / r.max(0.02)).min(0.5)).acos();
    ((sweep.abs() / per).ceil() as usize).clamp(2, 720)
}
/// Bogen von a0 bis a1 (Bogenmaß), beide Enden dabei
fn arc(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64) -> Vec<[f64; 2]> {
    let n = arc_steps(rx.max(ry), a1 - a0);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            [cx + rx * a.cos(), cy + ry * a.sin()]
        })
        .collect()
}
fn full(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<[f64; 2]> {
    // mindestens 24 Ecken, auch bei winzigen Löchern; durch 4 teilbar, damit rechts, oben, links und unten genau stimmen
    let n = arc_steps(rx.max(ry), 2.0 * std::f64::consts::PI).max(24).div_ceil(4) * 4;
    (0..n).map(|i| 2.0 * std::f64::consts::PI * i as f64 / n as f64).map(|a| [cx + rx * a.cos(), cy + ry * a.sin()]).collect()
}
/// Punkte fast aufeinander weg (auch Ende = Anfang)
fn clean(pts: &[[f64; 2]], closed: bool) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = vec![];
    for p in pts {
        if v.last().is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-4) {
            v.push(*p);
        }
    }
    while closed && v.len() > 1 && (v[0][0] - v[v.len() - 1][0]).hypot(v[0][1] - v[v.len() - 1][1]) <= 1e-4 {
        v.pop();
    }
    v
}
/// Ecken eines Rings runden: erst nach innen und zurück (Außenecken), dann nach außen und zurück (Innenecken)
fn round_ring(ring: &Ring, r: f64) -> Ring {
    let mut now = clean(ring, true);
    for d in [-r, r] {
        let there = polyoffset::offset_polygon(&now, d, 0.01);
        // zerfällt oder verschwindet die Form, bleibt sie eckig
        if there.len() != 1 {
            continue;
        }
        let back = polyoffset::offset_polygon(&there[0], -d, 0.01);
        if back.len() == 1 && back[0].len() > 2 {
            now = back.into_iter().next().unwrap();
        }
    }
    now
}

impl Run<'_> {
    fn calc(&self, line: usize, e: &str) -> Result<f64, Fault> {
        calc::eval(e, &|n| self.vars.get(n).copied()).map_err(|x| match x {
            calc::Err::Syntax => fault(line, "syntax", e),
            calc::Err::Unknown(n) => fault(line, "unknown", &n),
            calc::Err::Math => fault(line, "math", e),
        })
    }
    fn list(&mut self, stmts: &[Stmt]) -> Result<(), Fault> {
        for s in stmts {
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Err(fault(s.line, "steps", ""));
            }
            self.one(s)?;
        }
        Ok(())
    }
    /// Verschieben, Drehen und Art gelten nur in diesem Block
    fn scoped(&mut self, stmts: &[Stmt]) -> Result<(), Fault> {
        let keep = (self.place, self.mode);
        let r = self.list(stmts);
        (self.place, self.mode) = keep;
        r
    }
    fn one(&mut self, s: &Stmt) -> Result<(), Fault> {
        let line = s.line;
        match &s.what {
            What::Title(t) => self.out.title = t.chars().take(60).collect(),
            What::Slider { name, args, label, switch, options } => {
                if self.out.sliders.len() >= MAX_SLIDERS || self.out.sliders.iter().any(|x| x.name == *name) {
                    return Err(fault(line, "sliders", name));
                }
                let v: Vec<f64> = args.iter().map(|a| self.calc(line, a)).collect::<Result<_, _>>()?;
                let (def, min, max, step) = if *switch {
                    (v[0], 0.0, 1.0, 1.0)
                } else if !options.is_empty() {
                    (v[0], 1.0, options.len() as f64, 1.0)
                } else { (v[0], v[1], v[2], v[3]) };
                if min > max || step <= 0.0 {
                    return Err(fault(line, "args", name));
                }
                let mut value = self.given.get(name).copied().filter(|x| x.is_finite()).unwrap_or(def).clamp(min, max);
                if *switch || !options.is_empty() {
                    value = value.round();
                }
                self.vars.insert(name.clone(), value);
                let label = label.chars().take(60).collect();
                self.out.sliders.push(Slider { name: name.clone(), label, switch: *switch, options: options.clone(), def, min, max, step, value });
            }
            What::Set(n, e) => {
                let v = self.calc(line, e)?;
                self.vars.insert(n.clone(), v);
                if self.vars.len() > 300 {
                    return Err(fault(line, "many", n));
                }
            }
            What::If(c, a, b) => {
                let yes = self.calc(line, c)? != 0.0;
                self.list(if yes { a } else { b })?;
            }
            What::For { name, from, to, step, body } => {
                let (a, b, st) = (self.calc(line, from)?, self.calc(line, to)?, self.calc(line, step)?);
                if st == 0.0 {
                    return Err(fault(line, "math", "step 0"));
                }
                let n = ((b - a) / st + 1e-9).floor();
                if n > MAX_STEPS as f64 {
                    return Err(fault(line, "steps", ""));
                }
                let mut i = 0.0;
                while i <= n {
                    self.vars.insert(name.clone(), a + st * i);
                    self.steps += 1;
                    if self.steps > MAX_STEPS {
                        return Err(fault(line, "steps", ""));
                    }
                    self.scoped(body)?;
                    i += 1.0;
                }
            }
            What::Group(b) => self.scoped(b)?,
            What::Mode(m) => self.mode = m,
            What::Join(b, m) => {
                if self.join.is_some() || self.path.is_some() {
                    return Err(fault(line, "join", ""));
                }
                self.join = Some((vec![], 0));
                let r = self.scoped(b);
                let (area, _) = self.join.take().unwrap();
                r?;
                for poly in &area {
                    // wo sich zwei Formen nur berühren, bleiben manchmal Splitter ohne Fläche übrig
                    let solid = |r: &&Ring| polyoffset::polygon_area(r).abs() > 0.01;
                    for (i, ring) in poly.iter().enumerate().filter(|(_, r)| solid(r)) {
                        let mode = match (*m, i) {
                            ("", 0) => "outside",
                            ("", _) => "inside",
                            (m, _) => m,
                        };
                        self.push(line, ring.clone(), true, mode)?;
                    }
                }
            }
            What::Path(b, closed, m, minus) => {
                if self.path.is_some() {
                    return Err(fault(line, "path", ""));
                }
                self.path = Some(vec![]);
                let r = self.scoped(b);
                let pts = self.path.take().unwrap();
                r?;
                self.put(line, pts, *closed, m, *minus)?;
            }
            What::Cmd(c, args, text, m, minus) => {
                if c == "warn" {
                    self.warn(text);
                    return Ok(());
                }
                let a: Vec<f64> = args.iter().map(|e| self.calc(line, e)).collect::<Result<_, _>>()?;
                if a.iter().any(|v| v.abs() > MAX_MM * 10.0) {
                    return Err(fault(line, "size", c));
                }
                self.cmd(line, c, &a, text, m, *minus)?;
            }
        }
        Ok(())
    }
    fn warn(&mut self, text: &str) {
        let t = self.fill(text);
        if self.out.warnings.len() < 10 && !self.out.warnings.contains(&t) {
            self.out.warnings.push(t);
        }
    }
    /// {name} durch den Wert ersetzen
    fn fill(&self, text: &str) -> String {
        let mut s: String = text.chars().take(200).collect();
        for (n, v) in &self.vars {
            if s.contains('{') {
                s = s.replace(&format!("{{{n}}}"), &calc::field_text(*v));
            }
        }
        s
    }
    fn cmd(&mut self, line: usize, c: &str, a: &[f64], text: &str, m: &'static str, minus: bool) -> Result<(), Fault> {
        let n = |lo: usize, hi: usize| if (lo..=hi).contains(&a.len()) { Ok(()) } else { Err(fault(line, "args", c)) };
        let opt = |i: usize, d: f64| a.get(i).copied().unwrap_or(d);
        // Maße, die null oder negativ sind: die Form gibt es dann nicht (so fallen Teile beim Schieben eines Reglers weg)
        let none = |v: f64| v.is_nan() || v <= 1e-9;
        match c {
            "move" => {
                n(2, 2)?;
                let [x, y] = self.place.at(a[0], a[1]);
                (self.place.dx, self.place.dy) = (x, y);
            }
            "turn" => {
                n(1, 1)?;
                let (s, k) = (a[0] * DEG).sin_cos();
                let p = self.place;
                (self.place.a, self.place.b) = (p.a * k - p.b * s, p.b * k + p.a * s);
            }
            "rect" => {
                n(4, 5)?;
                if none(a[2]) || none(a[3]) {
                    return Ok(());
                }
                let (x, y, w, h) = (a[0], a[1], a[2] / 2.0, a[3] / 2.0);
                let r = opt(4, 0.0).clamp(0.0, w.min(h));
                let pts = if r < 1e-6 {
                    vec![[x - w, y - h], [x + w, y - h], [x + w, y + h], [x - w, y + h]]
                } else {
                    let q = 90.0 * DEG;
                    let mut v = vec![];
                    for (i, (cx, cy)) in [(x + w - r, y + h - r), (x - w + r, y + h - r), (x - w + r, y - h + r), (x + w - r, y - h + r)].into_iter().enumerate() {
                        v.extend(arc(cx, cy, r, r, q * i as f64, q * (i + 1) as f64));
                    }
                    v
                };
                self.add(line, pts, true, m, minus)?;
            }
            "circle" => {
                n(3, 3)?;
                if !none(a[2]) {
                    self.add(line, full(a[0], a[1], a[2] / 2.0, a[2] / 2.0), true, m, minus)?;
                }
            }
            "ellipse" => {
                n(4, 4)?;
                if !none(a[2]) && !none(a[3]) {
                    self.add(line, full(a[0], a[1], a[2] / 2.0, a[3] / 2.0), true, m, minus)?;
                }
            }
            "polygon" | "star" => {
                let star = c == "star";
                n(if star { 5 } else { 4 }, if star { 6 } else { 5 })?;
                let (inner, k, turn) = if star { (a[3], a[4], opt(5, 0.0)) } else { (0.0, a[3], opt(4, 0.0)) };
                let k = k.round();
                if none(a[2]) || (star && none(inner)) {
                    return Ok(());
                }
                if !(3.0..=360.0).contains(&k) {
                    return Err(fault(line, "args", c));
                }
                let steps = k as usize * if star { 2 } else { 1 };
                let pts = (0..steps)
                    .map(|i| {
                        let r = if star && i % 2 == 1 { inner } else { a[2] } / 2.0;
                        let w = (turn + 360.0 * i as f64 / steps as f64) * DEG;
                        [a[0] + r * w.cos(), a[1] + r * w.sin()]
                    })
                    .collect();
                self.add(line, pts, true, m, minus)?;
            }
            "slot" => {
                n(5, 5)?;
                let r = a[4] / 2.0;
                if none(r) {
                    return Ok(());
                }
                let w = (a[3] - a[1]).atan2(a[2] - a[0]);
                let q = 90.0 * DEG;
                let mut v = arc(a[2], a[3], r, r, w - q, w + q);
                v.extend(arc(a[0], a[1], r, r, w + q, w + 3.0 * q));
                self.add(line, v, true, m, minus)?;
            }
            "ring" => {
                n(4, 6)?;
                if a.len() == 5 {
                    return Err(fault(line, "args", c));
                }
                let (ro, ri) = (a[2] / 2.0, a[3] / 2.0);
                let (w0, w1) = (opt(4, 0.0), opt(5, 360.0));
                if none(ro) || ri >= ro {
                    return Ok(());
                }
                if a.len() == 4 || (w1 - w0).abs() >= 360.0 {
                    if self.join.is_some() {
                        // als eine Fläche mit Loch
                        let mut rings = vec![full(a[0], a[1], ro, ro)];
                        if !none(ri) {
                            rings.push(full(a[0], a[1], ri, ri));
                        }
                        let rings = rings.into_iter().map(|r| r.into_iter().map(|q| self.place.at(q[0], q[1])).collect()).collect();
                        return self.area(line, vec![rings], minus);
                    }
                    self.add(line, full(a[0], a[1], ro, ro), true, if m.is_empty() { "outside" } else { m }, minus)?;
                    if !none(ri) {
                        self.add(line, full(a[0], a[1], ri, ri), true, if m.is_empty() { "inside" } else { m }, minus)?;
                    }
                    return Ok(());
                }
                let mut v = arc(a[0], a[1], ro, ro, w0 * DEG, w1 * DEG);
                if none(ri) {
                    v.push([a[0], a[1]]);
                } else {
                    v.extend(arc(a[0], a[1], ri, ri, w1 * DEG, w0 * DEG));
                }
                self.add(line, v, true, m, minus)?;
            }
            "line" => {
                n(4, 4)?;
                self.add(line, vec![[a[0], a[1]], [a[2], a[3]]], false, m, minus)?;
            }
            "arc" => {
                n(5, 5)?;
                let r = a[2].max(0.0) / 2.0;
                let sweep = (a[4] - a[3]).clamp(-3600.0, 3600.0);
                let pts = arc(a[0], a[1], r, r, a[3] * DEG, (a[3] + sweep) * DEG);
                if self.path.is_some() {
                    // im Pfad: der Bogen gehört zur Linie
                    let pts = self.placed(pts);
                    self.points += pts.len();
                    self.path.as_mut().unwrap().extend(pts);
                    if self.points > MAX_POINTS {
                        return Err(fault(line, "many", c));
                    }
                } else if !none(r) {
                    self.add(line, pts, false, m, minus)?;
                }
            }
            "text" => {
                n(3, 3)?;
                let t = self.fill(text);
                if none(a[2]) || t.trim().is_empty() {
                    return Ok(());
                }
                let lines = (self.font)(&t.chars().take(100).collect::<String>(), a[2]);
                let all = lines.iter().flat_map(|l| l.0.iter());
                let (mut x1, mut y1) = (0.0f64, 0.0f64);
                for q in all {
                    x1 = x1.max(q[0]);
                    y1 = y1.max(q[1]);
                }
                for (pts, closed) in lines {
                    let pts = pts.iter().map(|q| [q[0] - x1 / 2.0 + a[0], q[1] - y1 / 2.0 + a[1]]).collect();
                    let pts = self.placed(pts);
                    self.push(line, pts, closed, if m.is_empty() { "engrave" } else { m })?;
                }
            }
            "round" => {
                n(1, 1)?;
                let Some((area, _)) = &mut self.join else { return Err(fault(line, "join", c)) };
                if !none(a[0]) {
                    for poly in area.iter_mut() {
                        for ring in poly.iter_mut() {
                            *ring = round_ring(ring, a[0]);
                        }
                    }
                }
            }
            "to" | "bend" | "curve" => {
                n(match c { "to" => 2, "bend" => 3, _ => 6 }, match c { "to" => 2, "bend" => 3, _ => 6 })?;
                // Verschieben und Drehen im Pfad wirkt auf die einzelnen Punkte
                let placed: Vec<[f64; 2]> = a.chunks(2).filter(|q| q.len() == 2).map(|q| self.place.at(q[0], q[1])).collect();
                let Some(path) = &mut self.path else { return Err(fault(line, "path", c)) };
                let last = path.last().copied();
                let end = *placed.last().unwrap();
                match (c, last) {
                    ("bend", Some(p)) => path.extend(bend(p, end, a[2])),
                    ("curve", Some(p)) => {
                        let (c1, c2) = (placed[0], placed[1]);
                        let long = (p[0] - c1[0]).hypot(p[1] - c1[1]) + (c1[0] - c2[0]).hypot(c1[1] - c2[1]) + (c2[0] - end[0]).hypot(c2[1] - end[1]);
                        let k = ((long / 0.5).ceil() as usize).clamp(8, 200);
                        for i in 1..=k {
                            let t = i as f64 / k as f64;
                            let u = 1.0 - t;
                            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                            path.push([0, 1].map(|j| w[0] * p[j] + w[1] * c1[j] + w[2] * c2[j] + w[3] * end[j]));
                        }
                    }
                    _ => path.push(end),
                }
                self.points += 1;
                if path.len() > MAX_POINTS {
                    return Err(fault(line, "many", c));
                }
            }
            _ => return Err(fault(line, "command", c)),
        }
        Ok(())
    }
    fn placed(&self, pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
        pts.into_iter().map(|q| self.place.at(q[0], q[1])).collect()
    }
    /// Form setzen: in eine offene Fläche (join) oder gleich als Form
    fn add(&mut self, line: usize, pts: Vec<[f64; 2]>, closed: bool, m: &'static str, minus: bool) -> Result<(), Fault> {
        if self.path.is_some() {
            return Err(fault(line, "path", ""));
        }
        let pts = self.placed(pts);
        self.put(line, pts, closed, m, minus)
    }
    /// wie add, aber die Punkte sind schon an ihrem Platz
    fn put(&mut self, line: usize, pts: Vec<[f64; 2]>, closed: bool, m: &'static str, minus: bool) -> Result<(), Fault> {
        let pts = clean(&pts, closed);
        if pts.len() < if closed { 3 } else { 2 } {
            return Ok(());
        }
        if self.join.is_some() {
            if !closed {
                return Err(fault(line, "join", ""));
            }
            return self.area(line, vec![vec![pts]], minus);
        }
        if minus {
            return Err(fault(line, "join", "minus"));
        }
        let mode = if m.is_empty() { self.mode } else { m };
        let mode = match (mode, closed) {
            ("", true) => "outside",
            ("", false) => "on-line",
            // offen geht nur auf der Linie
            ("outside" | "inside", false) => "on-line",
            (m, _) => m,
        };
        self.push(line, pts, closed, mode)
    }
    fn area(&mut self, line: usize, m: Multi, minus: bool) -> Result<(), Fault> {
        self.size(line, m.iter().flatten().flatten())?;
        let Some((area, n)) = &mut self.join else { return Err(fault(line, "join", "")) };
        *n += 1;
        if *n > MAX_JOIN {
            return Err(fault(line, "many", "join"));
        }
        if area.is_empty() && !minus {
            *area = m;
            // allein: gleich einmal durchrechnen, damit die Form sauber ist
            if let Ok(r) = polyclip::run(Op::Union, &[std::mem::take(area)]) {
                *area = r;
            }
            return Ok(());
        }
        if area.is_empty() {
            return Ok(());
        }
        let op = if minus { Op::Difference } else { Op::Union };
        // Liegen viele Kanten fast genau aufeinander, findet die Rechnung manchmal keinen Umriss. Deshalb kommen alle Punkte
        // auf ein feines Raster (0,0001 mm); hilft das nicht, wird das Teil um höchstens 0,004 mm verschoben noch einmal versucht
        for k in 0..12 {
            let (s, c) = (k as f64 * 2.4).sin_cos();
            let d = [c, s].map(|v| v * k as f64 * 3.5e-4);
            let grid = |m: &Multi, d: [f64; 2], g: f64| -> Multi {
                let at = |v: f64| (v / g).round() * g;
                m.iter()
                    .map(|p| p.iter().map(|r| clean(&r.iter().map(|q| [at(q[0] + d[0]), at(q[1] + d[1])]).collect::<Vec<_>>(), true)).filter(|r| r.len() > 2).collect::<Vec<_>>())
                    .filter(|p| !p.is_empty())
                    .collect()
            };
            let g = if k < 6 { 1e-4 } else { 7e-4 };
            if let Ok(r) = polyclip::run(op, &[grid(area, [0.0; 2], g), grid(&m, d, g)]) {
                *area = r;
                return Ok(());
            }
        }
        Err(fault(line, "math", "join"))
    }
    fn size<'b>(&mut self, line: usize, pts: impl Iterator<Item = &'b [f64; 2]>) -> Result<(), Fault> {
        for p in pts {
            self.points += 1;
            if !(p[0].abs() < MAX_MM && p[1].abs() < MAX_MM) {
                return Err(fault(line, "size", ""));
            }
        }
        if self.points > MAX_POINTS {
            return Err(fault(line, "many", ""));
        }
        Ok(())
    }
    fn push(&mut self, line: usize, pts: Vec<[f64; 2]>, closed: bool, mode: &'static str) -> Result<(), Fault> {
        let pts = clean(&pts, closed);
        if pts.len() < if closed { 3 } else { 2 } {
            return Ok(());
        }
        self.size(line, pts.iter())?;
        if self.out.shapes.len() >= MAX_SHAPES {
            return Err(fault(line, "many", ""));
        }
        self.out.shapes.push(Shape { pts, closed, mode });
        Ok(())
    }
}

/// Bogen mit Radius von p nach q: r > 0 nach links gekrümmt (gegen den Uhrzeigersinn), r < 0 nach rechts; ist der Radius
/// zu klein, wird es ein Halbkreis
fn bend(p: [f64; 2], q: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let d = dx.hypot(dy);
    if d < 1e-9 || r.abs() < 1e-9 {
        return vec![q];
    }
    let rr = r.abs().max(d / 2.0);
    let h = (rr * rr - d * d / 4.0).max(0.0).sqrt() * r.signum();
    let c = [(p[0] + q[0]) / 2.0 - dy / d * h, (p[1] + q[1]) / 2.0 + dx / d * h];
    let a0 = (p[1] - c[1]).atan2(p[0] - c[0]);
    let sweep = 2.0 * (d / 2.0 / rr).min(1.0).asin() * r.signum();
    let mut v = arc(c[0], c[1], rr, rr, a0, a0 + sweep);
    v.remove(0);
    if let Some(l) = v.last_mut() {
        *l = q;
    }
    v
}

/// Vorlage ausführen. `given`: Reglerwerte (Name → Wert), fehlende nehmen die Vorgabe. Bei einem Fehler steht in `fault`,
/// was und wo; die bis dahin gelesenen Regler bleiben, damit das Fenster nicht zusammenfällt.
pub fn run(src: &str, given: &HashMap<String, f64>, font: &dyn Fn(&str, f64) -> Vec<(Vec<[f64; 2]>, bool)>) -> Out {
    let bad = |f: Fault| Out { fault: Some(f), ..Out::default() };
    if src.len() > MAX_TEXT || src.lines().count() > MAX_LINES {
        return bad(fault(1, "long", ""));
    }
    let mut lines = vec![];
    for (i, l) in src.lines().enumerate() {
        let t = no_comment(l).trim();
        if t.chars().count() > MAX_LINE {
            return bad(fault(i + 1, "long", ""));
        }
        if !t.is_empty() {
            lines.push((i + 1, t));
        }
    }
    let stmts = match (Reader { lines, i: 0 }).block(0, true) {
        Ok((s, _)) => s,
        Err(f) => return bad(f),
    };
    let mut r = Run {
        vars: HashMap::new(),
        given,
        out: Out::default(),
        steps: 0,
        points: 0,
        place: Place { a: 1.0, b: 0.0, dx: 0.0, dy: 0.0 },
        mode: "",
        path: None,
        join: None,
        font,
    };
    if let Err(f) = r.list(&stmts) {
        r.out.fault = Some(f);
        r.out.shapes.clear();
    }
    r.out
}

/// Umriss-Rechteck aller Formen: (links, unten, rechts, oben)
pub fn bounds(shapes: &[Shape]) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in shapes.iter().flat_map(|s| &s.pts) {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    (b[0] <= b[2]).then_some(b)
}

/// Die eingebauten Teile: (Kennung, Vorlage)
pub const PARTS: [(&str, &str); 24] = [
    ("boltcircle", include_str!("parts/boltcircle.txt")),
    ("mounts", include_str!("parts/mounts.txt")),
    ("corners", include_str!("parts/corners.txt")),
    ("panel", include_str!("parts/panel.txt")),
    ("polyframe", include_str!("parts/polyframe.txt")),
    ("slot", include_str!("parts/slot.txt")),
    ("belt", include_str!("parts/belt.txt")),
    ("wheel", include_str!("parts/wheel.txt")),
    ("clamp", include_str!("parts/clamp.txt")),
    ("clamp2", include_str!("parts/clamp2.txt")),
    ("tongue", include_str!("parts/tongue.txt")),
    ("dome", include_str!("parts/dome.txt")),
    ("archwindow", include_str!("parts/archwindow.txt")),
    ("scurve", include_str!("parts/scurve.txt")),
    ("spiral", include_str!("parts/spiral.txt")),
    ("board", include_str!("parts/board.txt")),
    ("ratchet", include_str!("parts/ratchet.txt")),
    ("camclamp", include_str!("parts/camclamp.txt")),
    ("bowtie", include_str!("parts/bowtie.txt")),
    ("track", include_str!("parts/track.txt")),
    ("maze", include_str!("parts/maze.txt")),
    ("spiro", include_str!("parts/spiro.txt")),
    ("clockgear", include_str!("parts/clockgear.txt")),
    ("escapement", include_str!("parts/escapement.txt")),
];

/// Text der Schrift auf der Einzellinie
pub fn line_font(text: &str, height: f64) -> Vec<(Vec<[f64; 2]>, bool)> {
    let t = crate::singleline::trace(&crate::singleline::TextParams {
        text: text.to_string(),
        height_mm: height,
        width_mm: 0.0,
        italic: false,
        align: "left".into(),
        line_spacing: 170.0,
        letter_spacing: 0.0,
    });
    t.loops.into_iter().zip(t.closed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(src: &str) -> Out {
        run(src, &HashMap::new(), &line_font)
    }
    fn with(src: &str, v: &[(&str, f64)]) -> Out {
        run(src, &v.iter().map(|(k, x)| (k.to_string(), *x)).collect(), &line_font)
    }
    fn part(id: &str) -> &'static str {
        PARTS.iter().find(|p| p.0 == id).unwrap().1
    }
    fn area(s: &Shape) -> f64 {
        polyoffset::polygon_area(&s.pts).abs()
    }
    /// kreuzt sich die Linie selbst?
    fn crosses(p: &[[f64; 2]], closed: bool) -> bool {
        let n = p.len();
        let m = if closed { n } else { n - 1 };
        let o = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        for i in 0..m {
            for j in i + 2..m {
                if closed && i == 0 && j == m - 1 {
                    continue;
                }
                let (a, b, c, d) = (p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]);
                if o(a, b, c) * o(a, b, d) < -1e-12 && o(c, d, a) * o(c, d, b) < -1e-12 {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn all_parts_can_be_cut() {
        for (id, src) in PARTS {
            let base = go(src);
            assert!(base.fault.is_none(), "{id}: {:?}", base.fault);
            assert!(!base.shapes.is_empty() && base.title == format!("@tpl.part.{id}"), "{id}");
            // Vorgabe und jeder Regler einmal ganz klein und ganz groß: nie ein Fehler
            for s in &base.sliders {
                for v in [s.min, s.max] {
                    let o = with(src, &[(&s.name, v)]);
                    assert!(o.fault.is_none(), "{id} {}={v}: {:?}", s.name, o.fault);
                }
            }
            for s in &base.shapes {
                // an engraved pattern may cross itself (spirograph): nothing is offset there
                assert!(s.mode == "engrave" || !crosses(&s.pts, s.closed), "{id}: a line crosses itself");
                assert!(s.closed || s.mode == "on-line", "{id}: open line");
                assert!(!s.closed || area(s) > 1.0, "{id}: tiny leftover");
            }
            // die Vorgabe warnt nicht vor zu dünnen Stellen (Hinweise zum Nacharbeiten sind erlaubt)
            for w in &base.warnings {
                let key = w.split('|').next().unwrap_or("");
                let hint = ["@tpl.warn.clamp", "@tpl.warn.fit", "@tpl.warn.clockfit", "@tpl.warn.gearinfo", "@tpl.warn.pendinfo", "@tpl.warn.mountinfo"];
                assert!(hint.contains(&key), "{id}: {w}");
            }
        }
    }

    /// von Hand: 6 Löcher auf Ø 80, das erste bei 0°, das zweite bei 60°
    #[test]
    fn bolt_circle_positions() {
        let o = go(part("boltcircle"));
        let mid = |s: &Shape| {
            let b = bounds(std::slice::from_ref(s)).unwrap();
            [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
        };
        assert_eq!(o.shapes.len(), 8); // Mittelloch, 6 Löcher, Scheibe
        let m = mid(&o.shapes[2]);
        assert!((m[0] - 20.0).abs() < 1e-9 && (m[1] - 34.6410161514).abs() < 1e-9, "{m:?}");
        assert_eq!(o.shapes[7].mode, "outside");
        assert!((bounds(&o.shapes[7..]).unwrap()[2] - 52.0).abs() < 1e-9);
        assert!(o.shapes[..7].iter().all(|s| s.mode == "inside"));
    }

    /// fertige Lochbilder: jede Auswahl geht ohne Warnung, die Lochabstände stehen so in den Zeichnungen der Hersteller
    #[test]
    fn mounts_match_the_drawings() {
        let src = part("mounts");
        let mids = |o: &Out, d: f64| -> Vec<[f64; 2]> {
            let all = o.shapes.iter().filter(|s| s.mode == "inside").filter_map(|s| bounds(std::slice::from_ref(s)));
            all.filter(|b| (b[2] - b[0] - d).abs() < 0.05).map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]).collect()
        };
        // Nummer, Lochabstand x und y, Loch, Mittelöffnung, Zahl der Umrisse mit Platte und Geräte-Umriss
        let want = [
            (1, 26.0, 26.0, 3.4, 22.5), (2, 31.0, 31.0, 3.4, 22.5), (3, 47.14, 47.14, 5.0, 38.6), (4, 69.6, 69.6, 6.5, 73.5),
            (5, 58.0, 49.0, 2.7, 0.0), (6, 58.0, 23.0, 2.7, 0.0), (8, 40.64, 15.24, 1.8, 0.0), (9, 32.0, 32.0, 4.5, 38.0),
            (10, 50.0, 50.0, 4.5, 57.0), (11, 71.5, 71.5, 4.5, 76.0), (12, 82.5, 82.5, 4.5, 88.0), (13, 105.0, 105.0, 4.5, 115.0),
            (14, 124.5, 124.5, 4.5, 135.0), (15, 75.0, 75.0, 4.5, 0.0), (16, 100.0, 100.0, 4.5, 0.0), (17, 200.0, 100.0, 4.5, 0.0),
            (18, 200.0, 200.0, 6.6, 0.0),
        ];
        assert_eq!(go(src).sliders[0].options.len(), 18);
        for (dev, sx, sy, hole, mid) in want {
            let o = with(src, &[("dev", dev as f64)]);
            assert!(o.warnings.len() == 1 && o.warnings[0] == format!("@tpl.warn.mountinfo|a={}|b={}", calc::field_text(sx), calc::field_text(sy)), "{dev}: {:?}", o.warnings);
            let m = mids(&o, hole);
            assert_eq!(m.len(), 4, "{dev}");
            assert!((m[1][0] - m[0][0] - sx).abs() < 1e-6 && (m[2][1] - m[0][1] - sy).abs() < 1e-6, "{dev}: {m:?}");
            assert_eq!(o.shapes.len(), 4 + usize::from(mid > 0.0), "{dev}");
            assert!(mid == 0.0 || mids(&o, mid).len() == 1, "{dev}");
        }
        // Raspberry Pi 4: jedes Loch 3,5 mm von der linken Kante, oben und unten (Zeichnung)
        let o = with(src, &[("dev", 5.0), ("mark", 1.0), ("rim", 5.0)]);
        let m = mids(&o, 2.7);
        assert!((m[0][0] + 42.5 - 3.5).abs() < 1e-6 && (m[0][1] + 28.0 - 3.5).abs() < 1e-6);
        assert_eq!(bounds(&o.shapes), Some([-47.5, -33.0, 47.5, 33.0]));
        // Arduino Uno: vier Löcher, gemessen von der Ecke links unten
        let o = with(src, &[("dev", 7.0)]);
        assert_eq!(o.warnings, ["@tpl.warn.mounttop"]);
        for (m, w) in mids(&o, 3.2).iter().zip([[13.97, 2.54], [66.04, 7.62], [15.24, 50.8], [66.04, 35.56]]) {
            assert!((m[0] + 34.29 - w[0]).abs() < 1e-6 && (m[1] + 26.67 - w[1]).abs() < 1e-6, "{m:?}");
        }
        // Langlöcher zum Riemenspannen: 10 mm länger, gleiche Mitte; zu viel Weg warnt
        let o = with(src, &[("way", 10.0)]);
        assert_eq!(mids(&o, 13.4).len(), 4);
        let m = mids(&o, 32.5);
        assert!(m.len() == 1 && m[0][0].abs() < 1e-6 && m[0][1].abs() < 1e-6, "{m:?}");
        assert!(with(src, &[("way", 40.0)]).warnings.len() > 1);
    }

    #[test]
    fn choice_lists() {
        let src = "choice k = 2, \"Art|rund|eckig\"\nif k = 1\n circle 0,0,10\nelse\n rect 0,0,10,10\nend";
        let o = go(src);
        assert_eq!((o.sliders[0].label.as_str(), o.sliders[0].options.len(), o.shapes[0].pts.len()), ("Art", 2, 4));
        assert!(with(src, &[("k", 1.0)]).shapes[0].pts.len() > 10);
        assert_eq!(with(src, &[("k", 99.0)]).sliders[0].value, 2.0);
        for bad in ["choice k = 1, \"Art\"", "choice k = 1, \"Art|a||b\"", "choice k = 1, 2, \"Art|a\"", "choice k = 1"] {
            assert_eq!(go(bad).fault.unwrap().code, "args", "{bad}");
        }
    }

    /// von Hand: Kreise Ø 50 und Ø 30, Abstand 90 → cos a = 10/90, Berührpunkt oben am großen Kreis (2,7778 | 24,8452)
    #[test]
    fn belt_touches_both_circles() {
        let o = go(part("belt"));
        let p = o.shapes[0].pts[0];
        assert!((p[0] - 2.777777).abs() < 1e-4 && (p[1] - 24.845199).abs() < 1e-4, "{p:?}");
        let b = bounds(&o.shapes).unwrap();
        assert!((b[0] + 25.0).abs() < 0.02 && (b[2] - 105.0).abs() < 0.02, "{b:?}");
    }

    /// Speichenrad: ein Umriss, sechs Felder, eine Bohrung
    #[test]
    fn wheel_is_one_piece() {
        let o = go(part("wheel"));
        let n = |m: &str| o.shapes.iter().filter(|s| s.mode == m).count();
        assert_eq!((n("outside"), n("inside")), (1, 7));
    }

    /// Geneigte Speichen, von Hand: Nabe Ø 40, Speiche 10 breit, 100 % → Mitte 15 mm neben der Achse. Die senkrechte Speiche
    /// deckt bei y = 40 also x = 10 … 20 statt -5 … 5 (Minus: spiegelbildlich)
    #[test]
    fn leaning_spokes() {
        let hit = |o: &Out, x: f64, y: f64| {
            // Material: im Umriss, in keinem Feld
            let within = |p: &[[f64; 2]]| {
                (0..p.len()).fold(false, |c, i| {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    c ^ ((a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0])
                })
            };
            o.shapes.iter().filter(|s| within(&s.pts)).count() == 1
        };
        for (lean, side) in [(0.0, 0.0), (100.0, 15.0), (-100.0, -15.0)] {
            let o = with(part("wheel"), &[("lean", lean), ("r", 0.0)]);
            for x in [-25.0, -15.0, 0.0, 15.0, 25.0] {
                assert_eq!(hit(&o, x, 40.0), x == side, "lean {lean}, x {x}");
            }
        }
        // bleibt ein Stück, gleich groß, und keine Speiche ragt aus dem Kranz – auch breit, mit schmalem Kranz
        for v in [[67.0, 10.0, 12.0], [100.0, 10.0, 12.0], [-100.0, 2.0, 2.0], [60.0, 30.0, 2.0]] {
            let o = with(part("wheel"), &[("lean", v[0]), ("s", v[1]), ("rim", v[2])]);
            let outer: Vec<_> = o.shapes.iter().filter(|s| s.mode == "outside").cloned().collect();
            let b = bounds(&outer).unwrap();
            assert!(outer.len() == 1 && (b[2] - 75.0).abs() < 0.02 && (b[3] - 75.0).abs() < 0.02, "{v:?} {b:?}");
            assert_eq!(o.shapes.iter().filter(|s| s.mode == "inside").count(), 7, "{v:?}");
            assert!(o.shapes.iter().all(|s| !crosses(&s.pts, s.closed) && area(s) > 1.0), "{v:?}");
        }
    }

    /// Speichen mit breitem Ende, von Hand: 10 mm an der Nabe, 40 mm am Kranz; die senkrechte Speiche endet bei x = ±20
    #[test]
    fn flared_spokes() {
        let o = with(part("wheel"), &[("s2", 40.0), ("r", 0.0)]);
        let n = |m: &str| o.shapes.iter().filter(|s| s.mode == m).count();
        assert_eq!((n("outside"), n("inside")), (1, 7));
        // Feld rechts von der senkrechten Speiche: an der Nabe ab x = 5 (dort y = 19,36), am Kranz (Ø 126) kurz vor x = 20
        let field = o.shapes.iter().find(|s| s.mode == "inside" && s.pts.iter().all(|p| p[0] > 4.0 && p[1] > 0.0)).unwrap();
        let low = field.pts.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
        let top = field.pts.iter().copied().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
        assert!((low - 5.0).abs() < 0.05 && top[0] > 17.5 && top[0] < 20.0, "{low} {top:?}");
        // breiter als der Platz: die Speichen treffen sich, mehr nicht
        for v in [[120.0, 6.0, 0.0], [120.0, 2.0, 0.0], [60.0, 5.0, 100.0], [4.0, 6.0, -50.0]] {
            let o = with(part("wheel"), &[("s2", v[0]), ("n", v[1]), ("lean", v[2])]);
            let b = bounds(&o.shapes).unwrap();
            assert!((b[2] - 75.0).abs() < 0.02 && (b[0] + 75.0).abs() < 0.02, "{v:?} {b:?}");
            assert!(o.shapes.iter().all(|s| !crosses(&s.pts, s.closed)), "{v:?}");
        }
    }

    /// Langloch, von Hand: Weg 40, Breite 6 → 46 × 6 mm; gebogen: Radius 50, Weg 50 · π / 2 = ein Viertelkreis
    #[test]
    fn slots() {
        let o = go(part("slot"));
        let b = bounds(&o.shapes).unwrap();
        assert!(o.shapes.len() == 1 && (b[2] - 23.0).abs() < 0.01 && (b[3] - 3.0).abs() < 0.01, "{b:?}");
        let o = with(part("slot"), &[("n", 3.0)]);
        let b = bounds(&o.shapes).unwrap();
        assert!(o.shapes.len() == 3 && (b[1] + 23.0).abs() < 0.01 && (b[3] - 23.0).abs() < 0.01, "{b:?}");
        let o = with(part("slot"), &[("curved", 1.0), ("way", 50.0 * std::f64::consts::FRAC_PI_2)]);
        let s = &o.shapes[0];
        // Fläche: Viertelring (53² - 47²) · π / 4 + zwei halbe Kappen 3² · π
        let want = std::f64::consts::PI * ((53.0f64.powi(2) - 47.0f64.powi(2)) / 4.0 + 9.0);
        assert!(s.closed && s.mode == "inside" && (area(s) - want).abs() < want * 0.002, "{} {want}", area(s));
        assert!(s.pts.iter().all(|p| (p[0].hypot(p[1]) - 50.0).abs() < 3.01) && !crosses(&s.pts, true));
        assert!((bounds(&o.shapes).unwrap()[3] - 53.0).abs() < 0.02 && o.warnings.is_empty());
        // zu lang für den Kreis: gewarnt, und die Schlitze laufen nicht ineinander
        let o = with(part("slot"), &[("curved", 1.0), ("n", 4.0), ("way", 900.0)]);
        assert!(o.warnings == ["@tpl.warn.slot"] && o.shapes.len() == 4 && o.shapes.iter().all(|s| !crosses(&s.pts, true)));
        let right = o.shapes[0].pts.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        let left = o.shapes[3].pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!(right < 50.0 && left < 50.0, "{right} {left}");
    }

    /// Doppel-Rohrschelle, von Hand: Rohr 32 und 20, Steg 18 → Mitten 44 auseinander; links -16 - 8 - 18, rechts 44 + 10 + 8 + 18
    #[test]
    fn double_clamp() {
        let o = go(part("clamp2"));
        assert_eq!(o.shapes.len(), 2);
        let b = bounds(&o.shapes[..1]).unwrap();
        assert!((b[0] + 42.0).abs() < 0.02 && (b[2] - 80.0).abs() < 0.02 && (b[1] - 1.0).abs() < 0.02 && (b[3] - 24.0).abs() < 0.02, "{b:?}");
        assert!((area(&o.shapes[0]) - area(&o.shapes[1])).abs() < 0.01);
        // beide Rohre bleiben frei
        for (x, r) in [(0.0, 16.0), (44.0, 10.0)] {
            assert!(o.shapes[0].pts.iter().all(|p| (p[0] - x).hypot(p[1]) > r - 0.05), "pipe at {x}");
        }
    }

    /// Vieleck-Rahmen, von Hand: Sechseck, Lochkreis 140, Rand 7 → Kante unten bei -70 · cos 30° - 7; Öffnung 14 weiter innen
    #[test]
    fn polygon_frame() {
        let o = go(part("polyframe"));
        assert_eq!(o.shapes.iter().map(|s| s.mode).collect::<Vec<_>>(), [["inside"; 7].as_slice(), &["outside"]].concat());
        let (hole, open, out) = (bounds(&o.shapes[..1]).unwrap(), bounds(&o.shapes[6..7]).unwrap(), bounds(&o.shapes[7..]).unwrap());
        assert!((out[1] + 67.6218).abs() < 0.02 && (out[2] - 77.0).abs() < 0.02, "{out:?}");
        assert!((open[1] + 53.6218).abs() < 0.001 && (hole[2] + hole[0] - 70.0).abs() < 0.01 && (hole[1] + hole[3] + 121.2436).abs() < 0.01, "{open:?} {hole:?}");
        assert_eq!(with(part("polyframe"), &[("f", 0.0)]).shapes.len(), 7);
        let o = with(part("polyframe"), &[("n", 3.0), ("f", 200.0)]);
        assert!(o.shapes.len() == 4 && o.warnings == ["@tpl.warn.frame"]);
    }

    /// Bogenfenster: ein Stück; 3 × 3 Felder unten, 4 im Bogen
    #[test]
    fn arch_window_is_one_piece() {
        let o = go(part("archwindow"));
        let n = |m: &str| o.shapes.iter().filter(|s| s.mode == m).count();
        assert_eq!((n("outside"), n("inside")), (1, 13));
        let b = bounds(&o.shapes).unwrap();
        assert!((b[2] - b[0] - 120.0).abs() < 0.05 && (b[3] - b[1] - 180.0).abs() < 0.05, "{b:?}");
    }

    /// Rohrschelle: zwei gleiche Hälften, keine ragt über die Mittellinie (Spalt 2 mm → je 1 mm weg)
    #[test]
    fn clamp_halves() {
        let o = go(part("clamp"));
        assert_eq!(o.shapes.len(), 2);
        assert!((area(&o.shapes[0]) - area(&o.shapes[1])).abs() < 0.01);
        let b = bounds(&o.shapes[..1]).unwrap();
        assert!((b[1] - 1.0).abs() < 0.02 && (b[3] - 24.0).abs() < 0.02 && (b[2] - 42.0).abs() < 0.02, "{b:?}");
    }

    #[test]
    fn the_language() {
        let o = go("title \"Test\"\nslider a = 10, 1, 20, 1, \"Breite\"\nswitch b = 1\n# nichts\nrect 0, 0, a, a / 2 # Rest\nif b\n inside circle 0,0,2\nelse\n line 0,0,1,1\nend");
        assert!(o.fault.is_none(), "{:?}", o.fault);
        assert_eq!((o.title.as_str(), o.sliders.len(), o.shapes.len()), ("Test", 2, 2));
        assert_eq!((o.sliders[0].label.as_str(), o.sliders[1].label.as_str()), ("Breite", "b"));
        assert_eq!(o.shapes[0].pts, vec![[-5.0, -2.5], [5.0, -2.5], [5.0, 2.5], [-5.0, 2.5]]);
        let o = with("slider a = 10, 1, 20, 1\nrect 0,0,a,a", &[("a", 500.0), ("fremd", 3.0)]);
        assert_eq!(o.sliders[0].value, 20.0); // in den Grenzen
        // verschieben und drehen: erst 10 nach rechts, dann 90° → der Punkt (5|0) liegt bei (10|5)
        let o = go("group\nmove 10, 0\nturn 90\nline 0,0,5,0\nend\nline 0,0,5,0");
        let p = o.shapes[0].pts[1];
        assert!((p[0] - 10.0).abs() < 1e-9 && (p[1] - 5.0).abs() < 1e-9);
        assert_eq!(o.shapes[1].pts[1], [5.0, 0.0]);
        // Fläche: 10 × 10 mit Loch 4 × 4 → außen und innen
        let o = go("join\nrect 0,0,10,10\nminus rect 0,0,4,4\nend");
        assert_eq!(o.shapes.iter().map(|s| s.mode).collect::<Vec<_>>(), vec!["outside", "inside"]);
        assert!((area(&o.shapes[0]) - 100.0).abs() < 1e-6 && (area(&o.shapes[1]) - 16.0).abs() < 1e-6);
        // runde Ecken: 10 × 10 mit Radius 2 → 100 − (4 − π)·4 = 96,566
        let o = go("join\nrect 0,0,10,10\nround 2\nend");
        assert!((area(&o.shapes[0]) - 96.566).abs() < 0.15, "{}", area(&o.shapes[0]));
        // Halbkreis im Pfad, Text, Art
        let o = go("engrave\nopen path\nto 0,0\nbend 10, 0, 5\nend\ntext 0,0,10,\"A{n}\"\nn = 1");
        assert!(o.shapes[0].mode == "engrave" && !o.shapes[0].closed && o.shapes.len() > 1);
        let low = o.shapes[0].pts.iter().map(|p| p[1]).fold(0.0, f64::min);
        assert!((low + 5.0).abs() < 0.02, "{low}");
    }

    #[test]
    fn says_where_the_mistake_is() {
        for (src, line, code) in [
            ("rect 0,0,1", 1, "args"),
            ("\n\nkreis 0,0,1", 3, "command"),
            ("rect 0,0,breite,1", 1, "unknown"),
            ("rect 0,0,1/0,1", 1, "math"),
            ("rect 0,0,(1,1", 1, "syntax"),
            ("for i = 1 to 3\nrect 0,0,1,1", 1, "end"),
            ("end", 1, "end"),
            ("if 1\nelse\nelse\nend", 1, "end"),
            ("circle = 3", 1, "name"),
            ("sin = 3", 1, "name"),
            ("minus rect 0,0,1,1", 1, "join"),
            ("round 2", 1, "join"),
            ("to 1,2", 1, "path"),
            ("path\nrect 0,0,1,1\nend", 2, "path"),
            ("text 0,0,10,\"offen", 1, "syntax"),
            ("slider a = 1, 2, 3, 1\nslider a = 1, 2, 3, 1", 2, "sliders"),
            ("circle 0,0,1e9", 1, "syntax"),
            ("circle 0,0,10^9", 1, "size"),
        ] {
            let f = go(src).fault.unwrap_or_else(|| panic!("{src}: no mistake found"));
            assert_eq!((f.line, f.code), (line, code), "{src}: {f:?}");
        }
    }

    /// fremde Vorlagen können das Programm nicht aufhalten
    #[test]
    fn never_runs_forever() {
        for (src, code) in [
            ("for i = 1 to 1000000000\nx = i\nend".to_string(), "steps"),
            ("for i = 1 to 40000\nfor j = 1 to 40000\nend\nend".to_string(), "steps"),
            ("for i = 1 to 3 step 0\nend".to_string(), "math"),
            ("for i = 1 to 5000\ncircle i,0,1\nend".to_string(), "many"),
            ("for i = 1 to 2000\ncircle 0,0,9000\nend".to_string(), "many"),
            ("join\nfor i = 1 to 5000\ncircle i*3,0,2\nend\nend".to_string(), "many"),
            ("if 1\n".repeat(300), "many"),
            ("x = 1\n".repeat(2000), "long"),
            (format!("x = {}1", "(".repeat(390)), "syntax"),
        ] {
            let f = go(&src).fault.unwrap_or_else(|| panic!("{}: ran through", &src[..20.min(src.len())]));
            assert_eq!(f.code, code, "{}", &src[..20.min(src.len())]);
        }
        // beliebiger Müll: Fehler, aber kein Absturz
        for s in ["\"", "=", "= =", "slider", "slider =", "for", "for i =", "path", "join", "minus", "open", "inside minus", "äöü 1", "text \"\"", "\u{0}", "for i = 1 to 2 step"] {
            let _ = go(s);
        }
    }

    /// by hand: tip at (40 | 0); the front face leans back 10° and ends on the root circle (r 34), behind the tip
    #[test]
    fn ratchet_teeth_hook_forward() {
        let o = go(part("ratchet"));
        let (t, f) = (o.shapes[0].pts[0], o.shapes[0].pts[1]);
        assert!((t[0] - 40.0).abs() < 1e-9 && t[1].abs() < 1e-9, "{t:?}");
        let k = 40.0 * 10f64.to_radians().cos() - (34f64.powi(2) - (40.0 * 10f64.to_radians().sin()).powi(2)).sqrt();
        assert!((k - 6.1089).abs() < 1e-3);
        assert!((f[0].hypot(f[1]) - 34.0).abs() < 1e-9 && f[1] < -1.0, "{f:?}");
        // the pawl lies 4 mm beside the tips
        assert!((bounds(&o.shapes[2..3]).unwrap()[0] - 44.0).abs() < 0.01);
    }

    /// a perfect maze: n cells joined by n - 1 passages, nothing twice: area = n·c² + (n-1)·c·wall
    #[test]
    fn maze_is_a_tree() {
        for (nx, ny, seed) in [(8.0, 8.0, 1.0), (5.0, 3.0, 7.0), (16.0, 12.0, 999.0)] {
            let o = with(part("maze"), &[("nx", nx), ("ny", ny), ("seed", seed)]);
            let ch: Vec<&Shape> = o.shapes.iter().filter(|s| s.mode == "inside").collect();
            assert_eq!(ch.len(), 1, "{nx}x{ny}");
            let n = nx * ny;
            assert!((area(ch[0]) - (n * 196.0 + (n - 1.0) * 14.0 * 6.0)).abs() < 0.01, "{nx}x{ny}: {}", area(ch[0]));
        }
    }

    /// every edge of the pocket lies exactly the play away from the key (no rounding): 60 x 30, waist 12, play 0.5
    #[test]
    fn bowtie_pocket_is_the_key_plus_play() {
        let o = with(part("bowtie"), &[("r", 0.0), ("p", 0.5)]);
        let (key, hole) = (&o.shapes[0], &o.shapes[1]);
        assert_eq!((key.mode, hole.mode), ("outside", "inside"));
        let b = bounds(std::slice::from_ref(hole)).unwrap();
        assert!((b[2] - b[0] - 61.0).abs() < 1e-6);
        let mid = (b[1] + b[3]) / 2.0;
        // the waist of the pocket, measured across from the slanted side of the key
        let w = hole.pts.iter().filter(|p| p[0].abs() < 1e-6 && p[1] < mid).map(|p| p[1] - mid).fold(f64::NAN, f64::min);
        let (a, c) = ([-30.0, -15.0], [0.0, -6.0]);
        let d = ((c[0] - a[0]) * (a[1] - w) - (a[0] - 0.0) * (c[1] - a[1])).abs() / (c[0] - a[0]).hypot(c[1] - a[1]);
        assert!((d - 0.5).abs() < 1e-6, "{d}");
    }

    /// by hand: peg 7 + 11.5 beyond the end; socket of the same size at the start; two grooves 25 apart
    #[test]
    fn track_has_peg_and_socket() {
        let o = go(part("track"));
        let b = bounds(&o.shapes[..1]).unwrap();
        assert!((b[0]).abs() < 1e-6 && (b[2] - 162.5).abs() < 0.01 && (b[3] - b[1] - 40.0).abs() < 1e-6, "{b:?}");
        // the socket: no outline point inside the piece further in than 7 + 5.75 + 6.25
        let deep = o.shapes[0].pts.iter().filter(|p| p[0] < 50.0 && p[1].abs() < 6.0).map(|p| p[0]).fold(0.0, f64::max);
        assert!((deep - 19.0).abs() < 0.01, "{deep}");
        let lines: Vec<&Shape> = o.shapes.iter().filter(|s| !s.closed).collect();
        assert_eq!(lines.len(), 2);
        assert!((lines[0].pts[0][1] + 12.5).abs() < 1e-9 && (lines[1].pts[0][1] - 12.5).abs() < 1e-9);
    }

    /// cycloidal wheel 48 teeth, module 3, pin 4: pitch circle 72, tips at most 76.2; a gap of 4 + 0.94 mm per tooth
    #[test]
    fn clock_wheel_fits_its_pins() {
        let o = go(part("clockgear"));
        let wheel = &o.shapes[0];
        let r: Vec<f64> = wheel.pts.iter().map(|p| p[0].hypot(p[1])).collect();
        let hi = r.iter().cloned().fold(0.0, f64::max);
        assert!(hi < 76.2 && hi > 75.0, "{hi}");
        assert!((r.iter().cloned().fold(f64::MAX, f64::min) - 69.25).abs() < 1e-3);
        // the tooth meets the pitch circle 2.2412 mm either side of its middle (points of a joined area lie on a 0.0001 mm grid)
        let tau = (3.0 * std::f64::consts::PI * 0.9 - 4.0) / 2.0 / 72.0;
        let n = wheel.pts.len();
        let mut cut = vec![];
        for i in 0..n {
            let (a, b) = (wheel.pts[i], wheel.pts[(i + 1) % n]);
            let (ra, rb) = (a[0].hypot(a[1]) - 72.0, b[0].hypot(b[1]) - 72.0);
            if ra * rb < 0.0 {
                let f = ra / (ra - rb);
                let ang = (a[1] + f * (b[1] - a[1])).atan2(a[0] + f * (b[0] - a[0]));
                if ang.abs() < 0.05 {
                    cut.push(ang);
                }
            }
        }
        cut.sort_by(f64::total_cmp);
        // within 0.01 mm: the corner point on the pitch circle is dropped as nearly in line, the outline cuts it by a hair
        assert!(cut.len() == 2 && (cut[0] + tau).abs() < 1.4e-4 && (cut[1] - tau).abs() < 1.4e-4, "{cut:?} {tau}");
        // the pins of the pinion: 8 on radius 12 around (100.2 | 0)
        let pins: Vec<&Shape> = o.shapes.iter().filter(|s| s.mode == "inside" && (area(s) - 12.5).abs() < 0.3).collect();
        assert_eq!(pins.len(), 8);
        assert!(pins.iter().all(|s| {
            let b = bounds(std::slice::from_ref(*s)).unwrap();
            (((b[0] + b[2]) / 2.0 - 100.2).hypot((b[1] + b[3]) / 2.0) - 12.0).abs() < 1e-6
        }));
        assert!(o.warnings.contains(&"@tpl.warn.gearinfo|a=84|i=6".to_string()), "{:?}", o.warnings);
    }

    /// by hand: 30 teeth, anchor across 7.5 teeth = 90°: pivot 50 / cos 45° = 70.71 above the wheel; pendulum 250 mm ≈ 1 s
    #[test]
    fn escapement_numbers() {
        let o = go(part("escapement"));
        assert!(o.warnings.contains(&"@tpl.warn.pendinfo|a=70.71|t=1|u=30".to_string()), "{:?}", o.warnings);
        // the anchor (drawn higher up) and the wheel don't overlap
        let anchor = o.shapes.iter().find(|s| s.mode == "outside" && bounds(std::slice::from_ref(*s)).unwrap()[1] > 40.0).unwrap();
        assert!(anchor.pts.iter().all(|p| p[0].hypot(p[1]) > 50.0 + 5.0));
    }
}
