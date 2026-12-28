//! WERKZEUGHALTER ZUM EINHÄNGEN – Fenster zur Rechnung aus core/src/cleat.rs
use super::boxkit::hint;
use super::build3d::{dowel, extra, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::cleat::{holder, preset, Holder, Opts, KINDS, RAILS};
use crate::flatkit::circle;
use crate::jsmath::{js_num, to_fixed};
use crate::kit::Place;
use eframe::egui;
use serde_json::{json, Value};

pub struct CleatHolder {
    pub o: Opts,
    words: Words,
}
impl Default for CleatHolder {
    fn default() -> Self {
        CleatHolder { o: preset("drivers"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl CleatHolder {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Holder> {
        let mut m = holder(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            (m.pieces[i].marks, m.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
}

impl Generator for CleatHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "cleat"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_cleat"
    }
    fn title_key(&self) -> &'static str {
        "clt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("clt.desc")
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
        take_enum(&s, "rail", &mut o.rail, &RAILS);
        take_count(&s, "n", &mut o.n, 1, 20);
        take_count(&s, "rows", &mut o.rows, 1, 5);
        take_bool(&s, "second", &mut o.second);
        take_bool(&s, "withRail", &mut o.with_rail);
        for (k, v, lo, hi) in [("hole", &mut o.hole, 4.0, 150.0), ("long", &mut o.long, 10.0, 250.0), ("gap", &mut o.gap, 4.0, 100.0), ("cell", &mut o.cell, 20.0, 300.0), ("deep", &mut o.deep, 30.0, 350.0), ("h", &mut o.h, 60.0, 500.0),
            ("lip", &mut o.lip, 15.0, 250.0), ("len", &mut o.len, 60.0, 1500.0), ("thick", &mut o.thick, 10.0, 30.0), ("t", &mut o.t, 5.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({
            "kind": o.kind, "rail": o.rail, "n": o.n, "rows": o.rows, "second": o.second, "withRail": o.with_rail, "hole": o.hole, "long": o.long, "gap": o.gap, "cell": o.cell, "deep": o.deep, "h": o.h, "lip": o.lip,
            "len": o.len, "thick": o.thick, "t": o.t, "play": o.play,
        });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "clt-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "clt.kind.") {
            let old = self.o.clone();
            let new = preset(&old.kind);
            self.o = Opts { t: old.t, play: old.play, rail: old.rail, with_rail: old.with_rail, len: old.len.max(new.len), thick: old.thick, ..new };
        }
        let kind = self.o.kind.clone();
        let o = &mut self.o;
        super::form::card(ui, tx, "content");
        if kind != "roll" {
            count(ui, tx.t(if kind == "tray" { "wtr.cols" } else { "clt.n" }), &mut o.n, 1, 20);
        }
        match kind.as_str() {
            "roll" => {
                num(ui, tx.t("rol.band"), &mut o.cell, 20.0, 300.0, 1.0, "mm");
                num(ui, tx.t("rol.dia"), &mut o.deep, 30.0, 350.0, 5.0, "mm");
                num(ui, tx.t("rod.d"), &mut o.hole, 8.0, 40.0, 0.5, "mm");
            }
            "tray" => {
                num(ui, tx.t("clt.cell"), &mut o.cell, 20.0, 300.0, 1.0, "mm");
                num(ui, tx.t("clt.lip"), &mut o.lip, 15.0, 250.0, 1.0, "mm");
            }
            "drills" | "hammers" | "spanners" => {
                num(ui, tx.t("clt.cell"), &mut o.cell, 20.0, 300.0, 1.0, "mm");
                num(ui, tx.t("clt.slot"), &mut o.hole, 4.0, 150.0, 1.0, "mm");
                num(ui, tx.t("clt.long"), &mut o.long, 10.0, 250.0, 1.0, "mm");
                if kind == "drills" {
                    check(ui, tx.t("clt.deck"), &mut o.second);
                }
                hint(ui, tx.t(if kind == "drills" { "clt.drillHint" } else { "clt.openHint" }));
            }
            k => {
                if k == "drivers" {
                    count(ui, tx.t("clt.rows"), &mut o.rows, 1, 5);
                }
                num(ui, tx.t(if k == "pliers" { "clt.slot" } else { "clt.hole" }), &mut o.hole, 4.0, 150.0, 0.5, "mm");
                if k == "pliers" {
                    num(ui, tx.t("clt.long"), &mut o.long, 10.0, 250.0, 1.0, "mm");
                }
                num(ui, tx.t("clt.gap"), &mut o.gap, 4.0, 100.0, 1.0, "mm");
                if k != "cans" {
                    check(ui, tx.t("clt.guide"), &mut o.second);
                }
            }
        }
        super::form::card(ui, tx, "mount");
        pick(ui, tx, "clt-rail", tx.t("clt.rail"), &mut o.rail, &RAILS, "clt.rail.");
        if o.rail == "step" {
            check(ui, tx.t("clt.withRail"), &mut o.with_rail);
        } else {
            num(ui, tx.t("clt.thick"), &mut o.thick, 10.0, 30.0, 0.5, "mm");
        }
        if o.rail == "french" || o.with_rail {
            num(ui, tx.t("clt.len"), &mut o.len, 60.0, 1500.0, 10.0, "mm");
        }
        hint(ui, tx.t(&format!("clt.railHint.{}", o.rail)));
        super::form::card(ui, tx, "size");
        num(ui, tx.t("jwl.h"), &mut o.h, 60.0, 500.0, 5.0, "mm");
        if matches!(kind.as_str(), "drills" | "hammers" | "spanners" | "tray") {
            num(ui, tx.t("clt.deep"), &mut o.deep, 30.0, 350.0, 5.0, "mm");
        }
        if kind != "roll" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "clt", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 5.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.4, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        if let Some((area, at, len)) = &m.wall {
            v.as_array_mut()?.extend(extra("cltWall", area, at, *len, [150, 112, 74]));
        }
        if let Some((q, len)) = m.rod {
            // der Stab in Stücken, wie beim Rollenhalter: außen, in der Seite und bis zur Rolle
            let (o, list) = (&self.o, v.as_array_mut()?);
            let at = |x: f64| Place::side([x, q[1], q[2]]);
            let (x0, w) = ((m.size[0] - o.cell) / 2.0, m.size[0]);
            for (from, to) in [(q[0], o.t), (o.t, x0), (x0 + o.cell, w - o.t), (w - o.t, q[0] + len)] {
                list.extend(dowel(&at(from), o.hole, to - from));
            }
            let core = (0.3 * o.deep).max(o.hole + 6.0).min(o.deep - 6.0);
            let ring = vec![vec![circle([0.0; 2], o.deep / 2.0), circle([0.0; 2], core / 2.0).into_iter().rev().collect()]];
            // die Rolle hängt auf dem Stab
            list.extend(extra("rolRoll", &ring, &Place::side([x0, q[1], q[2] - (core - o.hole) / 2.0]), o.cell, [236, 232, 222]));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t(if matches!(o.kind.as_str(), "drills" | "hammers" | "spanners") && o.cell < o.hole + 2.0 * o.t { "clt.warnCell" } else { "clt.warnSmall" })], ..Out::default() };
        };
        if m.thin {
            warn.push(tx.t(if m.rod.is_some() { "rod.warnTool" } else { "clt.warnHole" }));
        }
        if o.t < 8.0 {
            warn.push(tx.t("clt.warnThin"));
        }
        // die Haken sitzen an den beiden Seiten, dort muss die Schiene noch sein
        if (o.rail == "french" || o.with_rail) && o.len < m.size[0] - 0.5 {
            warn.push(tx.tv("clt.warnRail", &[("l", f((m.size[0] / 10.0).ceil() * 10.0))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let rail = if o.rail == "step" { tx.t("clt.screw") } else { tx.tv("clt.saw", &[("l", f(o.len)), ("h", f(m.rail)), ("t", js_num((o.thick * 10.0).round() / 10.0))]) };
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), rail, tx.t("clt.build"), tx.t("clt.load")];
        if let Some((_, l)) = m.rod {
            info.insert(1, tx.tv("rod.need", &[("n", "1".into()), ("d", to_fixed(o.hole, 1)), ("l", f(l))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_tool_holder_can_be_cut() {
        let tx = Texts::new("de");
        for (i, rail) in ["step", "french", "step", "french"].into_iter().enumerate() {
            for kind in KINDS {
                let d = preset(kind);
                let set = json!({ "kind": kind, "rail": rail, "n": 1 + i, "rows": 1 + i % 3, "second": i > 1, "withRail": i == 0, "t": 8 + 2 * i, "h": d.h + 40.0 * i as f64, "len": 1500, "gap": 16, "cell": d.cell.max(d.hole + 4.0 * i as f64 + 20.0), "lip": 60, "text": if i % 2 == 0 { "Emma" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(6.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = CleatHolder::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // die gesägte Leiste ist nur in der 3D-Ansicht
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + usize::from(rail == "french") + if kind == "roll" { 5 } else { 0 }, "{set}");
                let mut h = CleatHolder::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        for kind in KINDS {
            let mut g = CleatHolder::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        assert!(CleatHolder::default().build(&small).warn.is_empty(), "{:?}", CleatHolder::default().build(&small).warn);
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(8.0) };
        for (set, key) in [(r#"{"h":60,"t":12}"#, "clt.warnSmall"), (r#"{"kind":"drills","cell":50}"#, "clt.warnCell"), (r#"{"hole":7}"#, "clt.warnHole"), (r#"{"t":6}"#, "clt.warnThin"), (r#"{"n":9}"#, "clt.warnRail"), (r#"{"n":9,"rail":"french"}"#, "clt.warnRail"), (r#"{"t":6}"#, "sw.warn.tool")] {
            let mut g = CleatHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
