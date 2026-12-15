//! DAS HAUPTFENSTER WIE IN DER APP (gemessen an der Tauri-App bei 1440 × 900 Punkten): Kopfleiste, linke Werkzeugleiste,
//! Befehlsleiste mit zweiter Zeile, Betten, Zeichenfläche, Verlauf-Leiste und rechtes Feld mit Maschinen-Umschalter,
//! Job-Leiste, Reitern und Konsole. Was das Probestück schon kann, ist bedienbar; alles andere ist sichtbar, aber grau,
//! mit dem Hinweis „noch nicht im Probestück“. Nichts hier bewegt eine Maschine: Verbinden, Start und Stopp sind aus.
use crate::edit::{self, Tool};
use crate::histkind::{self, Kind};
use crate::project::{self, Seg, MM_TO_PX, MODES};
use crate::theme::{self, Btn, Look, Slot, W};
use crate::theme::{ACCENT, ACCENT_GLOW, BG_APP, BG_INPUT, BG_PANEL, BG_PANEL2, BORDER, BORDER_SUBTLE, DANGER, DIM, MUTED, SUCCESS, TEXT, WARNING};
use crate::view2d::fix;
use crate::{machtab, texts, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Pos2, Rect, RectAlign, Response, Sense, Stroke, StrokeKind, UiBuilder, Vec2};

/// Farbe „Info“ der App (--color-info) und der Eigenschafts-Schritte im Verlauf
const INFO: Color32 = Color32::from_rgb(0x37, 0xa6, 0xff);
const PROPS: Color32 = Color32::from_rgb(0xa9, 0x8b, 0xff);
const PLASMA: Color32 = Color32::from_rgb(0xf7, 0x67, 0x07);
/// so viele Verlauf-Schritte zeigt die Leiste (SHOWN in src-ui/histbar.rs)
const HIST_SHOWN: usize = 40;
/// ab so vielen Linienstücken wird die Auswahl nur als Rahmen gezeigt
const SEL_MAX_SEGS: usize = 40_000;

/// Zeichen der Verlauf-Leiste (src-ui/histbar.rs, Strich 2)
const HIST_ICONS: [(&str, &str); 9] = [
    ("start", r#"<path d="M6 21V4"/><path d="M6 4h11l-2.5 4 2.5 4H6"/>"#),
    ("add", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("del", r#"<path d="M4 7h16M10 7V4.5h4V7M6.5 7l1 13h9l1-13"/>"#),
    ("move", r#"<path d="M12 3v18M3 12h18"/><path d="M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"/>"#),
    ("edit", r#"<path d="M5 18C8 7 16 17 19 6"/><rect x="3" y="16" width="4" height="4" rx=".5"/><rect x="17" y="4" width="4" height="4" rx=".5"/>"#),
    ("props", r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#),
    ("bar", r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6"/><path d="M3 4v4.5h4.5"/><path d="M12 7.5V12l3 2"/>"#),
    ("hide", r#"<path d="M6 6l12 12M18 6L6 18"/>"#),
    ("other", r#"<circle cx="5.5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="18.5" cy="12" r="1.6"/>"#),
];
/// Zeichen der zweiten Befehlszeile (src-wasm/panels.rs)
const ICO_SHOW_TOOLS: &str = r#"<path d="M9 3h6v6H9z"/><path d="M9.5 9l-.5 9 3 3 3-3-.5-9"/><path d="M9.3 12.5l5.4-2M9.2 16l5.6-2.2"/>"#;
const ICO_SNAP_OBJ: &str = r#"<path d="M6 4v8a6 6 0 0012 0V4h-4v8a2 2 0 01-4 0V4z"/><path d="M6 7.5h4M14 7.5h4"/>"#;
const ICO_SNAP_GRID: &str = r#"<rect x="4" y="4" width="16" height="16"/><path d="M4 9.3h16M4 14.6h16M9.3 4v16M14.6 4v16"/>"#;

/// Spalten der großen Aufklapp-Tafeln: Überschrift, Farbe, Einträge
type Board = &'static [(&'static str, Color32, &'static [&'static str])];
const ORANGE: Color32 = theme::FLY_ORANGE;
const PINK: Color32 = theme::FLY_PINK;
const TEAL: Color32 = theme::FLY_TEAL;
const GENERATORS: Board = &[
    ("boxes", ORANGE, &["boxgen", "shapeBox", "foldBox", "birdhouse", "candyHolder", "shelf", "divider"]),
    ("deco", PINK, &["nameGen", "ornament", "family", "letterTopper", "wordTiles", "birth", "shadowBox", "slotOrnament", "mandala", "puzzle", "keychain", "frame"]),
    ("tech", TEAL, &["gear", "hinge", "joint", "scale", "vent", "own", "qrCode", "label"]),
];
const EXTRAS: Board = &[
    ("prep", ORANGE, &["nest", "strips", "surface", "shapeLib", "serial", "dimNames", "nodeGraph", "printCut", "fontTest"]),
    ("ornate", ACCENT, &["texture", "ridge", "moulding"]),
    ("check", PINK, &["materialTest", "testCard", "view3d", "stlExport"]),
];
const EDIT: Board = &[
    ("outline", ORANGE, &["offset", "fillet", "heal", "thickness", "dogbone", "centerFix"]),
    ("parts", PINK, &["array", "copiesOnPath", "patternFill", "tiles", "seamSplit", "longBoard", "splitParts", "relief", "keepOut"]),
    ("paths", ACCENT, &["joinLines", "explode", "textOnPath", "simplify", "perforate", "stencilBridge", "dedupe", "cutStart", "reverseDir"]),
];
/// Befehle, die das Probestück schon kann
const WORKING: [&str; 17] =
    ["importFile", "openProject", "saveProject", "exportVector", "gear", "rotateLeft", "rotateRight", "mirrorH", "mirrorV", "alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "line", "rect"];
/// „Bedingung“ (Skizze) fehlt noch: bleibt grau
const WORKING_TOOLS: [&str; 20] = [
    "line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "text", "pen", "node", "trim", "extend", "corner", "measure", "dim",
    "lineDim", "constrain",
];

/// Bahn-Arten im rechten Feld: Wert, Text, Hinweis, Zeichen
pub(crate) const PATH_MODES: [(&str, &str, &str, &str); 7] = [
    ("outside", "rp.modeOutside", "rp.modeOutsideTip", "diamond"),
    ("inside", "rp.modeInside", "rp.modeInsideTip", "hole"),
    ("on-line", "rp.modeOnLine", "rp.modeOnLineTip", "pencil"),
    ("pocket", "rp.modePocket", "rp.modePocketTip", "rect"),
    ("vcarve", "rp.modeVcarve", "rp.modeVcarveTip", "triangleDown"),
    ("drill", "rp.modeDrill", "rp.modeDrillTip", "screw"),
    ("face", "rp.modeFace", "rp.modeFaceTip", "wood"),
];

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Band([f64; 2], [f64; 2]),
    Move([f64; 2]),
}

/// Seite unter der Kopfleiste (Reiter oben)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Design,
    Sim,
    Library,
    Setup,
}

/// Zustand der Oberfläche (nicht in der Datei)
pub struct UiState {
    /// offene Seite (Entwurf oder Simulation)
    pub page: Page,
    pub rp_tab: usize,
    pub rp_sub: [usize; 3],
    pub console_open: bool,
    pub log: Vec<String>,
    /// zuletzt gewählte Form im Formen-Knopf links (und in den Knöpfen Kurven / Messen)
    pub shape_tool: Tool,
    pub curve_tool: Tool,
    pub measure_tool: Tool,
    pub lock_ratio: bool,
    pub snap_grid: bool,
    pub grid_step: f64,
    pub hist_shown: bool,
    drag: Drag,
    /// Eingabefelder rechts: X-Mitte, Y-Mitte, Breite, Höhe, Drehen, Tiefe
    fields: [String; 6],
    /// Fenster rund um 3D-Modelle (stlwin.rs)
    pub models: crate::stlwin::ModelWins,
}

impl UiState {
    pub fn new() -> Self {
        UiState {
            page: Page::Design,
            rp_tab: 0,
            rp_sub: [0; 3],
            console_open: false,
            log: Vec::new(),
            shape_tool: Tool::Rect,
            curve_tool: Tool::Pen,
            measure_tool: Tool::Measure,
            lock_ratio: true,
            snap_grid: false,
            grid_step: 1.0,
            hist_shown: true,
            drag: Drag::None,
            fields: Default::default(),
            models: Default::default(),
        }
    }
}

/// Hinweis aufteilen wie die Aufklapp-Listen der App: Name bis „ – “, „: “ oder „ (“; Taste aus der Klammer
pub fn split_tip(tip: &str) -> (String, Option<String>) {
    let cut = [" – ", ": ", " ("].iter().filter_map(|s| tip.find(s)).min().unwrap_or(tip.len());
    let label = tip[..cut].trim().to_string();
    let kbd = tip.find('(').and_then(|a| tip[a + 1..].find(')').map(|b| tip[a + 1..a + 1 + b].to_string())).filter(|k| !k.is_empty() && k.chars().count() <= 12);
    (label, kbd)
}

/// Zahl aus einem Eingabefeld (Komma oder Punkt); Rechnungen und Maßnamen wie in der App (calcnum.rs)
pub fn parse_num(s: &str) -> Option<f64> {
    crate::calcnum::eval(s)
}

fn text_w(ui: &egui::Ui, s: &str, f: egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_string(), f, TEXT).size().x
}

fn hist_icon(code: &str) -> (&'static str, &'static str) {
    HIST_ICONS.iter().copied().find(|(n, _)| *n == code).unwrap_or(HIST_ICONS[8])
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::Add => SUCCESS,
        Kind::Del => DANGER,
        Kind::Move => INFO,
        Kind::Edit => WARNING,
        Kind::Props => PROPS,
        Kind::Other => MUTED,
    }
}

fn mode_icon(mode: &str) -> &'static str {
    match mode {
        "laser" => "laser",
        "plasma" => "flame",
        "lathe" => "screw",
        "plotter" => "cut",
        _ => "endmill",
    }
}

fn fly_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(9)
        .inner_margin(5)
        .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
}

impl App {
    /// Hinweis eines Knopfs, der noch nicht geht
    fn not_yet(&self, tip_key: &str) -> String {
        let tip = self.tx.t(tip_key);
        format!("{tip}\n\n{}", self.tx.t("nat.notYet"))
    }

    pub fn log(&mut self, s: String) {
        self.st.log.push(s);
        if self.st.log.len() > 500 {
            self.st.log.remove(0);
        }
    }

    /// das ganze Fenster
    pub fn shell(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        let o = full.min;
        ui.painter().rect_filled(full, 0.0, BG_APP);
        let rp_w = 389.0f32.min((full.width() * 0.42).max(260.0));
        let top = o.y + 46.0;
        let right = Rect::from_min_max(pos2(full.max.x - rp_w, top), full.max);
        let nav = Rect::from_min_max(pos2(o.x, top), pos2(o.x + 52.0, full.max.y));
        let (x0, x1) = (o.x + 53.0, right.min.x - 1.0);
        let bar = Rect::from_min_max(pos2(x0, top), pos2(x1, o.y + 115.0));
        let beds = Rect::from_min_max(pos2(x0, o.y + 115.0), pos2(x1, o.y + 146.0));
        let hist_h = if self.st.hist_shown { 28.0 } else { 0.0 };
        let hist = Rect::from_min_max(pos2(x0, full.max.y - hist_h), pos2(x1, full.max.y));
        let canvas = Rect::from_min_max(pos2(x0, o.y + 146.0), pos2(x1, hist.min.y));
        let page = self.st.page;
        match page {
            Page::Design => {
                // Maus über dem Knoten-Editor: seine Tasten (Strg+Z/D/F) gehen nicht an die Zeichnung
                if !self.ex.ng.as_ref().is_some_and(|w| w.hovered) {
                    self.a9b_keys(ui.ctx());
                    self.a2_keys(ui.ctx());
                    self.keys(ui.ctx());
                }
                self.canvas(ui, canvas);
            }
            // Simulation: ganze Breite wie in der App; Start/Pause/Stopp hat die Seite selbst (Kasten „Job“, simtab.rs)
            Page::Sim => self.sim_page(ui, Rect::from_min_max(pos2(o.x, top), full.max)),
            // Bibliothek: ebenso links vom rechten Feld (libtab.rs)
            Page::Library => self.lib_page(ui, Rect::from_min_max(pos2(o.x, top), pos2(x1, full.max.y))),
            // Einrichten: nur „Anschlüsse“ (setuptab.rs)
            Page::Setup => self.setup_page(ui, Rect::from_min_max(pos2(o.x, top), pos2(x1, full.max.y))),
        }
        self.header(ui, Rect::from_min_max(o, pos2(full.max.x, top)));
        if page == Page::Design {
            self.nav(ui, nav);
            self.toolbar(ui, bar);
            self.bed_bar(ui, beds);
            if self.st.hist_shown {
                self.hist_bar(ui, hist);
            }
        }
        if page != Page::Sim {
            self.right_panel(ui, right);
        }
    }

    // ------------------------------------------------------------------ Kopfleiste

    fn header(&mut self, ui: &mut egui::Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        // Marke
        self.icons.paint(&ctx, &p, "endmill", Rect::from_min_size(r.min + vec2(14.0, 13.0), Vec2::splat(20.0)), ACCENT_GLOW.gamma_multiply(1.0).to_opaque().lerp_to_gamma(ACCENT, 0.7));
        let f = theme::font(15.0, W::Bold);
        let g1 = p.layout_no_wrap("CNC".into(), f.clone(), TEXT);
        let w1 = g1.size().x;
        let y = r.center().y - g1.size().y / 2.0;
        p.galley(pos2(r.min.x + 41.0, y), g1, TEXT);
        p.galley(pos2(r.min.x + 41.0 + w1 + 3.0, y), p.layout_no_wrap("Craft".into(), f, ACCENT), ACCENT);
        // Seiten-Reiter: Entwurf, Simulation, Bibliothek, Einrichten (dort nur „Anschlüsse“)
        let tf = theme::font(11.05, W::Semi);
        let mut x = r.min.x + 145.0;
        for (i, (key, icon)) in [("nav.cam", "palette"), ("nav.sim", "clap"), ("nav.library", "books"), ("nav.setup", "gear")].into_iter().enumerate() {
            let text = self.tx.t(key);
            let w = 14.0 + 13.0 + 6.0 + text_w(ui, &text, tf.clone()) + 14.0;
            let tr = Rect::from_min_size(pos2(x, r.min.y), vec2(w, 45.0));
            let page = [Some(Page::Design), Some(Page::Sim), Some(Page::Library), Some(Page::Setup)][i];
            let resp = ui.allocate_rect(tr, if page.is_some() { Sense::click() } else { Sense::hover() });
            let on = page == Some(self.st.page);
            if resp.clicked() {
                if let Some(pg) = page {
                    self.st.page = pg;
                }
            }
            let col = if on || resp.hovered() { TEXT } else { MUTED };
            self.icons.paint(&ctx, &p, icon, Rect::from_min_size(pos2(x + 14.0, r.min.y + 16.0), Vec2::splat(13.0)), col);
            p.text(pos2(x + 14.0 + 13.0 + 6.0, tr.center().y), Align2::LEFT_CENTER, text, tf.clone(), col);
            if on {
                let a = pos2(tr.min.x + 12.0, tr.max.y - 1.25);
                let b = pos2(tr.max.x - 12.0, tr.max.y - 1.25);
                p.line_segment([a, b], Stroke::new(6.0, ACCENT.gamma_multiply(0.18)));
                p.line_segment([a, b], Stroke::new(2.5, ACCENT));
            } else if page.is_none() {
                resp.on_hover_text(self.not_yet(key));
            }
            x += w + 3.5;
        }
        // rechte Seite
        let right = |dx: f32, w: f32| Rect::from_min_size(pos2(r.max.x - dx, r.min.y + 10.0), vec2(w, 26.0));
        let tips = [("heart", 447.0, "support.btnTip", Some(theme::HEART), 12.0), ("camera", 413.0, "cam.btnTip", None, 14.0), ("sun", 345.0, "theme.tip", None, 14.0)];
        for (icon, dx, tip, tint, size) in tips {
            // Herz (Unterstützen) und Sonne (hell/dunkel) gehen, die Kamera noch nicht (a2.rs)
            let works = icon != "camera";
            let on = (icon == "heart" && self.a2.support) || (icon == "sun" && self.a2.light);
            let resp = theme::icon_button(ui, &mut self.icons, Look::Round, Slot::At(right(dx, 26.0)), icon, size, on, works, tint);
            let resp = if works { resp.on_hover_text(self.tx.t(tip)) } else { resp.on_hover_text(self.not_yet(tip)) };
            match icon {
                "heart" => self.support_popup(&resp),
                "sun" if resp.clicked() => self.toggle_theme(),
                _ => {}
            }
        }
        let info = theme::icon_button(ui, &mut self.icons, Look::Round, Slot::At(right(379.0, 26.0)), "info", 14.0, self.a2.about, true, None);
        if info.on_hover_text(self.tx.t("upd.aboutTip")).clicked() {
            self.a2.about = !self.a2.about;
        }
        // Einheit (mm/Zoll): nur Anzeige
        let mm = right(311.0, 30.0);
        let resp = ui.allocate_rect(mm, Sense::click());
        p.rect_stroke(mm, 13, Stroke::new(1.0, if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(mm.center(), Align2::CENTER_CENTER, crate::unitfld::unit(), theme::font(9.36, W::Bold), MUTED);
        let inch = crate::unitfld::inch();
        if resp.on_hover_text(self.tx.t(if inch { "unit.tipIn" } else { "unit.tipMm" })).clicked() {
            self.unit_choose(!inch);
        }
        // Sprache
        self.icons.paint(&ctx, &p, "globe", Rect::from_min_size(pos2(r.max.x - 273.0, r.min.y + 15.0), Vec2::splat(16.0)), MUTED);
        let lr = right(253.0, 170.0);
        ui.scope_builder(UiBuilder::new().max_rect(lr), |ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            let mut lang = self.tx.lang.clone();
            let shown = texts::LANGS.iter().find(|l| l.0 == lang).map(|l| l.1).unwrap_or("English");
            egui::ComboBox::from_id_salt("lang")
                .width(170.0 - 16.0)
                .selected_text(egui::RichText::new(shown).font(theme::font(9.75, W::Regular)))
                .show_ui(ui, |ui| {
                    for (c, name) in texts::LANGS {
                        ui.selectable_value(&mut lang, c.to_string(), name);
                    }
                })
                .response
                .on_hover_text(self.tx.t("nat.lang"));
            if lang != self.tx.lang {
                self.tx = crate::texts::Texts::new(&lang);
                self.store_lang();
            }
        });
        // Verbindung: das Probestück verbindet sich nie
        p.circle_filled(pos2(r.max.x - 61.0, r.min.y + 23.0), 4.0, DIM);
        p.text(pos2(r.max.x - 49.0, r.min.y + 23.0), Align2::LEFT_CENTER, self.tx.t("nav.offline"), theme::font(10.14, W::Semi), MUTED);
    }

    // ------------------------------------------------------------------ linke Leiste

    fn nav(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([pos2(r.max.x + 0.5, r.min.y), pos2(r.max.x + 0.5, r.max.y)], Stroke::new(1.0, BORDER));
        let at = |dy: f32| Slot::At(Rect::from_min_size(pos2(r.min.x + 7.0, r.min.y + dy), Vec2::splat(38.0)));
        let sep = |dy: f32| p.line_segment([pos2(r.min.x + 13.0, r.min.y + dy), pos2(r.min.x + 39.0, r.min.y + dy)], Stroke::new(1.0, BORDER));
        let tool = self.ed.tool;
        for (dy, t, tip) in [(8.0, Tool::Select, "tip.tool.select"), (50.0, Tool::Pan, "tip.tool.pan")] {
            if theme::icon_button(ui, &mut self.icons, Look::Strip, at(dy), t.name(), 20.0, tool == t, true, None).on_hover_text(self.tx.t(tip)).clicked() {
                self.set_tool(t);
            }
        }
        sep(96.5);
        // Formen
        let st = self.st.shape_tool;
        let resp = theme::icon_button(ui, &mut self.icons, Look::Strip, at(105.0), st.name(), 20.0, tool.draws(), true, None);
        theme::fly_tri(ui, resp.rect);
        let resp = resp.on_hover_text(self.tx.t("fly.shapes"));
        let items = ["line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter"];
        egui::Popup::menu(&resp).align(RectAlign::RIGHT_START).gap(8.0).frame(fly_frame()).show(|ui| {
            for name in items {
                let ok = WORKING_TOOLS.contains(&name);
                if self.fly_item(ui, name, &format!("tip.tool.{name}"), ACCENT, ok, 230.0).clicked() {
                    if let Some(t) = Tool::from_name(name) {
                        self.st.shape_tool = t;
                        self.set_tool(t);
                    }
                }
            }
        });
        let text_ok = WORKING_TOOLS.contains(&"text");
        let resp = theme::icon_button(ui, &mut self.icons, Look::Strip, at(147.0), "text", 20.0, tool == Tool::Text, text_ok, None);
        if resp.on_hover_text(self.tx.t("tip.tool.text")).clicked() {
            self.set_tool(Tool::Text);
        }
        for (dy, cur, on, fly, items) in [
            (189.0, self.st.curve_tool, tool.curves(), "fly.curves", &["pen", "node", "trim", "extend", "corner"][..]),
            (231.0, self.st.measure_tool, tool.measures(), "fly.measure", &["measure", "dim", "lineDim", "constrain"][..]),
        ] {
            let resp = theme::icon_button(ui, &mut self.icons, Look::Strip, at(dy), cur.name(), 20.0, on, true, None);
            theme::fly_tri(ui, resp.rect);
            let resp = resp.on_hover_text(self.tx.t(fly));
            egui::Popup::menu(&resp).align(RectAlign::RIGHT_START).gap(8.0).frame(fly_frame()).show(|ui| {
                for name in items {
                    let ok = WORKING_TOOLS.contains(name);
                    if self.fly_item(ui, name, &format!("tip.tool.{name}"), ACCENT, ok, 230.0).clicked() {
                        if let Some(t) = Tool::from_name(name) {
                            self.set_tool(t);
                        }
                    }
                }
            });
        }
        sep(277.5);
        for (dy, icon, fly, board) in [(286.0, "boxgen", "fly.generators", GENERATORS), (328.0, "extras", "fly.extras", EXTRAS)] {
            let resp = theme::icon_button(ui, &mut self.icons, Look::Strip, at(dy), icon, 20.0, false, true, None);
            theme::fly_tri(ui, resp.rect);
            let resp = resp.on_hover_text(self.tx.t(fly));
            egui::Popup::menu(&resp).align(RectAlign::RIGHT_START).gap(8.0).frame(fly_frame()).show(|ui| self.board(ui, board));
        }
        let h = r.height();
        for (dy, icon, tip) in [(172.0, "gcode", "rp.toMachineTip"), (130.0, "gcodeSave", "rp.saveGcodeTip"), (88.0, "simulate", "rp.simulateTip"), (46.0, "cost", "cost.tip")] {
            if h - dy < 370.0 {
                continue; // Fenster zu niedrig: nicht über die oberen Knöpfe legen
            }
            // dieselben Abläufe wie die Knöpfe im Reiter „Auftrag“ (jobwins.rs)
            let resp = theme::icon_button(ui, &mut self.icons, Look::Strip, at(h - dy), icon, 20.0, false, true, None);
            if resp.on_hover_text(self.tx.t(tip)).clicked() {
                let ctx = ui.ctx().clone();
                self.strip_job(&ctx, icon);
            }
        }
    }

    pub(crate) fn set_tool(&mut self, t: Tool) {
        if self.ed.tool != t {
            self.ed.line.clear();
            self.st.drag = Drag::None;
            self.dt_cancel();
        }
        if t.draws() {
            self.st.shape_tool = t;
        } else if t.curves() {
            self.st.curve_tool = t;
        } else if t.measures() {
            self.st.measure_tool = t;
        }
        self.ed.tool = t;
        self.con_tool_changed();
    }

    /// Eintrag einer Aufklapp-Liste: farbiges Kästchen mit Zeichen, Name, Taste
    fn fly_item(&mut self, ui: &mut egui::Ui, icon: &str, tip_key: &str, col: Color32, enabled: bool, w: f32) -> Response {
        let tip = self.tx.t(tip_key);
        let (label, kbd) = split_tip(&tip);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), if enabled { Sense::click() } else { Sense::hover() });
        let hover = enabled && resp.hovered();
        let a = if enabled { 1.0 } else { 0.38 };
        let p = ui.painter();
        if hover {
            p.rect_filled(rect, 6, col.gamma_multiply(0.12));
            p.rect_stroke(rect, 6, Stroke::new(1.0, col.gamma_multiply(0.55)), StrokeKind::Inside);
        }
        let chip = Rect::from_min_size(pos2(rect.min.x + 5.0, rect.center().y - 13.0), Vec2::splat(26.0));
        p.rect_filled(chip, 7, if hover { col } else { col.gamma_multiply(0.14 * a) });
        let ic = if hover { Color32::WHITE } else { col.gamma_multiply(a) };
        self.icons.paint(ui.ctx(), p, icon, Rect::from_center_size(chip.center(), Vec2::splat(14.0)), ic);
        let mut right = rect.max.x - 8.0;
        if let Some(k) = kbd {
            let g = p.layout_no_wrap(k, theme::font(8.6, W::Semi), MUTED.gamma_multiply(a));
            let kr = Rect::from_min_size(pos2(right - g.size().x - 10.0, rect.center().y - 8.0), vec2(g.size().x + 10.0, 16.0));
            p.rect_filled(kr, 4, Color32::from_white_alpha(12));
            p.rect_stroke(kr, 4, Stroke::new(1.0, BORDER.gamma_multiply(a)), StrokeKind::Inside);
            p.galley(pos2(kr.min.x + 5.0, kr.center().y - g.size().y / 2.0), g, MUTED);
            right = kr.min.x - 6.0;
        }
        let lx = chip.max.x + 10.0;
        let g = p.layout(label, theme::font(10.4, W::Regular), TEXT.gamma_multiply(a), (right - lx).max(20.0));
        p.galley(pos2(lx, rect.center().y - g.size().y / 2.0), g, TEXT);
        if enabled {
            resp.on_hover_text(tip)
        } else {
            resp.on_hover_text(format!("{tip}\n\n{}", self.tx.t("nat.notYet")))
        }
    }

    /// große Aufklapp-Tafel mit drei Spalten (Generatoren, Extras, Bearbeiten)
    fn board(&mut self, ui: &mut egui::Ui, cols: Board) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            for (grp, col, items) in cols {
                ui.vertical(|ui| {
                    ui.set_width(214.0);
                    let (hr, _) = ui.allocate_exact_size(vec2(214.0, 26.0), Sense::hover());
                    let p = ui.painter();
                    p.text(pos2(hr.min.x + 6.0, hr.center().y), Align2::LEFT_CENTER, self.tx.t(&format!("fly.grp.{grp}")).to_uppercase(), theme::font(8.8, W::Bold), MUTED);
                    p.line_segment([pos2(hr.min.x + 4.0, hr.max.y - 1.0), pos2(hr.max.x - 4.0, hr.max.y - 1.0)], Stroke::new(1.0, BORDER_SUBTLE));
                    ui.add_space(4.0);
                    for name in items.iter() {
                        let ok = self.works(name);
                        if self.fly_item(ui, name, &format!("tip.cmd.{name}"), *col, ok, 214.0).clicked() {
                            self.command(name);
                        }
                    }
                });
            }
        });
    }

    /// Befehl aus einer Leiste oder Liste
    /// Befehl im Probestück schon bedienbar?
    pub(crate) fn works(&self, name: &str) -> bool {
        WORKING.contains(&name) || self.gens.has(name) || crate::editwin::WORKS.contains(&name) || crate::extras::WORKS.contains(&name) || crate::a9::works(name) || crate::a9b::works(name) || crate::a6b::works(name)
    }

    pub(crate) fn command(&mut self, name: &str) {
        if self.a2_own(name) || self.gens.open(name) || self.edit_command(name) || self.extras_command(name) || self.a9_command(name) || self.a9b_command(name) || self.a6b_command(name) {
            return;
        }
        match name {
            "importFile" => self.import_dialog(),
            "openProject" => self.open_dialog(),
            "saveProject" => self.save_as(),
            "exportVector" => self.jw.export = true,
            "gear" => self.gear.open = true,
            "undo" => {
                if self.ed.undo(&mut self.project) {
                    self.refresh(false);
                }
            }
            "redo" => {
                if self.ed.redo(&mut self.project) {
                    self.refresh(false);
                }
            }
            "copy" => {
                self.ed.copy(&self.project);
            }
            "paste" => {
                if self.ed.paste(&mut self.project) > 0 {
                    self.refresh(false);
                }
            }
            "delete" => {
                self.ed.delete(&mut self.project);
                self.refresh(false);
            }
            "selectAll" => self.ed.select_all(&self.project),
            "group" => self.ed.group(&mut self.project),
            "ungroup" => self.ed.ungroup(&mut self.project),
            "zoomFit" => self.view.fit = true,
            "rotateLeft" | "rotateRight" | "mirrorH" | "mirrorV" => {
                self.ed.transform(&mut self.project, name);
                self.refresh(false);
            }
            n if n.starts_with("align") => {
                self.ed.align(&mut self.project, n);
                self.refresh(false);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ Befehlsleiste oben

    fn toolbar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER_SUBTLE));
        let clip = ui.clip_rect();
        ui.set_clip_rect(r.intersect(clip));
        let y = r.min.y + 5.0;
        let mut x = r.min.x + 7.0;
        let ctx = ui.ctx().clone();
        // Datei
        let fr = Rect::from_min_size(pos2(x, y), vec2(68.0, 30.0));
        let resp = ui.allocate_rect(fr, Sense::click());
        if resp.hovered() {
            p.rect_filled(fr, 5, BG_PANEL2);
            p.rect_stroke(fr, 5, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        }
        self.icons.paint(&ctx, &p, "open", Rect::from_min_size(pos2(fr.min.x + 8.0, fr.center().y - 8.0), Vec2::splat(16.0)), TEXT);
        p.text(pos2(fr.min.x + 29.0, fr.center().y), Align2::LEFT_CENTER, self.tx.t("fly.fileLabel"), theme::font(10.14, W::Semi), TEXT);
        theme::fly_tri(ui, fr);
        let resp = resp.on_hover_text(self.tx.t("fly.file"));
        egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
            for name in ["importFile", "reimport", "openProject", "recentProjects", "saveProject", "exportVector"] {
                if self.fly_item(ui, name, &format!("tip.cmd.{name}"), ACCENT, self.works(name), 250.0).clicked() {
                    self.command(name);
                }
            }
        });
        x = fr.max.x + 2.0;
        let btn = |me: &mut App, ui: &mut egui::Ui, x: &mut f32, icon: &str, tip: &str, enabled: bool, on: bool| -> Response {
            let rect = Rect::from_min_size(pos2(*x, y), vec2(28.0, 30.0));
            *x += 30.0;
            let resp = theme::icon_button(ui, &mut me.icons, Look::Cmd, Slot::At(rect), icon, 16.0, on, enabled, None);
            if enabled {
                resp.on_hover_text(me.tx.t(tip))
            } else {
                resp.on_hover_text(me.not_yet(tip))
            }
        };
        let sep = |p: &egui::Painter, x: &mut f32| {
            *x += 5.0;
            p.line_segment([pos2(*x, y + 5.0), pos2(*x, y + 25.0)], Stroke::new(1.0, BORDER));
            *x += 7.0;
        };
        if btn(self, ui, &mut x, "search", "tip.cmdSearch", true, self.a2.search.open).clicked() {
            self.command("cmdSearch");
        }
        if btn(self, ui, &mut x, "console", "tip.cmd.cmdLine", true, self.a2.cl.open).clicked() {
            self.command("cmdLine");
        }
        sep(&p, &mut x);
        let (can_undo, can_redo, has_sel) = (self.ed.can_undo(), self.ed.can_redo(), !self.ed.sel.is_empty());
        if btn(self, ui, &mut x, "undo", "tip.cmd.undo", can_undo, false).clicked() {
            self.command("undo");
        }
        if btn(self, ui, &mut x, "redo", "tip.cmd.redo", can_redo, false).clicked() {
            self.command("redo");
        }
        sep(&p, &mut x);
        if btn(self, ui, &mut x, "copy", "tip.cmd.copy", has_sel, false).clicked() {
            self.command("copy");
        }
        if btn(self, ui, &mut x, "paste", "tip.cmd.paste", true, false).clicked() {
            self.command("paste");
        }
        if btn(self, ui, &mut x, "duplicate", "tip.cmd.duplicateDialog", has_sel, false).clicked() {
            self.command("duplicateDialog");
        }
        if btn(self, ui, &mut x, "xmark", "tip.cmd.delete", has_sel, false).clicked() {
            self.command("delete");
        }
        if btn(self, ui, &mut x, "selectAll", "tip.cmd.selectAll", true, false).clicked() {
            self.command("selectAll");
        }
        let resp = btn(self, ui, &mut x, "selectSim", "fly.selectSim", true, false);
        theme::fly_tri(ui, resp.rect);
        egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
            for name in ["selectOpen", "selectSameLayer", "selectSameSize"] {
                if self.fly_item(ui, name, &format!("tip.cmd.{name}"), ACCENT, self.works(name), 250.0).clicked() {
                    self.command(name);
                }
            }
        });
        sep(&p, &mut x);
        if btn(self, ui, &mut x, "group", "tip.cmd.group", self.ed.sel.len() > 1, false).clicked() {
            self.command("group");
        }
        if btn(self, ui, &mut x, "ungroup", "tip.cmd.ungroup", has_sel, false).clicked() {
            self.command("ungroup");
        }
        sep(&p, &mut x);
        let lists: [(&str, &str, &[&str]); 4] = [
            ("boolUnion", "fly.combine", &["boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore"]),
            ("imageMask", "fly.image", &["imageMask", "imageSplit", "toImage"]),
            ("rotateLeft", "fly.transform", &["rotateLeft", "rotateRight", "mirrorH", "mirrorV", "shear", "scaleRef", "stretch"]),
            ("alignCenterH", "fly.align", &["alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "distributeH", "distributeV"]),
        ];
        for (i, (icon, fly, items)) in lists.into_iter().enumerate() {
            if i == 1 {
                // „Bearbeiten“ steht zwischen Verbinden und Bild
                let resp = btn(self, ui, &mut x, "offset", "fly.edit", true, false);
                theme::fly_tri(ui, resp.rect);
                egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| self.board(ui, EDIT));
            }
            let resp = btn(self, ui, &mut x, icon, fly, true, false);
            theme::fly_tri(ui, resp.rect);
            egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
                for name in items {
                    let ok = self.works(name) && has_sel;
                    if self.fly_item(ui, name, &format!("tip.cmd.{name}"), ACCENT, ok, 250.0).clicked() {
                        self.command(name);
                    }
                }
            });
        }
        sep(&p, &mut x);
        if btn(self, ui, &mut x, "zoomFit", "tip.cmd.zoomFit", true, false).clicked() {
            self.command("zoomFit");
        }
        let r3 = Rect::from_min_size(pos2(x, y), vec2(28.0, 30.0));
        x += 30.0;
        ui.allocate_rect(r3, Sense::hover()).on_hover_text(self.not_yet("d3.tip"));
        p.text(r3.center(), Align2::CENTER_CENTER, "3D", theme::font(10.14, W::Bold), TEXT.gamma_multiply(0.35));
        if btn(self, ui, &mut x, "extrude3d", "tip.cmd.extrude", has_sel, false).clicked() {
            self.command("extrude");
        }
        if btn(self, ui, &mut x, "placeFree", "stock.placeTip", has_sel, false).clicked() {
            self.command("placeFree");
        }

        // zweite Zeile: Ansicht und Fang
        let y2 = r.min.y + 39.0;
        let mr = Rect::from_min_size(pos2(r.min.x + 9.0, y2), vec2(130.0, 24.0));
        ui.allocate_rect(mr, Sense::hover()).on_hover_text(self.not_yet("tip.material"));
        p.rect_filled(mr, 5, BG_INPUT);
        p.rect_stroke(mr, 5, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        p.text(pos2(mr.min.x + 8.0, mr.center().y), Align2::LEFT_CENTER, self.tx.t("mat3d.off"), theme::font(9.75, W::Regular), MUTED);
        p.text(pos2(mr.max.x - 9.0, mr.center().y), Align2::CENTER_CENTER, "▾", theme::font(9.0, W::Regular), MUTED);
        let mut x = mr.max.x + 12.0;
        let check = |me: &mut App, ui: &mut egui::Ui, x: &mut f32, on: bool, what: Result<(&'static str, &'static str), &str>, tip: &str, enabled: bool| -> bool {
            let w = match what {
                Ok(_) => 13.0 + 5.0 + 16.0,
                Err(t) => 13.0 + 5.0 + text_w(ui, t, theme::font(9.75, W::Semi)),
            };
            let rect = Rect::from_min_size(pos2(*x, y2), vec2(w + 4.0, 24.0));
            *x += w + 14.0;
            let resp = ui.allocate_rect(rect, if enabled { Sense::click() } else { Sense::hover() });
            let a = if enabled { 1.0 } else { 0.38 };
            let p = ui.painter();
            let b = Rect::from_min_size(pos2(rect.min.x, rect.center().y - 6.5), Vec2::splat(13.0));
            if on {
                p.rect_filled(b, 3, ACCENT.gamma_multiply(a));
                p.line_segment([b.min + vec2(3.0, 6.5), b.min + vec2(5.5, 9.0)], Stroke::new(1.6, Color32::WHITE));
                p.line_segment([b.min + vec2(5.5, 9.0), b.min + vec2(10.0, 4.0)], Stroke::new(1.6, Color32::WHITE));
            } else {
                p.rect_filled(b, 3, BG_INPUT);
                p.rect_stroke(b, 3, Stroke::new(1.0, if resp.hovered() && enabled { MUTED } else { BORDER }), StrokeKind::Inside);
            }
            match what {
                Ok((name, body)) => me.icons.paint_own(ui.ctx(), p, name, body, 1.7, Rect::from_min_size(pos2(b.max.x + 5.0, rect.center().y - 8.0), Vec2::splat(16.0)), MUTED.gamma_multiply(a)),
                Err(t) => {
                    p.text(pos2(b.max.x + 5.0, rect.center().y), Align2::LEFT_CENTER, t, theme::font(9.75, W::Semi), MUTED.gamma_multiply(a));
                }
            }
            let tip_text = if enabled { me.tx.t(tip) } else { me.not_yet(tip) };
            resp.on_hover_text(tip_text).clicked()
        };
        if check(self, ui, &mut x, self.a2.show_tools, Ok(("showTools", ICO_SHOW_TOOLS)), "tip.showTools", true) {
            self.toggle_show_tools();
        }
        let on = self.dt.opts.snap_objects;
        if check(self, ui, &mut x, on, Ok(("snapObj", ICO_SNAP_OBJ)), "tip.snapObjects", true) {
            self.dt.opts.snap_objects = !on;
            self.dt_save();
        }
        let on = self.dt.opts.ortho;
        if check(self, ui, &mut x, on, Err("90°"), "tip.ortho", true) {
            self.dt.opts.ortho = !on;
            self.dt_save();
        }
        let on = self.st.snap_grid;
        if check(self, ui, &mut x, on, Ok(("snapGrid", ICO_SNAP_GRID)), "tip.snapGrid", true) {
            self.st.snap_grid = !on;
            self.dt_save();
        }
        let nr = Rect::from_min_size(pos2(x - 8.0, y2), vec2(52.0, 24.0));
        let grid_changed = ui
            .scope_builder(UiBuilder::new().max_rect(nr), |ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                ui.add(crate::calcnum::dv(egui::DragValue::new(&mut self.st.grid_step)).range(0.1..=500.0).speed(0.1).max_decimals(2)).on_hover_text(self.tx.t("tip.snapGrid"))
            })
            .inner
            .drag_stopped();
        if grid_changed {
            self.dt_save();
        }
        self.dt_options_row(ui, nr.max.x + 14.0, y2);
        ui.set_clip_rect(clip);
    }

    // ------------------------------------------------------------------ Betten

    fn bed_bar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        let ctx = ui.ctx().clone();
        let infos = self.project.infos();
        let tf = theme::font(10.14, W::Regular);
        let bf = theme::font(9.1, W::Semi);
        let mut x = r.min.x + 8.0;
        let cy = r.center().y;
        let mut switch_to = None;
        for (i, b) in infos.iter().enumerate() {
            let name = if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { b.name.clone() };
            let text = format!("{name} · {}", self.tx.t(&format!("mode.{}", b.mode)));
            let badge = b.n.to_string();
            let (tw, bw) = (text_w(ui, &text, tf.clone()), text_w(ui, &badge, bf.clone()) + 10.0);
            let w = 8.0 + 12.0 + 5.0 + tw + 6.0 + bw + 6.0;
            let tr = Rect::from_min_size(pos2(x, cy - 10.0), vec2(w, 20.0));
            let resp = ui.allocate_rect(tr, Sense::click());
            let on = i == self.project.active;
            let col = if on || resp.hovered() { TEXT } else { MUTED };
            if on {
                p.rect_filled(tr, 6, ACCENT.gamma_multiply(0.10));
            }
            p.rect_stroke(tr, 6, Stroke::new(1.0, if on { ACCENT } else { BORDER }), StrokeKind::Inside);
            self.icons.paint(&ctx, &p, mode_icon(&b.mode), Rect::from_min_size(pos2(x + 8.0, cy - 6.0), Vec2::splat(12.0)), if b.mode == "plasma" { PLASMA } else { col });
            p.text(pos2(x + 25.0, cy), Align2::LEFT_CENTER, &text, tf.clone(), col);
            let br = Rect::from_min_size(pos2(x + 25.0 + tw + 6.0, cy - 7.0), vec2(bw, 14.0));
            p.rect_filled(br, 8, Color32::from_white_alpha(20));
            p.text(br.center(), Align2::CENTER_CENTER, badge, bf.clone(), col);
            if b.done {
                p.text(pos2(tr.max.x - 2.0, tr.min.y - 1.0), Align2::RIGHT_TOP, "✓", theme::font(9.0, W::Bold), SUCCESS);
            }
            let tip = if on { self.tx.t("bed.tabTipActive") } else { self.tx.t("bed.tabTip") };
            if resp.on_hover_text(tip).clicked() && !on {
                switch_to = Some(i);
            }
            x += w + 6.0;
        }
        let plus = Rect::from_min_size(pos2(x, cy - 11.0), vec2(30.0, 22.0));
        let resp = ui.allocate_rect(plus, Sense::click());
        p.rect_stroke(plus, 6, Stroke::new(1.0, if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(plus.center(), Align2::CENTER_CENTER, "+", theme::font(13.0, W::Regular), if resp.hovered() { TEXT } else { MUTED });
        if resp.on_hover_text(self.tx.t("bed.addTip")).clicked() {
            let i = self.project.add_bed();
            switch_to = Some(i);
        }
        // rechts: Bett fertig, Auswahl verschieben
        let mv = Rect::from_min_size(pos2(r.max.x - 8.0 - 155.0, cy - 10.0), vec2(155.0, 20.0));
        let has_sel = !self.ed.sel.is_empty();
        let resp = ui.allocate_rect(mv, if has_sel { Sense::click() } else { Sense::hover() });
        p.rect_filled(mv, 5, BG_INPUT);
        p.rect_stroke(mv, 5, Stroke::new(1.0, if has_sel && resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(pos2(mv.min.x + 8.0, cy), Align2::LEFT_CENTER, self.tx.t("bed.move"), theme::font(9.75, W::Regular), if has_sel { TEXT } else { MUTED.gamma_multiply(0.6) });
        let resp = resp.on_hover_text(self.tx.t("bed.moveTip"));
        let mut move_to = None;
        if has_sel {
            let names: Vec<(usize, String)> = infos
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != self.project.active)
                .map(|(i, b)| (i, if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { b.name.clone() }))
                .collect();
            let new_label = self.tx.t("bed.moveNew");
            egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
                ui.set_min_width(150.0);
                for (i, n) in &names {
                    if ui.button(n).clicked() {
                        move_to = Some(Some(*i));
                    }
                }
                if ui.button(format!("+ {new_label}")).clicked() {
                    move_to = Some(None);
                }
            });
        }
        let done = Rect::from_min_size(pos2(mv.min.x - 8.0 - 56.0, cy - 10.5), vec2(56.0, 21.0));
        let resp = ui.allocate_rect(done, Sense::click());
        let on = infos.get(self.project.active).is_some_and(|b| b.done);
        if on {
            p.rect_filled(done, 6, SUCCESS.gamma_multiply(0.15));
        }
        p.rect_stroke(done, 6, Stroke::new(1.0, if on { SUCCESS } else if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(done.center(), Align2::CENTER_CENTER, format!("✓ {}", self.tx.t("bed.done")), theme::font(9.75, W::Regular), if on { SUCCESS } else { TEXT });
        if resp.on_hover_text(self.tx.t("bed.doneTip")).clicked() {
            self.project.toggle_done();
        }
        if let Some(target) = move_to {
            let target = target.unwrap_or_else(|| self.project.add_bed());
            let idx: Vec<usize> = edit::Editor::with_groups(&self.project, &self.ed.sel).into_iter().collect();
            let n = self.project.move_to_bed(&idx, target);
            if n > 0 {
                // wie die App: der Verlauf des Betts beginnt danach neu (die Teile liegen jetzt woanders)
                let tool = self.ed.tool;
                self.ed.reset();
                self.ed.tool = tool;
                    let name = { let b = &self.project.infos()[target]; if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (target + 1).to_string())]) } else { b.name.clone() } };
                self.log(self.tx.tv("bed.moved", &[("n", n.to_string()), ("name", name)]));
                self.refresh(false);
            }
        }
        if let Some(i) = switch_to {
            let added = i >= infos.len();
            let before = self.cur_mode();
            self.project.set_active(i);
            if self.cur_mode() != before {
                self.mode_taken();
            }
            self.ed.sel.clear();
            self.ed.line.clear();
            self.refresh(true);
            if added {
                self.log(self.tx.tv("bed.added", &[("name", self.tx.tv("bed.name", &[("n", (i + 1).to_string())]))]));
            }
        }
    }

    // ------------------------------------------------------------------ Zeichenfläche

    /// Fang wie in der App (Objekte, Raster, Ortho, Shift beim Linienzeichnen): drawtools.rs
    pub(crate) fn snap(&self, w: [f64; 2]) -> [f64; 2] {
        self.snap_full(w).0
    }

    fn canvas(&mut self, ui: &mut egui::Ui, r: Rect) {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let space = !typing && ui.input(|i| i.key_down(Key::Space));
        let pan = self.ed.tool == Tool::Pan || space;
        // Bilder der gezeigten Formen (im Hintergrund gerastert, imgview.rs)
        self.view.images = self.imgs.frame(ui.ctx(), self.project.shapes());
        // Kamerabild unter der Zeichnung (camunder.rs)
        self.view.camera = self.cam_under(ui.ctx());
        let resp = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| self.view.ui(ui, pan)).inner;
        let vr = self.view.rect;
        let mods = ui.input(|i| i.modifiers);
        let middle = ui.input(|i| i.pointer.middle_down());
        let origin = ui.input(|i| i.pointer.press_origin());
        let tol = 6.0 / self.view.scale.max(1e-6) as f64;
        self.dt_frame(ui, &resp, vr);
        let ms_tool = matches!(self.ed.tool, Tool::Select | Tool::Dim | Tool::LineDim | Tool::Constrain);
        if !pan && !middle && !self.cl_canvas(&resp, vr) && !self.seam_input(ui, &resp, vr) && !self.tab_input(ui, &resp, vr) && !self.edit_pick(ui, &resp, vr, tol) && !(ms_tool && self.ms_input(ui, &resp, vr)) && !self.con_input(ui, &resp, vr) {
            match self.ed.tool {
                Tool::Select => self.select_input(&resp, vr, mods, origin, tol),
                Tool::Line => self.line_input(ui, &resp, vr),
                Tool::Rect | Tool::Circle | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Arc | Tool::ArcCenter | Tool::Measure => {
                    self.dt_input(ui, &resp)
                }
                Tool::Pen | Tool::Node | Tool::Trim | Tool::Extend | Tool::Corner => self.cv_input(ui, &resp, vr),
                Tool::Dim | Tool::LineDim | Tool::Constrain => {}
                Tool::Text => {
                    if let (true, Some(pos)) = (resp.clicked(), resp.interact_pointer_pos()) {
                        let at = self.snap(self.view.to_world(vr, pos));
                        self.text_click(at);
                    }
                }
                Tool::Pan => {}
            }
        }
        if resp.hovered() {
            let icon = if pan {
                if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }
            } else if self.ed.tool.draws() || self.ed.tool.curves() || self.ed.tool.measures() {
                egui::CursorIcon::Crosshair
            } else if self.ed.tool == Tool::Text {
                egui::CursorIcon::Text
            } else {
                egui::CursorIcon::Default
            };
            ui.ctx().set_cursor_icon(icon);
        }
        // Rechtsklick-Menü (ctxmenu.rs): Form unter der Maus zuerst auswählen
        // nur beim Auswählen: beim Zeichnen bricht der Rechtsklick ab (drawtools.rs)
        if (resp.secondary_clicked() && self.ed.tool == Tool::Select) || self.a2.ctx_entries.is_some() {
            let at = resp.interact_pointer_pos().or(resp.hover_pos()).map(|p| self.view.to_world(vr, p)).unwrap_or([f64::NAN; 2]);
            let hit = if resp.secondary_clicked() { edit::hit(&self.project, at[0], at[1], tol) } else { None };
            self.ctx_menu(&resp, hit, at);
        }
        let p = ui.painter_at(vr);
        self.stock_overlay(ui.ctx(), &p, vr);
        self.tools_overlay(&p, vr);
        self.tab_overlay(&p, vr);
        self.canvas_overlay(ui, vr);
        self.cl_overlay(&p, vr);
        self.cl_bar(ui, vr);
    }

    fn select_input(&mut self, resp: &Response, vr: Rect, mods: Modifiers, origin: Option<Pos2>, tol: f64) {
        let world = |me: &App, p: Pos2| me.view.to_world(vr, p);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(o) = origin {
                let a = world(self, o);
                match edit::hit(&self.project, a[0], a[1], tol) {
                    Some(i) => {
                        if !self.ed.sel.contains(&i) {
                            self.ed.click(&self.project, Some(i), mods.shift, mods.alt);
                        }
                        self.ed.begin_move(&self.project);
                        self.st.drag = Drag::Move(a);
                    }
                    None => self.st.drag = Drag::Band(a, a),
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let b = world(self, pos);
                match self.st.drag {
                    Drag::Move(a) => {
                        self.ed.move_by(&mut self.project, b[0] - a[0], b[1] - a[1]);
                        self.refresh(false);
                    }
                    Drag::Band(a, _) => self.st.drag = Drag::Band(a, b),
                    _ => {}
                }
            }
        }
        if resp.drag_stopped() {
            match self.st.drag {
                Drag::Move(_) => {
                    // verbundene Formen folgen (contool.rs), im selben Rückgängig-Schritt
                    self.con_after_move_sel();
                    self.ed.end_move(&mut self.project)
                }
                Drag::Band(a, b) => {
                    let band = (a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 1e-9;
                    if band {
                        self.ed.band(&self.project, a, b, mods.shift);
                    }
                }
                _ => {}
            }
            self.st.drag = Drag::None;
        }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let a = world(self, pos);
                let hit = edit::hit(&self.project, a[0], a[1], tol);
                if !mods.shift {
                    self.ed.sel.clear();
                }
                self.ed.click(&self.project, hit, mods.shift, mods.alt);
            }
        }
        // Doppelklick auf einen Text: im Text-Fenster bearbeiten; auf ein Bild: Fenster „Bildgravur“ (wie die App)
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let a = world(self, pos);
                if let Some(i) = edit::hit(&self.project, a[0], a[1], tol) {
                    if self.open_engrave(&resp.ctx, i) {
                    } else if !self.text_edit(i) {
                        self.text_on_path_edit(i);
                    }
                }
            }
        }
    }

    fn line_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) {
        let finish = |me: &mut App, closed: bool| {
            let mut pts = std::mem::take(&mut me.ed.line);
            pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
            if let Some(s) = edit::line_shape(&mut me.ed.seed, &pts, closed) {
                me.ed.add(&mut me.project, vec![s]);
                me.refresh(false);
            }
        };
        if resp.double_clicked() || resp.secondary_clicked() {
            finish(self, false);
            return;
        }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some(first) = self.ed.line.first().copied() {
                    let fs = self.view.to_screen(vr, first[0] as f32, first[1] as f32);
                    if self.ed.line.len() >= 3 && fs.distance(pos) <= 8.0 {
                        finish(self, true);
                        return;
                    }
                }
                let w = self.snap(self.view.to_world(vr, pos));
                self.ed.line.push(w);
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.ed.line.is_empty() {
            finish(self, false);
        }
    }

    /// Auswahl, Rahmen, Vorschau beim Zeichnen und die Statuszeile über der Zeichenfläche
    fn canvas_overlay(&mut self, ui: &egui::Ui, vr: Rect) {
        let p = ui.painter_at(vr);
        let v = &self.view;
        let scr = |w: [f32; 2]| v.to_screen(vr, w[0], w[1]);
        let draw_segs = |segs: &[Seg], col: Color32, w: f32| {
            for s in segs {
                p.line_segment([scr(s.a), scr(s.b)], Stroke::new(w, col));
            }
        };
        // Auswahl
        if !self.ed.sel.is_empty() {
            let mut segs = Vec::new();
            for s in self.ed.selected(&self.project) {
                project::shape_segments(s, [255; 4], &mut segs);
                if segs.len() > SEL_MAX_SEGS {
                    break;
                }
            }
            if segs.len() <= SEL_MAX_SEGS {
                draw_segs(&segs, Color32::from_rgb(0xff, 0xff, 0xff), 1.6);
            }
            if let Some(b) = self.ed.bounds(&self.project) {
                let a = scr([b.min_x as f32, b.max_y as f32]);
                let c = scr([b.max_x as f32, b.min_y as f32]);
                let rr = Rect::from_two_pos(a, c).expand(4.0);
                let st = Stroke::new(1.0, ACCENT_GLOW.lerp_to_gamma(ACCENT, 0.8));
                for (q0, q1) in [(rr.left_top(), rr.right_top()), (rr.right_top(), rr.right_bottom()), (rr.right_bottom(), rr.left_bottom()), (rr.left_bottom(), rr.left_top())] {
                    p.extend(egui::Shape::dashed_line(&[q0, q1], st, 5.0, 4.0));
                }
            }
        }
        self.two_overlay(&p, vr);
        self.link_overlay(&p, vr);
        self.reimport_overlay(&p, vr);
        self.seam_overlay(&p, vr);
        self.plot_overlay(&p, vr);
        self.edit2_overlay(&p, vr);
        self.extras_overlay(&p, vr);
        self.ms_overlay(&p, vr);
        self.con_overlay(&p, vr);
        self.cv_overlay(&p, vr);
        self.dt_overlay(&p, vr, ui.input(|i| i.pointer.hover_pos()));
        match self.st.drag {
            Drag::Band(a, b) => {
                let rr = Rect::from_two_pos(scr([a[0] as f32, a[1] as f32]), scr([b[0] as f32, b[1] as f32]));
                if b[0] >= a[0] {
                    p.rect_filled(rr, 0.0, ACCENT.gamma_multiply(0.10));
                    p.rect_stroke(rr, 0.0, Stroke::new(1.0, ACCENT), StrokeKind::Middle);
                } else {
                    p.rect_filled(rr, 0.0, SUCCESS.gamma_multiply(0.08));
                    for (q0, q1) in [(rr.left_top(), rr.right_top()), (rr.right_top(), rr.right_bottom()), (rr.right_bottom(), rr.left_bottom()), (rr.left_bottom(), rr.left_top())] {
                        p.extend(egui::Shape::dashed_line(&[q0, q1], Stroke::new(1.0, SUCCESS), 5.0, 4.0));
                    }
                }
            }
            _ => {}
        }
        if !self.ed.line.is_empty() {
            let pts: Vec<Pos2> = self.ed.line.iter().map(|q| scr([q[0] as f32, q[1] as f32])).collect();
            p.add(egui::Shape::line(pts.clone(), Stroke::new(1.4, ACCENT_GLOW.lerp_to_gamma(Color32::WHITE, 0.6))));
            if let (Some(last), Some(c)) = (pts.last(), ui.input(|i| i.pointer.hover_pos())) {
                if vr.contains(c) {
                    p.extend(egui::Shape::dashed_line(&[*last, c], Stroke::new(1.0, MUTED), 4.0, 3.0));
                }
            }
            p.circle_stroke(pts[0], 4.0, Stroke::new(1.2, ACCENT));
        }
        // Statuszeile unten links: Mauszeiger in mm und Hinweis zum Werkzeug
        let hint = if self.ed.tool == Tool::Constrain { self.con_hint() } else { self.tx.t(&format!("hint.{}", self.ed.tool.name())) };
        let pos = match self.view.cursor_mm {
            Some(c) => format!("X {}  Y {} {}", crate::unitfld::fmt_len(c[0] as f64, 2.0), crate::unitfld::fmt_len(c[1] as f64, 2.0), crate::unitfld::unit()),
            None => String::new(),
        };
        let y = vr.max.y - 12.0;
        let g = p.layout_no_wrap(pos, theme::mono(10.0), TEXT);
        let gw = if g.size().x > 0.0 { g.size().x + 14.0 } else { 0.0 };
        let hint_g = p.layout_no_wrap(hint, theme::font(9.6, W::Regular), MUTED);
        p.galley(pos2(vr.min.x + 12.0, y - g.size().y / 2.0), g, TEXT);
        p.with_clip_rect(Rect::from_min_max(pos2(vr.min.x, y - 10.0), pos2(vr.max.x - 40.0, y + 10.0))).galley(pos2(vr.min.x + 12.0 + gw, y - hint_g.size().y / 2.0), hint_g, MUTED);
        if !self.st.hist_shown {
            let br = Rect::from_min_size(pos2(vr.max.x - 30.0, vr.max.y - 30.0), Vec2::splat(22.0));
            let resp = ui.interact(br, egui::Id::unique("hist-show"), Sense::click());
            p.rect_filled(br, 5, if resp.hovered() { BG_PANEL2 } else { BG_PANEL });
            p.rect_stroke(br, 5, Stroke::new(1.0, BORDER), StrokeKind::Inside);
            let (n, b) = hist_icon("bar");
            self.icons.paint_own(ui.ctx(), &p, n, b, 2.0, Rect::from_center_size(br.center(), Vec2::splat(14.0)), MUTED);
            if resp.on_hover_text(self.tx.t("hist.show")).clicked() {
                self.st.hist_shown = true;
            }
        }
    }

    // ------------------------------------------------------------------ Verlauf

    fn hist_bar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, BORDER));
        let cy = r.center().y;
        let (n, b) = hist_icon("bar");
        let ir = Rect::from_min_size(pos2(r.min.x + 8.0, cy - 7.0), Vec2::splat(14.0));
        self.icons.paint_own(&ctx, &p, n, b, 2.0, ir, DIM);
        ui.allocate_rect(ir, Sense::hover()).on_hover_text(self.tx.t("hist.bar"));
        let total = self.ed.steps().len();
        let cur = self.ed.pos;
        let lo = histkind::window(total, cur, HIST_SHOWN);
        let mut x = ir.max.x + 6.0;
        let xr = Rect::from_min_size(pos2(r.max.x - 28.0, cy - 11.0), Vec2::splat(22.0));
        let mut jump = None;
        let items: Vec<(usize, Option<(Kind, usize)>)> = std::iter::once((lo, None)).chain((lo..total).map(|j| (j + 1, Some((self.ed.steps()[j].kind, self.ed.steps()[j].n))))).collect();
        for (i, k) in items {
            if x + 22.0 > xr.min.x - 4.0 {
                break;
            }
            let br = Rect::from_min_size(pos2(x, cy - 11.0), Vec2::splat(22.0));
            x += 24.0;
            let resp = ui.allocate_rect(br, Sense::click());
            let (is_cur, undone) = (i == cur, i > cur);
            let code = k.map_or("start", |(k, _)| k.code());
            let mut col = k.map_or(MUTED, |(k, _)| kind_color(k));
            if is_cur {
                p.rect_filled(br, 5, ACCENT_GLOW);
                p.rect_stroke(br, 5, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(br, 5, Color32::from_white_alpha(18));
            }
            if undone {
                col = col.gamma_multiply(if resp.hovered() { 0.8 } else { 0.35 });
            }
            let (n, b) = hist_icon(code);
            self.icons.paint_own(&ctx, &p, n, b, 2.0, Rect::from_center_size(br.center(), Vec2::splat(14.0)), col);
            let mut parts = vec![match k {
                Some((k, _)) => self.tx.t(&format!("hist.k.{}", k.code())),
                None => self.tx.t("hist.start"),
            }];
            if let Some((_, n)) = k.filter(|(_, n)| *n > 0) {
                parts.push(self.tx.tv("hist.n", &[("n", n.to_string())]));
            }
            if is_cur {
                parts.push(self.tx.t("hist.now"));
            } else if undone {
                parts.push(self.tx.t("hist.undone"));
            }
            if resp.on_hover_text(parts.join(" · ")).clicked() && !is_cur {
                jump = Some(i);
            }
        }
        if total == 0 {
            p.text(pos2(x + 4.0, cy), Align2::LEFT_CENTER, self.tx.t("hist.empty"), theme::font(9.88, W::Regular), DIM);
        }
        let resp = ui.allocate_rect(xr, Sense::click());
        if resp.hovered() {
            p.rect_filled(xr, 5, Color32::from_white_alpha(18));
        }
        let (n, b) = hist_icon("hide");
        self.icons.paint_own(&ctx, &p, n, b, 2.0, Rect::from_center_size(xr.center(), Vec2::splat(14.0)), MUTED);
        if resp.on_hover_text(self.tx.t("hist.hide")).clicked() {
            self.st.hist_shown = false;
        }
        if let Some(i) = jump {
            self.ed.jump(&mut self.project, i);
            self.refresh(false);
        }
    }

    // ------------------------------------------------------------------ rechtes Feld

    fn right_panel(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([pos2(r.min.x - 0.5, r.min.y), pos2(r.min.x - 0.5, r.max.y)], Stroke::new(1.0, BORDER));
        let inner = Rect::from_min_max(pos2(r.min.x + 10.0, r.min.y), pos2(r.max.x - 10.0, r.max.y));
        // Maschinen-Umschalter (Art des aktiven Betts; wechseln stellt die dazu gemerkte Maschine ein – mwizwin.rs)
        let mode = self.project.bed_mode(self.project.active).to_string();
        let bw = (inner.width() - 16.0) / 5.0;
        for (i, m) in MODES.iter().enumerate() {
            let br = Rect::from_min_size(pos2(inner.min.x + i as f32 * (bw + 4.0), r.min.y + 10.0), vec2(bw, 37.0));
            let resp = ui.allocate_rect(br, Sense::click());
            let on = *m == mode;
            let (fill, fg) = if on { (ACCENT, Color32::WHITE) } else { (BG_INPUT, MUTED) };
            p.rect_filled(br, 8, fill);
            if !on {
                p.rect_stroke(br, 8, Stroke::new(1.0, BORDER), StrokeKind::Inside);
            }
            let tint = if *m == "plasma" && !on { PLASMA } else { fg };
            self.icons.paint(&ctx, &p, mode_icon(m), Rect::from_center_size(pos2(br.center().x, br.min.y + 12.0), Vec2::splat(12.0)), tint);
            p.text(pos2(br.center().x, br.min.y + 27.0), Align2::CENTER_CENTER, self.tx.t(&format!("mode.{m}")), theme::font(9.62, if on { W::Semi } else { W::Regular }), fg);
            let tip = format!("mode.{m}Tip");
            if resp.on_hover_text(self.tx.t(&tip)).clicked() && !on {
                self.set_machine_mode(m);
            }
        }
        // Job-Leiste: Zustand der Maschine, Fortschritt; Pause und Stopp gehen, sobald verbunden (Stopp immer sichtbar)
        let y = r.min.y + 57.0;
        let pill_t = self.state_text();
        let pr = if self.link.connected() {
            machtab::pill(ui, pos2(inner.min.x, y), &pill_t, machtab::state_color(&self.link.state))
        } else {
            let pf = theme::font(10.14, W::Bold);
            let pw = text_w(ui, &pill_t, pf.clone()) + 20.0;
            let pr = Rect::from_min_size(pos2(inner.min.x, y), vec2(pw, 20.0));
            p.rect_filled(pr, 10, Color32::from_rgb(0x2a, 0x2a, 0x33));
            p.text(pr.center(), Align2::CENTER_CENTER, pill_t, pf, MUTED);
            pr
        };
        p.text(pos2(pr.max.x + 8.0, pr.center().y), Align2::LEFT_CENTER, self.job_line(), theme::font(9.1, W::Regular), MUTED);
        let track = Rect::from_min_size(pos2(inner.min.x, y + 26.0), vec2(inner.width(), 5.0));
        p.rect_filled(track, 3, BG_INPUT);
        if let Some(f) = self.job_progress() {
            p.rect_filled(Rect::from_min_size(track.min, vec2(track.width() * f, track.height())), 3, ACCENT);
        }
        p.rect_stroke(track, 3, Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);
        // Schneideplotter (HPGL): „An Plotter senden“ statt Zur Maschine/Start/Pause/Fortsetzen (only-cut / not-cut der App)
        let cut = self.plot_cut();
        let widths: &[f32] = if cut { &[246.0, 82.0] } else { &[140.0, 77.0, 29.0, 82.0, 29.0] };
        let k = (inner.width() - 4.0 * (widths.len() - 1) as f32) / widths.iter().sum::<f32>();
        let mut x = inner.min.x;
        let all: [(Btn, &str, &str, &str); 5] = [
            (Btn::Primary, "rocket", "rp.toMachine", "rp.toMachineTip"),
            (Btn::Secondary, "play", "rp.start", "rp.start"),
            (Btn::Secondary, "pause", "", "m.pauseTip"),
            (Btn::Danger, "stop", "rp.stop", "rp.stopTip"),
            (Btn::Secondary, "next", "", "res.btnTip"),
        ];
        let jobs: Vec<(Btn, &str, &str, &str)> =
            if cut { vec![(Btn::Primary, "plotsend", "plt.send.button", "plt.send.tip"), all[3]] } else { all.to_vec() };
        let sending = self.plot.sending();
        for (i, (kind, icon, text, tip)) in jobs.into_iter().enumerate() {
            let w = widths[i] * k;
            let br = Rect::from_min_size(pos2(x, y + 39.0), vec2(w, 24.0));
            x += w + 4.0;
            let t = if text.is_empty() { String::new() } else { self.tx.t(text) };
            // Pause und Stopp: mit Verbindung. „Zur Maschine“ lädt nur (schickt nichts); Start prüft erst und zeigt die
            // Checkliste (run.rs) – grau ohne Verbindung, ohne Job, während eines Jobs und im Alarm
            let blocked = match icon {
                "play" => self.start_blocked(),
                "plotsend" => self.plot_send_block().map(|k| self.tx.t(&k)),
                _ => None,
            };
            let live = match icon {
                "pause" => self.link.connected(),
                // Stopp auch, solange an den Plotter gesendet wird
                "stop" => self.link.connected() || sending,
                "plotsend" => blocked.is_none(),
                "rocket" => true,
                "play" => blocked.is_none(),
                // Fortsetzen ab einer Zeile: mit geladenem Job, solange keiner läuft (das Fenster prüft den Rest)
                "next" => self.runner.job.is_some() && !self.runner.busy() && self.link.job.is_none() && !self.link.has_job(),
                _ => false,
            };
            let shown_icon = if icon == "plotsend" { "play" } else { icon };
            let resp = theme::text_button(ui, &mut self.icons, kind, Slot::At(br), Some(shown_icon), &t, live);
            if live {
                if resp.on_hover_text(self.tx.t(tip)).clicked() {
                    match icon {
                        "stop" => {
                            // wie die App: erst das Senden an den Plotter, dann die Maschine
                            self.plot_stop();
                            if self.link.connected() {
                                self.machine_stop();
                            }
                        }
                        "plotsend" => self.plot_send_click(),
                        "pause" => self.machine_pause(),
                        "rocket" => self.to_machine(),
                        "next" => self.resume_click(),
                        _ => self.start_click(),
                    }
                }
            } else if let Some(why) = blocked {
                resp.on_hover_text(why);
            } else {
                resp.on_hover_text(self.not_yet(tip));
            }
        }
        // Reiter
        let ty = y + 73.0;
        let tw = r.width() / 3.0;
        p.line_segment([pos2(r.min.x, ty + 32.0), pos2(r.max.x, ty + 32.0)], Stroke::new(1.0, BORDER_SUBTLE));
        for (i, key) in ["rp.tabObject", "rp.tabJob", "rp.tabMachine"].into_iter().enumerate() {
            let tr = Rect::from_min_size(pos2(r.min.x + i as f32 * tw, ty), vec2(tw, 32.0));
            let resp = ui.allocate_rect(tr, Sense::click());
            let on = self.st.rp_tab == i;
            p.text(tr.center(), Align2::CENTER_CENTER, self.tx.t(key), theme::font(10.4, W::Bold), if on || resp.hovered() { TEXT } else { MUTED });
            if on {
                p.line_segment([pos2(tr.min.x, tr.max.y - 1.0), pos2(tr.max.x, tr.max.y - 1.0)], Stroke::new(2.0, ACCENT));
            }
            if resp.clicked() {
                self.st.rp_tab = i;
            }
        }
        // Unter-Reiter
        let subs: [&[&str]; 3] = [&["rp.sub.edit", "rp.sub.tabs"], &["rp.sub.output", "rp.sub.material", "rp.sub.settings"], &["rp.sub.connect", "rp.sub.move", "rp.sub.tool", "rp.sub.extra"]];
        let tab = self.st.rp_tab;
        let sr = Rect::from_min_size(pos2(inner.min.x - 2.0, ty + 40.0), vec2(inner.width() + 4.0, 25.0));
        p.rect_filled(sr, 8, BG_INPUT);
        let n = subs[tab].len() as f32;
        let sw = (sr.width() - 4.0) / n;
        for (i, key) in subs[tab].iter().enumerate() {
            let br = Rect::from_min_size(pos2(sr.min.x + 2.0 + i as f32 * sw, sr.min.y + 2.0), vec2(sw, 21.0));
            let resp = ui.allocate_rect(br, Sense::click());
            let on = self.st.rp_sub[tab] == i;
            if on {
                p.rect_filled(br, 5, BG_PANEL2);
            }
            p.text(br.center(), Align2::CENTER_CENTER, self.tx.t(key), theme::font(9.49, W::Semi), if on || resp.hovered() { TEXT } else { MUTED });
            if resp.clicked() {
                self.st.rp_sub[tab] = i;
            }
        }
        // Konsole unten
        let ch = if self.st.console_open { 170.0 } else { 28.0 };
        let cr = Rect::from_min_max(pos2(r.min.x, r.max.y - ch), r.max);
        let body = Rect::from_min_max(pos2(inner.min.x, sr.max.y + 10.0), pos2(inner.max.x, cr.min.y - 4.0));
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            egui::ScrollArea::vertical().id_salt("rp-body").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(body.width() - 8.0);
                match (tab, self.st.rp_sub[tab]) {
                    (0, 0) => self.object_tab(ui),
            (0, 1) => self.rp_tabs_tab(ui),
                    (2, 0) => self.machine_connect_tab(ui),
                    (2, 1) => self.machine_move_tab(ui),
                    (2, 2) => {
                        self.spindle_section(ui);
                        self.machine_tool_tab(ui)
                    }
                    (2, 3) => self.machine_extra_tab(ui),
                    (1, 0) => self.job_tab(ui),
            (1, 1) => self.rp_job_material(ui),
            (1, 2) => self.rp_job_settings(ui),
                    _ => self.note_box(ui, &self.tx.t("nat.notYet")),
                }
            });
        });
        self.console(ui, cr);
    }

    pub(crate) fn note_box(&self, ui: &mut egui::Ui, text: &str) {
        let w = ui.available_width();
        let g = ui.painter().layout(text.to_string(), theme::font(10.14, W::Regular), MUTED, w - 28.0);
        let (rect, _) = ui.allocate_exact_size(vec2(w, g.size().y + 26.0), Sense::hover());
        let p = ui.painter();
        for (a, b) in [(rect.left_top(), rect.right_top()), (rect.right_top(), rect.right_bottom()), (rect.right_bottom(), rect.left_bottom()), (rect.left_bottom(), rect.left_top())] {
            p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, BORDER), 4.0, 3.0));
        }
        p.galley(pos2(rect.min.x + 14.0, rect.min.y + 13.0), g, MUTED);
    }

    /// Eingabefeld für eine Zahl; gibt den Wert zurück, wenn er übernommen werden soll (Enter oder Feld verlassen)
    fn num_field(&mut self, ui: &mut egui::Ui, k: usize, current: Option<f64>, digits: usize, width: f32, warn: bool) -> Option<f64> {
        let id = egui::Id::unique(("rp-field", k));
        let focused = ui.memory(|m| m.has_focus(id));
        // Lage und Größe (Felder 0–3) sind Längen: bei Zoll in Zoll (unitfld.rs), gerechnet wird weiter in mm
        let len = k < 4 && crate::unitfld::inch();
        let mm_text = current.map_or(String::new(), |v| fix(v, digits));
        if !focused {
            self.st.fields[k] = if len { crate::unitfld::to_field(&mm_text) } else { mm_text.clone() };
        }
        let mut te = egui::TextEdit::singleline(&mut self.st.fields[k]).id(id).desired_width(width).font(theme::font(10.2, W::Regular)).margin(vec2(6.0, 4.0));
        if warn {
            te = te.text_color(WARNING);
        }
        let resp = ui.add(te);
        if warn {
            ui.painter().rect_stroke(resp.rect, 5, Stroke::new(1.0, WARNING), StrokeKind::Inside);
        }
        if resp.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
            if len {
                return parse_num(&crate::unitfld::from_field(&self.st.fields[k], &mm_text));
            }
            return parse_num(&self.st.fields[k]);
        }
        None
    }

    fn object_tab(&mut self, ui: &mut egui::Ui) {
        // Laser-Ebenen / Plasma-Schnitte (rpanel.rs)
        self.rp_object_top(ui);
        // Drehbank-Bereich / Stift der Auswahl (plotwin.rs)
        self.bed_panels(ui);
        if self.ed.sel.is_empty() {
            self.note_box(ui, &self.tx.t("rp.noSel"));
            // wie die App: Werkzeug und Fräs-Werte stehen auch ohne Auswahl da
            self.rp_object_nosel(ui);
            return;
        }
        let Some(b) = self.ed.bounds(&self.project) else { return };
        let k = MM_TO_PX;
        let (cx, cy, w, h) = ((b.min_x + b.max_x) / 2.0 / k, (b.min_y + b.max_y) / 2.0 / k, (b.max_x - b.min_x) / k, (b.max_y - b.min_y) / k);
        theme::section(ui, &self.tx.t("rp.properties"));
        let half = (ui.available_width() - 10.0) / 2.0;
        let mut apply: Vec<(usize, f64)> = Vec::new();
        for row in [[(0, "rp.centerX", cx), (1, "rp.centerY", cy)], [(2, "rp.width", w), (3, "rp.height", h)]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (i, key, v) in row {
                    ui.vertical(|ui| {
                        ui.set_width(half);
                        ui.label(egui::RichText::new(crate::unitfld::label(&self.tx.t(key))).font(theme::font(9.1, W::Regular)).color(MUTED));
                        if let Some(n) = self.num_field(ui, i, Some(v), 2, half - 12.0, false) {
                            apply.push((i, n));
                        }
                    });
                }
            });
            ui.add_space(4.0);
        }
        ui.checkbox(&mut self.st.lock_ratio, self.tx.t("rp.lockRatio"));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.tx.t("rp.rotate")).color(MUTED)).on_hover_text(self.tx.t("rp.rotateTip"));
            if let Some(n) = self.num_field(ui, 4, Some(0.0), 2, 60.0, false) {
                apply.push((4, n));
            }
        });
        for (i, v) in apply {
            match i {
                0 => self.ed.set_center(&mut self.project, Some(v), None),
                1 => self.ed.set_center(&mut self.project, None, Some(v)),
                2 => self.ed.set_size(&mut self.project, Some(v), None, self.st.lock_ratio),
                3 => self.ed.set_size(&mut self.project, None, Some(v), self.st.lock_ratio),
                _ => self.ed.rotate_by(&mut self.project, v),
            }
            self.refresh(false);
        }
        // ein Bild: Einstellungen der Bildgravur (imgwin.rs)
        if self.image_selected() {
            self.image_section(ui);
            return;
        }
        // Werkzeug, Bahn-Korrektur und Fräs-Werte bzw. Plasma-Knöpfe (rpanel.rs)
        self.rp_object_cam(ui);
    }

    fn console(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, BORDER));
        let head = Rect::from_min_size(r.min, vec2(r.width(), 28.0));
        let resp = ui.allocate_rect(head, Sense::click());
        let cy = head.center().y;
        self.icons.paint(&ctx, &p, "console", Rect::from_min_size(pos2(r.min.x + 10.0, cy - 7.5), Vec2::splat(15.0)), DIM);
        let title = self.tx.t("rp.console").to_uppercase();
        let tf = theme::font(9.36, W::Bold);
        let tw = text_w(ui, &title, tf.clone());
        p.text(pos2(r.min.x + 31.0, cy), Align2::LEFT_CENTER, title, tf, DIM);
        if !self.st.console_open {
            let last = self.st.log.last().cloned().unwrap_or_else(|| self.tx.t("rp.ready"));
            let g = p.layout(last, theme::font(9.1, W::Regular), MUTED, f32::INFINITY);
            let room = r.max.x - 30.0 - (r.min.x + 31.0 + tw + 10.0);
            let clip = p.with_clip_rect(Rect::from_min_size(pos2(r.min.x + 31.0 + tw + 10.0, head.min.y), vec2(room.max(0.0), 28.0)));
            clip.galley(pos2(r.min.x + 31.0 + tw + 10.0, cy - g.size().y / 2.0), g, MUTED);
        }
        p.text(pos2(r.max.x - 16.0, cy), Align2::CENTER_CENTER, if self.st.console_open { "▴" } else { "▾" }, theme::font(10.0, W::Regular), MUTED);
        if resp.on_hover_text(self.tx.t("rp.consoleTip")).clicked() {
            self.st.console_open = !self.st.console_open;
        }
        if self.st.console_open {
            let body = Rect::from_min_max(pos2(r.min.x + 10.0, head.max.y), pos2(r.max.x - 6.0, r.max.y - 6.0));
            p.rect_filled(body, 5, BG_INPUT);
            ui.scope_builder(UiBuilder::new().max_rect(body.shrink(6.0)), |ui| {
                egui::ScrollArea::vertical().id_salt("console").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(egui::RichText::new(self.tx.t("rp.ready")).font(theme::mono(9.5)).color(DIM));
                    for l in &self.st.log {
                        ui.label(egui::RichText::new(l).font(theme::mono(9.5)).color(MUTED));
                    }
                });
            });
        }
    }

    // ------------------------------------------------------------------ Tastatur

    fn keys(&mut self, ctx: &egui::Context) {
        // Textfeld hat den Fokus, eine Ausklapp-Liste ist offen (die schließt selbst mit Escape) oder das Text-Fenster
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || self.text.is_open() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let mut todo: Vec<&str> = Vec::new();
        let (copy, cut, paste) = ctx.input(|i| {
            let mut c = (false, false, false);
            for e in &i.events {
                match e {
                    egui::Event::Copy => c.0 = true,
                    egui::Event::Cut => c.1 = true,
                    egui::Event::Paste(_) => c.2 = true,
                    _ => {}
                }
            }
            c
        });
        ctx.input_mut(|i| {
            if i.consume_key(cmd | Modifiers::SHIFT, Key::Z) || i.consume_key(cmd, Key::Y) {
                todo.push("redo");
            }
            if i.consume_key(cmd, Key::Z) {
                todo.push("undo");
            }
            if i.consume_key(cmd, Key::A) {
                todo.push("selectAll");
            }
            if i.consume_key(cmd, Key::O) {
                todo.push("openProject");
            }
            if i.consume_key(cmd, Key::S) {
                todo.push("saveProject");
            }
            if i.consume_key(cmd, Key::G) {
                todo.push("group");
            }
            if i.consume_key(cmd, Key::U) {
                todo.push("ungroup");
            }
            if i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace) {
                todo.push("delete");
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                todo.push("escape");
            }
            if i.key_pressed(Key::Enter) && i.modifiers.is_none() {
                todo.push("enter");
            }
            if i.consume_key(Modifiers::NONE, Key::F8) {
                todo.push("ortho");
            }
            for (k, t) in [
                (Key::V, "tool:select"),
                (Key::H, "tool:pan"),
                (Key::L, "tool:line"),
                (Key::R, "tool:rect"),
                (Key::C, "tool:circle"),
                (Key::E, "tool:ellipse"),
                (Key::P, "tool:polygon"),
                (Key::A, "tool:arc"),
                (Key::T, "tool:text"),
                (Key::M, "tool:measure"),
                (Key::N, "tool:node"),
                (Key::B, "tool:pen"),
                (Key::D, "tool:dim"),
                (Key::F, "zoomFit"),
            ] {
                if i.consume_key(Modifiers::NONE, k) {
                    todo.push(t);
                }
            }
        });
        if copy || cut {
            todo.push("copy");
        }
        if cut {
            todo.push("delete");
        }
        if paste {
            todo.push("paste");
        }
        for t in todo {
            if (t == "delete" || t == "enter") && (self.cv_key(t) || self.con_key(t) || self.ms_key(t)) {
                continue;
            }
            if let Some(name) = t.strip_prefix("tool:") {
                if let Some(tool) = Tool::from_name(name) {
                    self.set_tool(tool);
                }
            } else if t == "enter" {
                // Enter beim Linienzeichnen: das macht line_input selbst
            } else if t == "ortho" {
                self.dt.opts.ortho = !self.dt.opts.ortho;
                self.dt_save();
            } else if t == "escape" {
                if self.dt_escape() {
                } else if !self.ed.line.is_empty() {
                    self.ed.line.clear();
                } else if !self.ed.sel.is_empty() {
                    self.ed.sel.clear();
                } else {
                    self.set_tool(Tool::Select);
                }
            } else {
                self.command(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flyout_labels_like_the_app() {
        assert_eq!(split_tip("Linie / Polylinie (L)"), ("Linie / Polylinie".to_string(), Some("L".to_string())));
        assert_eq!(split_tip("Rechteck (R) – Shift = Quadrat"), ("Rechteck".to_string(), Some("R".to_string())));
        assert_eq!(split_tip("Zahnrad-Generator: Stirnräder (GT2, HTD)").0, "Zahnrad-Generator");
        assert_eq!(split_tip("Projekt öffnen (Strg+O)").1.as_deref(), Some("Strg+O"));
        assert_eq!(split_tip("Horizontal spiegeln"), ("Horizontal spiegeln".to_string(), None));
        // lange Klammer ist keine Taste
        assert_eq!(split_tip("Alles (für sehr viele Formen gleichzeitig)").1, None);
    }

    #[test]
    fn numbers_with_comma_or_point() {
        assert_eq!(parse_num(" 12,5 "), Some(12.5));
        assert_eq!(parse_num("-2.0"), Some(-2.0));
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num("inf"), None);
    }

    #[test]
    fn every_toolbar_text_exists_in_every_language() {
        let mut keys: Vec<String> = Vec::new();
        for board in [GENERATORS, EXTRAS, EDIT] {
            for (grp, _, items) in board {
                keys.push(format!("fly.grp.{grp}"));
                keys.extend(items.iter().map(|n| format!("tip.cmd.{n}")));
            }
        }
        for n in ["line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "pen", "node", "trim", "extend", "corner", "measure", "dim", "lineDim", "constrain", "select", "pan", "text"] {
            keys.push(format!("tip.tool.{n}"));
        }
        for n in ["importFile", "reimport", "openProject", "recentProjects", "saveProject", "exportVector", "selectOpen", "selectSameLayer", "selectSameSize", "boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore", "imageMask", "imageSplit", "toImage", "rotateLeft", "rotateRight", "mirrorH", "mirrorV", "shear", "scaleRef", "stretch", "alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "distributeH", "distributeV", "undo", "redo", "copy", "paste", "duplicateDialog", "delete", "selectAll", "group", "ungroup", "zoomFit", "cmdLine", "extrude"] {
            keys.push(format!("tip.cmd.{n}"));
        }
        for (_, k, t, _) in PATH_MODES {
            keys.push(k.to_string());
            keys.push(t.to_string());
        }
        for m in MODES {
            keys.push(format!("mode.{m}"));
            keys.push(format!("mode.{m}Tip"));
        }
        for k in [
            "nav.cam", "nav.sim", "nav.library", "nav.setup", "nav.offline", "support.btnTip", "cam.btnTip", "theme.tip", "upd.aboutTip", "unit.tipMm", "fly.shapes", "fly.curves",
            "fly.measure", "fly.generators", "fly.extras", "fly.file", "fly.fileLabel", "fly.selectSim", "fly.combine", "fly.edit", "fly.image", "fly.transform", "fly.align", "tip.cmdSearch",
            "d3.tip", "stock.placeTip", "tip.material", "tip.showTools", "tip.snapObjects", "tip.ortho", "tip.snapGrid", "mat3d.off", "rp.toMachineTip", "rp.saveGcodeTip", "rp.simulateTip",
            "cost.tip", "bed.name", "bed.tabTip", "bed.tabTipActive", "bed.addTip", "bed.move", "bed.moveTip", "bed.done", "bed.doneTip", "hist.bar", "hist.start", "hist.now", "hist.undone",
            "hist.n", "hist.empty", "hist.hide", "hist.show", "m.state.Offline", "rp.noJob", "rp.toMachine", "rp.start", "m.pauseTip", "rp.stop", "rp.stopTip", "res.btnTip",
            "rp.tabObject", "rp.tabJob", "rp.tabMachine", "rp.sub.edit", "rp.sub.tabs", "rp.sub.output", "rp.sub.material", "rp.sub.settings", "rp.sub.connect", "rp.sub.move",
            "rp.sub.tool", "rp.sub.extra", "rp.noSel", "rp.properties", "rp.centerX", "rp.centerY", "rp.width", "rp.height", "rp.lockRatio", "rp.rotate", "rp.rotateTip", "rp.pathMode",
            "rp.inlay", "rp.inlayTip", "rp.millParams", "tool.section", "rp.depth", "rp.startH", "rp.startH.top", "rp.startHTip", "rp.console", "rp.consoleTip", "rp.ready", "mode.applied", "mode.part",
            "mode.hole", "mode.engrave", "mode.pocket", "mode.vcarve", "mode.drill", "mode.face", "hint.select", "hint.pan", "hint.line", "hint.rect", "hint.circle", "hint.ellipse",
            "hint.text",
        ] {
            keys.push(k.to_string());
        }
        for code in ["add", "del", "move", "edit", "props", "other"] {
            keys.push(format!("hist.k.{code}"));
        }
        for (lang, _) in texts::LANGS {
            let tx = texts::Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }
}
