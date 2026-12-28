//! LOCHWAND MIT HAKEN – Fenster zur Rechnung aus core/src/pegwall.rs; 3D-Ansicht mit allem, was an der Platte hängt.
use super::boxkit::{area_lines, hint};
use super::build3d::dowel;
use super::platelist::{bed_warnings, count, lay, panels, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out, XY};
use crate::jsmath::to_fixed;
use crate::kit::Place;
use crate::pegwall::{arm_out, wall, Opts, Wall, GRIDS, MIN_WEB};
use eframe::egui;
use serde_json::{json, Value};

fn defaults() -> Opts {
    Opts { w: 280.0, h: 280.0, t: 4.0, play: 0.2, grid: "straight".into(), px: 35.0, py: 35.0, slot: 16.0, edge: 20.0, radius: 8.0, screw: 4.5, hooks: 4, hook_l: 30.0, hook_tip: 10.0, shelves: 1, racks: 1, cols: 3, depth: 60.0, hole: 16.0, open: false, bins: 0, front: 32.0, bars: 0, rod: 12.0, out: 45.0, tool: 0.0 }
}
pub struct PegWall {
    pub o: Opts,
}
impl Default for PegWall {
    fn default() -> Self {
        PegWall { o: defaults() }
    }
}
impl PegWall {
    fn calc(&self, c: &Ctx) -> Opts {
        Opts { tool: if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 }, ..self.o.clone() }
    }
}

/// so weit steht der Rundstab links und rechts über die Arme
const ROD_OVER: f64 = 10.0;
fn rod_len(o: &Opts) -> f64 {
    o.cols as f64 * o.px + o.t + 2.0 * ROD_OVER
}
/// Wand von vorn: x nach rechts, y nach hinten, z nach oben; die Vorderseite der Platte liegt bei y = −t
fn view(w: &Wall, o: &Opts) -> Value {
    let get = |n: &str| w.pieces.iter().find(|p| p.name == n).map(|p| &p.area);
    let mut out = vec![];
    if let Some(b) = get("board") {
        out.extend(panels("pegBoard", b, &json!({ "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] }), None, &[]));
    }
    // Haken und Träger stehen senkrecht zur Platte: ihr x zeigt nach vorn
    let side = |out: &mut Vec<Value>, name: &str, at: XY| {
        if let Some(a) = get(name) {
            out.extend(panels(match name { "hook" => "pegHook", "arm" => "pegArm", "binSide" => "pegBinSide", _ => "pegBracket" }, a, &json!({ "o": [at[0] + o.t / 2.0, -o.t, at[1]], "u": [0, -1, 0], "v": [0, 0, 1], "n": [-1, 0, 0] }), Some([0xc8, 0x8a, 0x4a]), &[]));
        }
    };
    for h in &w.hung {
        if h.name == "hook" {
            side(&mut out, "hook", h.at);
            continue;
        }
        let far = [h.at[0] + o.cols as f64 * o.px, h.at[1]];
        if h.name == "bar" {
            side(&mut out, "arm", h.at);
            side(&mut out, "arm", far);
            let x = arm_out(o);
            out.extend(dowel(&Place { o: [h.at[0] - o.t / 2.0 - ROD_OVER, -o.t - x, h.at[1] + w.rod_at], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] }, o.rod, rod_len(o)));
            continue;
        }
        if h.name == "bin" {
            let [f, z] = w.bin.unwrap_or_default();
            side(&mut out, "binSide", h.at);
            side(&mut out, "binSide", far);
            let (x, y) = (h.at[0] + o.t / 2.0, h.at[1] + z);
            if let Some(a) = get("binFloor") {
                out.extend(panels("pegBinFloor", a, &json!({ "o": [x, -o.t - 1.0, y], "u": [1, 0, 0], "v": [0, -1, 0], "n": [0, 0, 1] }), Some([0xd9, 0xa0, 0x62]), &[]));
            }
            if let Some(a) = get("binFront") {
                out.extend(panels("pegBinFront", a, &json!({ "o": [x, -o.t - f, y + o.t], "u": [1, 0, 0], "v": [0, 0, 1], "n": [0, -1, 0] }), Some([0xd9, 0xa0, 0x62]), &[]));
            }
            continue;
        }
        side(&mut out, "bracket", h.at);
        side(&mut out, "bracket", [h.at[0] + o.cols as f64 * o.px, h.at[1]]);
        if let Some(a) = get(h.name) {
            // das Brett steht 12 mm und eine halbe Trägerdicke über
            let x = h.at[0] - 12.0 - o.t / 2.0;
            out.extend(panels(if h.name == "shelf" { "pegShelf" } else { "pegRack" }, a, &json!({ "o": [x, -o.t, h.at[1] + w.top + o.t], "u": [1, 0, 0], "v": [0, -1, 0], "n": [0, 0, -1] }), Some([0xd9, 0xa0, 0x62]), &[]));
        }
    }
    Value::Array(out)
}

impl Generator for PegWall {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "pegWall"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_peg_wall"
    }
    fn title_key(&self) -> &'static str {
        "pgw.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pgw.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = defaults();
        let o = &mut self.o;
        take_num(&s, "w", &mut o.w, 80.0, 3000.0);
        take_num(&s, "h", &mut o.h, 80.0, 3000.0);
        take_num(&s, "t", &mut o.t, 2.0, 20.0);
        take_num(&s, "play", &mut o.play, 0.0, 1.0);
        take_enum(&s, "grid", &mut o.grid, &GRIDS);
        take_num(&s, "px", &mut o.px, 15.0, 150.0);
        take_num(&s, "py", &mut o.py, 15.0, 150.0);
        take_num(&s, "slot", &mut o.slot, 10.0, 60.0);
        take_num(&s, "edge", &mut o.edge, 10.0, 100.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 50.0);
        take_num(&s, "screw", &mut o.screw, 2.0, 12.0);
        take_count(&s, "hooks", &mut o.hooks, 0, 60);
        take_num(&s, "hookL", &mut o.hook_l, 10.0, 150.0);
        take_num(&s, "hookTip", &mut o.hook_tip, 3.0, 40.0);
        take_count(&s, "shelves", &mut o.shelves, 0, 10);
        take_count(&s, "racks", &mut o.racks, 0, 10);
        take_count(&s, "cols", &mut o.cols, 1, 20);
        take_num(&s, "depth", &mut o.depth, 30.0, 250.0);
        take_num(&s, "hole", &mut o.hole, 3.0, 80.0);
        take_bool(&s, "open", &mut o.open);
        take_count(&s, "bins", &mut o.bins, 0, 10);
        take_num(&s, "front", &mut o.front, 10.0, 200.0);
        take_count(&s, "bars", &mut o.bars, 0, 10);
        take_num(&s, "rod", &mut o.rod, 4.0, 40.0);
        take_num(&s, "out", &mut o.out, 15.0, 200.0);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "w": o.w, "h": o.h, "t": o.t, "play": o.play, "grid": o.grid, "px": o.px, "py": o.py, "slot": o.slot, "edge": o.edge, "radius": o.radius,
            "screw": o.screw, "hooks": o.hooks, "hookL": o.hook_l, "hookTip": o.hook_tip, "shelves": o.shelves, "racks": o.racks, "cols": o.cols,
            "depth": o.depth, "hole": o.hole, "open": o.open, "bins": o.bins, "front": o.front, "bars": o.bars, "rod": o.rod, "out": o.out })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 80.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("part.height"), &mut o.h, 80.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 50.0, 1.0, "mm");
        super::form::card(ui, tx, "grid");
        pick(ui, tx, "pg-grid", tx.t("pgw.grid"), &mut o.grid, &GRIDS, "pgw.grid.");
        num(ui, tx.t("pgw.px"), &mut o.px, 15.0, 150.0, 1.0, "mm");
        num(ui, tx.t("pgw.py"), &mut o.py, 15.0, 150.0, 1.0, "mm");
        num(ui, tx.t("pgw.slot"), &mut o.slot, 10.0, 60.0, 1.0, "mm");
        super::form::card(ui, tx, "parts");
        count(ui, tx.t("pgw.hooks"), &mut o.hooks, 0, 60);
        if o.hooks > 0 {
            num(ui, tx.t("pgw.hookL"), &mut o.hook_l, 10.0, 150.0, 1.0, "mm");
            num(ui, tx.t("pgw.hookTip"), &mut o.hook_tip, 3.0, 40.0, 1.0, "mm");
        }
        count(ui, tx.t("pgw.shelves"), &mut o.shelves, 0, 10);
        count(ui, tx.t("pgw.racks"), &mut o.racks, 0, 10);
        count(ui, tx.t("pgw.bins"), &mut o.bins, 0, 10);
        count(ui, tx.t("pgw.bars"), &mut o.bars, 0, 10);
        if o.shelves + o.racks + o.bins + o.bars > 0 {
            count(ui, tx.t("pgw.cols"), &mut o.cols, 1, 20);
        }
        if o.shelves + o.racks + o.bins > 0 {
            num(ui, tx.t("pgw.depth"), &mut o.depth, 30.0, 250.0, 1.0, "mm");
        }
        if o.bins > 0 {
            num(ui, tx.t("pgw.front"), &mut o.front, 10.0, 200.0, 1.0, "mm");
        }
        if o.bars > 0 {
            num(ui, tx.t("rod.d"), &mut o.rod, 4.0, 40.0, 0.5, "mm");
            num(ui, tx.t("pgw.out"), &mut o.out, 15.0, 200.0, 1.0, "mm");
            hint(ui, tx.t("pgw.barHint"));
        }
        if o.racks > 0 {
            num(ui, tx.t("pgw.hole"), &mut o.hole, 3.0, 80.0, 0.5, "mm");
            check(ui, tx.t("pgw.open"), &mut o.open);
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("pgw.fitHint"));
        super::form::card(ui, tx, "mount");
        num(ui, tx.t("pgw.screw"), &mut o.screw, 2.0, 12.0, 0.5, "mm");
        num(ui, tx.t("pgw.edge"), &mut o.edge, 10.0, 100.0, 1.0, "mm");
        hint(ui, tx.t("pgw.wallHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "pgw.view"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        // Ecken für den Fräser sieht man in der Ansicht nicht
        let o = Opts { tool: 0.0, ..self.calc(c) };
        Some((view(&wall(&o).unwrap_or_default(), &o), o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, self.calc(c));
        let Ok(w) = wall(&o) else { return Out { warn: vec![tx.t("pgw.warnBin")], ..Out::default() } };
        let mut list = vec![];
        for p in &w.pieces {
            for _ in 0..p.n {
                list.push((area_lines(&p.area, [0.0, 0.0]), tx.t(&format!("pgw.p.{}", p.name))));
            }
        }
        let laid = lay(list, c.bed);
        let n = |v: usize| v.to_string();
        let f = |v: f64| to_fixed(v, 1);
        let mut warn = vec![];
        if w.slots.is_empty() {
            warn.push(tx.t("pgw.warnSmall"));
        }
        // Holz zwischen den Schlitzen: nebeneinander und übereinander
        let web = (o.px - o.t - o.play).min(o.py - o.slot);
        let need = MIN_WEB.max(o.t);
        if web < need {
            warn.push(tx.tv("pgw.warnWeb", &[("w", f(web.max(0.0))), ("min", f(need))]));
        }
        if o.edge / 2.0 - o.screw / 2.0 < 3.0 {
            warn.push(tx.t("pgw.warnEdge"));
        }
        if o.racks > 0 && w.rack_holes == 0 {
            warn.push(tx.t("pgw.warnHole"));
        }
        if w.no_room > 0 {
            warn.push(tx.tv("pgw.warnRoom", &[("n", n(w.no_room))]));
        }
        if o.tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let mut info = vec![tx.tv("pgw.info", &[("n", n(w.slots.len())), ("d", f(w.drop)), ("k", n(w.discs)), ("g", f(w.discs as f64 * o.t))])];
        info.push(tx.tv("pgw.infoNeck", &[("w", f(w.neck))]));
        if o.racks > 0 {
            info.push(tx.tv("pgw.infoRack", &[("n", n(w.rack_holes))]));
        }
        if o.bars > 0 {
            info.push(tx.tv("rod.need", &[("n", n(o.bars)), ("d", f(o.rod)), ("l", to_fixed(rod_len(&o), 0))]));
        }
        if o.bins > 0 {
            info.push(tx.t("pgw.build.bin"));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("pgw.done", &[("n", n(laid.parts.len()))]), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    /// Kisten und Stangen: alle Teile auf dem Bett und in der Ansicht, Boden und Vorderwand zwischen den Seiten
    #[test]
    fn bins_and_bars_hang_too() {
        let tx = Texts::new("de");
        for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
            let c = Ctx { tx: &tx, bed: [400.0, 400.0], mode, tool_d: tool };
            let mut g = PegWall::default();
            g.load(r#"{"hooks":0,"shelves":0,"racks":0,"bins":2,"bars":1}"#);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{:?}", o.warn);
            // Platte, je Kiste 2 Seiten, Boden, Vorderwand, 2 Arme, 8 Scheiben
            assert_eq!(o.parts.len(), 1 + 2 * 4 + 2 + 8);
            assert!(o.info.contains(&tx.tv("rod.need", &[("n", "1".into()), ("d", "12.0".into()), ("l", "129".into())])), "{:?}", o.info);
            let (v, _) = g.panels3d(&c).unwrap();
            let named = |n: &str| v.as_array().unwrap().iter().filter(|p| p["name"] == n).count();
            assert_eq!((named("pegBinSide"), named("pegBinFloor"), named("pegBinFront"), named("pegArm")), (4, 2, 2, 2));
            let mut h = PegWall::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
            g.load(r#"{"bins":1,"cols":1,"px":18}"#);
            assert_eq!(g.build(&c).warn, vec![tx.t("pgw.warnBin")]);
        }
    }

    #[test]
    fn everything_is_cut_and_hangs_in_the_view() {
        let tx = Texts::new("en");
        let g = PegWall::default();
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        let o = g.build(&c);
        // Platte, 4 Haken, 4 Träger, Ablage, Halter, 8 Scheiben
        assert_eq!(o.parts.len(), 1 + 4 + 4 + 1 + 1 + 8, "{:?}", o.warn);
        let (v, t) = g.panels3d(&c).unwrap();
        // Platte, zweimal zwei Träger mit Brett, 4 Haken
        assert_eq!((v.as_array().unwrap().len(), t), (1 + 2 * 3 + 4, 4.0));
        for (set, key) in [(r#"{"px":15,"py":15,"slot":14}"#, "pgw.warnWeb"), (r#"{"edge":10,"screw":6}"#, "pgw.warnEdge"), (r#"{"hooks":60}"#, "pgw.warnRoom"), (r#"{"hole":80}"#, "pgw.warnHole"), (r#"{"w":900}"#, "pls.big")] {
            let mut g = PegWall::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            let w = g.build(&c).warn;
            let hit = w.iter().any(|w| if start.is_empty() { !w.is_empty() } else { w.starts_with(&start) });
            assert!(hit, "{set}: {w:?}");
        }
        let c = Ctx { mode: "mill", tool_d: Some(6.0), ..c };
        assert!(!g.build(&c).warn.is_empty());
    }
}
