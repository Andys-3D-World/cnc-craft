//! FENSTER „ZUSCHNITTPLAN“ (Extras) – links die Liste der Teile, die Platten und die Werte, rechts der Plan als Bild.
//! Gerechnet wird in core/src/panelplan.rs (im Hintergrund), gedruckt über core/src/panelpage.rs im Browser. Die Liste gehört
//! zum Projekt und steht in der Datei unter `panelPlan`; Platten und Werte merkt sich das Programm auch fürs nächste Projekt.
//! Hier geht nichts an eine Maschine: „In die Zeichnung“ legt nur Rechtecke auf Betten.
use crate::costwin::loc;
use crate::gens::form;
use crate::panelpage::{self as pp, color, numbers, part_name, Page, LABELS, REST_MIN};
use crate::panelplan::{self as pl, cut_steps, sides, Bad, Board, Grain, Input, Opts, Part, Plan, Sheet, Tool, MAX_LEN};
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::{self, Pt};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, MUTED, TEXT, WARNING, W};
use crate::unitfld::{self, Kind};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::sync::mpsc;

/// Liste im Projekt, zuletzt benutzte Platten und Werte im Programm
pub const KEY: &str = "panelPlan";
pub const STORE: &str = "cnc_craft_panel_plan";
const MAX_ROWS: usize = 300;
const MAX_BOARDS: usize = 20;
const NAME: usize = 60;
/// Breite links
const LEFT: f32 = 548.0;
/// übliche Platten: Plattenmaterial, Birke, Zuschnitte aus dem Baumarkt, Laser
const SIZES: [(f64, f64); 7] = [(2800.0, 2070.0), (2500.0, 1250.0), (2440.0, 1220.0), (1525.0, 1525.0), (1200.0, 600.0), (600.0, 400.0), (400.0, 300.0)];
/// übliche Blechtafeln: Klein-, Mittel- und Großformat, halbe Zuschnitte
const METAL: [(f64, f64); 5] = [(2000.0, 1000.0), (2500.0, 1250.0), (3000.0, 1500.0), (1000.0, 1000.0), (1000.0, 500.0)];

type Answer = Result<Plan, Bad>;

pub struct PanelWin {
    pub inp: Input,
    /// so steht es im Projekt
    saved: Option<Value>,
    done: Option<(Input, Answer)>,
    run: Option<(Input, mpsc::Receiver<Answer>)>,
    /// Zeile unter der Maus, links oder rechts
    hot: Option<usize>,
    /// Text im Feld „Liste einfügen“
    paste: Option<String>,
    /// Frage vor den Etiketten: Bogen, schon benutzte Felder
    labels: Option<(usize, u32)>,
    form: usize,
    cuts: bool,
    note: Option<(String, bool)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    None,
    Close,
    Selection,
    Csv,
    Print,
    Labels,
    Insert,
}

/// Eingabe aus einer Datei: nur, was die Felder auch zulassen
fn clean(mut i: Input) -> Input {
    let len = |v: f64, d: f64| if v.is_finite() && v > 0.0 { v.min(MAX_LEN) } else { d };
    let small = |v: f64, d: f64| if v.is_finite() { v.clamp(0.0, 500.0) } else { d };
    let name = |s: &str| -> String { s.chars().filter(|c| !c.is_control()).take(NAME).collect() };
    i.parts.truncate(MAX_ROWS);
    i.boards.truncate(MAX_BOARDS);
    for p in &mut i.parts {
        (p.name, p.l, p.w, p.n) = (name(&p.name), len(p.l, 100.0), len(p.w, 100.0), p.n.min(pl::MAX_ITEMS));
    }
    for b in &mut i.boards {
        (b.name, b.l, b.w, b.n) = (name(&b.name), len(b.l, 1000.0), len(b.w, 1000.0), b.n.min(999));
        b.price = if b.price.is_finite() { b.price.clamp(0.0, 1e6) } else { 0.0 };
    }
    let (o, d) = (&mut i.opts, Opts::default());
    for (v, d) in [(&mut o.kerf, d.kerf), (&mut o.gap, d.gap), (&mut o.trim, d.trim), (&mut o.rim, d.rim), (&mut o.band, d.band), (&mut o.spare, d.spare)] {
        *v = small(*v, d);
    }
    o.reach = if o.reach.is_finite() { o.reach.clamp(0.0, MAX_LEN) } else { 0.0 };
    i
}

/// Abstand für den Anfang, je nach Maschine
fn start_gap(mode: &str) -> f64 {
    match mode {
        "laser" => 2.0,
        "plasma" => 6.0,
        "plotter" => 3.0,
        _ => 8.0,
    }
}

/// kleiner Schrank zum Ausprobieren
fn sample(tx: &Texts) -> Vec<Part> {
    let p = |k: &str, l: f64, w: f64, n: u32, grain: Grain, edges: [bool; 4]| Part { name: tx.t(&format!("pnl.s.{k}")), l, w, n, grain, edges };
    vec![
        p("side", 720.0, 400.0, 2, Grain::Along, [true, false, false, false]),
        p("floor", 562.0, 400.0, 2, Grain::Along, [true, false, false, false]),
        p("shelf", 560.0, 380.0, 3, Grain::Along, [true, false, false, false]),
        p("door", 715.0, 297.0, 2, Grain::Along, [true; 4]),
        p("rail", 562.0, 100.0, 2, Grain::Any, [false; 4]),
    ]
}

/// Maß als Text: höchstens zwei Stellen, ohne Nullen
fn dim(v: f64) -> String {
    crate::units::fmt_len_short(v, 2.0, unitfld::inch())
}
fn size(a: f64, b: f64) -> String {
    format!("{} × {}", dim(a), dim(b))
}
/// lange Strecken in m, bei Zoll in Fuß
fn long(tx: &Texts, mm: f64) -> String {
    if unitfld::inch() { format!("{} ft", tenth(tx, mm / 304.8)) } else { format!("{} m", tenth(tx, mm / 1000.0)) }
}
/// Zahl mit einer Stelle in der Schreibweise der Sprache
fn tenth(tx: &Texts, v: f64) -> String {
    let t = format!("{v:.1}");
    if comma(tx) { t.replace('.', ",") } else { t }
}
fn comma(tx: &Texts) -> bool {
    loc(0.5, &tx.lang, None).contains(',')
}

impl PanelWin {
    pub fn new(saved: Option<&Value>, last: Option<&str>, mode: &str) -> Self {
        let mut w = PanelWin { inp: Input::default(), saved: None, done: None, run: None, hot: None, paste: None, labels: None, form: 0, cuts: true, note: None };
        let old = last.and_then(|t| serde_json::from_str::<Value>(t).ok());
        if let Some(o) = &old {
            w.form = LABELS.iter().position(|l| o["label"] == l.key).unwrap_or(0);
        }
        w.inp = match old.and_then(|v| serde_json::from_value::<Input>(v).ok()).filter(|i| !i.boards.is_empty()) {
            Some(i) => clean(Input { parts: vec![], ..i }),
            None => Input { parts: vec![], boards: vec![Board::default()], opts: Opts { gap: start_gap(mode), ..Opts::default() } },
        };
        w.reload(saved);
        w
    }

    /// Stand des Projekts übernehmen (auch, wenn inzwischen ein anderes geöffnet wurde)
    fn reload(&mut self, saved: Option<&Value>) {
        self.saved = saved.cloned();
        match saved.and_then(|v| serde_json::from_value::<Input>(v.clone()).ok()) {
            Some(i) => self.inp = clean(i),
            None => self.inp.parts.clear(),
        }
    }
    /// was ins Projekt gehört; ohne Teile nichts
    fn data(&self) -> Option<Value> {
        if self.inp.parts.is_empty() { None } else { serde_json::to_value(&self.inp).ok() }
    }

    /// im Hintergrund rechnen, sobald sich etwas geändert hat
    fn step(&mut self, ctx: &egui::Context) {
        if let Some((i, rx)) = &self.run {
            match rx.try_recv() {
                Ok(r) => {
                    self.done = Some((i.clone(), r));
                    self.run = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.done = Some((i.clone(), Ok(Plan::default())));
                    self.run = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(60)),
            }
        }
        if self.run.is_none() && self.done.as_ref().is_none_or(|d| !same_plan(&d.0, &self.inp)) {
            let (tx, rx) = mpsc::channel();
            let (i, c) = (self.inp.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(pl::plan(&i));
                c.request_repaint();
            });
            self.run = Some((self.inp.clone(), rx));
        }
    }
    /// Plan zu genau diesen Werten
    fn ready(&self) -> Option<&Plan> {
        self.done.as_ref().filter(|d| same_plan(&d.0, &self.inp)).and_then(|d| d.1.as_ref().ok()).filter(|p| !p.sheets.is_empty())
    }

    fn ui(&mut self, ctx: &egui::Context, tx: &Texts, bed: [f64; 2], n_sel: usize, cur: &str) -> Act {
        self.step(ctx);
        let (mut open, mut act) = (true, Act::None);
        let room = crate::theme::room(ctx).size();
        let h = (room.y - 190.0).clamp(300.0, 780.0);
        let right = (room.x - LEFT - 90.0).clamp(330.0, 900.0);
        theme::window(tx.t("pnl.title")).id(egui::Id::unique("panel-plan")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            let mut hot = None;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(LEFT);
                    egui::ScrollArea::vertical().id_salt("pnl-left").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(LEFT - 14.0);
                        self.parts(ui, tx, n_sel, &mut act, &mut hot);
                        ui.add_space(10.0);
                        self.boards(ui, tx, bed, cur);
                        ui.add_space(10.0);
                        self.values(ui, tx);
                    });
                });
                let line = theme::column_gap(ui);
                ui.vertical(|ui| {
                    ui.set_width(right);
                    self.plan_side(ui, tx, right, h, cur, &mut hot);
                });
                theme::column_line(ui, line);
            });
            self.hot = hot;
            self.hints(ui, tx, bed);
            let ok = self.ready().is_some();
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("pnl.insert"), ok, |ui| {
                for (key, tip, a) in [("pnl.print", "pnl.printTip", Act::Print), ("pnl.labels", "pnl.labelsTip", Act::Labels), ("pnl.csv", "pnl.csvTip", Act::Csv)] {
                    if crate::pagelook::button(ui, &tx.t(key), false, false, if a == Act::Csv { !self.inp.parts.is_empty() } else { ok }).on_hover_text(tx.t(tip)).clicked() {
                        act = a;
                    }
                }
            });
            if k {
                act = Act::Insert;
            }
            if c {
                act = Act::Close;
            }
        });
        self.paste_window(ctx, tx);
        if self.label_window(ctx, tx) {
            act = Act::Labels;
        } else if act == Act::Labels {
            self.labels = Some((self.form, 0));
            act = Act::None;
        }
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input();
        if !open || esc { Act::Close } else { act }
    }

    // ---------------------------------------------------------------- links

    fn parts(&mut self, ui: &mut egui::Ui, tx: &Texts, n_sel: usize, act: &mut Act, hot: &mut Option<usize>) {
        theme::section(ui, &tx.t("pnl.parts"));
        if self.inp.parts.is_empty() {
            ui.add(egui::Label::new(RichText::new(tx.t("pnl.empty")).color(MUTED)).wrap());
            ui.add_space(6.0);
        } else {
            let (mut gone, mut twin) = (None, None);
            let shear = self.inp.opts.shear();
            egui::Grid::new(("pnl-parts", shear)).num_columns(if shear { 7 } else { 8 }).spacing([5.0, 5.0]).min_col_width(0.0).show(ui, |ui| {
                let u = unitfld::unit();
                let mut names = vec!["#".into(), tx.t("pnl.name"), format!("{} ({u})", tx.t("pnl.l")), format!("{} ({u})", tx.t("pnl.w")), tx.t("pnl.n"), tx.t(if shear { "pnl.roll" } else { "pnl.grain" })];
                // an Blech kommt kein Kantenband
                if !shear {
                    names.push(tx.t("pnl.edges"));
                }
                heads(ui, &names);
                for (i, p) in self.inp.parts.iter_mut().enumerate() {
                    let top = ui.cursor().top();
                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, form::FIELD_H), Sense::hover());
                    let c = color(i);
                    let on = self.hot == Some(i);
                    let bg = egui::lerp(egui::Rgba::from(theme::BG_PANEL)..=egui::Rgba::from(Color32::from_rgb(c[0], c[1], c[2])), if p.n > 0 { 1.0 } else { 0.25 });
                    let from = crate::lighttheme::mark(ui.ctx(), ui.layer_id());
                    ui.painter().rect(r, 5, Color32::from(bg), Stroke::new(if on { 2.0 } else { 0.0 }, ACCENT), StrokeKind::Inside);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, i + 1, theme::font(10.4, W::Semi), Color32::from_rgb(28, 24, 22));
                    if p.n > 0 {
                        crate::lighttheme::keep(ui.ctx(), ui.layer_id(), from);
                    }
                    ui.add_sized([128.0, form::FIELD_H], theme::line(&mut p.name).char_limit(NAME).hint_text(format!("{} {}", tx.t("pnl.part"), i + 1)));
                    mm(ui, &mut p.l);
                    mm(ui, &mut p.w);
                    ui.add_sized([44.0, form::FIELD_H], crate::calcnum::dv(egui::DragValue::new(&mut p.n)).range(0..=pl::MAX_ITEMS).speed(0.1));
                    let grains = [(Grain::Any, "any"), (Grain::Along, "along"), (Grain::Across, "across")];
                    let now = grains.iter().find(|g| g.0 == p.grain).map_or("any", |g| g.1);
                    crate::controls::combo(("pnl-grain", i)).width(74.0).selected_text(tx.t(&format!("pnl.g.{now}"))).show_ui(ui, |ui| {
                        for (g, k) in grains {
                            ui.selectable_value(&mut p.grain, g, tx.t(&format!("pnl.g.{k}"))).on_hover_text(tx.t(&format!("pnl.{}.{k}Tip", if shear && g != Grain::Any { "r" } else { "g" })));
                        }
                    });
                    if !shear {
                        edges(ui, tx, &mut p.edges);
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if ui.button("+").on_hover_text(tx.t("pnl.copy")).clicked() {
                            twin = Some(i);
                        }
                        if ui.button("×").on_hover_text(tx.t("pnl.del")).clicked() {
                            gone = Some(i);
                        }
                    });
                    let row = Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + form::FIELD_H);
                    if resp.hovered() || ui.rect_contains_pointer(row) {
                        *hot = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = twin.filter(|_| self.inp.parts.len() < MAX_ROWS) {
                let p = self.inp.parts[i].clone();
                self.inp.parts.insert(i + 1, p);
            }
            if let Some(i) = gone {
                self.inp.parts.remove(i);
            }
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            let room = self.inp.parts.len() < MAX_ROWS;
            if ui.add_enabled(room, egui::Button::new(format!("+ {}", tx.t("pnl.part")))).on_hover_text(tx.t("pnl.addTip")).clicked() {
                let p = self.inp.parts.last().map_or_else(Part::default, |l| Part { name: String::new(), ..l.clone() });
                self.inp.parts.push(p);
            }
            if ui.add_enabled(room && n_sel > 0, egui::Button::new(tx.t("pnl.fromSel"))).on_hover_text(tx.t("pnl.fromSelTip")).on_disabled_hover_text(tx.t("pnl.fromSelNone")).clicked() {
                *act = Act::Selection;
            }
            if ui.add_enabled(room, egui::Button::new(tx.t("pnl.paste"))).on_hover_text(tx.t("pnl.pasteTip")).clicked() {
                self.paste = Some(String::new());
            }
            if self.inp.parts.is_empty() && ui.button(tx.t("pnl.sample")).on_hover_text(tx.t("pnl.sampleTip")).clicked() {
                self.inp.parts = sample(tx);
            }
        });
    }

    fn boards(&mut self, ui: &mut egui::Ui, tx: &Texts, bed: [f64; 2], cur: &str) {
        theme::section(ui, &tx.t("pnl.boards"));
        let shear = self.inp.opts.shear();
        let mut gone = None;
        egui::Grid::new("pnl-boards").num_columns(7).spacing([5.0, 5.0]).min_col_width(0.0).show(ui, |ui| {
            let u = unitfld::unit();
            heads(ui, &[tx.t("pnl.name"), format!("{} ({u})", tx.t("pnl.l")), format!("{} ({u})", tx.t("pnl.w")), tx.t("pnl.n"), tx.tv("pnl.price", &[("cur", cur.into())]), tx.t("pnl.rest")]);
            for (i, b) in self.inp.boards.iter_mut().enumerate() {
                ui.add_sized([157.0, form::FIELD_H], theme::line(&mut b.name).char_limit(NAME).hint_text(tx.t(if b.rest { "pnl.rest" } else { "pnl.board" })));
                mm(ui, &mut b.l);
                mm(ui, &mut b.w);
                // 0 = so viele wie nötig; ein Reststück gibt es mindestens einmal
                let any = tx.t("pnl.any");
                let least = u32::from(b.rest);
                b.n = b.n.max(least);
                ui.add_sized([70.0, form::FIELD_H], crate::calcnum::dv(egui::DragValue::new(&mut b.n)).range(least..=999).speed(0.1).custom_formatter(move |v, _| if v < 0.5 { any.clone() } else { format!("{v:.0}") })).on_hover_text(tx.t("pnl.anyTip"));
                ui.add_enabled_ui(!b.rest, |ui| ui.add_sized([58.0, form::FIELD_H], crate::calcnum::dv(egui::DragValue::new(&mut b.price)).range(0.0..=1e6).speed(0.5).max_decimals(2).min_decimals(0)).on_hover_text(tx.t("pnl.priceTip")));
                crate::controls::check(ui, &mut b.rest, "").on_hover_text(tx.t("pnl.restTip"));
                if ui.button("×").on_hover_text(tx.t("pnl.del")).clicked() {
                    gone = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = gone {
            self.inp.boards.remove(i);
        }
        ui.add_space(4.0);
        ui.add_enabled_ui(self.inp.boards.len() < MAX_BOARDS, |ui| {
            ui.menu_button(format!("+ {}", tx.t("pnl.board")), |ui| {
                let mut add = |b: Board| {
                    self.inp.boards.push(b);
                };
                for &(l, w) in if shear { &METAL[..] } else { &SIZES[..] } {
                    if ui.button(format!("{} {}", size(l, w), unitfld::unit())).clicked() {
                        add(Board { l, w, ..Board::default() });
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(tx.tv("pnl.bedSize", &[("size", format!("{} {}", size(bed[0], bed[1]), unitfld::unit()))])).clicked() {
                    add(Board { l: bed[0], w: bed[1], ..Board::default() });
                    ui.close();
                }
                if ui.button(tx.t("pnl.rest")).on_hover_text(tx.t("pnl.restTip")).clicked() {
                    add(Board { l: 800.0, w: 400.0, n: 1, rest: true, ..Board::default() });
                    ui.close();
                }
            });
        });
        ui.add(egui::Label::new(RichText::new(tx.t(if shear { "pnl.rollHint" } else { "pnl.boardHint" })).color(MUTED)).wrap());
    }

    fn values(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        theme::section(ui, &tx.t("pnl.how"));
        let o = &mut self.inp.opts;
        let tools = [(Tool::Router, "pnl.router"), (Tool::Saw, "pnl.saw"), (Tool::Shear, "pnl.shear")];
        if let Some(k) = crate::pagelook::segmented_pad(ui, &tools.map(|(t, k)| (tx.t(k), o.tool == t)), 14.0, 28.0) {
            o.tool = tools[k].0;
        }
        let name = tools.iter().find(|t| t.0 == o.tool).map_or("", |t| t.1);
        ui.add(egui::Label::new(RichText::new(tx.t(&format!("{name}Hint"))).color(MUTED)).wrap());
        ui.add_space(4.0);
        let band = self.inp.parts.iter().any(|p| o.edges(p).contains(&true));
        let row = |ui: &mut egui::Ui, k: &str, v: &mut f64, hi: f64, step: f64| {
            // die Einheit steht schon hinter dem Feld
            let name = tx.t(&format!("pnl.{k}"));
            if let Some(x) = crate::reliefwin::num_row(ui, name.trim_end_matches(" (mm)"), &tx.t(&format!("pnl.{k}Tip")), *v, step, "mm") {
                *v = x.clamp(0.0, hi);
            }
        };
        ui.scope(|ui| {
            ui.set_max_width(330.0);
            match o.tool {
                Tool::Router => row(ui, "gap", &mut o.gap, 100.0, 0.5),
                Tool::Saw => row(ui, "kerf", &mut o.kerf, 20.0, 0.1),
                Tool::Shear => row(ui, "reach", &mut o.reach, MAX_LEN, 10.0),
            }
            row(ui, "trim", if o.shear() { &mut o.rim } else { &mut o.trim }, 500.0, 1.0);
            if band {
                row(ui, "band", &mut o.band, 50.0, 0.1);
                row(ui, "spare", &mut o.spare, 500.0, 5.0);
            }
        });
    }

    // ---------------------------------------------------------------- rechts

    fn plan_side(&mut self, ui: &mut egui::Ui, tx: &Texts, w: f32, h: f32, cur: &str, hot: &mut Option<usize>) {
        // beim Rechnen bleibt der alte Plan stehen, solange er zu den Zeilen passt
        let shown = self.done.as_ref().filter(|d| d.0.parts.len() == self.inp.parts.len() && d.0.boards.len() == self.inp.boards.len());
        let (inp, p) = match shown {
            Some((i, Ok(p))) if !p.sheets.is_empty() => (i, p),
            other => {
                let k = match other {
                    Some((_, Err(Bad::NoBoards))) => "pnl.noBoards",
                    Some((_, Err(Bad::TooMany))) => "pnl.tooMany",
                    Some((i, Ok(_))) if i.opts.shear() => "pnl.shearFits",
                    Some((_, Ok(_))) => "pnl.nothingFits",
                    _ => "pnl.start",
                };
                let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                crate::gens::stage::field(ui.painter(), r);
                let g = ui.painter().layout(tx.tv(k, &[("n", pl::MAX_ITEMS.to_string())]), theme::font(12.0, W::Regular), if matches!(k, "pnl.start" | "pnl.noBoards") { MUTED } else { WARNING }, w - 80.0);
                ui.painter().galley(r.center() - g.size() / 2.0, g, MUTED);
                return;
            }
        };
        let top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            for (v, _, _) in facts(tx, inp, p, cur) {
                crate::pagelook::chip(ui, &v, ACCENT, false, false);
            }
            if inp.opts.through() {
                crate::controls::check(ui, &mut self.cuts, tx.t("pnl.showCuts"));
            }
        });
        if !p.missing.is_empty() {
            let l: Vec<String> = p.missing.iter().map(|(i, n)| format!("{n} × {}", part_name(inp, *i, &|k| tx.t(k)))).collect();
            ui.add(egui::Label::new(RichText::new(format!("{} {}", tx.t("pnl.missing"), l.join(", "))).color(WARNING)).wrap());
        }
        ui.add_space(4.0);
        let left = h - (ui.cursor().top() - top);
        let cuts = self.cuts;
        let mark = self.hot;
        egui::ScrollArea::vertical().id_salt("pnl-right").max_height(left).min_scrolled_height(left).auto_shrink([false, false]).show(ui, |ui| {
            for s in &p.sheets {
                let b = &inp.boards[s.board];
                let more = if s.n > 1 { format!(" · {} ×", s.n) } else { String::new() };
                ui.label(RichText::new(format!("{}{}{more}", pp::sheet_title(inp, s, &|k| tx.t(k)), size(b.l, b.w))).color(TEXT).strong());
                sheet_pic(ui, tx, inp, s, w - 14.0, (left - 30.0).max(160.0), cuts, mark, hot);
                ui.add_space(10.0);
            }
        });
    }

    fn hints(&self, ui: &mut egui::Ui, tx: &Texts, bed: [f64; 2]) {
        ui.add_space(4.0);
        if let Some((t, warn)) = &self.note {
            ui.label(RichText::new(t).color(if *warn { WARNING } else { theme::SUCCESS }));
        } else if self.ready().is_some_and(|p| p.sheets.iter().any(|s| too_big(&self.inp.boards[s.board], bed))) {
            ui.label(RichText::new(tx.tv("pnl.bigBoard", &[("size", format!("{} {}", size(bed[0], bed[1]), unitfld::unit()))])).color(MUTED));
        } else {
            ui.label(RichText::new(tx.t("pnl.hint")).color(MUTED));
        }
    }

    // ---------------------------------------------------------------- kleine Fenster

    fn paste_window(&mut self, ctx: &egui::Context, tx: &Texts) {
        let Some(mut t) = self.paste.take() else { return };
        let (mut open, mut take, mut close) = (true, false, false);
        let words = ["any", "along", "across"].map(|k| tx.t(&format!("pnl.g.{k}")));
        let (list, bad) = pl::read_list(&t, &read_len, &words);
        theme::window(tx.t("pnl.paste")).id(egui::Id::unique("panel-paste")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.add(egui::Label::new(RichText::new(tx.t("pnl.pasteHint")).color(MUTED)).wrap());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut t).desired_rows(9).desired_width(f32::INFINITY).char_limit(60_000).hint_text(format!("{}; 720; 400; 2\n{}; 562; 400; 2", tx.t("pnl.s.side"), tx.t("pnl.s.floor"))));
            });
            if !t.trim().is_empty() {
                let m = tx.tv("pnl.pasteFound", &[("n", list.len().to_string())]);
                let m = if bad > 0 { format!("{m} {}", tx.tv("pnl.pasteBad", &[("n", bad.to_string())])) } else { m };
                ui.label(RichText::new(m).color(if bad > 0 { WARNING } else { MUTED }));
            }
            (close, take) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("pnl.pasteTake"), !list.is_empty(), |_| {});
        });
        if take {
            self.inp.parts.extend(list);
            self.inp.parts.truncate(MAX_ROWS);
        } else if open && !close {
            self.paste = Some(t);
        }
    }

    /// Bogen wählen; true = drucken
    fn label_window(&mut self, ctx: &egui::Context, tx: &Texts) -> bool {
        let Some((mut k, mut used)) = self.labels.take() else { return false };
        let (mut open, mut go, mut close) = (true, false, false);
        theme::window(tx.t("pnl.labels")).id(egui::Id::unique("panel-labels")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tx.t("pnl.labelForm")).color(TEXT));
            for (i, l) in LABELS.iter().enumerate() {
                crate::controls::radio_value(ui, &mut k, i, tx.tv(&format!("pnl.lb.{}", if l.key == "paper" { "paper" } else { "sheet" }), &[("size", format!("{} {}", size(l.w, l.h), unitfld::unit())), ("n", (l.cols * l.rows).to_string()), ("page", if l.key.starts_with("us") { "Letter" } else { "A4" }.into())]));
            }
            ui.add_space(6.0);
            let most = LABELS[k].cols * LABELS[k].rows - 1;
            used = used.min(most);
            ui.horizontal(|ui| {
                ui.label(tx.t("pnl.labelUsed")).on_hover_text(tx.t("pnl.labelUsedTip"));
                ui.add_sized([56.0, form::FIELD_H], crate::calcnum::dv(egui::DragValue::new(&mut used)).range(0..=most).speed(0.1));
            });
            ui.add(egui::Label::new(RichText::new(tx.t("pnl.labelHint")).color(MUTED)).wrap());
            (close, go) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("pnl.print"), true, |_| {});
        });
        self.form = k;
        if open && !close {
            self.labels = Some((k, used));
        }
        go
    }
}

/// Namen ändern den Plan nicht
fn same_plan(a: &Input, b: &Input) -> bool {
    let bare = |i: &Input| -> Input {
        let mut i = i.clone();
        i.parts.iter_mut().for_each(|p| p.name.clear());
        i.boards.iter_mut().for_each(|b| b.name.clear());
        i
    };
    bare(a) == bare(b)
}
fn too_big(b: &Board, bed: [f64; 2]) -> bool {
    b.l > bed[0] + 0.01 || b.w > bed[1] + 0.01
}

fn heads(ui: &mut egui::Ui, l: &[String]) {
    for t in l {
        ui.label(RichText::new(t).font(theme::font(9.8, W::Regular)).color(MUTED));
    }
    ui.end_row();
}
fn mm(ui: &mut egui::Ui, v: &mut f64) {
    unitfld::drag_mm(ui, v, 1.0, Some((1.0, MAX_LEN)), Some(Kind::Mm), Some([64.0, form::FIELD_H]), |d| d.max_decimals(2).min_decimals(0));
}

/// Maß aus einer eingefügten Liste, in der gezeigten Einheit
fn read_len(t: &str) -> Option<f64> {
    if !t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',' || c == '-') {
        return None;
    }
    if unitfld::inch() {
        return Some(crate::units::parse_len(&json!(t), true)).filter(|v| v.is_finite());
    }
    t.trim_end_matches("mm").trim().replace(',', ".").parse().ok()
}

/// Knopf mit dem Bild des Teils: welche Kanten Kantenband bekommen
fn edges(ui: &mut egui::Ui, tx: &Texts, e: &mut [bool; 4]) {
    let (r, resp) = ui.allocate_exact_size(vec2(40.0, form::FIELD_H), Sense::click());
    let hot = resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    p.rect(r, 6, theme::BG_INPUT, Stroke::new(1.0, if hot { ACCENT } else { theme::BORDER }), StrokeKind::Inside);
    let b = r.shrink2(vec2(9.0, 5.5));
    p.rect_stroke(b, 0, Stroke::new(1.0, MUTED), StrokeKind::Middle);
    for (on, l) in e.iter().zip([[b.left_bottom(), b.right_bottom()], [b.left_top(), b.right_top()], [b.left_top(), b.left_bottom()], [b.right_top(), b.right_bottom()]]) {
        if *on {
            p.line_segment(l, Stroke::new(3.0, theme::FLY_ORANGE));
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tx.t("pnl.edges")));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tx.t("pnl.edgesTip"));
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        for (v, k) in e.iter_mut().zip(["front", "back", "left", "right"]) {
            crate::controls::check(ui, v, tx.t(&format!("pnl.e.{k}")));
        }
        ui.separator();
        ui.horizontal(|ui| {
            for (k, on) in [("pnl.e.all", true), ("pnl.e.none", false)] {
                if ui.button(tx.t(k)).clicked() {
                    *e = [on; 4];
                }
            }
        });
    });
}

/// Übersicht: (Text für das Fenster, Name und Wert für die Druckseite)
fn facts(tx: &Texts, inp: &Input, p: &Plan, cur: &str) -> Vec<(String, String, String)> {
    let one = |f: &str, name: &str, v: String| (tx.tv(f, &[("v", v.clone())]), tx.t(name), v);
    let mut o = vec![one("pnl.f.boards", "pnl.boards", p.count.to_string())];
    if p.count > p.new_count {
        o.push(one("pnl.f.rests", "pnl.rest", (p.count - p.new_count).to_string()));
    }
    o.push(one("pnl.f.waste", "pnl.waste", format!("{} %", tenth(tx, p.waste()))));
    if p.band_len > 0.0 {
        o.push(one("pnl.f.band", "pnl.edges", long(tx, p.band_len)));
    }
    o.push(one(match inp.opts.tool { Tool::Router => "pnl.f.mill", Tool::Saw => "pnl.f.saw", Tool::Shear => "pnl.f.shear" }, "pnl.cutLen", long(tx, p.cut_len)));
    if let Some(v) = p.price.filter(|v| *v > 0.0) {
        let v = format!("{} {cur}", loc(v, &tx.lang, None));
        o.push((v.clone(), tx.t("pnl.sum"), v));
    }
    o
}

/// eine Platte als Bild. `mark` = hervorgehobene Zeile, `hot` = Zeile unter der Maus
#[allow(clippy::too_many_arguments)]
fn sheet_pic(ui: &mut egui::Ui, tx: &Texts, inp: &Input, s: &Sheet, w: f32, most: f32, cuts: bool, mark: Option<usize>, hot: &mut Option<usize>) {
    let b = &inp.boards[s.board];
    let k = (w as f64 / b.l).min(most as f64 / b.w);
    let (r, resp) = ui.allocate_exact_size(vec2((b.l * k) as f32, (b.w * k) as f32), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let from = crate::lighttheme::mark(ui.ctx(), ui.layer_id());
    let p = ui.painter_at(r.expand(1.0));
    let at = |x: f64, y: f64| pos2(r.min.x + (x * k) as f32, r.max.y - (y * k) as f32);
    let rect = |x: f64, y: f64, dx: f64, dy: f64| Rect::from_two_pos(at(x, y), at(x + dx, y + dy));
    let ink = Color32::from_rgb(28, 24, 22);
    let text = |c: egui::Pos2, f: f64, turn: bool, t: &str, bold: bool| {
        if f < 6.0 {
            return;
        }
        let font = if bold { theme::font(f as f32, W::Semi) } else { FontId::proportional(f as f32) };
        let g = p.layout_no_wrap(t.into(), font, ink);
        let half = g.size() / 2.0;
        if turn {
            p.add(egui::epaint::TextShape::new(c + vec2(-half.y, half.x), g, ink).with_angle(-std::f32::consts::FRAC_PI_2));
        } else {
            p.galley(c - half, g, ink);
        }
    };
    // Holz oder Blech: Fläche, Rand, Linien
    let (face, line, fine) = if inp.opts.shear() {
        (Color32::from_rgb(188, 195, 203), Color32::from_rgb(84, 94, 106), Color32::from_rgba_unmultiplied(96, 108, 122, 40))
    } else {
        (Color32::from_rgb(222, 196, 152), Color32::from_rgb(120, 92, 56), Color32::from_rgba_unmultiplied(150, 112, 62, 46))
    };
    p.rect(r, 0, face, Stroke::new(1.0, line), StrokeKind::Inside);
    // Maserung oder Walzrichtung: feine Linien in Richtung der Länge
    let mut y = r.min.y + 5.0;
    while y < r.max.y {
        p.hline(r.x_range(), y, Stroke::new(1.0, fine));
        y += 7.0;
    }
    for q in s.rests.iter().filter(|q| q.dx.min(q.dy) >= REST_MIN) {
        let (t, turn) = (size(q.dx, q.dy), q.dy > q.dx * 1.5);
        let (a, c) = if turn { (q.dy, q.dx) } else { (q.dx, q.dy) };
        let e = rect(q.x, q.y, q.dx, q.dy).shrink(2.0);
        for side in [[e.left_top(), e.right_top()], [e.left_bottom(), e.right_bottom()], [e.left_top(), e.left_bottom()], [e.right_top(), e.right_bottom()]] {
            p.extend(egui::Shape::dashed_line(&side, Stroke::new(1.0, line), 5.0, 4.0));
        }
        text(e.center(), pp::font_for(&t, a * k * 0.8, c * k * 0.5, 12.0), turn, &t, false);
    }
    let mouse = resp.hover_pos();
    let mut tip = None;
    for t in &s.items {
        let q = rect(t.x, t.y, t.dx, t.dy);
        let c = color(t.part);
        let on = mark == Some(t.part);
        p.rect(q, 0, Color32::from_rgb(c[0], c[1], c[2]), Stroke::new(if on { 3.0 } else { 1.0 }, if on { ACCENT } else { ink }), StrokeKind::Inside);
        let i = 2.5;
        let e = q.shrink(i);
        for (on, l) in sides(t, &inp.opts.edges(&inp.parts[t.part])).iter().zip([[e.left_bottom(), e.right_bottom()], [e.left_top(), e.right_top()], [e.left_top(), e.left_bottom()], [e.right_top(), e.right_bottom()]]) {
            if *on {
                p.line_segment(l, Stroke::new(3.0, Color32::from_rgb(194, 65, 12)));
            }
        }
        let turn = t.dy > t.dx * 1.3;
        let (a, h) = if turn { (t.dy * k, t.dx * k) } else { (t.dx * k, t.dy * k) };
        let name = part_name(inp, t.part, &|k| tx.t(k));
        let sz = if t.turned { size(t.dy, t.dx) } else { size(t.dx, t.dy) };
        let (f, g) = (pp::font_for(&name, a * 0.86, h * 0.4, 13.0), pp::font_for(&sz, a * 0.86, h * 0.34, 11.0));
        // zu klein für zwei Zeilen: wenigstens die Nummer
        if f < 7.0 || g < 6.0 {
            text(q.center(), (h * 0.7).min(a * 0.6).min(12.0), false, &(t.part + 1).to_string(), true);
        } else {
            let d = |v: f64| if turn { vec2(v as f32, 0.0) } else { vec2(0.0, v as f32) };
            text(q.center() - d(g * 0.62), f, turn, &name, true);
            text(q.center() + d(f * 0.66), g, turn, &sz, false);
        }
        if mouse.is_some_and(|m| q.contains(m)) {
            *hot = Some(t.part);
            tip = Some(t);
        }
    }
    if cuts && inp.opts.through() {
        let red = Color32::from_rgb(200, 30, 40);
        for c in &s.cuts {
            p.line_segment([at(c.a[0], c.a[1]), at(c.b[0], c.b[1])], Stroke::new(1.6, red));
        }
        let mut n = 0;
        for (i, (c, many)) in cut_steps(&s.cuts).iter().enumerate() {
            let first = &s.cuts[n];
            n += *many as usize;
            // ganz auf der Platte, auch wenn der Schnitt am Rand liegt
            let a = r.shrink((r.size().min_elem() * 0.4).min(8.0)).clamp(at(first.a[0], first.a[1]) + if c.along { vec2(9.0, 0.0) } else { vec2(0.0, -9.0) });
            p.circle_filled(a, 7.5, red);
            p.text(a, Align2::CENTER_CENTER, i + 1, theme::font(if i < 9 { 9.5 } else { 8.0 }, W::Semi), Color32::from_rgb(255, 255, 254));
        }
    }
    crate::lighttheme::keep(ui.ctx(), ui.layer_id(), from);
    if let Some(t) = tip {
        let q = &inp.parts[t.part];
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(RichText::new(part_name(inp, t.part, &|k| tx.t(k))).strong());
            let u = unitfld::unit();
            ui.label(format!("{}: {} {u}", tx.t("pnl.done"), size(q.l, q.w)));
            let c = inp.opts.cut_size(q);
            if c != [q.l, q.w] {
                ui.label(format!("{}: {} {u}", tx.t("pnl.cut"), size(c[0], c[1])));
            }
            ui.label(format!("X {} · Y {}", dim(t.x), dim(t.y)));
        });
    }
}

/// Teileliste als CSV; so liest sie „Liste einfügen“ auch wieder ein
fn csv(tx: &Texts, inp: &Input) -> String {
    let comma = comma(tx);
    let sep = if comma { ";" } else { "," };
    let num = |v: f64| {
        let t = dim(v);
        if comma { t.replace('.', ",") } else { t }
    };
    let cell = |s: &str| {
        // eine Tabelle soll keinen Namen als Formel ausrechnen
        let s = if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s.to_string() };
        if s.contains(['"', ';', ',']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let u = unitfld::unit();
    let head = [tx.t("pnl.name"), format!("{} ({u})", tx.t("pnl.l")), format!("{} ({u})", tx.t("pnl.w")), tx.t("pnl.n"), tx.t(if inp.opts.shear() { "pnl.roll" } else { "pnl.grain" }), tx.t("pnl.edges"), format!("{} {} ({u})", tx.t("pnl.cut"), tx.t("pnl.l")), format!("{} {} ({u})", tx.t("pnl.cut"), tx.t("pnl.w"))];
    let mut lines = vec![head.iter().map(|h| cell(h)).collect::<Vec<_>>().join(sep)];
    for (i, p) in inp.parts.iter().enumerate() {
        let c = inp.opts.cut_size(p);
        let g = tx.t(&format!("pnl.g.{}", match p.grain { Grain::Any => "any", Grain::Along => "along", Grain::Across => "across" }));
        let e: String = p.edges.iter().map(|e| if *e { '1' } else { '0' }).collect();
        lines.push([cell(&part_name(inp, i, &|k| tx.t(k))), cell(&num(p.l)), cell(&num(p.w)), p.n.to_string(), g, e, cell(&num(c[0])), cell(&num(c[1]))].join(sep));
    }
    format!("\u{feff}{}\r\n", lines.join("\r\n"))
}

impl App {
    pub(crate) fn panel_open(&mut self) {
        if self.ex.panel.is_none() {
            let last = Settings::load().get(STORE);
            let mode = self.project.machine_mode(self.project.active).to_string();
            self.ex.panel = Some(PanelWin::new(self.project.data.get(KEY), last.as_deref(), &mode));
        }
    }

    /// jedes Bild
    pub(crate) fn panel_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.panel.take() else { return };
        // inzwischen ein anderes Projekt offen
        if self.project.data.get(KEY) != w.saved.as_ref() {
            w.reload(self.project.data.get(KEY));
        }
        let was = w.inp.clone();
        let cur = crate::costwin::load(Settings::load().get(crate::costwin::KEY).as_deref()).currency;
        let act = w.ui(ctx, &self.tx, self.project.bed, self.ed.sel.len(), &cur);
        if w.inp != was {
            w.note = None;
        }
        if !ctx.input(|i| i.pointer.any_down()) || act == Act::Close {
            self.panel_keep(&mut w);
        }
        match act {
            Act::None => {}
            Act::Close => return self.panel_store(&w),
            Act::Selection => self.panel_selection(&mut w),
            Act::Csv => self.panel_csv(&mut w),
            Act::Print | Act::Labels => self.panel_print(&mut w, act == Act::Labels, &cur),
            // fertig: das Fenster macht den Blick auf die Zeichnung frei, der Plan bleibt im Projekt
            Act::Insert => {
                if self.panel_insert(&mut w) {
                    return self.panel_store(&w);
                }
            }
        }
        self.ex.panel = Some(w);
    }

    /// Stand ins Projekt; ohne Teile steht dort nichts
    fn panel_keep(&mut self, w: &mut PanelWin) {
        let d = w.data();
        if d == w.saved {
            return;
        }
        match &d {
            Some(v) => drop(self.project.data.insert(KEY.into(), v.clone())),
            None => drop(self.project.data.shift_remove(KEY)),
        }
        w.saved = d;
    }
    /// Platten und Werte fürs nächste Projekt
    fn panel_store(&mut self, w: &PanelWin) {
        let mut own = crate::natstore::Store::load();
        own.set(STORE, json!({ "boards": w.inp.boards, "opts": w.inp.opts, "label": LABELS[w.form].key }).to_string());
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
    }

    /// Auswahl in der Zeichnung → Zeilen: je Teil sein Rahmen, gleiche zusammengezählt
    fn panel_selection(&mut self, w: &mut PanelWin) {
        let sel: Vec<usize> = crate::edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect();
        let all = self.project.shapes();
        let mut found: Vec<(f64, f64, u32)> = vec![];
        for u in crate::nestwin::units(all, &sel, self.project.bed) {
            let b = u.iter().filter_map(|&i| shapes::shape_bounds(&all[i])).reduce(|a, b| shapes::Bounds { min_x: a.min_x.min(b.min_x), min_y: a.min_y.min(b.min_y), max_x: a.max_x.max(b.max_x), max_y: a.max_y.max(b.max_y) });
            let Some(b) = b else { continue };
            let r = |v: f64| (v / MM_TO_PX * 100.0).round() / 100.0;
            let (l, h) = (r(b.max_x - b.min_x), r(b.max_y - b.min_y));
            if !(l > 0.0 && h > 0.0) {
                continue;
            }
            match found.iter_mut().find(|f| (f.0 - l).abs() < 0.05 && (f.1 - h).abs() < 0.05) {
                Some(f) => f.2 += 1,
                None => found.push((l, h, 1)),
            }
        }
        let n: u32 = found.iter().map(|f| f.2).sum();
        let room = MAX_ROWS - w.inp.parts.len();
        w.inp.parts.extend(found.into_iter().take(room).map(|(l, h, n)| Part { l, w: h, n: n.min(pl::MAX_ITEMS), ..Part::default() }));
        w.note = Some(if n > 0 { (self.tx.tv("pnl.taken", &[("n", n.to_string())]), false) } else { (self.tx.t("pnl.takenNone"), true) });
    }

    fn panel_csv(&mut self, w: &mut PanelWin) {
        let d = crate::filedlg::FileDialog::new().set_title(self.tx.t("pnl.csvTip")).add_filter("CSV", &["csv"]).set_file_name(self.tx.t("pnl.csvFile"));
        let Some(p) = d.save_file() else { return };
        w.note = Some(match std::fs::write(&p, csv(&self.tx, &w.inp).as_bytes()) {
            Ok(()) => (self.tx.tv("pnl.csvSaved", &[("p", p.display().to_string())]), false),
            Err(e) => (self.tx.tv("gcw.saveError", &[("e", e.to_string())]), true),
        });
    }

    /// Plan oder Etiketten als Seite
    fn panel_html(&self, w: &PanelWin, labels: Option<(usize, u32)>, cur: &str, date: &str) -> Option<String> {
        let (p, inp, tx) = (w.ready()?, &w.inp, &self.tx);
        let mut facts: Vec<(String, String)> = facts(tx, inp, p, cur).into_iter().map(|(_, k, v)| (k, v)).collect();
        let o = &inp.opts;
        let u = unitfld::unit();
        let bare = |k: &str| tx.t(k).trim_end_matches(" (mm)").to_string();
        let mut add = |k: &str, v: f64| facts.push((bare(k), format!("{} {u}", dim(v))));
        match o.tool {
            Tool::Router => add("pnl.gap", o.cut()),
            Tool::Saw => add("pnl.kerf", o.cut()),
            Tool::Shear if o.reach > 0.0 => add("pnl.reach", o.reach),
            Tool::Shear => {}
        }
        if o.edge() > 0.0 || !o.shear() {
            add("pnl.trim", o.edge());
        }
        let name = self.panel_name();
        let pg = Page { title: &name, date, facts: &facts, tr: &|k| tx.t(k), len: &dim, unit: u };
        Some(match labels {
            Some((k, used)) => pp::label_page(inp, p, &pg, &LABELS[k], used),
            None => pp::plan_page(inp, p, &pg),
        })
    }
    fn panel_name(&self) -> String {
        self.path.as_deref().and_then(|p| std::path::Path::new(p).file_stem()).map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| self.tx.t("pnl.title"))
    }

    fn panel_print(&mut self, w: &mut PanelWin, labels: bool, cur: &str) {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let date = crate::sheetwin::local_text(secs, &self.tx.lang);
        let which = labels.then(|| w.labels.take().unwrap_or((w.form, 0)));
        let Some(doc) = self.panel_html(w, which, cur, &date) else { return };
        let f = crate::sheetwin::print_dir().join(if labels { "cnc-craft-labels.html" } else { "cnc-craft-cut-plan.html" });
        let r = std::fs::write(&f, doc.as_bytes()).map_err(|e| e.to_string()).and_then(|_| crate::sheetwin::open_in_browser(&f));
        w.note = Some(match r {
            Ok(()) => (self.tx.t("pnl.printed"), false),
            Err(e) => (self.tx.tv("nat.sheet.browserErr", &[("e", e)]), true),
        });
    }

    /// je verschiedene Platte ein Bett mit den Teilen als Rechtecke; das gezeigte Bett zuerst, wenn es leer ist
    fn panel_insert(&mut self, w: &mut PanelWin) -> bool {
        let Some(p) = w.ready().cloned() else { return false };
        if self.link.has_job() || self.plot.sending() {
            w.note = Some((self.tx.t("pnl.jobRuns"), true));
            return false;
        }
        let (before, here) = (self.project.beds.clone(), self.project.active);
        let layer = self.project.cut_layer();
        let mut first = None;
        let mut free = self.project.shapes().is_empty().then_some(self.project.active);
        for s in &p.sheets {
            let i = free.take().unwrap_or_else(|| self.project.add_bed());
            first = first.or(Some(i));
            let made: Vec<Value> = s
                .items
                .iter()
                .map(|t| {
                    let [x, y, r, b] = [t.x, t.y, t.x + t.dx, t.y + t.dy].map(|v| v * MM_TO_PX);
                    let mut v = crate::edit::polyline(&mut self.seed, &[Pt { x, y }, Pt { x: r, y }, Pt { x: r, y: b }, Pt { x, y: b }], true, "outside");
                    if let Some(l) = &layer {
                        v["laserLayerId"] = json!(l);
                    }
                    v
                })
                .collect();
            self.project.beds[i].extend(made);
            let more = if s.n > 1 { format!(" ({} ×)", s.n) } else { String::new() };
            let name: String = format!("{} {}{more}", self.tx.t("pnl.board"), numbers(s)).chars().take(40).collect();
            // einen eigenen Namen des leeren Betts nicht überschreiben
            if self.project.bed_name(i).is_empty() {
                self.project.set_bed_field(i, "name", Some(json!(name)));
            }
        }
        let Some(first) = first else { return false };
        self.project.set_active(first);
        self.ed.sel = (0..self.project.shapes().len()).collect();
        self.ed.record_beds(&mut self.project, before);
        self.ed.came_from(here);
        self.refresh(true);
        let n: usize = p.sheets.iter().map(|s| s.items.len()).sum();
        let m = self.tx.tv("pnl.placed", &[("n", n.to_string()), ("b", p.sheets.len().to_string())]);
        self.log(m);
        true
    }

    /// Bild fürs Handbuch und zur Prüfung (lookscene.rs)
    pub(crate) fn panel_scene(&mut self, s: &Value) {
        self.panel_open();
        let Some(mut w) = self.ex.panel.take() else { return };
        if s["sample"] == true {
            w.inp = Input { parts: sample(&self.tx), boards: vec![Board { price: 34.0, l: 2500.0, w: 1250.0, ..Board::default() }], opts: Opts { tool: if s["saw"] == true { Tool::Saw } else { Tool::Router }, ..Opts::default() } };
        }
        if let Some(i) = s.get("plan").and_then(|v| serde_json::from_value::<Input>(v.clone()).ok()) {
            w.inp = clean(i);
        }
        w.done = Some((w.inp.clone(), pl::plan(&w.inp)));
        w.hot = s["hot"].as_u64().map(|v| v as usize);
        if s["paste"].is_string() {
            w.paste = s["paste"].as_str().map(String::from);
        }
        if s["labels"] == true {
            w.labels = Some((w.form, 0));
        }
        self.panel_keep(&mut w);
        if s["insert"] == true && self.panel_insert(&mut w) {
            return;
        }
        // Druckseiten zum Anschauen: { "save": "/…/plan.html", "saveLabels": "/…/labels.html" }
        for (k, l) in [("save", None), ("saveLabels", Some((s["form"].as_u64().unwrap_or(0) as usize % LABELS.len(), 0)))] {
            if let (Some(f), Some(doc)) = (s[k].as_str(), self.panel_html(&w, l, "€", "2026-12-23")) {
                let _ = std::fs::write(f, doc);
            }
        }
        self.ex.panel = Some(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(l: &str) -> Texts {
        Texts::new(l)
    }
    fn full(tx: &Texts) -> Input {
        Input { parts: sample(tx), boards: vec![Board { price: 34.0, ..Board::default() }], opts: Opts { tool: Tool::Saw, ..Opts::default() } }
    }

    #[test]
    fn a_damaged_plan_is_repaired() {
        let i: Input = serde_json::from_value(json!({
            "parts": [{ "name": "a\nb", "l": -5, "w": 1e12, "n": 4_000_000 }, {}],
            "boards": [{ "l": 0, "w": 500, "n": 5000, "price": -3 }],
            "opts": { "kerf": -1, "gap": 1e9, "trim": 12, "rim": 1e9, "reach": -7 }
        }))
        .unwrap();
        let i = clean(i);
        assert_eq!((i.parts[0].name.as_str(), i.parts[0].l, i.parts[0].w, i.parts[0].n), ("ab", 100.0, MAX_LEN, pl::MAX_ITEMS));
        assert_eq!((i.boards[0].l, i.boards[0].n, i.boards[0].price), (1000.0, 999, 0.0));
        assert_eq!((i.opts.kerf, i.opts.gap, i.opts.trim, i.opts.rim, i.opts.reach), (0.0, 500.0, 12.0, 500.0, 0.0));
        // etwas ganz anderes an der Stelle: leere Liste, kein Absturz
        let w = PanelWin::new(Some(&json!([1, 2])), Some("kaputt"), "laser");
        assert!(w.inp.parts.is_empty() && w.inp.boards.len() == 1 && w.inp.opts.gap == 2.0);
    }

    #[test]
    fn the_plan_survives_saving_and_the_boards_the_next_project() {
        let t = tx("de");
        let i = full(&t);
        let v = serde_json::to_value(&i).unwrap();
        let w = PanelWin::new(Some(&v), None, "mill");
        assert_eq!((&w.inp, w.data()), (&i, Some(v)));
        let last = json!({ "boards": i.boards, "opts": i.opts, "label": "70x37" }).to_string();
        let w = PanelWin::new(None, Some(&last), "mill");
        assert_eq!((w.inp.parts.len(), &w.inp.boards, &w.inp.opts, LABELS[w.form].key), (0, &i.boards, &i.opts, "70x37"));
        // ohne Teile steht nichts im Projekt
        assert_eq!(w.data(), None);
    }

    #[test]
    fn names_do_not_start_a_new_plan() {
        let a = full(&tx("de"));
        let mut b = a.clone();
        b.parts[0].name = "anders".into();
        assert!(same_plan(&a, &b));
        b.parts[0].n += 1;
        assert!(!same_plan(&a, &b));
    }

    #[test]
    fn the_csv_can_be_pasted_again() {
        for l in ["de", "en"] {
            let t = tx(l);
            let mut i = full(&t);
            i.parts[1].name = "=1+1; \"x\"".into();
            i.parts[2].l = 560.5;
            i.parts[3].grain = Grain::Across;
            let text = csv(&t, &i);
            assert!(text.starts_with('\u{feff}') && text.contains("'=1+1"), "{text}");
            i.parts[1].name = "Boden".into();
            let text = csv(&t, &i);
            let (back, bad) = pl::read_list(text.trim_start_matches('\u{feff}'), &read_len, &["any", "along", "across"].map(|k| t.t(&format!("pnl.g.{k}"))));
            assert_eq!((back, bad), (i.parts, 0), "{l}: {text}");
        }
    }

    #[test]
    fn every_language_has_all_texts() {
        for (l, _) in crate::texts::LANGS {
            let t = tx(l);
            let mut i = full(&t);
            for tool in [Tool::Router, Tool::Saw, Tool::Shear] {
                i.opts.tool = tool;
                let p = pl::plan(&i).unwrap();
                for (a, b, c) in facts(&t, &i, &p, "€") {
                    assert!(![&a, &b, &c].iter().any(|x| x.contains("pnl.") || x.contains('{')) && a.contains(&c), "{l}: {a} {b} {c}");
                }
            }
            for k in ["routerHint", "sawHint", "shearHint", "shearFits", "rollHint", "r.alongTip", "r.acrossTip"] {
                assert!(!t.t(&format!("pnl.{k}")).starts_with("pnl."), "{l} {k}");
            }
            for k in ["kerf", "gap", "reach", "trim", "band", "spare"] {
                assert!(!t.t(&format!("pnl.{k}Tip")).starts_with("pnl."), "{l} {k}");
            }
        }
    }

    /// Fenster in allen Zuständen zeichnen; Etiketten und Liste offen
    #[test]
    fn the_window_draws() {
        let t = tx("de");
        for (parts, tool) in [(false, Tool::Saw), (true, Tool::Saw), (true, Tool::Router), (true, Tool::Shear)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut w = PanelWin::new(None, None, "mill");
            if parts {
                w.inp = full(&t);
                w.inp.opts.tool = tool;
                w.inp.parts.push(Part { l: 5000.0, w: 3000.0, ..Part::default() });
            }
            (w.paste, w.labels) = (Some("Seite;600;400;2\nMist".into()), Some((1, 3)));
            for k in 0..200 {
                let input = egui::RawInput { time: Some(k as f64 * 0.05), screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1400.0, 900.0))), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| {
                    let c = ui.ctx().clone();
                    assert_eq!(w.ui(&c, &t, [600.0, 400.0], 0, "€"), Act::None);
                });
                if k > 5 && w.done.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(w.ready().is_some(), parts);
            if parts {
                assert_eq!(w.ready().unwrap().missing, vec![(5, 1)]);
                // mit der Maus über die Zeilen und über die Platte: jedes Mal leuchtet das passende Teil
                (w.paste, w.labels) = (None, None);
                let mut seen = [std::collections::BTreeSet::new(), std::collections::BTreeSet::new()];
                for (side, x) in [(0, 120.0), (1, 760.0), (1, 900.0), (1, 1050.0)] {
                    for k in 0..70 {
                        let at = pos2(x, 60.0 + 10.0 * k as f32);
                        for _ in 0..2 {
                            let input = egui::RawInput { events: vec![egui::Event::PointerMoved(at)], screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1400.0, 900.0))), ..Default::default() };
                            let _ = ctx.run_ui(input, |ui| {
                                let c = ui.ctx().clone();
                                w.ui(&c, &t, [600.0, 400.0], 0, "€");
                            });
                        }
                        seen[side].extend(w.hot);
                    }
                }
                assert_eq!(seen[0].iter().copied().collect::<Vec<_>>(), (0..6).collect::<Vec<_>>());
                assert!(seen[1].len() >= 3 && !seen[1].contains(&5), "{:?}", seen[1]);
            }
        }
    }

    /// Teile aus der Zeichnung holen, planen, auf Betten legen, rückgängig
    #[test]
    fn from_the_drawing_and_back() {
        let mut t = crate::slots::tests::app();
        let a = &mut t.app;
        let k = MM_TO_PX;
        let mut rect = |x: f64, y: f64, w: f64, h: f64| crate::edit::polyline(&mut a.seed, &[Pt { x: x * k, y: y * k }, Pt { x: (x + w) * k, y: y * k }, Pt { x: (x + w) * k, y: (y + h) * k }, Pt { x: x * k, y: (y + h) * k }], true, "outside");
        // zwei gleiche Teile, eines davon mit Loch, und ein anderes
        let list = vec![rect(0.0, 0.0, 100.0, 60.0), rect(20.0, 20.0, 10.0, 10.0), rect(120.0, 0.0, 100.0, 60.0), rect(0.0, 100.0, 40.0, 80.0)];
        a.project.shapes_mut().extend(list.clone());
        a.ed.sel = (0..4).collect();
        a.panel_open();
        let mut w = a.ex.panel.take().unwrap();
        a.panel_selection(&mut w);
        let got: Vec<(f64, f64, u32)> = w.inp.parts.iter().map(|p| (p.l, p.w, p.n)).collect();
        assert_eq!(got, vec![(100.0, 60.0, 2), (40.0, 80.0, 1)]);
        // Platten, auf die nur ein Teil passt: zwei gleiche und eine andere
        w.inp.boards = vec![Board { l: 110.0, w: 85.0, ..Board::default() }];
        w.inp.opts = Opts { trim: 0.0, ..Opts::default() };
        w.done = Some((w.inp.clone(), pl::plan(&w.inp)));
        let n = w.ready().unwrap().sheets.len();
        assert_eq!((w.ready().unwrap().count, n), (3, 2));
        assert!(a.panel_insert(&mut w));
        // das volle Bett bleibt, je verschiedene Platte ein neues; das erste neue ist offen und ausgewählt
        assert_eq!((a.project.beds.len(), a.project.active), (3, 1));
        assert_eq!(a.project.beds[0], list);
        assert!((1..3).any(|i| a.project.bed_name(i).ends_with("(2 ×)")));
        let parts: Vec<(f64, f64)> = a.project.beds[1..].iter().flatten().map(|s| shapes::shape_bounds(s).unwrap()).map(|b| ((b.max_x - b.min_x) / k, (b.max_y - b.min_y) / k)).collect();
        assert_eq!(parts.len(), 2);
        assert!(parts.contains(&(100.0, 60.0)) && (parts.contains(&(40.0, 80.0)) || parts.contains(&(80.0, 40.0))), "{parts:?}");
        assert_eq!(a.ed.sel.len(), a.project.shapes().len());
        assert!(a.ed.undo(&mut a.project));
        // die neuen Betten sind wieder weg, und zu sehen ist das Bett von vorher
        assert!((a.project.beds.len(), a.project.active) == (1, 0) && a.project.beds[0] == list);
        // steht im Projekt und zählt als Änderung; ohne Teile verschwindet es wieder
        a.panel_keep(&mut w);
        assert_eq!(a.project.data.get(KEY), w.data().as_ref());
        w.inp.parts.clear();
        a.panel_keep(&mut w);
        assert_eq!(a.project.data.get(KEY), None);
        // ein anderes Projekt bringt seinen eigenen Plan mit
        let other = Input { parts: vec![Part::default()], ..Input::default() };
        w.reload(Some(&serde_json::to_value(&other).unwrap()));
        assert_eq!(w.inp, other);
    }

    /// nichts Fremdes in der Druckseite, alle Texte da
    #[test]
    fn the_printed_pages_are_complete() {
        for (l, _) in crate::texts::LANGS {
            let mut t = crate::slots::tests::app();
            t.app.tx = tx(l);
            let mut w = PanelWin::new(None, None, "mill");
            w.inp = full(&t.app.tx);
            w.inp.parts[0].name = "<img src=x>".into();
            for tool in [Tool::Router, Tool::Saw, Tool::Shear] {
                (w.inp.opts.tool, w.inp.opts.reach) = (tool, 2500.0);
                w.done = Some((w.inp.clone(), pl::plan(&w.inp)));
                for which in [None, Some((0, 0)), Some((4, 7))] {
                    let h = t.app.panel_html(&w, which, "€", "heute").unwrap();
                    assert!(!h.contains("pnl.") && !h.contains("<img") && h.contains("&lt;img"), "{l}");
                }
            }
        }
    }
}
