//! ZAUN- UND TORFÜLLUNG – Fenster zur Rechnung aus core/src/gatefill.rs: Rahmen und Muster aus einem Stück Blech.
use super::boxkit::{area_lines, hint};
use super::platelist::{bed_warnings, count, lay, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::gatefill::{fill, weight, Opts, PATTERNS, TOPS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

pub struct GateFill {
    pub o: Opts,
    t: f64,
    n: usize,
}
impl Default for GateFill {
    fn default() -> Self {
        let o = Opts { pattern: "waves".into(), top: "flat".into(), w: 600.0, h: 500.0, rise: 90.0, rim: 30.0, bar: 12.0, gap: 45.0, angle: 30.0, hole: 9.0 };
        GateFill { o, t: 3.0, n: 1 }
    }
}

impl Generator for GateFill {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        super::look::Look::metal()
    }
    fn key(&self) -> &'static str {
        "gateFill"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_gate_fill"
    }
    fn title_key(&self) -> &'static str {
        "gtf.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("gtf.desc")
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
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_num(&s, "w", &mut o.w, 100.0, 4000.0);
        take_num(&s, "h", &mut o.h, 100.0, 3000.0);
        take_num(&s, "rise", &mut o.rise, 5.0, 1000.0);
        take_num(&s, "rim", &mut o.rim, 5.0, 200.0);
        take_num(&s, "bar", &mut o.bar, 3.0, 100.0);
        take_num(&s, "gap", &mut o.gap, 10.0, 400.0);
        take_num(&s, "angle", &mut o.angle, -60.0, 60.0);
        take_num(&s, "hole", &mut o.hole, 0.0, 40.0);
        take_num(&s, "t", &mut self.t, 0.5, 20.0);
        take_count(&s, "n", &mut self.n, 1, 20);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "pattern": o.pattern, "top": o.top, "w": o.w, "h": o.h, "rise": o.rise, "rim": o.rim, "bar": o.bar, "gap": o.gap, "angle": o.angle,
            "hole": o.hole, "t": self.t, "n": self.n })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "pattern");
        pick(ui, tx, "gtf-pattern", tx.t("gtf.pattern"), &mut o.pattern, &PATTERNS, "gtf.pattern.");
        num(ui, tx.t("gtf.bar"), &mut o.bar, 3.0, 100.0, 0.5, "mm");
        num(ui, tx.t("gtf.gap"), &mut o.gap, 10.0, 400.0, 1.0, "mm");
        if matches!(o.pattern.as_str(), "lean" | "diamond") {
            num(ui, tx.t("gtf.angle"), &mut o.angle, -60.0, 60.0, 1.0, "°");
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 100.0, 4000.0, 1.0, "mm");
        num(ui, tx.t("gtf.h"), &mut o.h, 100.0, 3000.0, 1.0, "mm");
        pick(ui, tx, "gtf-top", tx.t("gtf.top"), &mut o.top, &TOPS, "gtf.top.");
        if o.top != "flat" {
            num(ui, tx.t("gtf.rise"), &mut o.rise, 5.0, 1000.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "frame");
        num(ui, tx.t("gtf.rim"), &mut o.rim, 5.0, 200.0, 1.0, "mm");
        num(ui, tx.t("gtf.hole"), &mut o.hole, 0.0, 40.0, 0.5, "mm");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.t, 0.5, 20.0, 0.1, "mm");
        count(ui, tx.t("gtf.n"), &mut self.n, 1, 20);
        hint(ui, tx.t("gtf.limit"));
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let r = fill(o).unwrap_or_default();
        if r.area.is_empty() {
            return Out { warn: vec![tx.t("gtf.warnNone")], ..Out::default() };
        }
        let lines = area_lines(&r.area, [0.0, 0.0]);
        let name = |i: usize| if self.n > 1 { format!("{} {}", tx.t("gtf.title"), i + 1) } else { tx.t("gtf.title") };
        let laid = lay((0..self.n).map(|i| (lines.clone(), name(i))).collect(), c.bed);
        let f = |v: f64| to_fixed(v, 1);
        let mut warn = vec![];
        if r.loose > 0 {
            warn.push(tx.tv("gtf.warnLoose", &[("n", r.loose.to_string())]));
        }
        let min = super::one_sign::least(c.mode).max(self.t);
        if o.bar < min {
            warn.push(tx.tv("gtf.warnBar", &[("w", f(o.bar)), ("min", f(min))]));
        }
        if let Some(w) = r.wall.filter(|w| *w < min) {
            warn.push(tx.tv("gtf.warnHole", &[("w", f(w.max(0.0))), ("min", f(min))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let [steel, alu] = weight(&r.area, self.t);
        let mut info = vec![tx.tv("gtf.info", &[("n", r.openings.to_string()), ("s", f(steel)), ("a", f(alu))])];
        if let Some(g) = r.gap {
            info.push(tx.tv("gtf.infoGap", &[("g", f(g))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("gtf.done", &[("n", self.n.to_string())]), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn panels_come_with_weight_and_warnings() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2000.0, 1000.0], mode: "plasma", tool_d: None };
        let mut g = GateFill::default();
        g.n = 2;
        let o = g.build(&c);
        assert_eq!((o.parts.len(), o.warn.len()), (2, 0), "{:?}", o.warn);
        assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1);
        for (set, key) in [(r#"{"bar":3}"#, "gtf.warnBar"), (r#"{"rim":10,"hole":9}"#, "gtf.warnHole"), (r#"{"w":100,"rim":60}"#, "gtf.warnNone")] {
            let mut g = GateFill::default();
            g.load(set);
            let head: String = tx.t(key).split('{').next().unwrap().into();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&head)), "{set}");
        }
    }
}
