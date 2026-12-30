//! WANDUHR – Fenster zur Rechnung aus core/src/clock.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::clock::{clock, Clock, Opts, MARKS, MORE, SHAPES};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const NUMS: [&str; 4] = ["all", "quarter", "roman", "none"];
const ROMAN: [&str; 12] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"];
/// Kranz aus Motiven; dieselbe Liste nehmen alle Generatoren mit einem Motiv: alle Bild-Themen aus boxpattern.rs
pub(super) const WREATH: [&str; crate::boxpattern::FIGURES + 1] = crate::boxpattern::list(&["none"]);

pub struct WallClock {
    pub o: Opts,
    nums: String,
    wreath: String,
    words: Words,
}
impl Default for WallClock {
    fn default() -> Self {
        WallClock {
            o: Opts { shape: "round".into(), d: 300.0, t: 4.0, radius: 20.0, num_h: 24.0, marks: "none".into(), minutes: true, open: false, link: 2.5, hole: 10.0, movement: 56.0, layers: 4, motifs: vec![], web: 4.0, tool: 0.0 },
            nums: "all".into(),
            wreath: "night".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl WallClock {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Clock> {
        let nums: Vec<_> = (1..=12)
            .filter(|h| match self.nums.as_str() { "none" => false, "quarter" => h % 3 == 0, _ => true })
            .map(|h| (h, self.words.area(c.tx, &if self.nums == "roman" { ROMAN[h - 1].to_string() } else { h.to_string() }, warn)))
            .filter(|(_, a)| !a.is_empty())
            .collect();
        let motifs = theme(&self.wreath).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        clock(&Opts { tool, motifs, ..self.o.clone() }, &nums, 40.0).ok()
    }
}

impl Generator for WallClock {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "wallClock"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_wall_clock"
    }
    fn title_key(&self) -> &'static str {
        "clk.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("clk.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "nums", &mut self.nums, &NUMS);
        take_enum(&s, "wreath", &mut self.wreath, &WREATH);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "marks", &mut o.marks, &MARKS);
        for (k, v, lo, hi) in [("d", &mut o.d, 100.0, 1200.0), ("t", &mut o.t, 1.5, 20.0), ("radius", &mut o.radius, 0.0, 200.0), ("numH", &mut o.num_h, 6.0, 200.0), ("link", &mut o.link, 1.0, 20.0),
            ("hole", &mut o.hole, 4.0, 30.0), ("movement", &mut o.movement, 20.0, 150.0), ("web", &mut o.web, 1.0, 30.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "layers", &mut o.layers, 0, 12);
        take_bool(&s, "minutes", &mut o.minutes);
        take_bool(&s, "open", &mut o.open);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "nums": self.nums, "wreath": self.wreath, "shape": o.shape, "marks": o.marks, "d": o.d, "t": o.t, "radius": o.radius, "numH": o.num_h, "link": o.link,
            "hole": o.hole, "movement": o.movement, "web": o.web, "layers": o.layers, "minutes": o.minutes, "open": o.open });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "clk-shape", tx.t("clk.shape"), &mut self.o.shape, &super::forms(&SHAPES, &MORE), "clk.shape.");
        num(ui, tx.t("clk.d"), &mut self.o.d, 100.0, 1200.0, 1.0, "mm");
        if ["square", "twelve"].contains(&self.o.shape.as_str()) {
            num(ui, tx.t("part.radius"), &mut self.o.radius, 0.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "text");
        pick(ui, tx, "clk-nums", tx.t("clk.nums"), &mut self.nums, &NUMS, "clk.nums.");
        if self.nums != "none" {
            num(ui, tx.t("clk.numH"), &mut self.o.num_h, 6.0, 200.0, 0.5, "mm");
            self.words.font_fields(ui, tx, "clk");
        }
        let o = &mut self.o;
        pick(ui, tx, "clk-marks", tx.t("clk.marks"), &mut o.marks, &MARKS, "clk.marks.");
        check(ui, tx.t("clk.minutes"), &mut o.minutes);
        check(ui, tx.t("clk.open"), &mut o.open);
        if o.open {
            num(ui, tx.t("osg.link"), &mut o.link, 1.0, 20.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "clk-wreath", tx.t("clk.wreath"), &mut self.wreath, &WREATH, "box.pat.");
        if self.wreath != "none" {
            num(ui, tx.t("clk.web"), &mut o.web, 1.0, 30.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "mount");
        num(ui, tx.t("clk.hole"), &mut o.hole, 4.0, 30.0, 0.1, "mm");
        num(ui, tx.t("clk.movement"), &mut o.movement, 20.0, 150.0, 0.5, "mm");
        count(ui, tx.t("clk.layers"), &mut o.layers, 0, 12);
        num(ui, tx.t("box.t"), &mut o.t, 1.5, 20.0, 0.1, "mm");
        hint(ui, tx.t("clk.moveHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.3, elev: 0.15, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (o, f, min) = (&self.o, |v: f64| to_fixed(v, 1), least(c.mode));
        if m.tight {
            warn.push(tx.t("clk.warnTight"));
        }
        if self.wreath != "none" && m.motif == 0.0 {
            warn.push(tx.t("clk.warnWreath"));
        }
        if m.loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", m.loose.to_string())]));
        }
        if let Some(th) = m.thin.filter(|t| t.0 < min - 0.05) {
            warn.push(tx.tv("lstn.warnThin", &[("w", f(th.0)), ("min", f(min))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("clk.info", &[("n", n.clone()), ("w", f(m.wide))])];
        if o.layers > 0 {
            info.push(tx.tv("clk.depth", &[("n", o.layers.to_string()), ("v", f(o.layers as f64 * o.t))]));
        }
        info.push(tx.tv("clk.build", &[("t", f(o.t))]));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("clk.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_clock_can_be_cut() {
        let tx = Texts::new("de");
        for (i, shape) in super::super::forms(&SHAPES, &MORE).iter().enumerate() {
            for (k, nums) in NUMS.iter().enumerate() {
                for open in [false, true] {
                    let (mode, tool) = if k % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
                    let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                    let mut g = WallClock::default();
                    g.load(&format!(r#"{{"shape":"{shape}","nums":"{nums}","open":{open},"marks":"{}","wreath":"{}","minutes":{},"numH":20,"link":3}}"#, MARKS[(i + k) % 3], WREATH[(3 * i + k) % WREATH.len()], !open));
                    let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                    let name = format!("{shape} {nums} {open} {mode}");
                    super::super::build3d::check_kit(&name, &m.pieces, g.o.t);
                    assert_eq!(m.loose, 0, "{name}");
                    assert_eq!(g.build(&c).parts.len(), 5, "{name}");
                }
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode: "laser", tool_d: None };
        assert!(WallClock::default().build(&c).warn.is_empty(), "{:?}", WallClock::default().build(&c).warn);
        for (set, key) in [(r#"{"numH":70}"#, "clk.warnTight"), (r#"{"d":160}"#, "clk.warnWreath"), (r#"{"open":true,"link":1}"#, "lstn.warnThin")] {
            let mut g = WallClock::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
