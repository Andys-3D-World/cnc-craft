//! MURMELBAHN – Fenster zur Rechnung aus core/src/marblerun.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::flatkit::area_of;
use crate::jsmath::to_fixed;
use crate::marblerun::{least_wide, marble, Opts, Run, KINDS, TOPS};
use crate::motifs::{put, row};
use eframe::egui;
use serde_json::{json, Value};

pub struct MarbleRun {
    pub o: Opts,
    theme: String,
    words: Words,
}
impl Default for MarbleRun {
    fn default() -> Self {
        MarbleRun {
            o: Opts { kind: "zigzag".into(), ball: 16.0, w: 220.0, n: 4, slope: 6.0, slit: true, head: 40.0, top: "arch".into(), tray: 50.0, t: 4.0, play: 0.15, tool: 0.0 },
            theme: "night".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl MarbleRun {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Run> {
        let mut r = marble(&Opts { tool, ..self.o.clone() }).ok()?;
        let tiles: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        if let Some((i, b)) = r.text {
            if self.words.text.trim().is_empty() {
                r.pieces[i].marks = row(b, &tiles).into_iter().flat_map(area_of).collect();
            } else {
                // links und rechts ein Motiv, dazwischen der Text
                let s = if tiles.is_empty() { 0.0 } else { (b[3] - b[1]).min(0.18 * (b[2] - b[0])) };
                let g = 1.25 * s;
                (r.pieces[i].marks, r.pieces[i].lines) = self.words.fit(c.tx, [b[0] + g, b[1], b[2] - g, b[3]], warn);
                if s > 0.0 {
                    let y = (b[1] + b[3]) / 2.0;
                    for (k, x) in [b[0] + s / 2.0, b[2] - s / 2.0].into_iter().enumerate() {
                        r.pieces[i].marks.extend(area_of(put(&tiles[k % tiles.len()], [x, y], s, 0.0)));
                    }
                }
            }
        }
        Some(r)
    }
}

impl Generator for MarbleRun {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "marbleRun"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_marble_run"
    }
    fn title_key(&self) -> &'static str {
        "mrb.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mrb.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        let o = &mut self.o;
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_count(&s, "n", &mut o.n, 1, 14);
        for (k, v, lo, hi) in [("ball", &mut o.ball, 8.0, 50.0), ("w", &mut o.w, 60.0, 1000.0), ("slope", &mut o.slope, 1.0, 25.0), ("head", &mut o.head, 0.0, 200.0), ("tray", &mut o.tray, 20.0, 300.0), ("t", &mut o.t, 2.0, 15.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "slit", &mut o.slit);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "theme": self.theme, "top": o.top, "n": o.n, "ball": o.ball, "w": o.w, "slope": o.slope, "head": o.head, "tray": o.tray, "t": o.t, "play": o.play, "slit": o.slit });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "mrb-kind", tx.t("crk.kind"), &mut o.kind, &KINDS, "mrb.kind.");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("mrb.ball"), &mut o.ball, 8.0, 50.0, 0.5, "mm");
        hint(ui, tx.t("mrb.ballHint"));
        count(ui, tx.t("mrb.n"), &mut o.n, 1, 14);
        num(ui, tx.t("part.width"), &mut o.w, 60.0, 1000.0, 5.0, "mm");
        num(ui, tx.t("mrb.slope"), &mut o.slope, 1.0, 25.0, 0.5, "°");
        num(ui, tx.t("mrb.tray"), &mut o.tray, 20.0, 300.0, 5.0, "mm");
        check(ui, tx.t("mrb.slit"), &mut o.slit);
        hint(ui, tx.t("mrb.slitHint"));
        super::form::card(ui, tx, "deco");
        num(ui, tx.t("mrb.head"), &mut o.head, 0.0, 200.0, 5.0, "mm");
        if o.head >= 5.0 {
            pick(ui, tx, "mrb-top", tx.t("grw.top"), &mut o.top, &TOPS, "tlt.top.");
            pick(ui, tx, "mrb-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "mrb", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 15.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("mrb.small"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.35, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        let need = least_wide(o);
        if o.w < need - 1e-6 {
            return Out { warn: vec![tx.tv("mrb.warnNarrow", &[("w", to_fixed(need.ceil(), 0))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (f, min) = (|v: f64| to_fixed(v, 0), least(c.mode));
        if o.slope < 3.0 {
            warn.push(tx.tv("mrb.warnFlat", &[("v", to_fixed(o.slope, 1))]));
        }
        if o.slit && m.slit == 0.0 {
            warn.push(tx.t("mrb.warnSlit"));
        }
        // zwischen Schlitz und Zapfenloch der Leiste
        if m.slit > 0.0 && o.kind == "zigzag" && (o.ball - m.slit) / 2.0 < min - 1e-6 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(min, 1))]));
        }
        if o.tray < 1.5 * o.ball {
            warn.push(tx.t("mrb.warnTray"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv("mrb.info", &[("c", f(m.way / 10.0)), ("v", to_fixed(m.lane, 1))]),
            tx.t(&format!("mrb.build.{}", o.kind)),
            tx.t("mrb.try"),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_marble_run_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","theme":"{theme}","top":"{}","n":{},"text":"{}","slit":{}}}"#, TOPS[i % 3], 2 + i % 4, if i % 2 == 0 { "Emma" } else { "" }, i % 5 != 4);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = MarbleRun::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // Text und Motive stehen auf der Rückwand
                assert_eq!(m.pieces[0].marks.is_empty(), *theme == "none" && i % 2 == 1, "{set}");
                let mut h = MarbleRun::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(MarbleRun::default().build(&c).warn.is_empty(), "{:?}", MarbleRun::default().build(&c).warn);
        for (set, key, mode, tool) in [(r#"{"w":80}"#, "mrb.warnNarrow", "mill", 3.0), (r#"{"kind":"curve","w":80}"#, "mrb.warnNarrow", "mill", 3.0), (r#"{"slope":2}"#, "mrb.warnFlat", "mill", 3.0), (r#"{"ball":8}"#, "mrb.warnSlit", "mill", 3.0), ("{}", "lmp.warnWeb", "plasma", 0.0), (r#"{"tray":20}"#, "mrb.warnTray", "mill", 3.0), (r#"{"t":2.5}"#, "sw.warn.tool", "mill", 3.0)] {
            let c = Ctx { mode, tool_d: (tool > 0.0).then_some(tool), ..Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: None } };
            let mut g = MarbleRun::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
