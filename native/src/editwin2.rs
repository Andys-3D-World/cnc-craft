//! FENSTER DER BEARBEITEN-BEFEHLE, TEIL 2 (Probestück): Vektoren schließen (wie src-ui/heal.rs), Schablonen-Stege und Text
//! auf Pfad (Werkzeug-Fenster aus src-ui/edtools2.rs), in Kacheln teilen (src-ui/cmdw.rs, tile_open). Gerechnet wird in
//! editcmd2.rs. Jede Ausführung ist genau ein Rückgängig-Schritt; danach ist ausgewählt, was die App auswählt. Die Vorschau
//! (Stege, gesetzte Buchstaben) zeichnet `edit2_overlay` in die Zeichenfläche, solange das Fenster offen ist.
//! Werte merkt sich edstore.rs.
use crate::editcmd::{Ctx, Msg};
use crate::editcmd2::{self as e2, StbOpts, StbSrc, TileOpts, TpFields, TpGlyphs, TpInit};
use crate::fontlib::Fail;
use crate::gens::{check, num, pick};
use crate::latest::Latest;
use crate::shapes::Pt;
use crate::textfill as tf;
use crate::texts::Texts;
use crate::{theme, App};
use eframe::egui::{self, Color32, RichText, Stroke};
use serde_json::Value;

/// Befehle aus diesem Teil (WORKS in editwin.rs nimmt sie mit)
pub const WORKS2: &[&str] = &["heal", "stencilBridge", "textOnPath", "textInShape", "warp", "tiles", "keepOut"];

/// Vektoren schließen
struct HealWin {
    ids: Vec<Value>,
    from_sel: bool,
    locked: bool,
    result: String,
}

/// Schablonen-Stege
struct StbWin {
    src: StbSrc,
    o: StbOpts,
    /// Antwort von stencil_check zu den Einstellungen, mit Hinweis und Vorschau
    res: Latest<StbOpts, StbRes>,
}

struct StbRes {
    res: Value,
    info: (Msg, bool),
    /// neue Konturen, Stege, Punkt auf jedem losen Mittelstück
    show: (Vec<Vec<Pt>>, Vec<Vec<Pt>>, Vec<Pt>),
}

/// Text auf Pfad
struct TpWin {
    init: TpInit,
    f: TpFields,
    /// Buchstaben zur Eingabe (Text, Schrift, Höhe, Fett, Kursiv)
    glyphs: Option<(Value, Result<TpGlyphs, Fail>)>,
    /// gesetzte Buchstaben zu den Feldern
    laid: Option<(TpFields, Value)>,
    /// Meldung nach „Übernehmen“ ohne Ergebnis
    err: Option<Msg>,
}

/// Text in eine Form gießen
struct TfWin {
    init: tf::Init,
    f: tf::Fields,
    /// zuletzt gerechnet, mit den Feldern dazu
    done: Latest<tf::Fields, Result<tf::Done, Fail>>,
}

/// Sperrzone: gewählte geschlossene Formen (Kennungen), Felder wie eingegeben, war schon eine dabei, Meldung im Fenster
struct KoWin {
    ids: Vec<Value>,
    h: String,
    m: String,
    any_on: bool,
    bad: bool,
}

pub struct EdWin2 {
    pub(crate) open: Option<&'static str>,
    /// Bett, auf dem das Fenster aufging (anderes Bett oder anderes Projekt = Fenster zu)
    pub(crate) bed: usize,
    heal: Option<HealWin>,
    pub(crate) heal_tol: f64,
    stb: Option<StbWin>,
    pub(crate) stb_o: StbOpts,
    tp: Option<TpWin>,
    tf: Option<TfWin>,
    pub(crate) tf_o: tf::Opts,
    /// Verbiegen (warpwin.rs)
    pub(crate) wp: Option<crate::warpwin::WarpWin>,
    pub(crate) wp_o: crate::warpgeo::Opts,
    pub(crate) tile: Option<TileOpts>,
    ko: Option<KoWin>,
    /// Stand der Zeichnung (Beds::rev), bei dem die Vorlage des offenen Fensters noch da war
    seen: Option<(&'static str, u64)>,
    /// zuletzt übernommene Höhe und Luft (cnc_craft_keepout_defaults)
    pub(crate) ko_last: Option<(f64, f64)>,
}

impl EdWin2 {
    pub fn new() -> Self {
        EdWin2 { open: None, bed: 0, heal: None, heal_tol: e2::HEAL_TOL, stb: None, stb_o: StbOpts::default(), tp: None, tf: None, tf_o: tf::Opts::default(), wp: None, wp_o: Default::default(), tile: None, ko: None, seen: None, ko_last: None }
    }
}

fn muted(ui: &mut egui::Ui, s: String) {
    ui.label(RichText::new(s).color(theme::MUTED));
}
fn info(ui: &mut egui::Ui, s: String, warn: bool) {
    ui.label(RichText::new(s).color(if warn { theme::WARNING } else { theme::MUTED }));
}
fn grid(ui: &mut egui::Ui, id: &str, f: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(("edwin2-grid", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, f);
}
fn msg(tx: &Texts, m: &Msg) -> String {
    tx.tv(&m.key, &m.vars)
}
/// Fenster mit Inhalt und unten zwei Knöpfen (links `close_key`, rechts „✓ run_key“). Antwort: (ausführen, schließen)
fn window(ctx: &egui::Context, title: String, id: &str, run: String, can_run: bool, close: String, body: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    let (mut open, mut go, mut shut) = (true, false, false);
    crate::theme::window(title).id(egui::Id::unique(("edwin2", id))).open(&mut open).default_width(420.0).resizable(false).collapsible(false).show(ctx, |ui| {
        body(ui);
        let (c, k) = crate::pagelook::footer(ui, &close, &format!("✓ {run}"), can_run, |_| {});
        if k {
            go = true;
        }
        if c {
            shut = true;
        }
    });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (go, !open || shut || esc)
}

impl App {
    /// Befehl aus diesem Teil; false = nicht von hier
    pub(crate) fn edit2_command(&mut self, name: &str) -> bool {
        let Some(name) = WORKS2.iter().copied().find(|n| *n == name) else { return false };
        self.ed_recall(name);
        let shapes = self.project.shapes();
        let sel = &self.ed.sel;
        let w = &mut self.edw.more;
        w.open = None;
        match name {
            "heal" => {
                let (list, from_sel) = e2::heal_scope(shapes, sel);
                let ids = list.iter().map(|&i| shapes[i]["id"].clone()).collect();
                w.heal = Some(HealWin { ids, from_sel, locked: list.is_empty(), result: String::new() });
            }
            "stencilBridge" => match e2::stencil_source(shapes, sel) {
                Some(src) => {
                    let mut o = w.stb_o.clone();
                    o.outer_is_part = e2::stencil_outer_guess(&src.loops);
                    w.stb = Some(StbWin { src, o, res: Latest::default() });
                }
                None => {
                    self.log(self.tx.t("stb.needTwo"));
                    return true;
                }
            },
            "textOnPath" => match e2::tp_from_selection(shapes, sel) {
                Ok(init) => w.tp = Some(TpWin { f: TpFields::of(&init), init, glyphs: None, laid: None, err: None }),
                Err(m) => {
                    let s = msg(&self.tx, &m);
                    self.log(s);
                    return true;
                }
            },
            "textInShape" => match tf::from_selection(shapes, sel, &w.tf_o) {
                Ok((init, f)) => w.tf = Some(TfWin { init, f, done: Latest::default() }),
                Err(m) => {
                    let s = msg(&self.tx, &m);
                    self.log(s);
                    return true;
                }
            },
            "warp" => match crate::warp::from_selection(shapes, sel, &w.wp_o) {
                Ok((init, f)) => w.wp = Some(crate::warpwin::WarpWin::new(init, f)),
                Err(m) => {
                    let s = msg(&self.tx, &m);
                    self.log(s);
                    return true;
                }
            },
            "keepOut" => {
                let usable: Vec<usize> = sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(crate::shapes::is_closed_shape)).collect();
                if usable.is_empty() {
                    self.log(self.tx.t("ko.selectFirst"));
                    return true;
                }
                let stored = crate::settings::Settings::load().json("cnc_craft_keepout_defaults");
                let (h, m) = ko_start(&shapes[usable[0]], w.ko_last, stored.as_ref());
                let any_on = usable.iter().any(|&i| ko_is(&shapes[i]));
                let ids = usable.iter().map(|&i| shapes[i]["id"].clone()).collect();
                w.ko = Some(KoWin { ids, h: crate::jsmath::js_num(h), m: crate::jsmath::js_num(m), any_on, bad: false });
            }
            "tiles" => {
                if sel.is_empty() {
                    self.log(self.tx.t("tile.select"));
                    return true;
                }
                let bed = self.project.bed;
                if w.tile.is_none() {
                    w.tile = Some(TileOpts { w: bed[0], h: bed[1], beds: true, marks: true });
                }
            }
            _ => {}
        }
        w.open = Some(name);
        w.bed = self.project.active;
        true
    }

    /// Doppelklick auf einen Text auf Pfad: sein Fenster wieder öffnen. false = keiner
    pub(crate) fn text_on_path_edit(&mut self, i: usize) -> bool {
        let Some(init) = e2::tp_from_members(self.project.shapes(), i) else { return false };
        self.edw.open_none();
        let w = &mut self.edw.more;
        w.tp = Some(TpWin { f: TpFields::of(&init), init, glyphs: None, laid: None, err: None });
        w.open = Some("textOnPath");
        w.bed = self.project.active;
        true
    }

    /// Doppelklick auf einen Text, der eine Form füllt: sein Fenster wieder öffnen. false = keiner
    pub(crate) fn text_in_shape_edit(&mut self, i: usize) -> bool {
        let Some((init, f)) = tf::from_members(self.project.shapes(), i) else { return false };
        self.edw.open_none();
        let w = &mut self.edw.more;
        w.tf = Some(TfWin { init, f, done: Latest::default() });
        w.open = Some("textInShape");
        w.bed = self.project.active;
        true
    }

    /// das offene Fenster zeichnen und ausführen
    pub(crate) fn edit2_windows(&mut self, ctx: &egui::Context) {
        let Some(name) = self.edw.more.open else { return };
        // nur nachsehen, wenn sich an der Zeichnung etwas geändert hat
        let now = Some((name, self.project.beds.rev()));
        let gone = self.edw.more.bed != self.project.active || (self.edw.more.seen != now && !self.edit2_source_there());
        self.edw.more.seen = now;
        let close = gone
            || match name {
            "heal" => self.win_heal(ctx),
            "stencilBridge" => self.win_stencil(ctx),
            "textOnPath" => self.win_text_on_path(ctx),
            "textInShape" => self.win_text_in_shape(ctx),
            "warp" => self.win_warp(ctx),
            "tiles" => self.win_tiles(ctx),
            "keepOut" => self.win_keep_out(ctx),
            _ => true,
        };
        if close {
            let w = &mut self.edw.more;
            w.open = None;
            w.heal = None;
            w.stb = None;
            w.tp = None;
            w.tf = None;
            w.wp = None;
            w.ko = None;
        }
    }

    /// Formen, die das offene Fenster ändern will, sind noch da (sonst wurde das Projekt gewechselt oder sie gelöscht)
    fn edit2_source_there(&self) -> bool {
        let there: std::collections::HashSet<&Value> = self.project.shapes().iter().map(|s| &s["id"]).collect();
        let has = |id: &Value| there.contains(id);
        let w = &self.edw.more;
        match w.open {
            Some("stencilBridge") => w.stb.as_ref().is_some_and(|s| s.src.ids.iter().all(has)),
            Some("textOnPath") => w.tp.as_ref().is_some_and(|t| t.init.old.iter().all(has) && t.init.curve.as_ref().is_none_or(has)),
            Some("textInShape") => w.tf.as_ref().is_some_and(|t| t.init.old.iter().chain(&t.init.outline).all(has)),
            Some("warp") => w.wp.as_ref().is_some_and(|t| t.init.ids().all(has)),
            Some("heal") => w.heal.as_ref().is_some_and(|h| h.locked || h.ids.iter().all(has)),
            Some("tiles") => true,
            Some("keepOut") => w.ko.as_ref().is_some_and(|k| k.ids.iter().all(has)),
            _ => false,
        }
    }

    fn win_heal(&mut self, ctx: &egui::Context) -> bool {
        let w = &mut self.edw.more;
        let Some(h) = w.heal.as_mut() else { return true };
        let (run, close) = heal_ui(ctx, &self.tx, h, &mut w.heal_tol);
        if run {
            let tol = w.heal_tol;
            if !(e2::HEAL_MIN..=e2::HEAL_MAX).contains(&tol) {
                h.result = self.tx.tv("heal.badTol", &[("min", "0.001".into()), ("max", "5".into())]);
                return close;
            }
            h.locked = true;
            let ids = h.ids.clone();
            self.ed_remember("heal");
            let mut out = Vec::new();
            self.ed.change(&mut self.project, |s, sel, seed| out = e2::heal(s, sel, seed, &ids, tol));
            self.refresh(false);
            let lines: Vec<String> = out.iter().map(|m| msg(&self.tx, m)).collect();
            if let Some(h) = self.edw.more.heal.as_mut() {
                h.result = lines.join("\n");
            }
            for l in lines {
                self.log(l);
            }
        }
        close
    }

    fn win_stencil(&mut self, ctx: &egui::Context) -> bool {
        let Some(sw) = self.edw.more.stb.as_mut() else { return true };
        let (run, close) = stencil_ui(ctx, &self.tx, sw);
        if let Some(res) = sw.res.at(&sw.o).filter(|_| run).map(|r| r.res.clone()) {
            if !res["cutouts"].as_array().is_some_and(|a| !a.is_empty()) {
                return close; // nichts zu ändern: das Fenster bleibt offen
            }
            let ids = sw.src.ids.clone();
            // gemerkt werden Breite, Zahl, „kürzester Weg“ und Richtung (die äußerste Kontur wird jedes Mal geschätzt)
            self.edw.more.stb_o = sw.o.clone();
            self.ed_remember("stencilBridge");
            self.edit_run(|s, sel, seed| e2::stencil_apply(s, sel, seed, &ids, &res));
            return true;
        }
        close
    }

    fn win_text_on_path(&mut self, ctx: &egui::Context) -> bool {
        let Some(tw) = self.edw.more.tp.as_mut() else { return true };
        let (run, close) = tp_ui(ctx, &self.tx, tw);
        if run {
            let laid = match (&tw.glyphs, &tw.laid) {
                (Some((_, Ok(_))), Some((f, l))) if *f == tw.f => l.clone(),
                _ => return close, // Buchstaben noch nicht fertig
            };
            let (init, f) = (tw.init.clone(), tw.f.clone());
            let mut res = Ok(Vec::new());
            self.ed.change(&mut self.project, |s, sel, seed| res = e2::tp_apply(s, sel, seed, &init, &f, &laid));
            match res {
                Ok(m) => {
                    self.refresh(false);
                    self.edit_log(m);
                    return true;
                }
                Err(m) => {
                    if let Some(tw) = self.edw.more.tp.as_mut() {
                        tw.err = Some(m);
                    }
                    return close;
                }
            }
        }
        close
    }

    fn win_text_in_shape(&mut self, ctx: &egui::Context) -> bool {
        let Some(t) = self.edw.more.tf.as_mut() else { return true };
        let (run, close) = tf_ui(ctx, &self.tx, t);
        let done = match t.done.at(&t.f) {
            Some(Ok(d)) if run => d.clone(),
            _ => return close, // nichts geklickt oder die Schrift lädt noch
        };
        let (init, f) = (t.init.clone(), t.f.clone());
        let mut res = Ok(Vec::new());
        self.ed.change(&mut self.project, |s, sel, seed| res = tf::apply(s, sel, seed, &init, &f, &done));
        // Err = nichts zu setzen, das steht schon im Fenster
        let Ok(m) = res else { return close };
        self.edw.more.tf_o = f.o;
        self.ed_remember("textInShape");
        self.refresh(false);
        self.edit_log(m);
        true
    }

    fn win_tiles(&mut self, ctx: &egui::Context) -> bool {
        let bed = self.project.bed;
        let size = e2::tile_source_size(self.project.shapes(), &self.ed.sel);
        let Some(o) = self.edw.more.tile.as_mut() else { return true };
        let (run, close) = tiles_ui(ctx, &self.tx, o, bed, size);
        if run {
            let o = o.clone();
            self.tiles_run(&o);
            return true;
        }
        close
    }

    fn tiles_run(&mut self, o: &TileOpts) {
        let bed = self.project.bed;
        self.ed_remember("tiles");
        let ctx_e = Ctx::of(&self.project);
        let mut out = e2::TilesOut { msgs: Vec::new(), to_beds: Vec::new() };
        // Kacheln und neue Betten sind zusammen ein Schritt
        let old = self.ed.set_aside();
        self.ed.change(&mut self.project, |s, sel, seed| out = e2::tiles(s, sel, seed, o, bed, &ctx_e));
        let before = (!out.to_beds.is_empty()).then(|| self.project.beds.clone());
        let moved = tiles_to_beds(&mut self.project, &out.to_beds);
        if let Some(b) = before {
            self.ed.record_moved(&self.project, b);
            self.ed.sel.clear();
        }
        self.ed.squash(old);
        self.refresh(moved);
        self.edit_log(out.msgs);
    }

    fn win_keep_out(&mut self, ctx: &egui::Context) -> bool {
        let Some(k) = self.edw.more.ko.as_mut() else { return true };
        let (act, close) = keep_out_ui(ctx, &self.tx, k);
        match act {
            Some(KoAct::Apply) => {
                let (h, m) = (crate::calcnum::typed(&k.h), crate::calcnum::typed(&k.m));
                if !h.is_finite() || !m.is_finite() || m < 0.0 {
                    k.bad = true;
                    return close;
                }
                let ids = k.ids.clone();
                self.edw.more.ko_last = Some((h, m));
                self.ed_remember("keepOut");
                self.edit_run(|s, _, _| ko_apply(s, &ids, Some((h, m))));
                true
            }
            Some(KoAct::Remove) => {
                let ids = k.ids.clone();
                self.edit_run(|s, _, _| ko_apply(s, &ids, None));
                true
            }
            None => close,
        }
    }

    /// Vorschau in der Zeichenfläche: neue Konturen und Stege, Punkte auf losen Mittelstücken, gesetzte Buchstaben
    pub(crate) fn edit2_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let w = &self.edw.more;
        let scr = |q: &Pt| self.view.to_screen(vr, q.x as f32, q.y as f32);
        let yellow = Color32::from_rgb(0xff, 0xd1, 0x66);
        let ring = |pts: &[Pt], st: Stroke| {
            let l: Vec<egui::Pos2> = pts.iter().map(scr).collect();
            if l.len() > 2 {
                p.add(egui::Shape::closed_line(l, st));
            }
        };
        match w.open {
            Some("stencilBridge") => {
                let Some(sw) = &w.stb else { return };
                let Some((rings, bridges, dots)) = sw.res.value().map(|r| &r.show) else { return };
                for r in rings {
                    ring(r, Stroke::new(1.5, yellow));
                }
                for b in bridges {
                    ring(b, Stroke::new(1.0, theme::MUTED));
                }
                for d in dots {
                    p.circle_filled(scr(d), 3.5, theme::WARNING);
                }
            }
            Some("textOnPath") => {
                let Some((_, laid)) = w.tp.as_ref().and_then(|t| t.laid.as_ref()) else { return };
                for l in laid["loops"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                    let pts: Vec<egui::Pos2> = l["pts"]
                        .as_array()
                        .map(|a| a.iter().map(|q| scr(&Pt { x: q["x"].as_f64().unwrap_or(0.0), y: q["y"].as_f64().unwrap_or(0.0) })).collect())
                        .unwrap_or_default();
                    let st = Stroke::new(1.4, yellow);
                    if l["closed"].as_bool().unwrap_or(true) && pts.len() > 2 {
                        p.add(egui::Shape::closed_line(pts, st));
                    } else if pts.len() > 1 {
                        p.add(egui::Shape::line(pts, st));
                    }
                }
            }
            Some("textInShape") => {
                let Some(Ok(d)) = w.tf.as_ref().and_then(|t| t.done.value()) else { return };
                let mm = crate::project::MM_TO_PX;
                let st = Stroke::new(1.4, yellow);
                for (l, closed) in &d.loops {
                    let pts: Vec<egui::Pos2> = l.iter().map(|q| scr(&Pt { x: q[0] * mm, y: q[1] * mm })).collect();
                    p.add(if *closed { egui::Shape::closed_line(pts, st) } else { egui::Shape::line(pts, st) });
                }
            }
            Some("warp") => self.warp_overlay(p, vr),
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ die Fenster (Antwort: ausführen, schließen)

fn heal_ui(ctx: &egui::Context, tx: &Texts, h: &mut HealWin, tol: &mut f64) -> (bool, bool) {
    let scope = tx.tv(if h.from_sel { "heal.scopeSel" } else { "heal.scopeAll" }, &[("n", h.ids.len().to_string())]);
    window(ctx, tx.t("heal.title"), "heal", tx.t("heal.run"), !h.locked, tx.t("heal.close"), |ui| {
        muted(ui, scope);
        grid(ui, "heal", |ui| {
            num(ui, tx.t("heal.tol"), tol, e2::HEAL_MIN, e2::HEAL_MAX, 0.01, "mm");
        });
        muted(ui, tx.t("heal.hint"));
        if !h.result.is_empty() {
            ui.label(h.result.clone());
        }
    })
}

/// rechnet neu, wenn sich die Felder geändert haben; dritter Wert: die Antwort von stencil_check
fn stencil_ui(ctx: &egui::Context, tx: &Texts, sw: &mut StbWin) -> (bool, bool) {
    let (src, now) = (&sw.src, &sw.o);
    let ready = sw.res.ask(ctx, now, || {
        let (loops, o) = (src.loops.clone(), now.clone());
        Box::new(move || {
            let res = e2::stencil_calc(&loops, &o);
            StbRes { info: e2::stencil_info(&loops, &o, &res), show: e2::stencil_preview(&loops, &o, &res), res }
        })
    });
    let (text, warn) = match sw.res.value() {
        Some(r) if !sw.res.slow() => (msg(tx, &r.info.0), r.info.1),
        _ => (tx.t("rlf.building"), false),
    };
    let o = &mut sw.o;
    window(ctx, tx.t("stb.title"), "stencil", tx.t("stb.run"), ready, tx.t("dlg.cancel"), |ui| {
        muted(ui, tx.t("stb.hint"));
        grid(ui, "stencil", |ui| {
            ui.label(tx.t("stb.outer"));
            let label = |part: bool| tx.t(if part { "stb.outer.part" } else { "stb.outer.cutout" });
            crate::controls::combo("stb-outer").selected_text(label(o.outer_is_part)).width(180.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut o.outer_is_part, true, label(true));
                ui.selectable_value(&mut o.outer_is_part, false, label(false));
            });
            ui.end_row();
            num(ui, tx.t("stb.width"), &mut o.width, 0.1, 1000.0, 0.5, "");
            num(ui, tx.t("stb.count"), &mut o.count, 1.0, 4.0, 1.0, "");
            check(ui, tx.t("stb.auto"), &mut o.auto);
            ui.add_enabled_ui(!o.auto, |ui| {
                ui.label(tx.t("stb.angle"));
            });
            ui.add_enabled(!o.auto, crate::calcnum::dv(egui::DragValue::new(&mut o.angle)).speed(15.0).max_decimals(2));
            ui.end_row();
        });
        info(ui, text, warn);
    })
}

/// Buchstaben nur neu, wenn sich Text oder Schrift geändert haben (oder die Systemschriften noch fehlten); gesetzt wird
/// bei jeder Änderung der Felder
fn tp_ui(ctx: &egui::Context, tx: &Texts, tw: &mut TpWin) -> (bool, bool) {
    let text = tw.f.text_value(&tw.init);
    let key = serde_json::json!([text["text"], text["font"], text["heightMm"], text["bold"], text["italic"]]);
    if tw.glyphs.as_ref().is_none_or(|(k, r)| *k != key || matches!(r, Err(Fail::Pending))) {
        tw.glyphs = Some((key, e2::tp_glyphs(&text, false)));
        tw.laid = None;
    }
    let glyphs = tw.glyphs.as_ref().map(|g| &g.1);
    if let Some(Ok(g)) = glyphs {
        if tw.laid.as_ref().is_none_or(|(f, _)| *f != tw.f) {
            tw.laid = Some((tw.f.clone(), e2::tp_layout(g, &tw.f, &tw.init)));
        }
    }
    let status: (String, bool) = match (&tw.err, glyphs) {
        (Some(m), _) => (msg(tx, m), true),
        (None, Some(Ok(g))) => {
            let (m, warn) = e2::tp_info(tw.laid.as_ref().map(|l| &l.1).unwrap_or(&Value::Null), g.missing, text["font"].as_str().unwrap_or(""));
            (msg(tx, &m), warn)
        }
        (None, Some(Err(Fail::NoFonts))) => (tx.t("nat.fontsMissing"), true),
        (None, Some(Err(Fail::Load(e)))) => (tx.tv("text.fontLoadError", &[("e", e.clone())]), true),
        _ => (tx.t("text.fontLoading"), false),
    };
    if matches!(glyphs, Some(Err(Fail::Pending))) {
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }
    let before = tw.f.clone();
    let has_curve = tw.init.curve.is_some();
    let f = &mut tw.f;
    let r = window(ctx, tx.t("topath.title"), "textOnPath", tx.t("topath.run"), true, tx.t("dlg.cancel"), |ui| {
        ui.add(egui::TextEdit::multiline(&mut f.text).hint_text(tx.t("text.placeholder")).desired_rows(2).desired_width(f32::INFINITY));
        grid(ui, "topath", |ui| {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "topath", &mut f.font);
            ui.end_row();
            num(ui, tx.t("text.height"), &mut f.height, 0.5, 10000.0, 0.5, "");
            ui.label("");
            ui.horizontal(|ui| {
                crate::controls::check(ui, &mut f.bold, RichText::new(tx.t("text.bold")).strong());
                crate::controls::check(ui, &mut f.italic, RichText::new(tx.t("text.italic")).italics());
            });
            ui.end_row();
            num(ui, tx.t("topath.offset"), &mut f.offset, -100000.0, 100000.0, 1.0, "");
            num(ui, tx.t("topath.spacing"), &mut f.spacing, -1000.0, 1000.0, 0.1, "");
            num(ui, tx.t("topath.distance"), &mut f.distance, -1000.0, 1000.0, 0.5, "");
            pick(ui, tx, "tp-anchor", tx.t("topath.anchor"), &mut f.anchor, &["start", "center", "end"], "topath.anchor.");
            pick(ui, tx, "tp-side", tx.t("topath.side"), &mut f.side, &["above", "below"], "topath.side.");
            check(ui, tx.t("topath.flip"), &mut f.flip);
            if has_curve {
                check(ui, tx.t("topath.deleteCurve"), &mut f.del);
            }
        });
        if !has_curve {
            muted(ui, tx.t("topath.editHint"));
        }
        info(ui, status.0, status.1);
    });
    if tw.f != before {
        tw.err = None;
    }
    r
}

/// gerechnet wird nur, wenn sich ein Feld geändert hat (oder die Systemschriften noch fehlten)
fn tf_ui(ctx: &egui::Context, tx: &Texts, t: &mut TfWin) -> (bool, bool) {
    if matches!(t.done.value(), Some(Err(Fail::Pending))) {
        t.done.again();
    }
    let (init, now) = (&t.init, &t.f);
    let ready = t.done.ask(ctx, now, || {
        let (rings, f) = (init.rings.clone(), now.clone());
        Box::new(move || tf::run(&rings, &f, false))
    });
    let (mut can, mut height) = (false, None);
    let status: (String, bool) = match t.done.value() {
        _ if t.done.slow() => (tx.t("rlf.building"), false),
        None => (tx.t("rlf.building"), false),
        Some(Ok(d)) => {
            can = ready && !d.loops.is_empty();
            height = Some(d.height).filter(|_| can);
            let (m, warn) = tf::info(d, &t.f.text.font);
            (msg(tx, &m), warn)
        }
        Some(Err(Fail::NoFonts)) => (tx.t("nat.fontsMissing"), true),
        Some(Err(Fail::Load(e))) => (tx.tv("text.fontLoadError", &[("e", e.clone())]), true),
        _ => {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
            (tx.t("text.fontLoading"), false)
        }
    };
    let has_outline = !t.init.outline.is_empty();
    let f = &mut t.f;
    window(ctx, tx.t("tf.title"), "textInShape", tx.t("topath.run"), can, tx.t("dlg.cancel"), |ui| {
        ui.add(egui::TextEdit::multiline(&mut f.text.text).hint_text(tx.t("text.placeholder")).desired_rows(3).desired_width(f32::INFINITY));
        grid(ui, "textInShape", |ui| {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "textInShape", &mut f.text.font);
            ui.end_row();
            ui.label("");
            ui.horizontal(|ui| {
                crate::controls::check(ui, &mut f.text.bold, RichText::new(tx.t("text.bold")).strong());
                crate::controls::check(ui, &mut f.text.italic, RichText::new(tx.t("text.italic")).italics());
            });
            ui.end_row();
            // beim Ausschalten geht es mit der gefundenen Höhe weiter
            if check(ui, tx.t("tf.auto"), &mut f.o.auto) && !f.o.auto {
                f.text.height_mm = height.unwrap_or(f.text.height_mm);
            }
            if !f.o.auto {
                num(ui, tx.t("text.height"), &mut f.text.height_mm, tf::MIN_H, 10000.0, 0.5, "");
                check(ui, tx.t("tf.repeat"), &mut f.o.repeat);
            }
            num(ui, tx.t("tf.margin"), &mut f.o.margin, 0.0, 1000.0, 0.5, "");
            num(ui, tx.t("text.lineSpacing"), &mut f.o.spacing, 50.0, 1000.0, 5.0, "");
            pick(ui, tx, "tf-align", tx.t("tf.align"), &mut f.o.align, &tf::ALIGNS, "tf.align.");
            if has_outline {
                check(ui, tx.t("tf.delete"), &mut f.del);
            }
        });
        muted(ui, tx.t(if has_outline { "tf.hint" } else { "tf.editHint" }));
        info(ui, status.0, status.1);
    })
}

/// Sperrzone? (isKeepOut in keepOut.ts)
fn ko_is(s: &Value) -> bool {
    crate::shapes::truthy(s.get("keepOut"))
}

/// Startwerte (keeph.rs): ist die erste gewählte Form schon eine Zone, ihre Werte (keepValues); sonst die zuletzt
/// übernommenen, sonst die gemerkten der App (beide endliche Zahlen), sonst 15 / 5
fn ko_start(first: &Value, last: Option<(f64, f64)>, stored: Option<&Value>) -> (f64, f64) {
    if ko_is(first) {
        let k = first.get("keepOut");
        return crate::keepout::keep_values(k.and_then(|k| k.get("height")), k.and_then(|k| k.get("margin")));
    }
    if let Some(l) = last {
        return l;
    }
    let fin = |k: &str| stored.and_then(|d| d.get(k)).and_then(Value::as_f64).filter(|v| v.is_finite());
    match (fin("height"), fin("margin")) {
        (Some(h), Some(m)) => (h, m),
        _ => (crate::keepout::KEEP_HEIGHT, crate::keepout::KEEP_MARGIN),
    }
}

/// Zonen setzen (Some(Höhe, Luft)) oder wieder normale Formen (None); Meldung ko.applied / ko.removed
fn ko_apply(shapes: &mut [Value], ids: &[Value], v: Option<(f64, f64)>) -> Vec<Msg> {
    let want = crate::editcmd::id_set(ids);
    for s in shapes.iter_mut().filter(|s| want.contains(&s["id"])) {
        let Some(o) = s.as_object_mut() else { continue };
        match v {
            Some((h, m)) => {
                o.insert("keepOut".into(), serde_json::json!({ "height": h, "margin": m }));
            }
            None => {
                o.remove("keepOut");
            }
        }
    }
    let n = ids.len().to_string();
    match v {
        Some((h, m)) => vec![Msg { key: "ko.applied".into(), vars: vec![("n", n), ("z", crate::jsmath::to_fixed(h + m, 1))] }],
        None => vec![Msg { key: "ko.removed".into(), vars: vec![("n", n)] }],
    }
}

#[derive(Debug, PartialEq)]
enum KoAct {
    Apply,
    Remove,
}

/// Fenster der Sperrzone (keepw.rs): Höhe, Luft, sichere Höhe; Abbrechen, „wieder normal“ (nur wenn schon eine Zone dabei
/// ist), übernehmen. Antwort: (Aktion, schließen)
fn keep_out_ui(ctx: &egui::Context, tx: &Texts, k: &mut KoWin) -> (Option<KoAct>, bool) {
    let (mut open, mut act, mut shut) = (true, None, false);
    let before = (k.h.clone(), k.m.clone());
    crate::theme::window(tx.t("ko.title")).id(egui::Id::unique(("edwin2", "keepOut"))).open(&mut open).default_width(440.0).resizable(false).collapsible(false).show(ctx, |ui| {
        muted(ui, crate::texts::plain(&tx.t("ko.hint")));
        grid(ui, "keepOut", |ui| {
            for (key, v) in [("ko.height", &mut k.h), ("ko.margin", &mut k.m)] {
                ui.label(tx.t(key));
                ui.horizontal(|ui| {
                    let r = ui.add(crate::theme::line(v).desired_width(80.0));
                    crate::calcnum::leave(v, &r);
                    ui.label("mm");
                });
                ui.end_row();
            }
        });
        let (a, b) = (crate::calcnum::typed(&k.h), crate::calcnum::typed(&k.m));
        if k.bad {
            info(ui, tx.t("ko.bad"), true);
        } else if a.is_finite() && b.is_finite() {
            muted(ui, tx.tv("ko.safe", &[("z", crate::jsmath::to_fixed(a + b, 1))]));
        }
        let mut remove = false;
        let (no, yes) = crate::pagelook::footer(ui, &tx.t("ko.cancel"), &format!("✓ {}", tx.t("ko.apply")), true, |ui| {
            remove = k.any_on && ui.button(tx.t("ko.remove")).clicked();
        });
        shut = no;
        act = if yes { Some(KoAct::Apply) } else if remove { Some(KoAct::Remove) } else { None };
    });
    if (k.h.clone(), k.m.clone()) != before {
        k.bad = false;
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (act, !open || shut || esc)
}

/// `size` = Größe der Auswahl in mm (ohne Auswahl kein „Teilen“)
fn tiles_ui(ctx: &egui::Context, tx: &Texts, o: &mut TileOpts, bed: [f64; 2], size: Option<(f64, f64)>) -> (bool, bool) {
    let (sw, sh) = size.unwrap_or((0.0, 0.0));
    let (w, h) = o.size(bed);
    let (c, r) = e2::tile_grid(sw, sh, w, h);
    let js = crate::jsmath::js_num;
    let desc = tx.tv("tile.desc", &[("w", crate::jsmath::to_fixed(sw, 1)), ("h", crate::jsmath::to_fixed(sh, 1))]);
    let count = tx.tv("tile.info", &[("c", js(c)), ("r", js(r)), ("n", js(c * r))]);
    let use_bed = tx.tv("tile.useBed", &[("w", js(bed[0])), ("h", js(bed[1]))]);
    window(ctx, tx.t("tile.title"), "tiles", tx.t("tile.run"), size.is_some(), tx.t("dlg.cancel"), |ui| {
        muted(ui, desc);
        grid(ui, "tiles", |ui| {
            num(ui, tx.t("tile.w"), &mut o.w, 5.0, 100000.0, 1.0, "");
            num(ui, tx.t("tile.h"), &mut o.h, 5.0, 100000.0, 1.0, "");
        });
        if ui.button(use_bed).clicked() {
            o.w = bed[0];
            o.h = bed[1];
        }
        grid(ui, "tiles2", |ui| {
            check(ui, tx.t("tile.beds"), &mut o.beds);
            check(ui, tx.t("tile.marks"), &mut o.marks);
        });
        ui.label(count);
    })
}

/// Kacheln 2, 3 … (Kennungen) je auf ein neues Bett (moveToBed(ids, addBed()) der App); true = etwas verschoben
pub(crate) fn tiles_to_beds(p: &mut crate::project::Project, to_beds: &[Vec<Value>]) -> bool {
    for ids in to_beds {
        let target = p.add_bed();
        let ids = crate::editcmd::id_set(ids);
        let idx: Vec<usize> = p.shapes().iter().enumerate().filter(|(_, s)| ids.contains(&s["id"])).map(|(i, _)| i).collect();
        p.move_to_bed(&idx, target);
    }
    !to_beds.is_empty()
}

/// Texte, die diese Fenster und Befehle brauchen (Test: in jeder Sprache vorhanden)
#[cfg(test)]
pub const KEYS_USED2: &[&str] = &[
    "heal.title", "heal.scopeSel", "heal.scopeAll", "heal.tol", "heal.hint", "heal.run", "heal.close", "heal.badTol", "heal.done", "heal.left",
    "stb.title", "stb.run", "stb.hint", "stb.outer", "stb.outer.part", "stb.outer.cutout", "stb.width", "stb.count", "stb.auto", "stb.angle",
    "stb.none", "stb.info", "stb.infoLoose", "stb.done", "stb.needTwo", "topath.title", "topath.select", "topath.offset", "topath.spacing",
    "topath.distance", "topath.anchor", "topath.anchor.start", "topath.anchor.center", "topath.anchor.end", "topath.side",
    "topath.side.above", "topath.side.below", "topath.flip", "topath.deleteCurve", "topath.editHint", "topath.run", "topath.info",
    "topath.overflow", "topath.empty", "topath.done", "text.placeholder", "text.font", "text.height", "text.bold", "text.italic",
    "text.fontMissing", "text.fontLoadError", "text.fontLoading", "nat.fontsMissing", "tile.title", "tile.desc", "tile.w", "tile.h",
    "tile.useBed", "tile.beds", "tile.marks", "tile.info", "tile.run", "tile.select", "tile.tooMany", "tile.doneBeds", "tile.done",
    "tile.imageRotated", "ops.empty", "dlg.cancel", "ko.title", "ko.hint", "ko.height", "ko.margin", "ko.safe", "ko.bad", "ko.apply",
    "ko.remove", "ko.cancel", "ko.selectFirst", "ko.applied", "ko.removed",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Kacheln auf eigene Betten: zusammen ein Schritt, Rückgängig bringt die ganze Zeichnung wieder
    #[test]
    fn tiles_on_beds_can_be_undone() {
        let mut t = crate::slots::tests::app();
        let a = &mut t.app;
        a.project = crate::project::Project::empty();
        a.project.bed = [300.0, 200.0];
        a.ed.reset();
        let k = crate::project::MM_TO_PX;
        let big = crate::edit::polyline(&mut 3, &crate::shapes::make_rect_points(0.0, 0.0, 250.0 * k, 80.0 * k, 0.0), true, "outside");
        a.ed.add(&mut a.project, vec![big]);
        let before = a.project.beds.clone();
        a.tiles_run(&TileOpts { w: 100.0, h: 100.0, beds: true, marks: true });
        let after = a.project.beds.clone();
        assert_eq!((after.len(), a.ed.pos, a.ed.steps().len()), (3, 2, 2));
        a.history_to(1);
        assert_eq!(a.project.beds, before);
        a.history_to(2);
        assert_eq!(a.project.beds, after);
    }

    #[test]
    fn every_language_has_the_texts_of_part_two() {
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            let missing: Vec<&str> = KEYS_USED2.iter().copied().filter(|k| !t.has(k)).collect();
            assert!(missing.is_empty(), "{l}: {missing:?}");
            for n in WORKS2 {
                assert!(t.has(&format!("tip.cmd.{n}")), "{l}: tip.cmd.{n}");
            }
        }
    }

    /// alle vier Fenster einmal ohne Bildschirm zeichnen: keine Panik, Werte bleiben, Vorschau steht bereit
    #[test]
    fn the_four_windows_draw() {
        use serde_json::json;
        let tx = Texts::new("de");
        let ctx = egui::Context::default();
        let frame = |f: &mut dyn FnMut(&egui::Context)| {
            for _ in 0..2 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| f(ui.ctx()));
            }
        };
        let mut h = HealWin { ids: vec![json!("a")], from_sel: false, locked: false, result: "x".into() };
        let mut tol = 0.1;
        frame(&mut |c| assert_eq!(heal_ui(c, &tx, &mut h, &mut tol), (false, false)));
        let sq = |x: f64, a: f64| vec![[x, x], [x + a, x], [x + a, x + a], [x, x + a]];
        let loops = vec![sq(0.0, 100.0), sq(20.0, 60.0), sq(40.0, 20.0)];
        let mut sw = StbWin { src: StbSrc { ids: vec![], loops }, o: StbOpts::default(), res: Latest::default() };
        frame(&mut |c| {
            stencil_ui(c, &tx, &mut sw);
        });
        assert_eq!(sw.res.value().map(|r| r.res["cutouts"].as_array().map(|a| a.len())), Some(Some(1)));
        let mut line = json!({ "id": "c", "type": "polyline", "points": [{ "x": 0, "y": 0 }, { "x": 200, "y": 0 }], "closed": false });
        crate::shapes::update_polyline_bounds(&mut line);
        let init = e2::tp_from_selection(&[line], &[0].into_iter().collect()).unwrap();
        let mut f = TpFields::of(&init);
        f.font = crate::singleline::SINGLE_LINE_FONT.into();
        let mut tw = TpWin { f, init, glyphs: None, laid: None, err: None };
        frame(&mut |c| assert_eq!(tp_ui(c, &tx, &mut tw), (false, false)));
        assert!(tw.laid.as_ref().is_some_and(|l| !l.1["loops"].as_array().unwrap().is_empty()));
        let mut o = TileOpts { w: 100.0, h: 100.0, beds: true, marks: true };
        frame(&mut |c| assert_eq!(tiles_ui(c, &tx, &mut o, [300.0, 200.0], Some((150.0, 50.0))), (false, false)));
        assert_eq!((o.w, o.h), (100.0, 100.0));
        let mut k = KoWin { ids: vec![json!("a")], h: "15".into(), m: "5".into(), any_on: true, bad: false };
        frame(&mut |c| assert_eq!(keep_out_ui(c, &tx, &mut k), (None, false)));
    }

    /// Sperrzone wie keeph.rs: Startwerte, setzen, wieder normal, Meldungen
    #[test]
    fn keep_out_zones_like_the_app() {
        use serde_json::json;
        let plain = json!({ "id": "a", "type": "rect", "x": 0, "y": 0, "w": 10, "h": 10 });
        let zone = json!({ "id": "b", "type": "circle", "x": 0, "y": 0, "w": 5, "h": 5, "keepOut": { "height": 30, "margin": -2 } });
        assert_eq!(ko_start(&plain, None, None), (15.0, 5.0));
        assert_eq!(ko_start(&plain, None, Some(&json!({ "height": 22, "margin": 3 }))), (22.0, 3.0));
        assert_eq!(ko_start(&plain, None, Some(&json!({ "height": 22, "margin": "3" }))), (15.0, 5.0));
        assert_eq!(ko_start(&plain, Some((40.0, 1.0)), Some(&json!({ "height": 22, "margin": 3 }))), (40.0, 1.0));
        // schon eine Zone: ihre Werte, abgesichert (Luft negativ → 5)
        assert_eq!(ko_start(&zone, Some((40.0, 1.0)), None), (30.0, 5.0));
        assert_eq!(ko_start(&json!({ "keepOut": true }), None, None), (15.0, 5.0));
        let mut shapes = vec![plain.clone(), zone.clone(), json!({ "id": "c", "type": "rect" })];
        let m = ko_apply(&mut shapes, &[json!("a"), json!("b")], Some((12.0, 3.25)));
        assert_eq!(shapes[0]["keepOut"], json!({ "height": 12.0, "margin": 3.25 }));
        assert_eq!(shapes[1]["keepOut"], json!({ "height": 12.0, "margin": 3.25 }));
        assert!(shapes[2].get("keepOut").is_none());
        assert_eq!(m, vec![Msg { key: "ko.applied".into(), vars: vec![("n", "2".into()), ("z", "15.3".into())] }]);
        let m = ko_apply(&mut shapes, &[json!("b")], None);
        assert!(shapes[1].get("keepOut").is_none() && shapes[0].get("keepOut").is_some());
        assert_eq!(m[0].key, "ko.removed");
    }
}
