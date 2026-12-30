//! SCHWIBBOGEN – Fenster zur Rechnung aus core/src/candlearch.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{choose, num, pick, random_seed, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::candlearch::{arch, preset, Arch, Opts, HANGS, SCENES, SHAPES};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

pub struct CandleArch {
    pub o: Opts,
    words: Words,
}
impl Default for CandleArch {
    fn default() -> Self {
        CandleArch { o: preset(), words: Words { bold: true, ..Words::new("") } }
    }
}
/// Text der Landschaft: dieselben Namen wie beim Anhänger und beim Schicht-Anhänger
fn scene_key(k: &str) -> String {
    if crate::layerscene::KINDS.contains(&k) { format!("lo.scene.{k}") } else { format!("orn.scene.{k}") }
}
impl CandleArch {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Arch> {
        let mut m = arch(&Opts { tool, ..self.o.clone() }).ok()?;
        if !self.words.text.trim().is_empty() {
            (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, m.text, warn);
        }
        Some(m)
    }
}

impl Generator for CandleArch {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "candleArch"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_candle_arch"
    }
    fn title_key(&self) -> &'static str {
        "cda.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("cda.desc")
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
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "scene", &mut o.scene, &SCENES);
        take_enum(&s, "hang", &mut o.hang, &HANGS);
        take_count(&s, "layers", &mut o.layers, 1, 3);
        take_count(&s, "candles", &mut o.candles, 0, 15);
        for (k, v, lo, hi) in [("seed", &mut o.seed, 1.0, 1e9), ("w", &mut o.w, 160.0, 900.0), ("h", &mut o.h, 90.0, 600.0), ("rim", &mut o.rim, 6.0, 40.0), ("foot", &mut o.foot, 14.0, 80.0), ("gap", &mut o.gap, 8.0, 120.0),
            ("candle", &mut o.candle, 12.0, 60.0), ("led", &mut o.led, 0.0, 10.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "shape": o.shape, "scene": o.scene, "hang": o.hang, "layers": o.layers, "candles": o.candles, "seed": o.seed, "w": o.w, "h": o.h, "rim": o.rim, "foot": o.foot, "gap": o.gap, "candle": o.candle, "led": o.led, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        super::form::card(ui, tx, "content");
        let scenes: Vec<(String, String)> = SCENES.iter().map(|k| (k.to_string(), tx.t(&scene_key(k)))).collect();
        choose(ui, "cda-scene", tx.t("orn.scene"), &mut o.scene, &scenes);
        if o.scene != "none" {
            ui.label("");
            if ui.button(tx.t("orn.dice")).clicked() {
                o.seed = random_seed();
            }
            ui.end_row();
        }
        pick(ui, tx, "cda-hang", tx.t("cda.hang"), &mut o.hang, &HANGS, "cda.hang.");
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "cda-shape", tx.t("cda.shape"), &mut o.shape, &SHAPES, "cda.shape.");
        if crate::candlearch::is_figure(&o.shape) {
            hint(ui, tx.t("gen.figHint"));
        }
        count(ui, tx.t("cda.layers"), &mut o.layers, 1, 3);
        if o.layers > 1 {
            num(ui, tx.t("cda.gap"), &mut o.gap, 8.0, 120.0, 1.0, "mm");
            hint(ui, tx.t("cda.gapHint"));
        }
        super::form::card(ui, tx, "deco");
        count(ui, tx.t("cda.candles"), &mut o.candles, 0, 15);
        if o.candles > 0 {
            num(ui, tx.t("cda.candle"), &mut o.candle, 12.0, 60.0, 1.0, "mm");
            num(ui, tx.t("cda.led"), &mut o.led, 0.0, 10.0, 0.5, "mm");
            hint(ui, tx.t("cda.ledHint"));
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("jwl.w"), &mut o.w, 160.0, 900.0, 5.0, "mm");
        num(ui, tx.t("cda.h"), &mut o.h, 90.0, 600.0, 5.0, "mm");
        num(ui, tx.t("cda.rim"), &mut o.rim, 6.0, 40.0, 1.0, "mm");
        num(ui, tx.t("cda.foot"), &mut o.foot, 14.0, 80.0, 1.0, "mm");
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "cda", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        Some((view(&m.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("cda.warnSmall")], ..Out::default() };
        };
        if m.candles < o.candles {
            warn.push(tx.tv("cda.warnCandles", &[("n", m.candles.to_string())]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t(if o.layers > 1 { "cda.build.more" } else { "cda.build.one" }), tx.t("cda.fire")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_arch_can_be_cut() {
        let tx = Texts::new("de");
        for scene in SCENES {
            assert_ne!(tx.t(&scene_key(scene)), scene_key(scene));
        }
        for (i, shape) in SHAPES.into_iter().enumerate() {
            let (scene, k) = (SCENES[i % SCENES.len()], i % 15);
            let set = json!({ "shape": shape, "scene": scene, "hang": HANGS[i % HANGS.len()], "layers": 1 + i % 3, "candles": i % 9, "led": if i % 2 == 0 { 0 } else { 5 }, "seed": 3 + i, "w": 280 + 20 * k, "h": 160 + 11 * k, "t": 3 + i % 3, "text": if i % 2 == 0 { "Frohes Fest" } else { "" } }).to_string();
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
            let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
            let mut g = CandleArch::default();
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
            let mut h = CandleArch::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        let g = CandleArch::default();
        assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{:?}", g.build(&small).warn);
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"h":90,"foot":80}"#, "cda.warnSmall"), (r#"{"candles":15,"candle":60}"#, "cda.warnCandles"), ("{}", "sw.warn.tool")] {
            let mut g = CandleArch::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
