//! STECK-FAHRZEUGE – Fenster zur Rechnung aus core/src/vehicles.rs
use super::boxkit::hint;
use super::build3d::{dowel, laid, view, Words};
use super::platelist::bed_warnings;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::vehicles::{rod_place, vehicle, with_text, Opts, Vehicle as Made, KINDS, WHEELS};
use eframe::egui;
use serde_json::{json, Value};

pub struct Vehicle {
    pub o: Opts,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let (l, w) = match kind {
        "bus" => (190.0, 60.0),
        "truck" => (220.0, 64.0),
        "tractor" => (170.0, 50.0),
        "loco" => (210.0, 56.0),
        "wagon" => (150.0, 56.0),
        "racer" => (180.0, 60.0),
        "van" => (190.0, 64.0),
        "camper" => (200.0, 66.0),
        "fire" => (220.0, 64.0),
        "tanker" => (160.0, 56.0),
        "tram" => (240.0, 54.0),
        _ => (190.0, 60.0),
    };
    Opts { kind: kind.into(), l, w, wheel: "holes".into(), twin: false, rod: 6.0, cord: true, t: 4.0, play: 0.1, tool: 0.0 }
}
impl Default for Vehicle {
    fn default() -> Self {
        Vehicle { o: preset("car"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl Vehicle {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Made> {
        let mut r = vehicle(&Opts { tool, ..self.o.clone() }).ok()?;
        for (i, f) in r.text.clone() {
            // Gravur unter dem Namen fällt weg
            let (area, lines) = self.words.fit(c.tx, f, warn);
            r.pieces[i].marks = with_text(&r.pieces[i].marks, f, &area).ok()?;
            r.pieces[i].lines.extend(lines);
        }
        Some(r)
    }
}

impl Generator for Vehicle {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "vehicle"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_vehicle"
    }
    fn title_key(&self) -> &'static str {
        "veh.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("veh.desc")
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
        take_enum(&s, "kind", &mut self.o.kind, &KINDS);
        self.o = preset(&self.o.kind);
        let o = &mut self.o;
        take_enum(&s, "wheel", &mut o.wheel, &WHEELS);
        for (k, v, lo, hi) in [("l", &mut o.l, 90.0, 600.0), ("w", &mut o.w, 25.0, 250.0), ("rod", &mut o.rod, 3.0, 20.0), ("t", &mut o.t, 2.5, 18.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "twin", &mut o.twin);
        take_bool(&s, "cord", &mut o.cord);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "wheel": o.wheel, "l": o.l, "w": o.w, "rod": o.rod, "twin": o.twin, "cord": o.cord, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "veh-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "veh.kind.") {
            let o = self.o.clone();
            self.o = Opts { wheel: o.wheel, twin: o.twin, rod: o.rod, cord: o.cord, t: o.t, play: o.play, ..preset(&o.kind) };
        }
        let o = &mut self.o;
        pick(ui, tx, "veh-wheel", tx.t("veh.wheel"), &mut o.wheel, &WHEELS, "veh.wheel.");
        check(ui, tx.t("veh.twin"), &mut o.twin);
        check(ui, tx.t("veh.cord"), &mut o.cord);
        super::form::card(ui, tx, "size");
        num(ui, tx.t("veh.l"), &mut o.l, 90.0, 600.0, 5.0, "mm");
        num(ui, tx.t("veh.w"), &mut o.w, 25.0, 250.0, 1.0, "mm");
        num(ui, tx.t("rod.d"), &mut o.rod, 3.0, 20.0, 0.5, "mm");
        hint(ui, tx.t("veh.rodHint"));
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "veh", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 18.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        for r in &m.rods {
            v.as_array_mut()?.extend(dowel(&rod_place(r), self.o.rod, r.len));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t(if tool > o.rod { "rod.warnTool" } else { "veh.warnSmall" })], ..Out::default() };
        };
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if tool > o.rod {
            warn.push(tx.t("rod.warnTool"));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let len = m.rods.first().map_or(0.0, |r| r.len);
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv("rod.need", &[("n", m.rods.len().to_string()), ("d", to_fixed(o.rod, 1)), ("l", f(len))]),
            tx.t("veh.build"),
            tx.t("veh.toy"),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_vehicle_can_be_cut() {
        let tx = Texts::new("de");
        for (i, kind) in KINDS.iter().enumerate() {
            for (j, wheel) in WHEELS.iter().enumerate() {
                let set = format!(r#"{{"kind":"{kind}","wheel":"{wheel}","text":"{}","twin":{},"cord":{},"t":{},"rod":{}}}"#, if j != 1 { "Emma" } else { "" }, i % 2 == 0, j % 2 == 0, 3 + j, [5, 6, 8][j]);
                let (mode, tool) = if j == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = Vehicle::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // die Rundhölzer sind nur in der 3D-Ansicht
                let shown = g.panels3d(&c).unwrap().0.as_array().unwrap().len();
                assert_eq!(shown, o.parts.len() + m.rods.len(), "{set}");
                let mut h = Vehicle::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        assert!(Vehicle::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = Vehicle::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(5.0) };
        for (set, key) in [(r#"{"l":90,"t":10}"#, "veh.warnSmall"), (r#"{"rod":4,"t":6}"#, "rod.warnTool"), ("{}", "sw.warn.tool")] {
            let mut g = Vehicle::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
