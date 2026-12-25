//! ADVENTSKALENDER – Fenster zur Rechnung aus core/src/advent.rs
use super::boxkit::hint;
use super::build3d::{laid, string, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::advent::{calendar, tag_shape, Calendar, Opts, KINDS, TAGS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

/// Farbe der Schnüre in der 3D-Ansicht
const CORD: [u8; 3] = [0xc9, 0xa8, 0x72];

pub struct AdventCal {
    pub o: Opts,
    tag: String,
    words: Words,
}
impl Default for AdventCal {
    fn default() -> Self {
        AdventCal {
            o: Opts { kind: "slats".into(), days: 24, mixed: false, w: 285.0, h: 290.0, rows: 7, bar: 32.0, apart: 50.0, hole: 4.0, star: true, tag: vec![], size: 36.0, t: 4.0, play: 0.15, tool: 0.0 },
            tag: "round".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl AdventCal {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Calendar> {
        let mut r = calendar(&Opts { tool, tag: tag_shape(&self.tag), ..self.o.clone() }).ok()?;
        for s in &r.spots {
            let (marks, lines) = Words { text: s.day.to_string(), ..self.words.clone() }.fit(c.tx, s.at, warn);
            r.pieces[s.piece].marks.extend(marks);
            r.pieces[s.piece].lines.extend(lines);
        }
        Some(r)
    }
}

impl Generator for AdventCal {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "adventCal"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_advent"
    }
    fn title_key(&self) -> &'static str {
        "adv.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("adv.desc")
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
        take_enum(&s, "tag", &mut self.tag, &TAGS);
        let o = &mut self.o;
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_count(&s, "days", &mut o.days, 4, 31);
        take_count(&s, "rows", &mut o.rows, 2, 12);
        for (k, v, lo, hi) in [("w", &mut o.w, 150.0, 1500.0), ("h", &mut o.h, 150.0, 1500.0), ("bar", &mut o.bar, 24.0, 90.0), ("apart", &mut o.apart, 0.0, 250.0), ("hole", &mut o.hole, 2.0, 10.0), ("size", &mut o.size, 25.0, 90.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        for (k, v) in [("mixed", &mut o.mixed), ("star", &mut o.star)] {
            take_bool(&s, k, v);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "tag": self.tag, "days": o.days, "rows": o.rows, "mixed": o.mixed, "star": o.star, "w": o.w, "h": o.h, "bar": o.bar, "apart": o.apart, "hole": o.hole, "size": o.size, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "adv-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "adv.kind.");
        let (slats, tree) = (self.o.kind == "slats", self.o.kind == "tree");
        if !slats && !tree {
            pick(ui, tx, "adv-tag", tx.t("adv.tag"), &mut self.tag, &TAGS, "adv.tag.");
        }
        let o = &mut self.o;
        count(ui, tx.t("adv.days"), &mut o.days, 4, 31);
        if slats || tree {
            check(ui, tx.t("adv.mixed"), &mut o.mixed);
        }
        super::form::card(ui, tx, "size");
        if slats {
            num(ui, tx.t("adv.w"), &mut o.w, 150.0, 1500.0, 5.0, "mm");
            count(ui, tx.t("adv.rows"), &mut o.rows, 2, 12);
            num(ui, tx.t("adv.bar"), &mut o.bar, 24.0, 90.0, 1.0, "mm");
            num(ui, tx.t("adv.apart"), &mut o.apart, 0.0, 250.0, 5.0, "mm");
            hint(ui, tx.t("adv.apartHint"));
            check(ui, tx.t("adv.star"), &mut o.star);
        } else if tree {
            num(ui, tx.t("part.width"), &mut o.w, 150.0, 1500.0, 5.0, "mm");
            num(ui, tx.t("part.height"), &mut o.h, 150.0, 1500.0, 5.0, "mm");
        } else {
            num(ui, tx.t("adv.size"), &mut o.size, 25.0, 90.0, 1.0, "mm");
        }
        num(ui, tx.t("adv.hole"), &mut o.hole, 2.0, 10.0, 0.5, "mm");
        super::form::card(ui, tx, "font");
        self.words.font_fields(ui, tx, "adv");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if tree {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.4, elev: 0.2, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        if let Some(v) = v.as_array_mut() {
            v.extend(m.cords.iter().map(|w| string("advCord", w[0], w[1], 1.6, CORD)));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.tv(if o.kind == "tags" { "adv.warnTag" } else { "adv.warnSmall" }, &[("n", o.days.to_string())])], ..Out::default() };
        };
        if o.kind == "tree" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if tool > o.hole {
            warn.push(tx.tv("adv.warnHole", &[("v", to_fixed(tool, 1))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = if o.kind == "tags" {
            vec![tx.tv("adv.info", &[("n", n.clone()), ("w", f(m.size[0])), ("h", f(m.size[1]))])]
        } else {
            vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])]
        };
        if m.cord > 0.0 {
            info.push(tx.tv("adv.cord", &[("v", to_fixed(m.cord / 1000.0, 1))]));
        }
        info.push(tx.t(&format!("adv.build.{}", o.kind)));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_calendar_can_be_cut() {
        let tx = Texts::new("de");
        for i in 0..TAGS.len() {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","tag":"{}","mixed":{},"star":{},"days":{},"size":{},"w":{},"h":420,"t":{}}}"#, TAGS[i], i % 2 == 0, i % 3 != 0, [24, 24, 12, 31, 4][i], 36 + 6 * i, 285 + 40 * i, 3 + i);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = AdventCal::default();
                g.load(&set);
                g.o.rows = g.o.rows.min(g.o.days);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                // 24 lose Schilder brauchen die Prüfung „nichts steckt im anderen“ nicht
                super::super::build3d::check_kit(&set, if kind == "tags" { &m.pieces[..2] } else { &m.pieces }, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + m.cords.len(), "{set}");
                let mut h = AdventCal::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        assert!(AdventCal::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = AdventCal::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(5.0) };
        for (set, key) in [(r#"{"w":150}"#, "adv.warnSmall"), (r#"{"kind":"tags","tag":"star","size":25,"hole":9}"#, "adv.warnTag"), (r#"{"hole":4,"bar":40}"#, "adv.warnHole"), (r#"{"kind":"tree","h":400,"w":400}"#, "sw.warn.tool")] {
            let mut g = AdventCal::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
