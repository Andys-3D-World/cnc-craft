//! WÜRFELTURM, WÜRFELTELLER und WÜRFELKÄSTCHEN – Fenster zu den Rechnungen aus core/src/dicetower.rs und diceplay.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::dicetower::{least_deep, least_wide, tower, Opts, Tower, TOPS};
use crate::diceplay::{self, tray, tray_preset, vault, vault_preset, Made, Tray, Vault, VAULTS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 3] = ["tower", "tray", "vault"];

pub struct DiceTower {
    kind: String,
    pub o: Opts,
    plate: Tray,
    chest: Vault,
    theme: String,
    words: Words,
}
impl Default for DiceTower {
    fn default() -> Self {
        DiceTower {
            kind: "tower".into(),
            plate: tray_preset(),
            chest: vault_preset(),
            o: Opts { top: "castle".into(), dice: 16.0, w: 70.0, deep: 62.0, n: 3, slope: 40.0, tray: 90.0, rim: 20.0, bricks: true, t: 4.0, play: 0.15, tool: 0.0 },
            theme: "night".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl DiceTower {
    /// Teller oder Kästchen
    fn flat(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Result<Made, String> {
        let mut m = if self.kind == "tray" { tray(&Tray { tool, ..self.plate.clone() })? } else { vault(&Vault { tool, ..self.chest.clone() })? };
        if let Some((i, b)) = m.text {
            let (marks, lines) = self.words.banner(c.tx, b, &tiles(&self.theme), warn);
            m.pieces[i].marks = marks;
            m.pieces[i].lines.extend(lines);
        }
        let plain = Words { bold: true, ..Words::new("") };
        for (i, b, w) in &m.names {
            let q = plain.small(c.tx, w, *b, b[3] - b[1], warn);
            m.pieces[*i].marks.extend(q);
        }
        Ok(m)
    }
    fn build_flat(&self, c: &Ctx, tool: f64) -> Out {
        let (tx, mut warn, f, dish) = (c.tx, vec![], |v: f64| to_fixed(v, 0), self.kind == "tray");
        let m = match self.flat(c, tool, &mut warn) {
            Ok(m) => m,
            Err(e) => return Out { warn: vec![tx.t(if e == "magnet" { "dct.warnMagnet" } else { "dct.warnSmall" })], ..Out::default() },
        };
        if dish && self.plate.high < 0.8 * self.plate.dice {
            warn.push(tx.tv("dct.warnRim", &[("v", f((0.8 * self.plate.dice).ceil()))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            if dish { tx.tv("dct.layers", &[("n", m.layers.to_string()), ("w", f(m.free[0])), ("d", f(m.free[1]))]) } else { tx.t("dct.set") },
            tx.t(&format!("dct.build.{}", self.kind)),
            tx.t(if dish { "dct.feltTray" } else if self.chest.magnet > 0.0 { "dct.magnets" } else { "dct.noMagnets" }),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Tower> {
        let mut r = tower(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            let (marks, lines) = self.words.banner(c.tx, b, &tiles(&self.theme), warn);
            r.pieces[i].marks = marks;
            r.pieces[i].lines.extend(lines);
        }
        Some(r)
    }
}

impl Generator for DiceTower {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "diceTower"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_dice_tower"
    }
    fn title_key(&self) -> &'static str {
        "dct.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("dct.desc")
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
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        take_enum(&s, "shape", &mut self.plate.shape, &diceplay::SHAPES);
        take_enum(&s, "case", &mut self.chest.shape, &VAULTS);
        take_bool(&s, "shelf", &mut self.plate.shelf);
        for (k, v, lo, hi) in [("size", &mut self.plate.size, 80.0, 800.0), ("wall", &mut self.plate.wall, 5.0, 60.0), ("high", &mut self.plate.high, 6.0, 100.0), ("big", &mut self.plate.dice, 8.0, 40.0), ("pt", &mut self.plate.t, 2.0, 20.0),
            ("d20", &mut self.chest.dice, 10.0, 50.0), ("magnet", &mut self.chest.magnet, 0.0, 15.0), ("vt", &mut self.chest.t, 2.0, 20.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_count(&s, "n", &mut o.n, 1, 6);
        for (k, v, lo, hi) in [("dice", &mut o.dice, 8.0, 40.0), ("w", &mut o.w, 25.0, 300.0), ("deep", &mut o.deep, 30.0, 300.0), ("slope", &mut o.slope, 20.0, 60.0), ("tray", &mut o.tray, 20.0, 400.0), ("rim", &mut o.rim, 8.0, 80.0), ("t", &mut o.t, 2.0, 15.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "bricks", &mut o.bricks);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let (p, v) = (&self.plate, &self.chest);
        let mut s = json!({ "kind": self.kind, "shape": p.shape, "size": p.size, "wall": p.wall, "high": p.high, "big": p.dice, "shelf": p.shelf, "pt": p.t, "case": v.shape, "d20": v.dice, "magnet": v.magnet, "vt": v.t, "top": o.top, "theme": self.theme, "dice": o.dice, "w": o.w, "deep": o.deep, "n": o.n, "slope": o.slope, "tray": o.tray, "rim": o.rim, "bricks": o.bricks, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "dct-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "dct.kind.");
        if self.kind != "tower" {
            let dish = self.kind == "tray";
            super::form::card(ui, tx, "shape");
            if dish {
                pick(ui, tx, "dct-shape", tx.t("cst.shape"), &mut self.plate.shape, &diceplay::SHAPES, "dct.shape.");
            } else {
                pick(ui, tx, "dct-case", tx.t("cst.shape"), &mut self.chest.shape, &VAULTS, "dct.shape.");
            }
            super::form::card(ui, tx, "size");
            if dish {
                let p = &mut self.plate;
                num(ui, tx.t("tlt.size"), &mut p.size, 80.0, 800.0, 5.0, "mm");
                num(ui, tx.t("dct.dice"), &mut p.dice, 8.0, 40.0, 0.5, "mm");
                num(ui, tx.t("dct.wall"), &mut p.wall, 5.0, 60.0, 1.0, "mm");
                num(ui, tx.t("dct.rim"), &mut p.high, 6.0, 100.0, 1.0, "mm");
                check(ui, tx.t("dct.shelf"), &mut p.shelf);
            } else {
                num(ui, tx.t("dct.d20"), &mut self.chest.dice, 10.0, 50.0, 0.5, "mm");
                hint(ui, tx.t("dct.d20Hint"));
                num(ui, tx.t("dct.magnet"), &mut self.chest.magnet, 0.0, 15.0, 0.1, "mm");
            }
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "dct-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "dct", tx.t("ds.text"));
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), if dish { &mut self.plate.t } else { &mut self.chest.t }, 2.0, 20.0, 0.1, "mm");
            hint(ui, tx.t("dct.small"));
            return;
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "dct-top", tx.t("grw.top"), &mut o.top, &TOPS, "dct.top.");
        super::form::card(ui, tx, "size");
        if num(ui, tx.t("dct.dice"), &mut o.dice, 8.0, 40.0, 0.5, "mm") {
            // der Turm wächst mit, schrumpft aber nicht von allein
            (o.w, o.deep) = (o.w.max(least_wide(o).ceil()), o.deep.max(least_deep(o).ceil()));
        }
        hint(ui, tx.t("dct.diceHint"));
        num(ui, tx.t("dct.w"), &mut o.w, 25.0, 300.0, 1.0, "mm");
        num(ui, tx.t("dct.deep"), &mut o.deep, 30.0, 300.0, 1.0, "mm");
        count(ui, tx.t("dct.n"), &mut o.n, 1, 6);
        num(ui, tx.t("mrb.slope"), &mut o.slope, 20.0, 60.0, 1.0, "°");
        num(ui, tx.t("mrb.tray"), &mut o.tray, 20.0, 400.0, 5.0, "mm");
        num(ui, tx.t("dct.rim"), &mut o.rim, 8.0, 80.0, 1.0, "mm");
        super::form::card(ui, tx, "deco");
        check(ui, tx.t("dct.bricks"), &mut o.bricks);
        pick(ui, tx, "dct-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "dct", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 15.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("dct.small"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: if self.kind == "tower" { 0.4 } else { 0.8 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if self.kind != "tower" {
            let (mut m, t) = (self.flat(c, 0.0, &mut vec![]).unwrap_or_default(), if self.kind == "tray" { self.plate.t } else { self.chest.t });
            if self.kind == "vault" {
                // Deckel daneben, damit man die Mulden sieht
                let (w, h) = (m.size[0] + 25.0, m.layers as f64 * t);
                for q in m.pieces.iter_mut().filter(|p| p.name.starts_with("vltLid")) {
                    q.at.iter_mut().for_each(|a| *a = a.plus([w, 0.0, -h - t]));
                }
            }
            return Some((view(&m.pieces), t));
        }
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if self.kind != "tower" {
            return self.build_flat(c, tool);
        }
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let need = [least_wide(o), least_deep(o)];
        if o.w < need[0] - 1e-6 || o.deep < need[1] - 1e-6 {
            return Out { warn: vec![tx.tv("dct.warnNarrow", &[("w", f(need[0].ceil())), ("d", f(need[1].ceil()))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        if o.slope < 30.0 {
            warn.push(tx.t("dct.warnFlat"));
        }
        if o.tray < 3.0 * o.dice {
            warn.push(tx.tv("dct.warnTray", &[("v", f((3.0 * o.dice).ceil()))]));
        }
        if o.rim < 0.8 * o.dice {
            warn.push(tx.tv("dct.warnRim", &[("v", f((0.8 * o.dice).ceil()))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t("dct.build"), tx.t("dct.felt")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_dice_tower_can_be_cut() {
        let tx = Texts::new("de");
        std::thread::scope(|s| {
            for (i, theme) in WREATH.iter().enumerate() {
                let tx = &tx;
                s.spawn(move || {
                    let set = format!(r#"{{"theme":"{theme}","top":"{}","n":{},"text":"{}","bricks":{},"dice":{}}}"#, TOPS[i % 4], 1 + i % 5, if i % 2 == 0 { "Emma" } else { "" }, i % 3 != 1, [16.0, 12.0][i % 2]);
                    let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                    let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                    let mut g = DiceTower::default();
                    g.load(&set);
                    let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                    super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                    let o = g.build(&c);
                    assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                    assert_eq!(m.pieces[0].marks.is_empty(), *theme == "none" && i % 2 == 1, "{set}");
                    let mut h = DiceTower::default();
                    h.load(&g.save());
                    assert_eq!(h.save(), g.save());
                });
            }
        });
    }
    #[test]
    fn every_tray_and_vault_can_be_cut() {
        let tx = Texts::new("de");
        for (kind, key, list) in [("tray", "shape", &diceplay::SHAPES[..]), ("vault", "case", &VAULTS[..])] {
            for (i, shape) in list.iter().enumerate() {
                let set = format!(r#"{{"kind":"{kind}","{key}":"{shape}","text":"{}","magnet":{}}}"#, if i % 2 == 0 { "Emma" } else { "" }, if i % 3 == 2 { 0 } else { 6 });
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                let mut g = DiceTower::default();
                g.load(&set);
                let m = g.flat(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, 6.0);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert!(kind == "tray" || m.pieces[0].marks.len() >= 11, "{set}: {}", m.pieces[0].marks.len());
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
                let mut h = DiceTower::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"kind":"tray","size":80}"#, "dct.warnSmall"), (r#"{"kind":"vault","magnet":15}"#, "dct.warnMagnet"), (r#"{"kind":"tray","high":6}"#, "dct.warnRim")] {
            let mut g = DiceTower::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(DiceTower::default().build(&c).warn.is_empty(), "{:?}", DiceTower::default().build(&c).warn);
        for (set, key) in [(r#"{"dice":25}"#, "dct.warnNarrow"), (r#"{"slope":22}"#, "dct.warnFlat"), (r#"{"tray":30}"#, "dct.warnTray"), (r#"{"rim":9}"#, "dct.warnRim"), (r#"{"t":2.5}"#, "sw.warn.tool")] {
            let mut g = DiceTower::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
