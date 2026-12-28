//! MEDAILLENHALTER – Fenster zur Rechnung aus core/src/medalrack.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::flatkit::{cut, moved};
use crate::jsmath::to_fixed;
use crate::letterstencil::{hold, web};
use crate::medalrack::{rack, Opts, Rack, KINDS, TOPS};
use crate::polyclip::Multi;
use crate::sportshapes::{cut_sign, sport, SPORTS};
use eframe::egui;
use serde_json::{json, Value};

pub struct MedalHanger {
    pub o: Opts,
    /// Abstand der Platte von der Wand (`o.reach` ist der der ersten Stange)
    off: f64,
    sport: String,
    /// Schrift und Zeichen durchschneiden, Breite der Stege
    open: bool,
    link: f64,
    words: Words,
}
impl Default for MedalHanger {
    fn default() -> Self {
        MedalHanger {
            o: Opts { kind: "bars".into(), top: "round".into(), w: 300.0, head: 80.0, rows: 2, pitch: 45.0, bar: 12.0, reach: 26.0, step: 22.0, ledge: 90.0, ribbon: 25.0, screw: 4.0, t: 5.0, play: 0.15, tool: 0.0 },
            off: 12.0,
            sport: "run".into(),
            open: false,
            link: 2.5,
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl MedalHanger {
    /// Schrift mit dem Zeichen links und rechts; ohne Schrift das Zeichen in der Mitte
    fn header(&self, c: &Ctx, b: [f64; 4], warn: &mut Vec<String>) -> (Multi, Vec<crate::nameconnect::ScoreLine>) {
        let (some, (w, h)) = (self.sport != "none", (b[2] - b[0], b[3] - b[1]));
        let at = |s: f64, x: f64| -> Multi {
            let sign: Multi = if !some {
                vec![]
            } else if self.open {
                cut_sign(&self.sport, s, self.bridge(c)).unwrap_or_default()
            } else {
                sport(&self.sport).unwrap_or_default().iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * s, q[1] * s]).collect()).collect()).collect()
            };
            moved(&sign, [x, (b[1] + b[3]) / 2.0])
        };
        if self.words.text.trim().is_empty() {
            return (at(h.min(w), (b[0] + b[2]) / 2.0), vec![]);
        }
        let s = if some { h.min(0.2 * w) } else { 0.0 };
        let g = if s > 0.0 { s + 0.03 * w } else { 0.0 };
        // durchgeschnitten brauchen die Buchstaben genug Holz dazwischen
        let gap = |h: f64| if self.open { (least(c.mode) + 0.3 - 0.08 * h).max(0.04 * h) } else { 0.0 };
        let (mut m, l) = self.words.fit_wide(c.tx, [b[0] + g, b[1], b[2] - g, b[3]], &gap, warn);
        if self.open && !l.is_empty() {
            warn.push(c.tx.t("osg.warnLines"));
        }
        if s > 0.0 {
            m.extend(at(s, b[0] + s / 2.0));
            m.extend(at(s, b[2] - s / 2.0));
        }
        (m, l)
    }
    /// Breite der Stege, nie schmaler als es die Maschine kann
    fn bridge(&self, c: &Ctx) -> f64 {
        self.link.max(least(c.mode))
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Rack> {
        let o = &self.o;
        let reach = if o.kind == "plate" { self.off } else { o.reach };
        let mut r = rack(&Opts { tool, reach, ..o.clone() }).ok()?;
        let b = r.text;
        let (marks, lines) = self.header(c, b, warn);
        if self.open && !marks.is_empty() {
            let area = cut(std::mem::take(&mut r.pieces[0].area), &[marks]).ok()?;
            r.pieces[0].area = hold(area, self.bridge(c), true, b[3] - b[1]).ok()?.0;
            r.pieces[0].lines = lines;
        } else {
            (r.pieces[0].marks, r.pieces[0].lines) = (marks, lines);
        }
        Some(r)
    }
}

impl Generator for MedalHanger {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "medalHanger"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_medal_hanger"
    }
    fn title_key(&self) -> &'static str {
        "mdl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mdl.desc")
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
        let signs: Vec<&str> = SPORTS.iter().copied().chain(["none"]).collect();
        take_enum(&s, "sport", &mut self.sport, &signs);
        take_bool(&s, "open", &mut self.open);
        take_num(&s, "link", &mut self.link, 1.0, 20.0);
        take_num(&s, "off", &mut self.off, 4.0, 60.0);
        let o = &mut self.o;
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_count(&s, "rows", &mut o.rows, 1, 8);
        for (k, v, lo, hi) in [("w", &mut o.w, 150.0, 1500.0), ("head", &mut o.head, 30.0, 400.0), ("pitch", &mut o.pitch, 20.0, 200.0), ("bar", &mut o.bar, 6.0, 50.0), ("reach", &mut o.reach, 15.0, 120.0), ("step", &mut o.step, 0.0, 80.0), ("ledge", &mut o.ledge, 50.0, 250.0), ("ribbon", &mut o.ribbon, 10.0, 80.0), ("screw", &mut o.screw, 0.0, 10.0), ("t", &mut o.t, 1.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "top": o.top, "sport": self.sport, "open": self.open, "link": self.link, "off": self.off, "rows": o.rows, "w": o.w, "head": o.head, "pitch": o.pitch, "bar": o.bar, "reach": o.reach, "step": o.step, "ledge": o.ledge, "ribbon": o.ribbon, "screw": o.screw, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "mdl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "mdl.kind.");
        let (bars, ledge) = (self.o.kind != "plate", self.o.kind == "shelf");
        let o = &mut self.o;
        hint(ui, tx.t(if ledge { "mdl.shelfHint" } else if bars { "mdl.barsHint" } else { "mdl.plateHint" }));
        if !ledge {
            pick(ui, tx, "mdl-top", tx.t("mdl.top"), &mut o.top, &TOPS, "mdl.top.");
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "mdl", tx.t("ds.text"));
        let signs: Vec<&str> = SPORTS.iter().copied().chain(["none"]).collect();
        pick(ui, tx, "mdl-sport", tx.t("mdl.sport"), &mut self.sport, &signs, "mdl.sport.");
        check(ui, tx.t("gst.open"), &mut self.open);
        if self.open {
            num(ui, tx.t("osg.link"), &mut self.link, 1.0, 20.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 150.0, 1500.0, 5.0, "mm");
        num(ui, tx.t("mdl.head"), &mut o.head, 30.0, 400.0, 5.0, "mm");
        count(ui, tx.t("mdl.rows"), &mut o.rows, 1, 8);
        num(ui, tx.t("mdl.pitch"), &mut o.pitch, 20.0, 200.0, 1.0, "mm");
        num(ui, tx.t("mdl.bar"), &mut o.bar, 6.0, 50.0, 1.0, "mm");
        num(ui, tx.t("mdl.ribbon"), &mut o.ribbon, 10.0, 80.0, 1.0, "mm");
        if ledge {
            num(ui, tx.t("mdl.ledge"), &mut o.ledge, 50.0, 250.0, 5.0, "mm");
        }
        super::form::card(ui, tx, "mount");
        if bars {
            num(ui, tx.t("mdl.reach"), &mut o.reach, 15.0, 120.0, 1.0, "mm");
            num(ui, tx.t("mdl.step"), &mut o.step, 0.0, 80.0, 1.0, "mm");
        } else {
            num(ui, tx.t("mdl.off"), &mut self.off, 4.0, 60.0, 1.0, "mm");
        }
        num(ui, tx.t("crk.screw"), &mut self.o.screw, 0.0, 10.0, 0.5, "mm");
        hint(ui, tx.t("mdl.loadHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 1.0, 20.0, 0.1, "mm");
        if bars {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f, bars) = (&self.o, |v: f64| to_fixed(v, 0), self.o.kind != "plate");
        let gap = o.pitch - o.bar;
        if gap < 6.0 {
            return Out { warn: vec![tx.tv("mdl.warnGap", &[("v", f(gap.max(0.0)))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        if gap < 12.0 {
            warn.push(tx.tv("mdl.warnGap", &[("v", f(gap))]));
        }
        // Holz unter 4 mm trägt an langen Trägern nichts
        if bars && o.t < 4.0 {
            warn.push(tx.t("mdl.warnThin"));
        }
        if self.open {
            let min = least(c.mode);
            if let Some(th) = web(&m.pieces[0].area, min) {
                warn.push(tx.tv("lstn.warnThin", &[("w", to_fixed(th, 1)), ("min", to_fixed(min, 1))]));
            }
        }
        if bars && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv("mdl.info", &[("k", (m.each * o.rows).to_string()), ("e", m.each.to_string())]),
            tx.t(&format!("mdl.build.{}", o.kind)),
        ];
        if m.spacers > 0 {
            info.push(tx.tv("mdl.spacers", &[("k", m.spacers.to_string())]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_medal_hanger_can_be_cut() {
        let tx = Texts::new("de");
        std::thread::scope(|s| {
            for (i, sport) in SPORTS.iter().chain(["none"].iter()).enumerate() {
                let tx = &tx;
                s.spawn(move || {
                    for kind in KINDS {
                        for open in [false, true] {
                            let set = format!(r#"{{"kind":"{kind}","sport":"{sport}","open":{open},"top":"{}","text":"{}","rows":{},"w":{},"head":{}}}"#, TOPS[i % 3], if i % 3 == 0 { "" } else { "BABOO 80" }, 1 + i % 4, [300, 450, 800][i % 3], if open { 130 } else { 80 });
                            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                            let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                            let mut g = MedalHanger::default();
                            g.load(&set);
                            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                            // auch durchgeschnitten fällt nichts heraus: jedes Teil ist ein Stück
                            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                            let o = g.build(&c);
                            assert!(o.warn.is_empty() || open, "{set}: {:?}", o.warn);
                            let mut h = MedalHanger::default();
                            h.load(&g.save());
                            assert_eq!(h.save(), g.save());
                        }
                    }
                });
            }
        });
    }
    /// durchgeschnitten bleibt mit den Werten ab Werk auch bei Plasma (4 mm) überall genug stehen
    #[test]
    fn cut_through_letters_keep_their_distance() {
        let tx = Texts::new("en");
        for (mode, min) in [("laser", 1.5), ("mill", 3.0), ("plasma", 4.0)] {
            let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: Some(2.0) };
            for sport in SPORTS.iter().chain(["none"].iter()) {
                let mut g = MedalHanger::default();
                g.load(&format!(r#"{{"kind":"plate","sport":"{sport}","open":true,"text":"TEAM"}}"#));
                assert_eq!(least(mode), min);
                assert_eq!(web(&g.made(&c, 0.0, &mut vec![]).unwrap().pieces[0].area, min), None, "{mode} {sport}");
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        for kind in KINDS {
            let mut g = MedalHanger::default();
            g.o.kind = kind.into();
            assert!(g.build(&c).warn.is_empty(), "{:?}", g.build(&c).warn);
        }
        for (set, key) in [(r#"{"pitch":22}"#, "mdl.warnGap"), (r#"{"pitch":20,"bar":18}"#, "mdl.warnGap"), (r#"{"t":3.2}"#, "mdl.warnThin"), (r#"{"open":true,"text":"Weihnachtsmarathon"}"#, "lstn.warnThin"), (r#"{"t":2.5}"#, "sw.warn.tool")] {
            let mut g = MedalHanger::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
