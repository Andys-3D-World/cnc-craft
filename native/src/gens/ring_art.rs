//! WAND-SKULPTUR AUS GEDREHTEN RINGEN – Fenster zur Rechnung aus core/src/ringart.rs. Die Ringe liegen beim Einfügen
//! ineinander, wie sie geschnitten werden; die 3D-Ansicht zeigt sie gedreht auf ihren Leisten.
use super::boxkit::{area_lines, hint};
use super::platelist::{bed_warnings, count, lay, panels, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Line, Out};
use crate::jsmath::to_fixed;
use crate::ringart::{art, bar_front, turned, Art, Opts, HEIGHTS, MIN_SEAT, MORE, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

fn defaults() -> Opts {
    Opts { shape: "polygon".into(), corners: 6, size: 250.0, rings: 8, width: 9.0, gap: 3.0, twist: 6.0, t: 4.0, play: 0.15, heights: "in".into(), step: 6.0, low: 12.0, solid: true, tool: 0.0 }
}
pub struct RingArt {
    pub o: Opts,
    /// Zeichnung von vorn zum Drucken oder Gravieren, damit die Drehung stimmt
    plan: bool,
}
impl Default for RingArt {
    fn default() -> Self {
        RingArt { o: defaults(), plan: false }
    }
}
impl RingArt {
    fn calc(&self, c: &Ctx) -> Opts {
        Opts { tool: if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 }, ..self.o.clone() }
    }
}

/// flach auf dem Tisch: x, y auf der Wand, z von der Wand weg
fn view(a: &Art, t: f64) -> Value {
    let mut out = vec![];
    for (b, turn) in a.bars.iter().zip(a.bar_turn) {
        let (s, c) = turn.sin_cos();
        // Leiste hochkant: ihr y zeigt von der Wand weg
        out.extend(panels("ringBar", b, &json!({ "o": [-s * t / 2.0, c * t / 2.0, 0.0], "u": [c, s, 0], "v": [0, 0, 1], "n": [s, -c, 0] }), Some([0x5a, 0x40, 0x2c]), &[]));
    }
    let n = a.rings.len().max(2) - 1;
    for (i, r) in a.rings.iter().enumerate() {
        // von außen nach innen heller
        let k = i as f64 / n as f64;
        let tint = [(0xa8, 0xf0), (0x6c, 0xc8), (0x38, 0x90)].map(|(a, b)| (a as f64 + (b - a) as f64 * k) as u8);
        out.extend(panels("ringRing", &turned(&r.area, r.turn), &json!({ "o": [0, 0, r.z], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] }), Some(tint), &[]));
    }
    Value::Array(out)
}

impl Generator for RingArt {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "ringArt"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_ring_art"
    }
    fn title_key(&self) -> &'static str {
        "rga.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("rga.desc")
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
        take_count(&s, "corners", &mut o.corners, 3, 24);
        take_num(&s, "size", &mut o.size, 60.0, 2000.0);
        take_count(&s, "rings", &mut o.rings, 2, 40);
        take_num(&s, "width", &mut o.width, 3.0, 100.0);
        take_num(&s, "gap", &mut o.gap, 1.0, 40.0);
        take_num(&s, "twist", &mut o.twist, -90.0, 90.0);
        take_num(&s, "t", &mut o.t, 1.5, 20.0);
        take_num(&s, "play", &mut o.play, 0.0, 1.0);
        take_enum(&s, "heights", &mut o.heights, &HEIGHTS);
        take_num(&s, "step", &mut o.step, 2.0, 40.0);
        take_num(&s, "low", &mut o.low, 8.0, 60.0);
        take_bool(&s, "solid", &mut o.solid);
        take_bool(&s, "plan", &mut self.plan);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "shape": o.shape, "corners": o.corners, "size": o.size, "rings": o.rings, "width": o.width, "gap": o.gap, "twist": o.twist, "t": o.t,
            "play": o.play, "heights": o.heights, "step": o.step, "low": o.low, "solid": o.solid, "plan": self.plan })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "rga-shape", tx.t("part.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "rga.shape.");
        if o.shape != "square" && !MORE.contains(&o.shape.as_str()) {
            count(ui, tx.t("rga.corners"), &mut o.corners, 3, 24);
        }
        num(ui, tx.t("rga.size"), &mut o.size, 60.0, 2000.0, 1.0, "mm");
        super::form::card(ui, tx, "layout");
        count(ui, tx.t("rga.rings"), &mut o.rings, 2, 40);
        num(ui, tx.t("rga.width"), &mut o.width, 3.0, 100.0, 0.5, "mm");
        num(ui, tx.t("rga.gap"), &mut o.gap, 1.0, 40.0, 0.5, "mm");
        num(ui, tx.t("rga.twist"), &mut o.twist, -90.0, 90.0, 0.5, "°");
        check(ui, tx.t("rga.solid"), &mut o.solid);
        super::form::card(ui, tx, "steps");
        pick(ui, tx, "rga-heights", tx.t("rga.heights"), &mut o.heights, &HEIGHTS, "rga.heights.");
        num(ui, tx.t("rga.step"), &mut o.step, 2.0, 40.0, 0.5, "mm");
        num(ui, tx.t("rga.low"), &mut o.low, 8.0, 60.0, 1.0, "mm");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 1.5, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        check(ui, tx.t("rga.plan"), &mut self.plan);
        hint(ui, tx.t("rga.planHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "rga.view"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.35, elev: 1.0, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let o = Opts { tool: 0.0, ..self.calc(c) };
        Some((view(&art(&o).unwrap_or_default(), o.t), o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.calc(c));
        let Ok(a) = art(&o) else { return Out::default() };
        if a.rings.is_empty() {
            return Out::default();
        }
        // alle Ringe bleiben ineinander liegen: ein Schnitt trennt zwei Ringe nur, wenn die Lücke der Fräser-Breite entspricht
        let nested: Vec<Line> = a.rings.iter().flat_map(|r| area_lines(&r.area, [0.0, 0.0])).collect();
        let mut list = vec![(nested, tx.t("rga.p.rings"))];
        list.extend(a.bars.iter().enumerate().map(|(i, b)| (area_lines(b, [0.0, 0.0]), format!("{} {}", tx.t("rga.p.bar"), i + 1))));
        if self.plan {
            let mark = |m: &crate::polyclip::Multi| area_lines(m, [0.0, 0.0]).into_iter().map(|l| Line { mode: "engrave", ..l }).collect::<Vec<_>>();
            let mut l: Vec<Line> = a.bars.iter().zip(a.bar_turn).flat_map(|(b, t)| mark(&bar_front(&o, b, t))).collect();
            l.extend(a.rings.iter().flat_map(|r| mark(&turned(&r.area, r.turn))));
            list.push((l, tx.t("rga.p.plan")));
        }
        let laid = lay(list, c.bed);
        let f = |v: f64| to_fixed(v, 1);
        let mut warn = vec![];
        let few = a.rings.iter().filter(|r| r.seat < MIN_SEAT).count();
        if few > 0 {
            warn.push(tx.tv("rga.warnSeat", &[("n", few.to_string()), ("min", f(MIN_SEAT))]));
        }
        if o.step < o.t {
            warn.push(tx.tv("rga.warnStep", &[("t", f(o.t))]));
        }
        if a.rings.len() < o.rings {
            warn.push(tx.tv("rga.warnFew", &[("n", a.rings.len().to_string())]));
        }
        if o.tool > 0.0 && o.tool > o.gap + 1e-6 {
            warn.push(tx.tv("rga.warnTool", &[("g", f(o.gap)), ("d", to_fixed(o.tool, 2))]));
        }
        if o.tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let deep = a.rings.iter().map(|r| r.z).fold(0.0, f64::max) + o.t;
        let info = vec![tx.tv("rga.info", &[("n", a.rings.len().to_string()), ("d", f(deep)), ("a", f((a.rings.len() - 1) as f64 * o.twist))])];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("rga.done", &[("n", (a.rings.len() + 2).to_string())]), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn hearts_and_leaves_are_built_too() {
        let tx = Texts::new("de");
        for (i, shape) in MORE.iter().enumerate() {
            let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: if i % 2 == 0 { "laser" } else { "mill" }, tool_d: (i % 2 == 1).then_some(2.0) };
            let mut g = RingArt::default();
            g.load(&format!(r#"{{"shape":"{shape}","rings":5}}"#));
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{shape}: {:?}", o.warn);
            assert_eq!((o.parts.len(), g.panels3d(&c).unwrap().0.as_array().unwrap().len()), (3, 7), "{shape}");
            let mut h = RingArt::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }

    #[test]
    fn rings_stay_nested_and_the_plan_shows_them_turned() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        let mut g = RingArt::default();
        let o = g.build(&c);
        assert!(o.warn.iter().all(|w| w.starts_with(&tx.t("sw.warn.bed")[..10])), "{:?}", o.warn);
        // 8 Ringe: 8 Umrisse, 7 Löcher; zwei Leisten
        assert_eq!((o.parts.len(), o.parts[0].lines.len()), (3, 15));
        assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), 10);
        g.plan = true;
        let o = g.build(&c);
        assert!(o.parts[3].lines.iter().all(|l| l.mode == "engrave") && o.parts[3].lines.len() == 17);
        for (set, tool, key) in [(r#"{"step":2}"#, None, "rga.warnStep"), (r#"{"rings":40}"#, None, "rga.warnFew"), (r#"{"gap":1}"#, Some(3.0), "rga.warnTool"), (r#"{"width":3,"gap":1,"twist":5,"rings":20}"#, None, "rga.warnSeat")] {
            let mut g = RingArt::default();
            g.load(set);
            let w = g.build(&Ctx { mode: if tool.is_some() { "mill" } else { "laser" }, tool_d: tool, ..Ctx { tx: &tx, bed: [300.0, 300.0], mode: "", tool_d: None } }).warn;
            let end: String = tx.t(key).rsplit('}').next().unwrap().into();
            assert!(w.iter().any(|w| w.ends_with(&end)), "{set}: {w:?}");
        }
    }
}
