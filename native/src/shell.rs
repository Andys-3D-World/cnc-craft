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
use crate::{machtab, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Modifiers, Pos2, Rect, RectAlign, Response, Sense, Stroke, StrokeKind, UiBuilder, Vec2};

/// Farbe „Info“ der App (--color-info) und der Eigenschafts-Schritte im Verlauf
const INFO: Color32 = Color32::from_rgb(0x37, 0xa6, 0xff);
const PROPS: Color32 = Color32::from_rgb(0xa9, 0x8b, 0xff);
const PLASMA: Color32 = Color32::from_rgb(0xf7, 0x67, 0x07);
/// so viele Verlauf-Schritte zeigt die Leiste (SHOWN in src-ui/histbar.rs)
const HIST_SHOWN: usize = 40;
/// ab so vielen Linienstücken wird die Auswahl nur als Rahmen gezeigt
const SEL_MAX_SEGS: usize = 1_000_000;
/// gestrichelt (Materialansicht) nur bis hier: die Striche rechnet das Fenster selbst, mehr davon bremst jedes Bild
const SEL_MAX_DASHED: usize = 3_000;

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
pub(crate) const ICO_SHOW_TOOLS: &str = r#"<path d="M9 3h6v6H9z"/><path d="M9.5 9l-.5 9 3 3 3-3-.5-9"/><path d="M9.3 12.5l5.4-2M9.2 16l5.6-2.2"/>"#;
pub(crate) const ICO_RULER: &str = r#"<rect x="3" y="8" width="18" height="8" rx="1"/><path d="M7 8v3M11 8v4M15 8v3M19 8v4"/>"#;
pub(crate) const ICO_SNAP_OBJ: &str = r#"<path d="M6 4v8a6 6 0 0012 0V4h-4v8a2 2 0 01-4 0V4z"/><path d="M6 7.5h4M14 7.5h4"/>"#;
pub(crate) const ICO_SNAP_GRID: &str = r#"<rect x="4" y="4" width="16" height="16"/><path d="M4 9.3h16M4 14.6h16M9.3 4v16M14.6 4v16"/>"#;

/// Spalten der großen Aufklapp-Tafeln: Überschrift, Farbe, Einträge
pub(crate) type Board = &'static [(&'static str, Color32, &'static [&'static str])];
const ORANGE: Color32 = theme::FLY_ORANGE;
const PINK: Color32 = theme::FLY_PINK;
pub(crate) const EDIT: Board = &[
    ("outline", ORANGE, &["offset", "fillet", "heal", "thickness", "dogbone", "centerFix"]),
    ("parts", PINK, &["drawLayers", "array", "copiesOnPath", "patternFill", "tiles", "seamSplit", "longBoard", "splitParts", "relief", "reliefMix", "keepOut"]),
    ("paths", ACCENT, &["joinLines", "explode", "textOnPath", "textInShape", "warp", "centreLine", "simplify", "perforate", "stencilBridge", "dedupe", "cutStart", "reverseDir"]),
];
/// Befehle, die das Probestück schon kann
const WORKING: [&str; 19] =
    ["newProject", "importFile", "openProject", "insertProject", "saveProject", "exportVector", "gear", "rotateLeft", "rotateRight", "mirrorH", "mirrorV", "alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "line", "rect"];
/// Kann das Programm den Befehl ausführen? Sonst steht er grau in den Menüs. Jedes Paket, das `App::command` fragt, gehört hierher
pub(crate) fn command_works(gens: &crate::gens::GenWin, name: &str) -> bool {
    WORKING.contains(&name)
        || crate::a2::OWN.contains(&name)
        || crate::basecmd::works(name)
        || gens.has(name)
        || crate::editwin::WORKS.contains(&name)
        || crate::extras::WORKS.contains(&name)
        || crate::a9::works(name)
        || crate::a9b::works(name)
        || crate::a6b::works(name)
}

/// „Bedingung“ (Skizze) fehlt noch: bleibt grau
const WORKING_TOOLS: [&str; 26] = [
    "line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "free", "spiral", "arrow", "rect3", "circle3", "text", "pen", "node", "trim", "extend", "corner", "blend", "measure", "dim",
    "lineDim", "constrain",
];

/// Bahn-Arten im rechten Feld: Wert, Text, Hinweis, Zeichen
pub(crate) const PATH_MODES: [(&str, &str, &str, &str); 8] = [
    ("outside", "rp.modeOutside", "rp.modeOutsideTip", "diamond"),
    ("inside", "rp.modeInside", "rp.modeInsideTip", "hole"),
    ("on-line", "rp.modeOnLine", "rp.modeOnLineTip", "pencil"),
    ("pocket", "rp.modePocket", "rp.modePocketTip", "rect"),
    ("vcarve", "rp.modeVcarve", "rp.modeVcarveTip", "triangleDown"),
    ("drill", "rp.modeDrill", "rp.modeDrillTip", "screw"),
    ("face", "rp.modeFace", "rp.modeFaceTip", "wood"),
    ("tslot", "rp.modeTslot", "rp.modeTslotTip", "tslot"),
];

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Drag {
    None,
    Band([f64; 2], [f64; 2]),
    Move([f64; 2]),
    /// Griff zum Skalieren oder Drehen (selgrip.rs)
    Grip,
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
    /// Linien der Auswahl und wofür sie gebaut wurden (sel_lines)
    sel_segs: Vec<Seg>,
    sel_key: Option<(edit::SelKey, Color32)>,
    pub(crate) drag: Drag,
    /// Eingabefelder rechts: X-Mitte, Y-Mitte, Breite, Höhe, Drehen, Tiefe
    fields: [String; 6],
    /// Fenster rund um 3D-Modelle (stlwin.rs)
    pub models: crate::stlwin::ModelWins,
    /// gezogene Breite des rechten Felds und Höhe der Konsole (0 = wie in der App ab Werk; chrome.rs)
    pub panel_w: f32,
    pub console_h: f32,
    /// Zeilen der Befehlsleiste im letzten Bild (sie bricht um wie in der App)
    pub bar_rows: usize,
    /// letzte Lage der Maus über der Zeichenfläche (mm) für die Statuszeile
    pub last_mm: Option<[f32; 2]>,
    /// Eingabezeile der Konsole, Rasterfeld der Leiste
    pub cmd: String,
    pub grid_text: String,
    /// „Alles löschen?“ offen
    pub confirm_clear: bool,
    /// Fenstertitel: Grundtitel der App und der gerade gesetzte
    pub base_title: String,
    pub title_now: String,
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
            sel_segs: Vec::new(),
            sel_key: None,
            drag: Drag::None,
            fields: Default::default(),
            models: Default::default(),
            panel_w: 0.0,
            console_h: 0.0,
            bar_rows: 2,
            last_mm: None,
            cmd: String::new(),
            grid_text: String::new(),
            confirm_clear: false,
            base_title: crate::chrome::base_title(),
            title_now: String::new(),
        }
    }
}

/// Seiten-Reiter der Kopfleiste: Seite, Text, Symbol
/// linkes Ende des rechten Blocks der Kopfleiste (Knopf-Gruppe … Verbindung), Abstand vom rechten Rand
const HDR_RIGHT: f32 = 468.0;
/// Breite des Sprach-Felds der Kopfleiste, und wenn es eng ist
const HDR_LANG: (f32, f32) = (150.0, 104.0);

/// Wie viel die Kopfleiste zeigt. Reicht die Breite nicht, fällt nacheinander weg: Breite im Sprach-Feld, der Schriftzug
/// neben dem Zeichen, die Symbole der Seiten-Reiter, zuletzt die Namen der Seiten, die gerade nicht offen sind
#[derive(Clone, Copy, PartialEq, Debug)]
struct Hdr {
    lang: f32,
    brand: bool,
    icons: bool,
    names: bool,
}
impl Hdr {
    /// `tabs` = Breiten der Seiten-Namen, `on` = offene Seite, `extra` = Stopp und Hinweis auf eine neue Version
    fn fit(width: f32, tabs: &[f32], on: usize, extra: f32) -> Hdr {
        let all = Hdr { lang: HDR_LANG.0, brand: true, icons: true, names: true };
        let small = Hdr { lang: HDR_LANG.1, ..all };
        let steps = [all, small, Hdr { brand: false, ..small }, Hdr { brand: false, icons: false, ..small }];
        let fits = |h: &Hdr| h.tabs_end(tabs, on) + 10.0 <= width - h.right() - extra;
        steps.into_iter().find(fits).unwrap_or(Hdr { brand: false, names: false, ..small })
    }
    /// linkes Ende des rechten Blocks, Abstand vom rechten Rand
    fn right(&self) -> f32 {
        HDR_RIGHT - (HDR_LANG.0 - self.lang)
    }
    /// Anfang des ersten Reiters, Abstand vom linken Rand
    fn tabs_start(&self) -> f32 {
        if self.brand { 145.0 } else { 54.0 }
    }
    fn tab_w(&self, text: f32, on: bool) -> f32 {
        // nur das Symbol: gleich breit wie hoch, mit etwas Rand
        if self.names || on { crate::pagelook::seg_w(text, self.icons) } else { 41.0 }
    }
    fn tabs_end(&self, tabs: &[f32], on: usize) -> f32 {
        tabs.iter().enumerate().fold(self.tabs_start(), |x, (i, w)| x + self.tab_w(*w, i == on) + 3.5)
    }
}
/// Höhe der Kopfleiste
const TOP: f32 = 46.0;

const PAGE_TABS: [(Page, &str, &str); 4] = [(Page::Design, "nav.cam", "palette"), (Page::Sim, "nav.sim", "clap"), (Page::Library, "nav.library", "books"), (Page::Setup, "nav.setup", "gear")];

/// Hinweis aufteilen wie die Aufklapp-Listen der App: Name bis „ – “, „: “, „：“, „ - “ oder „ (“/„（“; Taste aus der Klammer
pub fn split_tip(tip: &str) -> (String, Option<String>) {
    let cut = [" – ", ": ", "：", " - ", " (", "（"].iter().filter_map(|s| tip.find(s)).min().unwrap_or(tip.len());
    let label = tip[..cut].trim().to_string();
    (label, shortcut_in(tip))
}

/// Nur echte Tastenkürzel aus Klammern lösen; erklärende Klammern wie „(GT2, HTD)“ oder „(mm)“ sind keine Taste.
fn shortcut_in(tip: &str) -> Option<String> {
    let chars: Vec<(usize, char)> = tip.char_indices().collect();
    let mut found = None;
    for (i, &(byte, c)) in chars.iter().enumerate() {
        let close = match c {
            '(' => ')',
            '（' => '）',
            _ => continue,
        };
        if let Some(&(end, _)) = chars[i + 1..].iter().find(|&&(_, x)| x == close) {
            let inner = &tip[byte + c.len_utf8()..end];
            if is_shortcut(inner) {
                found = Some(inner.trim().to_string());
            }
        }
    }
    found
}

fn is_shortcut(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.len() > 12 || !s.is_ascii() {
        return false;
    }
    let mut parts = 0;
    let mut has_key = false;
    for part in s.split('+') {
        let p = part.trim();
        if p.is_empty() {
            return false;
        }
        let lower = p.to_ascii_lowercase();
        let modifier = matches!(lower.as_str(), "ctrl" | "control" | "strg" | "shift" | "alt" | "altgr" | "cmd" | "command" | "meta" | "option" | "opt" | "win" | "super");
        if modifier {
            parts += 1;
            continue;
        }
        let named = matches!(lower.as_str(), "enter" | "return" | "esc" | "escape" | "del" | "delete" | "backspace" | "tab" | "space" | "home" | "end" | "pgup" | "pgdn" | "pageup" | "pagedown" | "insert" | "ins" | "pause" | "printscreen" | "caps" | "capslock");
        let fkey = lower.len() >= 2 && lower.starts_with('f') && lower[1..].parse::<u8>().map(|n| (1..=24).contains(&n)).unwrap_or(false);
        let single = p.chars().count() == 1 && p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "?!.,-=[]\\/`".contains(c));
        if !(single || named || fkey) {
            return false;
        }
        has_key = true;
        parts += 1;
    }
    parts >= 1 && has_key
}

/// Getipptes in einem Maß-Feld: eine Zahl (auch eine Rechnung) oder eine Formel, die mitläuft (livevars.rs)
enum Typed {
    Number(f64),
    Formula(String),
}

/// Zahl aus einem Eingabefeld (Komma oder Punkt); Rechnungen und Maßnamen wie in der App (calcnum.rs)
pub fn parse_num(s: &str) -> Option<f64> {
    crate::calcnum::eval(s)
}

pub(crate) fn text_w(ui: &egui::Ui, s: &str, f: egui::FontId) -> f32 {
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

pub(crate) fn mode_icon(mode: &str) -> &'static str {
    match mode {
        "laser" => "laser",
        "plasma" => "flame",
        "lathe" => "screw",
        "plotter" => "cut",
        _ => "endmill",
    }
}

pub(crate) fn fly_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(9)
        .inner_margin(5)
        .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) })
}

/// ob in der linken Leiste die Namen unter den Symbolen Platz haben
fn nav_names(r: Rect) -> bool {
    r.height() >= 12.0 * 46.0 + 36.0
}
/// Platz des oberen Knopfs `i` der linken Leiste (0–7), nach dem zweiten und dem sechsten ein Strich
pub(crate) fn nav_slot(r: Rect, i: usize) -> Rect {
    let h = if nav_names(r) { 46.0 } else { 40.0 };
    let gap = if i >= 6 { 22.0 } else if i >= 2 { 11.0 } else { 0.0 };
    Rect::from_min_size(pos2(r.min.x + 4.0, r.min.y + 6.0 + gap + i as f32 * h), vec2(r.width() - 8.0, h - 3.0))
}
/// Platz des Knopfs `k` von unten (0–3)
fn nav_low(r: Rect, k: usize) -> Rect {
    let h = if nav_names(r) { 46.0 } else { 40.0 };
    Rect::from_min_size(pos2(r.min.x + 4.0, r.max.y - 4.0 - (k + 1) as f32 * h), vec2(r.width() - 8.0, h - 3.0))
}

impl App {
    /// Hinweis eines Knopfs, der noch nicht geht
    pub(crate) fn not_yet(&self, tip_key: &str) -> String {
        let tip = self.tx.t(tip_key);
        format!("{tip}\n\n{}", self.tx.t("nat.notYet"))
    }

    pub fn log(&mut self, s: String) {
        self.rest.repeat.push(&mut self.st.log, &s);
    }

    /// Platz für Fenster (unter der Kopfleiste) und die Stelle, an der sie aufgehen: im Entwurf mitten über der
    /// Zeichenfläche, damit das rechte Feld mit Start und Stopp frei bleibt
    pub(crate) fn window_room(&self, full: Rect) -> (Rect, Pos2) {
        if self.touch.on {
            return (full, full.center());
        }
        let room = Rect::from_min_max(pos2(full.min.x + 4.0, full.min.y + TOP + 4.0), full.max - vec2(4.0, 4.0));
        let right = if self.st.page == Page::Design { crate::chrome::panel_width(full.width(), self.st.panel_w) } else { 0.0 };
        let left = if right > 0.0 { crate::chrome::STRIP_W } else { 0.0 };
        (room, pos2((full.min.x + left + full.max.x - right) / 2.0, room.center().y))
    }

    /// das ganze Fenster
    pub fn shell(&mut self, ui: &mut egui::Ui) {
        let full = ui.max_rect();
        let o = full.min;
        ui.painter().rect_filled(full, 0.0, BG_APP);
        // rechtes Feld so breit wie in der App (gemerkte Breite cnc_craft_panel_w_cam, sonst clamp(320px, 27vw, 430px))
        let rp_w = crate::chrome::panel_width(full.width(), self.st.panel_w);
        let top = o.y + TOP;
        let right = Rect::from_min_max(pos2(full.max.x - rp_w, top), full.max);
        let nav = Rect::from_min_max(pos2(o.x, top), pos2(o.x + crate::chrome::STRIP_W, full.max.y));
        let (x0, x1) = (nav.max.x + 1.0, right.min.x - 1.0);
        // Befehlsleiste bricht um wie in der App: Höhe aus den Zeilen des letzten Bilds
        let bar_y1 = top + crate::chrome::bar_height(self.st.bar_rows);
        let bar = Rect::from_min_max(pos2(x0, top), pos2(x1, bar_y1));
        // Reiter der offenen Projekte, sobald es mehr als eines gibt (ptabs.rs)
        let tabs_h = if self.tabs.many() { crate::ptabs::HIGH } else { 0.0 };
        let tabs = Rect::from_min_max(pos2(x0, bar_y1), pos2(x1, bar_y1 + tabs_h));
        let beds = Rect::from_min_max(pos2(x0, tabs.max.y), pos2(x1, tabs.max.y + 31.0));
        let hist_h = if self.st.hist_shown { 28.0 } else { 0.0 };
        let hist = Rect::from_min_max(pos2(x0, full.max.y - hist_h), pos2(x1, full.max.y));
        let canvas = Rect::from_min_max(pos2(x0, beds.max.y), pos2(x1, hist.min.y));
        let page = self.st.page;
        if page != Page::Design {
            self.pick.close();
        }
        match page {
            Page::Design => {
                // Auswahlfenster zuerst: Enter, Esc und Pfeile gehören ihm (picker.rs). Es lässt alles rundherum frei
                self.picker_window(ui.ctx(), canvas, [nav_slot(nav, 6), nav_slot(nav, 7)]);
                // Maus über dem Knoten-Editor: seine Tasten (Strg+Z/D/F) gehen nicht an die Zeichnung
                if !self.ex.ng.as_ref().is_some_and(|w| w.hovered) {
                    self.nudge_keys(ui.ctx());
                    self.a9b_keys(ui.ctx());
                    self.a2_keys(ui.ctx());
                    self.keys(ui.ctx());
                }
                self.canvas(ui, canvas);
            }
            // Simulation: ganze Breite wie in der App; Start/Pause/Stopp hat die Seite selbst (Kasten „Job“, simtab.rs)
            Page::Sim => self.sim_page(ui, Rect::from_min_max(pos2(o.x, top), full.max)),
            // Bibliothek und Einrichten: ganze Breite wie in der App (libtab.rs, setuptab.rs)
            Page::Library => self.lib_page(ui, Rect::from_min_max(pos2(o.x, top), full.max)),
            Page::Setup => self.setup_page(ui, Rect::from_min_max(pos2(o.x, top), full.max)),
        }
        self.header(ui, Rect::from_min_max(o, pos2(full.max.x, top)));
        if page == Page::Design {
            self.nav(ui, nav);
            self.toolbar(ui, bar);
            if tabs_h > 0.0 {
                self.tab_bar(ui, tabs);
            }
            self.bed_bar(ui, beds);
            if self.st.hist_shown {
                self.hist_bar(ui, hist);
            }
        }
        // rechtes Feld nur im Entwurf, wie in der App; auf den anderen Seiten Stopp oben in der Kopfleiste (header_stop)
        if page == Page::Design {
            self.right_panel(ui, right);
            self.panel_grip(ui, right, full);
        }
        self.tab_frame(ui.ctx());
        self.chrome_title(ui.ctx());
        self.clear_confirm(ui.ctx());
    }

    // ------------------------------------------------------------------ Kopfleiste

    /// Breite des Stopp-Knopfs der Kopfleiste (None = nicht da). Im Entwurf steht Stopp rechts in der Job-Leiste; in einem
    /// kleinen Programmfenster kann ein großes Fenster ihn dort verdecken, dann ist er auch oben (machine-safety)
    fn header_stop_w(&self, ui: &egui::Ui, r: Rect) -> Option<f32> {
        ((self.st.page != Page::Design || r.width() < 1280.0) && (self.link.connected() || self.plot.sending() || self.sg.demo.is_some())).then(|| 30.0 + text_w(ui, &self.tx.t("rp.stop"), theme::font(10.0, W::Semi)))
    }

    fn header(&mut self, ui: &mut egui::Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        let cy = r.center().y;
        // Marke: Fräser-Symbol weiß auf einem Akzent-Kästchen, daneben „CNC Craft“
        let mark = Rect::from_min_size(pos2(r.min.x + 12.0, cy - 14.0), Vec2::splat(28.0));
        p.rect_filled(mark, 8, ACCENT);
        p.rect_stroke(mark, 8, Stroke::new(1.0, Color32::from_white_alpha(28)), StrokeKind::Inside);
        self.icons.paint(&ctx, &p, "endmill", Rect::from_center_size(mark.center(), Vec2::splat(17.0)), Color32::WHITE);
        let f = theme::font(15.0, W::Bold);
        let g1 = p.layout_no_wrap("CNC".into(), f.clone(), TEXT);
        let w1 = g1.size().x;
        let y = cy - g1.size().y / 2.0;
        let tf = theme::font(11.05, W::Semi);
        let names: Vec<f32> = PAGE_TABS.iter().map(|t| text_w(ui, &self.tx.t(t.1), tf.clone())).collect();
        let here = PAGE_TABS.iter().position(|t| t.0 == self.st.page).unwrap_or(0);
        let stop_w = self.header_stop_w(ui, r);
        let fit = Hdr::fit(r.width(), &names, here, stop_w.map_or(0.0, |w| w + 8.0) + self.upd_pill_w());
        let hdr_right = fit.right();
        if fit.brand {
            p.galley(pos2(r.min.x + 48.0, y), g1, TEXT);
            p.galley(pos2(r.min.x + 48.0 + w1 + 3.0, y), p.layout_no_wrap("Craft".into(), f, ACCENT), ACCENT);
        }
        // Seiten-Reiter als Schalter-Gruppe: dunkle Mulde, gewählte Seite mit Akzent-Fläche (Entwurf … Einrichten)
        let start = r.min.x + fit.tabs_start();
        let well = Rect::from_min_max(pos2(start - 4.0, cy - 16.0), pos2(r.min.x + fit.tabs_end(&names, here) + 0.5, cy + 16.0));
        crate::pagelook::seg_well(&p, well, BG_APP);
        let mut x = start;
        for (i, (pg, key, icon)) in PAGE_TABS.into_iter().enumerate() {
            let text = self.tx.t(key);
            let named = fit.names || i == here;
            let w = fit.tab_w(names[i], i == here);
            let tr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
            let resp = crate::pagelook::seg_tab(ui, &mut self.icons, tr, egui::Id::unique(("page-tab", key)), fit.icons.then_some(icon), if named { &text } else { "" }, i == here);
            let resp = if named { resp } else { resp.on_hover_text(&text) };
            if resp.clicked() {
                self.st.page = pg;
            }
            x += w + 3.5;
        }
        // rechte Seite: Knopf-Gruppe (Handbuch, Herz, Kamera, Info, Sonne, mm), Sprache, Verbindung
        // Abstände vom rechten Rand gelten für das breite Sprach-Feld; ist es schmaler, rückt alles nach rechts
        let less = HDR_LANG.0 - fit.lang;
        let right = |dx: f32, w: f32| Rect::from_min_size(pos2(r.max.x - dx + less, r.min.y + 10.0), vec2(w, 26.0));
        let group = Rect::from_min_max(pos2(r.max.x - hdr_right, cy - 15.0), pos2(r.max.x - 290.0 + less, cy + 15.0));
        p.rect_filled(group, 15, BG_APP);
        p.rect_stroke(group, 15, Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);
        let tips = [("heart", 436.0, "support.btnTip", Some(theme::HEART), 12.0), ("camera", 408.0, "cam.btnTip", None, 14.0), ("sun", 352.0, "theme.tip", None, 14.0)];
        for (icon, dx, tip, tint, size) in tips {
            // Herz (Unterstützen), Kamera (Fenster) und Sonne (hell/dunkel), a2.rs
            let works = true;
            let on = (icon == "heart" && self.a2.support) || (icon == "sun" && self.a2.light) || (icon == "camera" && self.a2.camera);
            let resp = theme::icon_button(ui, &mut self.icons, Look::Ghost, Slot::At(right(dx, 26.0)), icon, size, on, works, tint);
            let resp = if works { resp.on_hover_text(self.tx.t(tip)) } else { resp.on_hover_text(self.not_yet(tip)) };
            match icon {
                "heart" => self.support_popup(&resp),
                "sun" if resp.clicked() => self.toggle_theme(),
                "camera" if resp.clicked() => self.a2.camera = !self.a2.camera,
                _ => {}
            }
        }
        let info = theme::icon_button(ui, &mut self.icons, Look::Ghost, Slot::At(right(380.0, 26.0)), "info", 14.0, self.a2.about, true, None);
        if info.on_hover_text(self.tx.t("upd.aboutTip")).clicked() {
            self.a2.about = !self.a2.about;
        }
        // Handbuch „?“ (handbook.rs), vorn in der Gruppe; Stopp und freier Platz rechnen ab der Gruppe (header_free)
        let qr = right(HDR_RIGHT - 4.0, 26.0);
        {
            let resp = ui.allocate_rect(qr, Sense::click());
            let on = self.a2.hb.open;
            if on {
                p.rect_filled(qr, 13, ACCENT_GLOW);
            } else if resp.hovered() {
                p.rect_filled(qr, 13, Color32::from_white_alpha(16));
            }
            p.text(qr.center(), Align2::CENTER_CENTER, "?", theme::font(12.5, W::Bold), if resp.hovered() || on { TEXT } else { MUTED });
            if resp.on_hover_text(self.tx.t("hb.btnTip")).clicked() {
                if on {
                    self.a2.hb.open = false;
                } else {
                    self.handbook_open();
                }
            }
        }
        // Einheit (mm/Zoll): Klick schaltet um
        let mm = right(324.0, 30.0);
        let resp = ui.allocate_rect(mm, Sense::click());
        if resp.hovered() {
            p.rect_filled(mm, 13, Color32::from_white_alpha(16));
        }
        p.text(mm.center(), Align2::CENTER_CENTER, crate::unitfld::unit(), theme::font(9.36, W::Bold), if resp.hovered() { TEXT } else { MUTED });
        let inch = crate::unitfld::inch();
        if resp.on_hover_text(self.tx.t(if inch { "unit.tipIn" } else { "unit.tipMm" })).clicked() {
            self.unit_choose(!inch);
        }
        // Sprache
        self.icons.paint(&ctx, &p, "globe", Rect::from_min_size(pos2(r.max.x - 282.0 + less, cy - 8.0), Vec2::splat(16.0)), MUTED);
        let lr = right(262.0, fit.lang);
        ui.scope_builder(UiBuilder::new().max_rect(lr), |ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            ui.spacing_mut().icon_width = 9.0;
            // rund wie die Knopf-Gruppe daneben (nur der Knopf; die offene Liste behält ihren Stil)
            let w = &mut ui.visuals_mut().widgets;
            for (st, line) in [(&mut w.inactive, BORDER_SUBTLE), (&mut w.hovered, BORDER), (&mut w.active, BORDER), (&mut w.open, BORDER)] {
                st.corner_radius = 13.into();
                st.bg_fill = BG_APP;
                st.weak_bg_fill = BG_APP;
                st.bg_stroke = Stroke::new(1.0, line);
            }
            if let Some(p) = crate::langpack::combo(ui, &self.tx, "lang", fit.lang - 16.0, Some(theme::font(9.75, W::Regular))) {
                self.lang_pick(p);
            }
        });
        // Stopp oben (#header-stop der App): auf den Seiten ohne rechtes Feld, solange eine Maschine verbunden ist oder
        // an den Plotter gesendet wird – tut dasselbe wie Stopp in der Job-Leiste (machine-safety: Stopp immer erreichbar)
        let mut left = r.max.x - hdr_right - 10.0;
        if let Some(w) = stop_w {
            left -= w + 8.0;
            let t = self.tx.t("rp.stop");
            let sr = Rect::from_min_size(pos2(r.max.x - hdr_right - 10.0 - w, r.min.y + 10.0), vec2(w, 26.0));
            let resp = theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::At(sr), Some("stop"), &t, true).on_hover_text(self.tx.t("rp.stopTip"));
            if crate::press::now(&resp) {
                self.stop_click(&ctx);
            }
        }
        // neue Version gefunden: Knopf links daneben (updwin.rs)
        self.upd_pill(ui, left, r.min.y + 10.0);
        // Verbindung als Abzeichen rechts bündig: Punkt und Text (je nach Zustand und Sprache verschieden lang)
        let on = self.link.connected();
        let g = p.layout_no_wrap(self.tx.t(if on { "nav.online" } else { "nav.offline" }), theme::font(10.14, W::Semi), if on { TEXT } else { MUTED });
        let bw = (g.size().x + 30.0).min(100.0);
        let badge = Rect::from_min_size(pos2(r.max.x - 10.0 - bw, cy - 12.0), vec2(bw, 24.0));
        if on {
            p.rect_filled(badge, 12, SUCCESS.gamma_multiply(0.14));
            p.rect_stroke(badge, 12, Stroke::new(1.0, SUCCESS.gamma_multiply(0.5)), StrokeKind::Inside);
            p.circle_filled(pos2(badge.min.x + 13.0, cy), 6.5, SUCCESS.gamma_multiply(0.25));
        } else {
            p.rect_filled(badge, 12, BG_APP);
            p.rect_stroke(badge, 12, Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);
        }
        p.circle_filled(pos2(badge.min.x + 13.0, cy), 3.5, if on { SUCCESS } else { DIM });
        let col = if on { TEXT } else { MUTED };
        p.galley(pos2(badge.min.x + 22.0, cy - g.size().y / 2.0), g, col);
    }

    // ------------------------------------------------------------------ linke Leiste

    fn nav(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([pos2(r.max.x + 0.5, r.min.y), pos2(r.max.x + 0.5, r.max.y)], Stroke::new(1.0, BORDER));
        // Namen unter den Symbolen, solange alle zwölf Knöpfe Platz haben
        let names = nav_names(r);
        let word = |tx: &crate::texts::Texts, k: &str| if names { tx.t(&format!("nav.l.{k}")) } else { String::new() };
        let sep = |i: usize| {
            let y = nav_slot(r, i).min.y - 5.5;
            p.line_segment([pos2(r.min.x + 14.0, y), pos2(r.max.x - 14.0, y)], Stroke::new(1.0, BORDER));
        };
        let tool = self.ed.tool;
        for (i, t, tip, key) in [(0, Tool::Select, "tip.tool.select", "select"), (1, Tool::Pan, "tip.tool.pan", "pan")] {
            if theme::nav_button(ui, &mut self.icons, nav_slot(r, i), t.name(), &word(&self.tx, key), tool == t, true).on_hover_text(self.tx.t(tip)).clicked() {
                self.set_tool(t);
            }
        }
        sep(2);
        // Formen
        let st = self.st.shape_tool;
        let resp = theme::nav_button(ui, &mut self.icons, nav_slot(r, 2), st.name(), &word(&self.tx, "shapes"), tool.draws(), true);
        theme::nav_tri(ui, resp.rect, names);
        let resp = resp.on_hover_text(self.tx.t("fly.shapes"));
        crate::lookscene::shapes(ui.ctx(), &resp);
        let items = ["line", "free", "rect", "rect3", "circle", "circle3", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "spiral", "arrow"];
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
        let resp = theme::nav_button(ui, &mut self.icons, nav_slot(r, 3), "text", &word(&self.tx, "text"), tool == Tool::Text, text_ok);
        if resp.on_hover_text(self.tx.t("tip.tool.text")).clicked() {
            self.set_tool(Tool::Text);
        }
        for (i, cur, on, fly, items) in [
            (4, self.st.curve_tool, tool.curves(), "fly.curves", &["pen", "node", "trim", "extend", "corner", "blend"][..]),
            (5, self.st.measure_tool, tool.measures(), "fly.measure", &["measure", "dim", "lineDim", "constrain"][..]),
        ] {
            let resp = theme::nav_button(ui, &mut self.icons, nav_slot(r, i), cur.name(), &word(&self.tx, &fly[4..]), on, true);
            theme::nav_tri(ui, resp.rect, names);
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
        sep(6);
        // Generatoren und Extras: ein Fenster mit Suche und Bildern (picker.rs)
        for (i, (icon, fly)) in [("boxgen", "fly.generators"), ("extras", "fly.extras")].into_iter().enumerate() {
            let resp = theme::nav_button(ui, &mut self.icons, nav_slot(r, 6 + i), icon, &word(&self.tx, &fly[4..]), self.pick.board() == Some(i), true);
            theme::nav_tri(ui, resp.rect, names);
            if resp.on_hover_text(self.tx.t(fly)).clicked() {
                self.pick.toggle(i);
            }
        }
        for (k, (icon, tip)) in [("gcode", "rp.toMachineTip"), ("gcodeSave", "rp.saveGcodeTip"), ("simulate", "rp.simulateTip"), ("cost", "cost.tip")].into_iter().enumerate() {
            let at = nav_low(r, 3 - k);
            if at.min.y < nav_slot(r, 7).max.y {
                continue; // Fenster zu niedrig: nicht über die oberen Knöpfe legen
            }
            // dieselben Abläufe wie die Knöpfe im Reiter „Auftrag“ (jobwins.rs)
            let resp = theme::nav_button(ui, &mut self.icons, at, icon, &word(&self.tx, icon), false, true);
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
    pub(crate) fn fly_item(&mut self, ui: &mut egui::Ui, icon: &str, tip_key: &str, col: Color32, enabled: bool, w: f32) -> Response {
        self.fly_item_col(ui, icon, tip_key, col, enabled, w, false)
    }

    /// wie fly_item; `danger` = Name in Rot (.fly-danger, „Alles löschen“)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fly_item_col(&mut self, ui: &mut egui::Ui, icon: &str, tip_key: &str, col: Color32, enabled: bool, w: f32, danger: bool) -> Response {
        let tip = self.tx.t(tip_key);
        let (label, kbd) = split_tip(&tip);
        let a = if enabled { 1.0 } else { 0.38 };
        let lc = if danger { DANGER } else { TEXT };
        let lx = 5.0 + 26.0 + 10.0;
        let mut right = w - 8.0;
        let kbd_galley = kbd.map(|k| {
            let g = ui.painter().layout_no_wrap(k, theme::mono(8.84), MUTED.gamma_multiply(a));
            let width = g.size().x + 10.0;
            right -= width + 6.0;
            (g, width)
        });
        let g = ui.painter().layout(label, theme::font(10.4, W::Regular), lc.gamma_multiply(a), (right - lx).max(20.0));
        let row_h = (g.size().y + 18.0).max(36.0).ceil();
        let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), if enabled { Sense::click() } else { Sense::hover() });
        let hover = enabled && resp.hovered();
        let p = ui.painter();
        if hover {
            p.rect_filled(rect, 6, col.gamma_multiply(0.12));
            p.rect_stroke(rect, 6, Stroke::new(1.0, col.gamma_multiply(0.55)), StrokeKind::Inside);
        }
        let chip = Rect::from_min_size(pos2(rect.min.x + 5.0, rect.center().y - 13.0), Vec2::splat(26.0));
        p.rect_filled(chip, 7, if hover { col } else { col.gamma_multiply(0.14 * a) });
        let ic = if hover { Color32::WHITE } else { col.gamma_multiply(a) };
        self.icons.paint(ui.ctx(), p, icon, Rect::from_center_size(chip.center(), Vec2::splat(14.0)), ic);
        if let Some((kg, kw)) = kbd_galley {
            let kr = Rect::from_min_size(pos2(rect.min.x + right, rect.center().y - 8.0), vec2(kw, 16.0));
            p.rect_filled(kr, 4, Color32::from_white_alpha(12));
            p.rect_stroke(kr, 4, Stroke::new(1.0, BORDER.gamma_multiply(a)), StrokeKind::Inside);
            p.galley(pos2(kr.min.x + 5.0, kr.center().y - kg.size().y / 2.0), kg, MUTED);
        }
        p.galley(pos2(rect.min.x + lx, rect.center().y - g.size().y / 2.0), g, lc);
        if enabled {
            resp.on_hover_text(tip)
        } else {
            resp.on_hover_text(format!("{tip}\n\n{}", self.tx.t("nat.notYet")))
        }
    }

    /// große Aufklapp-Tafel mit drei Spalten (Bearbeiten)
    pub(crate) fn board(&mut self, ui: &mut egui::Ui, cols: Board) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            for (grp, col, items) in cols {
                ui.vertical(|ui| {
                    ui.set_width(214.0);
                    let (hr, _) = ui.allocate_exact_size(vec2(214.0, 26.0), Sense::hover());
                    let p = ui.painter();
                    p.text(pos2(hr.min.x + 6.0, hr.center().y), Align2::LEFT_CENTER, self.tx.t(&format!("fly.grp.{grp}")), theme::font(10.8, W::Semi), TEXT);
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
        command_works(&self.gens, name)
    }

    pub(crate) fn command(&mut self, name: &str) {
        self.pick.used(name);
        if self.gens.has(name) {
            self.gens_around(true);
        }
        if self.base_command(name) || self.a2_own(name) || self.gens.open(name) || self.edit_command(name) || self.extras_command(name) || self.a9_command(name) || self.a9b_command(name) || self.a6b_command(name) {
            return;
        }
        match name {
            "importFile" => self.import_dialog(),
            "newProject" => self.new_project(),
            "openProject" => self.open_dialog(),
            "insertProject" => self.insert_dialog(),
            "saveProject" => {
                self.save_project(false);
            }
            "exportVector" => self.jw.export = true,
            "gear" => self.gear.open = true,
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

    // Befehlsleiste: chrome.rs (umbrechende Gruppen wie .editor-toolbar)

    // ------------------------------------------------------------------ Betten

    fn bed_bar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, BORDER));
        let ctx = ui.ctx().clone();
        let infos = self.project.infos();
        // Zahl am Reiter: Teile (eine Gruppe = ein Teil) der gezeigten Seite, wie die App
        let counts = self.bed_parts();
        let tf = theme::font(10.14, W::Regular);
        let bf = theme::font(9.1, W::Semi);
        let cy = r.center().y;
        let mut switch_to = None;
        // Reiter vorher ausmessen: passt die Leiste nicht, rollt sie wie in der App (.bed-tabs overflow-x: auto) seitwärts
        let tabs: Vec<(String, String, f32, f32)> = infos
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let name = if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { b.name.clone() };
                let text = format!("{name} · {}", self.tx.t(&format!("mode.{}", b.mode)));
                let badge = counts.get(i).copied().unwrap_or(b.n).to_string();
                let (tw, bw) = (text_w(ui, &text, tf.clone()), text_w(ui, &badge, bf.clone()) + 10.0);
                (text, badge, tw, bw)
            })
            .collect();
        let mv_t = self.tx.t("bed.move");
        let mv_w = (text_w(ui, &mv_t, theme::mono(9.88)) + 26.0).min(170.0);
        let left_w: f32 = tabs.iter().map(|t| 8.0 + 12.0 + 5.0 + t.2 + 6.0 + t.3 + 6.0 + 6.0).sum::<f32>() + 30.0;
        // „Platte frei machen“ nur mit verbrauchter Fläche, Papierkorb nur bei mehreren Betten
        let plate_t = self.bed_plate_used().then(|| self.tx.t("bed.plate"));
        let plate_w = plate_t.as_ref().map_or(0.0, |t| text_w(ui, t, tf.clone()) + 18.0 + 4.0);
        let del_w = if infos.len() > 1 { 24.0 + 4.0 } else { 0.0 };
        let need = 8.0 + left_w + 12.0 + plate_w + 56.0 + 4.0 + del_w + mv_w + 8.0;
        let sid = egui::Id::unique("nat-bed-bar-scroll");
        let over = (need - r.width()).max(0.0);
        let mut scroll: f32 = ctx.data(|d| d.get_temp(sid)).unwrap_or(0.0);
        if over > 0.0 && ui.rect_contains_pointer(r) {
            let d = ctx.input(|i| i.smooth_scroll_delta);
            scroll -= if d.x != 0.0 { d.x } else { d.y };
        }
        scroll = scroll.clamp(0.0, over);
        ctx.data_mut(|d| d.insert_temp(sid, scroll));
        let p = p.with_clip_rect(r);
        let mut x = r.min.x + 8.0 - scroll;
        for (i, b) in infos.iter().enumerate() {
            let (text, badge, tw, bw) = tabs[i].clone();
            let w = 8.0 + 12.0 + 5.0 + tw + 6.0 + bw + 6.0;
            let tr = Rect::from_min_size(pos2(x, cy - 10.0), vec2(w, 20.0));
            if self.bed_renaming(i) {
                self.bed_rename_field(ui, tr.expand2(vec2(0.0, 1.0)));
                x += w + 6.0;
                continue;
            }
            let resp = ui.allocate_rect(tr.intersect(r), Sense::click());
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
            if on && resp.double_clicked() {
                self.bed_rename_start(i);
            }
            if resp.on_hover_text(tip).clicked() && !on {
                switch_to = Some(i);
            }
            x += w + 6.0;
        }
        let plus = Rect::from_min_size(pos2(x, cy - 11.0), vec2(30.0, 22.0));
        let resp = ui.allocate_rect(plus.intersect(r), Sense::click());
        p.rect_stroke(plus, 6, Stroke::new(1.0, if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(plus.center(), Align2::CENTER_CENTER, "+", theme::font(13.0, W::Regular), if resp.hovered() { TEXT } else { MUTED });
        if resp.on_hover_text(self.tx.t("bed.addTip")).clicked() {
            let i = self.project.add_bed();
            switch_to = Some(i);
        }
        // rechts: Bett fertig, Auswahl verschieben (bei zu langer Leiste gleich hinter „+“, alles rollt mit)
        let mv_x = if over > 0.0 { x + 30.0 + 12.0 + plate_w + 56.0 + 4.0 + del_w } else { r.max.x - 8.0 - mv_w };
        let mv = Rect::from_min_size(pos2(mv_x, cy - 11.0), vec2(mv_w, 22.0));
        let has_sel = !self.ed.sel.is_empty();
        let resp = ui.allocate_rect(mv.intersect(r), if has_sel { Sense::click() } else { Sense::hover() });
        crate::controls::select_box(ui, mv, &mv_t, 9.88, resp.hovered(), has_sel);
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
        if del_w > 0.0 {
            let del = Rect::from_min_size(pos2(mv.min.x - del_w, cy - 10.5), vec2(24.0, 21.0));
            let resp = ui.allocate_rect(del.intersect(r), Sense::click());
            let col = if resp.hovered() { theme::DANGER } else { MUTED };
            p.rect_stroke(del, 6, Stroke::new(1.0, if resp.hovered() { theme::DANGER } else { BORDER }), StrokeKind::Inside);
            self.icons.paint(&ctx, &p, "clear", Rect::from_center_size(del.center(), Vec2::splat(12.0)), col);
            if resp.on_hover_text(self.tx.t("bed.delTip")).clicked() {
                self.bed_delete();
            }
        }
        let done = Rect::from_min_size(pos2(mv.min.x - del_w - 4.0 - 56.0, cy - 10.5), vec2(56.0, 21.0));
        if let Some(t) = plate_t {
            let pr = Rect::from_min_size(pos2(done.min.x - plate_w, cy - 10.5), vec2(plate_w - 4.0, 21.0));
            let resp = ui.allocate_rect(pr.intersect(r), Sense::click());
            let hot = resp.hovered();
            p.rect_stroke(pr, 6, Stroke::new(1.0, if hot { ACCENT } else { BORDER }), StrokeKind::Inside);
            p.text(pr.center(), Align2::CENTER_CENTER, t, tf.clone(), if hot { TEXT } else { MUTED });
            if resp.on_hover_text(self.tx.t("bed.plateTip")).clicked() {
                self.bed_plate_ask();
            }
        }
        let resp = ui.allocate_rect(done.intersect(r), Sense::click());
        let on = infos.get(self.project.active).is_some_and(|b| b.done);
        if on {
            p.rect_filled(done, 6, SUCCESS.gamma_multiply(0.15));
        }
        p.rect_stroke(done, 6, Stroke::new(1.0, if on { SUCCESS } else if resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
        p.text(done.center(), Align2::CENTER_CENTER, format!("✓ {}", self.tx.t("bed.done")), theme::font(10.14, W::Regular), if on { SUCCESS } else { MUTED });
        if resp.on_hover_text(self.tx.t("bed.doneTip")).clicked() {
            self.project.toggle_done();
        }
        if let Some(target) = move_to {
            // Lage bleibt gleich; ein Rückgängig-Schritt über beide Betten (bedgrid.rs)
            self.move_sel_to(target.unwrap_or(self.project.beds.len()), None, [0.0, 0.0]);
        }
        if let Some(i) = switch_to {
            let added = i >= infos.len();
            self.bed_switch(i);
            if added {
                // neues Bett: alle Betten zeigen (fit_all in src-ui/bedst.rs)
                self.view.fit = true;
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
        // Materialansicht: Kachel und Brandfarbe der Bilder (matview.rs)
        self.mat_frame(ui.ctx());
        // Farben der Laser-Ebenen, Maschinen-Art oder Thema geändert (linelook.rs)
        self.line_frame();
        let layers = self.project.data.get("laserLayers").and_then(serde_json::Value::as_array).map_or(&[][..], Vec::as_slice);
        let images = crate::facts::of(&self.project);
        self.view.images = self.imgs.frame(ui.ctx(), images.images.iter().map(|&i| &self.project.shapes()[i]), layers, crate::picture::active_layer().as_deref());
        // Kamerabild unter der Zeichnung (camunder.rs)
        self.view.camera = self.cam_under(ui.ctx());
        // Entwurf in 3D (design3d.rs): Szene auf Stand bringen; danach Leiste/Tiefen-Griff, und solange gedreht,
        // verschoben oder die Tiefe gezogen wird, bekommt der Editor die Maus nicht (rechts drücken = drehen, nicht abbrechen)
        self.d3_frame();
        // die anderen Betten (bedgrid.rs): Linien nur bei Änderung, Ansicht beim Bettwechsel mitschieben
        self.grid_frame();
        self.view.rulers = self.rulers_on();
        let resp = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| self.view.ui(ui, pan)).inner;
        let vr = self.view.rect;
        let d3_busy = self.d3_overlay(ui, vr) || (self.d3_on() && ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down()));
        let pan = pan || d3_busy;
        if self.d3_on() && resp.secondary_clicked() && self.ed.tool.draws() {
            // Rechtsklick ohne Ziehen: Zeichnen abbrechen wie in 2D (dort beim Drücken)
            self.dt_cancel();
        }
        let mods = ui.input(|i| i.modifiers);
        let middle = ui.input(|i| i.pointer.middle_down());
        let origin = ui.input(|i| i.pointer.press_origin());
        let tol = 6.0 / self.view.scale.max(1e-6) as f64;
        self.dt_frame(ui, &resp, vr);
        let ms_tool = matches!(self.ed.tool, Tool::Select | Tool::Dim | Tool::LineDim | Tool::Constrain);
        self.guide_idle();
        if !pan && !middle && !self.guide_input(ui, &resp, vr, tol) && !self.cl_canvas(&resp, vr) && !self.seam_input(ui, &resp, vr) && !self.tab_input(ui, &resp, vr) && !self.edit_pick(ui, &resp, vr, tol) && !(ms_tool && self.ms_input(ui, &resp, vr)) && !self.con_input(ui, &resp, vr) {
            match self.ed.tool {
                Tool::Select => self.select_input(&resp, vr, mods, origin, tol),
                Tool::Line => self.line_input(ui, &resp),
                Tool::Rect | Tool::Circle | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Arc | Tool::ArcCenter | Tool::Free | Tool::Spiral | Tool::Arrow | Tool::Rect3 | Tool::Circle3 | Tool::Measure => {
                    self.dt_input(ui, &resp)
                }
                Tool::Pen | Tool::Node | Tool::Trim | Tool::Extend | Tool::Corner | Tool::Blend => self.cv_input(ui, &resp, vr),
                Tool::Dim | Tool::LineDim | Tool::Constrain => {}
                Tool::Text => {
                    // auch nach langem Druck oder wenn jemand wie in anderen Programmen einen Rahmen aufzieht (Issue 25)
                    let hit = resp.clicked() || resp.drag_stopped_by(egui::PointerButton::Primary);
                    if let (true, Some(pos)) = (hit, resp.interact_pointer_pos()) {
                        let at = self.snap(self.view.to_world(vr, pos));
                        self.text_click(at);
                    }
                }
                Tool::Pan => {}
            }
        }
        if resp.hovered() {
            let icon = if let Some(i) = self.guide_cursor().filter(|_| !pan) {
                i
            } else if pan {
                if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }
            } else if self.ed.tool.draws() || self.ed.tool.curves() || self.ed.tool.measures() {
                egui::CursorIcon::Crosshair
            } else if self.ed.tool == Tool::Text {
                egui::CursorIcon::Text
            } else {
                self.grip_cursor(vr, resp.hover_pos(), tol)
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
        self.band_overlay(&p, vr);
        self.rack_overlay(&p, vr);
        self.tools_overlay(&p, vr);
        self.tab_overlay(&p, vr);
        // wo die Maschine gerade steht (headmark.rs)
        self.curve_overlay(&p, vr);
        self.head_overlay(&p, vr);
        self.grid_labels(ui.ctx(), &p, vr);
        self.canvas_overlay(ui, vr);
        self.misfit_overlay(&p, vr);
        self.cl_overlay(&p, vr);
        self.cl_bar(ui, vr);
        self.typed_box(ui.ctx());
        self.canvas_chips(ui, vr);
    }

    fn select_input(&mut self, resp: &Response, vr: Rect, mods: Modifiers, origin: Option<Pos2>, tol: f64) {
        let world = |me: &App, p: Pos2| me.view.to_world(vr, p);
        // Griffe, Verschieben (auch aus dem Rahmen heraus) und Auswahl-Rechteck (selgrip.rs)
        self.grip_drag(resp, vr, mods, origin, tol);
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                // Klick auf einen Griff ohne Ziehen ändert nichts
                if self.grip_hit(vr, pos) {
                    return;
                }
                let a = world(self, pos);
                // Klick auf ein anderes Bett, wo keine Form des aktiven liegt: dorthin wechseln (bedgrid.rs)
                if self.grid_click(a) {
                    return;
                }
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
                    if self.warp_edit(i) || self.qr_edit(i) || self.open_engrave(&resp.ctx, i) {
                    } else if !self.text_edit(i) && !self.text_in_shape_edit(i) {
                        self.text_on_path_edit(i);
                    }
                }
            }
        }
    }

    fn line_input(&mut self, ui: &egui::Ui, resp: &Response) {
        if resp.double_clicked() || resp.secondary_clicked() {
            self.finish_line(false);
            return;
        }
        if resp.clicked() {
            // dt_frame hat den Punkt schon eingefangen (Fang, Ortho, getippte Maße)
            let w = self.dt.world;
            self.line_point(w);
            self.dt.typed = None;
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.ed.line.is_empty() {
            self.finish_line(false);
        }
    }

    /// Punkt der Linie setzen: gleicher Punkt zählt nicht, nahe am Anfang schließt sie (handle_line_click)
    pub(crate) fn line_point(&mut self, w: [f64; 2]) {
        let near = |q: &[f64; 2], px: f64| crate::gcodesim::hypot2(w[0] - q[0], w[1] - q[1]) < self.screen_dist(px);
        if self.ed.line.last().is_some_and(|q| near(q, 3.0)) {
            return;
        }
        if self.ed.line.len() >= 3 && near(&self.ed.line[0], 8.0) {
            self.finish_line(true);
            return;
        }
        self.ed.line.push(w);
    }

    /// Auswahl, Rahmen, Vorschau beim Zeichnen und die Statuszeile über der Zeichenfläche
    /// Linien der Auswahl für die Grafikkarte: nur neu, wenn sich die Formen, die Auswahl oder ihre Farbe ändern
    fn sel_lines(&mut self) {
        if self.ed.sel.is_empty() {
            return;
        }
        let col = match self.a2.mat_view {
            Some(_) => self.select_colors().0,
            // weiß; im hellen Thema dunkel wie der Text, Weiß sähe man dort nicht (lighttheme.rs färbt nur um, was egui zeichnet)
            None if self.light() => crate::lighttheme::map(TEXT),
            None => Color32::WHITE,
        };
        if self.st.sel_key.as_ref().is_some_and(|(k, c)| *c == col && self.ed.is_key(&self.project, k)) {
            return;
        }
        let mut segs = Vec::new();
        for s in self.ed.selected(&self.project) {
            project::shape_segments(s, col.to_srgba_unmultiplied(), &mut segs);
            if segs.len() > SEL_MAX_SEGS {
                segs.clear();
                break;
            }
        }
        // Rahmen eines Bildes ist grau: in der Auswahl wie alles andere
        segs.iter_mut().for_each(|g| g.rgba = col.to_srgba_unmultiplied());
        self.view.set_sel(&segs, 1.6);
        self.st.sel_segs = segs;
        self.st.sel_key = Some((self.ed.key(&self.project), col));
    }

    fn canvas_overlay(&mut self, ui: &egui::Ui, vr: Rect) {
        self.sel_lines();
        let p = ui.painter_at(vr);
        let v = &self.view;
        let scr = |w: [f32; 2]| v.to_screen(vr, w[0], w[1]);
        // Hilfslinien (guides.rs)
        self.guide_overlay(ui.ctx(), &p, vr);
        // Auswahl
        if !self.ed.sel.is_empty() {
            if self.a2.mat_view.is_some() && self.st.sel_segs.len() <= SEL_MAX_DASHED {
                // Materialansicht: Auswahl gestrichelt (wie drawMaterialShapes), Weiß sähe man auf hellem Holz kaum
                let st = Stroke::new(1.5, self.select_colors().0);
                for sg in &self.st.sel_segs {
                    p.extend(egui::Shape::dashed_line(&[scr(sg.a), scr(sg.b)], st, 5.0, 4.0));
                }
            } else {
                self.view.paint_sel(&p, vr);
            }
            if let (Some(b), true) = (self.ed.bounds(&self.project), self.d3_on()) {
                // schräg (3D): Rahmen als Viereck auf der Oberseite
                let q = [scr([b.min_x as f32, b.min_y as f32]), scr([b.max_x as f32, b.min_y as f32]), scr([b.max_x as f32, b.max_y as f32]), scr([b.min_x as f32, b.max_y as f32]), scr([b.min_x as f32, b.min_y as f32])];
                p.extend(egui::Shape::dashed_line(&q, Stroke::new(1.0, ACCENT_GLOW.lerp_to_gamma(ACCENT, 0.8)), 5.0, 4.0));
            }
            // Rahmen mit Griffen und Größe (selgrip.rs)
            self.grip_overlay(&p, vr);
        }
        self.two_overlay(&p, vr);
        self.link_overlay(&p, vr);
        self.pattern_overlay(&p, vr);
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
            Drag::Band(a, b) if self.d3_on() => {
                // schräg (3D): Auswahl-Rahmen als Viereck auf der Oberseite (Auswahl wie in 2D: Welt-Rechteck a–b)
                let q = [scr([a[0] as f32, a[1] as f32]), scr([b[0] as f32, a[1] as f32]), scr([b[0] as f32, b[1] as f32]), scr([a[0] as f32, b[1] as f32])];
                let col = if b[0] >= a[0] { ACCENT } else { SUCCESS };
                p.add(egui::Shape::convex_polygon(q.to_vec(), col.gamma_multiply(0.10), Stroke::NONE));
                p.add(egui::Shape::closed_line(q.to_vec(), Stroke::new(1.0, col)));
            }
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
                    // zum eingefangenen bzw. getippten Punkt, nicht zur Maus
                    let c = scr([self.dt.world[0] as f32, self.dt.world[1] as f32]);
                    p.extend(egui::Shape::dashed_line(&[*last, c], Stroke::new(1.0, MUTED), 4.0, 3.0));
                }
            }
            p.circle_stroke(pts[0], 4.0, Stroke::new(1.2, ACCENT));
        }
        // Statuszeile unten wie in der App (chrome.rs): Mauszeiger in mm und Hinweis zum Werkzeug
        self.ruler_overlay(ui.ctx(), &p, vr);
        let hint = if let Some(h) = self.guide_hint() {
            h
        } else if self.ed.tool == Tool::Constrain { self.con_hint() } else if crate::tabtool::on() { self.tx.t("hint.tab") } else { self.dt_hint() };
        self.status_bar(&p, vr, hint);
        if !self.st.hist_shown {
            let br = Rect::from_min_size(pos2(vr.max.x - 30.0, vr.max.y - crate::chrome::STATUS_H - 28.0), Vec2::splat(22.0));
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
            self.history_to(i);
        }
    }

    // ------------------------------------------------------------------ rechtes Feld

    fn right_panel(&mut self, ui: &mut egui::Ui, r: Rect) {
        crate::rpsect::conn_seen(self.link.connected());
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([pos2(r.min.x - 0.5, r.min.y), pos2(r.min.x - 0.5, r.max.y)], Stroke::new(1.0, BORDER));
        // .machine-switch / .job-bar: 8 Rand links und rechts
        let inner = Rect::from_min_max(pos2(r.min.x + 8.0, r.min.y), pos2(r.max.x - 8.0, r.max.y));
        // Maschinen-Umschalter (Art des aktiven Betts; wechseln stellt die dazu gemerkte Maschine ein – mwizwin.rs)
        let mode = self.project.machine_mode(self.project.active).to_string();
        let bw = (inner.width() - 16.0) / 5.0;
        for (i, m) in MODES.iter().enumerate() {
            let br = Rect::from_min_size(pos2(inner.min.x + i as f32 * (bw + 4.0), r.min.y + 6.0), vec2(bw, 36.0));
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
        // .job-bar: 7 Rand oben, Abstand 5 zwischen Zustand, Fortschritt und Knöpfen
        let y = r.min.y + 49.0;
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
        p.text(pos2(pr.max.x + 8.0, pr.center().y), Align2::LEFT_CENTER, self.job_line(), theme::mono(9.1), MUTED);
        let track = Rect::from_min_size(pos2(inner.min.x, y + 24.0), vec2(inner.width(), 5.0));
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
        for (i, (kind, icon, text, tip)) in jobs.into_iter().enumerate() {
            let w = widths[i] * k;
            let br = Rect::from_min_size(pos2(x, y + 34.0), vec2(w, 24.0));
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
                "pause" => self.link.connected() || self.sg.demo.is_some(),
                // Stopp ist nie gesperrt (stop_click in machtab.rs)
                "stop" => true,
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
                let resp = resp.on_hover_text(self.tx.t(tip));
                // Stopp schon beim Drücken (press.rs)
                if if icon == "stop" { crate::press::now(&resp) } else { resp.clicked() } {
                    match icon {
                        "stop" => self.stop_click(&ctx),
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
        // andere Maschinen, die gerade arbeiten: je eine Zeile mit eigenem Stopp (slots.rs). Keine = alles wie immer
        let y = y + self.bg_strip(ui, pos2(inner.min.x, y + 62.0), inner.width());
        // Fräsen + Laser: die zwei Schritte (laserstepui.rs). Ohne Formen für den Laser fehlt die Zeile
        let y = y + self.step_strip(ui, pos2(inner.min.x, y + 62.0), inner.width());
        // Reiter
        p.line_segment([pos2(r.min.x, y + 65.5), pos2(r.max.x, y + 65.5)], Stroke::new(1.0, BORDER));
        let ty = y + 66.0;
        let tw = r.width() / 3.0;
        p.line_segment([pos2(r.min.x, ty + 31.5), pos2(r.max.x, ty + 31.5)], Stroke::new(1.0, BORDER));
        for (i, key) in ["rp.tabObject", "rp.tabJob", "rp.tabMachine"].into_iter().enumerate() {
            let tr = Rect::from_min_size(pos2(r.min.x + i as f32 * tw, ty), vec2(tw, 31.0));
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
        // wie rpsub.rs: ein Unter-Reiter ohne Inhalt wird versteckt, bleibt nur einer, fehlt die Leiste („solo“).
        // „Stege & mehr“ gibt es bei Drehbank und Plotter nicht; ohne Auswahl bleibt er sichtbar (zeigt dann den Hinweis)
        let mode = self.project.bed_mode(self.project.active);
        let solo = tab == 0 && (mode == "lathe" || mode == "plotter");
        if solo {
            self.st.rp_sub[0] = 0;
        }
        let sr = if solo { Rect::from_min_size(pos2(inner.min.x, ty + 31.0), vec2(inner.width(), 0.0)) } else { Rect::from_min_size(pos2(inner.min.x, ty + 39.0), vec2(inner.width(), 27.0)) };
        if !solo {
            p.rect_filled(sr, 8, BG_INPUT);
        }
        let n = subs[tab].len() as f32;
        let sw = (sr.width() - 4.0) / n;
        for (i, key) in subs[tab].iter().enumerate() {
            if solo {
                break;
            }
            let br = Rect::from_min_size(pos2(sr.min.x + 2.0 + i as f32 * sw, sr.min.y + 2.0), vec2(sw, 23.0));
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
        let ch = if self.st.console_open { crate::chrome::console_height(ui.ctx().content_rect().height(), r.height(), self.st.console_h) } else { crate::chrome::CON_HEAD };
        let cr = Rect::from_min_max(pos2(r.min.x, r.max.y - ch), r.max);
        let body = Rect::from_min_max(pos2(inner.min.x, sr.max.y + 8.0), pos2(inner.max.x, cr.min.y - 4.0));
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            // Lage X/Y/Z klebt über allen vier Maschinen-Seiten (.m-dock)
            if tab == 2 {
                self.dro(ui);
            }
            let mut area = egui::ScrollArea::vertical().id_salt("rp-body").auto_shrink([false, false]);
            if let Some(y) = crate::lookscene::panel_scroll() {
                area = area.vertical_scroll_offset(y);
            }
            area.show(ui, |ui| {
                ui.set_width(body.width() - 8.0);
                crate::rpsect::begin_page();
                match (tab, self.st.rp_sub[tab]) {
                    (0, 0) => self.object_tab(ui),
            (0, 1) => self.rp_tabs_tab(ui),
                    (2, 0) => self.machine_connect_tab(ui),
                    (2, 1) => self.machine_move_tab(ui),
                    (2, 2) => {
                        self.spindle_section(ui);
                        self.machine_tool_tab(ui);
                        self.vfd_section(ui)
                    }
                    (2, 3) => self.machine_extra_tab(ui),
                    (1, 0) => self.job_tab(ui),
            (1, 1) => self.rp_job_material(ui),
            (1, 2) => self.rp_job_settings(ui),
                    _ => self.note_box(ui, &self.tx.t("nat.notYet")),
                }
            });
        });
        self.console(ui, cr, r);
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
    /// Felder 0–3 (Bezugspunkt X/Y, Breite, Höhe) mit mitlaufender Formel: zeigen den Wert, beim Anklicken die Formel (livevars.rs)
    fn size_field(&mut self, ui: &mut egui::Ui, k: usize, current: f64, vars: &crate::livevars::Vars) -> Option<Typed> {
        use crate::livevars::{self, KEYS};
        let fx = crate::facts::owner(&self.ed, &self.project).and_then(|o| livevars::of_owner(self.project.shapes(), o, crate::refpoint::at(self.dt.opts.ref_point), KEYS[k]));
        let id = egui::Id::unique(("rp-field", k));
        let mm_text = fix(current, 2);
        let shown = crate::unitfld::to_field(&mm_text);
        if !livevars::editing(ui, id) {
            self.st.fields[k] = shown.clone();
        }
        let resp = livevars::field(ui, id, &mut self.st.fields[k], fx.as_deref(), vars, &self.tx, |b| crate::theme::line(b).desired_width(50.0).min_size(vec2(0.0, crate::rpsect::FIELD_H)).font(theme::mono(10.14)).align(egui::Align2::CENTER_CENTER).margin(vec2(6.0, 4.0)));
        if !resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Escape)) {
            return None;
        }
        let text = self.st.fields[k].trim().to_string();
        // nichts geändert: Maß (und Formel) bleiben genau so stehen
        if text.is_empty() || text == shown || Some(text.as_str()) == fx.as_deref() {
            return None;
        }
        if vars.is_formula(&text) {
            return Some(Typed::Formula(text));
        }
        parse_num(&crate::unitfld::from_field(&text, &mm_text)).map(Typed::Number)
    }

    /// Meldung, wenn eine Formel nicht an das Feld ging; Some(Wert) = nur einmal ausgerechnet
    pub(crate) fn formula_refused(&mut self, no: &crate::livevars::No) -> Option<f64> {
        use crate::livevars::No;
        let (m, v) = match no {
            No::Calc(e) => (e.text(&self.tx), None),
            No::Once(v) => (self.tx.t("nat.var.once"), Some(*v)),
            No::Cannot => (self.tx.t("nat.var.cannot"), None),
        };
        self.log(m);
        v
    }

    fn num_field(&mut self, ui: &mut egui::Ui, k: usize, current: Option<f64>, digits: usize, width: f32, warn: bool) -> Option<f64> {
        let id = egui::Id::unique(("rp-field", k));
        let focused = crate::calcnum::typing(ui, id);
        // Lage und Größe (Felder 0–3) sind Längen: bei Zoll in Zoll (unitfld.rs), gerechnet wird weiter in mm
        let len = k < 4 && crate::unitfld::inch();
        let mm_text = current.map_or(String::new(), |v| fix(v, digits));
        if !focused {
            self.st.fields[k] = if len { crate::unitfld::to_field(&mm_text) } else { mm_text.clone() };
        }
        let mut te = crate::theme::line(&mut self.st.fields[k]).id(id).desired_width(width).min_size(vec2(0.0, crate::rpsect::FIELD_H)).font(theme::mono(10.14)).align(egui::Align2::CENTER_CENTER).margin(vec2(6.0, 4.0));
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
        let at = crate::refpoint::at(self.dt.opts.ref_point);
        let (cx, cy, w, h) = (edit::along(b.min_x, b.max_x, at[0]) / k, edit::along(b.min_y, b.max_y, at[1]) / k, (b.max_x - b.min_x) / k, (b.max_y - b.min_y) / k);
        let mut apply: Vec<(usize, Typed)> = Vec::new();
        let vars = crate::livevars::Vars::of(&self.project);
        let t = self.tx.t("rp.properties");
        crate::rpsect::show(ui, "rp.properties", &t, true, |ui| {
            self.ref_row(ui);
            // .rp-dims: zwei Spalten, Name links vom 62 breiten Feld
            let half = (ui.available_width() - 10.0) / 2.0;
            for row in [[(0, crate::refpoint::label_x(at), cx), (1, crate::refpoint::label_y(at), cy)], [(2, "rp.width", w), (3, "rp.height", h)]] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (i, key, v) in row {
                        ui.allocate_ui_with_layout(vec2(half, crate::rpsect::FIELD_H), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(half);
                            let label = crate::unitfld::label(&self.tx.t(key));
                            if let Some(n) = crate::rpsect::plain_row(ui, &label, "", |ui| self.size_field(ui, i, v, &vars)) {
                                apply.push((i, n));
                            }
                        });
                    }
                });
            }
            let t = self.tx.t("rp.lockRatio");
            crate::rpsect::check_icon(ui, &mut self.icons, "lock", &t, &mut self.st.lock_ratio, true);
            let (t, tip) = (self.tx.t("rp.rotate"), self.tx.t("rp.rotateTip"));
            if let Some(n) = crate::rpsect::plain_row(ui, &t, &tip, |ui| self.num_field(ui, 4, Some(0.0), 2, 60.0, false)) {
                apply.push((4, Typed::Number(n)));
            }
        });
        for (i, v) in apply {
            let v = match v {
                Typed::Number(v) => v,
                Typed::Formula(text) => match self.ed.bind(&mut self.project, at, crate::livevars::KEYS[i], &text, self.st.lock_ratio) {
                    Ok(()) => {
                        self.refresh(false);
                        continue;
                    }
                    Err(no) => match self.formula_refused(&no) {
                        Some(v) => v,
                        None => continue,
                    },
                },
            };
            // die andere Seite hat eine eigene Formel: sie gilt, das Seitenverhältnis nicht
            let other = |k: &str| crate::livevars::of_sel(self.project.shapes(), &self.ed.sel, at, k).is_some();
            let lock = self.st.lock_ratio && !(i == 2 && other("h")) && !(i == 3 && other("w"));
            match i {
                0 => self.ed.set_pos(&mut self.project, at, Some(v), None),
                1 => self.ed.set_pos(&mut self.project, at, None, Some(v)),
                2 => self.ed.set_size(&mut self.project, at, Some(v), None, lock),
                3 => self.ed.set_size(&mut self.project, at, None, Some(v), lock),
                _ => self.ed.rotate_by(&mut self.project, at, v),
            }
            self.refresh(false);
        }
        // Werte eines Musters (patterns.rs)
        self.pattern_panel(ui);
        if self.ed.sel.is_empty() {
            return;
        }
        // Fräs-Bett: macht das der Laser in Schritt 2? (laserstepui.rs)
        let by_laser = self.step_check(ui);
        // ein Bild: Einstellungen der Bildgravur (imgwin.rs)
        if self.image_selected() {
            self.image_section(ui);
            return;
        }
        if by_laser && !self.project.laser_step() {
            crate::rpjob::hint(ui, &self.tx.t("lst.setThere"));
            return;
        }
        // Werkzeug, Bahn-Korrektur und Fräs-Werte bzw. Plasma-Knöpfe (rpanel.rs)
        self.rp_object_cam(ui);
    }

    // ------------------------------------------------------------------ Tastatur

    fn keys(&mut self, ctx: &egui::Context) {
        // Textfeld hat den Fokus, eine Ausklapp-Liste ist offen (die schließt selbst mit Escape) oder das Text-Fenster
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) || self.text.is_open() || self.dt.typed.is_some() || self.pick.is_open() || self.safe_asking() {
            return;
        }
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
            // Strg/⌘ mit genau den Zusatztasten (basecmd.rs)
            todo.extend(crate::basecmd::shortcuts(i));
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
                if !i.modifiers.alt && i.consume_key(Modifiers::NONE, k) {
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
            if matches!(t, "undo" | "redo") && (self.cut_step(t == "undo") || self.mix_step(t == "undo")) {
                continue;
            }
            if (t == "delete" || t == "enter") && (self.cv_key(t) || self.con_key(t) || self.ms_key(t)) {
                continue;
            }
            if let Some(name) = t.strip_prefix("tool:") {
                if let Some(tool) = Tool::from_name(name) {
                    self.set_tool(tool);
                }
            } else if t == "enter" {
                // Enter beim Linienzeichnen: das macht line_input selbst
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

    /// The page tabs never run under the buttons on the right, at any width and in any language; the open page keeps its
    /// name, and with enough room nothing is left out
    #[test]
    fn the_header_always_fits() {
        // text widths from short to long, with and without Stop and the note about a new version
        for names in [[40.0, 55.0, 50.0, 50.0], [75.0, 80.0, 90.0, 95.0]] {
            for extra in [0.0, 78.0, 150.0] {
                for on in 0..4 {
                    let mut was = 0;
                    for width in 980..2200 {
                        let h = Hdr::fit(width as f32, &names, on, extra);
                        let shown = [h.lang > HDR_LANG.1, h.brand, h.icons, h.names].iter().filter(|b| **b).count();
                        if h.names || extra < 100.0 {
                            assert!(h.tabs_end(&names, on) <= width as f32 - h.right() - extra, "{width} {names:?} {extra}: {h:?}");
                        }
                        assert!(shown >= was || !h.icons, "{width}: more room must not show less");
                        was = shown;
                    }
                    assert_eq!(was, 4);
                }
            }
        }
    }

    #[test]
    fn flyout_labels_like_the_app() {
        assert_eq!(split_tip("Linie / Polylinie (L)"), ("Linie / Polylinie".to_string(), Some("L".to_string())));
        assert_eq!(split_tip("Rechteck (R) – Shift = Quadrat"), ("Rechteck".to_string(), Some("R".to_string())));
        assert_eq!(split_tip("Zahnrad-Generator: Stirnräder (GT2, HTD)").0, "Zahnrad-Generator");
        assert_eq!(split_tip("Projekt öffnen (Strg+O)").1.as_deref(), Some("Strg+O"));
        assert_eq!(split_tip("Horizontal spiegeln"), ("Horizontal spiegeln".to_string(), None));
        // lange Klammer ist keine Taste
        assert_eq!(split_tip("Alles (für sehr viele Formen gleichzeitig)").1, None);
        // chinesische Hinweise: nur den Namen zeigen, Erklärungen und Kürzel aus Klammern sauber trennen
        assert_eq!(split_tip("导入：SVG、DXF、PDF（Ctrl+I）"), ("导入".to_string(), Some("Ctrl+I".to_string())));
        assert_eq!(split_tip("创建偏移（轮廓距离）"), ("创建偏移".to_string(), None));
        assert_eq!(split_tip("命令行（Enter）"), ("命令行".to_string(), Some("Enter".to_string())));
        assert_eq!(split_tip("删除所有内容（清空工作区）"), ("删除所有内容".to_string(), None));
        assert_eq!(split_tip("Dogbones：在拐角处添加圆形去除").0, "Dogbones");
        assert_eq!(split_tip("新建项目 (Ctrl+N) – 创建空项目"), ("新建项目".to_string(), Some("Ctrl+N".to_string())));
    }

    #[test]
    fn numbers_with_comma_or_point() {
        assert_eq!(parse_num(" 12,5 "), Some(12.5));
        assert_eq!(parse_num("-2.0"), Some(-2.0));
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num("inf"), None);
    }

    /// „Zuletzt benutzte Projekte“ stand grau im Datei-Menü, obwohl es fertig war
    #[test]
    fn no_menu_entry_is_greyed_out_as_missing() {
        let gens = crate::gens::GenWin::new(|_| None);
        let mut names: Vec<&str> = crate::chrome::FILE_MENU.iter().map(|(n, _)| *n).collect();
        names.extend(crate::chrome::SELECT_MENU);
        names.extend(crate::chrome::EDIT_MENUS.iter().flat_map(|(_, _, l)| l.iter().copied()));
        names.extend(EDIT.iter().flat_map(|(_, _, l)| l.iter().copied()));
        names.extend(crate::picker::entries().map(|e| e.2 .0));
        let grey: Vec<&str> = names.iter().copied().filter(|n| !command_works(&gens, n)).collect();
        assert!(names.len() > 60 && grey.is_empty(), "greyed out: {grey:?}");
    }

    #[test]
    fn every_toolbar_text_exists_in_every_language() {
        let mut keys: Vec<String> = Vec::new();
        for (grp, _, items) in EDIT {
            keys.push(format!("fly.grp.{grp}"));
            keys.extend(items.iter().map(|n| format!("tip.cmd.{n}")));
        }
        for n in ["line", "rect", "circle", "ellipse", "polygon", "star", "slot", "ring", "arc", "arcCenter", "free", "spiral", "arrow", "rect3", "circle3", "pen", "node", "trim", "extend", "corner", "blend", "measure", "dim", "lineDim", "constrain", "select", "pan", "text"] {
            keys.push(format!("tip.tool.{n}"));
        }
        for n in ["newProject", "importFile", "reimport", "openProject", "insertProject", "recentProjects", "saveProject", "exportVector", "selectOpen", "selectSameLayer", "selectSameSize", "boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore", "imageMask", "imageSplit", "toImage", "rotateLeft", "rotateRight", "mirrorH", "mirrorV", "shear", "scaleRef", "stretch", "alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "distributeH", "distributeV", "undo", "redo", "copy", "paste", "duplicateDialog", "delete", "selectAll", "group", "ungroup", "zoomFit", "cmdLine", "extrude"] {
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
            "fly.measure", "fly.generators", "fly.extras", "nav.l.select", "nav.l.pan", "nav.l.shapes", "nav.l.text", "nav.l.curves", "nav.l.measure", "nav.l.generators",
            "nav.l.extras", "nav.l.gcode", "nav.l.gcodeSave", "nav.l.simulate", "nav.l.cost", "fly.file", "fly.fileLabel", "fly.selectSim", "fly.combine", "fly.edit", "fly.image", "fly.transform", "fly.align", "tip.cmdSearch",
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
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }
}
