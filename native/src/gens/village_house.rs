//! LICHTERHAUS – Fenster zur Rechnung aus core/src/village.rs
use super::boxkit::hint;
use super::build3d::{dowel, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::kit::Place;
use crate::village::{house, preset, House, Opts, KINDS};
use eframe::egui;
use serde_json::{json, Value};

pub struct VillageHouse {
    pub o: Opts,
    words: Words,
}
impl Default for VillageHouse {
    fn default() -> Self {
        VillageHouse { o: preset("house"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl VillageHouse {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<House> {
        let mut m = house(&Opts { tool, sign: !self.words.text.trim().is_empty(), ..self.o.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            let (marks, lines) = self.words.fit(c.tx, b, warn);
            m.pieces[i].marks.extend(marks);
            m.pieces[i].lines.extend(lines);
        }
        Some(m)
    }
}

impl Generator for VillageHouse {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "villageHouse"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_village_house"
    }
    fn title_key(&self) -> &'static str {
        "vil.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("vil.desc")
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
        take_count(&s, "floors", &mut o.floors, 1, 5);
        take_count(&s, "cols", &mut o.cols, 1, 7);
        take_count(&s, "side", &mut o.side, 0, 8);
        for (k, v) in [("bars", &mut o.bars), ("door", &mut o.door), ("back", &mut o.back), ("chimney", &mut o.chimney), ("tiles", &mut o.tiles), ("cable", &mut o.cable)] {
            take_bool(&s, k, v);
        }
        for (k, v, lo, hi) in [("w", &mut o.w, 40.0, 400.0), ("d", &mut o.d, 30.0, 400.0), ("h", &mut o.h, 25.0, 400.0), ("pitch", &mut o.pitch, 45.0, 65.0), ("light", &mut o.light, 0.0, 200.0), ("rod", &mut o.rod, 3.0, 12.0), ("eave", &mut o.eave, 0.0, 40.0),
            ("t", &mut o.t, 1.5, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({
            "kind": o.kind, "floors": o.floors, "cols": o.cols, "side": o.side, "bars": o.bars, "door": o.door, "back": o.back, "chimney": o.chimney, "tiles": o.tiles, "cable": o.cable,
            "w": o.w, "d": o.d, "h": o.h, "pitch": o.pitch, "light": o.light, "rod": o.rod, "eave": o.eave, "t": o.t, "play": o.play,
        });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "vil-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "vil.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, ..preset(&self.o.kind) };
        }
        let kind = self.o.kind.clone();
        let o = &mut self.o;
        let plain = matches!(kind.as_str(), "house" | "cabin" | "timber" | "town");
        let (stable, castle, mill) = (kind == "stable", kind == "castle", kind == "mill");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 40.0, 400.0, 5.0, "mm");
        num(ui, tx.t("gdh.d"), &mut o.d, 30.0, 400.0, 5.0, "mm");
        num(ui, tx.t("gdh.h"), &mut o.h, 25.0, 400.0, 5.0, "mm");
        if !castle {
            num(ui, tx.t("vil.pitch"), &mut o.pitch, 45.0, 65.0, 1.0, "°");
        }
        if mill {
            num(ui, tx.t("rod.d"), &mut o.rod, 3.0, 12.0, 0.5, "mm");
        }
        if !matches!(kind.as_str(), "town" | "church" | "mill" | "castle") {
            num(ui, tx.t("gdh.eave"), &mut o.eave, 0.0, 40.0, 1.0, "mm");
        }
        if !stable {
            super::form::card(ui, tx, "openings");
            if plain || castle {
                count(ui, tx.t("vil.floors"), &mut o.floors, 1, 5);
                count(ui, tx.t("vil.cols"), &mut o.cols, 1, 7);
            }
            count(ui, tx.t("vil.side"), &mut o.side, 0, 8);
            if !castle {
                check(ui, tx.t("vil.bars"), &mut o.bars);
            }
            if kind != "barn" {
                check(ui, tx.t("vil.door"), &mut o.door);
            }
            check(ui, tx.t("vil.back"), &mut o.back);
        }
        super::form::card(ui, tx, if castle { "deco" } else { "roof" });
        check(ui, tx.t(if castle { "vil.stones" } else { "vil.tiles" }), &mut o.tiles);
        if plain {
            check(ui, tx.t("vil.chimney"), &mut o.chimney);
        }
        super::form::card(ui, tx, "lamp");
        num(ui, tx.t("vil.light"), &mut o.light, 0.0, 200.0, 1.0, "mm");
        check(ui, tx.t("vil.cable"), &mut o.cable);
        hint(ui, tx.t("vil.lightHint"));
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "vil", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 1.5, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        for (at, len) in &m.rods {
            v.as_array_mut()?.extend(dowel(&Place { o: *at, u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }, self.o.rod, *len));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("vil.warnSmall")], ..Out::default() };
        };
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if m.lost {
            warn.push(tx.t("vil.warnWindows"));
        } else if m.no_bars {
            warn.push(tx.t("vil.warnBars"));
        }
        if m.light < o.light - 1e-6 {
            warn.push(tx.tv("vil.warnLight", &[("d", f(m.light))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if m.windows > 0 {
            info.push(tx.tv("vil.info", &[("n", m.windows.to_string())]));
        }
        if m.door > 0.0 {
            // eine Haustür ist rund 2,1 m hoch
            info.push(tx.tv("vil.scale", &[("h", f(m.door)), ("s", f((2100.0 / m.door).round()))]));
        }
        info.push(tx.t(match o.kind.as_str() {
            "castle" => "vil.buildCastle",
            "town" | "church" | "mill" => "vil.buildIn",
            _ => "vil.buildOn",
        }));
        for (_, len) in &m.rods {
            info.push(tx.tv("rod.need", &[("n", "1".into()), ("d", to_fixed(o.rod, 1)), ("l", f(*len))]));
            info.push(tx.t("vil.buildMill"));
        }
        if m.pieces.iter().any(|p| p.name == "vilChimney") {
            info.push(tx.t("vil.buildChimney"));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_house_can_be_cut() {
        let tx = Texts::new("de");
        for (i, k) in [1.0, 1.4, 0.8, 2.0].into_iter().enumerate() {
            for kind in KINDS {
                let d = preset(kind);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let t = if i % 2 == 0 { 2 + i / 2 } else { 4 + i };
                let set = json!({ "kind": kind, "w": d.w * k, "d": d.d * k, "h": d.h * k, "t": t, "pitch": 45 + 5 * i, "text": if i % 2 == 0 { "Emma" } else { "" }, "back": i > 1, "light": 30, "bars": i != 1 }).to_string();
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = VillageHouse::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // das Rundholz der Mühle ist nur in der 3D-Ansicht
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + m.rods.len(), "{set}");
                let mut h = VillageHouse::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        for kind in KINDS {
            let mut g = VillageHouse::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        assert!(VillageHouse::default().build(&small).warn.is_empty());
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"w":40,"t":6}"#, "vil.warnSmall"), ("{}", "sw.warn.tool"), ("{}", "vil.warnBars"), (r#"{"cols":7}"#, "vil.warnWindows"), (r#"{"light":120}"#, "vil.warnLight")] {
            let mut g = VillageHouse::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
