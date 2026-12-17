//! VOGELHAUS (Nistkasten und Deko-Häuschen) – Felder, Vorgaben und Grenzen wie src-ui/bh.rs + gens2.rs (bh_def, bh_clean, bh_load,
//! bh_insert), Rechnung aus src-tauri/src/birdhouse.rs. Jede Art merkt sich ihre eigenen Werte. Ohne 3D-Ansicht.
use super::boxkit::{hint, panel_parts};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::birdhouse::{bird_problem, birdhouse_panels, birdhouse_size, hole_floor, BirdhouseOptions};
use crate::jsmath::{js_num, js_round, to_fixed};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 2] = ["nest", "ornament"];
const HOLE_SIZES: [f64; 5] = [26.0, 28.0, 32.0, 34.0, 45.0];
const HANGERS: [&str; 9] = ["ring", "arch", "point", "heart", "star", "crown", "wings", "tree", "none"];
const ENTRANCES: [&str; 13] = ["circle", "arch", "heart", "square", "triangle", "pentagon", "star", "diamond", "flower", "leaf", "tree", "clover", "none"];
const BASES: [&str; 10] = ["rect", "round", "oval", "wave", "circle", "flower", "rosette", "notched", "concave", "none"];
const ROOF_EDGES: [&str; 7] = ["plain", "scallops", "points", "teeth", "waves", "petals", "holes"];

#[derive(Clone, Debug, PartialEq)]
struct Opts {
    kind: String,
    w: f64,
    d: f64,
    h: f64,
    t: f64,
    finger: f64,
    kerf: f64,
    pitch: f64,
    overhang: f64,
    hole: f64,
    perch: bool,
    drain: bool,
    vent: bool,
    hang: bool,
    door: bool,
    entrance: String,
    hanger: String,
    base: String,
    frame: bool,
    base_margin: f64,
    roof_tabs: bool,
    roof_edge: String,
    edge_count: f64,
}

/// bh_def: Vorgaben je Art (die Felder der anderen Art bekommen die Vorgaben, die das Fenster beim Füllen einsetzt)
fn defaults(kind: &str) -> Opts {
    let common = |o: Opts| Opts { entrance: "circle".into(), hanger: "ring".into(), base: "rect".into(), base_margin: 5.0, ..o };
    if kind == "nest" {
        common(Opts {
            kind: "nest".into(),
            w: 120.0,
            d: 120.0,
            h: 180.0,
            t: 6.0,
            finger: 15.0,
            kerf: 0.1,
            pitch: 40.0,
            overhang: 20.0,
            hole: 32.0,
            perch: false,
            drain: true,
            vent: true,
            hang: true,
            door: false,
            entrance: String::new(),
            hanger: String::new(),
            base: String::new(),
            frame: false,
            base_margin: 0.0,
            roof_tabs: true,
            roof_edge: "plain".into(),
            edge_count: 0.0,
        })
    } else {
        common(Opts {
            kind: "ornament".into(),
            w: 40.0,
            d: 34.0,
            h: 32.0,
            t: 3.0,
            finger: 8.0,
            kerf: 0.1,
            pitch: 45.0,
            overhang: 4.0,
            hole: 14.0,
            perch: true,
            drain: false,
            vent: false,
            hang: false,
            door: false,
            entrance: String::new(),
            hanger: String::new(),
            base: String::new(),
            frame: true,
            base_margin: 0.0,
            roof_tabs: true,
            roof_edge: "scallops".into(),
            edge_count: 0.0,
        })
    }
}

/// bh_clean: gespeicherte Werte einer Art über die Vorgaben legen
fn clean(s: &Value, kind: &str) -> Opts {
    let mut o = defaults(kind);
    if !s.is_object() {
        return o;
    }
    for (k, v) in [("w", &mut o.w), ("d", &mut o.d), ("h", &mut o.h), ("t", &mut o.t), ("finger", &mut o.finger), ("kerf", &mut o.kerf), ("pitch", &mut o.pitch),
        ("overhang", &mut o.overhang), ("hole", &mut o.hole), ("baseMargin", &mut o.base_margin), ("edgeCount", &mut o.edge_count)] {
        take_num(s, k, v, 0.0, f64::MAX);
    }
    for (k, v) in [("perch", &mut o.perch), ("drain", &mut o.drain), ("vent", &mut o.vent), ("hang", &mut o.hang), ("door", &mut o.door), ("frame", &mut o.frame), ("roofTabs", &mut o.roof_tabs)] {
        take_bool(s, k, v);
    }
    take_enum(s, "hanger", &mut o.hanger, &HANGERS);
    take_enum(s, "entrance", &mut o.entrance, &ENTRANCES);
    take_enum(s, "base", &mut o.base, &BASES);
    take_enum(s, "roofEdge", &mut o.roof_edge, &ROOF_EDGES);
    if kind == "nest" && !HOLE_SIZES.contains(&o.hole) {
        o.hole = 32.0;
    }
    o
}

impl Opts {
    /// wie read() im Fenster: ab 0, in die Grenzen; Haken der anderen Art aus
    fn norm(&self) -> Opts {
        let mut o = self.clone();
        let orn = o.kind == "ornament";
        let lim = |v: f64, lo: f64, hi: f64, dv: f64| if v.is_finite() && v >= 0.0 { v.max(lo).min(hi) } else { dv };
        let dv = defaults(&o.kind);
        o.w = lim(o.w, 0.0, 5000.0, dv.w);
        o.d = lim(o.d, 0.0, 5000.0, dv.d);
        o.h = lim(o.h, 0.0, 5000.0, dv.h);
        o.t = lim(o.t, 0.5, 50.0, dv.t);
        o.finger = lim(o.finger, 1.0, 5000.0, dv.finger);
        o.kerf = lim(o.kerf, 0.0, 2.0, dv.kerf);
        o.pitch = lim(o.pitch, 20.0, 60.0, dv.pitch);
        o.overhang = lim(o.overhang, 0.0, 200.0, dv.overhang);
        o.hole = if orn { lim(o.hole, 3.0, 500.0, dv.hole) } else if o.hole != 0.0 && o.hole.is_finite() { o.hole } else { dv.hole };
        o.base_margin = lim(o.base_margin, 0.0, 100.0, dv.base_margin);
        o.edge_count = js_round(lim(o.edge_count, 0.0, 200.0, 0.0));
        if orn {
            o.drain = false;
            o.vent = false;
            o.hang = false;
            o.door = false;
        }
        o
    }
    fn calc(&self) -> Option<BirdhouseOptions> {
        serde_json::from_value(json!({
            "w": self.w, "d": self.d, "h": self.h, "t": self.t, "finger": self.finger, "kerf": self.kerf, "pitch": self.pitch, "overhang": self.overhang,
            "hole": self.hole, "perch": self.perch, "drain": self.drain, "vent": self.vent, "hang": self.hang, "door": self.door, "kind": self.kind,
            "entrance": self.entrance, "hanger": self.hanger, "base": self.base, "frame": self.frame, "baseMargin": self.base_margin,
            "roofTabs": self.roof_tabs, "roofEdge": self.roof_edge, "edgeCount": self.edge_count,
        }))
        .ok()
    }
    fn json(&self) -> Value {
        json!({
            "kind": self.kind, "w": self.w, "d": self.d, "h": self.h, "t": self.t, "finger": self.finger, "kerf": self.kerf, "pitch": self.pitch,
            "overhang": self.overhang, "hole": self.hole, "perch": self.perch, "drain": self.drain, "vent": self.vent, "hang": self.hang, "door": self.door,
            "entrance": self.entrance, "hanger": self.hanger, "base": self.base, "frame": self.frame, "baseMargin": self.base_margin,
            "roofTabs": self.roof_tabs, "roofEdge": self.roof_edge, "edgeCount": self.edge_count,
        })
    }
}

pub struct Birdhouse {
    /// gerade gewählte Art
    kind: String,
    nest: Opts,
    orn: Opts,
}

impl Default for Birdhouse {
    fn default() -> Self {
        Birdhouse { kind: "nest".into(), nest: defaults("nest"), orn: defaults("ornament") }
    }
}

impl Birdhouse {
    fn cur(&self) -> &Opts {
        if self.kind == "ornament" { &self.orn } else { &self.nest }
    }
}

impl Generator for Birdhouse {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie bh.rs der App: Platten mit Namen
        super::look::Look::panel(true)
    }
    fn key(&self) -> &'static str {
        "birdhouse"
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "bh.view.hint"
    }
    /// fertiges Vogelhaus ohne Schnittspalt, nur ohne Problem – wie bh.rs
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        let o = self.cur().norm();
        let ok = |o: &Opts| o.calc().filter(|b| bird_problem(b).is_empty());
        let flat = ok(&o).and_then(|_| ok(&Opts { kerf: 0.0, ..o.clone() })).and_then(|b| birdhouse_panels(&b).ok());
        Some((flat.map(|ps| serde_json::to_value(ps).unwrap_or(json!([]))).unwrap_or(json!([])), o.t))
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_birdhouse"
    }
    fn title_key(&self) -> &'static str {
        "bh.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("bh.desc")
    }
    fn place_key(&self) -> &'static str {
        "bh.create"
    }
    fn reset(&mut self) {
        *self = Birdhouse::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // ältere Version: ein einzelner Nistkasten ohne „kind“
        if !s["nest"].is_object() && !s["ornament"].is_object() {
            *self = Birdhouse { kind: "nest".into(), nest: clean(&s, "nest"), orn: defaults("ornament") };
            return;
        }
        let kind = s["kind"].as_str().filter(|k| KINDS.contains(k)).unwrap_or("nest");
        *self = Birdhouse { kind: kind.into(), nest: clean(&s["nest"], "nest"), orn: clean(&s["ornament"], "ornament") };
    }
    fn save(&self) -> String {
        json!({ "kind": self.kind, "nest": self.nest.norm().json(), "ornament": self.orn.norm().json() }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "bh-kind", tx.t("bh.kind"), &mut self.kind, &KINDS, "bh.kind.");
        hint(ui, tx.t(&format!("bh.kdesc.{}", self.kind)));
        let nest = self.kind == "nest";
        let o = if nest { &mut self.nest } else { &mut self.orn };
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("bh.w"), &mut o.w, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("bh.d"), &mut o.d, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("bh.h"), &mut o.h, 0.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("bh.pitch"), &mut o.pitch, 20.0, 60.0, 1.0, "°");
        num(ui, tx.t("bh.overhang"), &mut o.overhang, 0.0, 200.0, 1.0, "mm");
        super::form::card(ui, c.tx, "roof");
        pick(ui, tx, "bh-edge", tx.t("bh.edge"), &mut o.roof_edge, &ROOF_EDGES, "bh.edge.");
        num(ui, tx.t("bh.edgeCount"), &mut o.edge_count, 0.0, 200.0, 1.0, "");
        check(ui, tx.t("bh.roofTabs"), &mut o.roof_tabs);
        super::form::card(ui, c.tx, "holes");
        if nest {
            // Einflugloch: feste Größen (Vogelart)
            let mut sz = js_num(o.hole);
            let sizes: Vec<String> = HOLE_SIZES.iter().map(|s| js_num(*s)).collect();
            let list: Vec<&str> = sizes.iter().map(|s| s.as_str()).collect();
            pick(ui, tx, "bh-hole", tx.t("bh.hole"), &mut sz, &list, "bh.hole.");
            o.hole = sz.parse().unwrap_or(o.hole);
        } else {
            pick(ui, tx, "bh-ent", tx.t("bh.entrance"), &mut o.entrance, &ENTRANCES, "bh.entrance.");
            num(ui, tx.t("bh.holeD"), &mut o.hole, 3.0, 500.0, 0.5, "mm");
            pick(ui, tx, "bh-hanger", tx.t("bh.hanger"), &mut o.hanger, &HANGERS, "bh.hanger.");
            pick(ui, tx, "bh-base", tx.t("bh.base"), &mut o.base, &BASES, "bh.base.");
            num(ui, tx.t("bh.baseMargin"), &mut o.base_margin, 0.0, 100.0, 0.5, "mm");
        }
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, 50.0, 0.1, "mm");
        num(ui, tx.t("box.finger"), &mut o.finger, 1.0, 5000.0, 0.5, "mm");
        num(ui, tx.t("box.kerf"), &mut o.kerf, 0.0, 2.0, 0.01, "mm");
        super::form::card(ui, c.tx, "options");
        if nest {
            check(ui, tx.t("bh.door"), &mut o.door);
        } else {
            check(ui, tx.t("bh.frame"), &mut o.frame);
        }
        check(ui, tx.t("bh.perch"), &mut o.perch);
        if nest {
            check(ui, tx.t("bh.drain"), &mut o.drain);
            check(ui, tx.t("bh.vent"), &mut o.vent);
            check(ui, tx.t("bh.hang"), &mut o.hang);
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.cur().norm());
        let Some(b) = o.calc() else { return Out::default() };
        let problem = bird_problem(&b);
        if !problem.is_empty() {
            return Out { warn: vec![tx.t(&format!("bh.problem.{problem}"))], ..Default::default() };
        }
        let (Ok(ps), Ok(sz), Ok(floor)) = (birdhouse_panels(&b), birdhouse_size(&b), hole_floor(&b)) else { return Out::default() };
        let n = |k: &str| sz[k].as_f64().unwrap_or(f64::NAN);
        let mut info = tx.tv("bh.info", &[("n", ps.len().to_string()), ("w", to_fixed(n("W"), 0)), ("d", to_fixed(n("D"), 0)), ("h", to_fixed(n("H"), 0))]);
        if !(o.kind == "ornament" && o.entrance == "none") {
            info.push_str(" · ");
            info.push_str(&tx.tv("bh.holeInfo", &[("d", js_num(o.hole)), ("h", js_num(js_round(floor)))]));
        }
        let mut h = tx.t(if o.kind == "ornament" { "bh.hintOrn" } else if o.door { "bh.hintDoor" } else { "bh.hint" });
        if o.roof_tabs {
            h.push(' ');
            h.push_str(&tx.t("bh.hintTabs"));
        }
        Out {
            parts: panel_parts(&ps, &tx.t("bh.title"), c.bed[0]),
            layout: Layout::Keep,
            info: vec![info, h],
            warn: Vec::new(),
            done: tx.tv("bh.done", &[("n", ps.len().to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [500.0, 500.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn nest_and_ornament_build_with_their_own_defaults() {
        let tx = Texts::new("en");
        let mut g = Birdhouse::default();
        let nest = g.build(&ctx(&tx));
        // Nistkasten 120 × 120 × 180, Wand 6: Außentiefe 132, dazu 2 · 20 mm Dachüberstand = 172 mm; 7 Platten
        assert!(nest.ok() && nest.warn.is_empty(), "{:?}", nest.warn);
        let b = defaults("nest").calc().unwrap();
        assert_eq!(nest.parts.len(), birdhouse_panels(&b).unwrap().len());
        assert!(nest.info[0].contains("172") && nest.info[0].starts_with("7 "), "{}", nest.info[0]);
        assert_eq!(nest.parts.len(), 7);
        // der Boden hat Abflusslöcher (Drain an): irgendein Teil hat „inside“-Linien
        assert!(nest.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "inside")));
        g.kind = "ornament".into();
        let orn = g.build(&ctx(&tx));
        assert!(orn.ok() && orn.warn.is_empty(), "{:?}", orn.warn);
        assert_ne!(orn.parts.len(), 0);
        // Maße je Art bleiben getrennt gespeichert
        g.orn.w = 55.0;
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!(s["ornament"]["w"], 55.0);
        assert_eq!(s["nest"]["w"], 120.0);
    }

    #[test]
    fn old_single_nest_store_and_hole_sizes_and_problem_text() {
        let tx = Texts::new("en");
        let mut g = Birdhouse::default();
        g.load(r#"{"w":150,"hole":99}"#);
        assert_eq!((g.kind.as_str(), g.nest.w, g.nest.hole), ("nest", 150.0, 32.0));
        g.nest.w = 1.0;
        g.nest.d = 1.0;
        g.nest.h = 1.0;
        let o = g.build(&ctx(&tx));
        assert!(!o.ok() && o.warn.len() == 1 && o.warn[0] != "bh.problem.", "{:?}", o.warn);
        let mut keys: Vec<String> = ["bh.kind", "bh.w", "bh.d", "bh.h", "bh.pitch", "bh.overhang", "bh.edge", "bh.edgeCount", "bh.roofTabs", "bh.hole", "bh.entrance", "bh.holeD", "bh.hanger",
            "bh.base", "bh.baseMargin", "bh.door", "bh.frame", "bh.perch", "bh.drain", "bh.vent", "bh.hang", "bh.info", "bh.holeInfo", "bh.hint", "bh.hintDoor", "bh.hintOrn",
            "bh.hintTabs", "bh.done"].map(String::from).to_vec();
        for k in KINDS {
            keys.extend([format!("bh.kind.{k}"), format!("bh.kdesc.{k}")]);
        }
        for (list, p) in [(&HANGERS[..], "bh.hanger."), (&ENTRANCES[..], "bh.entrance."), (&BASES[..], "bh.base."), (&ROOF_EDGES[..], "bh.edge.")] {
            keys.extend(list.iter().map(|k| format!("{p}{k}")));
        }
        keys.extend(HOLE_SIZES.iter().map(|s| format!("bh.hole.{}", js_num(*s))));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
