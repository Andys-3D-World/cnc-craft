//! LED-SCHILD – Fenster zur Rechnung aus core/src/ledsign.rs: Scheibe mit gravierter Schrift und Sockel aus Schichten.
//! Symbole kommen wie bei allen Generatoren über die Symbol-Karte dazu.
use super::boxkit::{area_lines, hint};
use super::orn::trace;
use super::platelist::{bed_warnings, lay, panels};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Line, Out, XY};
use crate::jsmath::to_fixed;
use crate::ledsign::{fit, sign, Opts, Sign, MIN_WALL, MORE, SHAPES};
use crate::textshape::FALLBACK_FONT;
use eframe::egui;
use serde_json::{json, Value};

fn defaults() -> Opts {
    Opts { shape: "arch".into(), w: 150.0, h: 130.0, radius: 10.0, ta: 3.0, tb: 4.0, base: 40.0, play: 0.2, deep: 12.0, strip: 10.0, led_h: 4.0, cable: 5.0, tool: 0.0 }
}
pub struct LedSign {
    pub o: Opts,
    text: String,
    font: String,
    bold: bool,
    /// von hinten graviert: Schrift spiegeln
    mirror: bool,
}
impl Default for LedSign {
    fn default() -> Self {
        LedSign { o: defaults(), text: "Hallo".into(), font: FALLBACK_FONT.into(), bold: false, mirror: false }
    }
}
/// Ringe der Gravur: geschlossene Flächen und offene Linien
type Marks = (Vec<Vec<XY>>, Vec<Vec<XY>>);

impl LedSign {
    fn calc(&self, c: &Ctx) -> Opts {
        Opts { tool: if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 }, ..self.o.clone() }
    }
    fn marks(&self, c: &Ctx, s: &Sign, warn: &mut Vec<String>, mirror: bool) -> Marks {
        if self.text.trim().is_empty() {
            return Default::default();
        }
        let t = trace(c.tx, self.text.trim(), &self.font, self.bold, 130.0, warn);
        let mut all: Vec<Vec<XY>> = t.area.iter().flatten().cloned().collect();
        let n = all.len();
        all.extend(t.lines.iter().map(|l| {
            let mut p = l.pts.clone();
            p.extend(l.closed.then(|| l.pts.first().copied()).flatten());
            p
        }));
        let mut all = fit(&all, s.free);
        if mirror {
            all.iter_mut().flatten().for_each(|q| q[0] = -q[0]);
        }
        let lines = if all.len() > n { all.split_off(n) } else { vec![] };
        (all, lines)
    }
}

impl Generator for LedSign {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        use super::look::*;
        // die Scheibe hell und bläulich, der Sockel aus Holz
        let glass = Paint::wood().fill(egui::Color32::from_rgb(0xbf, 0xe3, 0xf5), egui::Color32::from_rgb(0x3d, 0x7f, 0xa6)).lines(egui::Color32::from_rgb(0x1d, 0x5f, 0x86), egui::Color32::WHITE);
        Look::wood().with_parts((0..out.parts.len()).map(|i| if i == 0 { glass } else { Paint::wood() }).collect())
    }
    fn key(&self) -> &'static str {
        "ledSign"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_led_sign"
    }
    fn title_key(&self) -> &'static str {
        "lsg.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lsg.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_num(&s, "w", &mut o.w, 50.0, 1000.0);
        take_num(&s, "h", &mut o.h, 40.0, 1000.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 200.0);
        take_num(&s, "ta", &mut o.ta, 1.5, 15.0);
        take_num(&s, "tb", &mut o.tb, 1.5, 20.0);
        take_num(&s, "base", &mut o.base, 20.0, 200.0);
        take_num(&s, "play", &mut o.play, 0.0, 1.0);
        take_num(&s, "deep", &mut o.deep, 5.0, 60.0);
        take_num(&s, "strip", &mut o.strip, 3.0, 30.0);
        take_num(&s, "ledH", &mut o.led_h, 1.0, 20.0);
        take_num(&s, "cable", &mut o.cable, 2.0, 20.0);
        take_text(&s, "text", &mut self.text, 80);
        take_text(&s, "font", &mut self.font, 60);
        take_bool(&s, "bold", &mut self.bold);
        take_bool(&s, "mirror", &mut self.mirror);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "shape": o.shape, "w": o.w, "h": o.h, "radius": o.radius, "ta": o.ta, "tb": o.tb, "base": o.base, "play": o.play, "deep": o.deep,
            "strip": o.strip, "ledH": o.led_h, "cable": o.cable, "text": self.text, "font": self.font, "bold": self.bold, "mirror": self.mirror })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "text");
        super::deco_text(ui, tx, tx.t("ds.text"), &mut self.text, 80, "");
        if !self.text.trim().is_empty() {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "lsg", &mut self.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut self.bold);
            check(ui, tx.t("lsg.mirror"), &mut self.mirror);
            hint(ui, tx.t("lsg.mirrorHint"));
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "lsg-shape", tx.t("part.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "lsg.shape.");
        num(ui, tx.t("part.width"), &mut o.w, 50.0, 1000.0, 1.0, "mm");
        if !matches!(o.shape.as_str(), "round" | "hexagon") {
            num(ui, tx.t("part.height"), &mut o.h, 40.0, 1000.0, 1.0, "mm");
        }
        if o.shape == "rect" {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "light");
        num(ui, tx.t("lsg.strip"), &mut o.strip, 3.0, 30.0, 0.5, "mm");
        num(ui, tx.t("lsg.ledH"), &mut o.led_h, 1.0, 20.0, 0.5, "mm");
        num(ui, tx.t("lsg.cable"), &mut o.cable, 2.0, 20.0, 0.5, "mm");
        hint(ui, tx.t("lsg.ledHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("lsg.ta"), &mut o.ta, 1.5, 15.0, 0.1, "mm");
        num(ui, tx.t("lsg.tb"), &mut o.tb, 1.5, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        num(ui, tx.t("lsg.deep"), &mut o.deep, 5.0, 60.0, 1.0, "mm");
        num(ui, tx.t("lsg.base"), &mut o.base, 20.0, 200.0, 1.0, "mm");
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "lsg.view"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let o = Opts { tool: 0.0, ..self.calc(c) };
        let s = sign(&o).unwrap_or_default();
        let (t, k) = (o.ta, o.tb / o.ta);
        let mut out = vec![];
        let top = s.layers.len() as f64 * o.tb;
        for (i, (_, a)) in s.layers.iter().enumerate() {
            // Rinne und Kabel-Auslass zeigen nach hinten
            out.extend(panels("ledBase", a, &json!({ "o": [0, 0, i as f64 * o.tb], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, k] }), None, &[]));
        }
        // in der Ansicht immer lesbar von vorn
        let (area, _) = self.marks(c, &s, &mut vec![], false);
        out.extend(panels("ledPlate", &s.plate, &json!({ "o": [0, t / 2.0, top], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] }), Some([0x86, 0xaf, 0xc4]), &area).into_iter().map(|mut p| {
            // klares Acryl, die Gravur leuchtet
            (p["clear"], p["markK"]) = (json!(true), json!(1.5));
            p
        }));
        Some((Value::Array(out), t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.calc(c));
        let Ok(s) = sign(&o) else { return Out::default() };
        let mut warn = vec![];
        let (area, lines) = self.marks(c, &s, &mut warn, self.mirror);
        let mut plate = area_lines(&s.plate, [0.0, 0.0]);
        plate.extend(area.into_iter().map(|mut r| {
            if r.len() > 1 && r[0] == r[r.len() - 1] {
                r.pop();
            }
            Line::closed(r, "engraveArea")
        }));
        plate.extend(lines.into_iter().map(|l| Line::open(l, "engrave")));
        let mut list = vec![(plate, tx.t("lsg.p.plate"))];
        list.extend(s.layers.iter().enumerate().map(|(i, (n, a))| (area_lines(a, [0.0, 0.0]), format!("{} {}", tx.t(&format!("lsg.p.{n}")), i + 1))));
        let laid = lay(list, c.bed);
        let f = |v: f64| to_fixed(v, 1);
        if s.wall < MIN_WALL {
            warn.push(tx.tv("lsg.warnWall", &[("w", f(s.wall.max(0.0))), ("min", f(MIN_WALL))]));
        }
        if o.tool > o.ta + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.ta + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let info = vec![tx.tv("lsg.info", &[("n", s.layers.len().to_string()), ("l", f(s.len)), ("h", f(s.height + s.layers.len() as f64 * o.tb)), ("d", f(s.depth)), ("s", f(s.foot))]), tx.t("lsg.info2")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("lsg.done", &[("n", laid.parts.len().to_string())]), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn text_stands_on_the_plate_and_can_be_mirrored() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        for shape in super::super::forms(&SHAPES, &MORE) {
            let mut g = LedSign::default();
            g.o.shape = shape.into();
            g.text = "L".into();
            let o = g.build(&c);
            assert_eq!(o.parts.len(), 6, "{shape}");
            let marks = |o: &Out| o.parts[0].lines.iter().find(|l| l.mode == "engraveArea").unwrap().pts.clone();
            let out = o.parts[0].lines.iter().find(|l| l.mode == "outside").unwrap().pts.clone();
            assert!(marks(&o).iter().all(|q| crate::polyoffset::point_in_poly(q[0], q[1], &out)), "{shape}");
            // „L“: die meiste Fläche links; gespiegelt rechts
            let mid = |p: &[XY]| (p.iter().map(|q| q[0]).fold(f64::MAX, f64::min) + p.iter().map(|q| q[0]).fold(f64::MIN, f64::max)) / 2.0;
            let lean = |p: &[XY]| p.iter().filter(|q| q[0] < mid(p)).count() as i32 - p.iter().filter(|q| q[0] > mid(p)).count() as i32;
            let a = lean(&marks(&o));
            g.mirror = true;
            assert_eq!(lean(&marks(&g.build(&c))), -a, "{shape}");
        }
        let mut g = LedSign::default();
        g.load(r#"{"base":20}"#);
        assert!(g.build(&c).warn.iter().any(|w| w.contains("4.5")));
        assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), 6);
    }
}
