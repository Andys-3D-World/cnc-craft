//! BLECHTEILE – Fenster zur Rechnung aus core/src/metalpart.rs: Flansch, Grundplatte, Knotenblech, Öse, Winkel, T, Kreuz, Lasche und
//! Scheibe. Jede Art hat eigene Start-Maße.
use super::boxkit::{area_lines, hint};
use super::platelist::{bed_warnings, count, lay, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::metalpart::{least, part, Opts, KINDS};
use eframe::egui;
use serde_json::{json, Value};

fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), w: 120.0, h: 120.0, t: 5.0, radius: 8.0, bore: 0.0, n: 4, hole: 9.0, pc: 92.0, edge: 18.0, leg: 30.0, tip: 15.0, free: 12.0, bow: false, slot: 0.0 };
    match kind {
        "flange" => Opts { bore: 50.0, ..o },
        "slotted" => Opts { slot: 20.0, ..o },
        "tee" => Opts { h: 100.0, n: 2, radius: 5.0, edge: 14.0, ..o },
        "cross" => Opts { n: 2, radius: 5.0, edge: 14.0, ..o },
        "gusset" => Opts { w: 100.0, h: 100.0, ..o },
        "lug" => Opts { w: 80.0, h: 45.0, hole: 16.0, edge: 16.0, ..o },
        "angle" => Opts { w: 100.0, h: 100.0, n: 2, radius: 5.0, edge: 14.0, ..o },
        "strap" => Opts { h: 30.0, edge: 15.0, radius: 15.0, ..o },
        "washer" => Opts { w: 40.0, bore: 13.0, ..o },
        _ => o,
    }
}
const PLATE_HOLES: [&str; 5] = ["0", "2", "4", "6", "8"];
const SLOTS: [&str; 3] = ["0", "2", "4"];

pub struct MetalPart {
    pub o: Opts,
    qty: usize,
}
impl Default for MetalPart {
    fn default() -> Self {
        MetalPart { o: preset("flange"), qty: 1 }
    }
}

impl Generator for MetalPart {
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
        "metalPart"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_metal_part"
    }
    fn title_key(&self) -> &'static str {
        "mpt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mpt.desc")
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
        let mut kind = self.o.kind.clone();
        take_enum(&s, "kind", &mut kind, &KINDS);
        self.o = preset(&kind);
        let o = &mut self.o;
        take_num(&s, "w", &mut o.w, 10.0, 2000.0);
        take_num(&s, "h", &mut o.h, 10.0, 2000.0);
        take_num(&s, "t", &mut o.t, 0.5, 30.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 200.0);
        take_num(&s, "bore", &mut o.bore, 0.0, 1500.0);
        take_count(&s, "n", &mut o.n, 0, 24);
        take_num(&s, "hole", &mut o.hole, 2.0, 100.0);
        take_num(&s, "pc", &mut o.pc, 10.0, 1900.0);
        take_num(&s, "edge", &mut o.edge, 3.0, 300.0);
        take_num(&s, "leg", &mut o.leg, 8.0, 300.0);
        take_num(&s, "tip", &mut o.tip, 0.0, 300.0);
        take_num(&s, "free", &mut o.free, 0.0, 100.0);
        take_bool(&s, "bow", &mut o.bow);
        take_num(&s, "slot", &mut o.slot, 0.0, 300.0);
        take_count(&s, "qty", &mut self.qty, 1, 50);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "w": o.w, "h": o.h, "t": o.t, "radius": o.radius, "bore": o.bore, "n": o.n, "hole": o.hole, "pc": o.pc, "edge": o.edge,
            "leg": o.leg, "tip": o.tip, "free": o.free, "bow": o.bow, "slot": o.slot, "qty": self.qty })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "shape");
        let was = o.kind.clone();
        pick(ui, tx, "mpt-kind", tx.t("part.shape"), &mut o.kind, &KINDS, "mpt.kind.");
        if o.kind != was {
            // die Maße der alten Art passen zur neuen selten
            *o = Opts { t: o.t, ..preset(&o.kind) };
        }
        let kind = o.kind.clone();
        let is = |l: &[&str]| l.contains(&kind.as_str());
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if is(&["flange", "washer"]) { "mpt.dia" } else if is(&["lug"]) { "mpt.foot" } else { "part.width" }), &mut o.w, 10.0, 2000.0, 1.0, "mm");
        if !is(&["flange", "washer"]) {
            num(ui, tx.t(if is(&["lug"]) { "mpt.rise" } else { "part.height" }), &mut o.h, 10.0, 2000.0, 1.0, "mm");
        }
        if is(&["angle", "tee", "cross"]) {
            num(ui, tx.t("mpt.leg"), &mut o.leg, 8.0, 300.0, 1.0, "mm");
        }
        if is(&["plate", "slotted", "angle", "tee", "cross", "strap"]) {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 0.5, "mm");
        }
        if is(&["gusset"]) {
            num(ui, tx.t("mpt.tip"), &mut o.tip, 0.0, 300.0, 1.0, "mm");
            num(ui, tx.t("mpt.free"), &mut o.free, 0.0, 100.0, 1.0, "mm");
            check(ui, tx.t("mpt.bow"), &mut o.bow);
            hint(ui, tx.t("mpt.freeHint"));
        }
        super::form::card(ui, tx, "holes");
        if is(&["flange", "washer", "plate", "slotted", "gusset", "tee", "cross"]) {
            num(ui, tx.t("mpt.bore"), &mut o.bore, 0.0, 1500.0, 0.5, "mm");
        }
        if is(&["flange", "angle", "tee", "cross"]) {
            count(ui, tx.t(if is(&["flange"]) { "mpt.n" } else { "mpt.nLeg" }), &mut o.n, 0, if is(&["flange"]) { 24 } else { 6 });
        }
        if is(&["plate", "slotted"]) {
            let mut n = o.n.to_string();
            pick(ui, tx, "mpt-n", tx.t(if is(&["plate"]) { "mpt.n" } else { "mpt.slots" }), &mut n, if is(&["plate"]) { &PLATE_HOLES[..] } else { &SLOTS[..] }, "mpt.n.");
            o.n = n.parse().unwrap_or(4);
        }
        if is(&["lug", "strap"]) || (o.n > 0 && is(&["flange", "angle", "plate", "slotted", "tee", "cross"])) {
            num(ui, tx.t("mpt.hole"), &mut o.hole, 2.0, 100.0, 0.5, "mm");
            if is(&["flange"]) {
                num(ui, tx.t("mpt.pc"), &mut o.pc, 10.0, 1900.0, 0.5, "mm");
            } else {
                num(ui, tx.t(if is(&["lug"]) { "mpt.around" } else { "mpt.edge" }), &mut o.edge, 3.0, 300.0, 0.5, "mm");
            }
        }
        if is(&["strap", "slotted"]) {
            num(ui, tx.t(if is(&["strap"]) { "mpt.slot" } else { "mpt.slotMore" }), &mut o.slot, 0.0, 300.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, 30.0, 0.1, "mm");
        count(ui, tx.t("gtf.n"), &mut self.qty, 1, 50);
        hint(ui, tx.t("mpt.limit"));
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let Ok(p) = part(o) else { return Out::default() };
        let lines = area_lines(&p.area, [0.0, 0.0]);
        let title = tx.t(&format!("mpt.kind.{}", o.kind));
        let laid = lay((0..self.qty).map(|i| (lines.clone(), if self.qty > 1 { format!("{title} {}", i + 1) } else { title.clone() })).collect(), c.bed);
        let f = |v: f64| to_fixed(v, 1);
        let (mut warn, min) = (vec![], least(o));
        match p.wall {
            Some(w) if w < 1e-6 => warn.push(tx.t("mpt.warnOver")),
            Some(w) if w < min => warn.push(tx.tv("mpt.warnWall", &[("w", f(w)), ("min", f(min))])),
            _ => {}
        }
        // kleinstes Loch gegen die Dicke: Plasma brennt kleine Löcher schräg und unrund
        let screws = matches!(o.kind.as_str(), "lug" | "strap") || (o.n > 0 && matches!(o.kind.as_str(), "flange" | "angle" | "plate" | "slotted" | "tee" | "cross"));
        let round = [(screws, o.hole), (o.bore > 0.0 && matches!(o.kind.as_str(), "flange" | "washer" | "plate" | "slotted" | "gusset" | "tee" | "cross"), o.bore)];
        let small = round.iter().filter(|r| r.0).map(|r| r.1).fold(f64::MAX, f64::min);
        if c.mode == "plasma" && small < 1.5 * o.t {
            warn.push(tx.tv("mpt.warnSmall", &[("d", f(small)), ("min", f(1.5 * o.t))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let [steel, alu] = crate::gatefill::weight(&p.area, o.t);
        let mut info = vec![tx.tv("mpt.info", &[("s", to_fixed(steel, 2)), ("a", to_fixed(alu, 2))])];
        if let Some(w) = p.wall.filter(|w| *w > 0.0) {
            info.push(tx.tv("mpt.infoWall", &[("w", f(w))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("mpt.done", &[("n", self.qty.to_string())]), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_part_starts_with_sizes_that_work() {
        let tx = Texts::new("en");
        let c = |mode| Ctx { tx: &tx, bed: [1000.0, 1000.0], mode, tool_d: None };
        for kind in KINDS {
            let mut g = MetalPart::default();
            g.load(&json!({ "kind": kind, "qty": 3 }).to_string());
            let o = g.build(&c("plasma"));
            assert_eq!((o.parts.len(), o.warn.len()), (3, 0), "{kind}: {:?}", o.warn);
            // gespeichert und wieder geladen ist es dasselbe
            let mut again = MetalPart::default();
            again.load(&g.save());
            assert_eq!(again.o, g.o, "{kind}");
        }
        for (set, key) in [(r#"{"pc":118}"#, "mpt.warnOver"), (r#"{"pc":106}"#, "mpt.warnWall"), (r#"{"t":8}"#, "mpt.warnSmall")] {
            let mut g = MetalPart::default();
            g.load(set);
            let head: String = tx.t(key).split('{').next().unwrap().into();
            assert!(g.build(&c("plasma")).warn.iter().any(|w| w.starts_with(&head)), "{set}");
        }
        // ein Laser schneidet auch kleine Löcher sauber
        let mut g = MetalPart::default();
        g.load(r#"{"t":8}"#);
        assert!(g.build(&c("laser")).warn.is_empty());
    }
}
