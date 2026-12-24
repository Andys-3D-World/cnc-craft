//! INSEKTENHOTEL UND FUTTERHAUS – Fenster zur Rechnung aus core/src/gardenhouse.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::gardenhouse::{house, House, Opts};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 2] = ["insect", "feeder"];

pub struct GardenHouse {
    pub o: Opts,
    kind: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { feeder: false, w: 200.0, d: 100.0, h: 180.0, t: 8.0, play: 0.2, eave: 20.0, cols: 2, rows: 2, rim: 25.0, hang: 8.0, drain: true, tool: 0.0 };
    if kind == "feeder" { Opts { feeder: true, w: 200.0, d: 150.0, h: 140.0, ..o } } else { o }
}
impl Default for GardenHouse {
    fn default() -> Self {
        GardenHouse { o: preset("insect"), kind: "insect".into(), words: Words::new("") }
    }
}
impl GardenHouse {
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<House> {
        let o = Opts { tool, ..self.o.clone() };
        let mut h = house(&o).ok()?;
        // der Name steht auf dem rechten Dachbrett; dort zeigt x nach links und y nach unten, also um 180 Grad gedreht
        let roof = h.pieces.iter_mut().find(|p| p.name == "houseRoofA")?;
        let side = o.eave + 2.0 * o.t + 8.0;
        let (len, down) = (o.d + 2.0 * (o.t + o.eave), o.w / std::f64::consts::SQRT_2 + o.eave);
        let high = (down * 0.45).min((len - 2.0 * side) * 0.4);
        let b = [side, down * 0.5 - high / 2.0, len - side, down * 0.5 + high / 2.0];
        let (area, lines) = self.words.fit(c.tx, b, warn);
        let turn = |q: &[f64; 2]| [b[0] + b[2] - q[0], b[1] + b[3] - q[1]];
        roof.marks = area.iter().map(|p| p.iter().map(|r| r.iter().map(turn).collect()).collect()).collect();
        roof.lines = lines.into_iter().map(|l| crate::nameconnect::ScoreLine { pts: l.pts.iter().map(turn).collect(), ..l }).collect();
        Some(h)
    }
}

impl Generator for GardenHouse {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "gardenHouse"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_garden_house"
    }
    fn title_key(&self) -> &'static str {
        "gdh.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("gdh.desc")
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
        for (k, v, lo, hi) in [("w", &mut o.w, 100.0, 800.0), ("d", &mut o.d, 60.0, 500.0), ("h", &mut o.h, 80.0, 800.0), ("t", &mut o.t, 4.0, 25.0), ("play", &mut o.play, 0.0, 1.0), ("eave", &mut o.eave, 0.0, 100.0),
            ("rim", &mut o.rim, 10.0, 100.0), ("hang", &mut o.hang, 0.0, 20.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "cols", &mut o.cols, 1, 6);
        take_count(&s, "rows", &mut o.rows, 1, 8);
        take_bool(&s, "drain", &mut o.drain);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "w": o.w, "d": o.d, "h": o.h, "t": o.t, "play": o.play, "eave": o.eave, "rim": o.rim, "hang": o.hang, "cols": o.cols, "rows": o.rows, "drain": o.drain });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "layout");
        let before = self.kind.clone();
        pick(ui, tx, "gdh-kind", tx.t("gdh.kind"), &mut self.kind, &KINDS, "gdh.kind.");
        if before != self.kind {
            self.o = preset(&self.kind);
        }
        let o = &mut self.o;
        if o.feeder {
            num(ui, tx.t("gdh.rim"), &mut o.rim, 10.0, 100.0, 1.0, "mm");
            hint(ui, tx.t("gdh.feedHint"));
        } else {
            count(ui, tx.t("wtr.cols"), &mut o.cols, 1, 6);
            count(ui, tx.t("gdh.rows"), &mut o.rows, 1, 8);
            hint(ui, tx.t("gdh.beeHint"));
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 100.0, 800.0, 1.0, "mm");
        num(ui, tx.t("gdh.d"), &mut o.d, 60.0, 500.0, 1.0, "mm");
        num(ui, tx.t("gdh.h"), &mut o.h, 80.0, 800.0, 1.0, "mm");
        super::form::card(ui, tx, "roof");
        num(ui, tx.t("gdh.eave"), &mut o.eave, 0.0, 100.0, 1.0, "mm");
        self.words.fields(ui, tx, "gdh", tx.t("gdh.text"));
        super::form::card(ui, tx, "holes");
        if !self.o.feeder {
            num(ui, tx.t("gdh.hang"), &mut self.o.hang, 0.0, 20.0, 0.5, "mm");
        }
        check(ui, tx.t("gdh.drain"), &mut self.o.drain);
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 4.0, 25.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("gdh.weather"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.65, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(h) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let l = laid(tx, &h.pieces, c.bed);
        if h.tight {
            warn.push(tx.t(if o.feeder { "gdh.warnOpen" } else { "gdh.warnCells" }));
        }
        if !o.feeder && o.d < 80.0 {
            warn.push(tx.t("gdh.warnDepth"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let size = [("n", n.clone()), ("h", f(h.high)), ("w", f(h.cell[0].max(0.0))), ("c", f(h.cell[1].max(0.0)))];
        let info = vec![tx.tv(if o.feeder { "gdh.infoFeeder" } else { "gdh.info" }, &size), tx.t("gdh.build")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("gdh.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn both_houses_fit_together() {
        let tx = Texts::new("en");
        // Haus mit 2 × 2 Fächern: 2 Giebel, Boden, 2 Zwischenböden, 2 Seiten, 2 Trenner, 2 Dachbretter
        for (kind, parts) in [("insect", 11), ("feeder", 7)] {
            for (mode, tool) in [("laser", None), ("mill", Some(4.0))] {
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = GardenHouse::default();
                g.load(&format!(r#"{{"kind":"{kind}","text":"Villa","d":160}}"#));
                let m = g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap();
                super::super::build3d::check_kit(&format!("{kind} {mode}"), &m.pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (parts, 0), "{kind} {:?}", o.warn);
            }
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"cols":6}"#, "gdh.warnCells"), (r#"{"kind":"feeder","h":80,"rim":100}"#, "gdh.warnOpen"), (r#"{"d":70}"#, "gdh.warnDepth")] {
            let mut g = GardenHouse::default();
            g.load(set);
            assert!(g.build(&c).warn.contains(&tx.t(key)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
