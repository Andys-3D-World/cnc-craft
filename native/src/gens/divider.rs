//! FÄCHER-EINSATZ (Teiler für Kisten und Schubladen) – Felder, Vorgaben und Grenzen wie src-ui/dv.rs + gens2.rs (div_def, div_load,
//! div_insert), Rechnung `divider()` aus core/src/slotparts.rs. Teile in Reihen wie `layout_parts` (Abstand: der Fräser muss
//! durchpassen). „Maße der letzten Box“: Innenmaße und Material aus den gespeicherten Werten des Kisten-Generators.
//! Rauten: schräge Stege für Flaschen und Socken, Rechnung aus core/src/diagdivider.rs.
use super::boxkit::{area_lines, msg};
use super::build3d::{flat, front, side};
use super::platelist::panels;
use super::{num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out, Part};
use crate::diagdivider::diagonal;
use crate::jsmath::{js_num, to_fixed};
use crate::polyclip::Multi;
use crate::slotparts::{divider, from_box, layout_parts, DividerOptions};
use eframe::egui;
use serde_json::{json, Value};

const OUTERS: [&str; 3] = ["none", "frame", "tray"];
const WAYS: [&str; 2] = ["grid", "diag"];
const RELIEFS: [&str; 3] = ["dogbone", "tbone", "none"];
const BY: [&str; 2] = ["laser", "mill"];
const SIZE_MODES: [&str; 2] = ["in", "out"];

pub struct Divider {
    o: DividerOptions,
    /// gerades Gitter oder Rauten
    way: String,
    /// Schneiden mit: None = wie das Bett (Fräse oder Laser)
    by: Option<String>,
    /// Fräser-Ø: None = der des Betts, sonst 6
    tool: Option<f64>,
    /// Innenmaße der zuletzt erstellten Box (from_box), wenn sie zu einem Einsatz passt
    from: Option<Value>,
}

fn defaults() -> DividerOptions {
    DividerOptions {
        width: 200.0,
        depth: 150.0,
        height: 50.0,
        outside: false,
        wall: 3.0,
        thickness: 3.0,
        cols: 4.0,
        rows: 3.0,
        col_sizes: String::new(),
        row_sizes: String::new(),
        clearance: 0.2,
        gap: 0.5,
        kerf: 0.1,
        tool: 0.0,
        relief: "dogbone".into(),
        divider_height: 0.0,
        outer: "none".into(),
    }
}

impl Default for Divider {
    fn default() -> Self {
        Divider { o: defaults(), way: "grid".into(), by: None, tool: None, from: None }
    }
}

impl Divider {
    fn milling(&self, c: &Ctx) -> bool {
        self.by.as_deref().map(|b| b == "mill").unwrap_or(c.mode == "mill")
    }
    fn tool_d(&self, c: &Ctx) -> f64 {
        self.tool.unwrap_or_else(|| c.tool_d.filter(|d| *d > 0.0).unwrap_or(6.0))
    }
    /// Grenzen und Vorgaben wie read() in dv.rs
    fn norm(&self, c: &Ctx) -> DividerOptions {
        let n = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.max(lo).min(hi) } else { 0.0f64.max(lo) };
        let o = &self.o;
        let milling = self.milling(c);
        DividerOptions {
            width: n(o.width, 0.0, 5000.0),
            depth: n(o.depth, 0.0, 5000.0),
            height: n(o.height, 0.0, 2000.0),
            outside: o.outside,
            wall: n(o.wall, 0.0, 200.0),
            thickness: n(o.thickness, 0.0, 100.0),
            cols: n(o.cols, 1.0, 100.0).round(),
            rows: n(o.rows, 1.0, 100.0).round(),
            col_sizes: o.col_sizes.clone(),
            row_sizes: o.row_sizes.clone(),
            clearance: n(o.clearance, 0.0, 5.0),
            gap: n(o.gap, 0.0, 20.0),
            kerf: if milling { 0.0 } else { n(o.kerf, 0.0, 5.0) },
            tool: if milling { n(self.tool_d(c), 0.0, 50.0) } else { 0.0 },
            relief: o.relief.clone(),
            divider_height: n(o.divider_height, 0.0, 2000.0),
            // Rauten gibt es nur als Einsatz: ihre Stege enden schräg an der Wand
            outer: if self.diag() { "none".into() } else { o.outer.clone() },
        }
    }
    fn diag(&self) -> bool {
        self.way == "diag"
    }
    fn calc(&self, o: &DividerOptions) -> Result<Value, String> {
        if self.diag() { diagonal(o) } else { divider(o) }
    }
}

/// Maße übernehmen wie from_box() im Fenster: auf 2 Stellen gerundet, als Innenmaße
fn take_box(o: &mut DividerOptions, b: &Value) {
    let f = |k: &str| to_fixed(b[k].as_f64().unwrap_or(0.0), 2).parse::<f64>().unwrap_or(0.0);
    (o.width, o.depth, o.height, o.thickness, o.outside) = (f("width"), f("depth"), f("height"), f("thickness"), false);
}

impl Generator for Divider {
    fn look(&self, c: &Ctx, out: &Out) -> super::look::Look {
        // wie dv.rs der App: Längs-, Quer- und Bodenteile in eigenen Holztönen
        use super::look::*;
        let k = |s: &str| c.tx.t(&format!("div.part.{s}"));
        let (long, cross, base, left) = (k("long"), k("cross"), k("base"), k("diagLeft"));
        Look::wood().with_parts(by_label(out, |l| {
            let f = if l == long || l == k("diagRight") { WOOD } else if l == cross || l == left { WOOD_DARK } else if l == base { egui::Color32::from_rgb(0x7d, 0x6a, 0x4e) } else { egui::Color32::from_rgb(0xb5, 0x80, 0x3f) };
            Paint::wood().fill(f, WOOD_EDGE)
        }))
    }
    fn key(&self) -> &'static str {
        "divider"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_divider"
    }
    fn title_key(&self) -> &'static str {
        "div.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("div.desc")
    }
    fn place_key(&self) -> &'static str {
        "div.place"
    }
    fn reset(&mut self) {
        *self = Divider { from: self.from.take(), ..Divider::default() };
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        for (k, v) in [("width", &mut o.width), ("depth", &mut o.depth), ("height", &mut o.height), ("wall", &mut o.wall), ("thickness", &mut o.thickness), ("cols", &mut o.cols),
            ("rows", &mut o.rows), ("clearance", &mut o.clearance), ("gap", &mut o.gap), ("kerf", &mut o.kerf), ("dividerHeight", &mut o.divider_height)] {
            take_num(&s, k, v, 0.0, f64::MAX);
        }
        take_bool(&s, "outside", &mut o.outside);
        take_text(&s, "colSizes", &mut o.col_sizes, 200);
        take_text(&s, "rowSizes", &mut o.row_sizes, 200);
        take_enum(&s, "relief", &mut o.relief, &RELIEFS);
        take_enum(&s, "outer", &mut o.outer, &OUTERS);
        take_enum(&s, "way", &mut self.way, &WAYS);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "width": o.width, "depth": o.depth, "height": o.height, "outside": o.outside, "wall": o.wall, "thickness": o.thickness, "cols": o.cols, "rows": o.rows,
            "colSizes": o.col_sizes, "rowSizes": o.row_sizes, "clearance": o.clearance, "gap": o.gap, "kerf": o.kerf, "tool": self.tool,
            "relief": o.relief, "dividerHeight": o.divider_height, "outer": o.outer, "way": self.way, "by": self.by,
        })
        .to_string()
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.from = a.last_box.as_ref().and_then(from_box);
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let mut by = if self.milling(c) { "mill" } else { "laser" }.to_string();
        let mut tool = self.tool_d(c);
        super::form::card(ui, tx, "template");
        pick(ui, tx, "dv-way", tx.t("div.way"), &mut self.way, &WAYS, "div.way.");
        let diag = self.diag();
        let o = &mut self.o;
        let mut size = if o.outside { "out" } else { "in" }.to_string();
        let tr = |k: &str| tx.t(if k == "out" { "div.outside" } else { "div.inside" });
        super::form::card(ui, c.tx, "size");
        ui.label(tx.t("div.sizeMode"));
        crate::controls::combo("dv-size").selected_text(tr(&size)).width(super::form::COL).show_ui(ui, |ui| {
            for k in SIZE_MODES {
                ui.selectable_value(&mut size, k.to_string(), tr(k));
            }
        });
        ui.end_row();
        o.outside = size == "out";
        num(ui, tx.t("div.width"), &mut o.width, 1.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("div.depth"), &mut o.depth, 1.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("div.height"), &mut o.height, 1.0, 2000.0, 1.0, "mm");
        if o.outside && (diag || o.outer == "none") {
            num(ui, tx.t("div.wall"), &mut o.wall, 0.0, 200.0, 0.5, "mm");
        }
        ui.label("");
        let b = ui.add_enabled(self.from.is_some(), egui::Button::new(tx.t("div.fromBox")));
        let tip = tx.t(if self.from.is_some() { "div.fromBoxTip" } else { "div.fromBoxNone" });
        if b.on_hover_text(&tip).on_disabled_hover_text(tip).clicked() {
            if let Some(v) = &self.from {
                take_box(o, v);
            }
        }
        ui.end_row();
        num(ui, tx.t("div.thickness"), &mut o.thickness, 0.5, 100.0, 0.1, "mm");
        super::form::card(ui, c.tx, "layout");
        if diag {
            num(ui, tx.t("div.diagCols"), &mut o.cols, 1.0, 100.0, 1.0, "");
        } else {
            // Spaltenbreiten angegeben: die Zahl der Spalten ergibt sich daraus (in der App ist das Feld dann gesperrt)
            if o.col_sizes.trim().is_empty() {
                num(ui, tx.t("div.cols"), &mut o.cols, 1.0, 100.0, 1.0, "");
            }
            super::text(ui, tx.t("div.colSizes"), &mut o.col_sizes, 200);
            if o.row_sizes.trim().is_empty() {
                num(ui, tx.t("div.rows"), &mut o.rows, 1.0, 100.0, 1.0, "");
            }
            super::text(ui, tx.t("div.rowSizes"), &mut o.row_sizes, 200);
        }
        num(ui, tx.t("div.dividerHeight"), &mut o.divider_height, 0.0, 2000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "fit");
        if !diag {
            pick(ui, tx, "dv-outer", tx.t("div.outer"), &mut o.outer, &OUTERS, "div.outer.");
        }
        num(ui, tx.t("div.clearance"), &mut o.clearance, 0.0, 5.0, 0.05, "mm");
        if diag || o.outer == "none" {
            num(ui, tx.t("div.gap"), &mut o.gap, 0.0, 20.0, 0.1, "mm");
        }
        pick(ui, tx, "dv-by", tx.t("div.cutBy"), &mut by, &BY, "div.cutBy.");
        if by == "mill" {
            if num(ui, tx.t("div.tool"), &mut tool, 0.1, 50.0, 0.1, "mm") {
                self.tool = Some(tool);
            }
            pick(ui, tx, "dv-rel", tx.t("joint.relief"), &mut self.o.relief, &RELIEFS, "joint.relief.");
        } else {
            num(ui, tx.t("div.kerf"), &mut self.o.kerf, 0.0, 5.0, 0.01, "mm");
        }
        self.by = Some(by);
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.7, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        // Fertigmaß: ohne Schnittspalt und ohne Ecken für den Fräser
        let o = DividerOptions { kerf: 0.0, tool: 0.0, ..self.norm(c) };
        let t = o.thickness;
        let r = self.calc(&o).unwrap_or_default();
        let list = r["parts"].as_array().cloned().unwrap_or_default();
        let slots = |kind: &str| -> Vec<f64> {
            list.iter().find(|p| p["kind"] == kind).and_then(|p| p["slots"].as_array()).into_iter().flatten().filter_map(|v| v.as_f64()).collect()
        };
        // Lage der Querteile = Schlitze der Längsteile und umgekehrt; mit Rahmen sind die äußeren beiden die Wände
        let framed = o.outer != "none";
        let base = if o.outer == "tray" { t } else { 0.0 };
        let (xs, ys) = if framed {
            (slots("wallLong"), slots("wallCross"))
        } else {
            let line = |k: &str| -> Vec<f64> { r[k].as_array().into_iter().flatten().filter_map(|v| v.as_f64()).map(|v| v - o.gap).collect() };
            (line("xLines"), line("yLines"))
        };
        let split = |v: &[f64]| -> (Vec<f64>, Vec<f64>) {
            if framed && v.len() > 1 { (vec![v[0], v[v.len() - 1]], v[1..v.len() - 1].to_vec()) } else { (vec![], v.to_vec()) }
        };
        let ((wx, ix), (wy, iy)) = (split(&xs), split(&ys));
        let mut used = std::collections::HashMap::new();
        let mut out = vec![];
        for p in &list {
            let kind = p["kind"].as_str().unwrap_or("");
            let n: &mut usize = used.entry(kind.to_string()).or_default();
            let at = |v: &[f64]| v.get(*n).copied().unwrap_or(0.0);
            let (name, place) = match kind {
                "wallLong" => (["front", "back"][(*n).min(1)], front([0.0, at(&wy) + t / 2.0, base])),
                "wallCross" => (["left", "right"][(*n).min(1)], side([at(&wx) - t / 2.0, 0.0, base])),
                "long" => ("divY", front([0.0, at(&iy) + t / 2.0, base])),
                "cross" => ("divX", side([at(&ix) - t / 2.0, 0.0, base])),
                // schräg: `at` ist der Anfang der Mittellinie, die Dicke geht nach rechts daneben
                "diagRight" | "diagLeft" => {
                    let f = |k: &str, i: usize| p[k][i].as_f64().unwrap_or(0.0);
                    let u = [f("dir", 0), f("dir", 1)];
                    (if kind == "diagRight" { "divR" } else { "divL" }, json!({ "o": [f("at", 0) - u[1] * t / 2.0, f("at", 1) + u[0] * t / 2.0, 0.0], "u": [u[0], u[1], 0.0], "v": [0, 0, 1], "n": [u[1], -u[0], 0.0] }))
                }
                _ => ("bottom", flat([0.0; 3])),
            };
            *n += 1;
            let area: Multi = serde_json::from_value(p["area"].clone()).unwrap_or_default();
            out.extend(panels(name, &area, &place, None, &[]));
        }
        Some((Value::Array(out), t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.norm(c));
        let Ok(r) = self.calc(&o) else { return Out::default() };
        let errors: Vec<Value> = r["errors"].as_array().cloned().unwrap_or_default();
        if !errors.is_empty() {
            return Out { warn: errors.iter().map(|e| msg(tx, e)).collect(), ..Default::default() };
        }
        let f = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let list = r["parts"].as_array().cloned().unwrap_or_default();
        // Abstand der Teile: der Fräser muss zwischen ihnen durchpassen (gapFor)
        let gap = (2.0 * o.tool + 1.0).max(6.0);
        let sizes: Vec<(f64, f64)> = list.iter().map(|p| (f(&p["w"]), f(&p["h"]))).collect();
        let (at, lw, lh) = layout_parts(&sizes, c.bed[0], gap);
        let parts: Vec<Part> = list
            .iter()
            .zip(&at)
            .map(|(p, d)| {
                let area: Multi = serde_json::from_value(p["area"].clone()).unwrap_or_default();
                Part { lines: area_lines(&area, *d), label: tx.t(&format!("div.part.{}", p["kind"].as_str().unwrap_or(""))) }
            })
            .collect();
        let nums = |k: &str| -> Vec<f64> { r[k].as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default() };
        let (cols, rows) = (nums("colSizes"), nums("rowSizes"));
        let uniform = o.col_sizes.trim().is_empty() && o.row_sizes.trim().is_empty();
        let fx = |v: f64, d: usize| crate::jsmath::to_fixed(v, d).parse::<f64>().map(js_num).unwrap_or_default();
        let cells = if self.diag() {
            tx.tv("div.infoDiag", &[("w", fx(f(&r["cell"]), 1))])
        } else if uniform {
            tx.tv("div.infoCell", &[("w", fx(cols.first().copied().unwrap_or(f64::NAN), 1)), ("d", fx(rows.first().copied().unwrap_or(f64::NAN), 1))])
        } else {
            tx.tv("div.infoCells", &[("n", js_num((cols.len() * rows.len()) as f64))])
        };
        let head = tx.tv("div.info", &[("n", js_num(list.len() as f64)), ("h", fx(f(&r["partH"]), 1)), ("s", fx(f(&r["slotDepth"]), 1)), ("w", fx(lw, 0)), ("d", fx(lh, 0))]);
        let mut warn: Vec<String> = r["warnings"].as_array().into_iter().flatten().map(|m| msg(tx, m)).collect();
        if lw > c.bed[0] + 1e-6 || lh > c.bed[1] + 1e-6 {
            warn.push(tx.tv("div.warnBed", &[("w", to_fixed(c.bed[0], 0)), ("h", to_fixed(c.bed[1], 0))]));
        }
        Out { layout: Layout::Keep, info: vec![format!("{head} · {cells}"), tx.t("div.how")], warn, done: tx.tv("div.done", &[("n", list.len().to_string())]), parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn default_divider_has_long_and_cross_parts() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        let g = Divider::default();
        let o = g.build(&c);
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        // 4 Spalten × 3 Reihen: 2 Teiler der einen und 3 der anderen Richtung = 5 Teile
        assert_eq!(o.parts.len(), 5, "{:?}", o.parts.iter().map(|p| &p.label).collect::<Vec<_>>());
        // Fach: (200 − 3 · 3 mm Wand) / 4 = 47.75 breit, (150 − 2 · 3) / 3 = 48 tief
        assert!(o.info[0].contains("47.8") || o.info[0].contains("47.75"), "{}", o.info[0]);
        assert!(o.info[0].contains("48"), "{}", o.info[0]);
    }

    /// Teile stecken ineinander: jedes Querteil steht dort, wo die Längsteile ihren Schlitz haben (und umgekehrt)
    #[test]
    fn divider_stands_assembled() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        for outer in OUTERS {
            let mut g = Divider::default();
            g.o.outer = outer.into();
            g.o.col_sizes = "30; *; 60".into();
            let (v, t) = g.panels3d(&c).unwrap();
            let v = v.as_array().unwrap();
            assert_eq!(v.len(), g.build(&c).parts.len(), "{outer}");
            let of = |name: &str, k: usize| -> Vec<f64> { v.iter().filter(|p| p["name"] == name).map(|p| p["at"]["o"][k].as_f64().unwrap()).collect() };
            // innen 200 × 150: Wände 3 mm dick hinter 30 mm und vor den letzten 60 mm
            let edge = if outer == "none" { -g.o.gap } else { t };
            assert_eq!(of("divX", 0), vec![30.0 + edge, 200.0 - 60.0 - t + edge], "{outer}");
            let y: Vec<f64> = of("divY", 1).iter().map(|y| y - t - edge).collect();
            assert!((y[0] - 48.0).abs() < 1e-9 && (y[1] - 99.0).abs() < 1e-9, "{outer} {y:?}");
            if outer != "none" {
                assert_eq!((of("left", 0), of("right", 0)), (vec![0.0], vec![200.0 + t]));
                assert_eq!((of("front", 1), of("back", 1)), (vec![t], vec![150.0 + 2.0 * t]));
            }
            assert_eq!(of("bottom", 2).len(), usize::from(outer == "tray"));
        }
    }

    /// Rauten: die Stege stehen schräg, bleiben in der Kiste und berühren sich im Modell nur in den Schlitzen
    #[test]
    fn diamonds_stand_in_the_box() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        let mut g = Divider::default();
        // der gespeicherte Rahmen zählt hier nicht
        g.load(r#"{"way":"diag","width":300,"depth":240,"height":70,"cols":3,"outer":"tray"}"#);
        let o = g.build(&c);
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert!(o.info[0].contains("67.7"), "{}", o.info[0]);
        let (v, t) = g.panels3d(&c).unwrap();
        let v = v.as_array().unwrap();
        assert_eq!(v.len(), o.parts.len());
        for p in v {
            let n = |k: &str, i: usize| p["at"][k][i].as_f64().unwrap();
            assert!((n("u", 0).abs() - n("u", 1)).abs() < 1e-9 && n("u", 1) > 0.0 && n("o", 2) == 0.0);
            // beide Seiten des Anfangs liegen in der Kiste
            for s in [0.0, t] {
                let q = [n("o", 0) + n("n", 0) * s, n("o", 1) + n("n", 1) * s];
                assert!((0.0..=300.0).contains(&q[0]) && (0.0..=240.0).contains(&q[1]), "{q:?}");
            }
        }
        let mut again = Divider::default();
        again.load(&g.save());
        assert_eq!(again.save(), g.save());
        g.o.cols = 60.0;
        assert_eq!(g.build(&c).warn, vec![tx.t("div.errTooMany")]);
    }

    /// Maße der letzten Box: Innenmaße und Material, immer als Innenmaß; ohne passende Box gibt es nichts zu übernehmen
    #[test]
    fn size_of_the_last_box() {
        use super::super::around::Around;
        let mut g = Divider::default();
        let lb = |v: Value| Around { last_box: Some(v), ..Default::default() };
        g.opened(&lb(json!({ "type": "open", "w": 206.0, "d": 106.0, "h": 53.0, "t": 3.0, "inner": false })));
        g.o.outside = true;
        take_box(&mut g.o, &g.from.clone().unwrap());
        assert_eq!((g.o.width, g.o.depth, g.o.height, g.o.thickness, g.o.outside), (200.0, 100.0, 50.0, 3.0, false));
        g.opened(&lb(json!({ "type": "hexagon", "w": 206.0, "d": 106.0, "h": 53.0, "t": 3.0 })));
        assert!(g.from.is_none());
        // die Werte des eigenen Kisten-Generators passen dazu
        let b: Value = serde_json::from_str(&crate::gens::boxgen::BoxGen::default().save()).unwrap();
        g.opened(&lb(b));
        assert!(g.from.is_some());
        assert!(crate::gens::boxkit::missing(&["div.fromBox", "div.fromBoxTip", "div.fromBoxNone"].map(String::from)).is_empty());
    }

    #[test]
    fn errors_stop_and_mill_changes_tool_and_gap() {
        let tx = Texts::new("en");
        let laser = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        let mill = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "mill", tool_d: Some(3.0) };
        let mut g = Divider::default();
        assert_eq!(g.norm(&laser).tool, 0.0);
        assert_eq!(g.norm(&mill).tool, 3.0);
        assert_eq!(g.norm(&mill).kerf, 0.0);
        g.by = Some("mill".into());
        assert_eq!(g.norm(&laser).tool, 6.0);
        g.o.width = 0.0;
        g.o.thickness = 0.0;
        let o = g.build(&laser);
        assert!(!o.ok() && !o.warn.is_empty());
        let keys: Vec<String> = ["div.sizeMode", "div.inside", "div.outside", "div.width", "div.depth", "div.height", "div.wall", "div.thickness", "div.cols", "div.colSizes",
            "div.rows", "div.rowSizes", "div.dividerHeight", "div.outer", "div.outer.none", "div.outer.frame", "div.outer.tray", "div.clearance", "div.gap", "div.cutBy",
            "div.cutBy.laser", "div.cutBy.mill", "div.kerf", "div.tool", "joint.relief", "joint.relief.dogbone", "joint.relief.tbone", "joint.relief.none", "div.infoCell",
            "div.infoCells", "div.info", "div.how", "div.warnBed", "div.done", "div.part.long", "div.part.cross", "div.part.base", "div.part.wallLong", "div.part.wallCross", "div.part.diagRight", "div.part.diagLeft", "div.way", "div.way.grid", "div.way.diag", "div.diagCols", "div.infoDiag"].map(String::from).to_vec();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
