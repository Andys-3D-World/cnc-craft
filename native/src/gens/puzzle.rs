//! PUZZLE – Felder und Vorgaben wie src-ui/pz.rs + gens5.rs (pz_def, pz_load, pz_insert), Rechnung `puzzle()` aus
//! src-tauri/src/puzzle.rs. Ohne Bild und ohne „über die Auswahl“ (beides braucht Bild-Import und Auswahl der App).
use super::{num, pick, random_seed, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::jsmath::{js_num, to_fixed};
use crate::puzzle::{puzzle, PuzzleOptions};
use eframe::egui;
use serde_json::{json, Value};

const SHAPES: [&str; 4] = ["rect", "rounded", "oval", "heart"];

pub struct Puzzle {
    o: PuzzleOptions,
}

/// Vorgaben wie pz_def
fn defaults() -> PuzzleOptions {
    PuzzleOptions { w: 200.0, h: 150.0, cols: 8.0, rows: 6.0, shape: "rect".into(), tab: 100.0, jitter: 50.0, seed: 1.0 }
}

impl Default for Puzzle {
    fn default() -> Self {
        Puzzle { o: defaults() }
    }
}

fn pts(v: &Value) -> Vec<XY> {
    v.as_array().into_iter().flatten().map(|q| [q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN)]).collect()
}

impl Generator for Puzzle {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie pz.rs der App: Umriss als Platte, Teile dunkel
        use super::look::*;
        let mut l = Look::panel(false);
        l.base = l.base.lines(BURN, BURN);
        l
    }
    fn key(&self) -> &'static str {
        "puzzle"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_puzzle"
    }
    fn title_key(&self) -> &'static str {
        "pz.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pz.desc")
    }
    fn place_key(&self) -> &'static str {
        "pz.create"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // pz_load: Zahlen >= 0, danach die Grenzen von read() im Fenster
        take_num_clamped(&s, "w", &mut o.w, 10.0, 5000.0, false);
        take_num_clamped(&s, "h", &mut o.h, 10.0, 5000.0, false);
        take_num_clamped(&s, "cols", &mut o.cols, 1.0, 60.0, false);
        take_num_clamped(&s, "rows", &mut o.rows, 1.0, 60.0, false);
        o.cols = o.cols.round();
        o.rows = o.rows.round();
        take_num_clamped(&s, "tab", &mut o.tab, 60.0, 140.0, false);
        take_num_clamped(&s, "jitter", &mut o.jitter, 0.0, 100.0, false);
        take_num_clamped(&s, "seed", &mut o.seed, 0.0, f64::MAX, false);
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "w": o.w, "h": o.h, "cols": o.cols, "rows": o.rows, "shape": o.shape, "tab": o.tab, "jitter": o.jitter, "seed": o.seed }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        num(ui, tx.t("pz.w"), &mut o.w, 10.0, 5000.0, 1.0, "mm");
        num(ui, tx.t("pz.h"), &mut o.h, 10.0, 5000.0, 1.0, "mm");
        pick(ui, tx, "pz-shape", tx.t("pz.shape"), &mut o.shape, &SHAPES, "pz.shape.");
        num(ui, tx.t("pz.cols"), &mut o.cols, 1.0, 60.0, 1.0, "");
        num(ui, tx.t("pz.rows"), &mut o.rows, 1.0, 60.0, 1.0, "");
        o.cols = o.cols.round();
        o.rows = o.rows.round();
        num(ui, tx.t("pz.tab"), &mut o.tab, 60.0, 140.0, 5.0, "");
        num(ui, tx.t("pz.jitter"), &mut o.jitter, 0.0, 100.0, 5.0, "");
        ui.label("");
        if ui.button(tx.t("pz.dice")).clicked() {
            o.seed = random_seed();
        }
        ui.end_row();
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let r = puzzle(o);
        // erst der Umriss, dann die Schnittlinien, alle „auf der Linie“ (pz_insert)
        let mut lines = vec![Line::closed(pts(&r["outline"]), "on-line")];
        lines.extend(r["lines"].as_array().into_iter().flatten().map(|l| Line::open(pts(&l["pts"]), "on-line")));
        let n = js_num(o.cols * o.rows);
        let f = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
        Out {
            parts: vec![Part { lines, label: tx.t("pz.title") }],
            // in die Bettmitte, links unten bei ((Bett − Größe) / 2)
            layout: Layout::Offset([(c.bed[0] - o.w) / 2.0, (c.bed[1] - o.h) / 2.0]),
            info: vec![
                tx.tv("pz.info", &[("n", n.clone()), ("w", f("pieceW")), ("h", f("pieceH")), ("W", to_fixed(o.w, 0)), ("H", to_fixed(o.h, 0))]),
                tx.t("pz.hint"),
            ],
            warn: Vec::new(),
            done: tx.tv("pz.done", &[("n", n)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn default_puzzle_has_an_outline_and_cut_lines_in_the_bed_middle() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let mut g = Puzzle::default();
        let o = g.build(&c);
        assert_eq!(o.layout, Layout::Offset([100.0, 75.0]));
        let lines = &o.parts[0].lines;
        assert!(lines[0].closed && lines[1..].iter().all(|l| !l.closed) && lines.iter().all(|l| l.mode == "on-line"));
        // 8 × 6 Teile: 7 senkrechte + 5 waagerechte Kantenzüge (mindestens)
        assert!(lines.len() > 5, "{}", lines.len());
        assert!(o.done.contains("48") && o.info[0].contains("200"), "{} / {:?}", o.done, o.info);
        // anderes Muster = andere Linien (Zufall nur über seed)
        let before = g.save();
        g.o.seed = 77.0;
        assert_ne!(g.save(), before);
        assert_ne!(g.build(&c).parts[0].lines[1].pts, lines[1].pts);
    }

    #[test]
    fn saved_values_are_clamped() {
        let mut g = Puzzle::default();
        g.load(r#"{"w":1,"cols":2.6,"tab":500,"shape":"star"}"#);
        assert_eq!((g.o.w, g.o.cols, g.o.tab, g.o.shape.as_str()), (10.0, 3.0, 140.0, "rect"));
    }
}
