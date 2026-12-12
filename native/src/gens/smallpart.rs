//! ETIKETT, SCHLÜSSELANHÄNGER, FOTORAHMEN – Felder und Vorgaben wie src-ui/sp.rs (FIELDS), Teile wie `build` aus
//! src-tauri/src/smallparts.rs, Lage wie sp_place in src-ui/gens4.rs (`row_layout`: nebeneinander, mittig, bei zu wenig
//! Platz in mehreren Reihen). Text zum Gravieren (Etikett, Anhänger) wie sp.rs: 10 mm hoch, mittig, Zeilenabstand 140 %,
//! nie fett (fontlib.rs/textshape.rs statt des Nachzeichnens der App), ins Textfeld jedes Teils eingepasst (ornament.rs
//! fitText); geschlossene Umrisse als Fläche (Tasche, -0,5 mm), die Einzellinien-Schrift als Ritzlinien.
use super::{Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::fontlib::{self, Fail};
use crate::jsmath::to_fixed;
use crate::polyclip::Multi;
use crate::smallparts::{build, row_layout, Job};
use crate::textshape::FALLBACK_FONT;
use eframe::egui;
use serde_json::{json, Map, Value};

#[derive(Clone, Copy)]
enum Ty {
    /// Vorgabe, kleinster, größter Wert, Schritt
    Num(f64, f64, f64, f64),
    /// Vorgabe, Werte, Text-Schlüssel vor dem Wert (leer = der Wert selbst)
    Sel(&'static str, &'static [&'static str], &'static str),
    Check(bool),
}
type Field = (&'static str, &'static str, Ty);

const HOLES: [&str; 3] = ["0", "1", "2"];
const KEY_SHAPES: [&str; 3] = ["pill", "round", "rect"];
const FRAME_STYLES: [&str; 3] = ["plain", "rounded", "scallop"];

/// Felder je Teil wie `fields()` in sp.rs
fn fields_of(kind: &str) -> Vec<Field> {
    match kind {
        "label" => vec![
            ("width", "part.width", Ty::Num(80.0, 10.0, 1000.0, 1.0)),
            ("height", "part.height", Ty::Num(30.0, 5.0, 1000.0, 1.0)),
            ("radius", "part.radius", Ty::Num(4.0, 0.0, 200.0, 0.5)),
            ("holes", "part.holes", Ty::Sel("1", &HOLES, "")),
            ("holeD", "part.holeD", Ty::Num(4.0, 0.5, 50.0, 0.5)),
        ],
        "keychain" => vec![
            ("shape", "part.shape", Ty::Sel("pill", &KEY_SHAPES, "part.shape.")),
            ("width", "part.width", Ty::Num(60.0, 15.0, 300.0, 1.0)),
            ("height", "part.height", Ty::Num(22.0, 8.0, 200.0, 1.0)),
            ("holeD", "part.holeD", Ty::Num(5.0, 2.0, 30.0, 0.5)),
            ("ring", "part.ring", Ty::Num(3.0, 1.0, 20.0, 0.5)),
        ],
        _ => vec![
            ("photoW", "part.photoW", Ty::Num(100.0, 20.0, 1000.0, 1.0)),
            ("photoH", "part.photoH", Ty::Num(150.0, 20.0, 1000.0, 1.0)),
            ("border", "part.border", Ty::Num(20.0, 5.0, 200.0, 1.0)),
            ("overlap", "part.overlap", Ty::Num(4.0, 1.0, 30.0, 0.5)),
            ("clear", "part.clear", Ty::Num(0.5, 0.0, 5.0, 0.1)),
            ("style", "part.style", Ty::Sel("rounded", &FRAME_STYLES, "part.style.")),
            ("hanger", "part.hanger", Ty::Check(true)),
        ],
    }
}

#[derive(Clone, PartialEq)]
enum Val {
    N(f64),
    S(String),
    B(bool),
}

pub struct Small {
    kind: &'static str,
    fields: Vec<Field>,
    vals: Vec<Val>,
    /// Text zum Gravieren (nicht beim Fotorahmen) und seine Schrift
    text: String,
    font: String,
}

/// Vorgabe-Text (der Anhänger hat einen, damit man die Gravur gleich sieht)
fn default_text(kind: &str) -> String {
    if kind == "keychain" { "CNC Craft".into() } else { String::new() }
}

fn defaults(fields: &[Field]) -> Vec<Val> {
    fields
        .iter()
        .map(|f| match f.2 {
            Ty::Num(d, ..) => Val::N(d),
            Ty::Sel(d, ..) => Val::S(d.to_string()),
            Ty::Check(d) => Val::B(d),
        })
        .collect()
}

impl Small {
    pub fn new(kind: &'static str) -> Self {
        let fields = fields_of(kind);
        Small { kind, vals: defaults(&fields), fields, text: default_text(kind), font: FALLBACK_FONT.into() }
    }
    fn has_text(&self) -> bool {
        self.kind != "frame"
    }
    fn values(&self) -> Value {
        let mut m = Map::new();
        for (f, v) in self.fields.iter().zip(&self.vals) {
            m.insert(
                f.0.to_string(),
                match v {
                    Val::N(x) => json!(x),
                    Val::S(s) => json!(s),
                    Val::B(b) => json!(b),
                },
            );
        }
        Value::Object(m)
    }
}

impl Generator for Small {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie sp.rs der App: helles Holz, dunkle Kante, Gravur dunkel
        use super::look::*;
        Look::of(Paint::wood().fill(egui::Color32::from_rgb(0xd8, 0xa5, 0x6a), INK).lines(INK, BURN))
    }
    fn key(&self) -> &'static str {
        self.kind
    }
    fn store_key(&self) -> &'static str {
        match self.kind {
            "label" => "cnc_craft_part_label",
            "keychain" => "cnc_craft_part_keychain",
            _ => "cnc_craft_part_frame",
        }
    }
    fn title_key(&self) -> &'static str {
        match self.kind {
            "label" => "part.label.title",
            "keychain" => "part.keychain.title",
            _ => "part.frame.title",
        }
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some(match self.kind {
            "label" => "part.label.desc",
            "keychain" => "part.keychain.desc",
            _ => "part.frame.desc",
        })
    }
    fn place_key(&self) -> &'static str {
        "dlg.insert"
    }
    fn reset(&mut self) {
        self.vals = defaults(&self.fields);
        self.text = default_text(self.kind);
        self.font = FALLBACK_FONT.into();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // nur Werte der passenden Art übernehmen (matchDefaults), Zahlen dann in die Grenzen des Fensters (read())
        for (f, v) in self.fields.iter().zip(self.vals.iter_mut()) {
            match (f.2, s.get(f.0)) {
                (Ty::Num(_, lo, hi, _), Some(x)) => {
                    if let Some(x) = x.as_f64().filter(|x| x.is_finite()) {
                        *v = Val::N(x.clamp(lo, hi));
                    }
                }
                (Ty::Sel(_, list, _), Some(x)) => {
                    if let Some(x) = x.as_str().filter(|x| list.contains(x)) {
                        *v = Val::S(x.to_string());
                    }
                }
                (Ty::Check(_), Some(Value::Bool(b))) => *v = Val::B(*b),
                _ => {}
            }
        }
        if self.has_text() {
            super::take_text(&s, "text", &mut self.text, 40);
            if let Some(f) = s.get("font").and_then(|f| f.as_str()).filter(|f| !f.trim().is_empty()) {
                self.font = f.chars().take(60).collect();
            }
        }
    }
    fn save(&self) -> String {
        // wie sp_insert der App: Werte, beim Etikett und Anhänger dazu Text und Schrift
        let mut v = self.values();
        if self.has_text() {
            v["text"] = self.text.clone().into();
            v["font"] = self.font.clone().into();
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        for (f, v) in self.fields.iter().zip(self.vals.iter_mut()) {
            match (f.2, v) {
                (Ty::Num(_, lo, hi, step), Val::N(x)) => {
                    super::num(ui, tx.t(f.1), x, lo, hi, step, "mm");
                }
                (Ty::Sel(_, list, prefix), Val::S(s)) => {
                    ui.label(tx.t(f.1));
                    let shown = if prefix.is_empty() { s.clone() } else { tx.t(&format!("{prefix}{s}")) };
                    egui::ComboBox::from_id_salt(("sp", f.0)).selected_text(shown).width(180.0).show_ui(ui, |ui| {
                        for k in list {
                            ui.selectable_value(s, k.to_string(), if prefix.is_empty() { k.to_string() } else { tx.t(&format!("{prefix}{k}")) });
                        }
                    });
                    ui.end_row();
                }
                (Ty::Check(_), Val::B(b)) => {
                    super::check(ui, tx.t(f.1), b);
                }
                _ => {}
            }
        }
        if self.has_text() {
            super::text(ui, tx.t("part.text"), &mut self.text, 40);
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, &format!("sp-{}", self.kind), &mut self.font);
            ui.end_row();
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let Ok(r) = build(&Job { kind: self.kind.to_string(), v: self.values() }) else { return Out::default() };
        let name = tx.t(self.title_key());
        // je Teil: Ringe der Fläche (außen / Löcher), Rahmen für die Anordnung
        let cut_of = |p: &Value| -> Vec<Vec<Vec<XY>>> {
            p["cut"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|poly| {
                    poly.as_array().into_iter().flatten().map(|ring| ring.as_array().into_iter().flatten().map(|q| [q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN)]).collect()).collect()
                })
                .collect()
        };
        let cuts: Vec<Vec<Vec<Vec<XY>>>> = r["parts"].as_array().into_iter().flatten().map(cut_of).collect();
        let boxes: Vec<[f64; 4]> = cuts
            .iter()
            .map(|m| m.iter().filter_map(|poly| poly.first()).flatten().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]))
            .collect();
        let spots = row_layout(&boxes, c.bed[0], c.bed[1], 5.0, 5.0);
        let mut warn: Vec<String> = Vec::new();
        let txt = if self.has_text() && !self.text.trim().is_empty() {
            match fontlib::plate_text(&self.text, &self.font, false, 140.0) {
                Ok((t, missing)) => {
                    if missing {
                        warn.push(tx.tv("text.fontMissing", &[("font", self.font.clone()), ("fallback", FALLBACK_FONT.into())]));
                    }
                    Some(t)
                }
                Err(e) => {
                    warn.push(match e {
                        Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                        _ => tx.t("nat.fontsMissing"),
                    });
                    None
                }
            }
        } else {
            None
        };
        let mut parts = Vec::new();
        for (((m, b), s), p) in cuts.iter().zip(&boxes).zip(&spots).zip(r["parts"].as_array().into_iter().flatten()) {
            let (dx, dy) = (s[0] - b[0], s[1] - b[1]);
            let mut lines: Vec<Line> = m
                .iter()
                .flat_map(|poly| {
                    poly.iter().enumerate().map(|(i, ring)| Line::closed(ring.iter().map(|q| [q[0] + dx, q[1] + dy]).collect(), if i == 0 { "outside" } else { "inside" }))
                })
                .collect();
            if let (Some(t), false) = (&txt, p["textBox"].is_null()) {
                lines.extend(engraving(t, &p["textBox"], [dx, dy]));
            }
            parts.push(Part { lines, label: name.clone() });
        }
        let n = parts.len();
        let (w, h) = boxes.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(w, h), b| (w.max(b[2] - b[0]), h.max(b[3] - b[1])));
        Out {
            parts,
            layout: Layout::Offset([0.0, 0.0]),
            info: vec![tx.tv("part.info", &[("n", n.to_string()), ("w", to_fixed(w, 1)), ("h", to_fixed(h, 1))])],
            warn: r["warnings"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(|k| tx.t(k))).chain(warn).collect(),
            done: tx.tv("part.done", &[("n", n.to_string())]),
        }
    }
}

/// Gravur eines Teils: Text ins Textfeld eingepasst (fitText wie sp.rs), Fläche als Tasche, Linien als Ritzlinien
fn engraving(t: &Value, text_box: &Value, d: XY) -> Vec<Line> {
    let Ok(fit) = crate::ornament::parts(&json!({ "op": "fitText", "text": t, "box": text_box, "pct": 100 })) else { return Vec::new() };
    let area: Multi = serde_json::from_value(fit["area"].clone()).unwrap_or_default();
    let mut out: Vec<Line> = area.iter().flatten().map(|ring| Line::closed(ring.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), "engraveArea")).collect();
    for l in fit["lines"].as_array().into_iter().flatten() {
        let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap_or_default().iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
        out.push(Line { pts, closed: l["closed"].as_bool().unwrap_or(false), mode: "engrave" });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn label_is_one_part_with_one_hole_in_the_bed_middle() {
        let tx = Texts::new("en");
        let o = Small::new("label").build(&ctx(&tx));
        assert_eq!(o.parts.len(), 1);
        let lines = &o.parts[0].lines;
        assert_eq!((lines.len(), lines[0].mode, lines[1].mode), (2, "outside", "inside"));
        let b = lines[0].pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        // 80 × 30 mm, Mitte des Betts (200 | 150)
        assert!((b[2] - b[0] - 80.0).abs() < 1e-9 && ((b[0] + b[2]) / 2.0 - 200.0).abs() < 1e-9 && ((b[1] + b[3]) / 2.0 - 150.0).abs() < 1e-9, "{b:?}");
    }

    #[test]
    fn frame_has_three_layers_side_by_side_and_keychain_an_eyelet() {
        let tx = Texts::new("en");
        let o = Small::new("frame").build(&ctx(&tx));
        assert_eq!(o.parts.len(), 3);
        // vorn: Rahmen + Fenster, hinten: Rahmen + 2 Aufhängelöcher
        assert_eq!((o.parts[0].lines.len(), o.parts[2].lines.len()), (2, 3));
        let k = Small::new("keychain").build(&ctx(&tx));
        // Umriss + Öse (dazu die Gravur des Vorgabe-Texts)
        assert_eq!((k.parts.len(), k.parts[0].lines.iter().filter(|l| l.mode != "engraveArea").count()), (1, 2));
        let mut g = Small::new("keychain");
        g.load(r#"{"shape":"round","width":5000,"ring":1}"#);
        assert_eq!(g.values()["width"], json!(300.0));
        assert_eq!(g.build(&ctx(&tx)).warn.len(), 1);
    }

    #[test]
    fn text_is_engraved_inside_the_part_and_saved() {
        let tx = Texts::new("en");
        let mut g = Small::new("label");
        // ohne Text: nur Umriss und Loch
        assert_eq!(g.build(&ctx(&tx)).parts[0].lines.len(), 2);
        g.load(r#"{"text":"OK","font":"Lobster","width":90}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.warn.is_empty(), "{:?}", o.warn);
        let lines = &o.parts[0].lines;
        let eng: Vec<&Line> = lines.iter().filter(|l| l.mode == "engraveArea").collect();
        // Lobster: „O“ und „K“ berühren sich, werden eine Fläche (die Schreibschrift-Form des O hat kein Loch)
        assert!(eng.len() >= 2, "{}", eng.len());
        // die Gravur liegt im Etikett
        let bb = |ls: &[&Line]| ls.iter().flat_map(|l| l.pts.iter()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        let (outer, e) = (bb(&[&lines[0]]), bb(&eng));
        assert!(e[0] > outer[0] && e[2] < outer[2] && e[1] > outer[1] && e[3] < outer[3], "{e:?} in {outer:?}");
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((s["text"].as_str(), s["font"].as_str(), s["width"].as_f64()), (Some("OK"), Some("Lobster"), Some(90.0)));
        // Einzellinien-Schrift: Ritzlinien
        g.font = crate::textshape::SINGLE_LINE_FONT.into();
        let o = g.build(&ctx(&tx));
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "engrave") && !o.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        // unbekannte Schrift: Ersatzschrift mit Hinweis; Fotorahmen hat keinen Text
        g.font = "No Such Font 4711".into();
        let o = g.build(&ctx(&tx));
        assert_eq!(o.warn.len(), 1);
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        let f = Small::new("frame");
        assert!(serde_json::from_str::<Value>(&f.save()).unwrap().get("text").is_none());
        // Anhänger: Vorgabe-Text, gleich mit Gravur
        let k = Small::new("keychain").build(&ctx(&tx));
        assert!(k.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
    }
}
