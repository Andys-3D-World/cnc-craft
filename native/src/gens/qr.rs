//! QR-CODE / STRICHCODE – Felder und Vorgaben wie src-ui/qrw.rs, Formen wie src-ui/qrshapes.rs (code_shapes), Rechnung
//! aus core/src/qrencode.rs und barcode.rs. Der Code wird als geschlossene Umrisse „auf der Linie“ eingefügt, die
//! linke untere Ecke 10 mm vom Bettrand.
use super::{pick, take_enum, take_num, take_text, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::barcode;
use crate::jsmath::to_fixed;
use crate::qrencode::{encode_qr, qr_outlines};
use crate::datamatrix;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 4] = ["qr", "datamatrix", "code128", "ean13"];
const ECCS: [&str; 4] = ["L", "M", "Q", "H"];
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
}

impl Default for Qr {
    fn default() -> Self {
        Qr { text: DEF_TEXT.into(), size: 30.0, ecc: "M".into(), kind: "qr".into(), height: 15.0 }
    }
}

impl Generator for Qr {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie qrw.rs der App: schwarz auf weiß
        use super::look::*;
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
    }
    fn save(&self) -> String {
        json!({ "text": self.text, "size": self.size, "ecc": self.ecc, "kind": self.kind, "height": self.height }).to_string()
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
    }
    fn build(&self, c: &Ctx) -> Out {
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
