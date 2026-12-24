//! GARDEROBE UND SCHLÜSSELBRETT – Fenster zur Rechnung aus core/src/coatrack.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::coatrack::{rack, Opts, Rack};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 2] = ["keys", "coat"];

pub struct CoatRack {
    pub o: Opts,
    kind: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    match kind {
        "coat" => Opts { w: 600.0, h: 180.0, t: 18.0, play: 0.2, radius: 12.0, hooks: 5, reach: 70.0, hook_h: 90.0, shelf: 0.0, screw: 5.0, tool: 0.0 },
        _ => Opts { w: 240.0, h: 95.0, t: 4.0, play: 0.15, radius: 8.0, hooks: 5, reach: 24.0, hook_h: 36.0, shelf: 0.0, screw: 4.0, tool: 0.0 },
    }
}
impl Default for CoatRack {
    fn default() -> Self {
        CoatRack { o: preset("keys"), kind: "keys".into(), words: Words::new("") }
    }
}
impl CoatRack {
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Rack> {
        let mut r = rack(&Opts { tool, ..self.o.clone() }).ok()?;
        (r.pieces[0].marks, r.pieces[0].lines) = self.words.fit(c.tx, r.text, warn);
        Some(r)
    }
}

impl Generator for CoatRack {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "coatRack"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_coat_rack"
    }
    fn title_key(&self) -> &'static str {
        "crk.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("crk.desc")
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
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.o = preset(&self.kind);
        let o = &mut self.o;
        take_count(&s, "hooks", &mut o.hooks, 1, 12);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 1500.0), ("h", &mut o.h, 40.0, 600.0), ("t", &mut o.t, 2.5, 25.0), ("play", &mut o.play, 0.0, 1.0), ("radius", &mut o.radius, 0.0, 100.0), ("reach", &mut o.reach, 12.0, 150.0),
            ("hookH", &mut o.hook_h, 15.0, 200.0), ("shelf", &mut o.shelf, 0.0, 350.0), ("screw", &mut o.screw, 0.0, 10.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "hooks": o.hooks, "w": o.w, "h": o.h, "t": o.t, "play": o.play, "radius": o.radius, "reach": o.reach, "hookH": o.hook_h, "shelf": o.shelf, "screw": o.screw });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "layout");
        let before = self.kind.clone();
        pick(ui, tx, "crk-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "crk.kind.");
        if before != self.kind {
            self.o = preset(&self.kind);
        }
        let o = &mut self.o;
        count(ui, tx.t("crk.hooks"), &mut o.hooks, 1, 12);
        num(ui, tx.t("crk.reach"), &mut o.reach, 12.0, 150.0, 1.0, "mm");
        num(ui, tx.t("crk.hookH"), &mut o.hook_h, 15.0, 200.0, 1.0, "mm");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 60.0, 1500.0, 1.0, "mm");
        num(ui, tx.t("part.height"), &mut o.h, 40.0, 600.0, 1.0, "mm");
        num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 100.0, 1.0, "mm");
        num(ui, tx.t("crk.shelf"), &mut o.shelf, 0.0, 350.0, 1.0, "mm");
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "crk", tx.t("ds.text"));
        super::form::card(ui, tx, "mount");
        num(ui, tx.t("crk.screw"), &mut self.o.screw, 0.0, 10.0, 0.5, "mm");
        hint(ui, tx.t("crk.loadHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 25.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(r) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let l = laid(tx, &r.pieces, c.bed);
        if r.tight {
            warn.push(tx.t("crk.warnTight"));
        }
        // ein langer Haken aus dünner Platte bricht zur Seite weg
        if o.t < o.reach * 0.16 - 1e-9 {
            warn.push(tx.tv("crk.warnThin", &[("t", f((o.reach * 0.16).ceil()))]));
        }
        if r.pitch < o.reach * 1.2 {
            warn.push(tx.tv("crk.warnPitch", &[("p", f(r.pitch))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("crk.info", &[("n", n.clone()), ("p", f(r.pitch)), ("a", to_fixed(r.arm, 1))]), tx.t("crk.build")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("crk.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn both_racks_with_and_without_a_shelf() {
        let tx = Texts::new("en");
        for (kind, shelf, h, parts) in [("keys", 0, 95, 6), ("keys", 60, 170, 9), ("coat", 0, 180, 6), ("coat", 180, 340, 9)] {
            for (mode, tool) in [("laser", None), ("mill", Some(4.0))] {
                let c = Ctx { tx: &tx, bed: [1200.0, 800.0], mode, tool_d: tool };
                let mut g = CoatRack::default();
                g.load(&format!(r#"{{"kind":"{kind}","shelf":{shelf},"h":{h},"text":"Familie Berg"}}"#));
                super::super::build3d::check_kit(&format!("{kind} {shelf} {mode}"), &g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap().pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (parts, 0), "{kind} {shelf} {:?}", o.warn);
            }
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 800.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"h":45}"#, "crk.warnTight"), (r#"{"kind":"coat","t":5}"#, "crk.warnThin"), (r#"{"hooks":12}"#, "crk.warnPitch")] {
            let mut g = CoatRack::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
