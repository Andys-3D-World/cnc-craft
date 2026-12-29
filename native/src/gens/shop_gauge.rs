//! WERKSTATT-LEHREN – Fenster zur Rechnung aus core/src/shopgauge.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::jsmath::js_num;
use crate::shopgauge::{gauge, limits, preset, values, Gauge, Opts, KINDS};
use crate::Texts;
use eframe::egui;
use serde_json::{json, Value};

const LONG: usize = 200;

pub struct ShopGauge {
    pub o: Opts,
    /// Maße, wie sie eingetippt sind
    list: String,
    words: Words,
}
/// Zahl in der Schreibweise der Sprache
fn show(tx: &Texts, v: f64) -> String {
    let s = js_num((v * 100.0).round() / 100.0);
    if matches!(tx.lang.as_str(), "en" | "zh") { s } else { s.replace('.', ",") }
}
fn filling(kind: &str) -> String {
    preset(kind).values.iter().map(|v| js_num(*v)).collect::<Vec<_>>().join(" ")
}
/// Lehren mit einer Liste von Maßen
fn listed(kind: &str) -> bool {
    !matches!(kind, "centre" | "pins")
}
impl Default for ShopGauge {
    fn default() -> Self {
        ShopGauge { o: preset("corners"), list: filling("corners"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl ShopGauge {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Result<Gauge, String> {
        let list = values(&self.list, limits(&self.o.kind)).0;
        let mut m = gauge(&Opts { values: list, tool, ..self.o.clone() })?;
        for l in std::mem::take(&mut m.labels) {
            let sign = if self.o.kind == "centre" { "Ø " } else { "" };
            let a = self.words.small(c.tx, &format!("{sign}{}{}", show(c.tx, l.value), l.unit), l.field, 0.7 * (l.field[3] - l.field[1]), warn);
            m.pieces[l.piece].marks.extend(a);
        }
        Ok(m)
    }
}

impl Generator for ShopGauge {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "shopGauge"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_shop_gauge"
    }
    fn title_key(&self) -> &'static str {
        "wsg.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wsg.desc")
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
        (self.o, self.list) = (preset(&self.o.kind), filling(&self.o.kind));
        take_text(&s, "values", &mut self.list, LONG);
        let o = &mut self.o;
        take_count(&s, "n", &mut o.n, 2, 24);
        for (k, v, lo, hi) in [("size", &mut o.size, 40.0, 400.0), ("pitch", &mut o.pitch, 12.0, 150.0), ("edge", &mut o.edge, 8.0, 200.0), ("hole", &mut o.hole, 2.0, 20.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "values": self.list, "size": o.size, "n": o.n, "pitch": o.pitch, "edge": o.edge, "hole": o.hole, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "wsg-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "wsg.kind.") {
            let old = self.o.clone();
            self.o = Opts { t: old.t, play: old.play, ..preset(&old.kind) };
            self.list = filling(&old.kind);
            if tx.lang != "en" {
                self.list = self.list.replace('.', ",");
            }
        }
        let kind = self.o.kind.clone();
        hint(ui, tx.t(&format!("wsg.for.{kind}")));
        super::form::card(ui, tx, "content");
        let o = &mut self.o;
        if listed(&kind) {
            super::deco_text(ui, tx, tx.t(&format!("wsg.list.{kind}")), &mut self.list, LONG, "5 10 15");
            hint(ui, tx.t("wsg.listHint"));
        }
        match kind.as_str() {
            "angles" => num(ui, tx.t("wsg.side"), &mut o.size, 40.0, 400.0, 5.0, "mm"),
            "drills" => num(ui, tx.t("wsg.wide"), &mut o.size, 40.0, 400.0, 5.0, "mm"),
            "centre" => num(ui, tx.t("wsg.most"), &mut o.size, 40.0, 400.0, 5.0, "mm"),
            "pins" => {
                count(ui, tx.t("wsg.n"), &mut o.n, 2, 24);
                num(ui, tx.t("jwl.pitch"), &mut o.pitch, 12.0, 150.0, 1.0, "mm");
                num(ui, tx.t("wsg.edge"), &mut o.edge, 8.0, 200.0, 0.5, "mm");
                num(ui, tx.t("jwl.hole"), &mut o.hole, 2.0, 20.0, 0.1, "mm");
                hint(ui, tx.t("wsg.pinHint"));
                false
            }
            _ => false,
        };
        super::form::card(ui, tx, "font");
        self.words.font_fields(ui, tx, "wsg");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if matches!(kind.as_str(), "drills" | "pins") {
            num(ui, tx.t("wsg.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        }
        hint(ui, tx.t("wsg.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.95, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        Some((view(&m.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        let [low, high] = limits(&o.kind);
        let all = |l: &[f64]| l.iter().map(|v| show(tx, *v)).collect::<Vec<_>>().join(", ");
        let bad = values(&self.list, [low, high]).1;
        if listed(&o.kind) && !bad.is_empty() {
            warn.push(tx.tv("wsg.warnList", &[("l", bad.join(", ")), ("a", show(tx, low)), ("b", show(tx, high)), ("n", crate::shopgauge::MOST.to_string())]));
        }
        let m = match self.made(c, tool, &mut warn) {
            Ok(m) => m,
            Err(e) => {
                warn.push(tx.t(match e.as_str() { "empty" => "wsg.warnEmpty", "tool" => "wsg.warnTool", _ => "wsg.warnSmall" }));
                return Out { warn, ..Out::default() };
            }
        };
        if !m.left.is_empty() {
            warn.push(tx.tv(if o.kind == "radii" { "wsg.warnFillet" } else { "wsg.warnLeft" }, &[("l", all(&m.left))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("wsg.info", &[("n", n.clone())]), tx.t(&format!("wsg.how.{}", o.kind)), tx.t("wsg.exact")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gauge_can_be_cut() {
        let tx = Texts::new("de");
        for kind in KINDS {
            for (i, list) in ["", "12", "10 12,5 20 33; 45 70"].into_iter().enumerate() {
                let mut set = json!({ "kind": kind, "size": 80 + 60 * i, "n": 3 + 5 * i, "pitch": 32, "hole": 5 + i, "t": 3 + 3 * i });
                if !list.is_empty() {
                    set["values"] = json!(list);
                }
                let (mode, tool) = if i == 1 { ("mill", Some(3.0)) } else { ("laser", None) };
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = ShopGauge::default();
                g.load(&set.to_string());
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&set.to_string(), &m.pieces, g.o.t);
                // jede Zahl ist graviert
                assert!(m.pieces.iter().filter(|p| p.name != "wsgFence").all(|p| !p.marks.is_empty()), "{set}");
                let o = g.build(&c);
                assert!(o.warn.iter().all(|w| kind == "drills" && i == 2 && w.contains("45, 70")), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
                let mut h = ShopGauge::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
        assert_eq!((show(&tx, 22.5), show(&Texts::new("en"), 22.5), show(&tx, 10.0)), ("22,5".into(), "22.5".into(), "10".into()));
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"values":"5 abc"}"#, "wsg.warnList"), (r#"{"values":""}"#, "wsg.warnEmpty"), (r#"{"kind":"pins"}"#, "wsg.warnTool"), (r#"{"kind":"pins","pitch":12,"hole":10}"#, "wsg.warnSmall"), (r#"{"kind":"drills"}"#, "wsg.warnLeft"), (r#"{"kind":"radii","values":"2 8"}"#, "wsg.warnFillet")] {
            let mut g = ShopGauge::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
