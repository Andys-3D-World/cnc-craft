//! FENSTER DER BEARBEITEN-BEFEHLE im Probestück: Werte wie in den Fenstern der App (src-ui/cmdw.rs, edtools.rs,
//! fixw.rs), gerechnet in editcmd.rs. Befehle ohne Fenster laufen sofort. Klicks in die Zeichnung (Startpunkt, Seite beim
//! Versatz, Bezugspunkt, Strecken) fängt `edit_pick` ab, bevor das Werkzeug sie bekommt. Jede Ausführung ist genau ein
//! Rückgängig-Schritt; danach ist das Ergebnis ausgewählt wie in der App.
use crate::edit::SelKey;
use crate::editcmd::{self as ec, Msg, Sel};
use crate::gens::{check, num, pick};
use crate::latest::memo;
use crate::project::MM_TO_PX;
use crate::shapes::Pt;
use crate::texts::Texts;
use crate::{theme, App};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Befehle, die das Probestück hiermit kann (shell.rs: works() und command())
pub const WORKS: &[&str] = &[
    "boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore", "joinLines", "explode", "simplify", "dedupe", "reverseDir",
    "cutStart", "distributeH", "distributeV", "selectOpen", "selectSameLayer", "selectSameSize", "offset", "fillet", "dogbone", "thickness",
    "array", "copiesOnPath", "patternFill", "perforate", "shear", "scaleRef", "stretch", "splitParts", "centerFix", "heal", "stencilBridge",
    "textOnPath", "textInShape", "warp", "tiles", "keepOut", "relief", "longBoard", "seamSplit", "stlExport", "view3d", "autoModes", "centreLine",
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pick {
    CutStart,
    OffsetSide,
    ScaleBase,
    ArrayCenter,
    /// Strecken: 0 = erste Ecke, 1 = zweite Ecke, 2 = Basispunkt, 3 = Zielpunkt
    Stretch(usize),
}

/// Zustand der Fenster (Startwerte wie in der App; gemerkt werden sie in edstore.rs)
pub struct EdWin {
    open: Option<&'static str>,
    pick: Option<Pick>,
    pub(crate) simplify_tol: f64,
    pub(crate) dedupe_tol: f64,
    off_d: f64,
    off_dir: String,
    off_side: String,
    off_del: bool,
    off_ids: Vec<Value>,
    off_keep: bool,
    pub(crate) fil_r: f64,
    pub(crate) fil_kind: String,
    pub(crate) bone: ec::BoneOpts,
    pub(crate) thick: ec::ThickOpts,
    guess: Option<f64>,
    pub(crate) arr: ec::ArrayOpts,
    /// Muster bleibt änderbar (patterns.rs)
    pub(crate) arr_live: bool,
    pub(crate) pc: (f64, bool, bool),
    /// Kopien auf der Strecke bleiben änderbar (patterns.rs)
    pub(crate) pc_live: bool,
    pub(crate) pat: (f64, f64, bool, bool),
    pub(crate) perf: (f64, f64),
    shear: (f64, f64),
    scale_f: f64,
    scale_base: Option<Pt>,
    stretch: Vec<Pt>,
    /// Startpunkt-Fenster: je Form Kennung, Richtung, Startpunkt; Auswahlfelder für geschlossene/offene
    cut: Vec<(Value, Option<String>, Option<f64>)>,
    cut_closed: String,
    cut_open: String,
    /// Fenster aus editwin2.rs (Vektoren schließen, Stege, Text auf Pfad, Kacheln)
    pub(crate) more: crate::editwin2::EdWin2,
    /// Lange Platte (longwin.rs)
    pub(crate) long: crate::longwin::LongWin,
    /// Großes Teil teilen (seamwin.rs)
    pub(crate) seam: crate::seamwin::SeamWin,
}

impl EdWin {
    pub fn new() -> Self {
        EdWin {
            open: None,
            pick: None,
            simplify_tol: 0.05,
            dedupe_tol: 0.01,
            off_d: 2.0,
            off_dir: "out".into(),
            off_side: "sidePick".into(),
            off_del: false,
            off_ids: Vec::new(),
            off_keep: false,
            fil_r: 3.0,
            fil_kind: "Round".into(),
            bone: ec::BoneOpts { kind: "dogbone".into(), tside: "long".into(), radius: 1.5, extra: 0.05, max_angle: 100.0, min_edge: 0.5 },
            thick: ec::ThickOpts { from: 3.0, to: 3.6, tol: 0.25, slots: true, tabs: true, holes: true, scale: 100.0, kerf: 0.0 },
            guess: None,
            arr: ec::ArrayOpts {
                kind: "grid".into(),
                cols: 3.0,
                rows: 2.0,
                spacing: "gap".into(),
                gap_x: 5.0,
                gap_y: 5.0,
                count: 6.0,
                total: 360.0,
                rotate: true,
                cx: 0.0,
                cy: 0.0,
            },
            arr_live: true,
            pc: (8.0, true, true),
            pc_live: true,
            pat: (3.0, 3.0, false, false),
            perf: (5.0, 1.0),
            shear: (15.0, 0.0),
            scale_f: 2.0,
            scale_base: None,
            stretch: Vec::new(),
            cut: Vec::new(),
            cut_closed: "auto".into(),
            cut_open: "auto".into(),
            more: crate::editwin2::EdWin2::new(),
            long: Default::default(),
            seam: Default::default(),
        }
    }

    /// eigenes Fenster und Klicken beenden (ein Fenster aus editwin2.rs geht auf)
    pub(crate) fn open_none(&mut self) {
        self.open = None;
        self.pick = None;
    }
}

/// Fenster im Stil der App: Inhalt, unten „✓ …“ und „Abbrechen“. Antwort: (ausführen, schließen)
fn window(ctx: &egui::Context, tx: &Texts, title: &str, run_key: &str, can_run: bool, body: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    window_of(ctx, tx, run_key, title, run_key, can_run, body)
}
/// … mit eigener Kennung, wenn zwei Fenster denselben Knopf haben (winhelp.rs)
fn window_of(ctx: &egui::Context, tx: &Texts, id: &str, title: &str, run_key: &str, can_run: bool, body: impl FnOnce(&mut egui::Ui)) -> (bool, bool) {
    let (mut open, mut run, mut close) = (true, false, false);
    crate::theme::window(title).id(egui::Id::unique(("edwin", id))).open(&mut open).default_width(400.0).resizable(false).collapsible(false).show(ctx, |ui| {
        body(ui);
        let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t(run_key)), can_run, |_| {});
        if k {
            run = true;
        }
        if c {
            close = true;
        }
    });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
    (run, !open || close || esc)
}
fn muted(ui: &mut egui::Ui, s: String) {
    ui.label(RichText::new(s).color(theme::MUTED));
}
fn warn(ui: &mut egui::Ui, s: String) {
    ui.label(RichText::new(s).color(theme::WARNING));
}
fn grid(ui: &mut egui::Ui, id: &str, f: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(("edwin-grid", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, f);
}
fn mm_s(v: f64) -> String {
    crate::jsmath::js_num(v)
}

impl App {
    /// Meldungen ins Protokoll
    pub(crate) fn edit_log(&mut self, msgs: Vec<Msg>) {
        for m in msgs {
            let s = self.tx.tv(&m.key, &m.vars);
            self.log(s);
        }
    }

    /// eine Änderung als ein Rückgängig-Schritt, danach neu zeichnen und melden
    pub(crate) fn edit_run(&mut self, f: impl FnOnce(&mut Vec<Value>, &mut Sel, &mut u64) -> Vec<Msg>) {
        let mut out = Vec::new();
        self.ed.change(&mut self.project, |s, sel, seed| out = f(s, sel, seed));
        self.refresh(false);
        self.edit_log(out);
    }

    /// Befehl aus Leiste oder Liste; false = nicht von hier
    pub fn edit_command(&mut self, name: &str) -> bool {
        let Some(name) = WORKS.iter().copied().find(|n| *n == name) else { return false };
        if name == "longBoard" {
            self.long_open();
            return true;
        }
        if name == "seamSplit" {
            self.seam_open();
            return true;
        }
        if crate::editwin2::WORKS2.contains(&name) {
            self.edw.open_none();
            return self.edit2_command(name);
        }
        let ctx = ec::Ctx::of(&self.project);
        self.edw.pick = None;
        self.edw.more.open = None;
        match name {
            "boolUnion" => self.edit_later(name, move |s, sel, seed| ec::combine(s, sel, seed, "union")),
            "boolSubtract" => self.edit_later(name, move |s, sel, seed| ec::combine(s, sel, seed, "subtract")),
            "boolIntersect" => self.edit_later(name, move |s, sel, seed| ec::combine(s, sel, seed, "intersect")),
            "splitByLine" => self.edit_later(name, ec::split_by_line),
            "weldScore" => self.edit_later(name, move |s, sel, seed| ec::weld_score(s, sel, seed, &ctx)),
            "joinLines" => self.edit_later(name, ec::join_lines),
            "explode" => self.edit_later(name, ec::explode),
            "reverseDir" => self.edit_run(|s, sel, _| ec::reverse_dir(s, sel, &ctx)),
            "distributeH" => self.edit_run(|s, sel, _| ec::distribute(s, sel, true)),
            "distributeV" => self.edit_run(|s, sel, _| ec::distribute(s, sel, false)),
            "selectOpen" => self.edit_run(|s, sel, _| ec::select_open(s, sel)),
            "autoModes" => self.edit_run(|s, sel, _| crate::automode::apply(s, sel)),
            "centreLine" => self.edit_later(name, crate::centrecmd::apply),
            "selectSameLayer" => self.edit_run(|s, sel, _| ec::select_same_layer(s, sel, &ctx)),
            "selectSameSize" => self.edit_run(|s, sel, _| ec::select_same_size(s, sel)),
            "splitParts" => self.edit_later(name, move |s, sel, seed| ec::split_parts(s, sel, seed)),
            "centerFix" => self.edit_run(|s, sel, _| ec::center_fix(s, sel)),
            // Relief aus den gewählten geschlossenen Formen (reliefwin.rs)
            "relief" => {
                self.edw.open = None;
                self.relief_from_selection();
            }
            // STL für den 3D-Druck (stlexport.rs)
            "stlExport" => {
                self.edw.open = None;
                self.stl_export_open();
            }
            // 3D-Ansicht „So sieht es aus“ (view3dwin.rs)
            "view3d" => self.v3d_open("auto"),
            "stretch" => {
                self.edw.open = None;
                self.edw.stretch.clear();
                self.edw.pick = Some(Pick::Stretch(0));
                self.log(self.tx.t("cl.stretch1"));
            }
            _ => self.edit_open(name),
        }
        true
    }

    /// Fenster öffnen, wenn die Auswahl passt (sonst Hinweis wie in der App)
    fn edit_open(&mut self, name: &'static str) {
        let shapes = self.project.shapes();
        let sel = &self.ed.sel;
        let has_sel = !sel.is_empty();
        let refuse = match name {
            "simplify" => ec::simplify_list(shapes, sel).is_empty().then_some("simplify.select"),
            "dedupe" => (ec::dedupe_scope(shapes, sel).len() < 2).then_some("dedupe.needTwo"),
            "cutStart" => ec::cut_list(shapes, sel).is_empty().then_some("cut.select"),
            "offset" => {
                let any = sel.iter().any(|&i| crate::shapes::is_closed_shape(&shapes[i]) || ec::is_open_line(&shapes[i]));
                (!any).then_some("offset.selectFirst")
            }
            "fillet" => ec::fillet_list(shapes, sel).is_empty().then_some("ops.filletSelect"),
            "dogbone" => ec::fix_source(shapes, sel).is_none().then_some("bone.none"),
            "thickness" => ec::fix_source(shapes, sel).is_none().then_some("thick.none"),
            "array" => (!has_sel).then_some("array.selectFirst"),
            "copiesOnPath" => ec::path_and_parts(shapes, sel).is_none().then_some("pathcopy.selectFirst"),
            "patternFill" => (sel.len() < 2).then_some("pat.select"),
            "perforate" => ec::perforate_list(shapes, sel).is_empty().then_some("perf.selectFirst"),
            "shear" => ec::shear_list(shapes, sel).is_empty().then_some("shear.select"),
            "scaleRef" => (!has_sel).then_some("cl.selectFirst"),
            _ => None,
        };
        if let Some(k) = refuse {
            self.log(self.tx.t(k));
            return;
        }
        self.ed_recall(name);
        let shapes = self.project.shapes();
        let sel = &self.ed.sel;
        match name {
            "cutStart" => {
                let list = ec::cut_list(shapes, sel);
                self.edw.cut = list.iter().map(|&i| (shapes[i]["id"].clone(), ec::cut_dir_of(&shapes[i]), ec::cut_start_of(&shapes[i]))).collect();
                let first = |closed: bool| {
                    list.iter().find(|&&i| ec::first_closed(&shapes[i]) == closed).and_then(|&i| ec::cut_dir_of(&shapes[i])).unwrap_or_else(|| "auto".into())
                };
                self.edw.cut_closed = first(true);
                self.edw.cut_open = first(false);
                self.edw.pick = Some(Pick::CutStart);
            }
            "thickness" => {
                let src = ec::fix_source(shapes, sel).unwrap_or_default();
                self.edw.guess = ec::guess_thickness(shapes, &src);
            }
            "array" => {
                if let Some((x, y)) = ec::array_center(shapes, sel) {
                    self.edw.arr.cx = x;
                    self.edw.arr.cy = y;
                }
            }
            "scaleRef" => self.edw.scale_base = None,
            _ => {}
        }
        self.edw.open = Some(name);
    }

    /// das offene Fenster zeichnen und ausführen
    pub fn edit_windows(&mut self, ctx: &egui::Context) {
        self.edit2_windows(ctx);
        self.long_window(ctx);
        self.lathe_window(ctx);
        self.plot_frame(ctx);
        self.seam_window(ctx);
        self.v3d_window(ctx);
        let Some(name) = self.edw.open else { return };
        let ec_ctx = ec::Ctx::of(&self.project);
        let k = &self.ed.key(&self.project);
        let (run, close) = {
            let (w, tx, shapes, sel) = (&mut self.edw, &self.tx, self.project.shapes(), &self.ed.sel);
            match name {
                "simplify" => win_simplify(ctx, tx, w, shapes, sel, k),
                "dedupe" => win_dedupe(ctx, tx, w, shapes, sel, k),
                "cutStart" => win_cut(ctx, tx, w, shapes, ec_ctx.machine, k),
                "offset" => win_offset(ctx, tx, w, shapes, sel),
                "fillet" => win_fillet(ctx, tx, w, shapes, sel, k),
                "dogbone" => win_dogbone(ctx, tx, w, shapes, sel, k),
                "thickness" => win_thickness(ctx, tx, w, shapes, sel, k),
                "array" => win_array(ctx, tx, w, shapes, sel, k),
                "copiesOnPath" => win_path_copies(ctx, tx, w, shapes, sel, k),
                "patternFill" => win_pattern(ctx, tx, w, sel),
                "perforate" => win_perforate(ctx, tx, w, shapes, sel, k),
                "shear" => win_shear(ctx, tx, w, shapes, sel, k),
                "scaleRef" => win_scale(ctx, tx, w, shapes, sel),
                _ => (false, true),
            }
        };
        if run {
            self.edit_apply(name);
        }
        if run || close {
            self.edw.open = None;
            if matches!(self.edw.pick, Some(Pick::CutStart | Pick::ScaleBase | Pick::ArrayCenter)) {
                self.edw.pick = None;
            }
        }
    }

    /// „✓“ im Fenster
    fn edit_apply(&mut self, name: &str) {
        self.ed_remember(name);
        let w = &self.edw;
        match name {
            "simplify" => {
                let tol = w.simplify_tol;
                self.edit_later(name, move |s, sel, _| ec::simplify(s, sel, tol));
            }
            "dedupe" => {
                let tol = w.dedupe_tol;
                self.edit_later(name, move |s, sel, seed| ec::dedupe(s, sel, seed, tol));
            }
            "cutStart" => {
                let set = w.cut.clone();
                self.edit_run(|s, _, _| ec::apply_cut(s, &set));
            }
            "offset" => {
                let (d, dir, del, both) = (w.off_d, w.off_dir.clone(), w.off_del, w.off_side == "sideBoth");
                let shapes = self.project.shapes();
                let has_closed = self.ed.sel.iter().any(|&i| crate::shapes::is_closed_shape(&shapes[i]));
                let open: Vec<Value> = self.ed.sel.iter().filter(|&&i| ec::is_open_line(&shapes[i])).map(|&i| shapes[i]["id"].clone()).collect();
                let ids = open.clone();
                self.edit_run(|s, sel, seed| {
                    let mut m = Vec::new();
                    if has_closed {
                        m.extend(ec::offset_closed(s, sel, seed, d, &dir, del));
                    }
                    if !ids.is_empty() && both {
                        m.extend(ec::offset_open(s, sel, seed, &ids, d, None, del, has_closed));
                    }
                    m
                });
                if !open.is_empty() && !both {
                    self.edw.off_ids = open;
                    self.edw.off_keep = has_closed;
                    self.edw.pick = Some(Pick::OffsetSide);
                    self.log(self.tx.t("offset.pickSide"));
                }
            }
            "fillet" => {
                let (r, chamfer) = (w.fil_r, w.fil_kind == "Chamfer");
                self.edit_later(name, move |s, sel, _| ec::fillet(s, sel, r, chamfer));
            }
            "dogbone" => {
                let o = w.bone.clone();
                self.edit_later(name, move |s, sel, _| ec::dogbone(s, sel, &o));
            }
            "thickness" => {
                let o = w.thick.clone();
                self.edit_later(name, move |s, sel, _| ec::thickness(s, sel, &o));
            }
            "array" => {
                let o = w.arr.clone();
                if w.arr_live {
                    self.edit_later(name, move |s, sel, seed| crate::patterns::create(s, sel, seed, &o));
                } else {
                    self.edit_later(name, move |s, sel, seed| ec::array(s, sel, seed, &o));
                }
            }
            "copiesOnPath" => {
                let (n, rot, rem) = w.pc;
                if w.pc_live {
                    self.edit_later(name, move |s, sel, seed| crate::patterns::create_path(s, sel, seed, n, rot, rem));
                } else {
                    self.edit_later(name, move |s, sel, seed| ec::copies_on_path(s, sel, seed, n, rot, rem));
                }
            }
            "patternFill" => {
                let (gx, gy, brick, clip) = w.pat;
                self.edit_later(name, move |s, sel, seed| ec::pattern(s, sel, seed, gx, gy, brick, clip));
            }
            "perforate" => {
                let (cut, gap) = w.perf;
                self.edit_later(name, move |s, sel, seed| ec::perforate(s, sel, seed, cut, gap));
            }
            "shear" => {
                let (x, y) = w.shear;
                self.edit_run(|s, sel, _| ec::shear(s, sel, x, y));
            }
            "scaleRef" => {
                let f = w.scale_f;
                let base = w.scale_base.or_else(|| self.ed.bounds(&self.project).map(|b| Pt { x: (b.min_x + b.max_x) / 2.0, y: (b.min_y + b.max_y) / 2.0 }));
                if let Some(base) = base {
                    self.edit_run(|s, sel, _| ec::scale(s, sel, base, f));
                }
            }
            _ => {}
        }
    }

    /// Klick in die Zeichnung, solange ein Befehl einen Punkt braucht. true = der Klick gehört dem Befehl
    pub fn edit_pick(&mut self, ui: &egui::Ui, resp: &egui::Response, vr: Rect, tol: f64) -> bool {
        let Some(pk) = self.edw.pick else { return false };
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.ctx().egui_wants_keyboard_input() {
            self.edw.pick = None;
            if matches!(pk, Pick::Stretch(_) | Pick::OffsetSide) {
                self.log(self.tx.t("cl.cancelled"));
            }
            return true;
        }
        let world = |me: &App, p: egui::Pos2| {
            let a = me.view.to_world(vr, p);
            Pt { x: a[0], y: a[1] }
        };
        let hover = resp.hover_pos().map(|p| world(self, p));
        self.pick_preview(ui, vr, pk, hover);
        if resp.clicked_by(egui::PointerButton::Primary) {
            if let Some(p) = resp.interact_pointer_pos() {
                let at = world(self, p);
                self.pick_at(pk, at, tol);
            }
        }
        true
    }

    fn pick_at(&mut self, pk: Pick, at: Pt, tol: f64) {
        match pk {
            Pick::CutStart => {
                let shapes = self.project.shapes();
                let places = ec::places(shapes);
                let list: Vec<usize> = self.edw.cut.iter().filter_map(|(id, _, _)| places.get(id).copied()).collect();
                // wie screenDist(14) in der App: 14 Bildschirm-Pixel (tol sind 6)
                match ec::cut_click(shapes, &list, at, tol * 14.0 / 6.0) {
                    Some((i, hit)) => {
                        let id = shapes[i]["id"].clone();
                        if let Some(e) = self.edw.cut.iter_mut().find(|e| e.0 == id) {
                            match hit {
                                ec::CutPick::Start(f) => e.2 = Some(f),
                                ec::CutPick::Dir(d) => e.1 = Some(d.to_string()),
                            }
                        }
                    }
                    None => self.log(self.tx.t("cut.missed")),
                }
            }
            Pick::OffsetSide => {
                self.edw.pick = None;
                let (ids, d, del, keep) = (self.edw.off_ids.clone(), self.edw.off_d, self.edw.off_del, self.edw.off_keep);
                self.edit_run(|s, sel, seed| ec::offset_open(s, sel, seed, &ids, d, Some(at), del, keep));
            }
            Pick::ScaleBase => {
                self.edw.scale_base = Some(at);
                self.edw.pick = None;
            }
            Pick::ArrayCenter => {
                self.edw.arr.cx = at.x / MM_TO_PX;
                self.edw.arr.cy = at.y / MM_TO_PX;
                self.edw.pick = None;
            }
            Pick::Stretch(k) => {
                self.edw.stretch.truncate(k);
                self.edw.stretch.push(at);
                if k < 3 {
                    self.edw.pick = Some(Pick::Stretch(k + 1));
                    let next = ["cl.stretch2", "cl.base", "cl.target"][k];
                    self.log(self.tx.t(next));
                } else {
                    self.edw.pick = None;
                    let p = self.edw.stretch.clone();
                    self.edit_run(|s, _, _| ec::stretch(s, p[0], p[1], p[3].x - p[2].x, p[3].y - p[2].y));
                }
            }
        }
    }

    /// Vorschau beim Klicken: Rahmen beim Strecken, Parallele beim Versatz, Startpunkte
    fn pick_preview(&self, ui: &egui::Ui, vr: Rect, pk: Pick, hover: Option<Pt>) {
        let p = ui.painter_at(vr);
        let scr = |q: Pt| self.view.to_screen(vr, q.x as f32, q.y as f32);
        let yellow = Color32::from_rgb(0xff, 0xd1, 0x66);
        match pk {
            Pick::Stretch(k) => {
                let pts = &self.edw.stretch;
                if k == 1 {
                    if let Some(h) = hover {
                        p.rect_stroke(Rect::from_two_pos(scr(pts[0]), scr(h)), 0.0, Stroke::new(1.0, yellow), egui::StrokeKind::Middle);
                    }
                } else if k >= 2 {
                    p.rect_stroke(Rect::from_two_pos(scr(pts[0]), scr(pts[1])), 0.0, Stroke::new(1.0, yellow), egui::StrokeKind::Middle);
                    if let (3, Some(h)) = (k, hover) {
                        p.line_segment([scr(pts[2]), scr(h)], Stroke::new(1.0, yellow));
                    }
                }
            }
            Pick::OffsetSide => {
                if let Some(h) = hover {
                    for line in ec::offset_open_preview(self.project.shapes(), &self.edw.off_ids, self.edw.off_d, h) {
                        let l: Vec<egui::Pos2> = line.iter().map(|q| scr(*q)).collect();
                        p.add(egui::Shape::dashed_line(&l, Stroke::new(1.5, yellow), 6.0, 4.0));
                    }
                }
            }
            Pick::CutStart => {
                let shapes = self.project.shapes();
                if self.edw.cut.iter().all(|c| c.2.is_none()) {
                    return;
                }
                let at: HashMap<&Value, &Value> = shapes.iter().rev().map(|s| (&s["id"], s)).collect();
                for (id, _, start) in &self.edw.cut {
                    let (Some(f), Some(s)) = (start, at.get(id)) else { continue };
                    if let Some(q) = ec::start_point(s, *f) {
                        p.circle_stroke(scr(q), 5.0, Stroke::new(2.0, theme::SUCCESS));
                    }
                }
            }
            Pick::ScaleBase | Pick::ArrayCenter => {}
        }
    }
}

// ------------------------------------------------------------------ die Fenster

fn win_simplify(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let (n, (b, a)) = *memo("simplify", k, &w.simplify_tol, || (ec::simplify_list(shapes, sel).len(), ec::simplify_count(shapes, sel, w.simplify_tol)));
    let pct = if b > 0 { ((b - a) as f64 / b as f64 * 100.0).round() } else { 0.0 };
    let info = tx.tv("simplify.info", &[("before", b.to_string()), ("after", a.to_string()), ("pct", mm_s(pct))]);
    window(ctx, tx, &tx.t("simplify.title"), "simplify.run", n > 0, |ui| {
        muted(ui, tx.tv("simplify.scope", &[("n", n.to_string())]));
        grid(ui, "simplify", |ui| {
            num(ui, tx.t("simplify.tol"), &mut w.simplify_tol, 0.001, 10.0, 0.01, "");
        });
        ui.label(info);
        muted(ui, tx.t("simplify.hint"));
    })
}

fn win_dedupe(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let calc = memo("dedupe", k, &w.dedupe_tol, || (ec::dedupe_scope(shapes, sel).len(), ec::dedupe_count(shapes, sel, w.dedupe_tol)));
    let (scope, found) = (calc.0, &calc.1);
    window(ctx, tx, &tx.t("dedupe.title"), "dedupe.run", found.as_ref().is_ok_and(|(a, b)| a + b > 0), |ui| {
        muted(ui, tx.tv(if sel.is_empty() { "dedupe.scopeAll" } else { "dedupe.scopeSel" }, &[("n", scope.to_string())]));
        grid(ui, "dedupe", |ui| {
            num(ui, tx.t("dedupe.tol"), &mut w.dedupe_tol, 0.001, 5.0, 0.01, "");
        });
        match found {
            Ok((a, b)) if a + b > 0 => ui.label(tx.tv("dedupe.info", &[("n", a.to_string()), ("m", b.to_string())])),
            Ok(_) => ui.label(tx.t("dedupe.none")),
            Err(m) => ui.label(tx.tv(&m.key, &m.vars)),
        };
        muted(ui, tx.t("dedupe.hint"));
    })
}

fn win_cut(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], machine: &str, k: &SelKey) -> (bool, bool) {
    let closed: std::rc::Rc<HashSet<Value>> = memo("cutStart", k, &w.cut.len(), || {
        let at = ec::places(shapes);
        w.cut.iter().filter(|e| at.get(&e.0).is_some_and(|&i| ec::first_closed(&shapes[i]))).map(|e| e.0.clone()).collect()
    });
    let closed_of = |id: &Value| closed.contains(id);
    let any_closed = w.cut.iter().any(|e| closed_of(&e.0));
    let any_open = w.cut.iter().any(|e| !closed_of(&e.0));
    let n = w.cut.len();
    window(ctx, tx, &tx.t("cut.title"), "eng.apply", true, |ui| {
        muted(ui, tx.tv("cut.hint", &[("n", n.to_string())]));
        grid(ui, "cut", |ui| {
            if any_closed && pick(ui, tx, "cut-closed", tx.t("cut.dirClosed"), &mut w.cut_closed, &["auto", "cw", "ccw"], "cut.") {
                let v = (w.cut_closed != "auto").then(|| w.cut_closed.clone());
                for e in w.cut.iter_mut().filter(|e| closed_of(&e.0)) {
                    e.1 = v.clone();
                }
            }
            if any_open && pick(ui, tx, "cut-open", tx.t("cut.dirOpen"), &mut w.cut_open, &["auto", "forward", "reverse"], "cut.") {
                let v = (w.cut_open != "auto").then(|| w.cut_open.clone());
                for e in w.cut.iter_mut().filter(|e| !closed_of(&e.0)) {
                    e.1 = v.clone();
                }
            }
        });
        if ui.button(tx.t("cut.reset")).clicked() {
            for e in w.cut.iter_mut() {
                e.1 = None;
                e.2 = None;
            }
            w.cut_closed = "auto".into();
            w.cut_open = "auto".into();
        }
        muted(ui, tx.t(&format!("cut.rule.{machine}")));
    })
}

fn win_offset(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel) -> (bool, bool) {
    let has_closed = sel.iter().any(|&i| crate::shapes::is_closed_shape(&shapes[i]));
    let has_open = sel.iter().any(|&i| ec::is_open_line(&shapes[i]));
    window(ctx, tx, &tx.t("offset.title"), "offset.create", w.off_d > 0.0, |ui| {
        grid(ui, "offset", |ui| {
            num(ui, tx.t("offset.distance"), &mut w.off_d, 0.01, 1000.0, 0.1, "");
            if has_closed {
                pick(ui, tx, "off-dir", tx.t("offset.direction"), &mut w.off_dir, &["out", "in", "both"], "offset.");
            }
            if has_open {
                pick(ui, tx, "off-side", tx.t("offset.openLines"), &mut w.off_side, &["sidePick", "sideBoth"], "offset.");
            }
            check(ui, tx.t("offset.deleteOriginal"), &mut w.off_del);
        });
    })
}

fn win_fillet(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let n = *memo("fillet", k, &(), || ec::fillet_list(shapes, sel).len());
    window(ctx, tx, &tx.t("ops.filletTitle"), "ops.filletApply", w.fil_r > 0.0, |ui| {
        muted(ui, tx.tv("ops.filletDesc", &[("n", n.to_string())]));
        grid(ui, "fillet", |ui| {
            pick(ui, tx, "fil-kind", tx.t("ops.filletKind"), &mut w.fil_kind, &["Round", "Chamfer"], "ops.fillet");
            num(ui, tx.t("ops.filletRadius"), &mut w.fil_r, 0.01, 1000.0, 0.1, "");
        });
    })
}

fn win_dogbone(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let (n, (corners, tight)) = *memo("dogbone", k, &w.bone, || {
        let src = ec::fix_source(shapes, sel).unwrap_or_default();
        (src.len(), ec::dogbone_count(shapes, &src, &w.bone))
    });
    let desc = tx.tv(if sel.is_empty() { "bone.descAll" } else { "bone.descSel" }, &[("n", n.to_string())]);
    window(ctx, tx, &tx.t("bone.title"), "bone.apply", corners > 0, |ui| {
        muted(ui, desc);
        grid(ui, "bone", |ui| {
            pick(ui, tx, "bone-kind", tx.t("bone.kind"), &mut w.bone.kind, &["dogbone", "tbone"], "bone.kind.");
            if w.bone.kind == "tbone" {
                pick(ui, tx, "bone-tside", tx.t("bone.tside"), &mut w.bone.tside, &["long", "short"], "bone.tside.");
            }
            num(ui, tx.t("bone.radius"), &mut w.bone.radius, 0.0, 50.0, 0.05, "mm");
            num(ui, tx.t("bone.extra"), &mut w.bone.extra, 0.0, 5.0, 0.01, "mm");
            num(ui, tx.t("bone.maxAngle"), &mut w.bone.max_angle, 0.0, 180.0, 1.0, "°");
            num(ui, tx.t("bone.minEdge"), &mut w.bone.min_edge, 0.0, 100.0, 0.1, "mm");
        });
        let mut info = if corners > 0 { tx.tv("bone.info", &[("n", corners.to_string())]) } else { tx.t("bone.found0") };
        if tight > 0 {
            info += &format!(" {}", tx.tv("bone.tight", &[("n", tight.to_string())]));
        }
        ui.label(info);
        muted(ui, tx.t("bone.hint"));
    })
}

fn win_thickness(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let (n, res) = *memo("thickness", k, &w.thick, || {
        let src = ec::fix_source(shapes, sel).unwrap_or_default();
        (src.len(), ec::thickness_count(shapes, &src, &w.thick))
    });
    let desc = tx.tv(if sel.is_empty() { "thick.descAll" } else { "thick.descSel" }, &[("n", n.to_string())]);
    let guess = w.guess;
    window(ctx, tx, &tx.t("thick.title"), "thick.apply", res.is_some_and(|(_, nothing)| !nothing), |ui| {
        muted(ui, desc);
        grid(ui, "thick", |ui| {
            num(ui, tx.t("thick.from"), &mut w.thick.from, 0.0, 100.0, 0.1, "mm");
            if let Some(g) = guess {
                ui.label("");
                if ui.button(tx.tv("thick.guess", &[("v", mm_s(g))])).clicked() {
                    w.thick.from = g;
                }
                ui.end_row();
            }
            num(ui, tx.t("thick.to"), &mut w.thick.to, 0.0, 100.0, 0.1, "mm");
            num(ui, tx.t("thick.tol"), &mut w.thick.tol, 0.0, 10.0, 0.05, "mm");
            check(ui, tx.t("thick.slots"), &mut w.thick.slots);
            check(ui, tx.t("thick.tabs"), &mut w.thick.tabs);
            check(ui, tx.t("thick.holes"), &mut w.thick.holes);
            num(ui, tx.t("thick.scale"), &mut w.thick.scale, 1.0, 1000.0, 1.0, "%");
            num(ui, tx.t("box.kerf"), &mut w.thick.kerf, 0.0, 5.0, 0.01, "");
        });
        if let Some((c, _)) = res {
            let mut info = if c[0] + c[1] + c[2] == 0 {
                tx.tv("thick.found0", &[("v", mm_s(w.thick.from))])
            } else {
                tx.tv("thick.info", &[("s", c[0].to_string()), ("t", c[1].to_string()), ("h", c[2].to_string())])
            };
            if c[3] > 0 {
                info += &format!(" {}", tx.tv("thick.tight", &[("n", c[3].to_string())]));
            }
            ui.label(info);
        }
        muted(ui, tx.t("thick.hint"));
    })
}

fn win_array(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let places = *memo("array", k, &w.arr, || ec::array_places(shapes, sel, &w.arr).len());
    let too_many = places as f64 + 1.0 > ec::MAX_SETS;
    let mut pick_center = false;
    let r = window(ctx, tx, &tx.t("array.title"), "array.run", places > 0 && !too_many, |ui| {
        muted(ui, tx.tv("array.scope", &[("n", sel.len().to_string())]));
        grid(ui, "array", |ui| {
            pick(ui, tx, "arr-kind", tx.t("array.kind"), &mut w.arr.kind, &["grid", "brick", "honey", "polar"], "array.");
            if w.arr.kind != "polar" {
                num(ui, tx.t("array.cols"), &mut w.arr.cols, 1.0, 500.0, 1.0, "");
                num(ui, tx.t("array.rows"), &mut w.arr.rows, 1.0, 500.0, 1.0, "");
                pick(ui, tx, "arr-spacing", tx.t("array.spacing"), &mut w.arr.spacing, &["gap", "pitch"], "array.");
                num(ui, tx.t("array.gapX"), &mut w.arr.gap_x, -1000.0, 1000.0, 0.5, "");
                if w.arr.kind != "honey" {
                    num(ui, tx.t("array.gapY"), &mut w.arr.gap_y, -1000.0, 1000.0, 0.5, "");
                }
            } else {
                num(ui, tx.t("array.count"), &mut w.arr.count, 1.0, ec::MAX_SETS, 1.0, "");
                num(ui, tx.t("array.total"), &mut w.arr.total, -360.0, 360.0, 1.0, "");
                check(ui, tx.t("array.rotate"), &mut w.arr.rotate);
                num(ui, tx.t("array.centerX"), &mut w.arr.cx, -100000.0, 100000.0, 0.5, "");
                num(ui, tx.t("array.centerY"), &mut w.arr.cy, -100000.0, 100000.0, 0.5, "");
                ui.label("");
                pick_center = ui.button(tx.t("array.pick")).clicked();
                ui.end_row();
            }
        });
        crate::controls::check(ui, &mut w.arr_live, tx.t("nat.pat.live")).on_hover_text(tx.t("nat.pat.liveTip"));
        if w.arr.kind == "honey" {
            muted(ui, tx.t("array.honeyHint"));
        }
        if too_many {
            warn(ui, tx.tv("array.tooMany", &[("max", mm_s(ec::MAX_SETS))]));
        } else {
            ui.label(tx.tv("array.info", &[("n", places.to_string())]));
        }
    });
    if pick_center {
        w.pick = Some(Pick::ArrayCenter);
    }
    r
}

fn win_path_copies(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    // Zahl der Teile, der Plätze und Länge der Strecke
    let (parts, n, len) = *memo("copiesOnPath", k, &w.pc.0, || match ec::path_and_parts(shapes, sel) {
        Some((p, l)) => (l.len(), ec::path_spots(shapes, p, w.pc.0).len(), ec::path_length_mm(&shapes[p])),
        None => (0, 0, 0.0),
    });
    window(ctx, tx, &tx.t("pathcopy.title"), "pathcopy.run", n > 0, |ui| {
        muted(ui, tx.tv("pathcopy.scope", &[("n", parts.to_string())]));
        grid(ui, "pathcopy", |ui| {
            num(ui, tx.t("array.count"), &mut w.pc.0, 1.0, ec::MAX_SETS, 1.0, "");
            check(ui, tx.t("pathcopy.rotate"), &mut w.pc.1);
            check(ui, tx.t("pathcopy.remove"), &mut w.pc.2);
        });
        crate::controls::check(ui, &mut w.pc_live, tx.t("nat.pat.live")).on_hover_text(tx.t("nat.pat.liveTip"));
        ui.label(tx.tv("pathcopy.info", &[("n", n.to_string()), ("l", crate::jsmath::to_fixed(len, 1))]));
    })
}

fn win_pattern(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, sel: &Sel) -> (bool, bool) {
    window(ctx, tx, &tx.t("pat.title"), "pat.run", sel.len() >= 2, |ui| {
        muted(ui, tx.t("pat.desc"));
        grid(ui, "pattern", |ui| {
            num(ui, tx.t("pat.gapX"), &mut w.pat.0, 0.0, 1000.0, 0.5, "");
            num(ui, tx.t("pat.gapY"), &mut w.pat.1, 0.0, 1000.0, 0.5, "");
            check(ui, tx.t("pat.brick"), &mut w.pat.2);
            check(ui, tx.t("pat.clip"), &mut w.pat.3);
        });
    })
}

fn win_perforate(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let k = *memo("perforate", k, &w.perf, || ec::perforate_count(shapes, sel, w.perf.0, w.perf.1));
    let too_many = k > ec::MAX_PIECES;
    window(ctx, tx, &tx.t("perf.title"), "perf.run", k > 0 && !too_many, |ui| {
        grid(ui, "perf", |ui| {
            num(ui, tx.t("perf.cut"), &mut w.perf.0, 0.1, 1000.0, 0.5, "");
            num(ui, tx.t("perf.gap"), &mut w.perf.1, 0.05, 1000.0, 0.1, "");
        });
        if too_many {
            warn(ui, tx.tv("perf.tooMany", &[("max", ec::MAX_PIECES.to_string())]));
        } else {
            ui.label(tx.tv("perf.info", &[("n", k.to_string())]));
        }
        muted(ui, tx.t("perf.hint"));
    })
}

fn win_shear(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel, k: &SelKey) -> (bool, bool) {
    let skipped = *memo("shear", k, &(), || sel.len() - ec::shear_list(shapes, sel).len());
    window(ctx, tx, &tx.t("shear.title"), "shear.title", w.shear.0 != 0.0 || w.shear.1 != 0.0, |ui| {
        grid(ui, "shear", |ui| {
            num(ui, tx.t("shear.x"), &mut w.shear.0, -ec::SHEAR_MAX_DEG, ec::SHEAR_MAX_DEG, 0.5, "");
            num(ui, tx.t("shear.y"), &mut w.shear.1, -ec::SHEAR_MAX_DEG, ec::SHEAR_MAX_DEG, 0.5, "");
        });
        if skipped > 0 {
            warn(ui, tx.tv("shear.imagesSkipped", &[("n", skipped.to_string())]));
        }
        muted(ui, tx.t("shear.hint"));
    })
}

fn win_scale(ctx: &egui::Context, tx: &Texts, w: &mut EdWin, shapes: &[Value], sel: &Sel) -> (bool, bool) {
    let _ = shapes;
    let title = crate::shell::split_tip(&tx.t("tip.cmd.scaleRef")).0;
    let mut pick_base = false;
    let r = window_of(ctx, tx, "scaleRef", &title, "eng.apply", w.scale_f > 0.0 && !sel.is_empty(), |ui| {
        grid(ui, "scale", |ui| {
            num(ui, tx.t("cl.scaleFactor"), &mut w.scale_f, 0.0001, 10000.0, 0.01, "");
            ui.label(tx.t("cl.base"));
            let at = match w.scale_base {
                Some(b) => format!("{} / {}", crate::unitfld::fmt_len(b.x / MM_TO_PX, 2.0), crate::unitfld::fmt_len_u(b.y / MM_TO_PX, 2.0)),
                None => "·".to_string(),
            };
            pick_base = ui.button(at).clicked();
            ui.end_row();
        });
    });
    if pick_base {
        w.pick = Some(Pick::ScaleBase);
    }
    r
}

/// Texte, die diese Fenster und Befehle brauchen (Test: in jeder Sprache vorhanden)
#[cfg(test)]
pub const KEYS_USED: &[&str] = &[
    "ops.needTwo", "ops.noOverlap", "ops.empty", "ops.needCutLine", "ops.needClosed", "ops.notThrough", "ops.unionDone", "ops.subtractDone",
    "ops.intersectDone", "ops.splitDone", "weld.done", "weld.scores", "join.select", "join.none", "join.done", "explode.select", "explode.none",
    "explode.tooMany", "explode.done", "simplify.select", "simplify.done", "simplify.title", "simplify.scope", "simplify.tol", "simplify.info",
    "simplify.hint", "simplify.run", "dedupe.needTwo", "dedupe.none", "dedupe.done", "dedupe.title", "dedupe.scopeSel", "dedupe.scopeAll",
    "dedupe.tol", "dedupe.info", "dedupe.hint", "dedupe.run", "cut.select", "cut.reversed", "cut.done", "cut.title", "cut.hint", "cut.dirClosed",
    "cut.dirOpen", "cut.auto", "cut.cw", "cut.ccw", "cut.forward", "cut.reverse", "cut.reset", "cut.rule.laser", "cut.rule.plasma", "cut.rule.mill",
    "cut.missed", "dist.needThree", "dist.done", "dist.overlap", "selsim.open", "selsim.needOne", "selsim.layer", "selsim.size", "offset.selectFirst",
    "offset.title", "offset.distance", "offset.direction", "offset.out", "offset.in", "offset.both", "offset.openLines", "offset.sidePick",
    "offset.sideBoth", "offset.deleteOriginal", "offset.create", "offset.created", "offset.none", "offset.openNone", "offset.pickSide",
    "ops.filletSelect", "ops.filletTitle", "ops.filletDesc", "ops.filletKind", "ops.filletRound", "ops.filletChamfer", "ops.filletRadius",
    "ops.filletApply", "ops.filletDone", "ops.filletNone", "bone.none", "bone.found0", "bone.done", "bone.title", "bone.descSel", "bone.descAll",
    "bone.kind", "bone.kind.dogbone", "bone.kind.tbone", "bone.tside", "bone.tside.long", "bone.tside.short", "bone.radius", "bone.extra",
    "bone.maxAngle", "bone.minEdge", "bone.info", "bone.tight", "bone.hint", "bone.apply", "thick.none", "thick.found0", "thick.done",
    "thick.title", "thick.descSel", "thick.descAll", "thick.from", "thick.guess", "thick.to", "thick.tol", "thick.slots", "thick.tabs",
    "thick.holes", "thick.scale", "box.kerf", "thick.info", "thick.tight", "thick.hint", "thick.apply", "array.selectFirst", "array.tooMany",
    "array.nothing", "array.done", "array.title", "array.scope", "array.kind", "array.grid", "array.brick", "array.honey", "array.polar",
    "array.cols", "array.rows", "array.spacing", "array.gap", "array.pitch", "array.gapX", "array.gapY", "array.count", "array.total",
    "array.rotate", "array.centerX", "array.centerY", "array.pick", "array.honeyHint", "array.info", "array.run", "pathcopy.selectFirst",
    "pathcopy.done", "pathcopy.title", "pathcopy.scope", "pathcopy.rotate", "pathcopy.remove", "pathcopy.info", "pathcopy.run", "pat.select",
    "pat.tooSmall", "pat.tooMany", "pat.none", "pat.done", "pat.title", "pat.desc", "pat.gapX", "pat.gapY", "pat.brick", "pat.clip", "pat.run",
    "perf.selectFirst", "perf.tooMany", "perf.done", "perf.title", "perf.cut", "perf.gap", "perf.info", "perf.hint", "perf.run", "shear.select",
    "shear.done", "shear.title", "shear.x", "shear.y", "shear.imagesSkipped", "shear.hint", "cl.selectFirst", "cl.badNumber", "cl.scaled",
    "cl.scaleFactor", "cl.base", "cl.target", "cl.stretch1", "cl.stretch2", "cl.stretched", "cl.cancelled", "tip.cmd.scaleRef", "eng.apply",
    "edit.splitParts", "dims.needTwo", "dims.centered", "dlg.cancel",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// jeder Text der Bearbeiten-Fenster und -Meldungen steht in allen 7 Sprachen
    #[test]
    fn every_language_has_the_edit_texts() {
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            let missing: Vec<&str> = KEYS_USED.iter().copied().filter(|k| !t.has(k)).collect();
            assert!(missing.is_empty(), "{l}: {missing:?}");
        }
    }

    /// jeder Befehl hier steht in einer Leiste des Hauptfensters und hat seinen Hinweis-Text
    #[test]
    fn every_command_has_its_tip() {
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            for n in WORKS {
                assert!(t.has(&format!("tip.cmd.{n}")), "{l}: tip.cmd.{n}");
            }
        }
    }
}
