//! RELIEF AUS MEHREREN TEILEN – Rechnung und Speichern, ohne Oberfläche (Fenster: reliefmixwin.rs).
//!
//! Eine Grundfläche und darauf Teile in fester Reihenfolge: Bilder und Tiefenkarten, 3D-Modelle (von oben gesehen),
//! gezeichnete Formen und einfache Grundformen. Jedes Teil bekommt zuerst sein eigenes Höhenfeld (relief.rs, 0 = nichts),
//! dann werden alle der Reihe nach auf die Fläche gerechnet:
//!  - `Add`: kommt oben drauf und folgt der Wölbung darunter
//!  - `Max`: verschmilzt, der höhere Punkt gewinnt
//!  - `Cut`: wird eingegraben
//! Außerhalb eines Teils (Höhe 0) ändert es nie etwas. Zum Schluss kommen die Pinselstriche darauf (reliefbrush.rs).
//! Gespeichert wird die Zusammenstellung im Projekt (`KEY`).
use crate::relief::{self, HeightField, ImageReliefOpts, VPt, VectorReliefOpts};
use crate::reliefbrush::{self as rb, Area, Stroke};
use crate::reliefform::{self as rf, Form};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::io::Cursor;
use std::sync::Arc;

/// Feld im Projekt
pub const KEY: &str = "reliefMix";
pub const MAX_PARTS: usize = 24;
/// so lang ist ein Bild höchstens gespeichert (Punkte)
pub const SIDE: usize = 1024;
/// darunter gilt eine Stelle als „hier ist das Teil nicht“ (mm)
const NOTHING: f64 = 1e-3;
const MAX_POINTS: usize = 200_000;
/// Grenzen für Maße (mm)
pub const SIZE: (f64, f64) = (1.0, 5000.0);
pub const HEIGHT: (f64, f64) = (0.05, 200.0);

/// Graubild 0 … 1, Zeile 0 oben; `text` = dasselbe als PNG mit 16 Bit für die Projektdatei
#[derive(Debug)]
pub struct Gray {
    pub px: Vec<f32>,
    pub w: usize,
    pub h: usize,
    pub exact: bool,
    text: String,
}

impl Gray {
    pub fn new(px: Vec<f32>, w: usize, h: usize, exact: bool) -> Option<Arc<Self>> {
        if w < 2 || h < 2 || px.len() != w * h {
            return None;
        }
        let k = SIDE as f64 / w.max(h) as f64;
        let (px, w, h) = if k < 1.0 {
            let to = |v: usize| ((v as f64 * k).round() as usize).max(2);
            (relief::resample_gray(&px, w, h, to(w), to(h)), to(w), to(h))
        } else {
            (px, w, h)
        };
        // auf die Stufen der Datei gerundet: vor und nach dem Speichern dieselbe Fläche
        let lum: Vec<u16> = px.iter().map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16).collect();
        let px = lum.iter().map(|v| *v as f32 / 65535.0).collect();
        let img = image::ImageBuffer::<image::Luma<u16>, _>::from_raw(w as u32, h as u32, lum)?;
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma16(img).write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(Arc::new(Gray { px, w, h, exact, text: base64::engine::general_purpose::STANDARD.encode(out.into_inner()) }))
    }
    fn read(text: &str, exact: bool) -> Option<Arc<Self>> {
        // größer kann ein Bild mit 1024 × 1024 Punkten und 16 Bit nicht sein
        if text.len() > 6 * 1024 * 1024 {
            return None;
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(text).ok()?;
        let mut r = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
        let mut lim = image::Limits::default();
        lim.max_image_width = Some(SIDE as u32);
        lim.max_image_height = Some(SIDE as u32);
        r.limits(lim);
        let img = r.decode().ok()?.into_luma16();
        let (w, h) = (img.width() as usize, img.height() as usize);
        (w >= 2 && h >= 2).then(|| Arc::new(Gray { px: img.as_raw().iter().map(|v| *v as f32 / 65535.0).collect(), w, h, exact, text: text.into() }))
    }
}

#[derive(Clone, Debug)]
pub enum Src {
    Gray(Arc<Gray>),
    /// geschlossene Konturen, auf ein Feld von 1 × 1 gebracht (Y nach oben)
    Loops(Arc<Vec<Vec<VPt>>>),
    Rect,
    Oval,
    Frame,
    /// 3D-Form aus Linien (reliefform.rs)
    Form(Arc<Form>),
}

impl Src {
    /// Konturen in mm; dazu ihre Maße
    pub fn loops(l: &[Vec<VPt>]) -> Option<(Src, [f64; 2])> {
        let all = || l.iter().filter(|q| q.len() >= 3).flatten();
        let f = |k: fn(&VPt) -> f64| all().map(k).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let ((x0, x1), (y0, y1)) = (f(|p| p.x), f(|p| p.y));
        let (w, h) = (x1 - x0, y1 - y0);
        if !(w.is_finite() && h.is_finite() && w > 1e-6 && h > 1e-6) || all().count() > MAX_POINTS {
            return None;
        }
        let r = |v: f64| (v * 1e6).round() / 1e6;
        let unit = l.iter().filter(|q| q.len() >= 3).map(|q| q.iter().map(|p| VPt { x: r((p.x - x0) / w), y: r((p.y - y0) / h) }).collect()).collect();
        Some((Src::Loops(Arc::new(unit)), [w, h]))
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Src::Gray(_) => "gray",
            Src::Loops(_) => "loops",
            Src::Rect => "rect",
            Src::Oval => "oval",
            Src::Frame => "frame",
            Src::Form(_) => "form",
        }
    }
    pub fn is_gray(&self) -> bool {
        matches!(self, Src::Gray(_))
    }
    /// Adresse des Inhalts: Bilder und Konturen ändern sich nie, nur welche es sind
    pub fn at(&self) -> usize {
        match self {
            Src::Gray(g) => Arc::as_ptr(g) as usize,
            Src::Loops(l) => Arc::as_ptr(l) as usize,
            Src::Form(f) => Arc::as_ptr(f) as usize,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Add,
    Max,
    Cut,
}
pub const MODES: [(Mode, &str); 3] = [(Mode::Add, "add"), (Mode::Max, "max"), (Mode::Cut, "cut")];
pub const PROFILES: [&str; 3] = ["round", "slope", "dome"];

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub src: Src,
    pub on: bool,
    pub mode: Mode,
    /// Mitte (mm ab links unten), Maße, Drehung gegen den Uhrzeigersinn (Grad)
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub mirror: bool,
    pub keep: bool,
    /// Höhe des Teils (bei Cut: Tiefe) und bei Max der Sockel darunter
    pub height: f64,
    pub lift: f64,
    pub smooth: f64,
    /// Bild: hell ↔ dunkel, Hintergrund (0 … 0,95), weicher Rand
    pub invert: bool,
    pub cutoff: f64,
    pub fade: f64,
    /// Formen: Kante; Rahmen: Breite der Leiste
    pub profile: String,
    pub edge: f64,
    pub band: f64,
    /// 3D-Form: Querschnitt, Enden, Muster
    pub form: rf::Opts,
}

impl Part {
    pub fn new(name: String, src: Src, w: f64, h: f64) -> Self {
        let (w, h) = (w.clamp(SIZE.0, SIZE.1), h.clamp(SIZE.0, SIZE.1));
        let gray = src.is_gray();
        Part {
            name: clean(&name),
            src,
            on: true,
            mode: Mode::Add,
            x: 0.0,
            y: 0.0,
            w,
            h,
            rot: 0.0,
            mirror: false,
            keep: true,
            height: 3.0,
            lift: 0.0,
            smooth: if gray { 0.3 } else { 0.0 },
            invert: false,
            cutoff: 0.0,
            fade: 0.0,
            profile: "round".into(),
            edge: 1.5,
            band: 8.0,
            form: rf::Opts::default(),
        }
    }
    /// Punkt der Fläche → Lage im Teil (Mitte = 0, vor Drehung und Spiegeln)
    pub fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (s, c) = self.rot.to_radians().sin_cos();
        let (dx, dy) = (x - self.x, y - self.y);
        let (u, v) = (dx * c + dy * s, dy * c - dx * s);
        (if self.mirror { -u } else { u }, v)
    }
    /// umgekehrt: Lage im Teil → Punkt der Fläche
    pub fn world(&self, u: f64, v: f64) -> (f64, f64) {
        let (s, c) = self.rot.to_radians().sin_cos();
        let u = if self.mirror { -u } else { u };
        (self.x + u * c - v * s, self.y + u * s + v * c)
    }
    /// Maß ändern; mit „Seitenverhältnis halten“ geht das andere mit
    pub fn resize(&mut self, wide: bool, v: f64) {
        let old = if wide { self.w } else { self.h };
        let v = v.clamp(SIZE.0, SIZE.1);
        if self.keep {
            // das andere Maß darf seine Grenze nicht verlassen
            let other = if wide { self.h } else { self.w };
            let k = (v / old).clamp(SIZE.0 / other, SIZE.1 / other);
            self.w = r2(self.w * k);
            self.h = r2(self.h * k);
        } else if wide {
            self.w = r2(v);
        } else {
            self.h = r2(v);
        }
    }
    /// Wovon das eigene Höhenfeld abhängt (nicht von Lage, Drehung und Art des Zusammensetzens)
    fn key(&self, cell: f64) -> String {
        format!("{:?}", (self.src.kind(), self.src.at(), [self.w, self.h, self.height, self.smooth, self.cutoff, self.fade, self.edge, self.band, cell], self.invert, &self.profile, &self.form))
    }
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

#[derive(Clone, Debug)]
pub struct Mix {
    pub w: f64,
    pub h: f64,
    /// Material unter der tiefsten Stelle
    pub base: f64,
    pub detail: String,
    pub parts: Vec<Part>,
    /// Pinselstriche, in mm ab links unten; sie bleiben an ihrer Stelle, wenn sich ein Teil ändert
    pub brush: Vec<Arc<Stroke>>,
}

impl Mix {
    /// nichts, was man speichern müsste
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.brush.is_empty()
    }
}

impl Default for Mix {
    fn default() -> Self {
        Mix { w: 150.0, h: 100.0, base: 3.0, detail: "mid".into(), parts: vec![], brush: vec![] }
    }
}

/// Höhenfeld eines Teils (0 = nichts); `x0`/`y0` = linke untere Ecke von der Mitte aus
#[derive(Debug)]
pub struct Field {
    f: HeightField,
    x0: f64,
    y0: f64,
}

/// Felder der Teile, solange sich ihre Werte nicht ändern (Verschieben und Drehen rechnet dann nur noch zusammen)
#[derive(Default)]
pub struct Cache(Vec<(String, Option<Arc<Field>>)>);

/// Ergebnis: Oberkante 0, alles andere darunter
pub struct Done {
    pub field: HeightField,
    pub flat: bool,
}

fn box_loop(w: f64, h: f64) -> Vec<VPt> {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(a, b)| VPt { x: a * w / 2.0, y: b * h / 2.0 }).collect()
}

/// Konturen eines Teils in mm, Mitte = 0
pub fn outline(p: &Part) -> Vec<Vec<VPt>> {
    match &p.src {
        Src::Gray(_) | Src::Rect | Src::Form(_) => vec![box_loop(p.w, p.h)],
        Src::Oval => vec![(0..180).map(|i| (i as f64 * 2.0).to_radians()).map(|a| VPt { x: a.cos() * p.w / 2.0, y: a.sin() * p.h / 2.0 }).collect()],
        Src::Frame => {
            let b = p.band.max(0.1);
            let mut l = vec![box_loop(p.w, p.h)];
            if p.w > 2.0 * b && p.h > 2.0 * b {
                l.push(box_loop(p.w - 2.0 * b, p.h - 2.0 * b));
            }
            l
        }
        Src::Loops(l) => l.iter().map(|q| q.iter().map(|v| VPt { x: (v.x - 0.5) * p.w, y: (v.y - 0.5) * p.h }).collect()).collect(),
    }
}

fn part_field(p: &Part, cell: f64) -> Option<Field> {
    let (mut f, x0, y0) = match &p.src {
        Src::Gray(g) => {
            let (nx, ny) = relief::grid_for(p.w, p.h, p.w.max(p.h) / cell);
            let o = ImageReliefOpts {
                w: p.w,
                h: p.h,
                nx,
                ny,
                depth: p.height,
                invert: p.invert,
                smooth: p.smooth,
                contrast: 1.0,
                gamma: 1.0,
                border: 0.0,
                fade: p.fade,
                fade_to: "bottom".into(),
                sharpen: 0.0,
                steps: 0.0,
                cutoff: p.cutoff,
                exact: g.exact,
            };
            let (f, flat) = relief::gray_to_field(&g.px, g.w, g.h, &o);
            if flat {
                return None;
            }
            (f, -p.w / 2.0, -p.h / 2.0)
        }
        Src::Form(f) => {
            let (mut f, x0, y0) = f.field(&p.form, p.w, p.h, p.height, p.band, cell)?;
            let (dx, dy) = (f.w / (f.nx - 1) as f64, f.h / (f.ny - 1) as f64);
            relief::blur(&mut f.z, f.nx, f.ny, p.smooth / dx, p.smooth / dy);
            (f, x0, y0)
        }
        _ => {
            // ein schmaler Streifen ringsum bleibt 0, damit die Kante genau auf der Kontur endet
            let pad = cell * 1.5;
            let long = (p.w.max(p.h) + 2.0 * pad) / cell;
            let o = VectorReliefOpts { height: p.height, profile: p.profile.clone(), width: p.edge, pad, smooth: p.smooth, long };
            let (f, x0, y0, _) = relief::loops_to_field(&outline(p), &o)?;
            (f, x0, y0)
        }
    };
    let low = f.z.iter().fold(f32::INFINITY, |a, v| a.min(*v));
    f.z.iter_mut().for_each(|v| *v -= low);
    Some(Field { f, x0, y0 })
}

impl Field {
    /// Höhe an einer Stelle des Teils; None = außerhalb
    fn height(&self, u: f64, v: f64) -> Option<f64> {
        let f = &self.f;
        let a = (u - self.x0) / f.w * (f.nx - 1) as f64;
        let b = (v - self.y0) / f.h * (f.ny - 1) as f64;
        if !(a >= 0.0 && b >= 0.0 && a <= (f.nx - 1) as f64 && b <= (f.ny - 1) as f64) {
            return None;
        }
        let (i, j) = ((a as usize).min(f.nx - 2), (b as usize).min(f.ny - 2));
        let (s, t) = (a - i as f64, b - j as f64);
        let z = |i: usize, j: usize| f.z[j * f.nx + i] as f64;
        let h = (z(i, j) * (1.0 - s) + z(i + 1, j) * s) * (1.0 - t) + (z(i, j + 1) * (1.0 - s) + z(i + 1, j + 1) * s) * t;
        (h > NOTHING).then_some(h)
    }
}

/// Alles zusammenrechnen, `long` Zellen auf der längsten Seite. None = kein Teil und kein Strich trägt etwas bei
pub fn build(m: &Mix, long: f64, cache: &mut Cache) -> Option<Done> {
    let (a, z) = ground(m, long, cache);
    done(a, rb::apply(z, a, &m.brush))
}

/// Oberkante auf 0
pub fn done(a: Area, mut z: Vec<f32>) -> Option<Done> {
    if z.iter().all(|v| *v == 0.0) {
        return None;
    }
    let flat = relief::normalize_top(&mut z);
    Some(Done { field: HeightField { nx: a.nx, ny: a.ny, w: a.w, h: a.h, z }, flat })
}

/// Nur die Teile, ohne Pinsel: 0 = Grundfläche
pub fn ground(m: &Mix, long: f64, cache: &mut Cache) -> (Area, Vec<f32>) {
    let (nx, ny) = relief::grid_for(m.w, m.h, long);
    let (dx, dy) = (m.w / (nx - 1) as f64, m.h / (ny - 1) as f64);
    let cell = dx.max(dy);
    let mut z = vec![0f64; nx * ny];
    let mut fresh = Vec::with_capacity(m.parts.len());
    for p in m.parts.iter().filter(|p| p.on) {
        let key = p.key(cell);
        let f = cache.0.iter().find(|c| c.0 == key).map_or_else(|| part_field(p, cell).map(Arc::new), |c| c.1.clone());
        fresh.push((key, f.clone()));
        let Some(f) = f else { continue };
        // nur die Knoten im Rahmen des gedrehten Teils
        let (a, b) = (f.x0.abs(), f.y0.abs());
        let c = [(-a, -b), (a, -b), (a, b), (-a, b)].map(|(u, v)| p.world(u, v));
        let span = |g: fn(&(f64, f64)) -> f64, d: f64, n: usize| {
            let (lo, hi) = c.iter().map(g).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            ((lo / d).floor().max(0.0) as usize)..(((hi / d).ceil() + 1.0).clamp(0.0, n as f64) as usize)
        };
        let (ri, rj) = (span(|q| q.0, dx, nx), span(|q| q.1, dy, ny));
        for j in rj {
            for i in ri.clone() {
                let (u, v) = p.local(i as f64 * dx, j as f64 * dy);
                let Some(h) = f.height(u, v) else { continue };
                let s = &mut z[j * nx + i];
                *s = match p.mode {
                    Mode::Add => *s + h,
                    Mode::Max => s.max(p.lift + h),
                    Mode::Cut => *s - h,
                };
            }
        }
    }
    cache.0 = fresh;
    (Area { nx, ny, w: m.w, h: m.h }, z.into_iter().map(|v| v as f32).collect())
}

/// Welches Teil liegt an dieser Stelle? Das oberste zuerst
pub fn pick(m: &Mix, x: f64, y: f64) -> Option<usize> {
    m.parts.iter().enumerate().rev().filter(|(_, p)| p.on).find(|(_, p)| {
        let (u, v) = p.local(x, y);
        u.abs() <= p.w / 2.0 && v.abs() <= p.h / 2.0
    }).map(|(i, _)| i)
}

// ---- im Projekt ----

pub fn save(m: &Mix) -> Value {
    let parts: Vec<Value> = m
        .parts
        .iter()
        .map(|p| {
            let mut o = json!({
                "name": p.name, "kind": p.src.kind(), "on": p.on, "mode": MODES.iter().find(|q| q.0 == p.mode).map(|q| q.1),
                "x": p.x, "y": p.y, "w": p.w, "h": p.h, "rot": p.rot, "mirror": p.mirror, "keep": p.keep, "height": p.height,
                "lift": p.lift, "smooth": p.smooth, "invert": p.invert, "cutoff": p.cutoff, "fade": p.fade,
                "profile": p.profile, "edge": p.edge, "band": p.band
            });
            match &p.src {
                Src::Gray(g) => {
                    o["png"] = json!(g.text);
                    o["exact"] = json!(g.exact);
                }
                Src::Loops(l) => o["loops"] = json!(l.iter().map(|q| q.iter().flat_map(|v| [v.x, v.y]).collect::<Vec<f64>>()).collect::<Vec<_>>()),
                Src::Form(f) => {
                    let q = &p.form;
                    o["form"] = f.save();
                    o["opts"] = json!({ "section": q.section, "ends": q.ends, "pattern": q.pattern, "pitch": q.pitch, "follow": q.follow, "swap": q.swap });
                }
                _ => {}
            }
            o
        })
        .collect();
    let mut o = json!({ "w": m.w, "h": m.h, "base": m.base, "detail": m.detail, "parts": parts });
    if !m.brush.is_empty() {
        o["brush"] = rb::save(&m.brush);
    }
    o
}

/// Aus einer Projektdatei: alles geprüft und in Grenzen; ein kaputtes Teil fällt weg. Dazu, wie viele das waren
pub fn load(v: &Value) -> Option<(Mix, usize)> {
    let o = v.as_object()?;
    let num = |o: &Map<String, Value>, k: &str, d: f64, r: (f64, f64)| o.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d).clamp(r.0, r.1);
    let d = Mix::default();
    let mut m = Mix {
        w: num(o, "w", d.w, SIZE),
        h: num(o, "h", d.h, SIZE),
        base: num(o, "base", d.base, (0.0, 500.0)),
        detail: o.get("detail").and_then(Value::as_str).filter(|k| crate::reliefcam::detail_cells(k).is_some()).unwrap_or("mid").into(),
        parts: vec![],
        brush: vec![],
    };
    let (brush, gone) = rb::load(o.get("brush"), m.w.max(m.h));
    m.brush = brush;
    let list = o.get("parts").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    for q in list.iter().filter_map(Value::as_object) {
        if m.parts.len() >= MAX_PARTS {
            break;
        }
        let s = |k: &str| q.get(k).and_then(Value::as_str).unwrap_or("");
        let b = |k: &str, d: bool| q.get(k).and_then(Value::as_bool).unwrap_or(d);
        let src = match s("kind") {
            "gray" => Gray::read(s("png"), b("exact", false)).map(Src::Gray),
            "loops" => read_loops(q.get("loops")),
            "rect" => Some(Src::Rect),
            "oval" => Some(Src::Oval),
            "frame" => Some(Src::Frame),
            "form" => q.get("form").and_then(Form::load).map(|f| Src::Form(Arc::new(f))),
            _ => None,
        };
        let Some(src) = src else { continue };
        let mut p = Part::new(s("name").into(), src, num(q, "w", 40.0, SIZE), num(q, "h", 40.0, SIZE));
        (p.on, p.mirror, p.keep, p.invert) = (b("on", true), b("mirror", false), b("keep", true), b("invert", false));
        p.mode = MODES.iter().find(|k| k.1 == s("mode")).map_or(Mode::Add, |k| k.0);
        for (k, f, r) in [
            ("x", &mut p.x, (-10000.0, 10000.0)),
            ("y", &mut p.y, (-10000.0, 10000.0)),
            ("rot", &mut p.rot, (-360.0, 360.0)),
            ("height", &mut p.height, HEIGHT),
            ("lift", &mut p.lift, (-200.0, 200.0)),
            ("smooth", &mut p.smooth, (0.0, 50.0)),
            ("cutoff", &mut p.cutoff, (0.0, 0.95)),
            ("fade", &mut p.fade, (0.0, 500.0)),
            ("edge", &mut p.edge, (0.0, 500.0)),
            ("band", &mut p.band, (0.5, 500.0)),
        ] {
            *f = num(q, k, *f, r);
        }
        if PROFILES.contains(&s("profile")) {
            p.profile = s("profile").into();
        }
        if let Some(o) = q.get("opts").and_then(Value::as_object) {
            let d = &mut p.form;
            for (k, f, l) in [("section", &mut d.section, &rf::SECTIONS[..]), ("ends", &mut d.ends, &rf::ENDS), ("pattern", &mut d.pattern, &rf::PATTERNS)] {
                if let Some(v) = l.iter().find(|v| o.get(k).is_some_and(|x| x == **v)) {
                    *f = v.to_string();
                }
            }
            d.pitch = num(o, "pitch", d.pitch, (0.5, 5000.0));
            (d.follow, d.swap) = (o.get("follow") != Some(&Value::Bool(false)), o.get("swap") == Some(&Value::Bool(true)));
        }
        m.parts.push(p);
    }
    let lost = list.len() - m.parts.len() + gone;
    Some((m, lost))
}

fn read_loops(v: Option<&Value>) -> Option<Src> {
    let mut out = vec![];
    let mut n = 0;
    for l in v?.as_array()? {
        let q: Vec<f64> = l.as_array()?.iter().map(|x| x.as_f64().filter(|x| (-0.001..=1.001).contains(x))).collect::<Option<_>>()?;
        n += q.len() / 2;
        if q.len() < 6 || q.len() % 2 != 0 || n > MAX_POINTS {
            return None;
        }
        out.push(q.chunks_exact(2).map(|c| VPt { x: c[0], y: c[1] }).collect());
    }
    (!out.is_empty()).then(|| Src::Loops(Arc::new(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(w: f64, h: f64, height: f64, mode: Mode) -> Part {
        let mut p = Part::new("p".into(), Src::Rect, w, h);
        (p.x, p.y, p.height, p.mode, p.edge) = (50.0, 50.0, height, mode, 0.0);
        p
    }
    fn mix(parts: Vec<Part>) -> Mix {
        Mix { w: 100.0, h: 100.0, parts, ..Mix::default() }
    }
    /// Höhe an einer Stelle in mm, gemessen von der tiefsten Stelle
    fn at(m: &Mix, x: f64, y: f64) -> f64 {
        let f = build(m, 200.0, &mut Cache::default()).unwrap().field;
        let i = (x / f.w * (f.nx - 1) as f64).round() as usize;
        let j = (y / f.h * (f.ny - 1) as f64).round() as usize;
        f.z[j * f.nx + i] as f64 + relief::field_range(&f)
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.02, "{a} instead of {b}");
    }

    #[test]
    fn parts_add_merge_and_cut() {
        // zwei Platten übereinander: 4 + 2
        let m = mix(vec![plate(60.0, 60.0, 4.0, Mode::Add), plate(20.0, 20.0, 2.0, Mode::Add)]);
        for (x, h) in [(5.0, 0.0), (30.0, 4.0), (50.0, 6.0)] {
            near(at(&m, x, 50.0), h);
        }
        // verschmelzen: der höhere Punkt gewinnt, mit Sockel zählt der mit
        let mut m = mix(vec![plate(60.0, 60.0, 4.0, Mode::Add), plate(20.0, 20.0, 2.0, Mode::Max)]);
        near(at(&m, 50.0, 50.0), 4.0);
        m.parts[1].lift = 3.0;
        near(at(&m, 50.0, 50.0), 5.0);
        near(at(&m, 5.0, 50.0), 0.0);
        // eingraben, auch tiefer als die Grundfläche: gemessen von ganz unten
        let m = mix(vec![plate(60.0, 60.0, 4.0, Mode::Add), plate(20.0, 20.0, 5.0, Mode::Cut)]);
        for (x, h) in [(50.0, 0.0), (5.0, 1.0), (30.0, 5.0)] {
            near(at(&m, x, 50.0), h);
        }
    }

    #[test]
    fn order_matters_and_hidden_parts_do_not_count() {
        let (a, b) = (plate(60.0, 60.0, 4.0, Mode::Max), plate(20.0, 20.0, 3.0, Mode::Cut));
        near(at(&mix(vec![a.clone(), b.clone()]), 50.0, 50.0), 1.0);
        // erst graben, dann verschmelzen: das Loch ist wieder zu
        near(at(&mix(vec![b.clone(), a.clone()]), 50.0, 50.0), 4.0);
        let mut off = b;
        off.on = false;
        near(at(&mix(vec![a, off]), 50.0, 50.0), 4.0);
    }

    #[test]
    fn position_turn_and_mirror() {
        let mut p = plate(60.0, 10.0, 3.0, Mode::Add);
        near(at(&mix(vec![p.clone()]), 75.0, 50.0), 3.0);
        near(at(&mix(vec![p.clone()]), 50.0, 75.0), 0.0);
        p.rot = 90.0;
        near(at(&mix(vec![p.clone()]), 75.0, 50.0), 0.0);
        near(at(&mix(vec![p.clone()]), 50.0, 75.0), 3.0);
        // ein Dreieck, dessen Spitze rechts unten fehlt; gedreht und gespiegelt
        let tri = Src::loops(&[vec![VPt { x: 0.0, y: 0.0 }, VPt { x: 40.0, y: 40.0 }, VPt { x: 0.0, y: 40.0 }]]).unwrap();
        assert_eq!(tri.1, [40.0, 40.0]);
        let mut p = Part::new("t".into(), tri.0, 40.0, 40.0);
        (p.x, p.y, p.edge) = (50.0, 50.0, 0.0);
        near(at(&mix(vec![p.clone()]), 38.0, 62.0), 3.0);
        near(at(&mix(vec![p.clone()]), 62.0, 62.0 - 8.0), 0.0);
        p.mirror = true;
        near(at(&mix(vec![p.clone()]), 62.0, 62.0), 3.0);
        near(at(&mix(vec![p.clone()]), 38.0, 62.0 - 8.0), 0.0);
        for (u, v) in [(3.0, -7.0), (-20.0, 11.0)] {
            p.rot = 33.0;
            let (x, y) = p.world(u, v);
            let (a, b) = p.local(x, y);
            assert!((a - u).abs() < 1e-9 && (b - v).abs() < 1e-9);
        }
    }

    #[test]
    fn a_picture_adds_only_where_it_is_bright() {
        // linke Hälfte schwarz, rechte weiß; Zeile 0 oben
        let px: Vec<f32> = (0..40 * 40).map(|i| if i % 40 >= 20 { 1.0 } else { 0.0 }).collect();
        let mut p = Part::new("b".into(), Src::Gray(Gray::new(px, 40, 40, true).unwrap()), 40.0, 40.0);
        (p.x, p.y, p.height, p.smooth, p.mode, p.lift) = (50.0, 50.0, 5.0, 0.0, Mode::Max, 1.0);
        // in einer 2 mm tiefen Mulde: der schwarze Teil füllt sie nicht auf
        let m = mix(vec![plate(80.0, 80.0, 2.0, Mode::Cut), p]);
        near(at(&m, 40.0, 50.0), 0.0);
        near(at(&m, 60.0, 50.0), 8.0);
        near(at(&m, 2.0, 50.0), 2.0);
    }

    #[test]
    fn frame_and_dome() {
        let mut p = Part::new("f".into(), Src::Frame, 80.0, 60.0);
        (p.x, p.y, p.edge, p.band) = (50.0, 50.0, 0.0, 10.0);
        let m = mix(vec![p]);
        for (x, h) in [(5.0, 0.0), (15.0, 3.0), (50.0, 0.0), (85.0, 3.0)] {
            near(at(&m, x, 50.0), h);
        }
        let mut p = Part::new("o".into(), Src::Oval, 80.0, 80.0);
        (p.x, p.y, p.edge, p.height, p.profile) = (50.0, 50.0, 0.0, 6.0, "dome".into());
        let m = mix(vec![p]);
        near(at(&m, 50.0, 50.0), 6.0);
        assert!((1.0..5.9).contains(&at(&m, 20.0, 50.0)));
    }

    #[test]
    fn nothing_flat_and_outside() {
        assert!(build(&mix(vec![]), 100.0, &mut Cache::default()).is_none());
        let mut p = plate(10.0, 10.0, 3.0, Mode::Add);
        p.x = -500.0;
        assert!(build(&mix(vec![p]), 100.0, &mut Cache::default()).is_none());
        // eine Platte über alles: nichts zu fräsen
        assert!(build(&mix(vec![plate(300.0, 300.0, 3.0, Mode::Add)]), 100.0, &mut Cache::default()).unwrap().flat);
        // ein einfarbiges Bild trägt nichts bei
        let g = Gray::new(vec![0.5; 400], 20, 20, false).unwrap();
        let mut p = Part::new("g".into(), Src::Gray(g), 40.0, 40.0);
        (p.x, p.y) = (50.0, 50.0);
        assert!(build(&mix(vec![p]), 100.0, &mut Cache::default()).is_none());
    }

    #[test]
    fn moving_a_part_uses_the_kept_field() {
        let mut m = mix(vec![plate(40.0, 40.0, 3.0, Mode::Add)]);
        let mut c = Cache::default();
        build(&m, 100.0, &mut c);
        let old = c.0[0].1.clone().unwrap();
        (m.parts[0].x, m.parts[0].rot) = (40.0, 20.0);
        let moved = build(&m, 100.0, &mut c).unwrap();
        assert!(Arc::ptr_eq(&old, c.0[0].1.as_ref().unwrap()));
        assert_eq!(moved.field.z, build(&m, 100.0, &mut Cache::default()).unwrap().field.z);
        m.parts[0].height = 5.0;
        build(&m, 100.0, &mut c);
        assert!(!Arc::ptr_eq(&old, c.0[0].1.as_ref().unwrap()));
    }

    #[test]
    fn saved_and_read_again() {
        let px: Vec<f32> = (0..60 * 30).map(|i| (i as f32 / 1800.0).sqrt()).collect();
        let mut g = Part::new("Bild\n1".into(), Src::Gray(Gray::new(px, 60, 30, true).unwrap()), 60.0, 30.0);
        (g.x, g.y, g.rot, g.mirror, g.mode, g.lift) = (40.0, 60.0, 30.0, true, Mode::Max, 1.5);
        let l = Src::loops(&[vec![VPt { x: 1.0, y: 1.0 }, VPt { x: 31.0, y: 5.0 }, VPt { x: 9.0, y: 22.0 }]]).unwrap();
        let mut l = Part::new("Form".into(), l.0, l.1[0], l.1[1]);
        (l.x, l.y) = (60.0, 30.0);
        let m = mix(vec![g, l, plate(20.0, 20.0, 2.0, Mode::Cut)]);
        let text = save(&m).to_string();
        let (n, lost) = load(&serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!((lost, n.parts[0].name.as_str(), save(&n).to_string()), (0, "Bild1", text));
        let z = |m: &Mix| build(m, 150.0, &mut Cache::default()).unwrap().field.z;
        assert_eq!(z(&m), z(&n));
    }

    #[test]
    fn a_form_from_lines_is_a_part() {
        let l = rf::Line { pts: vec![VPt { x: 0.0, y: 0.0 }, VPt { x: 60.0, y: 0.0 }], closed: false };
        let f = rf::make(rf::Kind::Rail, &[l], 10.0).unwrap();
        let mut p = Part::new("Leiste".into(), Src::Form(Arc::new(f.form)), f.w, f.h);
        (p.x, p.y, p.band, p.height) = (50.0, 50.0, 10.0, 4.0);
        (p.form.section, p.form.pitch, p.form.follow) = ("flat".into(), 33.0, false);
        let m = mix(vec![plate(90.0, 90.0, 2.0, Mode::Add), p]);
        near(at(&m, 50.0, 50.0), 6.0);
        near(at(&m, 50.0, 70.0), 2.0);
        let text = save(&m).to_string();
        let (n, lost) = load(&serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!((lost, &n.parts[1].form, save(&n).to_string()), (0, &m.parts[1].form, text));
    }

    #[test]
    fn brush_strokes_come_last_and_are_saved() {
        let mut m = mix(vec![plate(60.0, 60.0, 4.0, Mode::Add)]);
        let mut s = Stroke::new(rb::Tool::Raise, 5.0, 0.5, 2.0, false);
        s.push([10.0, 50.0]);
        s.push([90.0, 50.0]);
        m.brush.push(Arc::new(s));
        near(at(&m, 50.0, 50.0), 6.0);
        near(at(&m, 10.0 + 5.0, 50.0), 2.0);
        near(at(&m, 50.0, 70.0), 4.0);
        let text = save(&m).to_string();
        let (n, lost) = load(&serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!((lost, save(&n).to_string()), (0, text));
        // nur gemalt, ohne ein einziges Teil
        m.parts.clear();
        near(at(&m, 50.0, 50.0), 2.0);
        assert!(!m.is_empty() && save(&Mix::default()).get("brush").is_none());
    }

    /// ein Teil, genau so groß wie die Fläche, reicht bis an alle vier Ränder
    #[test]
    fn a_part_as_big_as_the_area_reaches_the_edge() {
        for (w, h) in [(100.0, 100.0), (123.45, 77.7), (300.0, 100.3), (99.99, 33.33)] {
            let mut p = Part::new("b".into(), Src::Gray(Gray::new((0..400).map(|i| if i == 210 { 0.0 } else { 1.0 }).collect(), 20, 20, true).unwrap()), w, h);
            (p.x, p.y, p.height, p.smooth) = (w / 2.0, h / 2.0, 5.0, 0.0);
            let m = Mix { w, h, parts: vec![p], ..Mix::default() };
            for long in [240.0, 480.0, 600.0, 1000.0] {
                let f = build(&m, long, &mut Cache::default()).unwrap().field;
                let edge = (0..f.nx).flat_map(|i| [i, (f.ny - 1) * f.nx + i]).chain((0..f.ny).flat_map(|j| [j * f.nx, j * f.nx + f.nx - 1]));
                assert!(edge.into_iter().all(|k| f.z[k] > -0.01), "{w} x {h}, {long}");
            }
        }
    }

    #[test]
    fn broken_files_stay_harmless() {
        assert!(load(&json!([])).is_none());
        let v = json!({ "w": -5, "h": 1e300, "base": "x", "detail": "evil", "parts": [
            { "kind": "gray", "png": "AAAA" }, { "kind": "loops", "loops": [[0, 0, 1, 1]] }, { "kind": "loops", "loops": [[0, 0, 5e9, 1, 1, 1]] }, { "kind": "?" }, 7,
            { "kind": "rect", "w": 1e99, "height": -4, "profile": "<b>", "x": null }] });
        let (m, lost) = load(&v).unwrap();
        assert_eq!((m.w, m.h, m.base, m.detail.as_str(), m.parts.len(), lost), (1.0, 5000.0, 3.0, "mid", 1, 5));
        assert_eq!((m.parts[0].w, m.parts[0].height, m.parts[0].profile.as_str()), (5000.0, HEIGHT.0, "round"));
        let many = json!({ "parts": vec![json!({ "kind": "rect" }); 60] });
        assert_eq!(load(&many).unwrap().0.parts.len(), MAX_PARTS);
    }

    #[test]
    fn size_keeps_the_ratio() {
        let mut p = plate(40.0, 20.0, 3.0, Mode::Add);
        p.resize(true, 80.0);
        assert_eq!((p.w, p.h), (80.0, 40.0));
        p.resize(false, 0.1);
        assert_eq!((p.w, p.h), (2.0, 1.0));
        p.keep = false;
        p.resize(true, 30.0);
        assert_eq!((p.w, p.h), (30.0, 1.0));
        let mut m = mix(vec![plate(40.0, 20.0, 3.0, Mode::Add), plate(10.0, 10.0, 3.0, Mode::Add)]);
        assert_eq!((pick(&m, 50.0, 50.0), pick(&m, 35.0, 50.0), pick(&m, 5.0, 5.0)), (Some(1), Some(0), None));
        m.parts[1].on = false;
        assert_eq!(pick(&m, 50.0, 50.0), Some(0));
    }
}
