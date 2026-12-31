//! ETIKETT, SCHLÜSSELANHÄNGER, FOTORAHMEN – Felder und Vorgaben wie src-ui/sp.rs (FIELDS), Teile wie `build` aus
//! core/src/smallparts.rs, Lage wie sp_place in src-ui/gens4.rs (`row_layout`: nebeneinander, mittig, bei zu wenig
//! Platz in mehreren Reihen). Text zum Gravieren (Etikett, Anhänger) wie sp.rs: 10 mm hoch, mittig, Zeilenabstand 140 %,
//! nie fett (fontlib.rs/textshape.rs statt des Nachzeichnens der App), ins Textfeld jedes Teils eingepasst (ornament.rs
//! fitText); geschlossene Umrisse als Fläche (Tasche, -0,5 mm), die Einzellinien-Schrift als Ritzlinien.
use super::{Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::contours::{join, ALL};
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
const KEY_SHAPES: [&str; ALL.len() + 3] = join(&["pill", "round", "rect"], &[]);
const LABEL_SHAPES: [&str; ALL.len() + 11] = join(&crate::signshape::OWN, &[]);
/// gerade Ränder zuerst, dann die Stile der Jahreszeiten, dahinter jeder Umriss (Herz und Sonne sind schon eigene Stile)
const FRAME_STYLES: [&str; ALL.len() + 12] =
    join(&["plain", "rounded", "chamfer", "ticket", "scallop", "waves", "stamp", "film", "oval", "petals", "sun", "leaves", "snow", "heart"], &["heart", "sun"]);
const TEXT_AT: [&str; 2] = ["bottom", "top"];

/// Felder je Teil wie `fields()` in sp.rs
fn fields_of(kind: &str) -> Vec<Field> {
    match kind {
        "label" => vec![
            ("shape", "part.shape", Ty::Sel("rect", &LABEL_SHAPES, "part.shape.")),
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
            ("textAt", "part.textAt", Ty::Sel("bottom", &TEXT_AT, "part.textAt.")),
            ("stand", "part.stand", Ty::Check(false)),
            ("thick", "part.thick", Ty::Num(9.0, 3.0, 40.0, 0.5)),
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

/// Vorgabe-Text wie sp.rs der App (der Anhänger hat einen, damit man die Gravur gleich sieht)
fn default_text(kind: &str) -> String {
    if kind == "keychain" { "Andreas".into() } else { String::new() }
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
        true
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
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Last
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "part"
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
        // wie open_part_dialog der App: Startwert = gespeicherter Wert (Zahl oder Text), dann read(): Zahl in die Grenzen
        // des Fensters, keine Zahl = Vorgabe; Haken: gespeichert und nicht `true` = aus. Auswahl nur aus der Liste (die App
        // zeigte einen fremden Wert als leere Auswahl)
        for (f, v) in self.fields.iter().zip(self.vals.iter_mut()) {
            match (f.2, s.get(f.0)) {
                (Ty::Num(_, lo, hi, _), Some(x)) => {
                    let n = x.as_f64().or_else(|| x.as_str().and_then(|t| t.trim().parse::<f64>().ok()));
                    if let Some(x) = n.filter(|x| x.is_finite()) {
                        *v = Val::N(x.clamp(lo, hi));
                    }
                }
                (Ty::Sel(_, list, _), Some(x)) => {
                    let t = x.as_str().map(String::from).or_else(|| x.as_f64().map(crate::jsmath::js_num));
                    if let Some(x) = t.filter(|x| list.contains(&x.as_str())) {
                        *v = Val::S(x);
                    }
                }
                (Ty::Check(_), Some(x)) => *v = Val::B(x == &Value::Bool(true)),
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
        super::form::card(ui, c.tx, "size");
        // Dicke nur mit Füßen wichtig, Textlage steht beim Text
        let stand = self.fields.iter().zip(&self.vals).any(|(f, v)| f.0 == "stand" && *v == Val::B(true));
        // Etikett und Anhänger als Herz, Katze …: die Höhe ergibt sich aus der Breite. Eckenradius nur, wo es Ecken gibt
        let shape = self.fields.iter().zip(&self.vals).find_map(|(f, v)| if let ("shape", Val::S(s)) = (f.0, v) { Some(s.clone()) } else { None }).unwrap_or_default();
        let on = |key: &str| match key {
            "thick" => stand,
            "height" => !crate::signshape::is_figure(&shape),
            "radius" => crate::signshape::has_corners(&shape),
            _ => true,
        };
        for (f, v) in self.fields.iter().zip(self.vals.iter_mut()) {
            if f.0 == "textAt" {
                continue;
            }
            match (f.2, v) {
                (Ty::Num(_, lo, hi, step), Val::N(x)) => {
                    super::num_on(ui, on(f.0), tx.t(f.1), x, lo, hi, step, "mm");
                }
                (Ty::Sel(_, list, prefix), Val::S(s)) => {
                    let opts: Vec<(String, String)> = list.iter().map(|k| (k.to_string(), if prefix.is_empty() { k.to_string() } else { super::name_of(tx, prefix, k) })).collect();
                    // eigene Bilder: Etikett und Anhänger haben nicht dieselben Formen
                    let id = if (self.kind, f.0) == ("label", "shape") { "lb-shape".to_string() } else { format!("sp-{}", f.0) };
                    super::choose(ui, &id, tx.t(f.1), s, &opts);
                }
                (Ty::Check(_), Val::B(b)) => {
                    super::check(ui, tx.t(f.1), b);
                }
                _ => {}
            }
        }
        if self.has_text() {
            super::form::card(ui, c.tx, "text");
            super::deco_text(ui, tx, tx.t("part.text"), &mut self.text, 40, "");
            if let Some((f, Val::S(v))) = self.fields.iter().zip(self.vals.iter_mut()).find(|(f, _)| f.0 == "textAt") {
                let opts: Vec<(String, String)> = TEXT_AT.iter().map(|k| (k.to_string(), tx.t(&format!("part.textAt.{k}")))).collect();
                super::choose(ui, "sp-textAt", tx.t(f.1), v, &opts);
            }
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
            // kein Platz für den Text: nur sagen, wenn einer da steht
            warn: r["warnings"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).filter(|k| *k != "part.warn.noTextRoom" || !self.text.trim().is_empty()).map(|k| tx.t(k)).chain(warn).collect(),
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
    use std::io::Read;

    /// Fälle der App (tests/fixtures/smallparts-cases.json.gz: Werte und das, was smallPartsGen.ts gerechnet hat)
    fn cases() -> Vec<Value> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/smallparts-cases.json.gz");
        let mut s = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(p).unwrap()).read_to_string(&mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    }

    /// Zwilling: Werte des Falls ins Fenster, aufs Bett wie sp_place der App (rowLayout, toShapes ohne doppelten
    /// Schlusspunkt, erster Ring außen, die übrigen innen) – Punkt für Punkt gleich, auf zwei Betten (eine Reihe / umgebrochen)
    #[test]
    fn same_parts_and_places_as_the_app() {
        let tx = Texts::new("en");
        let mut n = 0;
        for c in cases() {
            let name = c["name"].as_str().unwrap();
            let kind: &'static str = match c["job"]["kind"].as_str().unwrap() {
                "label" => "label",
                "keychain" => "keychain",
                _ => "frame",
            };
            let v = &c["job"]["v"];
            let mut g = Small::new(kind);
            g.text.clear();
            g.load(&v.to_string());
            // Werte außerhalb des Fensters (Lochgröße 0, Rand 4 mm) klemmt das Fenster wie read() der App
            let inside = g.fields.iter().all(|f| match f.2 {
                // Felder, die es in der App noch nicht gab (Füße, Dicke), fehlen in den Fällen
                Ty::Num(_, lo, hi, _) => v.get(f.0).is_none() || v[f.0].as_f64().is_some_and(|x| x >= lo && x <= hi),
                _ => true,
            });
            if !inside {
                let mut want = v.clone();
                for f in &g.fields {
                    if let (Ty::Num(_, lo, hi, _), Some(x)) = (f.2, v[f.0].as_f64()) {
                        want[f.0] = json!(x.clamp(lo, hi));
                    }
                }
                // neue Felder (Textlage, Füße, Dicke) stehen auf ihren Vorgaben
                let mut got = g.values();
                for k in ["shape", "textAt", "stand", "thick"] {
                    if want.get(k).is_none() {
                        got.as_object_mut().unwrap().remove(k);
                    }
                }
                assert_eq!(got, want, "{name}");
                continue;
            }
            for (k, x) in v.as_object().unwrap() {
                let got = &g.values()[k];
                assert!(got == x || got.as_f64().is_some_and(|g| Some(g) == x.as_f64()), "{name}: {k}");
            }
            let want = &c["want"];
            // was die App heute rechnet: smallparts.rs (wasm) mit den Werten des Fensters – Punkt für Punkt.
            // Die Aufnahme stammt noch aus smallParts.ts; Rust weicht davon höchstens um 1e-9 ab (LOOSE, wie
            // same_small_parts_as_typescript in core/src/smallparts.rs)
            let now = build(&Job { kind: kind.to_string(), v: g.values() }).unwrap();
            let cuts: Vec<Multi> = now["parts"].as_array().unwrap().iter().map(|p| serde_json::from_value(p["cut"].clone()).unwrap()).collect();
            let rec: Vec<Multi> = want["parts"].as_array().unwrap().iter().map(|p| serde_json::from_value(p["cut"].clone()).unwrap()).collect();
            assert_eq!(cuts.len(), rec.len(), "{name}");
            for (a, b) in cuts.iter().flatten().flatten().zip(rec.iter().flatten().flatten()) {
                assert_eq!(a.len(), b.len(), "{name}");
                for (p, q) in a.iter().zip(b) {
                    assert!((0..2).all(|k| (p[k] - q[k]).abs() <= 1e-9 * (1.0 + p[k].abs())), "{name}: {p:?} {q:?}");
                }
            }
            for bed in [[400.0, 300.0], [200.0, 150.0]] {
                let o = g.build(&Ctx { tx: &tx, bed, mode: "laser", tool_d: None });
                assert_eq!(o.warn, want["warnings"].as_array().unwrap().iter().map(|k| tx.t(k.as_str().unwrap())).collect::<Vec<_>>(), "{name}");
                assert_eq!(o.parts.len(), cuts.len(), "{name}");
                // rowLayout unabhängig nachgerechnet (5 mm Abstand, 5 mm Rand)
                let boxes: Vec<[f64; 4]> = cuts.iter().map(|m| m.iter().flat_map(|p| p[0].iter()).fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
                let mut rows: Vec<(Vec<usize>, f64, f64)> = Vec::new();
                for (i, b) in boxes.iter().enumerate() {
                    let (w, h) = (b[2] - b[0], b[3] - b[1]);
                    match rows.last_mut() {
                        Some(r) if r.1 + 5.0 + w <= bed[0] - 10.0 => {
                            r.0.push(i);
                            r.1 += 5.0 + w;
                            r.2 = r.2.max(h);
                        }
                        _ => rows.push((vec![i], w, h)),
                    }
                }
                let total = rows.iter().map(|r| r.2).sum::<f64>() + 5.0 * (rows.len() as f64 - 1.0);
                let mut top = if total <= bed[1] - 10.0 { (bed[1] + total) / 2.0 } else { 5.0 + total };
                let mut d = vec![[0.0; 2]; boxes.len()];
                for r in &rows {
                    let mut x = f64::max(5.0, (bed[0] - r.1) / 2.0);
                    for &i in &r.0 {
                        let b = boxes[i];
                        d[i] = [x - b[0], top - r.2 + (r.2 - (b[3] - b[1])) / 2.0 - b[1]];
                        x += b[2] - b[0] + 5.0;
                    }
                    top -= r.2 + 5.0;
                }
                let mut seed = 3;
                let shapes = crate::gens::place(&o, bed, Some("L"), "label", &mut seed);
                let mut k = 0;
                for (i, m) in cuts.iter().enumerate() {
                    let gid = &shapes[k]["groupId"];
                    for poly in m {
                        for (j, ring) in poly.iter().enumerate() {
                            let mut pts: Vec<XY> = ring.iter().map(|q| [(q[0] + d[i][0]) * crate::project::MM_TO_PX, (q[1] + d[i][1]) * crate::project::MM_TO_PX]).collect();
                            if pts.len() > 1 && pts[0] == pts[pts.len() - 1] {
                                pts.pop();
                            }
                            let s = &shapes[k];
                            let got: Vec<XY> = s["points"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect();
                            assert_eq!(got, pts, "{name} {bed:?} part {i} ring {j}");
                            assert_eq!((s["millingMode"].as_str(), s["closed"].as_bool(), &s["groupId"]), (Some(if j == 0 { "outside" } else { "inside" }), Some(true), gid));
                            assert_eq!(s["source"].as_str(), Some(tx.t(&format!("part.{kind}.title")).as_str()));
                            k += 1;
                        }
                    }
                }
                assert_eq!(k, shapes.len(), "{name}");
                n += 1;
            }
        }
        assert_eq!(n, 52);
    }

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

    /// label and photo frame in every shape: the default is what it always was, text sits inside, no warning at the start size
    #[test]
    fn every_shape_of_label_and_frame() {
        let tx = Texts::new("en");
        let mut g = Small::new("label");
        g.load(r#"{"text":"Anna","width":120,"height":45}"#);
        assert_eq!(g.values()["shape"], json!("rect"));
        for (kind, field, list) in [("label", "shape", &LABEL_SHAPES[..]), ("frame", "style", &FRAME_STYLES[..])] {
            let mut g = Small::new(kind);
            g.load(r#"{"text":"Anna","width":120,"height":45,"holes":"2"}"#);
            for v in list {
                g.load(&json!({ field: v }).to_string());
                let c = Ctx { tx: &tx, bed: [1000.0, 1000.0], mode: "laser", tool_d: None };
                let o = g.build(&c);
                assert_eq!(o.parts.len(), if kind == "label" { 1 } else { 3 }, "{v}");
                let bad: Vec<_> = o.warn.iter().filter(|w| **w != tx.t("part.warn.heartPhoto") && **w != tx.t("part.warn.noTextRoom")).collect();
                assert!(bad.is_empty(), "{kind} {v}: {bad:?}");
                let first = &o.parts[0].lines;
                let ring = &first[0].pts;
                let text: Vec<&Line> = first.iter().filter(|l| l.mode == "engraveArea").collect();
                assert_eq!(text.is_empty(), o.warn.contains(&tx.t("part.warn.noTextRoom")), "{kind} {v}");
                assert!(text.iter().flat_map(|l| &l.pts).all(|q| crate::motifs::gap(ring, *q) > 1.0), "{kind} {v}: text over the edge");
                if text.is_empty() {
                    println!("{kind} {v}: no room for the text");
                }
                // ohne Text kein Hinweis, dass er keinen Platz hat
                g.load(r#"{"text":""}"#);
                assert!(!g.build(&c).warn.contains(&tx.t("part.warn.noTextRoom")));
                g.load(r#"{"text":"Anna"}"#);
            }
        }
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
        // unbekannte Schrift: Ersatzschrift mit Hinweis; Fotorahmen: Text ab Werk leer
        g.font = "No Such Font 4711".into();
        let o = g.build(&ctx(&tx));
        assert_eq!(o.warn.len(), 1);
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        let f = Small::new("frame");
        assert_eq!(serde_json::from_str::<Value>(&f.save()).unwrap()["text"].as_str(), Some(""));
        // Anhänger: Vorgabe-Text, gleich mit Gravur
        let k = Small::new("keychain").build(&ctx(&tx));
        assert!(k.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
    }
}
