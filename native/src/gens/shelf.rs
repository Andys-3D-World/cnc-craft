//! STECKREGAL (Seitenteile und Böden zum Zusammenstecken) – Felder, Vorgaben und Grenzen wie src-ui/shelf.rs + gens1.rs
//! (shelf_def, shelf_load, shelf_place), Rechnung `shelf()` aus core/src/slotparts.rs. Teile in Reihen wie `layout_parts`.
//! Wandregal, Setzkasten und Eckregal: core/src/shelfkinds.rs.
use super::boxkit::{area_lines, hint};
use super::build3d::{flat, laid, side, view};
use super::platelist::{bed_warnings, count, panels, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out, Part};
use crate::jsmath::to_fixed;
use crate::polyclip::Multi;
use crate::shelfkinds;
use crate::slotparts::{layout_parts, shelf, ShelfOptions};
use eframe::egui;
use serde_json::{json, Value};

const RELIEFS: [&str; 3] = ["dogbone", "tbone", "none"];

const KINDS: [&str; 4] = ["stand", "wall", "grid", "corner"];

pub struct Shelf {
    kind: String,
    /// Maße der drei anderen Bauarten
    k: shelfkinds::Opts,
    o: ShelfOptions,
    /// Fräser-Ø: None = der des Betts (Fräse), sonst 0
    tool: Option<f64>,
}

fn defaults() -> ShelfOptions {
    ShelfOptions { width: 600.0, height: 800.0, depth: 250.0, shelves: 4.0, thickness: 18.0, bottom: 80.0, top: 30.0, overhang: 20.0, clearance: 0.3, tool: 0.0, relief: "dogbone".into(), feet: true }
}

impl Default for Shelf {
    fn default() -> Self {
        Shelf { kind: "stand".into(), k: shelfkinds::preset("wall"), o: defaults(), tool: None }
    }
}

impl Shelf {
    /// Vorgaben und Grenzen wie read() in shelf.rs; das Fenster kennt nur „dogbone“ und „none“
    fn norm(&self, c_tool: f64) -> ShelfOptions {
        let d = defaults();
        let n = |v: f64, def: f64, lo: f64, hi: f64| if v.is_finite() { v.max(lo).min(hi) } else { def };
        let o = &self.o;
        ShelfOptions {
            width: n(o.width, d.width, 100.0, 5000.0),
            height: n(o.height, d.height, 100.0, 5000.0),
            depth: n(o.depth, d.depth, 50.0, 2000.0),
            shelves: n(o.shelves, d.shelves, 2.0, 10.0).round(),
            thickness: n(o.thickness, d.thickness, 3.0, 60.0),
            bottom: n(o.bottom, d.bottom, 10.0, 2000.0),
            top: n(o.top, d.top, 10.0, 2000.0),
            overhang: n(o.overhang, d.overhang, 0.0, 500.0),
            clearance: n(o.clearance, d.clearance, 0.0, 5.0),
            tool: n(self.tool.unwrap_or(c_tool), 0.0, 0.0, 50.0),
            relief: if o.relief == "none" { "none".into() } else { "dogbone".into() },
            feet: o.feet,
        }
    }
    fn made(&self, tool: f64) -> Option<shelfkinds::Made> {
        shelfkinds::build(&shelfkinds::Opts { kind: self.kind.clone(), tool, ..self.k.clone() }).ok()
    }
    /// kleinste Maße der anderen Bauarten: Breite, Höhe, Tiefe
    fn least(&self) -> [f64; 3] {
        let k = &self.k;
        let (e, n) = ((1.5 * k.t).max(6.0), k.rows.max(1) as f64);
        match self.kind.as_str() {
            "grid" => [2.0 * e + k.t + k.cols.max(1) as f64 * (3.0 * k.t.max(5.0) + k.t), 2.0 * e + k.t + n * (3.0 * k.t.max(5.0) + k.t), 6.0 * k.t],
            "corner" => [12.0 * k.t.max(5.0), 2.0 * e + k.t + (n - 1.0).max(1.0) * (4.0 * k.t + 20.0), 0.0],
            _ => {
                let lip = if k.lip > 0.0 { k.lip.max(2.0 * k.t) } else { 0.0 };
                // die Leiste an der Wand braucht über dem obersten Boden Platz
                [150.0, 2.0 * e + 14.0 * k.t + n * (lip + 4.0 * k.t + 15.0), if lip > 0.0 { e } else { 0.0 } + 7.0 * k.t]
            }
        }
    }
    fn tool_of(c: &Ctx) -> f64 {
        if c.mode == "mill" { c.tool_d.filter(|d| *d > 0.0).unwrap_or(0.0) } else { 0.0 }
    }
}

impl Generator for Shelf {
    fn look(&self, c: &Ctx, out: &Out) -> super::look::Look {
        // wie shelf.rs der App: Seiten dunkler als Böden
        use super::look::*;
        let side = c.tx.t("shelf.side");
        Look::wood().with_parts(by_label(out, |l| Paint::wood().fill(if l == side { WOOD_DARK } else { WOOD }, WOOD_EDGE)))
    }
    fn key(&self) -> &'static str {
        "shelf"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_shelf"
    }
    fn title_key(&self) -> &'static str {
        "shelf.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("shelf.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Shelf::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.kind = "stand".into();
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.k = shelfkinds::preset(&self.kind);
        let k = &mut self.k;
        for (n, v, lo, hi) in [("kw", &mut k.w, 60.0, 2500.0), ("kh", &mut k.h, 50.0, 2500.0), ("kd", &mut k.d, 20.0, 600.0), ("lip", &mut k.lip, 0.0, 200.0), ("screw", &mut k.screw, 0.0, 10.0), ("kt", &mut k.t, 2.0, 30.0), ("play", &mut k.play, 0.0, 1.0)] {
            take_num(&s, n, v, lo, hi);
        }
        take_count(&s, "rows", &mut k.rows, 1, 12);
        take_count(&s, "cols", &mut k.cols, 1, 16);
        let o = &mut self.o;
        // take_nums der App: endlich und ≥ 0
        for (k, v) in [("width", &mut o.width), ("height", &mut o.height), ("depth", &mut o.depth), ("shelves", &mut o.shelves), ("thickness", &mut o.thickness), ("bottom", &mut o.bottom),
            ("top", &mut o.top), ("overhang", &mut o.overhang), ("clearance", &mut o.clearance)] {
            take_num(&s, k, v, 0.0, f64::MAX);
        }
        take_enum(&s, "relief", &mut o.relief, &RELIEFS);
        take_bool(&s, "feet", &mut o.feet);
    }
    fn save(&self) -> String {
        let (o, k) = (self.norm(0.0), &self.k);
        json!({
            "kind": self.kind, "kw": k.w, "kh": k.h, "kd": k.d, "rows": k.rows, "cols": k.cols, "lip": k.lip, "screw": k.screw, "kt": k.t, "play": k.play,
            "width": o.width, "height": o.height, "depth": o.depth, "shelves": o.shelves, "thickness": o.thickness, "bottom": o.bottom, "top": o.top,
            "overhang": o.overhang, "clearance": o.clearance, "tool": self.tool, "relief": o.relief, "feet": o.feet,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "sh-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "shelf.kind.");
        if self.kind != old && self.kind != "stand" {
            self.k = shelfkinds::preset(&self.kind);
        }
        hint(ui, tx.t(&format!("shelf.{}Hint", self.kind)));
        if self.kind != "stand" {
            let (k, kind) = (&mut self.k, self.kind.as_str());
            super::form::card(ui, tx, "size");
            num(ui, tx.t(if kind == "corner" { "shelf.radius" } else { "part.width" }), &mut k.w, 60.0, 2500.0, 5.0, "mm");
            num(ui, tx.t("shelf.height"), &mut k.h, 50.0, 2500.0, 5.0, "mm");
            if kind != "corner" {
                num(ui, tx.t("shelf.depth"), &mut k.d, 20.0, 600.0, 5.0, "mm");
            }
            super::form::card(ui, tx, "layout");
            if kind == "grid" {
                count(ui, tx.t("shelf.cols"), &mut k.cols, 1, 16);
            }
            count(ui, tx.t(if kind == "grid" { "shelf.rows" } else { "shelf.shelves" }), &mut k.rows, 1, 12);
            if kind == "wall" {
                num(ui, tx.t("shelf.lip"), &mut k.lip, 0.0, 200.0, 1.0, "mm");
            }
            if kind != "grid" {
                super::form::card(ui, tx, "mount");
                num(ui, tx.t("crk.screw"), &mut k.screw, 0.0, 10.0, 0.5, "mm");
                hint(ui, tx.t("shelf.loadHint"));
            }
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), &mut k.t, 2.0, 30.0, 0.1, "mm");
            num(ui, tx.t("ds.play"), &mut k.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
            return;
        }
        let mut tool = self.tool.unwrap_or(Self::tool_of(c));
        let o = &mut self.o;
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("shelf.width"), &mut o.width, 100.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("shelf.height"), &mut o.height, 100.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("shelf.depth"), &mut o.depth, 50.0, 2000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "layout");
        num(ui, tx.t("shelf.shelves"), &mut o.shelves, 2.0, 10.0, 1.0, "");
        num(ui, tx.t("shelf.bottom"), &mut o.bottom, 10.0, 2000.0, 1.0, "mm");
        num(ui, tx.t("shelf.top"), &mut o.top, 10.0, 2000.0, 1.0, "mm");
        num(ui, tx.t("shelf.overhang"), &mut o.overhang, 0.0, 500.0, 1.0, "mm");
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("shelf.thickness"), &mut o.thickness, 3.0, 60.0, 0.5, "mm");
        num(ui, tx.t("shelf.clearance"), &mut o.clearance, 0.0, 5.0, 0.05, "mm");
        if num(ui, tx.t("joint.tool"), &mut tool, 0.0, 50.0, 0.1, "mm") {
            self.tool = Some(tool);
        }
        if self.o.relief == "tbone" {
            self.o.relief = "dogbone".into();
        }
        pick(ui, tx, "sh-rel", tx.t("joint.relief"), &mut self.o.relief, &["dogbone", "none"], "joint.relief.");
        check(ui, tx.t("shelf.feet"), &mut self.o.feet);
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: if self.kind == "corner" { -0.6 } else { 0.6 }, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        if self.kind != "stand" {
            return Some((view(&self.made(0.0).unwrap_or_default().pieces), self.k.t));
        }
        // ohne die Ecken für den Fräser
        let o = ShelfOptions { tool: 0.0, ..self.norm(0.0) };
        let Ok(r) = shelf(&o) else { return Some((json!([]), o.thickness)) };
        let nums = |k: &str| -> Vec<f64> { r[k].as_array().into_iter().flatten().filter_map(|v| v.as_f64()).collect() };
        let (xs, zs, t) = (nums("slotX"), nums("levels"), o.thickness);
        let (mut out, mut sides, mut boards) = (vec![], xs.iter(), zs.iter());
        for p in r["parts"].as_array().into_iter().flatten() {
            let area: Multi = serde_json::from_value(p["area"].clone()).unwrap_or_default();
            if p["kind"] == "side" {
                let name = if out.is_empty() { "left" } else { "right" };
                let x = sides.next().copied().unwrap_or(0.0);
                out.extend(panels(name, &area, &side([x - t / 2.0, 0.0, 0.0]), None, &[]));
            } else {
                let z = boards.next().copied().unwrap_or(0.0);
                out.extend(panels("shelf", &area, &flat([0.0, 0.0, z - t / 2.0]), None, &[]));
            }
        }
        Some((Value::Array(out), t))
    }
    fn build(&self, c: &Ctx) -> Out {
        if self.kind != "stand" {
            let (tx, k, tool, f) = (c.tx, &self.k, Self::tool_of(c), |v: f64| to_fixed(v, 0));
            let Some(m) = self.made(tool) else {
                let l = self.least();
                return Out { warn: vec![if l[2] > 0.0 { tx.tv("shelf.warnSmall", &[("w", f(l[0].ceil())), ("h", f(l[1].ceil())), ("d", f(l[2].ceil()))]) } else { tx.tv("shelf.warnSmallCorner", &[("w", f(l[0].ceil())), ("h", f(l[1].ceil()))]) }], ..Out::default() };
            };
            let mut warn = vec![];
            if tool > k.t + k.play + 1e-6 {
                warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(k.t + k.play, 2))]));
            }
            let l = laid(tx, &m.pieces, c.bed);
            warn.extend(bed_warnings(tx, &l));
            let n = l.parts.len().to_string();
            let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
            if self.kind == "grid" {
                info.push(tx.tv("shelf.cells", &[("n", (k.cols * k.rows).to_string()), ("w", f(m.free[1])), ("h", f(m.free[0]))]));
            } else if k.rows > 1 {
                info.push(tx.tv("shelf.free", &[("h", f(m.free[0]))]));
            }
            info.push(tx.t(&format!("shelf.build.{}", self.kind)));
            return Out { layout: Layout::Keep, info, warn, done: tx.tv("shelf.done", &[("n", n)]), parts: l.parts };
        }
        let (tx, o) = (c.tx, self.norm(Self::tool_of(c)));
        let Ok(r) = shelf(&o) else { return Out::default() };
        let list = r["parts"].as_array().cloned().unwrap_or_default();
        let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let sizes: Vec<(f64, f64)> = list.iter().map(|p| (f(&p["w"]), f(&p["h"]))).collect();
        let (at, lw, lh) = layout_parts(&sizes, c.bed[0], 6.0);
        let parts: Vec<Part> = list
            .iter()
            .zip(&at)
            .map(|(p, d)| {
                let area: Multi = serde_json::from_value(p["area"].clone()).unwrap_or_default();
                Part { lines: area_lines(&area, *d), label: tx.t(if p["kind"] == "side" { "shelf.side" } else { "shelf.board" }) }
            })
            .collect();
        let mut warn: Vec<String> = r["warnings"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(|k| tx.t(k))).collect();
        if lw > c.bed[0] + 1e-6 || lh > c.bed[1] + 1e-6 {
            warn.push(tx.tv("shelf.warnBed", &[("w", to_fixed(c.bed[0], 0)), ("h", to_fixed(c.bed[1], 0))]));
        }
        Out {
            layout: Layout::Keep,
            info: vec![
                tx.tv("shelf.info", &[("n", list.len().to_string()), ("s", to_fixed(f(&r["spacing"]) - o.thickness, 1)), ("w", to_fixed(lw, 0)), ("h", to_fixed(lh, 0))]),
                tx.t("shelf.how"),
            ],
            warn,
            done: tx.tv("shelf.done", &[("n", list.len().to_string())]),
            parts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    /// Höhen und Lagen von Hand: Böden bei 30, 260, 490, 720 mm, Seiten 60 mm vom Rand (Überstand)
    #[test]
    fn shelf_stands_assembled() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2000.0, 2000.0], mode: "mill", tool_d: Some(6.0) };
        let g = Shelf::default();
        let (v, t) = g.panels3d(&c).unwrap();
        let v = v.as_array().unwrap();
        assert_eq!(v.len(), g.build(&c).parts.len());
        let o = |i: usize, k: usize| v[i]["at"]["o"][k].as_f64().unwrap();
        assert!((o(0, 0) - g.o.overhang).abs() < 1e-9 && (o(1, 0) - (g.o.width - g.o.overhang - t)).abs() < 1e-9);
        assert!((o(2, 2) - (g.o.bottom - t / 2.0)).abs() < 1e-9 && (o(5, 2) - (g.o.height - g.o.top - t / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn every_template_can_be_cut() {
        let tx = Texts::new("de");
        for (kind, n) in [("wall", 2 + 3 + 2 + 3), ("grid", 4 + 5), ("corner", 2 + 3)] {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                let mut g = Shelf::default();
                g.load(&format!(r#"{{"kind":"{kind}"}}"#));
                super::super::build3d::check_kit(kind, &g.made(tool.unwrap_or(0.0)).unwrap().pieces, g.k.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty() && o.parts.len() == n, "{kind} {mode}: {} {:?}", o.parts.len(), o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), n, "{kind}");
                let mut h = Shelf::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
                // die genannten kleinsten Maße gehen wirklich
                for (t, rows, cols) in [(6.0, 3, 4), (3.0, 1, 1), (12.0, 5, 2)] {
                    g.k = shelfkinds::Opts { t, rows, cols, w: 20.0, h: 20.0, d: 8.0, ..shelfkinds::preset(kind) };
                    assert!(g.made(0.0).is_none(), "{kind} {t}");
                    let l = g.least().map(f64::ceil);
                    (g.k.w, g.k.h, g.k.d) = (l[0], l[1], l[2]);
                    assert!(g.made(0.0).is_some(), "{kind} {t} {rows}: {l:?}");
                }
            }
        }
        // ein gespeichertes Regal von früher bleibt das Standregal
        let mut g = Shelf::default();
        g.load(r#"{"width":500,"shelves":3}"#);
        assert_eq!((g.kind.as_str(), g.o.width), ("stand", 500.0));
    }
    #[test]
    fn default_shelf_has_two_sides_and_four_boards() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2000.0, 2000.0], mode: "laser", tool_d: None };
        let g = Shelf::default();
        let o = g.build(&c);
        assert_eq!(o.parts.len(), 6);
        // 2 Seiten (kind side) vor den 4 Böden
        assert_eq!(o.parts.iter().filter(|p| p.label == tx.t("shelf.side")).count(), 2);
        // Fachabstand = (800 − 30 − 80) / 3 = 230, minus Brett 18 = 212 mm
        assert!(o.info[0].contains("212.0"), "{}", o.info[0]);
        // jedes Teil hat einen Umriss und (Steckschlitze) Aussparungen im Rand, kein Fehler
        assert!(o.parts.iter().all(|p| p.lines[0].mode == "outside"));
        assert!(o.warn.is_empty(), "{:?}", o.warn);
        // zu schmales Bett: Warnung
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        assert!(!g.build(&small).warn.is_empty());
    }

    #[test]
    fn router_tool_adds_dogbones_and_limits_apply() {
        let tx = Texts::new("en");
        let mill = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "mill", tool_d: Some(6.0) };
        let laser = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: Some(6.0) };
        let g = Shelf::default();
        let pts = |o: &Out| o.parts[0].lines.iter().map(|l| l.pts.len()).sum::<usize>();
        assert!(pts(&g.build(&mill)) > pts(&g.build(&laser)));
        let mut g = Shelf::default();
        g.load(r#"{"shelves":99,"relief":"tbone","feet":false}"#);
        assert_eq!(g.o.shelves, 99.0);
        assert_eq!(g.norm(0.0).shelves, 10.0);
        assert_eq!(g.norm(0.0).relief, "dogbone");
        let keys: Vec<String> = ["shelf.width", "shelf.height", "shelf.depth", "shelf.shelves", "shelf.thickness", "shelf.bottom", "shelf.top", "shelf.overhang", "shelf.clearance",
            "joint.tool", "joint.relief", "joint.relief.dogbone", "joint.relief.none", "shelf.feet", "shelf.info", "shelf.how", "shelf.warnBed", "shelf.done", "shelf.side", "shelf.board",
            "shelf.warnFeet", "shelf.warnSpacing", "shelf.warnEdge", "shelf.warnOverhang", "shelf.warnTool", "shelf.warnNoRelief"].map(String::from).to_vec();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
