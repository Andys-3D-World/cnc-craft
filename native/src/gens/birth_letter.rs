//! GEBURTSBUCHSTABE – Felder, Vorgaben und Grenzen wie src-ui/birth.rs (read(), DEF) + gens5.rs (bl_def, bl_load, bl_init,
//! bl_place). Aufteilung, Symbole und Motive aus core/src/birthletter.rs, „dicker machen“ mit joints.rs (offset_area).
//! `needed`, `normalize`, `into` und `build` stehen in birth.rs (Leptos-Datei, hier nicht einzubinden) und sind unten
//! Zeile für Zeile übernommen.
//! Schrift wie trace_area/trace_line der App (10 mm; Name und Buchstabe mittig 140 %, Daten als Einzellinie links 170 %),
//! hier aus der Schriftdatei (fontlib.rs/textshape.rs) statt im Browser. Datum wie Intl.DateTimeFormat (Tag, langer
//! Monatsname, Jahr) mit den Monatsnamen aus den Sprachdateien (nat.date.*).
//! Bis zu 3 eigene Bilder wie in der App (PNG, JPG, BMP, GIF, WebP über picture.rs, SVG über resvg): Seitenverhältnis in
//! die Aufteilung, jedes Bild mittig in sein Kästchen.
//! Aufs Bett wie bl_place: alles eine Gruppe in der Bettmitte; zuerst die Bilder (Füll-Ebene), Name als Gravur-Fläche,
//! Linien als Ritzlinien, Buchstabe als Schnitt.
use super::boxkit::{area_lines, hint};
use super::{check, num, take_bool, Ctx, Generator, ImgPlace, Layout, Line as GLine, Out, Part, XY};
use crate::birthletter::{divider_lines, fit_lines, icon_lines, layout_birth, Bx, LayoutInput, Line, Size};
use crate::fontlib::{self, Fail};
use crate::gcodesim::{mn, mx};
use crate::joints::offset_area;
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::polyclip::Multi;
use crate::textshape::{self, TextParams, FALLBACK_FONT};
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// höchstens so viele eigene Bilder (wie die App)
pub const MAX_PICS: usize = 3;

/// eigenes Bild: Name (höchstens 80 Zeichen), Seitenverhältnis Höhe/Breite, Bildpunkte für createImageShape
#[derive(Clone, Debug)]
pub struct Pic {
    pub name: String,
    pub ratio: f64,
    pub pic: Arc<crate::picture::Loaded>,
}

impl Pic {
    /// read_picture: Bild lesen (Fehler = None, die App meldet dann birth.imageFail)
    pub fn read(name: &str, bytes: &[u8]) -> Option<Pic> {
        let l = crate::picture::load_any(name, bytes).ok()?;
        let ratio = l.img.h as f64 / l.img.w as f64;
        Some(Pic { name: name.chars().take(80).collect(), ratio, pic: Arc::new(l) })
    }
}

pub const MOTIF_KINDS: [&str; 24] = [
    "heart", "star", "leaf", "flower", "butterfly", "cloud", "clover", "bear", "cat", "bunny", "dog", "fox", "owl", "penguin", "frog", "pig", "whale", "crown", "tulip", "mushroom", "apple", "strawberry", "sun",
    "drop",
];

/// Werte in der Reihenfolge von read() in birthLetterGen.ts (so werden sie gespeichert)
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub letter: String,
    pub letter_font: String,
    pub height: f64,
    pub margin: f64,
    pub bold: f64,
    pub name: String,
    pub name_font: String,
    pub name_size: f64,
    pub date: String,
    pub time: String,
    pub length: String,
    pub weight: String,
    pub feet: bool,
    pub info_size: f64,
    pub motifs: Vec<String>,
    pub motif_count: f64,
    pub motif_size: f64,
}

/// bl_def der App
pub fn defaults() -> Opts {
    Opts {
        letter: String::new(),
        letter_font: "Nunito".into(),
        height: 200.0,
        margin: 5.0,
        bold: 7.0,
        name: "Milo".into(),
        name_font: "Dancing Script".into(),
        name_size: 16.0,
        date: String::new(),
        time: String::new(),
        length: String::new(),
        weight: String::new(),
        feet: true,
        info_size: 4.0,
        motifs: vec!["heart".into(), "star".into(), "leaf".into()],
        motif_count: 14.0,
        motif_size: 9.0,
    }
}

/// höchstens n Zeichen (UTF-16 wie slice(0, n))
fn cut(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<u16>>())
}

impl Opts {
    /// im türkischen Programm wird aus einem kleinen i als Anfangsbuchstabe ein İ
    fn in_language(mut self, lang: &str) -> Opts {
        if lang == "tr" {
            let from = if self.letter.trim().is_empty() { &self.name } else { &self.letter };
            self.letter = crate::texts::upper(lang, &cut(from.trim(), 1));
        }
        self
    }
    /// wie read() im Fenster: Texte gekürzt, Motive in fester Reihenfolge, Anzahl gerundet (die Zahlen sind schon in den Grenzen)
    pub fn read(&self) -> Opts {
        Opts {
            letter: cut(self.letter.trim(), 1),
            name: cut(&self.name, 40),
            time: cut(&self.time, 20),
            length: cut(&self.length, 20),
            weight: cut(&self.weight, 20),
            motifs: MOTIF_KINDS.iter().filter(|m| self.motifs.iter().any(|x| x == *m)).map(|m| m.to_string()).collect(),
            motif_count: js_round(self.motif_count),
            ..self.clone()
        }
    }
    pub fn json(&self) -> Value {
        json!({
            "letter": self.letter, "letterFont": self.letter_font, "height": self.height, "margin": self.margin, "bold": self.bold,
            "name": self.name, "nameFont": self.name_font, "nameSize": self.name_size, "date": self.date, "time": self.time,
            "length": self.length, "weight": self.weight, "feet": self.feet, "infoSize": self.info_size, "motifs": self.motifs,
            "motifCount": self.motif_count, "motifSize": self.motif_size,
        })
    }
}

// ------------------------------------------------------------------ Datum

/// Tage seit 1970-01-01 → (Jahr, Monat 1–12, Tag)
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
/// (Jahr, Monat 1–12, Tag 1) → Tage seit 1970-01-01
fn days_of(y: i64, m: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// heute als `JJJJ-MM-TT` (bl_init: Datum = heute, wenn keins)
pub fn today() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (y, m, d) = civil(s.div_euclid(86_400));
    format!("{y}-{m:02}-{d:02}")
}

/// Datum `JJJJ-MM-TT` in der Sprache („12. März 2026“) wie date_text in gens5.rs (Intl, Tag + langer Monat + Jahr); sonst leer.
/// Wie `new Date(y, m − 1, d)`: zu große Tage/Monate laufen weiter, Jahre 0–99 sind 1900–1999
pub fn date_text(tx: &Texts, iso: &str) -> String {
    let b = iso.as_bytes();
    let ok = b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    if !ok {
        return String::new();
    }
    let (y, m, d): (i64, i64, i64) = (iso[0..4].parse().unwrap_or(0), iso[5..7].parse().unwrap_or(0), iso[8..10].parse().unwrap_or(0));
    let y = if (0..=99).contains(&y) { 1900 + y } else { y };
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let (y, m, d) = civil(days_of(y, m) + d - 1);
    let months = tx.t("nat.date.months");
    let name = months.split(',').nth((m - 1) as usize).unwrap_or("").trim().to_string();
    tx.tv("nat.date.long", &[("d", d.to_string()), ("m", name), ("y", y.to_string())])
}

// ------------------------------------------------------------------ Rechnung (birth.rs)

/// nachgezeichnete Schrift (traceArea / traceLine im alten Fenster)
#[derive(Clone, Debug, Default)]
pub struct Tr {
    pub area: Multi,
    pub lines: Vec<Line>,
    pub w: f64,
    pub h: f64,
}

/// fertiger Buchstabe (Built im alten Fenster)
#[derive(Clone, Debug)]
pub struct Built {
    pub letter: Multi,
    pub name_area: Multi,
    pub lines: Vec<Line>,
    /// (Nummer des Bilds, Kästchen)
    pub images: Vec<(usize, Bx)>,
    pub warnings: Vec<String>,
    pub w: f64,
    pub h: f64,
}

fn map_mp(m: &Multi, f: impl Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| f(q)).collect()).collect()).collect()
}

/// wie normalize(): links unten bei (0, 0), w/h = Breite/Höhe (nur Außenringe zählen)
pub fn normalize(area: &Multi, lines: &[Line]) -> (Multi, Vec<Line>, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut take = |[x, y]: XY| {
        x0 = mn(x0, x);
        x1 = mx(x1, x);
        y0 = mn(y0, y);
        y1 = mx(y1, y);
    };
    for p in area {
        for &q in &p[0] {
            take(q);
        }
    }
    for l in lines {
        for &q in &l.pts {
            take(q);
        }
    }
    if !x0.is_finite() {
        return (Vec::new(), Vec::new(), 0.0, 0.0);
    }
    let mv = |[x, y]: XY| [x - x0, y - y0];
    (map_mp(area, mv), lines.iter().map(|l| Line { closed: l.closed, pts: l.pts.iter().map(|&q| mv(q)).collect() }).collect(), x1 - x0, y1 - y0)
}

/// Geometrie aus (0 … w, 0 … h) ins Kästchen b, Seitenverhältnis bleibt
fn into(w: f64, h: f64, b: &Bx) -> impl Fn(XY) -> XY {
    let k = mn(b.w / w, b.h / h);
    let (ox, oy) = (b.x + (b.w - w * k) / 2.0, b.y + (b.h - h * k) / 2.0);
    move |[x, y]: XY| [ox + x * k, oy + y * k]
}

fn bx(v: &Value) -> Option<Bx> {
    serde_json::from_value(v.clone()).ok()
}

/// Ein Text, der nachgezeichnet sein muss: Schrift None = Einzellinie (Datum, Daten)
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Need {
    pub text: String,
    pub font: Option<String>,
    pub bold: bool,
}

/// alle Texte, die nachgezeichnet sein müssen – needed() in birth.rs
pub fn needed(o: &Opts, date_text: &str) -> Vec<Need> {
    let mut v = Vec::new();
    let letter = cut(
        &{
            let l = o.letter.trim();
            let n = o.name.trim();
            if !l.is_empty() {
                l.to_string()
            } else if !n.is_empty() {
                n.to_string()
            } else {
                "A".to_string()
            }
        },
        1,
    )
    .to_uppercase();
    v.push(Need { text: letter, font: Some(o.letter_font.clone()), bold: true });
    let name = o.name.trim();
    if !name.is_empty() {
        v.push(Need { text: name.to_string(), font: Some(o.name_font.clone()), bold: false });
    }
    if !date_text.is_empty() {
        v.push(Need { text: date_text.to_string(), font: None, bold: false });
    }
    for t in [&o.time, &o.length, &o.weight] {
        let t = t.trim();
        if !t.is_empty() {
            v.push(Need { text: t.to_string(), font: None, bold: false });
        }
    }
    v
}

/// build() aus birth.rs ohne eigene Bilder
#[cfg(test)]
pub fn build(o: &Opts, date_text: &str, get_tr: &dyn Fn(&Need) -> Tr) -> Option<Built> {
    build_pics(o, date_text, &[], get_tr)
}

/// build() aus birth.rs; `ratios` = Höhe/Breite der eigenen Bilder. None = kein Buchstabe (Einzellinien-Schrift oder leer)
pub fn build_pics(o: &Opts, date_text: &str, ratios: &[f64], get_tr: &dyn Fn(&Need) -> Tr) -> Option<Built> {
    let need = needed(o, date_text);
    let get = |i: usize| get_tr(&need[i]);
    let l = get(0);
    if l.area.is_empty() {
        return None;
    }
    let mut k = o.height / mx(1e-6, l.h);
    let mut letter = map_mp(&l.area, |[x, y]| [x * k, y * k]);
    if o.bold > 0.0 {
        let grown = normalize(&offset_area(&letter, o.height * o.bold / 100.0).ok()?, &[]);
        k = o.height / mx(1e-6, grown.3);
        letter = map_mp(&grown.0, |[x, y]| [x * k, y * k]);
    }
    let big_h = o.height;
    let mut at = 1;
    let name = if o.name.trim().is_empty() {
        None
    } else {
        at += 1;
        Some(get(at - 1))
    };
    let date = if date_text.is_empty() {
        None
    } else {
        at += 1;
        Some(get(at - 1))
    };
    let icon_h = big_h * 0.07;
    let text_h = big_h * o.info_size / 100.0;
    let mut defs: Vec<(&str, Option<Tr>)> = Vec::new();
    for (icon, t) in [("clock", &o.time), ("ruler", &o.length), ("scale", &o.weight)] {
        if !t.trim().is_empty() {
            at += 1;
            defs.push((icon, Some(get(at - 1))));
        }
    }
    if o.feet {
        defs.push(("feet", None));
    }
    let sizes: Vec<(f64, f64)> = defs
        .iter()
        .map(|(_, t)| {
            let tw = t.as_ref().map(|t| text_h * t.w / mx(1e-6, t.h)).unwrap_or(0.0);
            (mx(icon_h, tw), icon_h + if t.is_some() { text_h * 1.4 } else { 0.0 })
        })
        .collect();
    let input = LayoutInput {
        letter: letter.clone(),
        height: big_h,
        margin: o.margin,
        name_ratio: name.as_ref().map(|n| n.w / mx(1e-6, n.h)).unwrap_or(0.0),
        name_size: o.name_size,
        date_ratio: date.as_ref().map(|d| d.w / mx(1e-6, d.h)).unwrap_or(0.0),
        date_size: o.info_size * 1.1,
        infos: sizes.iter().map(|&(w, h)| Size { w, h }).collect(),
        images: ratios.iter().map(|&r| Some(r)).collect(),
        image_max: 42.0,
        motifs: if o.motifs.is_empty() { 0.0 } else { o.motif_count },
        motif_size: o.motif_size,
    };
    let lay = layout_birth(&input);
    let mut lines: Vec<Line> = Vec::new();
    let mut name_area: Multi = Vec::new();
    let moved = |ls: &[Line], f: &dyn Fn(XY) -> XY| -> Vec<Line> { ls.iter().map(|l| Line { closed: l.closed, pts: l.pts.iter().map(|&q| f(q)).collect() }).collect() };
    if let (Some(n), Some(b)) = (&name, bx(&lay["name"])) {
        let f = into(n.w, n.h, &b);
        name_area = map_mp(&n.area, &f);
        lines.extend(moved(&n.lines, &f));
    }
    if let (Some(d), Some(b)) = (&date, bx(&lay["date"])) {
        let f = into(d.w, d.h, &b);
        lines.extend(moved(&d.lines, &f));
    }
    if let Some(d) = bx(&lay["divider"]) {
        lines.extend(moved(&divider_lines(d.w, d.h), &|[x, y]| [x + d.x, y + d.y]));
    }
    if let Some(infos) = lay["infos"].as_array() {
        for (i, v) in infos.iter().enumerate() {
            let Some(b) = bx(v) else { continue };
            let s = b.w / sizes[i].0;
            let ih = icon_h * s;
            lines.extend(fit_lines(&icon_lines(defs[i].0), &Bx { x: b.x, y: b.y + b.h - ih, w: b.w, h: ih }));
            if let Some(t) = &defs[i].1 {
                let f = into(t.w, t.h, &Bx { x: b.x, y: b.y, w: b.w, h: text_h * s });
                lines.extend(moved(&t.lines, &f));
            }
        }
    }
    if let Some(ms) = lay["motifs"].as_array() {
        for (i, v) in ms.iter().enumerate() {
            if let Some(b) = bx(v) {
                lines.extend(fit_lines(&icon_lines(&o.motifs[i % o.motifs.len()]), &b));
            }
        }
    }
    let images: Vec<(usize, Bx)> = lay["images"].as_array().map(|a| a.iter().enumerate().filter_map(|(i, v)| bx(v).map(|b| (i, b))).collect()).unwrap_or_default();
    let warnings = lay["warnings"].as_array().map(|a| a.iter().filter_map(|w| w.as_str().map(String::from)).collect()).unwrap_or_default();
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &letter {
        for &[x, y] in &p[0] {
            x1 = mx(x1, x);
            y1 = mx(y1, y);
        }
    }
    Some(Built { letter, name_area, lines, images, warnings, w: x1, h: y1 })
}

/// f() im alten Fenster: eine Nachkommastelle, ohne „.0“
fn f1(v: f64) -> String {
    js_num(to_fixed(v, 1).parse::<f64>().unwrap_or(f64::NAN))
}

/// Bilder wie bl_place: genau ins Kästchen, Seitenverhältnis bleibt (Breite = kleinere Seite passend), mittig
pub fn image_places(b: &Built, pics: &[Pic]) -> Vec<ImgPlace> {
    b.images
        .iter()
        .filter_map(|(i, bx)| pics.get(*i).map(|p| (p, bx)))
        .map(|(p, bx)| {
            let iw = mn(bx.w, bx.h / p.ratio);
            let ih = iw * p.ratio;
            ImgPlace { part: 0, name: p.name.clone(), pic: p.pic.clone(), w: iw, x: bx.x + (bx.w - iw) / 2.0, y: bx.y + (bx.h - ih) / 2.0, mask: None }
        })
        .collect()
}

/// Teil wie bl_place (Bilder kommen über `image_places` dazu): Name als Gravur-Fläche, Linien (mind. 2 Punkte) als Ritzlinien, dann der Buchstabe
pub fn part_of(b: &Built, label: &str) -> Part {
    let mut lines: Vec<GLine> = area_lines(&b.name_area, [0.0, 0.0]).into_iter().map(|l| GLine { mode: "engraveArea", ..l }).collect();
    for l in b.lines.iter().filter(|l| l.pts.len() >= 2) {
        lines.push(GLine { pts: l.pts.clone(), closed: l.closed, mode: "engrave" });
    }
    lines.extend(area_lines(&b.letter, [0.0, 0.0]));
    Part { lines, label: label.chars().take(40).collect() }
}

// ------------------------------------------------------------------ Schrift (trace_area / trace_line)

/// Text als Fläche (Gerade/Ungerade) oder – bei Einzellinien-Schrift – als Linien, links unten bei 0 (trace_area)
fn trace_area(text: &str, font: &str, bold: bool) -> Result<(Tr, bool), Fail> {
    let (v, missing) = fontlib::plate_text(text, font, bold, 140.0)?;
    let area: Multi = serde_json::from_value(v["area"].clone()).unwrap_or_default();
    let lines: Vec<Line> = serde_json::from_value(v["lines"].clone()).unwrap_or_default();
    let (area, lines, w, h) = normalize(&area, &lines);
    Ok((Tr { area, lines, w, h }, missing))
}
/// Einzellinien-Text (Datum, Daten) als Linien (trace_line: 10 mm, links, 170 %)
fn trace_line(text: &str) -> Tr {
    let p = TextParams { text: text.into(), font: textshape::SINGLE_LINE_FONT.into(), height_mm: 10.0, align: "left".into(), line_spacing: 170.0, ..TextParams::default() };
    let t = fontlib::trace(&p, true).map(|t| t.0).unwrap_or_default();
    let lines: Vec<Line> = t.loops.iter().enumerate().map(|(i, l)| Line { pts: l.clone(), closed: t.closed.get(i).copied().unwrap_or(false) }).collect();
    let (area, lines, w, h) = normalize(&Vec::new(), &lines);
    Tr { area, lines, w, h }
}

pub struct BirthLetter {
    pub o: Opts,
    /// Datum beim ersten Zeigen auf heute setzen (bl_init), wenn keins gespeichert ist
    fresh: bool,
    cache: RefCell<HashMap<Need, (Tr, bool)>>,
    /// eigene Bilder (werden wie in der App nicht gespeichert)
    pub pics: Vec<Pic>,
    /// zählt jede Änderung der Bilder (für die zwischengespeicherte Rechnung)
    pic_rev: u64,
    /// letztes Bild konnte nicht gelesen werden
    pic_fail: bool,
    /// Bilder der letzten Rechnung
    placed: RefCell<Vec<ImgPlace>>,
}

impl Default for BirthLetter {
    fn default() -> Self {
        BirthLetter { o: defaults(), fresh: true, cache: RefCell::new(HashMap::new()), pics: Vec::new(), pic_rev: 0, pic_fail: false, placed: RefCell::new(Vec::new()) }
    }
}

impl BirthLetter {
    /// Bild an Platz `slot` (oder hinten dran) aus einer Datei; die Stelle zählt wie vorher vor dem Lesen
    fn pick_picture(&mut self, slot: usize) {
        let exts: Vec<String> = crate::import::dialog_exts(&["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "svg"]);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("", &list).pick_file() else { return };
        let i = slot.min(self.pics.len());
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ok = std::fs::metadata(&p).map(|m| m.len() <= crate::import::MAX_FILE).unwrap_or(false);
        match ok.then(|| std::fs::read(&p).ok()).flatten().and_then(|b| Pic::read(&name, &b)) {
            Some(pic) => {
                self.set_pic(i, pic);
                self.pic_fail = false;
            }
            None => self.pic_fail = true,
        }
    }

    /// Bild an Stelle `i` setzen (bis zu MAX_PICS; `i` = Anzahl hängt an)
    pub fn set_pic(&mut self, i: usize, pic: Pic) {
        if i < self.pics.len() {
            self.pics[i] = pic;
        } else if self.pics.len() < MAX_PICS {
            self.pics.push(pic);
        }
        self.pic_rev += 1;
    }

    fn traced(&self, n: &Need) -> Result<(Tr, bool), Fail> {
        if let Some(hit) = self.cache.borrow().get(n) {
            return Ok(hit.clone());
        }
        let r = match &n.font {
            Some(f) => trace_area(&n.text, f, n.bold)?,
            None => (trace_line(&n.text), false),
        };
        let mut c = self.cache.borrow_mut();
        if c.len() > 100 {
            c.clear();
        }
        c.insert(n.clone(), r.clone());
        Ok(r)
    }

    /// rechnen mit einer Quelle für die Texte (für die Tests auch feste Umrisse)
    pub fn build_with(&self, c: &Ctx, get: &dyn Fn(&Need) -> Tr, mut warn: Vec<String>) -> Out {
        let tx = c.tx;
        let o = self.o.read().in_language(&tx.lang);
        let dt = date_text(tx, &o.date);
        let ratios: Vec<f64> = self.pics.iter().map(|p| p.ratio).collect();
        self.placed.borrow_mut().clear();
        let Some(b) = build_pics(&o, &dt, &ratios, get) else {
            warn.push(tx.t("birth.warnLetter"));
            return Out { warn, ..Default::default() };
        };
        *self.placed.borrow_mut() = image_places(&b, &self.pics);
        warn.extend(b.warnings.iter().map(|w| tx.t(w)));
        let label = if o.name.trim().is_empty() { tx.t("birth.title") } else { o.name.trim().to_string() };
        Out {
            parts: vec![part_of(&b, &label)],
            layout: Layout::Offset([c.bed[0] / 2.0 - b.w / 2.0, c.bed[1] / 2.0 - b.h / 2.0]),
            info: vec![tx.tv("birth.info", &[("w", f1(b.w)), ("h", f1(b.h))])],
            warn,
            done: tx.tv("birth.done", &[("w", f1(b.w)), ("h", f1(b.h))]),
        }
    }
}

impl Generator for BirthLetter {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie birth.rs der App: helles Holz, Gravur dunkel
        use super::look::*;
        Look::of(Paint::wood().fill(egui::Color32::from_rgb(0xe6, 0xc9, 0xa0), WOOD_EDGE).lines(BURN, BURN))
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Last
    }
    /// birth_letter_gen_open der App: pics = editImages().slice(0, 3) – beim Bearbeiten die Bilder des alten Laufs, sonst keine
    fn edit_images(&mut self, pics: &[(String, Vec<u8>)]) {
        self.pics = pics.iter().take(MAX_PICS).filter_map(|(n, b)| Pic::read(n, b)).collect();
        self.pic_rev += 1;
        self.pic_fail = false;
    }
    fn key(&self) -> &'static str {
        "birth"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_birth"
    }
    fn title_key(&self) -> &'static str {
        "birth.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("birth.desc")
    }
    fn place_key(&self) -> &'static str {
        "birth.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
        self.fresh = true;
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        for (k, v) in [
            ("letter", &mut o.letter),
            ("letterFont", &mut o.letter_font),
            ("name", &mut o.name),
            ("nameFont", &mut o.name_font),
            ("date", &mut o.date),
            ("time", &mut o.time),
            ("length", &mut o.length),
            ("weight", &mut o.weight),
        ] {
            if let Some(x) = s.get(k).and_then(|x| x.as_str()) {
                *v = cut(x, 60);
            }
        }
        // bl_load (Zahlen ≥ 0), danach die Grenzen von read() im Fenster
        super::take_num_clamped(&s, "height", &mut o.height, 60.0, 1500.0, false);
        super::take_num_clamped(&s, "margin", &mut o.margin, 1.0, 50.0, false);
        super::take_num_clamped(&s, "bold", &mut o.bold, 0.0, 25.0, false);
        super::take_num_clamped(&s, "nameSize", &mut o.name_size, 5.0, 40.0, false);
        super::take_num_clamped(&s, "infoSize", &mut o.info_size, 1.0, 15.0, false);
        super::take_num_clamped(&s, "motifCount", &mut o.motif_count, 0.0, 60.0, false);
        super::take_num_clamped(&s, "motifSize", &mut o.motif_size, 3.0, 60.0, false);
        take_bool(&s, "feet", &mut o.feet);
        if let Some(a) = s.get("motifs").and_then(|m| m.as_array()) {
            o.motifs = a.iter().filter_map(|x| x.as_str()).filter(|x| MOTIF_KINDS.contains(x)).map(String::from).collect();
        }
    }
    fn save(&self) -> String {
        self.o.read().json().to_string()
    }
    fn cache_key(&self) -> String {
        format!("{}|pics {}", self.save(), self.pic_rev)
    }
    fn images(&self) -> Vec<ImgPlace> {
        self.placed.borrow().clone()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        if self.fresh {
            self.fresh = false;
            if self.o.date.is_empty() {
                self.o.date = today();
            }
        }
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "text");
        super::text(ui, tx.t("birth.name"), &mut o.name, 40);
        ui.label(tx.t("birth.nameFont"));
        crate::textwin::font_combo(ui, tx, "bl-name", &mut o.name_font);
        ui.end_row();
        num(ui, tx.t("birth.nameSize"), &mut o.name_size, 5.0, 40.0, 1.0, "%");
        super::form::card(ui, c.tx, "shape");
        ui.label(tx.t("birth.letter"));
        super::form::right(ui, |ui| ui.add_sized([60.0, super::form::FIELD_H], crate::theme::line(&mut o.letter).char_limit(1).hint_text(tx.t("birth.letterAuto"))));
        ui.end_row();
        ui.label(tx.t("birth.letterFont"));
        crate::textwin::font_combo(ui, tx, "bl-letter", &mut o.letter_font);
        ui.end_row();
        num(ui, tx.t("birth.height"), &mut o.height, 60.0, 1500.0, 1.0, "mm");
        num(ui, tx.t("birth.bold"), &mut o.bold, 0.0, 25.0, 0.5, "%");
        num(ui, tx.t("birth.margin"), &mut o.margin, 1.0, 50.0, 0.5, "mm");
        super::form::card(ui, c.tx, "data");
        ui.label(tx.t("birth.date"));
        ui.add_sized([super::form::COL, super::form::FIELD_H], crate::theme::line(&mut o.date).char_limit(10).hint_text(tx.t("nat.date.iso")));
        ui.end_row();
        for (k, ph, v) in [("birth.time", "birth.timePh", &mut o.time), ("birth.length", "birth.lengthPh", &mut o.length), ("birth.weight", "birth.weightPh", &mut o.weight)] {
            ui.label(tx.t(k));
            ui.add_sized([super::form::COL, super::form::FIELD_H], crate::theme::line(v).char_limit(40).hint_text(tx.t(ph)));
            ui.end_row();
        }
        check(ui, tx.t("birth.feet"), &mut o.feet);
        num(ui, tx.t("birth.infoSize"), &mut o.info_size, 1.0, 15.0, 0.5, "%");
        // eigene Bilder: Knopf je Platz (der nächste freie erscheint), Name, ✕ zum Entfernen
        super::form::card_named(ui, tx.t("birth.images"), "image");
        for i in 0..MAX_PICS.min(self.pics.len() + 1) {
            let mut pick = false;
            let mut drop = false;
            ui.horizontal(|ui| {
                pick = ui.button(tx.tv("birth.imageLoad", &[("n", (i + 1).to_string())])).clicked();
                if self.pics.len() > i && ui.button("✕").clicked() {
                    drop = true;
                }
            });
            let name = self.pics.get(i).map(|p| crate::simtab::clean_line(&p.name)).unwrap_or_default();
            ui.add(egui::Label::new(egui::RichText::new(name).color(crate::theme::MUTED).small()).truncate());
            ui.end_row();
            if pick {
                self.pick_picture(i);
            }
            if drop {
                self.pics.remove(i);
                self.pic_rev += 1;
            }
        }
        if self.pic_fail {
            super::form::note(ui, tx.t("birth.imageFail"), crate::theme::WARNING, false);
        }
        hint(ui, tx.t("birth.imagesHint"));
        let o = &mut self.o;
        super::form::card_named(ui, tx.t("birth.motifs"), "sparkle");
        super::form::wide(ui, "motifs", |ui| ui.horizontal_wrapped(|ui| {
            for m in MOTIF_KINDS {
                let mut on = o.motifs.iter().any(|x| x == m);
                if crate::controls::check(ui, &mut on, super::name_of(tx, "birth.motif.", m)).changed() {
                    o.motifs.retain(|x| x != m);
                    if on {
                        o.motifs.push(m.to_string());
                    }
                }
            }
        }));
        num(ui, tx.t("birth.motifCount"), &mut o.motif_count, 0.0, 60.0, 1.0, "");
        num(ui, tx.t("birth.motifSize"), &mut o.motif_size, 3.0, 60.0, 0.5, "mm");
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let o = self.o.read().in_language(&tx.lang);
        let dt = date_text(tx, &o.date);
        let mut got: HashMap<Need, Tr> = HashMap::new();
        let mut warn = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for n in needed(&o, &dt) {
            match self.traced(&n) {
                Ok((t, m)) => {
                    if let (true, Some(f)) = (m, &n.font) {
                        if !missing.contains(f) {
                            missing.push(f.clone());
                        }
                    }
                    got.insert(n, t);
                }
                Err(e) => {
                    warn.push(match e {
                        Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                        _ => tx.t("nat.fontsMissing"),
                    });
                    return Out { warn, ..Default::default() };
                }
            }
        }
        for f in missing {
            warn.push(tx.tv("text.fontMissing", &[("font", f), ("fallback", FALLBACK_FONT.into())]));
        }
        self.build_with(c, &|n| got.get(n).cloned().unwrap_or_default(), warn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 500.0], mode: "laser", tool_d: None }
    }

    /// feste Umrisse statt der Schrift: Buchstabe = Quadrat als Fläche, Name = Rechteck mit Loch, Daten = Zickzack-Linie
    fn fixed(n: &Need) -> Tr {
        match &n.font {
            Some(_) if n.bold => {
                let l = vec![vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0], [0.0, 0.0]]];
                Tr { area: vec![l], lines: Vec::new(), w: 100.0, h: 100.0 }
            }
            Some(_) => {
                let w = 8.0 * n.text.chars().count() as f64;
                let a = vec![vec![[0.0, 0.0], [w, 0.0], [w, 10.0], [0.0, 10.0], [0.0, 0.0]], vec![[2.0, 2.0], [2.0, 8.0], [4.0, 8.0], [4.0, 2.0], [2.0, 2.0]]];
                Tr { area: vec![a], lines: Vec::new(), w, h: 10.0 }
            }
            None => {
                let w = 6.0 * n.text.chars().count() as f64;
                Tr { area: Vec::new(), lines: vec![Line { pts: vec![[0.0, 0.0], [w / 2.0, 10.0], [w, 0.0]], closed: false }], w, h: 10.0 }
            }
        }
    }

    #[test]
    fn defaults_limits_and_read_like_the_app_window() {
        let mut g = BirthLetter::default();
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!(
            s,
            json!({ "letter": "", "letterFont": "Nunito", "height": 200.0, "margin": 5.0, "bold": 7.0, "name": "Milo", "nameFont": "Dancing Script",
                "nameSize": 16.0, "date": "", "time": "", "length": "", "weight": "", "feet": true, "infoSize": 4.0, "motifs": ["heart", "star", "leaf"],
                "motifCount": 14.0, "motifSize": 9.0 })
        );
        g.load(r#"{"height":10,"bold":99,"motifCount":7.6,"motifs":["butterfly","x","heart"],"letter":"  qz","time":"123456789012345678901234","feet":false,"margin":-2}"#);
        let r = g.o.read();
        assert_eq!((r.height, r.bold, r.motif_count, r.margin, r.feet), (60.0, 25.0, 8.0, 5.0, false));
        // Motive in fester Reihenfolge, Buchstabe = erstes Zeichen, Daten höchstens 20 Zeichen
        assert_eq!((r.motifs.clone(), r.letter.as_str(), r.time.chars().count()), (vec!["heart".to_string(), "butterfly".to_string()], "q", 20));
    }

    #[test]
    fn dates_like_intl_in_every_language() {
        let want = [
            ("de", "12. März 2026"),
            ("en", "March 12, 2026"),
            ("fr", "12 mars 2026"),
            ("es", "12 de marzo de 2026"),
            ("it", "12 marzo 2026"),
            ("nl", "12 maart 2026"),
            ("pl", "12 marca 2026"),
        ];
        for (l, w) in want {
            assert_eq!(date_text(&Texts::new(l), "2026-03-12"), w);
        }
        let en = Texts::new("en");
        // wie new Date(): Überlauf läuft weiter, Unsinn bleibt leer
        assert_eq!(date_text(&en, "2026-02-30"), "March 2, 2026");
        assert_eq!(date_text(&en, "2025-13-01"), "January 1, 2026");
        assert_eq!(date_text(&en, "2024-02-29"), "February 29, 2024");
        assert_eq!((date_text(&en, "12.03.2026"), date_text(&en, "")), (String::new(), String::new()));
        let t = today();
        assert!(t.len() == 10 && !date_text(&en, &t).is_empty());
        assert_eq!((civil(0), civil(days_of(2000, 3))), ((1970, 1, 1), (2000, 3, 1)));
    }

    #[test]
    fn build_follows_birth_rs_with_fixed_outlines() {
        let tx = Texts::new("en");
        let mut o = defaults();
        o.date = "2026-03-12".into();
        o.time = "6:33".into();
        o.weight = "3.2 kg".into();
        let dt = date_text(&tx, &o.date);
        let need = needed(&o, &dt);
        // Buchstabe = erstes Zeichen des Namens, groß, fett in der Buchstaben-Schrift; dann Name, Datum, Uhrzeit, Gewicht
        assert_eq!(need.iter().map(|n| (n.text.as_str(), n.font.is_some(), n.bold)).collect::<Vec<_>>(), [
            ("M", true, true),
            ("Milo", true, false),
            ("March 12, 2026", false, false),
            ("6:33", false, false),
            ("3.2 kg", false, false)
        ]);
        let b = build(&o, &dt, &fixed).unwrap();
        // dicker gemacht und wieder auf 200 mm Höhe gebracht
        assert!((b.h - 200.0).abs() < 1e-9, "{}", b.h);
        let plain = build(&Opts { bold: 0.0, ..o.clone() }, &dt, &fixed).unwrap();
        assert_eq!(plain.letter, vec![vec![vec![[0.0, 0.0], [200.0, 0.0], [200.0, 200.0], [0.0, 200.0], [0.0, 0.0]]]]);
        // die Aufteilung ist layout_birth mit genau diesen Größen
        let lay = layout_birth(&LayoutInput {
            letter: plain.letter.clone(),
            height: 200.0,
            margin: 5.0,
            name_ratio: 32.0 / 10.0,
            name_size: 16.0,
            date_ratio: fixed(&need[2]).w / 10.0,
            date_size: 4.0 * 1.1,
            infos: vec![
                Size { w: 14.0f64.max(8.0 * 24.0 / 10.0), h: 14.0 + 8.0 * 1.4 },
                Size { w: 14.0f64.max(8.0 * 36.0 / 10.0), h: 14.0 + 8.0 * 1.4 },
                Size { w: 14.0, h: 14.0 },
            ],
            images: Vec::new(),
            image_max: 42.0,
            motifs: 14.0,
            motif_size: 9.0,
        });
        let nb = bx(&lay["name"]).expect("Platz für den Namen");
        let f = into(32.0, 10.0, &nb);
        assert_eq!(plain.name_area, map_mp(&fixed(&need[1]).area, &f));
        // die Linien beginnen mit dem Datum in seinem Kästchen
        let db = bx(&lay["date"]).expect("Platz für das Datum");
        let fd = into(fixed(&need[2]).w, 10.0, &db);
        assert_eq!(plain.lines[0].pts, fixed(&need[2]).lines[0].pts.iter().map(|&q| fd(q)).collect::<Vec<_>>());
        let warnings: Vec<String> = lay["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_string()).collect();
        assert_eq!(plain.warnings, warnings);
        // Einzellinien-Schrift für den Buchstaben: keiner
        assert!(build(&o, &dt, &|n| if n.bold { Tr::default() } else { fixed(n) }).is_none());
        // als Teil: Name graviert, Linien geritzt, Buchstabe geschnitten; in der Bettmitte
        let mut g = BirthLetter::default();
        g.o = Opts { bold: 0.0, ..o };
        let out = g.build_with(&ctx(&tx), &fixed, Vec::new());
        let p = &out.parts[0];
        assert_eq!(p.label, "Milo");
        assert_eq!(p.lines.iter().filter(|l| l.mode == "engraveArea").count(), 2);
        assert_eq!(p.lines.iter().filter(|l| l.mode == "engrave").count(), plain.lines.iter().filter(|l| l.pts.len() >= 2).count());
        assert_eq!(p.lines.last().unwrap().mode, "outside");
        assert_eq!(out.layout, Layout::Offset([300.0 - 100.0, 250.0 - 100.0]));
        assert_eq!(out.done, tx.tv("birth.done", &[("w", "200".into()), ("h", "200".into())]));
    }

    /// eigene Bilder wie bl_place: Seitenverhältnis in die Aufteilung, Bild genau ins Kästchen (mittig), aufs Bett
    /// zuerst, Füll-Ebene, gleiche Gruppe und `source` wie der Buchstabe
    #[test]
    fn pictures_go_into_their_boxes_like_bl_place() {
        let tx = Texts::new("en");
        let mut g = BirthLetter::default();
        g.o.bold = 0.0;
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="40"><rect width="20" height="40" fill="black"/></svg>"#;
        let p = Pic::read("tall.svg", svg).unwrap();
        assert_eq!((p.ratio, p.pic.img.w, p.pic.img.h), (2.0, 800, 1600));
        g.set_pic(5, p.clone());
        g.set_pic(1, p.clone());
        g.set_pic(0, Pic { name: "x".repeat(100), ..p.clone() });
        assert_eq!((g.pics.len(), g.pics[0].name.chars().count(), g.pics[0].ratio), (2, 100, 2.0));
        g.pics[0] = Pic::read(&format!("{}.svg", "x".repeat(100)), svg).unwrap();
        assert_eq!(g.pics[0].name.chars().count(), 80);
        let out = g.build_with(&ctx(&tx), &fixed, Vec::new());
        let o = g.o.read();
        let b = build_pics(&o, &date_text(&tx, &o.date), &[2.0, 2.0], &fixed).unwrap();
        assert_eq!(b.images.len(), 2, "beide Bilder haben Platz");
        let imgs = g.images();
        for (im, (_, bx)) in imgs.iter().zip(&b.images) {
            let iw = bx.w.min(bx.h / 2.0);
            assert_eq!((im.w, im.x, im.y), (iw, bx.x + (bx.w - iw) / 2.0, bx.y + (bx.h - iw * 2.0) / 2.0));
        }
        let mut seed = 9;
        let (shapes, sources) = super::super::place_all(&out, &imgs, [600.0, 500.0], super::super::Lay { cut: Some("cut"), mark: Some("cut"), eng: Some("cut") }, Some("fill"), "birth", &mut seed);
        assert_eq!(sources.len(), 2);
        assert_eq!((shapes[0]["type"].as_str(), shapes[1]["type"].as_str(), shapes[2]["type"].as_str()), (Some("image"), Some("image"), Some("polyline")));
        let keys: Vec<&str> = shapes[0].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "type", "points", "x", "y", "w", "h", "rotation", "millingMode", "millingDepth", "source", "img", "laserLayerId", "groupId"]);
        assert_eq!((shapes[0]["laserLayerId"].as_str(), shapes[0]["source"].as_str()), (Some("fill"), Some("Milo")));
        assert!(shapes.iter().all(|s| s["groupId"] == shapes[0]["groupId"]));
        // Ecke unten links = Kästchen + Bettmitte-Verschiebung (Layout::Offset), Welt-Pixel
        let Layout::Offset(d) = out.layout else { panic!() };
        assert_eq!(shapes[0]["points"][0]["x"].as_f64(), Some((imgs[0].x + d[0]) * 2.0));
        assert_eq!(shapes[0]["img"]["pw"], json!(800));
        // ohne Bilder: keine
        g.pics.clear();
        g.build_with(&ctx(&tx), &fixed, Vec::new());
        assert!(g.images().is_empty());
    }

    #[test]
    fn default_builds_from_the_fonts_and_texts_exist() {
        let tx = Texts::new("en");
        let mut g = BirthLetter::default();
        g.o.date = "2026-03-12".into();
        let o = g.build(&ctx(&tx));
        assert!(o.ok(), "{:?}", o.warn);
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "engraveArea") && o.parts[0].lines.iter().any(|l| l.mode == "engrave"));
        g.o.letter_font = crate::textshape::SINGLE_LINE_FONT.into();
        let x = g.build(&ctx(&tx));
        assert!(!x.ok() && x.warn.contains(&tx.t("birth.warnLetter")));
        let mut keys: Vec<String> = ["birth.title", "birth.desc", "birth.name", "birth.nameFont", "birth.nameSize", "birth.letter", "birth.letterAuto", "birth.letterFont",
            "birth.height", "birth.bold", "birth.margin", "birth.date", "birth.time", "birth.timePh", "birth.length", "birth.lengthPh", "birth.weight", "birth.weightPh",
            "birth.feet", "birth.infoSize", "birth.motifs", "birth.motifCount", "birth.motifSize", "birth.info", "birth.warnName", "birth.warnDate", "birth.warnImage",
            "birth.warnInfo", "birth.warnLetter", "birth.place", "birth.done", "nat.date.months", "nat.date.long", "nat.date.iso", "birth.images", "birth.imageLoad", "birth.imageFail", "birth.imagesHint"]
            .map(String::from)
            .to_vec();
        keys.extend(MOTIF_KINDS.iter().map(|m| [format!("birth.motif.{m}"), format!("form.{m}")].into_iter().find(|k| tx.has_key(k)).unwrap_or_default()));
        assert!(super::super::boxkit::missing(&keys).is_empty(), "{:?}", super::super::boxkit::missing(&keys));
        // zwölf Monatsnamen in jeder Sprache
        for (l, _) in crate::texts::LANGS {
            assert_eq!(Texts::new(l).t("nat.date.months").split(',').count(), 12, "{l}");
        }
    }
}
