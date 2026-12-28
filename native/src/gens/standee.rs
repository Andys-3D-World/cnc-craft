//! DEKO-AUFSTELLER – Fenster zur Rechnung `standee()` aus core/src/standee.rs: Anlass (setzt Rahmen, Figur,
//! Verzierung), Größe, Material und Passung, Foto im Rahmen, Name (Schrift über fontlib.rs/textshape.rs wie beim
//! Deko-Anhänger), Sockel aus ein oder zwei Platten. Aufs Bett: oben die Lagen des Aufstellers nebeneinander, darunter
//! die Sockel-Platten, alles zusammen in der Bettmitte; jedes Teil eine Gruppe.
//! 3D-Ansicht: der Aufsteller steht mit seinen Laschen in der oberen Sockel-Platte.
use super::boxkit::{area_lines, hint};
use super::orn::{engrave_lines, trace};
use super::{check, num, pick, take_bool, take_enum, take_num_clamped, take_text, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::jsmath::to_fixed;
use crate::nameconnect::{bounds, ScoreLine};
use crate::polyclip::Multi;
use crate::standee::{preset, standee, Piece, Standee, StandeeOptions, DECOS, FIGURES, FRAMES, OCCASIONS, PHOTOS, TEXT_AT};
use eframe::egui;
use serde_json::{json, Value};

const DETAILS: [&str; 3] = ["engrave", "deep", "score"];
const BASES: [&str; 2] = ["2", "1"];
/// Abstand der Teile auf dem Bett
const GAP: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub occasion: String,
    pub frame: String,
    pub figure: String,
    pub figure2: String,
    pub deco: String,
    pub mirror: bool,
    pub size: f64,
    pub frame_w: f64,
    pub details: String,
    pub t: f64,
    pub play: f64,
    pub base: String,
    pub photo: String,
    pub text: String,
    pub text2: String,
    pub font: String,
    pub bold: bool,
    pub text_at: String,
    pub light: bool,
    pub light_d: f64,
}

fn defaults() -> Opts {
    let (f, g, d) = preset("valentine");
    Opts {
        occasion: "valentine".into(),
        frame: f.into(),
        figure: g.into(),
        figure2: "none".into(),
        deco: d.into(),
        mirror: false,
        size: 150.0,
        frame_w: 8.0,
        details: "engrave".into(),
        t: 3.0,
        play: 0.1,
        base: "2".into(),
        photo: "none".into(),
        text: String::new(),
        text2: String::new(),
        font: "Pacifico".into(),
        bold: false,
        text_at: "base".into(),
        light: false,
        // übliche LED-Teelichter haben 38 mm
        light_d: 39.0,
    }
}

impl Opts {
    fn calc(&self, c: &Ctx) -> StandeeOptions {
        StandeeOptions {
            frame: self.frame.clone(),
            figure: self.figure.clone(),
            figure2: self.figure2.clone(),
            deco: self.deco.clone(),
            size: self.size,
            frame_w: self.frame_w,
            t: self.t,
            play: self.play,
            photo: self.photo.clone(),
            base_layers: if self.base == "1" { 1 } else { 2 },
            mirror: self.mirror,
            text_at: self.text_at.clone(),
            // Fräsen: Ecken der Schlitze frei bohren, sonst passen die eckigen Laschen nicht
            dogbone: if c.mode == "mill" { c.tool_d.unwrap_or(3.0) / 2.0 } else { 0.0 },
            light: if self.light { self.light_d } else { 0.0 },
        }
    }
}

#[derive(Default)]
pub struct Standee3 {
    pub o: Opts,
}

impl Default for Opts {
    fn default() -> Self {
        defaults()
    }
}

fn mv(m: &Multi, d: XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()).collect()).collect()
}
fn score(l: &[ScoreLine], d: XY) -> Vec<Line> {
    l.iter().map(|s| Line { pts: s.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), closed: s.closed, mode: "engrave" }).collect()
}

/// Linien eines Teils: Schnitt, Einzelheiten nach Wahl (Gravur, tiefe Gravur = Tasche, nur Umriss), Name, Ritzlinien
fn lines_of(p: &Piece, details: &str, d: XY) -> Vec<Line> {
    let mut out = area_lines(&p.cut, d);
    match details {
        "deep" => out.extend(area_lines(&mv(&p.detail, d), [0.0, 0.0]).into_iter().map(|l| Line { mode: "pocket", ..l })),
        "score" => out.extend(score(&crate::nameconnect::outline_lines(&p.detail), d)),
        _ => out.extend(engrave_lines(&p.detail, d)),
    }
    out.extend(engrave_lines(&p.text, d));
    out.extend(score(&p.lines, d));
    out
}

/// Lage der Teile auf dem Bett: oben die Lagen nebeneinander, darunter der Sockel; zusammen in der Mitte
pub fn placed(r: &Standee, bed: XY, details: &str, label: &str) -> Vec<Part> {
    let wid = |p: &Piece| { let b = bounds(&p.cut); (b.x0, b.x1, b.y0, b.y1) };
    let row = |ps: &[Piece]| -> f64 { ps.iter().map(|p| { let b = wid(p); b.1 - b.0 }).sum::<f64>() + GAP * (ps.len().max(1) - 1) as f64 };
    let hgt = |ps: &[Piece]| ps.iter().map(|p| { let b = wid(p); b.3 - b.2 }).fold(0.0, f64::max);
    let (w1, w2) = (row(&r.layers), row(&r.base));
    let (h1, h2) = (hgt(&r.layers), hgt(&r.base));
    let total_h = h1 + GAP + h2;
    // obere Reihe: Unterkante bei y_top, untere Reihe: Oberkante GAP darunter
    let y_low = bed[1] / 2.0 - total_h / 2.0;
    let mut parts = Vec::new();
    let mut put = |ps: &[Piece], w: f64, y_bottom: f64, details: &str| {
        let mut x = bed[0] / 2.0 - w / 2.0;
        for p in ps {
            let b = wid(p);
            let d = [x - b.0, y_bottom - b.2];
            parts.push(Part { lines: lines_of(p, details, d), label: label.to_string() });
            x += b.1 - b.0 + GAP;
        }
    };
    put(&r.layers, w1, y_low + h2 + GAP, details);
    // Sockel: jede Platte mittig in ihrer Reihe
    put(&r.base, w2, y_low, details);
    parts
}

/// Punkte als {x, y} (ohne doppelten Schluss-Punkt)
fn pj(r: &[XY]) -> Value {
    let mut v: Vec<XY> = r.to_vec();
    if v.len() > 1 && v[0] == v[v.len() - 1] {
        v.pop();
    }
    Value::Array(v.iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect())
}
/// je Fläche eine Platte (Umriss, Löcher), Gravur auf der ersten
fn panels(name: &str, p: &Piece, at: Value, marks: &Multi, out: &mut Vec<Value>) {
    let mk: Vec<Value> = marks.iter().flat_map(|q| q.iter().map(|r| pj(r))).collect();
    for (i, poly) in p.cut.iter().enumerate() {
        let Some(outer) = poly.first() else { continue };
        let holes: Vec<Value> = poly[1..].iter().map(|r| pj(r)).collect();
        let marks = if i == 0 { mk.clone() } else { Vec::new() };
        out.push(json!({ "name": name, "pts": pj(outer), "holes": holes, "marks": marks, "at": at }));
    }
}

/// fertiger Aufsteller in 3D: Lagen stehen (Vorderseite nach -y), Laschen bis auf die untere Platte
pub fn panels_of(r: &Standee, t: f64) -> Value {
    let mut out = Vec::new();
    let nb = r.base.len() as f64;
    let z_top = nb * t;
    let total = r.layers.len() as f64 * t;
    for (k, l) in r.layers.iter().enumerate() {
        let oy = -total / 2.0 + (k as f64 + 1.0) * t;
        let at = json!({ "o": [0.0, oy, z_top - r.floor], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] });
        let mut marks = l.detail.clone();
        marks.extend(l.text.iter().cloned());
        panels(l.name, l, at, &marks, &mut out);
    }
    for (k, b) in r.base.iter().enumerate() {
        let at = json!({ "o": [0.0, 0.0, k as f64 * t], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] });
        panels(b.name, b, at, &b.text, &mut out);
    }
    Value::Array(out)
}

impl Standee3 {
    fn text_of(&self, c: &Ctx, warn: &mut Vec<String>) -> crate::ornament::OrnamentText {
        trace(c.tx, self.o.text.trim(), &self.o.font, self.o.bold, 140.0, warn)
    }
    /// zweite Zeile (Datum, Gruß), gleiche Schrift
    fn sub_of(&self, c: &Ctx, warn: &mut Vec<String>) -> crate::ornament::OrnamentText {
        trace(c.tx, self.o.text2.trim(), &self.o.font, self.o.bold, 140.0, warn)
    }
    fn calc_all(&self, c: &Ctx, warn: &mut Vec<String>) -> (Standee, crate::ornament::OrnamentText) {
        let txt = self.text_of(c, warn);
        let sub = self.sub_of(c, warn);
        (standee(&self.o.calc(c), &txt, &sub), txt)
    }
}

impl Generator for Standee3 {
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        use super::look::*;
        // Lagen dahinter etwas dunkler, Sockel wie dunkles Holz
        let n = out.parts.len();
        let layers = n.saturating_sub(if self.o.base == "1" { 1 } else { 2 });
        let mut ps: Vec<Paint> = (0..layers).map(|i| if i == 0 { Paint::wood() } else { Paint::wood().fill(WOOD_DARK, WOOD_EDGE) }).collect();
        ps.extend((layers..n).map(|_| Paint::wood().fill(WOOD_DARK, WOOD_EDGE)));
        Look::wood().with_parts(ps)
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "standee"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_standee"
    }
    fn title_key(&self) -> &'static str {
        "ds.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("ds.desc")
    }
    fn place_key(&self) -> &'static str {
        "orn.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = defaults();
        let o = &mut self.o;
        take_enum(&s, "occasion", &mut o.occasion, &OCCASIONS);
        // erst die Vorgabe des Anlasses, dann was gespeichert ist
        let (f, g, d) = preset(&o.occasion);
        (o.frame, o.figure, o.deco) = (f.into(), g.into(), d.into());
        take_enum(&s, "frame", &mut o.frame, &FRAMES);
        take_enum(&s, "figure", &mut o.figure, &FIGURES);
        take_enum(&s, "figure2", &mut o.figure2, &FIGURES);
        take_enum(&s, "deco", &mut o.deco, &DECOS);
        take_bool(&s, "mirror", &mut o.mirror);
        take_num_clamped(&s, "size", &mut o.size, 40.0, 1000.0, true);
        take_num_clamped(&s, "frameW", &mut o.frame_w, 3.0, 40.0, true);
        take_enum(&s, "details", &mut o.details, &DETAILS);
        take_num_clamped(&s, "t", &mut o.t, 0.5, 20.0, true);
        take_num_clamped(&s, "play", &mut o.play, 0.0, 2.0, false);
        take_enum(&s, "base", &mut o.base, &BASES);
        take_enum(&s, "photo", &mut o.photo, &PHOTOS);
        take_text(&s, "text", &mut o.text, 30);
        take_text(&s, "font", &mut o.font, 60);
        take_bool(&s, "bold", &mut o.bold);
        take_enum(&s, "textAt", &mut o.text_at, &TEXT_AT);
        take_text(&s, "text2", &mut o.text2, 30);
        take_bool(&s, "light", &mut o.light);
        take_num_clamped(&s, "lightD", &mut o.light_d, 10.0, 120.0, true);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "occasion": o.occasion, "frame": o.frame, "figure": o.figure, "deco": o.deco, "mirror": o.mirror, "size": o.size,
            "frameW": o.frame_w, "details": o.details, "t": o.t, "play": o.play, "base": o.base, "photo": o.photo, "text": o.text,
            "font": o.font, "bold": o.bold, "textAt": o.text_at, "figure2": o.figure2, "text2": o.text2, "light": o.light, "lightD": o.light_d,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "shape");
        if pick(ui, tx, "ds-occ", tx.t("ds.occasion"), &mut o.occasion, &OCCASIONS, "ds.occ.") {
            let (f, g, d) = preset(&o.occasion);
            (o.frame, o.figure, o.deco) = (f.into(), g.into(), d.into());
            o.figure2 = "none".into();
        }
        pick(ui, tx, "ds-frame", tx.t("ds.frame"), &mut o.frame, &FRAMES, "ds.frame.");
        pick(ui, tx, "ds-fig", tx.t("ds.figure"), &mut o.figure, &FIGURES, "ds.fig.");
        pick(ui, tx, "ds-fig2", tx.t("ds.figure2"), &mut o.figure2, &FIGURES, "ds.fig.");
        if o.figure != "none" || o.figure2 != "none" {
            check(ui, tx.t("ds.mirror"), &mut o.mirror);
        }
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "ds-deco", tx.t("ds.deco"), &mut o.deco, &DECOS, "ds.deco.");
        pick(ui, tx, "ds-details", tx.t("ds.details"), &mut o.details, &DETAILS, "ds.det.");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("ds.size"), &mut o.size, 40.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("ds.frameW"), &mut o.frame_w, 3.0, 40.0, 0.5, "mm");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 2.0, 0.05, "mm");
        pick(ui, tx, "ds-base", tx.t("ds.base"), &mut o.base, &BASES, "ds.base.");
        hint(ui, tx.t("ds.hint"));
        check(ui, tx.t("ds.light"), &mut o.light);
        if o.light {
            num(ui, tx.t("ds.lightD"), &mut o.light_d, 10.0, 120.0, 0.5, "mm");
            hint(ui, tx.t("ds.lightHint"));
        }
        super::form::card(ui, tx, "pics");
        pick(ui, tx, "ds-photo", tx.t("ds.photo"), &mut o.photo, &PHOTOS, "ds.photo.");
        super::form::card(ui, tx, "text");
        super::deco_text(ui, tx, tx.t("ds.text"), &mut o.text, 30, &tx.t("ds.textPh"));
        super::deco_text(ui, tx, tx.t("ds.text2"), &mut o.text2, 30, &tx.t("ds.text2Ph"));
        if !o.text.trim().is_empty() || !o.text2.trim().is_empty() {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "ds", &mut o.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut o.bold);
        }
        if !o.text.trim().is_empty() {
            pick(ui, tx, "ds-textat", tx.t("ds.textAt"), &mut o.text_at, &TEXT_AT, "ds.textAt.");
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "ds.view.hint"
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let mut warn = Vec::new();
        let (r, _) = self.calc_all(c, &mut warn);
        Some((panels_of(&r, self.o.t), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let (r, txt) = self.calc_all(c, &mut warn);
        if r.layers.first().is_none_or(|l| l.cut.is_empty()) {
            return Out { warn, ..Default::default() };
        }
        let f = |v: f64| to_fixed(v, 1);
        let mut info = vec![tx.tv("ds.info", &[("w", f(r.w)), ("h", f(r.h)), ("l", f(r.base_l)), ("d", f(r.base_d)), ("s", to_fixed(r.slot_w, 2))])];
        if let Some(p) = r.photo {
            info.push(tx.tv("ds.photoInfo", &[("w", f(p[0])), ("h", f(p[1]))]));
        }
        if let Some((_, d)) = r.light {
            info.push(tx.tv("ds.lightInfo", &[("d", f(d))]));
        }
        if r.pieces > 1 {
            warn.push(tx.tv("ds.warn.pieces", &[("n", r.pieces.to_string())]));
        }
        if r.dropped > 0 {
            warn.push(tx.tv("ds.warn.dropped", &[("n", r.dropped.to_string())]));
        }
        if o.text_at == "frame" && !txt.lines.is_empty() && txt.area.is_empty() {
            warn.push(tx.t("ds.warn.openFont"));
        }
        if o.details == "deep" && o.t < 4.0 {
            warn.push(tx.t("ds.warn.deep"));
        }
        if r.text_moved {
            warn.push(tx.t("ds.warn.textBase"));
        }
        if r.photo_tight {
            warn.push(tx.t("ds.warn.photoTight"));
        }
        let name = if o.text.trim().is_empty() { tx.t("ds.title") } else { o.text.trim().to_string() };
        Out { parts: placed(&r, c.bed, &o.details, &name), layout: Layout::Offset([0.0, 0.0]), info, warn, done: tx.tv("ds.done", &[("n", (r.layers.len() + r.base.len()).to_string())]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 400.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn defaults_build_front_and_two_base_plates() {
        let tx = Texts::new("en");
        let g = Standee3::default();
        let out = g.build(&ctx(&tx));
        assert!(out.ok());
        assert_eq!(out.parts.len(), 3);
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        // details engraved as areas on the front, slots cut in the top plate
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        assert!(out.parts[2].lines.iter().any(|l| l.mode == "inside"));
        // everything lies on the bed
        for p in &out.parts {
            for l in &p.lines {
                assert!(l.pts.iter().all(|q| q[0] > 0.0 && q[0] < 600.0 && q[1] > 0.0 && q[1] < 400.0));
            }
        }
    }

    #[test]
    fn deep_details_are_pockets_and_photo_adds_layers() {
        let tx = Texts::new("en");
        let mut g = Standee3::default();
        g.o.details = "deep".into();
        g.o.photo = "slide".into();
        let out = g.build(&ctx(&tx));
        assert_eq!(out.parts.len(), 5);
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "pocket"));
        assert!(!out.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        // 3 mm material: deep engraving warns
        assert!(out.warn.iter().any(|w| *w == tx.t("ds.warn.deep")));
        assert_eq!(out.info.len(), 2);
    }

    #[test]
    fn load_applies_the_occasion_then_saved_values() {
        let mut g = Standee3::default();
        g.load(r#"{"occasion":"christmas"}"#);
        assert_eq!((g.o.frame.as_str(), g.o.figure.as_str(), g.o.deco.as_str()), ("tree", "snowman", "flakes"));
        g.load(r#"{"occasion":"christmas","frame":"star","figure":"x","size":5000,"base":"7"}"#);
        assert_eq!((g.o.frame.as_str(), g.o.figure.as_str(), g.o.size, g.o.base.as_str()), ("star", "snowman", 1000.0, "2"));
        let mut h = Standee3::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
    }

    /// 3D: the standee stands in the slot – its lowest point is the top of the bottom plate
    #[test]
    fn panels_stand_in_the_base() {
        let tx = Texts::new("en");
        let g = Standee3::default();
        let (ps, t) = g.panels3d(&ctx(&tx)).unwrap();
        let ps = ps.as_array().unwrap();
        assert_eq!(ps.iter().filter(|p| p["name"] == "front").count(), 1);
        let front = ps.iter().find(|p| p["name"] == "front").unwrap();
        let low = front["pts"].as_array().unwrap().iter().map(|q| q["y"].as_f64().unwrap()).fold(f64::MAX, f64::min);
        let oz = front["at"]["o"][2].as_f64().unwrap();
        assert!((low + oz - t).abs() < 1e-6, "tab bottom at z = {}", low + oz);
        assert!(!front["marks"].as_array().unwrap().is_empty());
        let sc = super::super::box3d::Scene3::new(&Value::Array(ps.clone()), t, 0.0);
        assert!(!sc.is_empty());
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = ["ds.title", "ds.desc", "orn.place", "ds.occasion", "ds.frame", "ds.figure", "ds.mirror", "ds.deco", "ds.details", "ds.size", "ds.frameW",
            "box.t", "ds.play", "ds.base", "ds.hint", "ds.photo", "ds.text", "ds.textPh", "text.font", "text.bold", "ds.textAt", "ds.view.hint", "ds.info", "ds.photoInfo",
            "ds.warn.pieces", "ds.warn.dropped", "ds.warn.openFont", "ds.warn.deep", "ds.warn.photoTight", "ds.warn.textBase", "ds.done", "ds.figure2", "ds.text2", "ds.text2Ph", "ds.light", "ds.lightD",
            "ds.lightHint", "ds.lightInfo", "tip.cmd.standee"]
            .map(String::from)
            .to_vec();
        keys.extend(OCCASIONS.iter().map(|k| format!("ds.occ.{k}")));
        // die ersten zehn haben eigene Namen, die anderen heißen wie überall
        keys.extend(FRAMES.iter().enumerate().map(|(i, k)| format!("{}.{k}", if i < 10 { "ds.frame" } else { "form" })));
        keys.extend(FIGURES.iter().map(|k| format!("ds.fig.{k}")));
        keys.extend(DECOS.iter().map(|k| format!("ds.deco.{k}")));
        keys.extend(DETAILS.iter().map(|k| format!("ds.det.{k}")));
        keys.extend(BASES.iter().map(|k| format!("ds.base.{k}")));
        keys.extend(PHOTOS.iter().map(|k| format!("ds.photo.{k}")));
        keys.extend(TEXT_AT.iter().map(|k| format!("ds.textAt.{k}")));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
