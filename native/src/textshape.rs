//! TEXT IN KONTUREN (Probestück) – wie das Text-Werkzeug der App (src-ui/texttool.rs, src/editor/textTool.ts), aber ohne
//! Browser: Die App schreibt den Text groß in ein unsichtbares Bild und zeichnet die Kanten nach (imagetrace). Hier kommen
//! die Umrisse direkt aus der Schrift (ttf-parser): Kurven mit fester Genauigkeit (TOL_MM) in Linien zerlegt, Vorschub
//! und Unterschneidung der Schrift (GPOS „kern“, sonst die alte `kern`-Tabelle), überlappende Umrisse vereinigt wie beim
//! Füllen (nonzero, polyclip.rs). Die Linien weichen deshalb etwas von denen der App ab – Maße und Lage sind gleich gemeint:
//! - `heightMm` = Höhe der Großbuchstaben (Oberkante „H“), Zeilenabstand in % davon, Buchstabenabstand in mm,
//! - Ausrichtung links/Mitte/rechts, feste Breite mit Umbruch an Leerzeichen (textwrap.rs),
//! - Fett: Gewicht 700 bei variablen Schriften (eigene Fett-Datei sucht fontlib.rs), Kursiv: schräg gestellt wie die
//!   Einzellinien-Schrift, wenn die Schrift selbst nicht kursiv ist,
//! - Ergebnis in mm, Y nach oben, linke untere Ecke der Umriss-Box bei 0/0; Außenkonturen gegen den Uhrzeigersinn, Löcher
//!   (O, A, B …) mit dem Uhrzeigersinn.
//! Die Einzellinien-Schrift „Relief SingleLine“ rechnet singleline.rs (offene Linien).
//! Formen wie textShapes der App: geschlossene Polylinien einer Gruppe "text-…", jede mit `textData` (die Einstellungen),
//! damit der Text auch in der App wieder bearbeitet werden kann.
use crate::edit::{new_id, polyline};
use crate::polyclip::{self, Multi, Op};
use crate::project::MM_TO_PX;
use crate::shapes::Pt;
use serde_json::{json, Map, Value};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

/// Ersatzschrift (FALLBACK_FONT in src/editor/fonts.ts)
pub const FALLBACK_FONT: &str = "Open Sans";
/// Einzellinien-Schrift (SINGLE_LINE_FONT)
pub const SINGLE_LINE_FONT: &str = crate::singleline::SINGLE_LINE_FONT;
/// größte Abweichung der Linien von den Kurven der Schrift (mm)
pub const TOL_MM: f64 = 0.02;
/// Schrägstellung für Kursiv ohne eigene Kursiv-Schrift (wie singleline.rs)
const SLANT: f64 = 0.21;
/// mehr Zeichen rechnet das Werkzeug nicht (wie der Schutz in singleLine.ts)
const MAX_CHARS: usize = 20_000;
/// mehr Punkte werden nicht mehr vereinigt (Überlappungen bleiben dann stehen)
const MAX_UNION_POINTS: usize = 400_000;

/// Einstellungen eines Textes (TextParams in textTool.ts), so auch als `textData` an jeder Form
#[derive(Clone, Debug, PartialEq)]
pub struct TextParams {
    pub text: String,
    pub font: String,
    /// Höhe der Großbuchstaben in mm
    pub height_mm: f64,
    pub bold: bool,
    pub italic: bool,
    /// "left" | "center" | "right"
    pub align: String,
    /// Zeilenabstand in % der Großbuchstaben-Höhe
    pub line_spacing: f64,
    /// zusätzlicher Buchstabenabstand in mm
    pub letter_spacing: f64,
    /// feste Breite, längere Zeilen brechen um (0 = aus)
    pub width_mm: f64,
}

impl Default for TextParams {
    /// TEXT_DEFAULTS der App
    fn default() -> Self {
        TextParams {
            text: "CNC Craft".into(),
            font: FALLBACK_FONT.into(),
            height_mm: 20.0,
            bold: false,
            italic: false,
            align: "left".into(),
            line_spacing: 170.0,
            letter_spacing: 0.0,
            width_mm: 0.0,
        }
    }
}

impl TextParams {
    /// `textData` in der Reihenfolge des Fensters der App (read() in src-ui/txtw.rs)
    pub fn to_json(&self) -> Value {
        json!({
            "text": self.text, "font": self.font, "heightMm": self.height_mm, "bold": self.bold, "italic": self.italic,
            "align": self.align, "lineSpacing": self.line_spacing, "letterSpacing": self.letter_spacing, "widthMm": self.width_mm,
        })
    }

    /// Vorgaben, darüber die Werte aus `textData` (wie `{...TEXT_DEFAULTS, ...textData}`); Falsches bleibt bei der Vorgabe
    pub fn from_json(v: &Value) -> Self {
        let mut p = TextParams::default();
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(String::from);
        let n = |k: &str| v.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite());
        let b = |k: &str| v.get(k).and_then(|x| x.as_bool());
        if let Some(x) = s("text") {
            p.text = x;
        }
        if let Some(x) = s("font").filter(|f| !f.trim().is_empty()) {
            p.font = x;
        }
        if let Some(x) = n("heightMm") {
            p.height_mm = x;
        }
        if let Some(x) = b("bold") {
            p.bold = x;
        }
        if let Some(x) = b("italic") {
            p.italic = x;
        }
        if let Some(x) = s("align").filter(|a| ["left", "center", "right"].contains(&a.as_str())) {
            p.align = x;
        }
        if let Some(x) = n("lineSpacing") {
            p.line_spacing = x;
        }
        if let Some(x) = n("letterSpacing") {
            p.letter_spacing = x;
        }
        if let Some(x) = n("widthMm") {
            p.width_mm = x;
        }
        p.clamped()
    }

    /// Grenzen wie beim Lesen im Fenster: Höhe ≥ 0,5 mm, Zeilenabstand ≥ 50 %, Breite ≥ 0
    pub fn clamped(mut self) -> Self {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        self.height_mm = fin(self.height_mm, 20.0).max(0.5);
        self.line_spacing = fin(self.line_spacing, 170.0).max(50.0);
        self.letter_spacing = fin(self.letter_spacing, 0.0);
        self.width_mm = fin(self.width_mm, 0.0).max(0.0);
        self
    }
}

/// Text als Linien (TracedText): mm, Y nach oben, linke untere Ecke = 0/0
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traced {
    pub loops: Vec<Vec<[f64; 2]>>,
    /// Loch (Innenkontur) je Linie
    pub holes: Vec<bool>,
    /// geschlossen je Linie (nur die Einzellinien-Schrift hat offene)
    pub closed: Vec<bool>,
    pub width: f64,
    pub height: f64,
}

/// Woher die Buchstaben kommen
pub enum FontSrc<'a> {
    /// Einzellinien-Schrift (singleline.rs, fest eingebaut)
    SingleLine,
    /// Schriftdatei (TTF/OTF, eine Schrift)
    Bytes(&'a [u8]),
}

/// Ist das eine lesbare Schrift mit Umrissen? (sonst Fehlertext)
pub fn check_font(bytes: &[u8]) -> Result<(), String> {
    let face = Face::parse(bytes, 0).map_err(|e| e.to_string())?;
    if face.tables().cmap.is_none() || face.units_per_em() == 0 {
        return Err("no character map".into());
    }
    if face.tables().glyf.is_none() && face.tables().cff.is_none() && face.tables().cff2.is_none() {
        return Err("no outlines".into());
    }
    Ok(())
}

/// Text → Linien. Fehler nur bei einer kaputten Schrift; leerer Text = leeres Ergebnis
pub fn trace(src: FontSrc, p: &TextParams) -> Result<Traced, String> {
    let p = p.clone().clamped();
    if p.text.chars().count() > MAX_CHARS {
        return Ok(Traced::default());
    }
    match src {
        FontSrc::SingleLine => Ok(single_line(&p)),
        FontSrc::Bytes(b) => outline_text(b, &p),
    }
}

fn single_line(p: &TextParams) -> Traced {
    let sp = crate::singleline::TextParams {
        text: p.text.clone(),
        height_mm: p.height_mm,
        italic: p.italic,
        align: p.align.clone(),
        line_spacing: p.line_spacing,
        letter_spacing: p.letter_spacing,
        width_mm: p.width_mm,
    };
    let t = crate::singleline::trace(&sp);
    let n = t.loops.len();
    Traced { loops: t.loops, holes: vec![false; n], closed: t.closed, width: t.width, height: t.height }
}

// ------------------------------------------------------------------ Umrisse aus der Schrift

/// Kurven in Linien (Schrift-Einheiten, Y nach oben); jede Kontur geschlossen, ohne doppelten Endpunkt
struct Pen {
    tol: f64,
    cur: Vec<[f64; 2]>,
    out: Vec<Vec<[f64; 2]>>,
}

impl Pen {
    fn push(&mut self, q: [f64; 2]) {
        if self.cur.last().is_none_or(|l| (l[0] - q[0]).abs() > 1e-9 || (l[1] - q[1]).abs() > 1e-9) {
            self.cur.push(q);
        }
    }
    fn flush(&mut self) {
        let mut c = std::mem::take(&mut self.cur);
        while c.len() > 1 && c.first() == c.last() {
            c.pop();
        }
        if c.len() >= 3 && area(&c).abs() > 1e-9 {
            self.out.push(c);
        }
    }
    fn last(&self) -> [f64; 2] {
        self.cur.last().copied().unwrap_or([0.0, 0.0])
    }
    /// so viele Stücke, dass die Abweichung höchstens `tol` ist (Abschätzung über die zweite Ableitung)
    fn steps(&self, dd: f64) -> usize {
        if !(dd > 0.0) || !(self.tol > 0.0) {
            return 1;
        }
        ((dd / (8.0 * self.tol)).sqrt().ceil() as usize).clamp(1, 256)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.flush();
        self.push([x as f64, y as f64]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push([x as f64, y as f64]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (self.last(), [x1 as f64, y1 as f64], [x as f64, y as f64]);
        // B'' = 2 (p0 − 2 p1 + p2)
        let dd = 2.0 * ((p0[0] - 2.0 * p1[0] + p2[0]).hypot(p0[1] - 2.0 * p1[1] + p2[1]));
        let n = self.steps(dd);
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            self.push([u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0], u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1]]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, p1, p2, p3) = (self.last(), [x1 as f64, y1 as f64], [x2 as f64, y2 as f64], [x as f64, y as f64]);
        // |B''| ≤ 6 · max(|p0 − 2 p1 + p2|, |p1 − 2 p2 + p3|)
        let a = (p0[0] - 2.0 * p1[0] + p2[0]).hypot(p0[1] - 2.0 * p1[1] + p2[1]);
        let b = (p1[0] - 2.0 * p2[0] + p3[0]).hypot(p1[1] - 2.0 * p2[1] + p3[1]);
        let n = self.steps(6.0 * a.max(b));
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.push([k0 * p0[0] + k1 * p1[0] + k2 * p2[0] + k3 * p3[0], k0 * p0[1] + k1 * p1[1] + k2 * p2[1] + k3 * p3[1]]);
        }
    }
    fn close(&mut self) {
        self.flush();
    }
}

/// Fläche mit Vorzeichen (positiv = gegen den Uhrzeigersinn, Y nach oben)
fn area(r: &[[f64; 2]]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (r[i], r[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn inside(r: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (r[i], r[j]);
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// Unterschneidung zweier Zeichen in Schrift-Einheiten: GPOS-Merkmal „kern“ (Paare), sonst die `kern`-Tabelle
struct Kern<'a> {
    lookups: Vec<ttf_parser::opentype_layout::Lookup<'a>>,
    gpos: bool,
}

impl<'a> Kern<'a> {
    fn new(face: &Face<'a>) -> Self {
        let mut lookups = Vec::new();
        if let Some(gpos) = face.tables().gpos {
            let mut idx: Vec<u16> = Vec::new();
            for f in gpos.features.into_iter().filter(|f| f.tag == Tag::from_bytes(b"kern")) {
                idx.extend(f.lookup_indices.into_iter());
            }
            idx.sort_unstable();
            idx.dedup();
            lookups = idx.into_iter().filter_map(|i| gpos.lookups.get(i)).collect();
        }
        let gpos = !lookups.is_empty();
        Kern { lookups, gpos }
    }

    fn pair(&self, face: &Face, a: GlyphId, b: GlyphId) -> f64 {
        use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
        if self.gpos {
            let mut sum = 0.0;
            for l in &self.lookups {
                for st in l.subtables.into_iter::<PositioningSubtable>() {
                    let PositioningSubtable::Pair(pa) = st else { continue };
                    let v = match pa {
                        PairAdjustment::Format1 { coverage, sets } => coverage.get(a).and_then(|i| sets.get(i)).and_then(|s| s.get(b)),
                        PairAdjustment::Format2 { coverage, classes, matrix } => {
                            if coverage.contains(a) {
                                matrix.get((classes.0.get(a), classes.1.get(b)))
                            } else {
                                None
                            }
                        }
                    };
                    if let Some((v1, _)) = v {
                        sum += v1.x_advance as f64;
                        break; // je Nachschlag zählt das erste passende Teilstück
                    }
                }
            }
            return sum;
        }
        let Some(k) = face.tables().kern else { return 0.0 };
        let mut sum = 0.0;
        for st in k.subtables {
            if st.horizontal && !st.variable && !st.has_cross_stream {
                if let Some(v) = st.glyphs_kerning(a, b) {
                    sum += v as f64;
                }
            }
        }
        sum
    }
}

/// Zeichen einer Zeile mit Lage (Schrift-Einheiten) und Breite der Zeile
struct Laid {
    glyphs: Vec<(Glyph, f64)>,
    width: f64,
}

/// Buchstabe der gewählten Schrift oder, wenn sie ihn nicht kennt, aus der Ersatzschrift
#[derive(Clone, Copy)]
enum Glyph {
    Own(GlyphId),
    Sub(GlyphId),
}

struct Font<'a> {
    face: Face<'a>,
    kern: Kern<'a>,
    space: f64,
    /// Open Sans für Zeichen, die der Schrift fehlen (ř, ş, ł … in mancher Schmuckschrift), und der Faktor auf ihre Größe
    sub: Option<(Face<'static>, f64)>,
}

/// Strichstärke einer variablen Schrift: fett = 700, sonst wie die Datei es vorgibt. Noto Sans SC (chinesische Zeichen) steht
/// ab Werk auf haardünn (100) und bekommt darum die normale (400)
fn set_weight(face: &mut Face, bold: bool) {
    let wght = Tag::from_bytes(b"wght");
    let Some(ax) = face.variation_axes().into_iter().find(|a| a.tag == wght) else { return };
    let want = if bold {
        700f32
    } else if ax.def_value <= 100.0 && face.glyph_index('中').is_some() {
        400.0
    } else {
        return;
    };
    face.set_variation(wght, want.clamp(ax.min_value, ax.max_value));
}

impl<'a> Font<'a> {
    /// `text`: nur wenn darin ein Zeichen fehlt, kommt die Ersatzschrift dazu
    fn new(face: Face<'a>, kern: Kern<'a>, bold: bool, text: &str) -> Self {
        let space = face.glyph_index(' ').and_then(|g| face.glyph_hor_advance(g)).map(|a| a as f64).unwrap_or(face.units_per_em() as f64 / 4.0);
        let lacks = |c: char| !c.is_whitespace() && !c.is_control() && face.glyph_index(c).is_none();
        let sub = text.chars().any(lacks).then(|| Face::parse(crate::uifont::SANS, 0).ok()).flatten().map(|mut f| {
            set_weight(&mut f, bold);
            let k = cap_height(&face) / cap_height(&f);
            (f, k)
        });
        Font { face, kern, space, sub }
    }
    fn glyph(&self, ch: char) -> Option<Glyph> {
        let ch = if ch == '\t' { ' ' } else { ch };
        self.face.glyph_index(ch).map(Glyph::Own).or_else(|| self.sub.as_ref()?.0.glyph_index(ch).map(Glyph::Sub))
    }
    fn adv(&self, g: Option<Glyph>) -> f64 {
        match (g, &self.sub) {
            (Some(Glyph::Own(g)), _) => self.face.glyph_hor_advance(g).map_or(self.space, f64::from),
            (Some(Glyph::Sub(g)), Some((f, k))) => f.glyph_hor_advance(g).map_or(self.space, |a| f64::from(a) * k),
            _ => self.space,
        }
    }
    /// Umrisse eines Zeichens in Einheiten der gewählten Schrift; None = es hat keine
    fn outline(&self, g: Glyph, tol: f64) -> Option<Vec<Vec<[f64; 2]>>> {
        let (face, g, k) = match (g, &self.sub) {
            (Glyph::Own(g), _) => (&self.face, g, 1.0),
            (Glyph::Sub(g), Some((f, k))) => (f, g, *k),
            _ => return None,
        };
        let mut pen = Pen { tol: tol / k, cur: Vec::new(), out: Vec::new() };
        face.outline_glyph(g, &mut pen)?;
        pen.flush();
        if k != 1.0 {
            pen.out.iter_mut().flatten().for_each(|q| *q = [q[0] * k, q[1] * k]);
        }
        Some(pen.out)
    }
    /// Breite eines Textes mit Unterschneidung (measureText der ganzen Zeile)
    fn measure(&self, s: &str) -> f64 {
        self.lay(s, 0.0).width
    }
    /// Zeile setzen. Ohne Buchstabenabstand: Vorschub + Unterschneidung (wie fillText der ganzen Zeile); mit Abstand: jedes
    /// Zeichen für sich + Abstand, auch nach dem letzten (wie die App, die dann Zeichen für Zeichen schreibt)
    fn lay(&self, line: &str, ls: f64) -> Laid {
        let mut glyphs = Vec::new();
        let mut x = 0.0;
        let mut prev: Option<Glyph> = None;
        let spaced = ls != 0.0 && ls.is_finite();
        for ch in line.chars() {
            let g = self.glyph(ch);
            if !spaced {
                if let (Some(Glyph::Own(a)), Some(Glyph::Own(b))) = (prev, g) {
                    x += self.kern.pair(&self.face, a, b);
                }
            }
            if let Some(g) = g {
                glyphs.push((g, x));
            }
            x += self.adv(g) + if spaced { ls } else { 0.0 };
            prev = g;
        }
        Laid { glyphs, width: x }
    }
}

/// Höhe der Großbuchstaben in Schrift-Einheiten: Oberkante von „H“ (wie actualBoundingBoxAscent im Fenster)
fn cap_height(face: &Face) -> f64 {
    struct Nop;
    impl OutlineBuilder for Nop {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    let upem = face.units_per_em() as f64;
    if let Some(r) = face.glyph_index('H').and_then(|g| face.outline_glyph(g, &mut Nop)) {
        if r.y_max > 0 {
            return r.y_max as f64;
        }
    }
    match face.capital_height() {
        Some(h) if h > 0 => h as f64,
        _ => 0.72 * upem,
    }
}

fn outline_text(bytes: &[u8], p: &TextParams) -> Result<Traced, String> {
    check_font(bytes)?;
    let mut face = Face::parse(bytes, 0).map_err(|e| e.to_string())?;
    set_weight(&mut face, p.bold);
    let slant = if p.italic && !face.is_italic() && !face.is_oblique() { SLANT } else { 0.0 };
    let cap = cap_height(&face);
    let s = p.height_mm / cap; // mm je Schrift-Einheit
    let kern = Kern::new(&face);
    let font = Font::new(face, kern, p.bold, &p.text);
    let ls = p.letter_spacing / s;
    let line_h = cap * (p.line_spacing / 100.0);

    // Zeilen, bei fester Breite an den Leerzeichen umbrochen (gemessen mit Unterschneidung + Abstand je Zeichen)
    let raw: String = p.text.chars().filter(|&c| c != '\r').collect();
    let mut lines: Vec<String> = Vec::new();
    for l in raw.split('\n') {
        if p.width_mm > 0.0 {
            let mut w = |t: &str| (font.measure(t) + ls * t.chars().count() as f64) * s;
            lines.extend(crate::textwrap::wrap(l, p.width_mm, &mut w));
        } else {
            lines.push(l.to_string());
        }
    }
    let laid: Vec<Laid> = lines.iter().map(|l| font.lay(l, ls)).collect();
    let text_w = laid.iter().map(|l| l.width).fold(0.0, f64::max);

    // Umrisse je Zeichen (mm), nach Zeichen getrennt: Außen- und Innenkonturen
    let tol = TOL_MM / s;
    let mut polys: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    for (i, l) in laid.iter().enumerate() {
        let dx = match p.align.as_str() {
            "center" => (text_w - l.width) / 2.0,
            "right" => text_w - l.width,
            _ => 0.0,
        };
        let base = -(i as f64) * line_h;
        for &(g, gx) in &l.glyphs {
            let Some(out) = font.outline(g, tol) else { continue };
            let rings: Vec<Vec<[f64; 2]>> =
                out.into_iter().map(|r| r.into_iter().map(|q| [(q[0] + slant * q[1] + gx + dx) * s, (q[1] + base) * s]).collect()).collect();
            polys.extend(group_glyph(rings));
        }
    }
    if polys.is_empty() {
        return Ok(Traced::default());
    }
    // überlappende Umrisse (verbundene Schreibschrift, variable Schriften) vereinigen wie beim Füllen
    let points: usize = polys.iter().flatten().map(|r| r.len()).sum();
    let merged = if points <= MAX_UNION_POINTS {
        let geoms: Vec<Multi> = polys.iter().map(|p| vec![p.clone()]).collect();
        polyclip::run(Op::Union, &geoms).ok().filter(|m| !m.is_empty())
    } else {
        None
    };
    Ok(finish(merged.unwrap_or(polys)))
}

/// Jedes Zeichen einzeln als Fläche an seiner Stelle im Schriftzug (traceGlyphs der App, Namen-Generator): eine Zeile
/// (Zeilenumbrüche werden Leerzeichen), Vorschub je Zeichen ohne Unterschneidung + Buchstabenabstand, Konturen eines
/// Zeichens Gerade/Ungerade vereinigt (wie text_region); Leerzeichen = leere Fläche. Alles so verschoben, dass die
/// linke untere Ecke aller Zeichen bei 0/0 liegt
pub fn trace_glyphs(bytes: &[u8], p: &TextParams) -> Result<Vec<Multi>, String> {
    let p = p.clone().clamped();
    check_font(bytes)?;
    let mut face = Face::parse(bytes, 0).map_err(|e| e.to_string())?;
    set_weight(&mut face, p.bold);
    let slant = if p.italic && !face.is_italic() && !face.is_oblique() { SLANT } else { 0.0 };
    let s = p.height_mm / cap_height(&face);
    let font = Font::new(face, Kern { lookups: Vec::new(), gpos: false }, p.bold, &p.text);
    let ls = p.letter_spacing / s;
    // wie replace(/\s*\n\s*/g, " ")
    let mut line = String::new();
    for (i, part) in p.text.split('\n').enumerate() {
        if i > 0 {
            line = line.trim_end().to_string();
            line.push(' ');
            line.push_str(part.trim_start());
        } else {
            line.push_str(part);
        }
    }
    let tol = TOL_MM / s;
    let mut out: Vec<Multi> = Vec::new();
    let mut x = 0.0;
    for ch in line.chars().take(MAX_CHARS) {
        let g = font.glyph(ch);
        let mut m: Multi = Vec::new();
        if let (Some(g), false) = (g, ch.is_whitespace()) {
            if let Some(found) = font.outline(g, tol) {
                let rings: Vec<Multi> =
                    found.into_iter().map(|r| vec![vec![r.into_iter().map(|q| [(q[0] + slant * q[1] + x) * s, q[1] * s]).collect()]]).collect();
                m = match rings.len() {
                    0 => Vec::new(),
                    1 => rings.into_iter().next().unwrap_or_default(),
                    _ => polyclip::run(Op::Xor, &rings)?,
                };
            }
        }
        out.push(m);
        x += font.adv(g) + ls;
    }
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    for q in out.iter().flatten().flatten().flatten() {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
    }
    if !x0.is_finite() {
        return Ok(out.into_iter().map(|_| Vec::new()).collect());
    }
    for q in out.iter_mut().flatten().flatten().flatten() {
        q[0] -= x0;
        q[1] -= y0;
    }
    Ok(out)
}

/// Konturen eines Zeichens zu Flächen: die Drehrichtung der größten Kontur ist „Fläche“, die andere „Loch“; jedes Loch
/// gehört zur kleinsten Fläche, die es umschließt (ein Loch ohne solche Fläche zählt als Fläche)
fn group_glyph(rings: Vec<Vec<[f64; 2]>>) -> Vec<Vec<Vec<[f64; 2]>>> {
    let areas: Vec<f64> = rings.iter().map(|r| area(r)).collect();
    let Some(big) = areas.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) else { return Vec::new() };
    let fill = big.signum();
    let outer: Vec<usize> = (0..rings.len()).filter(|&i| areas[i].signum() == fill).collect();
    let mut polys: Vec<Vec<Vec<[f64; 2]>>> = outer.iter().map(|&i| vec![rings[i].clone()]).collect();
    for i in (0..rings.len()).filter(|&i| areas[i].signum() != fill) {
        let q = rings[i][0];
        let owner = outer
            .iter()
            .enumerate()
            .filter(|(_, o)| inside(&rings[**o], q[0], q[1]))
            .min_by(|a, b| areas[*a.1].abs().total_cmp(&areas[*b.1].abs()))
            .map(|(k, _)| k);
        match owner {
            Some(k) => polys[k].push(rings[i].clone()),
            None => polys.push(vec![rings[i].clone()]),
        }
    }
    polys
}

/// Flächen → Linien: Außenkonturen gegen, Löcher mit dem Uhrzeigersinn; linke untere Ecke auf 0/0
fn finish(m: Multi) -> Traced {
    let mut t = Traced::default();
    for poly in m {
        for (k, ring) in poly.into_iter().enumerate() {
            let mut r = ring;
            while r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            if r.len() < 3 {
                continue;
            }
            let hole = k > 0;
            let a = area(&r);
            if (hole && a > 0.0) || (!hole && a < 0.0) {
                r.reverse();
            }
            t.loops.push(r);
            t.holes.push(hole);
            t.closed.push(true);
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in t.loops.iter().flatten() {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
        x1 = x1.max(q[0]);
        y1 = y1.max(q[1]);
    }
    if !x0.is_finite() {
        return Traced::default();
    }
    for q in t.loops.iter_mut().flatten() {
        q[0] -= x0;
        q[1] -= y0;
    }
    t.width = x1 - x0;
    t.height = y1 - y0;
    t
}

// ------------------------------------------------------------------ Buchstaben einzeln (Text auf Pfad)

/// Zeilenumbrüche samt Leerraum drumherum werden ein Leerzeichen (`text.replace(/\s*\n\s*/g, " ")`)
pub fn one_line(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut nl = false;
    for c in text.chars() {
        if c.is_whitespace() {
            run.push(c);
            nl |= c == '\n';
            continue;
        }
        out.push_str(if nl { " " } else { &run });
        run.clear();
        nl = false;
        out.push(c);
    }
    out.push_str(if nl { " " } else { &run });
    out
}

/// Text als einzelne Buchstaben in einer Zeile (traceGlyphs der App: jedes Zeichen für sich, Vorschub ohne Unterschneidung,
/// ohne Buchstabenabstand): je Zeichen seine Konturen in mm, Y nach oben, Grundlinie bei y = 0, dann alle zusammen so
/// verschoben, dass die linke untere Ecke 0/0 ist. Zweiter Wert: Grundlinie danach (`-minY`). Leerzeichen geben leere Listen
pub fn glyph_outlines(bytes: &[u8], p: &TextParams) -> Result<(Vec<Vec<Vec<[f64; 2]>>>, f64), String> {
    check_font(bytes)?;
    let mut face = Face::parse(bytes, 0).map_err(|e| e.to_string())?;
    set_weight(&mut face, p.bold);
    let slant = if p.italic && !face.is_italic() && !face.is_oblique() { SLANT } else { 0.0 };
    let cap = cap_height(&face);
    let s = p.height_mm.max(0.5) / cap;
    let kern = Kern::new(&face);
    let font = Font::new(face, kern, p.bold, &p.text);
    let line = one_line(&p.text);
    if line.chars().count() > MAX_CHARS {
        return Ok((Vec::new(), 0.0));
    }
    let tol = TOL_MM / s;
    let mut x = 0.0;
    let mut raw: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    for ch in line.chars() {
        let g = font.glyph(ch);
        let mut loops = Vec::new();
        if let (false, Some(g)) = (ch.to_string().trim().is_empty(), g) {
            if let Some(found) = font.outline(g, tol) {
                let rings: Vec<Vec<[f64; 2]>> = found.into_iter().map(|r| r.into_iter().map(|q| [(q[0] + slant * q[1] + x) * s, q[1] * s]).collect()).collect();
                let polys = group_glyph(rings);
                // überlappende Umrisse eines Zeichens wie beim Füllen vereinigen (das Bild der App kennt nur die Fläche)
                let geoms: Vec<Multi> = polys.iter().map(|p| vec![p.clone()]).collect();
                let merged = if geoms.len() > 1 { polyclip::run(Op::Union, &geoms).ok().filter(|m| !m.is_empty()) } else { None };
                loops = finish_raw(merged.unwrap_or(polys));
            }
        }
        raw.push(loops);
        x += font.adv(g);
    }
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    for q in raw.iter().flatten().flatten() {
        x0 = x0.min(q[0]);
        y0 = y0.min(q[1]);
    }
    if !x0.is_finite() {
        return Ok((raw.into_iter().map(|_| Vec::new()).collect(), 0.0));
    }
    for q in raw.iter_mut().flatten().flatten() {
        q[0] -= x0;
        q[1] -= y0;
    }
    Ok((raw, -y0))
}

/// Ein Wort für sich: linke Kante bei x = 0, Grundlinie bei y = 0 (mm)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    /// Linie, geschlossen?
    pub loops: Vec<(Vec<[f64; 2]>, bool)>,
    pub width: f64,
    /// tiefster und höchster Punkt
    pub lo: f64,
    pub hi: f64,
}

/// Wörter einzeln als Linien in der Höhe `p.height_mm`, mit Unterschneidung (Text in eine Form gießen, textfill.rs)
pub fn words(src: FontSrc, p: &TextParams, list: &[String]) -> Result<Vec<Word>, String> {
    let raw: Vec<Vec<(Vec<[f64; 2]>, bool)>> = match src {
        FontSrc::SingleLine => list
            .iter()
            .map(|w| {
                let t = crate::singleline::trace(&crate::singleline::TextParams {
                    text: w.clone(),
                    height_mm: p.height_mm,
                    italic: p.italic,
                    align: "left".into(),
                    line_spacing: 170.0,
                    letter_spacing: p.letter_spacing,
                    width_mm: 0.0,
                });
                let b = if t.baseline.is_finite() { t.baseline } else { 0.0 };
                t.loops.iter().zip(&t.closed).map(|(l, c)| (l.iter().map(|q| [q[0], q[1] - b]).collect(), *c)).collect()
            })
            .collect(),
        FontSrc::Bytes(bytes) => {
            check_font(bytes)?;
            let mut face = Face::parse(bytes, 0).map_err(|e| e.to_string())?;
            set_weight(&mut face, p.bold);
            let slant = if p.italic && !face.is_italic() && !face.is_oblique() { SLANT } else { 0.0 };
            let s = p.height_mm / cap_height(&face);
            let kern = Kern::new(&face);
            let font = Font::new(face, kern, p.bold, &list.concat());
            list.iter()
                .map(|w| {
                    let mut polys = Vec::new();
                    for (g, gx) in font.lay(w, p.letter_spacing / s).glyphs {
                        if let Some(out) = font.outline(g, TOL_MM / s) {
                            polys.extend(group_glyph(out.into_iter().map(|r| r.into_iter().map(|q| [(q[0] + slant * q[1] + gx) * s, q[1] * s]).collect()).collect()));
                        }
                    }
                    let geoms: Vec<Multi> = polys.iter().map(|p| vec![p.clone()]).collect();
                    let merged = if geoms.len() > 1 { polyclip::run(Op::Union, &geoms).ok().filter(|m| !m.is_empty()) } else { None };
                    finish_raw(merged.unwrap_or(polys)).into_iter().map(|l| (l, true)).collect()
                })
                .collect()
        }
    };
    Ok(raw
        .into_iter()
        .map(|mut loops| {
            let inf = f64::INFINITY;
            let (x0, x1, lo, hi) = loops.iter().flat_map(|l| &l.0).fold((inf, -inf, inf, -inf), |m, q| (m.0.min(q[0]), m.1.max(q[0]), m.2.min(q[1]), m.3.max(q[1])));
            if loops.is_empty() {
                return Word::default();
            }
            loops.iter_mut().flat_map(|l| &mut l.0).for_each(|q| q[0] -= x0);
            Word { loops, width: x1 - x0, lo, hi }
        })
        .collect())
}

/// Flächen eines Zeichens → Linien (ohne doppelten Endpunkt, mindestens 3 Punkte), Lage bleibt
fn finish_raw(m: Multi) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for poly in m {
        for ring in poly {
            let mut r = ring;
            while r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            if r.len() >= 3 {
                out.push(r);
            }
        }
    }
    out
}

// ------------------------------------------------------------------ Formen und Gravur

/// Formen eines Textes, linke untere Ecke bei (x0, y0) in Welt-Pixeln (textShapes der App): eine Gruppe "text-…",
/// Bahn-Art `mode` (sonst „auf der Linie“), an jeder Form die Einstellungen als `textData`
pub fn text_shapes(p: &TextParams, t: &Traced, x0: f64, y0: f64, mode: Option<&str>, seed: &mut u64) -> Vec<Value> {
    let gid = format!("text-{}", new_id(seed));
    let data = p.to_json();
    t.loops
        .iter()
        .enumerate()
        .filter(|(_, l)| l.len() >= 2)
        .map(|(i, l)| {
            let pts: Vec<Pt> = l.iter().map(|q| Pt { x: x0 + q[0] * MM_TO_PX, y: y0 + q[1] * MM_TO_PX }).collect();
            let closed = t.closed.get(i).copied().unwrap_or(true);
            let mut s = polyline(seed, &pts, closed, mode.unwrap_or("on-line"));
            if let Some(o) = s.as_object_mut() {
                o.insert("groupId".into(), gid.clone().into());
                o.insert("textData".into(), data.clone());
            }
            s
        })
        .collect()
}

/// Text als Gravur der Generatoren (orn_text in src-ui/gglue.rs): geschlossene Linien als Fläche (Gerade/Ungerade),
/// Einzellinien-Schrift als Linien. {area, lines} wie OrnamentText
pub fn orn_text(t: &Traced) -> Value {
    if t.closed.iter().any(|c| !c) {
        let lines: Vec<Value> = t.loops.iter().enumerate().filter(|(_, l)| l.len() >= 2).map(|(i, l)| json!({ "pts": l, "closed": t.closed.get(i).copied().unwrap_or(true) })).collect();
        return json!({ "area": [], "lines": lines });
    }
    let rings: Vec<Multi> = t.loops.iter().filter(|l| l.len() >= 3).map(|l| vec![vec![l.clone()]]).collect();
    let area: Multi = match rings.len() {
        0 => Vec::new(),
        1 => rings.into_iter().flatten().collect(),
        _ => polyclip::run(Op::Xor, &rings).unwrap_or_default(),
    };
    json!({ "area": area, "lines": [] })
}

/// Einstellungen eines Anhänger-Textes (traceTextWithFont mit 10 mm, mittig, ohne Abstand; trace_plain/trace_orn der App)
pub fn plate_params(text: &str, font: &str, bold: bool, line_spacing: f64) -> TextParams {
    TextParams {
        text: text.into(),
        font: font.into(),
        height_mm: 10.0,
        bold,
        italic: false,
        align: "center".into(),
        line_spacing,
        letter_spacing: 0.0,
        width_mm: 0.0,
    }
}

/// eine Text-Gruppe der Zeichnung? (Doppelklick öffnet sie wieder; Text auf Pfad hat in der App ein eigenes Fenster)
pub fn is_text(s: &Value) -> bool {
    s.get("textData").is_some_and(|d| d.is_object()) && !s.get("textPath").is_some_and(|v| !v.is_null() && v != &Value::Bool(false))
}

/// `textData` einer Form als Einstellungen
pub fn params_of(s: &Value) -> TextParams {
    TextParams::from_json(s.get("textData").unwrap_or(&Value::Object(Map::new())))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Buchstaben, die einer Schrift fehlen, kommen aus Open Sans; was sie kennt, bleibt wie es war
    #[test]
    fn letters_a_font_does_not_know_are_not_left_out() {
        let b = font_bytes("creepster/Creepster-Regular.ttf");
        let f = Face::parse(&b, 0).unwrap();
        for text in ["ř", "ş", "ğ", "Ě", "İ"] {
            let c = text.chars().next().unwrap();
            assert!(f.glyph_index(c).is_none(), "{c} is in the font now");
            let p = plate_params(text, "Creepster", false, 170.0);
            let one = trace(FontSrc::Bytes(&b), &p).unwrap();
            assert!(!one.loops.is_empty() && one.width > 1.0, "{text}");
            // in der Mitte eines Worts: breiter als ohne den Buchstaben, auch in den anderen beiden Wegen
            let w = |t: &str| trace(FontSrc::Bytes(&b), &plate_params(t, "Creepster", false, 170.0)).unwrap();
            assert!(w(&format!("H{text}H")).loops.len() > w("H H").loops.len(), "{text}");
            assert!(trace_glyphs(&b, &p).unwrap().iter().all(|m| !m.is_empty()), "{text}");
            assert!(glyph_outlines(&b, &p).unwrap().0.iter().all(|l| !l.is_empty()), "{text}");
            assert!(!words(FontSrc::Bytes(&b), &p, &[text.to_string()]).unwrap()[0].loops.is_empty(), "{text}");
        }
        // „H“ der Ersatzschrift wäre so hoch wie das eigene: das große Ě ragt nur mit dem Häkchen darüber
        let h = trace(FontSrc::Bytes(&b), &plate_params("H", "Creepster", false, 170.0)).unwrap().height;
        let e = trace(FontSrc::Bytes(&b), &plate_params("Ě", "Creepster", false, 170.0)).unwrap().height;
        assert!(e > h && e < h * 1.6, "{h} {e}");
    }

    /// Schriftdatei aus public/fonts (die Tests laufen im Ordner native/)
    pub fn font_bytes(rel: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/fonts").join(rel)).unwrap()
    }

    fn params(text: &str) -> TextParams {
        TextParams { text: text.into(), ..TextParams::default() }
    }

    #[test]
    fn every_glyph_gives_closed_loops_and_o_has_a_hole() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        let t = trace(FontSrc::Bytes(&b), &params("CNC Craft 0123 ABOPQR aeg")).unwrap();
        assert!(t.loops.len() >= 22, "{}", t.loops.len());
        assert!(t.closed.iter().all(|&c| c) && t.loops.iter().all(|l| l.len() >= 3));
        // jede Linie geschlossen = kein doppelter Endpunkt, Anfang und Ende verbunden
        assert!(t.loops.iter().all(|l| l.first() != l.last()));
        let o = trace(FontSrc::Bytes(&b), &params("O")).unwrap();
        assert_eq!(o.loops.len(), 2, "O = außen + Loch");
        assert_eq!(o.holes, vec![false, true]);
        let (a0, a1) = (area(&o.loops[0]), area(&o.loops[1]));
        assert!(a0 > 0.0 && a1 < 0.0, "Gegenrichtung: {a0} {a1}");
        assert!(a0.abs() > a1.abs());
        // B: eine Fläche, zwei Löcher; i: zwei Flächen
        let bb = trace(FontSrc::Bytes(&b), &params("B")).unwrap();
        assert_eq!(bb.holes.iter().filter(|h| **h).count(), 2);
        let i = trace(FontSrc::Bytes(&b), &params("i")).unwrap();
        assert_eq!((i.loops.len(), i.holes.iter().any(|h| *h)), (2, false));
    }

    #[test]
    fn height_is_the_capital_height_and_origin_is_bottom_left() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        for h in [5.0, 20.0, 37.5] {
            let t = trace(FontSrc::Bytes(&b), &TextParams { height_mm: h, ..params("HE") }).unwrap();
            assert!((t.height - h).abs() < 0.01, "{h}: {}", t.height);
            let min = t.loops.iter().flatten().fold([f64::MAX; 2], |m, q| [m[0].min(q[0]), m[1].min(q[1])]);
            assert!(min[0].abs() < 1e-9 && min[1].abs() < 1e-9);
        }
        // zwei Zeilen: Zeilenabstand 170 % von 20 mm = 34 mm von Grundlinie zu Grundlinie
        let t = trace(FontSrc::Bytes(&b), &params("H\nH")).unwrap();
        assert!((t.height - 54.0).abs() < 0.01, "{}", t.height);
        // Fett macht die Striche breiter (variable Schrift, Gewicht 700), die Höhe bleibt
        let thin = trace(FontSrc::Bytes(&b), &params("I")).unwrap();
        let bold = trace(FontSrc::Bytes(&b), &TextParams { bold: true, ..params("I") }).unwrap();
        assert!(bold.width > thin.width * 1.2, "{} {}", bold.width, thin.width);
        assert!((bold.height - 20.0).abs() < 0.05);
        // Kursiv schräg: breiter, gleich hoch
        let it = trace(FontSrc::Bytes(&b), &TextParams { italic: true, ..params("I") }).unwrap();
        assert!(it.width > thin.width + 3.0 && (it.height - 20.0).abs() < 0.01);
    }

    #[test]
    fn curves_follow_the_tolerance() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        let t = trace(FontSrc::Bytes(&b), &TextParams { height_mm: 100.0, ..params("O") }).unwrap();
        // Mitte des äußeren Rings: alle Punkte etwa auf einer Ellipse – die Sehnen weichen höchstens TOL_MM ab
        let r = &t.loops[0];
        let n = r.len();
        assert!(n > 40, "{n}");
        let mut worst: f64 = 0.0;
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            worst = worst.max(((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt());
        }
        assert!(worst < 15.0, "Stücke zu lang: {worst}");
    }

    #[test]
    fn kerning_from_the_kern_table_changes_the_advance() {
        // Arvo hat nur die alte kern-Tabelle (kein GPOS)
        let b = font_bytes("arvo/Arvo-Regular.ttf");
        let face = Face::parse(&b, 0).unwrap();
        assert!(face.tables().gpos.is_none() && face.tables().kern.is_some());
        let kern = Kern::new(&face);
        let (a, v) = (face.glyph_index('A').unwrap(), face.glyph_index('V').unwrap());
        let k = kern.pair(&face, a, v);
        assert!(k < 0.0, "A-V wird enger: {k}");
        let font = Font { face: Face::parse(&b, 0).unwrap(), kern: Kern::new(&face), space: 0.0, sub: None };
        let plain = font.adv(Some(Glyph::Own(a))) + font.adv(Some(Glyph::Own(v)));
        assert!((font.measure("AV") - (plain + k)).abs() < 1e-9);
        // mit Buchstabenabstand schreibt die App Zeichen für Zeichen: keine Unterschneidung, Abstand nach jedem Zeichen
        assert!((font.lay("AV", 10.0).width - (plain + 20.0)).abs() < 1e-9);
        let p = TextParams { height_mm: 10.0, ..params("AV") };
        let t = trace(FontSrc::Bytes(&b), &p).unwrap();
        let s = 10.0 / cap_height(&face);
        let apart = trace(FontSrc::Bytes(&b), &TextParams { letter_spacing: 1e-9, ..p }).unwrap();
        assert!(((apart.width - t.width) - (-k * s)).abs() < 0.01, "{} {} {}", apart.width, t.width, -k * s);
        // GPOS (Merkmal „kern“): Barlow unterschneidet „AV“ ebenfalls
        let o = font_bytes("barlow/Barlow-Regular.ttf");
        let f2 = Face::parse(&o, 0).unwrap();
        let k2 = Kern::new(&f2);
        assert!(k2.gpos && k2.pair(&f2, f2.glyph_index('A').unwrap(), f2.glyph_index('V').unwrap()) < 0.0);
    }

    #[test]
    fn align_wrap_and_letter_spacing() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        let one = trace(FontSrc::Bytes(&b), &params("Hello world again")).unwrap();
        let wrapped = trace(FontSrc::Bytes(&b), &TextParams { width_mm: one.width * 0.7, ..params("Hello world again") }).unwrap();
        assert!(wrapped.height > one.height * 2.0 && wrapped.width <= one.width * 0.7 + 1e-6);
        let spaced = trace(FontSrc::Bytes(&b), &TextParams { letter_spacing: 2.0, ..params("HHH") }).unwrap();
        let tight = trace(FontSrc::Bytes(&b), &params("HHH")).unwrap();
        assert!((spaced.width - tight.width - 4.0).abs() < 0.01, "{} {}", spaced.width, tight.width);
        // rechtsbündig: die kurze Zeile endet rechts
        let r = trace(FontSrc::Bytes(&b), &TextParams { align: "right".into(), ..params("HHHH\nH") }).unwrap();
        let low_max_x = r.loops.iter().flatten().filter(|q| q[1] < 15.0).fold(0.0f64, |m, q| m.max(q[0]));
        assert!((low_max_x - r.width).abs() < 1.0, "{low_max_x} {}", r.width);
        // leer bleibt leer
        assert_eq!(trace(FontSrc::Bytes(&b), &params("  \n ")).unwrap(), Traced::default());
    }

    #[test]
    fn script_letters_that_overlap_are_merged() {
        // Schreibschrift: verbundene Buchstaben überlappen; vereinigt gibt es keine Linie innerhalb einer anderen Fläche
        let b = font_bytes("greatvibes/GreatVibes-Regular.ttf");
        let t = trace(FontSrc::Bytes(&b), &params("mmm")).unwrap();
        let outers: Vec<&Vec<[f64; 2]>> = t.loops.iter().zip(&t.holes).filter(|(_, h)| !**h).map(|(l, _)| l).collect();
        assert!(outers.len() < 3, "{} Außenkonturen", outers.len());
    }

    #[test]
    fn broken_font_is_an_error_not_a_panic() {
        assert!(check_font(b"not a font at all").is_err());
        assert!(trace(FontSrc::Bytes(b"\0\x01\0\0garbage"), &params("A")).is_err());
        assert!(trace(FontSrc::Bytes(&[]), &params("A")).is_err());
        // abgeschnittene Datei: Fehler oder leere/teilweise Linien, aber nie ein Absturz
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        for cut in [12, 300, b.len() / 3, b.len() - 7] {
            let _ = trace(FontSrc::Bytes(&b[..cut]), &params("AÖg"));
        }
    }

    #[test]
    fn single_line_font_gives_open_lines() {
        let t = trace(FontSrc::SingleLine, &params("CNC")).unwrap();
        assert!(!t.loops.is_empty() && t.closed.iter().any(|c| !c));
        assert!((t.height - 20.0).abs() < 0.5);
        let o = orn_text(&t);
        assert!(o["area"].as_array().unwrap().is_empty() && !o["lines"].as_array().unwrap().is_empty());
    }

    #[test]
    fn shapes_carry_the_settings_like_the_app() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        let p = TextParams { text: "Ok".into(), align: "center".into(), ..TextParams::default() };
        let t = trace(FontSrc::Bytes(&b), &p).unwrap();
        let mut seed = 9;
        let s = text_shapes(&p, &t, 100.0, 50.0, None, &mut seed);
        assert_eq!(s.len(), t.loops.len());
        let g = s[0]["groupId"].as_str().unwrap();
        assert!(g.starts_with("text-") && s.iter().all(|x| x["groupId"] == g));
        assert!(s.iter().all(|x| x["millingMode"] == "on-line" && x["closed"] == true && x["millingDepth"] == -2.0));
        assert_eq!(s[0]["textData"], p.to_json());
        let keys: Vec<&String> = s[0]["textData"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["text", "font", "heightMm", "bold", "italic", "align", "lineSpacing", "letterSpacing", "widthMm"]);
        let min = s.iter().flat_map(|x| x["points"].as_array().unwrap().iter()).fold([f64::MAX; 2], |m, q| [m[0].min(q["x"].as_f64().unwrap()), m[1].min(q["y"].as_f64().unwrap())]);
        assert!((min[0] - 100.0).abs() < 1e-9 && (min[1] - 50.0).abs() < 1e-9);
        assert!(is_text(&s[0]) && params_of(&s[0]) == p);
        let mut tp = s[0].clone();
        tp["textPath"] = json!({ "id": "x" });
        assert!(!is_text(&tp));
        // Vorgaben bei kaputten Werten, Grenzen wie im Fenster
        let q = TextParams::from_json(&json!({ "heightMm": 0.1, "lineSpacing": "x", "align": "middle", "font": "", "widthMm": -5 }));
        assert_eq!((q.height_mm, q.line_spacing, q.align.as_str(), q.font.as_str(), q.width_mm), (0.5, 170.0, "left", FALLBACK_FONT, 0.0));
    }

    #[test]
    fn engraving_area_is_even_odd() {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        let t = trace(FontSrc::Bytes(&b), &plate_params("O", FALLBACK_FONT, false, 140.0)).unwrap();
        let o = orn_text(&t);
        let area: Multi = serde_json::from_value(o["area"].clone()).unwrap();
        assert_eq!((area.len(), area[0].len()), (1, 2), "O = eine Fläche mit Loch");
    }
}
