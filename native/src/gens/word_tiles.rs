//! WORTPLÄTTCHEN-ANHÄNGER – Felder, Vorgaben und Grenzen wie src-ui/wt.rs (read(), DEF) + gens4.rs (wt_def, wt_load,
//! wt_place), Anordnung und Platten aus core/src/wordtiles.rs (`run`). Die Gravuren der Plättchen und des Fußteils
//! (Punkt-Tabellen, `wanted`, `marks`, `tile_outline`) stehen in wt.rs, einer Leptos-Datei, die hier nicht eingebunden werden
//! kann – sie sind unten Zeile für Zeile übernommen (nur reine Rechnung mit fit_text/motif/round_rect aus ornament.rs).
//! Texte wie trace_plain der App (10 mm, mittig, 140 %), hier aus der Schriftdatei (fontlib.rs) statt im Browser.
//! Lage wie wt_place: Grundplatte links unten (10 | 10), Rahmen daneben (oder darüber, wenn das Bett zu schmal ist),
//! Plättchen einzeln im Raster daneben; Hilfslinien der Plättchen auf der Grundplatte -0,2 mm.
use super::boxkit::{area_lines, hint};
use super::{num, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::fontlib::{self, Fail};
use crate::jsmath::{js_num, to_fixed};
use crate::nameconnect::{bounds, union, Bounds};
use crate::ornament::{fit_text, motif, round_rect, OrnamentText};
use crate::polyclip::Multi;
use crate::textshape::FALLBACK_FONT;
use crate::wordtiles::{run, Job, WordTileOptions, MORE};
use eframe::egui;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

const HEART: &str = "♥";
const SHAPES: [&str; 2] = ["round", "rect"];
/// Reihenfolge in der Auswahl wie im Fenster
const POINT_TABLES: [&str; 3] = ["en", "de", "none"];
/// Punktwerte wie POINTS in wordTiles.ts (wt.rs)
const POINTS_DE: [(&str, u32); 29] = [
    ("A", 1), ("B", 3), ("C", 4), ("D", 1), ("E", 1), ("F", 4), ("G", 2), ("H", 2), ("I", 1), ("J", 6), ("K", 4), ("L", 2), ("M", 3), ("N", 1),
    ("O", 2), ("P", 4), ("Q", 10), ("R", 1), ("S", 1), ("T", 1), ("U", 1), ("V", 6), ("W", 3), ("X", 8), ("Y", 10), ("Z", 3), ("Ä", 6), ("Ö", 8), ("Ü", 6),
];
const POINTS_EN: [(&str, u32); 26] = [
    ("A", 1), ("B", 3), ("C", 3), ("D", 2), ("E", 1), ("F", 4), ("G", 2), ("H", 4), ("I", 1), ("J", 8), ("K", 5), ("L", 1), ("M", 3), ("N", 1),
    ("O", 1), ("P", 3), ("Q", 10), ("R", 1), ("S", 1), ("T", 1), ("U", 1), ("V", 4), ("W", 4), ("X", 8), ("Y", 4), ("Z", 10),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub words: String,
    pub line1: String,
    pub line2: String,
    pub tile_font: String,
    pub foot_font: String,
    pub shape: String,
    pub d: f64,
    pub frame: f64,
    pub footer: f64,
    pub hole_d: f64,
    pub points: String,
    pub separate: bool,
    /// Würfel-Zahl (0 = beste Anordnung)
    pub seed: f64,
}

/// wt_def der App
pub fn defaults() -> Opts {
    Opts {
        words: "<3 Don\n<3 Riley\nElesha".into(),
        line1: "The Carrs".into(),
        line2: "2026".into(),
        tile_font: "Open Sans".into(),
        foot_font: "Great Vibes".into(),
        shape: "round".into(),
        d: 90.0,
        frame: 4.0,
        footer: 30.0,
        hole_d: 4.0,
        points: "en".into(),
        separate: true,
        seed: 0.0,
    }
}

fn points(table: &str, ch: &str) -> Option<u32> {
    let l: &[(&str, u32)] = match table {
        "de" => &POINTS_DE,
        "en" => &POINTS_EN,
        _ => return None,
    };
    l.iter().find(|(c, _)| *c == ch).map(|(_, n)| *n).filter(|n| *n > 0)
}

/// Ein Text, der nachgezeichnet werden muss
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Want {
    pub text: String,
    pub font: String,
    pub bold: bool,
}

pub struct Tile {
    pub ch: String,
    pub cx: f64,
    pub cy: f64,
    pub s: f64,
}
pub fn tiles_of(r: &Value) -> Vec<Tile> {
    r["tiles"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| Tile {
            ch: t["ch"].as_str().unwrap_or("").to_string(),
            cx: t["cx"].as_f64().unwrap_or(f64::NAN),
            cy: t["cy"].as_f64().unwrap_or(f64::NAN),
            s: t["s"].as_f64().unwrap_or(f64::NAN),
        })
        .collect()
}
/// Umriss eines Plättchens wie tileOutline() (Quadrat mit leicht runden Ecken, ohne Schlusspunkt)
pub fn tile_outline(t: &Tile) -> Vec<XY> {
    let m = round_rect(t.cx - t.s / 2.0, t.cy - t.s / 2.0, t.cx + t.s / 2.0, t.cy + t.s / 2.0, t.s * 0.08);
    let mut r = m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    r.pop();
    r
}
fn bx(x0: f64, y0: f64, x1: f64, y1: f64) -> Bounds {
    Bounds { x0, y0, x1, y1 }
}
fn text_box(r: &Value) -> Bounds {
    let g = |k: &str| r["textBox"][k].as_f64().unwrap_or(f64::NAN);
    bx(g("x0"), g("y0"), g("x1"), g("y1"))
}

/// Welche Texte gebraucht werden (Buchstaben und Zahlen fett in der Plättchen-Schrift, Fuß-Zeilen) – wanted() in wt.rs
pub fn wanted(o: &Opts, r: &Value) -> Vec<Want> {
    let mut out = Vec::new();
    for tl in tiles_of(r) {
        if tl.ch == HEART {
            continue;
        }
        out.push(Want { text: tl.ch.clone(), font: o.tile_font.clone(), bold: true });
        if let Some(n) = points(&o.points, &tl.ch) {
            out.push(Want { text: n.to_string(), font: o.tile_font.clone(), bold: true });
        }
    }
    let (l1, l2) = (o.line1.trim(), o.line2.trim());
    if !l1.is_empty() {
        out.push(Want { text: l1.to_string(), font: o.foot_font.clone(), bold: false });
    }
    if !l2.is_empty() {
        out.push(Want { text: l2.to_string(), font: o.tile_font.clone(), bold: false });
    }
    out
}

/// Gravuren je Plättchen und der Fuß-Text – marks() in wt.rs; `get` liefert den nachgezeichneten Text (None = fehlt)
pub fn marks(o: &Opts, r: &Value, get: &dyn Fn(&Want) -> Option<OrnamentText>) -> Option<(Vec<OrnamentText>, OrnamentText)> {
    let get = |text: &str, font: &str, bold: bool| get(&Want { text: text.to_string(), font: font.to_string(), bold });
    let has_table = o.points != "none";
    let mut tile_marks = Vec::new();
    for tl in tiles_of(r) {
        let s = tl.s;
        let mut parts: Vec<OrnamentText> = Vec::new();
        if tl.ch == HEART {
            parts.push(OrnamentText { area: motif("hearts", tl.cx, tl.cy, s * 0.62), lines: Vec::new() });
        } else {
            // Buchstabe etwas links oben, Zahl klein unten rechts (wie bei den Spielsteinen)
            let big = if has_table {
                bx(tl.cx - s * 0.36, tl.cy - s * 0.27, tl.cx + s * 0.22, tl.cy + s * 0.33)
            } else {
                bx(tl.cx - s * 0.33, tl.cy - s * 0.3, tl.cx + s * 0.33, tl.cy + s * 0.3)
            };
            parts.push(fit_text(&get(&tl.ch, &o.tile_font, true)?, big, 100.0));
            if let Some(n) = points(&o.points, &tl.ch) {
                let b = bx(tl.cx + s * 0.2, tl.cy - s * 0.42, tl.cx + s * 0.42, tl.cy - s * 0.2);
                parts.push(fit_text(&get(&n.to_string(), &o.tile_font, true)?, b, 100.0));
            }
        }
        let area = union(&parts.iter().map(|p| p.area.clone()).collect::<Vec<_>>()).ok()?;
        tile_marks.push(OrnamentText { area, lines: parts.into_iter().flat_map(|p| p.lines).collect() });
    }
    // Fuß: Familienname oben (größer), Jahr darunter
    let b = text_box(r);
    let (l1, l2) = (o.line1.trim(), o.line2.trim());
    let mut foot = OrnamentText::default();
    let split = b.y0 + (b.y1 - b.y0) * 0.36;
    let mut add = |tx: OrnamentText| -> Option<()> {
        foot.area = union(&[foot.area.clone(), tx.area]).ok()?;
        foot.lines.extend(tx.lines);
        Some(())
    };
    if !l1.is_empty() {
        let bb = if l2.is_empty() { bx(b.x0, b.y0, b.x1, b.y1) } else { bx(b.x0, split + (b.y1 - b.y0) * 0.04, b.x1, b.y1) };
        add(fit_text(&get(l1, &o.foot_font, false)?, bb, 100.0))?;
    }
    if !l2.is_empty() {
        let bb = if l1.is_empty() { bx(b.x0, b.y0, b.x1, b.y1) } else { bx(b.x0, b.y0, b.x1, split - (b.y1 - b.y0) * 0.02) };
        add(fit_text(&get(l2, &o.tile_font, false)?, bb, 100.0))?;
    }
    Some((tile_marks, foot))
}

fn shift(pts: &[XY], d: XY) -> Vec<XY> {
    pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()
}
/// Gravur: Fläche als Tasche (-0,5 mm), Linien als Ritzlinien (engrave()/score_lines() in gens4.rs)
fn eng(lines: &mut Vec<Line>, t: &OrnamentText, d: XY) {
    lines.extend(area_lines(&t.area, d).into_iter().map(|l| Line { mode: "engraveArea", ..l }));
    for l in &t.lines {
        lines.push(Line { pts: shift(&l.pts, d), closed: l.closed, mode: "engrave" });
    }
}

/// Teile wie wt_place: Grundplatte, Rahmen, Plättchen einzeln (je eine Gruppe)
pub fn place_parts(o: &Opts, r: &Value, tile_marks: &[OrnamentText], foot: &OrnamentText, bed_w: f64, label: &str) -> Vec<Part> {
    let m = |k: &str| -> Multi { serde_json::from_value(r[k].clone()).unwrap_or_default() };
    let back = m("back");
    let b = bounds(&back);
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    // Grundplatte
    let db = [10.0 - b.x0, 10.0 - b.y0];
    let mut lb = area_lines(&back, db);
    let tiles = tiles_of(r);
    for (i, tl) in tiles.iter().enumerate() {
        lb.push(Line::closed(shift(&tile_outline(tl), db), "mark"));
        if !o.separate {
            if let Some(t) = tile_marks.get(i) {
                eng(&mut lb, t, db);
            }
        }
    }
    let mut parts = vec![Part { lines: lb, label: label.to_string() }];
    // Rahmen daneben (bzw. darüber, wenn das Bett zu schmal ist)
    let side = 10.0 + 2.0 * w + 10.0 <= bed_w;
    let df = [(if side { 20.0 + w } else { 10.0 }) - b.x0, (if side { 10.0 } else { 20.0 + h }) - b.y0];
    let mut lf = area_lines(&m("front"), df);
    eng(&mut lf, foot, df);
    parts.push(Part { lines: lf, label: label.to_string() });
    // Plättchen einzeln im Raster neben/über den Platten
    if o.separate && !tiles.is_empty() {
        let s = tiles[0].s;
        let gap = (s * 0.25).max(2.0);
        let mut x = if side { 30.0 + 2.0 * w } else { 20.0 + w };
        let mut y = 10.0;
        let x0 = x;
        for (i, tl) in tiles.iter().enumerate() {
            if x + s > bed_w - 5.0 && x > x0 {
                x = x0;
                y += s + gap;
            }
            let d = [x + s / 2.0 - tl.cx, y + s / 2.0 - tl.cy];
            let mut lt = vec![Line::closed(shift(&tile_outline(tl), d), "outside")];
            if let Some(t) = tile_marks.get(i) {
                eng(&mut lt, t, d);
            }
            parts.push(Part { lines: lt, label: label.to_string() });
            x += s + gap;
        }
    }
    parts
}

pub struct WordTiles {
    pub o: Opts,
    cache: RefCell<HashMap<Want, (OrnamentText, bool)>>,
}

impl Default for WordTiles {
    fn default() -> Self {
        WordTiles { o: defaults(), cache: RefCell::new(HashMap::new()) }
    }
}

impl WordTiles {
    /// Werte für die Rechnung; im türkischen Programm wird aus i ein İ
    fn options_in(&self, lang: &str) -> WordTileOptions {
        let mut o = self.options();
        if lang == "tr" {
            o.words = crate::texts::upper(lang, &o.words);
        }
        o
    }
    pub fn options(&self) -> WordTileOptions {
        let o = &self.o;
        WordTileOptions { shape: o.shape.clone(), d: o.d, frame: o.frame, footer: o.footer, hole_d: o.hole_d, words: o.words.clone() }
    }
    fn traced(&self, w: &Want) -> Result<(OrnamentText, bool), Fail> {
        if let Some(hit) = self.cache.borrow().get(w) {
            return Ok(hit.clone());
        }
        let (v, missing) = fontlib::plate_text(&w.text, &w.font, w.bold, 140.0)?;
        let t: OrnamentText = serde_json::from_value(v).unwrap_or_default();
        let mut c = self.cache.borrow_mut();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(w.clone(), (t.clone(), missing));
        Ok((t, missing))
    }

    /// rechnen mit einer Quelle für die Texte (für die Tests auch feste Umrisse)
    pub fn build_with(&self, c: &Ctx, get: &dyn Fn(&Want) -> Option<OrnamentText>, mut warn: Vec<String>) -> Out {
        let tx = c.tx;
        let o = &self.o;
        let Ok(w) = run(&Job { o: self.options_in(&tx.lang), seed: o.seed }) else { return Out { warn, ..Default::default() } };
        let r = &w["r"];
        let tiles = tiles_of(r);
        let un: Vec<&str> = w["lay"]["unplaced"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        if !un.is_empty() {
            warn.push(tx.tv("wt.unplaced", &[("w", un.join(", "))]));
        }
        let info = match tiles.first() {
            Some(tl) => tx.tv("wt.info", &[("n", tiles.len().to_string()), ("s", to_fixed(tl.s, 1)), ("d", js_num(o.d))]),
            None => tx.t("wt.empty"),
        };
        let n = tiles.len();
        let parts = if n == 0 {
            Vec::new()
        } else {
            match marks(o, r, get) {
                Some((tm, foot)) => place_parts(o, r, &tm, &foot, c.bed[0], &tx.t("wt.title")),
                None => Vec::new(),
            }
        };
        Out {
            parts,
            layout: Layout::Offset([0.0, 0.0]),
            info: vec![info, tx.t("wt.hint")],
            warn,
            done: tx.tv(if o.separate { "wt.done" } else { "wt.doneEng" }, &[("n", n.to_string())]),
        }
    }
}

impl Generator for WordTiles {
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        // wie wt.rs der App: Grundplatte dunkel mit hellen Plättchen-Feldern, Rahmen hell, Plättchen creme
        use super::look::*;
        let rgb = |c: u32| egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        let board = Paint::wood().fill(rgb(0x6b4423), rgb(0x6b4423)).area(rgb(0x3b2a18)).lines(rgb(0xb89a6a), rgb(0xb89a6a));
        let frame = Paint::wood().fill(rgb(0xd7b27f), rgb(0x8a6a40)).lines(BURN, BURN);
        let tile = Paint::wood().fill(CREAM, rgb(0xb89a6a)).area(rgb(0x3b2a18)).lines(rgb(0x3b2a18), rgb(0x3b2a18));
        Look::wood().with_parts((0..out.parts.len()).map(|i| [board, frame].get(i).copied().unwrap_or(tile)).collect())
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn group_prefix(&self, part: usize) -> &'static str {
        // Rückseite und Vorderseite eine Gruppe je Seite, jedes Plättchen eine eigene (wt_place)
        if part < 2 {
            "wtiles"
        } else {
            "wtile"
        }
    }
    fn key(&self) -> &'static str {
        "wordTiles"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_wordtiles"
    }
    fn title_key(&self) -> &'static str {
        "wt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wt.desc")
    }
    fn place_key(&self) -> &'static str {
        "wt.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // wt_load (Zahlen > 0), danach die Grenzen von read() im Fenster
        super::take_num_clamped(&s, "d", &mut o.d, 40.0, 1000.0, true);
        super::take_num_clamped(&s, "frame", &mut o.frame, 1.5, 50.0, true);
        super::take_num_clamped(&s, "footer", &mut o.footer, 15.0, 45.0, true);
        super::take_num_clamped(&s, "holeD", &mut o.hole_d, 1.5, 20.0, true);
        super::take_text(&s, "words", &mut o.words, 300);
        super::take_text(&s, "line1", &mut o.line1, 300);
        super::take_text(&s, "line2", &mut o.line2, 300);
        super::take_text(&s, "tileFont", &mut o.tile_font, 300);
        super::take_text(&s, "footFont", &mut o.foot_font, 300);
        super::take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        super::take_enum(&s, "points", &mut o.points, &["de", "en", "none"]);
        super::take_bool(&s, "separate", &mut o.separate);
        // Würfel-Zahl: wt_load nimmt ≥ 0, das Fenster nur endliche ≠ 0 (sonst 0)
        if let Some(v) = s.get("seed").and_then(|v| v.as_f64()).filter(|v| v.is_finite() && *v >= 0.0) {
            o.seed = v;
        }
    }
    fn save(&self) -> String {
        // Reihenfolge wie read() in wordTilesGen.ts, dahinter die Würfel-Zahl
        let o = &self.o;
        json!({
            "words": o.words, "line1": o.line1, "line2": o.line2, "tileFont": o.tile_font, "footFont": o.foot_font, "shape": o.shape,
            "d": o.d, "frame": o.frame, "footer": o.footer, "holeD": o.hole_d, "points": o.points, "separate": o.separate, "seed": o.seed,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "text");
        ui.label(tx.t("wt.words"));
        ui.add_sized([super::form::COL, 70.0], egui::TextEdit::multiline(&mut o.words).char_limit(300));
        ui.end_row();
        hint(ui, tx.t("wt.wordsHint"));
        super::deco_text(ui, tx, tx.t("wt.line1"), &mut o.line1, 40, "");
        super::deco_text(ui, tx, tx.t("wt.line2"), &mut o.line2, 40, "");
        ui.label(tx.t("wt.tileFont"));
        crate::textwin::font_combo(ui, tx, "wt-tile", &mut o.tile_font);
        ui.end_row();
        ui.label(tx.t("wt.footFont"));
        crate::textwin::font_combo(ui, tx, "wt-foot", &mut o.foot_font);
        ui.end_row();
        super::form::card(ui, c.tx, "shape");
        super::pick(ui, tx, "wt-shape", tx.t("wt.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "wt.shape.");
        num(ui, tx.t("wt.d"), &mut o.d, 40.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("wt.frame"), &mut o.frame, 1.5, 50.0, 0.5, "mm");
        num(ui, tx.t("wt.footer"), &mut o.footer, 15.0, 45.0, 1.0, "%");
        num(ui, tx.t("wt.holeD"), &mut o.hole_d, 1.5, 20.0, 0.5, "mm");
        super::form::card(ui, c.tx, "options");
        super::pick(ui, tx, "wt-points", tx.t("wt.points"), &mut o.points, &POINT_TABLES, "wt.points.");
        ui.label(tx.t("wt.mode"));
        let shown = tx.t(if o.separate { "wt.mode.sep" } else { "wt.mode.eng" });
        crate::controls::combo("wt-mode").selected_text(shown).width(super::form::COL).show_ui(ui, |ui| {
            ui.selectable_value(&mut o.separate, true, tx.t("wt.mode.sep"));
            ui.selectable_value(&mut o.separate, false, tx.t("wt.mode.eng"));
        });
        ui.end_row();
        ui.label("");
        if ui.button(tx.t("wt.dice")).clicked() {
            o.seed = super::random_seed();
        }
        ui.end_row();
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        // erst die Anordnung (ohne Schrift), dann genau die Texte nachzeichnen, die gebraucht werden
        let Ok(w) = run(&Job { o: self.options_in(&tx.lang), seed: self.o.seed }) else { return Out::default() };
        let mut got: HashMap<Want, OrnamentText> = HashMap::new();
        let mut warn = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for want in wanted(&self.o, &w["r"]) {
            if got.contains_key(&want) {
                continue;
            }
            match self.traced(&want) {
                Ok((t, m)) => {
                    if m && !missing.contains(&want.font) {
                        missing.push(want.font.clone());
                    }
                    got.insert(want, t);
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
        self.build_with(c, &|w| got.get(w).cloned(), warn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nameconnect::ScoreLine;
    use crate::texts::Texts;
    use std::io::Read;

    fn ctx(tx: &Texts, bed: XY) -> Ctx<'_> {
        Ctx { tx, bed, mode: "laser", tool_d: None }
    }

    /// fester „Umriss“ eines Texts: ein Rechteck je Zeichen nebeneinander und eine offene Linie (statt der Schrift)
    fn fixed(w: &Want) -> Option<OrnamentText> {
        let n = w.text.chars().count() as f64;
        let k = if w.bold { 1.2 } else { 1.0 };
        let area: Multi = (0..w.text.chars().count()).map(|i| vec![vec![[i as f64 * 8.0, 0.0], [i as f64 * 8.0 + 6.0 * k, 0.0], [i as f64 * 8.0 + 6.0 * k, 10.0], [i as f64 * 8.0, 10.0], [i as f64 * 8.0, 0.0]]]).collect();
        Some(OrnamentText { area, lines: vec![ScoreLine { pts: vec![[0.0, -1.0], [n * 8.0, -1.0]], closed: false }] })
    }

    #[test]
    fn defaults_and_limits_like_the_app_window() {
        let mut g = WordTiles::default();
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!(
            s,
            json!({ "words": "<3 Don\n<3 Riley\nElesha", "line1": "The Carrs", "line2": "2026", "tileFont": "Open Sans", "footFont": "Great Vibes",
                "shape": "round", "d": 90.0, "frame": 4.0, "footer": 30.0, "holeD": 4.0, "points": "en", "separate": true, "seed": 0.0 })
        );
        g.load(r#"{"d":10,"frame":0,"footer":99,"holeD":-1,"shape":"star","points":"de","separate":false,"seed":42,"words":"Oma\nOpa"}"#);
        assert_eq!((g.o.d, g.o.frame, g.o.footer, g.o.hole_d), (40.0, 4.0, 45.0, 4.0));
        assert_eq!((g.o.shape.as_str(), g.o.points.as_str(), g.o.separate, g.o.seed, g.o.words.as_str()), ("round", "de", false, 42.0, "Oma\nOpa"));
        assert_eq!((points("de", "Y"), points("en", "Y"), points("en", "Ä"), points("none", "A")), (Some(10), Some(4), None, None));
    }

    #[test]
    fn plates_are_the_app_calculation_and_placed_like_wt_place() {
        // Zwilling: Platten = Aufnahme von wordTiles.ts (Fall „family round“), mit festen Text-Umrissen gelegt wie wt_place
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/wordtiles-cases.json.gz");
        let mut s = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(p).unwrap()).read_to_string(&mut s).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&s).unwrap();
        let c = cases.iter().find(|c| c["name"] == "family round").unwrap();
        let mut g = WordTiles::default();
        g.load(&c["job"]["o"].to_string());
        g.o.seed = c["job"]["seed"].as_f64().unwrap();
        let w = run(&Job { o: g.options(), seed: g.o.seed }).unwrap();
        assert_eq!(crate::ornament::exact_diff(&w, &c["want"], ""), None);
        let r = &c["want"]["r"];
        let tx = Texts::new("en");
        for (separate, bed) in [(true, 400.0), (false, 400.0), (true, 150.0)] {
            g.o.separate = separate;
            let out = g.build_with(&ctx(&tx, [bed, 300.0]), &fixed, Vec::new());
            let tiles = tiles_of(r);
            assert_eq!(out.parts.len(), 2 + if separate { tiles.len() } else { 0 });
            let back: Multi = serde_json::from_value(r["back"].clone()).unwrap();
            let b = bounds(&back);
            let db = [10.0 - b.x0, 10.0 - b.y0];
            // Grundplatte: Fläche, dann je Plättchen die feine Hilfslinie (und graviert, wenn nicht einzeln)
            let (tm, foot) = marks(&g.o, r, &fixed).unwrap();
            let mut want = area_lines(&back, db);
            for (i, tl) in tiles.iter().enumerate() {
                want.push(Line::closed(tile_outline(tl).iter().map(|q| [q[0] + db[0], q[1] + db[1]]).collect(), "mark"));
                if !separate {
                    eng(&mut want, &tm[i], db);
                }
            }
            assert_eq!(out.parts[0].lines, want);
            // Rahmen: daneben, wenn 2 Platten + Ränder aufs Bett passen, sonst darüber
            let (w0, h0) = (b.x1 - b.x0, b.y1 - b.y0);
            let side = 30.0 + 2.0 * w0 <= bed;
            let df = [(if side { 20.0 + w0 } else { 10.0 }) - b.x0, (if side { 10.0 } else { 20.0 + h0 }) - b.y0];
            let front: Multi = serde_json::from_value(r["front"].clone()).unwrap();
            let mut wf = area_lines(&front, df);
            eng(&mut wf, &foot, df);
            assert_eq!(out.parts[1].lines, wf);
            if separate {
                // jedes Plättchen ein Teil: Umriss außen + Gravur; erstes Plättchen am Anfang des Rasters
                let t0 = &tiles[0];
                let x = if side { 30.0 + 2.0 * w0 } else { 20.0 + w0 };
                let d = [x + t0.s / 2.0 - t0.cx, 10.0 + t0.s / 2.0 - t0.cy];
                assert_eq!(out.parts[2].lines[0], Line::closed(tile_outline(t0).iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), "outside"));
                assert!(out.parts[2].lines[1..].iter().all(|l| l.mode == "engraveArea" || l.mode == "engrave"));
            }
            assert_eq!(out.done, tx.tv(if separate { "wt.done" } else { "wt.doneEng" }, &[("n", tiles.len().to_string())]));
        }
    }

    #[test]
    fn marks_fit_letters_points_hearts_and_foot_like_wt_rs() {
        let mut o = defaults();
        o.words = "<3 AB".into();
        o.points = "de".into();
        let w = run(&Job { o: WordTileOptions { words: o.words.clone(), ..WordTiles::default().options() }, seed: 0.0 }).unwrap();
        let r = &w["r"];
        let tiles = tiles_of(r);
        assert_eq!(tiles.iter().map(|t| t.ch.as_str()).collect::<Vec<_>>(), [HEART, "A", "B"]);
        let wanted = wanted(&o, r);
        let texts: Vec<(&str, bool)> = wanted.iter().map(|w| (w.text.as_str(), w.bold)).collect();
        assert_eq!(texts, [("A", true), ("1", true), ("B", true), ("3", true), ("The Carrs", false), ("2026", false)]);
        assert_eq!(wanted[4].font, "Great Vibes");
        let (tm, foot) = marks(&o, r, &fixed).unwrap();
        // Herz = Motiv, Buchstabe und Zahl je in ihr Feld eingepasst
        assert_eq!(tm[0].area, motif("hearts", tiles[0].cx, tiles[0].cy, tiles[0].s * 0.62));
        let t1 = &tiles[1];
        let s = t1.s;
        let big = fit_text(&fixed(&wanted[0]).unwrap(), bx(t1.cx - s * 0.36, t1.cy - s * 0.27, t1.cx + s * 0.22, t1.cy + s * 0.33), 100.0);
        let small = fit_text(&fixed(&wanted[1]).unwrap(), bx(t1.cx + s * 0.2, t1.cy - s * 0.42, t1.cx + s * 0.42, t1.cy - s * 0.2), 100.0);
        assert_eq!(tm[1].area, union(&[big.area, small.area]).unwrap());
        assert_eq!(tm[1].lines.len(), 2);
        assert!(!foot.area.is_empty() && foot.lines.len() == 2);
        // ein fehlender Text: nichts (wie das Fenster, das wartet)
        assert!(marks(&o, r, &|w| if w.text == "B" { None } else { fixed(w) }).is_none());
    }

    #[test]
    fn default_builds_from_the_fonts() {
        let tx = Texts::new("en");
        let o = WordTiles::default().build(&ctx(&tx, [600.0, 400.0]));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert!(o.parts.len() > 2);
        let mut e = WordTiles::default();
        e.o.words = "x".into();
        let x = e.build(&ctx(&tx, [600.0, 400.0]));
        assert!(!x.ok() && x.info[0] == tx.t("wt.empty"));
        let mut keys: Vec<String> = ["wt.title", "wt.desc", "wt.words", "wt.wordsHint", "wt.line1", "wt.line2", "wt.tileFont", "wt.footFont", "wt.shape", "wt.d", "wt.frame",
            "wt.footer", "wt.holeD", "wt.points", "wt.mode", "wt.mode.sep", "wt.mode.eng", "wt.dice", "wt.info", "wt.empty", "wt.unplaced", "wt.hint", "wt.place", "wt.done",
            "wt.doneEng"]
            .map(String::from)
            .to_vec();
        keys.extend(SHAPES.iter().map(|k| format!("wt.shape.{k}")));
        keys.extend(POINT_TABLES.iter().map(|k| format!("wt.points.{k}")));
        assert!(super::super::boxkit::missing(&keys).is_empty(), "{:?}", super::super::boxkit::missing(&keys));
    }
}
