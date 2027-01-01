//! „?“ IN DEN FENSTERN: ein kleiner Knopf links oben in der Titelzeile öffnet die passende Seite im Handbuch, F1 macht
//! dasselbe für das vorderste Fenster. Die Fenster selbst wissen davon nichts: Hier steht nur, welche Fenster-Kennung zu
//! welcher Seite gehört (hbpages.rs). Den Platz links hält theme::window frei.
use crate::hbpages;
use crate::theme::{self, ACCENT, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Id, LayerId, Order, Rect, Sense, Stroke};
use std::collections::HashMap;

/// Fenster mit eigener Kennung → Seite
const WINDOWS: &[(&str, &str)] = &[
    ("picker-gens", "generators"),
    ("picker-tools", "screen"),
    // Entwerfen
    ("nat-export", "files"),
    ("insert-project", "files"),
    ("dim-names", "vars"),
    ("draw-layers", "layers"),
    ("native-text-window", "text"),
    ("native-font-test", "text"),
    ("serial-win", "text"),
    ("dup-win", "patterns"),
    ("img-choose", "images"),
    ("img-trace", "images"),
    ("img-colors", "images"),
    ("photo-lines", "images"),
    ("cut-out", "images"),
    ("nat-to-image", "images"),
    ("samplepics", "images"),
    ("photo-scan", "photopart"),
    ("shape-lib", "shapes"),
    ("nest-win", "arrange"),
    ("panel-plan", "panelplan"),
    ("panel-paste", "panelplan"),
    ("panel-labels", "panelplan"),
    ("strips", "arrange"),
    ("native-long-board", "bigparts"),
    ("native-seam-split", "bigparts"),
    ("nat-view3d", "view3d"),
    ("body-win", "view3d"),
    ("stl-export-win", "view3d"),
    ("native-node-graph", "nodes"),
    // Bearbeitungen
    ("ops-assign", "mill"),
    ("nat-fit", "mill"),
    ("inlay-dlg", "vcarve"),
    ("photo-vcarve", "vcarve"),
    ("native-ridge", "vcarve"),
    ("native-moulding", "vcarve"),
    ("native-texture", "vcarve"),
    ("eng-window", "engrave"),
    ("print-cut", "laser"),
    ("nat-card-read", "lasertest"),
    ("relief-win", "relief"),
    ("relief-mix", "reliefmix"),
    ("surfpat", "relief"),
    ("stl-win", "relief"),
    ("stl-layers-win", "relief"),
    ("mesh-edit-win", "relief"),
    ("model-cam-win", "relief"),
    ("two-sided-panel", "twosided"),
    ("native-lathe", "lathe"),
    ("nat-pcb", "pcb"),
    ("facing", "surface"),
    ("nat-cost", "costs"),
    ("upkeep-win", "upkeep"),
    ("nat-sheet", "costs"),
    ("nat-glines", "costs"),
    ("nat-gref", "sim"),
    // Maschine
    ("nat-machine-wizard", "connect"),
    ("usb-find", "connect"),
    ("wifi-win", "wifi"),
    ("nat-start-checklist", "run"),
    ("nat-chkrun", "run"),
    ("nat-jobcheck", "jobcheck"),
    ("nat-sdcard", "sdcard"),
    ("place-dlg", "jog"),
    ("nat-magazine", "toolchange"),
    ("nat-tc-float", "toolchange"),
    ("nat-resume", "resume"),
    ("macro-editor", "macros"),
    ("nat-camera-win", "camera"),
    ("nat-cam-align", "camera"),
    ("nat-mat", "camera"),
    // Programm
    ("nat-matdb", "library"),
    ("nat-sync", "sync"),
    ("about-win", "updates"),
];
/// Fenster aus editwin.rs: Kennung ("edwin", Textschlüssel des Knopfs)
const EDIT: &[(&str, &str)] = &[
    ("simplify.run", "cleanup"),
    ("dedupe.run", "cleanup"),
    ("eng.apply", "cleanup"),
    ("perf.run", "cleanup"),
    ("offset.create", "combine"),
    ("ops.filletApply", "combine"),
    ("bone.apply", "combine"),
    ("thick.apply", "combine"),
    ("array.run", "patterns"),
    ("pathcopy.run", "patterns"),
    ("pat.run", "patterns"),
    ("shear.title", "edit"),
    ("scaleRef", "edit"),
];
/// Fenster aus editwin2.rs: Kennung ("edwin2", Befehl)
const EDIT2: &[(&str, &str)] = &[("heal", "cleanup"), ("stencil", "text"), ("textOnPath", "text"), ("textInShape", "text"), ("warp", "text"), ("tiles", "bigparts"), ("keepOut", "arrange")];
/// Generatoren, deren Seite sie nicht selbst mit „Öffnen“ aufmacht
const GENS: &[(&str, &str)] = &[("keychain", "small"), ("frame", "small"), ("testCard", "lasertest"), ("materialTest", "lasertest")];
/// Fenster, die sich zuklappen lassen: links oben sitzt schon das Dreieck
const FOLDS: &[&str] = &["nat-camera-win", "draw-layers"];

/// Handbuch-Seite eines Generators
fn gen_page(key: &str) -> Option<&'static str> {
    let own = GENS.iter().find(|(k, _)| *k == key).map(|(_, p)| *p);
    own.or_else(|| hbpages::all().find(|p| p.open == key).map(|p| p.id))
}

/// alle Fenster-Kennungen mit ihrer Seite
fn table() -> HashMap<Id, &'static str> {
    let mut m: HashMap<Id, &'static str> = WINDOWS.iter().map(|(w, p)| (Id::unique(*w), *p)).collect();
    m.extend(EDIT.iter().map(|(k, p)| (Id::unique(("edwin", *k)), *p)));
    m.extend(EDIT2.iter().map(|(k, p)| (Id::unique(("edwin2", *k)), *p)));
    let keys = crate::gens::all().into_iter().map(|g| g.key()).chain(["gear", "twistRod", "roundBar", "squareCheck", "partTurn", "scrapCut", "plasmaTest", "traceShape"]);
    m.extend(keys.filter_map(|k| gen_page(k).map(|p| (Id::unique(("gen", k)), p))));
    m.insert(Id::unique(("gen", "spindleWarm")), "spindle");
    m
}

/// Durchmesser des Knopfs
pub const SIZE: f32 = 18.0;

#[derive(Default)]
pub struct WinHelp {
    table: Option<HashMap<Id, &'static str>>,
}

impl WinHelp {
    /// offene Fenster mit einer Seite, das vorderste zuletzt
    fn open_windows(&mut self, ctx: &egui::Context) -> Vec<(LayerId, Rect, &'static str)> {
        let table = self.table.get_or_insert_with(table);
        ctx.memory(|m| {
            let seen = m.layer_ids().filter(|l| l.order == Order::Middle && m.areas().is_visible(l));
            seen.filter_map(|l| Some((l, m.area_rect(l.id)?, *table.get(&l.id)?))).collect()
        })
    }
}

impl App {
    /// Seite zum vordersten Fenster (F1)
    pub(crate) fn top_window_page(&mut self, ctx: &egui::Context) -> Option<&'static str> {
        self.a2.win_help.open_windows(ctx).last().map(|w| w.2)
    }

    /// die Knöpfe zeichnen; nach allen Fenstern aufrufen
    pub(crate) fn window_help(&mut self, ctx: &egui::Context) {
        let mut go = None;
        for (layer, rect, page) in self.a2.win_help.open_windows(ctx) {
            let folds = FOLDS.iter().any(|w| Id::unique(*w) == layer.id);
            let at = pos2(rect.min.x + if folds { 44.0 } else { 23.0 }, rect.min.y + 23.0);
            let b = Rect::from_center_size(at, vec2(SIZE, SIZE));
            let ui = egui::Ui::new(ctx.clone(), layer.id.with("win-help"), egui::UiBuilder::new().layer_id(layer).max_rect(b));
            let resp = ui.interact(b.expand(3.0), layer.id.with("win-help-btn"), Sense::click()).on_hover_text(self.tx.t("hb.win"));
            let on = resp.hovered();
            ui.painter().circle_stroke(at, SIZE / 2.0, Stroke::new(1.0, if on { ACCENT } else { MUTED.gamma_multiply(0.6) }));
            ui.painter().text(at, Align2::CENTER_CENTER, "?", theme::font(11.0, W::Bold), if on { ACCENT } else { TEXT });
            if resp.clicked() {
                go = Some(page);
            }
        }
        if let Some(p) = go {
            self.handbook_open_at(ctx, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every page in the tables exists
    #[test]
    fn every_page_exists() {
        for (w, p) in WINDOWS.iter().chain(EDIT).chain(EDIT2).chain(GENS) {
            assert!(hbpages::index(p).is_some(), "{w}: page {p} is missing");
        }
    }

    /// Every window in the tables is still a window of the program (a renamed one would silently lose its button)
    #[test]
    fn every_window_exists() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut all = String::new();
        for e in std::fs::read_dir(src).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".rs") && name != "winhelp.rs" {
                all += &std::fs::read_to_string(e.path()).unwrap();
            }
        }
        for (w, _) in WINDOWS {
            assert!([format!("Id::unique(\"{w}\")"), format!("theme::modal(\"{w}\")")].iter().any(|x| all.contains(x)), "window {w} is gone");
        }
        for (k, _) in EDIT.iter().chain(EDIT2) {
            assert!(all.contains(&format!("\"{k}\"")), "edit window {k} is gone");
        }
    }

    /// Every generator window has its page
    #[test]
    fn every_generator_has_a_page() {
        for g in crate::gens::all() {
            assert!(gen_page(g.key()).is_some(), "no page for {}", g.key());
        }
        assert_eq!(gen_page("gear"), Some("gear"));
        assert_eq!(gen_page("boxgen"), Some("boxgen"));
        assert!(GENS.iter().all(|(k, _)| crate::gens::all().iter().any(|g| g.key() == *k)));
    }

    /// The button is drawn on a real window and a click asks for its page
    #[test]
    fn finds_the_window_in_front() {
        let ctx = egui::Context::default();
        let mut h = WinHelp::default();
        let mut found = vec![];
        for _ in 0..2 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 700.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                theme::window("Costs").id(Id::unique("nat-cost")).show(ui.ctx(), |ui| ui.label("a"));
                theme::window("Other").id(Id::unique("no-help-here")).show(ui.ctx(), |ui| ui.label("b"));
                theme::window("Box").id(Id::unique(("gen", "boxgen"))).show(ui.ctx(), |ui| ui.label("c"));
                found = h.open_windows(ui.ctx()).iter().map(|w| w.2).collect();
            });
        }
        assert_eq!(found, vec!["costs", "boxgen"]);
    }

    /// F1 with a window open goes straight to its page, the "?" in the title bar too; F1 again closes the manual
    #[test]
    fn f1_and_click_open_the_page_of_the_window() {
        let mut t = crate::slots::tests::app();
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                app.about_window(ui.ctx());
                app.handbook_window(ui.ctx());
                app.window_help(ui.ctx());
            });
            ctx.memory(|m| m.area_rect(Id::unique("about-win")))
        };
        let f1 = || vec![egui::Event::Key { key: egui::Key::F1, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        let page = |app: &App| hbpages::all().nth(app.a2.hb.page).map(|p| p.id);
        t.app.a2.about = true;
        frame(&mut t.app, vec![]);
        let r = frame(&mut t.app, vec![]).expect("the window is open");
        frame(&mut t.app, f1());
        assert!(t.app.a2.hb.open);
        assert_eq!(page(&t.app), Some("updates"));
        frame(&mut t.app, f1());
        assert!(!t.app.a2.hb.open);
        t.app.a2.hb.page = 0;
        frame(&mut t.app, vec![]);
        let at = pos2(r.min.x + 23.0, r.min.y + 23.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut t.app, vec![egui::Event::PointerMoved(at)]);
        frame(&mut t.app, vec![button(true)]);
        frame(&mut t.app, vec![button(false)]);
        assert!(t.app.a2.hb.open);
        assert_eq!(page(&t.app), Some("updates"));
        assert!(t.app.a2.about, "the window stays open");
    }
}
