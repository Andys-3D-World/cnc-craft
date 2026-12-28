//! KABELHALTER UND LADESTATION – Fenster zu den Rechnungen aus core/src/cableclip.rs und chargedock.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::chargedock;
use crate::cableclip::{cables, least_size, Cables, Opts, KINDS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

/// so viele Zeichen fasst das Feld mit den Namen
const NAMES: usize = 300;
/// die Ladestation hat ihre eigene Rechnung
const ALL: [&str; 4] = [KINDS[0], KINDS[1], KINDS[2], "dock"];
/// so viele Geräte passen höchstens nebeneinander
const DOCK: usize = 12;

pub struct CableHolder {
    /// die Ladestation nimmt davon Art, Anzahl, Material und Spiel
    pub o: Opts,
    dock: chargedock::Opts,
    motif: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), n: 5, cable: 6.0, web: 8.0, snap: true, wall: false, w: 45.0, h: 35.0, t: 4.0, play: 0.15, tool: 0.0 };
    match kind {
        "winder" => Opts { n: 2, cable: 5.0, web: 5.0, w: 60.0, h: 90.0, ..o },
        "dock" => Opts { n: 4, ..o },
        "tag" => Opts { n: 6, web: 5.0, w: 65.0, h: 24.0, t: 3.0, ..o },
        _ => o,
    }
}
fn dock() -> chargedock::Opts {
    chargedock::Opts { n: 4, gap: 18.0, deep: 120.0, foot: 45.0, high: 80.0, cable: 12.0, motif: vec![], size: 26.0, t: 4.0, play: 0.15, tool: 0.0 }
}
impl Default for CableHolder {
    fn default() -> Self {
        CableHolder { o: preset("comb"), dock: dock(), motif: "night".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl CableHolder {
    /// lose Teile: je Teil ein Name
    fn names(&self) -> Vec<&str> {
        self.words.text.split(super::COMMAS).map(str::trim).filter(|q| !q.is_empty()).collect()
    }
    fn is_dock(&self) -> bool {
        self.o.kind == "dock"
    }
    fn dock_opts(&self, tool: f64) -> chargedock::Opts {
        let motif = theme(&self.motif).and_then(|t| tile(t.0[0])).unwrap_or_default();
        chargedock::Opts { n: self.o.n, t: self.o.t, play: self.o.play, motif, tool, ..self.dock.clone() }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Cables> {
        let mut m = if self.is_dock() {
            let d = chargedock::build(&self.dock_opts(tool)).ok()?;
            if self.motif != "none" && d.motif == 0.0 {
                warn.push(c.tx.t("sto.warnMotif"));
            }
            Cables { pieces: d.pieces, size: d.size, text: vec![d.text], mouth: d.cable }
        } else {
            cables(&Opts { tool, ..self.o.clone() }).ok()?
        };
        let names = self.names();
        for (k, (i, b)) in m.text.clone().into_iter().enumerate() {
            let text = if self.o.kind == "comb" || self.is_dock() { self.words.text.as_str() } else if names.is_empty() { "" } else { names[k % names.len()] };
            let mut new = vec![];
            (m.pieces[i].marks, m.pieces[i].lines) = Words { text: text.into(), ..self.words.clone() }.fit(c.tx, b, &mut new);
            // dieselbe Warnung nur einmal, auch bei vielen Teilen
            new.retain(|w| !warn.contains(w));
            warn.append(&mut new);
        }
        Some(m)
    }
    fn dock_fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, d) = (c.tx, &mut self.dock);
        super::form::card(ui, tx, "holes");
        count(ui, tx.t("cbl.dockN"), &mut self.o.n, 1, DOCK);
        num(ui, tx.t("cbl.dockGap"), &mut d.gap, 8.0, 120.0, 0.5, "mm");
        num(ui, tx.t("cbl.dockNotch"), &mut d.cable, 4.0, 60.0, 0.5, "mm");
        hint(ui, tx.t("cbl.dockHint"));
        super::form::card(ui, tx, "size");
        num(ui, tx.t("cbl.dockDeep"), &mut d.deep, 60.0, 500.0, 1.0, "mm");
        num(ui, tx.t("cbl.dockFins"), &mut d.high, 15.0, 300.0, 1.0, "mm");
        num(ui, tx.t("cbl.dockFoot"), &mut d.foot, 15.0, 200.0, 1.0, "mm");
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "cbl-motif", tx.t("sto.motif"), &mut self.motif, &super::wall_clock::WREATH, "box.pat.");
        if self.motif != "none" {
            num(ui, tx.t("sto.size"), &mut d.size, 8.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "cbl", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("cbl.dockHeat"));
    }
    fn dock_build(&self, c: &Ctx, tool: f64, mut warn: Vec<String>) -> Out {
        let (tx, f, d) = (c.tx, |v: f64| to_fixed(v, 0), self.dock_opts(tool));
        let need = chargedock::least(&d);
        if [d.gap, d.deep, d.foot, d.high].iter().zip(&need).any(|(v, n)| *v < n - 1e-6) {
            let v: Vec<String> = need.iter().map(|q| f(q.ceil())).collect();
            return Out { warn: vec![tx.tv("cbl.warnDock", &[("g", v[0].clone()), ("d", v[1].clone()), ("f", v[2].clone()), ("h", v[3].clone())])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        if tool > m.mouth + 1e-6 {
            warn.push(tx.tv("cbl.warnTool", &[("v", to_fixed(m.mouth, 1))]));
        }
        if tool > d.t + d.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(d.t + d.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("cbl.infoDock", &[("n", n.clone()), ("k", d.n.to_string()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t("cbl.build.dock")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

impl Generator for CableHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "cableHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_cable_holder"
    }
    fn title_key(&self) -> &'static str {
        "cbl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("cbl.desc")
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
        take_enum(&s, "kind", &mut self.o.kind, &ALL);
        take_enum(&s, "motif", &mut self.motif, &super::wall_clock::WREATH);
        let d = &mut self.dock;
        for (k, v, lo, hi) in [("gap", &mut d.gap, 8.0, 120.0), ("deep", &mut d.deep, 60.0, 500.0), ("foot", &mut d.foot, 15.0, 200.0), ("fins", &mut d.high, 15.0, 300.0), ("notch", &mut d.cable, 4.0, 60.0), ("size", &mut d.size, 8.0, 200.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.o = preset(&self.o.kind);
        let o = &mut self.o;
        take_count(&s, "n", &mut o.n, 1, if o.kind == "dock" { DOCK } else { 24 });
        for (k, v, lo, hi) in [("cable", &mut o.cable, 1.5, 30.0), ("web", &mut o.web, 2.0, 40.0), ("w", &mut o.w, 15.0, 300.0), ("h", &mut o.h, 10.0, 300.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "snap", &mut o.snap);
        take_bool(&s, "wall", &mut o.wall);
        self.words.load(&s);
        super::take_text(&s, "text", &mut self.words.text, NAMES);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "n": o.n, "cable": o.cable, "web": o.web, "w": o.w, "h": o.h, "t": o.t, "play": o.play, "snap": o.snap, "wall": o.wall });
        // die Werte der Ladestation nur, wenn sie gewählt ist
        if self.is_dock() {
            let d = &self.dock;
            for (k, v) in [("gap", d.gap), ("deep", d.deep), ("foot", d.foot), ("fins", d.high), ("notch", d.cable), ("size", d.size)] {
                s[k] = v.into();
            }
            s["motif"] = self.motif.as_str().into();
        }
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "cbl-kind", tx.t("crk.kind"), &mut self.o.kind, &ALL, "cbl.kind.");
        if self.o.kind != old {
            self.o = Opts { cable: self.o.cable, snap: self.o.snap, ..preset(&self.o.kind) };
        }
        if self.is_dock() {
            return self.dock_fields(ui, c);
        }
        let o = &mut self.o;
        let comb = o.kind == "comb";
        super::form::card(ui, tx, "holes");
        count(ui, tx.t(if comb { "cbl.n" } else { "cbl.pieces" }), &mut o.n, 1, 24);
        num(ui, tx.t("cbl.cable"), &mut o.cable, 1.5, 30.0, 0.1, "mm");
        check(ui, tx.t("cbl.snap"), &mut o.snap);
        hint(ui, tx.t("cbl.snapHint"));
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if comb { "cbl.gap" } else { "cbl.web" }), &mut o.web, 2.0, 40.0, 0.5, "mm");
        if comb {
            check(ui, tx.t("cbl.wall"), &mut o.wall);
        }
        if !comb {
            num(ui, tx.t("part.width"), &mut o.w, 15.0, 300.0, 1.0, "mm");
        }
        num(ui, tx.t(if comb { "cbl.high" } else { "part.height" }), &mut o.h, 10.0, 300.0, 1.0, "mm");
        if comb && !o.wall {
            num(ui, tx.t("cbl.deep"), &mut o.w, 15.0, 300.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "text");
        if comb {
            self.words.fields(ui, tx, "cbl", tx.t("ds.text"));
        } else {
            super::deco_text(ui, tx, tx.t("cst.names"), &mut self.words.text, NAMES, &tx.t("gen.textEmpty"));
            self.words.font_fields(ui, tx, "cbl");
            hint(ui, tx.t("cbl.namesHint"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if comb && !self.o.wall {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: if self.o.kind == "comb" || self.is_dock() { 0.45 } else { 0.95 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if self.is_dock() {
            return self.dock_build(c, tool, warn);
        }
        let (o, comb) = (&self.o, self.o.kind == "comb");
        let need = least_size(o);
        let wide = !comb || !o.wall;
        if o.h < need[1] - 1e-6 || wide && o.w < need[0] - 1e-6 {
            let key = if !comb { "cbl.warnSize" } else if o.wall { "cbl.warnHigh" } else { "cbl.warnComb" };
            return Out { warn: vec![tx.tv(key, &[("w", to_fixed(need[0].ceil(), 0)), ("h", to_fixed(need[1].ceil(), 0))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (f, min) = (|v: f64| to_fixed(v, 0), least(c.mode));
        if o.web < min - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(min, 1))]));
        }
        if tool > m.mouth + 1e-6 {
            warn.push(tx.tv("cbl.warnTool", &[("v", to_fixed(m.mouth, 1))]));
        }
        if !comb && self.names().len() > o.n {
            warn.push(tx.tv("cbl.warnNames", &[("n", self.names().len().to_string())]));
        }
        if comb && !o.wall && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![if comb { tx.tv("cbl.info", &[("n", n.clone()), ("k", o.n.to_string()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]) } else { tx.tv("cbl.infoLoose", &[("n", n.clone()), ("w", f(m.size[0])), ("h", f(m.size[1]))]) }];
        info.push(tx.tv("cbl.mouth", &[("v", to_fixed(m.mouth, 1))]));
        info.push(tx.t(&format!("cbl.build.{}", if comb && o.wall { "wall" } else { o.kind.as_str() })));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_cable_holder_can_be_cut() {
        let tx = Texts::new("de");
        for (i, set) in ["{}", r#"{"text":"Schreibtisch","n":8}"#, r#"{"wall":true,"text":"Büro"}"#, r#"{"kind":"winder","text":"USB-C, HDMI"}"#, r#"{"kind":"winder","n":5,"cable":7,"w":80,"h":120}"#, r#"{"kind":"tag","text":"Router, TV, Lampe, Drucker"}"#, r#"{"kind":"tag","snap":false,"n":12,"cable":8,"w":80,"h":30}"#].iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1200.0, 800.0], mode, tool_d: tool };
            let mut g = CableHolder::default();
            g.load(set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            // jeder Text kommt an, bei losen Teilen auf jedes Teil
            assert_eq!(m.text.iter().filter(|q| !m.pieces[q.0].marks.is_empty()).count(), if g.words.text.is_empty() { 0 } else { m.text.len() }, "{set}");
            let mut h = CableHolder::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }
    /// die Schrift fehlt: die Meldung steht einmal da, nicht für jedes Teil
    #[test]
    fn a_warning_comes_once() {
        let tx = Texts::new("de");
        let c = Ctx { tx: &tx, bed: [1200.0, 800.0], mode: "laser", tool_d: None };
        let mut g = CableHolder::default();
        g.load(r#"{"kind":"tag","n":6,"text":"A","font":"Gibt es nicht"}"#);
        let w = g.build(&c).warn;
        assert_eq!(w.len(), 1, "{w:?}");
    }
    #[test]
    fn charging_stations_can_be_cut() {
        let tx = Texts::new("de");
        for (i, motif) in super::super::wall_clock::WREATH.iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1200.0, 800.0], mode, tool_d: tool };
            let n = 1 + i % DOCK;
            let mut g = CableHolder::default();
            g.load(&format!(r#"{{"kind":"dock","n":{n},"motif":"{motif}","text":"Laden"}}"#));
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(motif, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{motif}: {:?}", o.warn);
            // Wand vorn, Leiste, Zwischenboden, zwei Seiten und zwischen den Geräten je eine Wand
            assert_eq!(o.parts.len(), 5 + n - 1, "{motif}");
            assert!(!m.pieces[0].marks.is_empty());
            let mut h = CableHolder::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(CableHolder::default().build(&c).warn.is_empty(), "{:?}", CableHolder::default().build(&c).warn);
        for (set, key) in [(r#"{"kind":"tag","h":12}"#, "cbl.warnSize"), (r#"{"kind":"winder","w":30}"#, "cbl.warnSize"), (r#"{"h":15}"#, "cbl.warnComb"), (r#"{"wall":true,"h":15}"#, "cbl.warnHigh"), (r#"{"web":2}"#, "lmp.warnWeb"), (r#"{"cable":3}"#, "cbl.warnTool"), (r#"{"kind":"tag","n":2,"text":"A, B, C"}"#, "cbl.warnNames"), (r#"{"t":2.5}"#, "sw.warn.tool"), (r#"{"kind":"dock","gap":10}"#, "cbl.warnDock"), (r#"{"kind":"dock","t":2,"foot":15}"#, "sto.warnMotif")] {
            let mut g = CableHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
