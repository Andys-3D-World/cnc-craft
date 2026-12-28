//! QR-CODE / STRICHCODE – Felder und Vorgaben wie src-ui/qrw.rs, Formen wie src-ui/qrshapes.rs (code_shapes), Rechnung
//! aus core/src/qrencode.rs und barcode.rs. Der Code wird als geschlossene Umrisse „auf der Linie“ eingefügt, die
//! linke untere Ecke 10 mm vom Bettrand.
use super::{pick, take_enum, take_num, take_text, Ctx, Generator, Layout, Line, Out, Part, XY};
use super::build3d::{laid, view, Words};
use crate::barcode;
use crate::kit::Piece;
use crate::polyclip::Multi;
use crate::polyoffset::point_in_poly;
use crate::jsmath::to_fixed;
use crate::qrencode::{encode_qr, qr_outlines};
use crate::datamatrix;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 4] = ["qr", "datamatrix", "code128", "ean13"];
const ECCS: [&str; 4] = ["L", "M", "Q", "H"];
/// nur der Code, ein Schild mit Code und Text, dasselbe zum Hinstellen
const FORMS: [&str; 3] = ["code", "sign", "stand"];
const DEF_TEXT: &str = "https://github.com/Andys-3D-World/cnc-craft";
const MAX_TEXT: usize = 4000;

/// Punkte eines QR- oder Data-Matrix-Codes (Zeile 0 oben) und die QR-Version; None = Text passt nicht
pub fn dots(kind: &str, text: &str, ecc: &str) -> Option<(Vec<Vec<bool>>, usize)> {
    if kind == "datamatrix" {
        return datamatrix::encode(text).map(|m| (m, 0));
    }
    encode_qr(text, ecc).map(|c| (c.modules, c.version))
}
/// Strichcode, sonst ein Code aus Punkten
pub fn is_bars(kind: &str) -> bool {
    matches!(kind, "code128" | "ean13")
}

pub struct Qr {
    text: String,
    size: f64,
    ecc: String,
    kind: String,
    height: f64,
    form: String,
    /// Text unter dem Code
    words: Words,
    radius: f64,
    t: f64,
    play: f64,
}
/// Maße des Schilds: Rand um den Code, Platte, Feld für den Text (y nach oben)
struct Sign {
    pieces: Vec<Piece>,
    size: XY,
}
/// geschlossene Umrisse, auch ineinander, als Fläche
fn area_of_loops(loops: &[Vec<XY>]) -> Multi {
    let inside = |i: usize| (0..loops.len()).filter(|&j| j != i && point_in_poly(loops[i][0][0], loops[i][0][1], &loops[j])).collect::<Vec<_>>();
    let deep: Vec<Vec<usize>> = (0..loops.len()).map(inside).collect();
    let ring = |i: usize| crate::flatkit::closed(loops[i].clone());
    (0..loops.len())
        .filter(|i| deep[*i].len() % 2 == 0)
        .map(|i| std::iter::once(ring(i)).chain((0..loops.len()).filter(|j| deep[*j].len() == deep[i].len() + 1 && deep[*j].contains(&i)).map(ring)).collect())
        .collect()
}

impl Default for Qr {
    fn default() -> Self {
        Qr { text: DEF_TEXT.into(), size: 30.0, ecc: "M".into(), kind: "qr".into(), height: 15.0, form: "code".into(), words: Words::new(""), radius: 5.0, t: 4.0, play: 0.1 }
    }
}

impl Qr {
    /// Platte um den Code (`quiet` = freier Rand, den der Leser braucht), darunter der Text, dazu der Fuß mit Schlitz
    fn sign(&self, c: &Ctx, code: &[Line], quiet: f64, tool: f64, warn: &mut Vec<String>) -> Option<Sign> {
        use crate::flatkit::{cut, moved, rect, round_rect};
        let loops: Vec<Vec<XY>> = code.iter().map(|l| l.pts.clone()).collect();
        let marks = area_of_loops(&loops);
        let b = crate::flatkit::span(&marks);
        let (cw, ch) = (self.size.max(5.0), b[3]);
        let rim = quiet.max(4.0);
        let text = !self.words.text.trim().is_empty();
        let th = if text { (cw * 0.18).max(6.0) } else { 0.0 };
        let (w, foot) = (cw + 2.0 * rim, self.form == "stand");
        // unter dem Text noch etwas Luft, beim Aufsteller steckt der Zapfen im Fuß
        let low = if text { rim * 0.6 + th } else { 0.0 };
        let h = low + rim + ch + rim;
        let mut plate = vec![vec![crate::flatkit::closed(round_rect(0.0, 0.0, w, h, self.radius.min(w / 2.0).min(h / 2.0)))]];
        if foot {
            // unten eckig, damit das Schild gerade auf dem Fuß steht; der Zapfen ist halb so breit
            plate = crate::polyclip::run(crate::polyclip::Op::Union, &[plate, rect(0.0, 0.0, w, h / 2.0)]).ok()?;
            plate = crate::kit::with_tenons(plate, &crate::kit::tenons([0.0, 0.0], [w, 0.0], &[[w * 0.25, w * 0.75]], self.t), tool).ok()?;
        }
        let mut engraved = moved(&marks, [rim, low + rim]);
        let mut lines = vec![];
        if text {
            let (a, l) = self.words.fit(c.tx, [rim * 0.6, rim * 0.6, w - rim * 0.6, rim * 0.6 + th], warn);
            engraved.extend(a);
            lines = l;
        }
        let stand = crate::kit::Place { o: [0.0, self.t / 2.0, 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] };
        let at = if foot { stand } else { crate::kit::Place::flat([0.0; 3]) };
        let mut pieces = vec![Piece { marks: engraved, lines, ..Piece::new("qrSign", plate, vec![at]) }];
        if foot {
            // der Fuß ist ein Drittel so tief wie das Schild hoch ist
            let d = (h * 0.4).max(6.0 * self.t).max(30.0);
            let slot = crate::kit::mortises([0.0, 0.0], false, &[[w * 0.25, w * 0.75]], self.t, self.play, tool);
            let base = cut(vec![vec![crate::flatkit::closed(round_rect(-6.0, -d / 2.0, w + 6.0, d / 2.0, self.radius.min(d / 3.0)))]], &slot).ok()?;
            pieces.push(Piece::new("qrFoot", base, vec![crate::kit::Place::flat([0.0, 0.0, -self.t])]));
        }
        Some(Sign { pieces, size: [w, h] })
    }
    /// Schild aus dem fertigen Code; der bleibt für die Hinweise unverändert
    fn board(&self, c: &Ctx, code: &Out, tool: f64, warn: &mut Vec<String>) -> Option<Sign> {
        let lines = &code.parts.first()?.lines;
        // so viel freier Rand gehört zum Code: 4 Punkte beim QR-Code, 1 bei Data Matrix, 10 Striche beim Strichcode
        let quiet = match self.kind.as_str() {
            "qr" => 4.0 * self.size / dots(&self.kind, &self.text, &self.ecc)?.0.len() as f64,
            "datamatrix" => 1.0 * self.size / dots(&self.kind, &self.text, &self.ecc)?.0.len() as f64,
            _ => self.size * 0.1,
        };
        self.sign(c, lines, quiet, tool, warn)
    }
}

impl Generator for Qr {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie qrw.rs der App: schwarz auf weiß
        use super::look::*;
        if self.form != "code" {
            return Look::wood();
        }
        let k = egui::Color32::BLACK;
        Look { legend: false, backdrop: Some((egui::Color32::WHITE, 0.06)), ..Look::of(Paint::wood().fill(k, k).lines(k, k)) }
    }
    fn key(&self) -> &'static str {
        "qrCode"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_qr"
    }
    fn title_key(&self) -> &'static str {
        "qr.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("qr.desc")
    }
    fn place_key(&self) -> &'static str {
        "dlg.insert"
    }
    fn reset(&mut self) {
        *self = Qr::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        take_text(&s, "text", &mut self.text, MAX_TEXT);
        // nur endliche Zahlen; kleiner als die Grenzen des Fensters (Größe 5, Höhe 3) geht nicht
        take_num(&s, "size", &mut self.size, 5.0, f64::MAX);
        take_num(&s, "height", &mut self.height, 3.0, f64::MAX);
        take_enum(&s, "ecc", &mut self.ecc, &ECCS);
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        take_enum(&s, "form", &mut self.form, &FORMS);
        self.words.load(&s["sign"]);
        take_num(&s, "radius", &mut self.radius, 0.0, 200.0);
        take_num(&s, "t", &mut self.t, 1.0, 20.0);
        take_num(&s, "play", &mut self.play, 0.0, 1.0);
    }
    fn save(&self) -> String {
        let mut sign = json!({});
        self.words.save(&mut sign);
        json!({ "text": self.text, "size": self.size, "ecc": self.ecc, "kind": self.kind, "height": self.height, "form": self.form, "sign": sign, "radius": self.radius,
            "t": self.t, "play": self.play })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "text");
        super::form::wide(ui, "text", |ui| ui.add(egui::TextEdit::multiline(&mut self.text).desired_rows(3).desired_width(super::form::FULL)));
        self.text = self.text.chars().take(MAX_TEXT).collect();
        super::form::card(ui, c.tx, "size");
        pick(ui, tx, "qr-kind", tx.t("qr.kind"), &mut self.kind, &KINDS, "qr.kind.");
        let bars = is_bars(&self.kind);
        if bars {
            super::num(ui, tx.t("qr.height"), &mut self.height, 3.0, 1000.0, 1.0, "mm");
        }
        super::num(ui, tx.t(if bars { "qr.width" } else { "qr.size" }), &mut self.size, 5.0, 5000.0, 1.0, "mm");
        // Data Matrix hat eine feste Fehlerkorrektur
        if self.kind == "qr" {
            pick(ui, tx, "qr-ecc", tx.t("qr.ecc"), &mut self.ecc, &ECCS, "qr.ecc.");
        }
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "qr-form", tx.t("qr.form"), &mut self.form, &FORMS, "qr.form.");
        if self.form != "code" {
            self.words.fields(ui, tx, "qr-sign", tx.t("qr.under"));
            super::num(ui, tx.t("part.radius"), &mut self.radius, 0.0, 200.0, 0.5, "mm");
        }
        if self.form == "stand" {
            super::form::card(ui, c.tx, "fit");
            super::num(ui, tx.t("box.t"), &mut self.t, 1.0, 20.0, 0.1, "mm");
            super::num(ui, tx.t("ds.play"), &mut self.play, 0.0, 1.0, 0.05, "mm");
        }
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn has3d(&self) -> bool {
        self.form == "stand"
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let s = self.board(c, &self.code(c), 0.0, &mut vec![]);
        Some((view(&s.map(|s| s.pieces).unwrap_or_default()), self.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let mut out = self.code(c);
        if self.form == "code" || out.parts.is_empty() {
            return out;
        }
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let mut warn = std::mem::take(&mut out.warn);
        let Some(s) = self.board(c, &out, tool, &mut warn) else {
            return Out { warn: vec![c.tx.t("osg.warnCalc")], ..Out::default() };
        };
        let l = laid(c.tx, &s.pieces, c.bed);
        warn.extend(super::platelist::bed_warnings(c.tx, &l));
        out.info.push(c.tx.tv("qr.signInfo", &[("w", to_fixed(s.size[0], 1)), ("h", to_fixed(s.size[1], 1))]));
        if self.form == "stand" {
            out.info.push(c.tx.t("qr.standHow"));
        }
        Out { layout: Layout::Keep, warn, done: c.tx.tv("qr.signDone", &[("n", l.parts.len().to_string())]), parts: l.parts, ..out }
    }
}

impl Qr {
    /// nur der Code, links unten bei 0 | 0
    fn code(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let (size, bars) = (self.size.max(5.0), is_bars(&self.kind));
        let mut out = Out { layout: Layout::Offset([10.0, 10.0]), ..Default::default() };
        if !bars {
            // ohne Text kein QR-Code (die Vorschau zeigt nichts)
            if self.text.is_empty() {
                return out;
            }
            let dm = self.kind == "datamatrix";
            let Some((dots, version)) = dots(&self.kind, &self.text, &self.ecc) else {
                out.info = vec![tx.t(if dm { "qr.dmLong" } else { "qr.tooLong" })];
                return out;
            };
            let n = dots.len() as f64;
            let md = size / n;
            // wie code_shapes: Spitzen oben (y nach oben), je Umriss eine geschlossene Linie
            let lines: Vec<Line> = qr_outlines(&dots).iter().map(|lp| Line::closed(lp.iter().map(|q| [q.x as f64 * md, (n - q.y as f64) * md]).collect(), "on-line")).collect();
            out.done = tx.tv("qr.done", &[("n", lines.len().to_string())]);
            let (count, mm) = (("n", dots.len().to_string()), ("mm", to_fixed(md, 2)));
            out.info = if dm { vec![tx.tv("qr.dmInfo", &[count, mm]), tx.t("qr.dmHint")] } else { vec![tx.tv("qr.info", &[("v", version.to_string()), count, mm])] };
            if md < 0.5 {
                out.warn = vec![tx.t("qr.small")];
            }
            out.parts = vec![Part { lines, label: if dm { "Data Matrix" } else { "QR" }.into() }];
            return out;
        }
        let code = barcode::parts(&json!({ "op": "bars", "kind": self.kind, "text": self.text })).ok().map(|v| v["code"].clone()).filter(|v| !v.is_null());
        let Some(code) = code else {
            if !self.text.is_empty() {
                out.info = vec![tx.t(if self.kind == "ean13" { "qr.eanBad" } else { "qr.c128Bad" })];
            }
            return out;
        };
        let width = code["width"].as_f64().unwrap_or(1.0);
        let m = size / width;
        let h = self.height.max(1.0);
        let lines: Vec<Line> = code["bars"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|k| {
                let (kx, kw) = (k["x"].as_f64().unwrap_or(0.0), k["w"].as_f64().unwrap_or(0.0));
                let pts: Vec<XY> = [(kx, 0.0), (kx + kw, 0.0), (kx + kw, 1.0), (kx, 1.0)].iter().map(|&(x, y)| [x * m, y * h]).collect();
                Line::closed(pts, "on-line")
            })
            .collect();
        out.done = tx.tv("qr.barDone", &[("n", lines.len().to_string())]);
        out.info = vec![tx.tv("qr.barInfo", &[("text", code["text"].as_str().unwrap_or("").to_string()), ("mm", to_fixed(m, 2))])];
        if m < 0.25 {
            out.warn = vec![tx.t("qr.barSmall")];
        }
        out.parts = vec![Part { lines, label: "Barcode".into() }];
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [300.0, 300.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn default_qr_fits_the_size_and_sits_ten_mm_from_the_corner() {
        let tx = Texts::new("en");
        let o = Qr::default().build(&ctx(&tx));
        assert_eq!(o.layout, Layout::Offset([10.0, 10.0]));
        let pts = || o.parts[0].lines.iter().flat_map(|l| l.pts.iter());
        let (x1, y1) = (pts().map(|p| p[0]).fold(f64::MIN, f64::max), pts().map(|p| p[1]).fold(f64::MIN, f64::max));
        let (x0, y0) = (pts().map(|p| p[0]).fold(f64::MAX, f64::min), pts().map(|p| p[1]).fold(f64::MAX, f64::min));
        // der Code füllt 30 × 30 mm von 0 bis 30
        assert!(x0 >= 0.0 && y0 >= 0.0 && (x1 - 30.0).abs() < 1e-9 && (y1 - 30.0).abs() < 1e-9, "{x0} {y0} {x1} {y1}");
        assert!(o.parts[0].lines.iter().all(|l| l.closed && l.mode == "on-line"));
        assert!(o.info[0].contains("dots"), "{:?}", o.info);
    }

    /// Schild und Aufsteller: Code mit freiem Rand auf der Platte, der Text darunter, der Fuß passt auf den Zapfen
    #[test]
    fn signs_carry_the_code_and_the_text() {
        let tx = Texts::new("de");
        for kind in KINDS {
            for (form, n) in [("sign", 1), ("stand", 2)] {
                for text in ["", "Scan mich"] {
                    for (mode, tool) in [("laser", None), ("mill", Some(2.0))] {
                        let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                        let mut g = Qr::default();
                        g.load(&json!({ "kind": kind, "text": if kind == "ean13" { "400638133393" } else { "CNC-2026" }, "size": 60, "form": form, "sign": { "text": text } }).to_string());
                        let name = format!("{kind} {form} {text} {mode}");
                        let s = g.board(&c, &g.code(&c), tool.unwrap_or(0.0), &mut vec![]).unwrap();
                        super::super::build3d::check_kit(&name, &s.pieces, g.t);
                        let o = g.build(&c);
                        assert_eq!((o.parts.len(), o.warn.len()), (n, 0), "{name} {:?}", o.warn);
                        // so viel Fläche wie der Code allein, der Text kommt dazu
                        let alone: f64 = crate::flatkit::material(&area_of_loops(&g.code(&c).parts[0].lines.iter().map(|l| l.pts.clone()).collect::<Vec<_>>()));
                        let both = crate::flatkit::material(&s.pieces[0].marks);
                        assert!(alone > 100.0 && if text.is_empty() { (both - alone).abs() < 1e-6 } else { both > alone + 20.0 }, "{name} {alone} {both}");
                        let mut again = Qr::default();
                        again.load(&g.save());
                        assert_eq!(again.save(), g.save(), "{name}");
                    }
                }
            }
        }
    }

    /// Data Matrix: durchgehende Linie links und unten, größer als erlaubt gibt eine Absage
    #[test]
    fn data_matrix_has_its_solid_border() {
        let tx = Texts::new("en");
        let mut g = Qr { kind: "datamatrix".into(), text: "123456".into(), size: 10.0, ..Default::default() };
        let o = g.build(&ctx(&tx));
        // sechs Ziffern passen in 10 × 10 Punkte: ein Punkt ist 1 mm
        assert!(o.ok() && o.info[0].contains("10 × 10") && o.info[0].contains("1.00"), "{:?}", o.info);
        // Umrisse zusammen decken die linke Spalte und die unterste Zeile ganz ab
        let inside = |x: f64, y: f64| o.parts[0].lines.iter().filter(|l| crate::polyoffset::point_in_poly(x, y, &l.pts)).count() % 2 == 1;
        assert!((0..10).all(|i| inside(0.5, i as f64 + 0.5) && inside(i as f64 + 0.5, 0.5)));
        // rechts und oben wechselt es
        assert!((0..9).all(|i| inside(9.5, i as f64 + 0.5) != inside(9.5, i as f64 + 1.5) && inside(i as f64 + 0.5, 9.5) != inside(i as f64 + 1.5, 9.5)));
        g.text = "x".repeat(4000);
        assert!(!g.build(&ctx(&tx)).ok());
    }

    #[test]
    fn ean13_makes_bars_and_a_wrong_number_makes_nothing() {
        let tx = Texts::new("en");
        let mut g = Qr::default();
        g.kind = "ean13".into();
        g.text = "4006381333931".into();
        g.size = 37.29;
        let o = g.build(&ctx(&tx));
        // 95 Module, 37,29 mm → 0,39 mm je Modul; Strichhöhe 15 mm
        assert!(o.ok() && o.info[0].contains("0.39"), "{:?}", o.info);
        assert!(o.parts[0].lines.iter().all(|l| l.pts.iter().all(|p| p[1] == 0.0 || p[1] == 15.0)));
        g.text = "12345".into();
        let o = g.build(&ctx(&tx));
        assert!(!o.ok() && o.info[0].contains("EAN-13"), "{:?}", o.info);
        g.kind = "qr".into();
        g.text.clear();
        assert!(!g.build(&ctx(&tx)).ok());
    }
}
