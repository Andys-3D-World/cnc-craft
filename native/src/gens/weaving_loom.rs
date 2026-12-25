//! WEBRAHMEN – Fenster zur Rechnung aus core/src/loom.rs
use super::boxkit::hint;
use super::build3d::{laid, string, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::flatkit::{turned, XY};
use crate::jsmath::to_fixed;
use crate::loom::{loom, notch, Loom, Opts, KINDS};
use crate::nameconnect::ScoreLine;
use eframe::egui;
use serde_json::{json, Value};

/// Farbe der Kettfäden in der 3D-Ansicht
const YARN: [u8; 3] = [0xf2, 0xea, 0xd8];

pub struct WeavingLoom {
    pub o: Opts,
    words: Words,
}
impl Default for WeavingLoom {
    fn default() -> Self {
        WeavingLoom {
            o: Opts { kind: "bars".into(), w: 160.0, h: 230.0, pitch: 7.5, notch: 1.6, deep: 6.0, bar: 28.0, feet: true, shuttles: 1, needle: true, comb: true, heddle: true, t: 4.0, play: 0.15, tool: 0.0 },
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl WeavingLoom {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Result<Loom, String> {
        let o = Opts { tool, ..self.o.clone() };
        let mut r = match loom(&o) {
            // das Gatter passt nicht: alles andere trotzdem zeigen
            Err(e) if e == "heddle" => {
                warn.push(c.tx.t("wlm.warnHeddle"));
                loom(&Opts { heddle: false, ..o })?
            }
            r => r?,
        };
        if let Some((i, b)) = r.text {
            let p = &mut r.pieces[i];
            if r.upright {
                // von unten nach oben: waagerecht setzen, dann um 90° drehen
                let (marks, lines) = self.words.fit(c.tx, [b[1], -b[2], b[3], -b[0]], warn);
                let up = |r: Vec<XY>| turned(r, std::f64::consts::FRAC_PI_2, [0.0; 2]);
                p.marks = marks.into_iter().map(|q| q.into_iter().map(up).collect()).collect();
                p.lines = lines.into_iter().map(|l| ScoreLine { pts: up(l.pts), closed: l.closed }).collect();
            } else {
                (p.marks, p.lines) = self.words.fit(c.tx, b, warn);
            }
        }
        Ok(r)
    }
}

impl Generator for WeavingLoom {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "loom"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_loom"
    }
    fn title_key(&self) -> &'static str {
        "wlm.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wlm.desc")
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
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_count(&s, "shuttles", &mut o.shuttles, 0, 6);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 1200.0), ("h", &mut o.h, 100.0, 1500.0), ("pitch", &mut o.pitch, 2.5, 30.0), ("notch", &mut o.notch, 0.5, 6.0), ("deep", &mut o.deep, 3.0, 15.0), ("bar", &mut o.bar, 20.0, 80.0), ("t", &mut o.t, 2.5, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        for (k, v) in [("feet", &mut o.feet), ("needle", &mut o.needle), ("comb", &mut o.comb), ("heddle", &mut o.heddle)] {
            take_bool(&s, k, v);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "w": o.w, "h": o.h, "pitch": o.pitch, "notch": o.notch, "deep": o.deep, "bar": o.bar, "feet": o.feet, "shuttles": o.shuttles, "needle": o.needle, "comb": o.comb, "heddle": o.heddle, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "wlm-kind", tx.t("crk.kind"), &mut o.kind, &KINDS, "wlm.kind.");
        let round = o.kind == "round";
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if round { "wlm.dia" } else { "wlm.w" }), &mut o.w, 60.0, 1200.0, 5.0, "mm");
        if !round {
            num(ui, tx.t("wlm.h"), &mut o.h, 100.0, 1500.0, 5.0, "mm");
        }
        num(ui, tx.t("wlm.bar"), &mut o.bar, 20.0, 80.0, 1.0, "mm");
        if o.kind == "frame" {
            check(ui, tx.t("wlm.feet"), &mut o.feet);
        }
        num(ui, tx.t("wlm.pitch"), &mut o.pitch, 2.5, 30.0, 0.5, "mm");
        hint(ui, tx.t("wlm.pitchHint"));
        num(ui, tx.t("wlm.notch"), &mut o.notch, 0.5, 6.0, 0.1, "mm");
        num(ui, tx.t("wlm.deep"), &mut o.deep, 3.0, 15.0, 0.5, "mm");
        super::form::card(ui, tx, "content");
        count(ui, tx.t("wlm.shuttles"), &mut o.shuttles, 0, 6);
        check(ui, tx.t("wlm.needle"), &mut o.needle);
        check(ui, tx.t("wlm.comb"), &mut o.comb);
        if !round {
            check(ui, tx.t("wlm.heddle"), &mut o.heddle);
            hint(ui, tx.t("wlm.heddleHint"));
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "wlm", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 20.0, 0.1, "mm");
        if !round {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.6, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        if let Some(v) = v.as_array_mut() {
            // die Kettfäden nur zum Zeigen
            v.extend(m.warp.iter().map(|w| string("loomThread", w[0], w[1], 0.9, YARN)));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let m = match self.made(c, tool, &mut warn) {
            Ok(m) => m,
            Err(e) if e == "notch" => return Out { warn: vec![tx.tv("wlm.warnNotch", &[("v", to_fixed(((notch(&Opts { tool, ..o.clone() }) + 1.2) * 10.0).ceil() / 10.0, 1))])], ..Out::default() },
            Err(_) => return Out { warn: vec![tx.t("wlm.warnSmall")], ..Out::default() },
        };
        let wide = notch(&Opts { tool, ..o.clone() });
        if wide > o.notch + 1e-6 {
            warn.push(tx.tv("wlm.warnTool", &[("v", to_fixed(wide, 1))]));
        }
        if o.kind != "round" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv("wlm.threads", &[("n", m.threads.to_string()), ("v", to_fixed(10.0 / o.pitch, 1))]),
            tx.t(&format!("wlm.build.{}", o.kind)),
            tx.t("wlm.smooth"),
        ];
        if m.pieces.iter().any(|p| p.name == "loomHeddle") {
            info.push(tx.t("wlm.use"));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_loom_can_be_cut() {
        let tx = Texts::new("de");
        for i in 0..8usize {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","text":"{}","w":{},"pitch":{},"feet":{},"shuttles":{},"needle":{},"comb":{},"heddle":{},"t":{},"notch":{}}}"#, if i % 2 == 0 { "Emma" } else { "" }, 150 + 40 * i, 6 + i, i % 3 != 0, i % 4, i % 2 == 0, i % 3 == 0, i % 4 != 3, 3 + i % 4, if i % 2 == 0 { 1.5 } else { 3.1 });
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = WeavingLoom::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|e| panic!("{set}: {e}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // 3D: alle Teile und je Kettfaden ein dünner Streifen
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + m.threads, "{set}");
                let mut h = WeavingLoom::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        assert!(WeavingLoom::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = WeavingLoom::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        for (set, key) in [(r#"{"pitch":4}"#, "wlm.warnNotch"), (r#"{"pitch":4.4}"#, "wlm.warnHeddle"), (r#"{"kind":"round","w":60}"#, "wlm.warnSmall"), ("{}", "wlm.warnTool"), (r#"{"t":2.5}"#, "sw.warn.tool")] {
            let mut g = WeavingLoom::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
