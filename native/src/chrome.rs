//! RAHMEN DES HAUPTFENSTERS WIE IN DER APP (src/styles.css, src-wasm/panels.rs, src-wasm/rightpanel.rs, src-ui/resizew.rs,
//! src-ui/rpwire.rs, src-ui/ovdraw.rs): Befehlsleiste als umbrechende Gruppen (.editor-toolbar, flex-wrap), Breite des
//! rechten Felds und Höhe der Konsole (gemerkt wie in der App: cnc_craft_panel_w_cam, cnc_craft_console_h,
//! cnc_craft_console_collapsed – gelesen aus der App, geschrieben nur in die Datei des Probestücks), Konsole mit
//! Eingabezeile, Statuszeile unter der Zeichenfläche und Fenstertitel. Nur Aussehen und Anzeige; die Eingabezeile der
//! Konsole schickt eine Zeile wie die App (nur verbunden, nie während eines Jobs – mach.rs prüft das).
use crate::edit::Tool;
use crate::natstore::Store;
use crate::settings::Settings;
use crate::shell::{ICO_RULER, fly_frame, text_w, EDIT, ICO_SHOW_TOOLS, ICO_SNAP_GRID, ICO_SNAP_OBJ};
use crate::theme::{self, Btn, Look, Slot, W};
use crate::theme::{ACCENT, BG_INPUT, BG_PANEL, BORDER, DIM, MUTED, TEXT};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Pos2, Rect, RectAlign, Response, Sense, Stroke, StrokeKind, UiBuilder, Vec2};

pub const PANEL_W_KEY: &str = "cnc_craft_panel_w_cam";
pub const CON_H_KEY: &str = "cnc_craft_console_h";
pub const CON_COLLAPSED_KEY: &str = "cnc_craft_console_collapsed";
/// resizew.rs: schmaler wird es unübersichtlich; so viel bleibt mindestens für die Zeichenfläche
const MIN_W: f32 = 320.0;
const MIN_CANVAS: f32 = 360.0;
/// Kopfzeile + ein paar Zeilen + Eingabe; so viel bleibt oben im Feld mindestens
const CON_MIN: f32 = 90.0;
const PANEL_KEEP: f32 = 180.0;
/// linke Werkzeugleiste (grid-template-columns: 52px …)
pub const STRIP_W: f32 = 52.0;
/// Kopfzeile der Konsole (.rp-console-head: 6px Rand, 0.72rem)
pub const CON_HEAD: f32 = 28.0;
/// Statuszeile unten in der Zeichenfläche (draw_status_bar in ovdraw.rs)
pub const STATUS_H: f32 = 22.0;
/// Befehlsleiste: .editor-toolbar padding 5px 8px, gap 4px 7px, Knöpfe 30 hoch
const TB_PAD_X: f32 = 8.0;
const TB_PAD_Y: f32 = 5.0;
const TB_ROW: f32 = 30.0;
const TB_ROW_GAP: f32 = 4.0;
const TB_COL_GAP: f32 = 7.0;
/// .tb-group + .tb-group: Strich links (1) und 7 Abstand
const TB_SEP: f32 = 8.0;

/// Breite des rechten Felds wie styles.css (`clamp(320px, 27vw, 430px)`) bzw. die gezogene Breite in den Grenzen von
/// resizew.rs (mindestens 320, die Zeichenfläche behält 360)
pub fn panel_width(win_w: f32, saved: f32) -> f32 {
    if saved > 0.0 {
        let max = MIN_W.max(win_w - STRIP_W - MIN_CANVAS);
        saved.max(MIN_W).min(max)
    } else {
        (win_w * 0.27).clamp(320.0, 430.0)
    }
}

/// Höhe der offenen Konsole: `.rp-console { height: clamp(120px, 22vh, 240px) }` bzw. die gezogene Höhe in den Grenzen
pub fn console_height(win_h: f32, panel_h: f32, saved: f32) -> f32 {
    if saved > 0.0 {
        saved.max(CON_MIN).min(CON_MIN.max(panel_h - PANEL_KEEP))
    } else {
        (win_h * 0.22).clamp(120.0, 240.0)
    }
}

/// Gruppen der Befehlsleiste nebeneinander, umbrechen wie flex-wrap: Ecke links oben je Gruppe (mit Strich davor ab der
/// zweiten) und die Zahl der Zeilen
pub fn flow(x0: f32, x1: f32, y0: f32, widths: &[f32]) -> (Vec<Pos2>, usize) {
    let (mut x, mut y, mut rows) = (x0 + TB_PAD_X, y0 + TB_PAD_Y, 1);
    let mut out = Vec::with_capacity(widths.len());
    for (i, w) in widths.iter().enumerate() {
        let total = w + if i > 0 { TB_SEP } else { 0.0 };
        if i > 0 {
            if x + TB_COL_GAP + total > x1 - TB_PAD_X {
                x = x0 + TB_PAD_X;
                y += TB_ROW + TB_ROW_GAP;
                rows += 1;
            } else {
                x += TB_COL_GAP;
            }
        }
        out.push(pos2(x, y));
        x += total;
    }
    (out, rows)
}

/// Höhe der Befehlsleiste bei so vielen Zeilen (mit Strich unten)
pub fn bar_height(rows: usize) -> f32 {
    TB_PAD_Y * 2.0 + rows as f32 * TB_ROW + (rows.max(1) - 1) as f32 * TB_ROW_GAP + 1.0
}

/// Zahl wie `String(n)` in JavaScript (Rasterfeld)
fn js_num(v: f64) -> String {
    crate::jsmath::js_num(v)
}

/// Menü „Datei“: Befehl und Zeichen
pub(crate) const FILE_MENU: [(&str, &str); 9] =
    [("newProject", "file"), ("importFile", "import"), ("reimport", "reimport"), ("openProject", "open"), ("insertProject", "import"), ("recentProjects", "recent"), ("saveProject", "save"), ("saveProjectAs", "save"), ("exportVector", "export")];
/// Menü „Ähnliches auswählen“
pub(crate) const SELECT_MENU: [&str; 3] = ["selectOpen", "selectSameLayer", "selectSameSize"];
/// Menüs Verbinden, Bild, Umformen, Ausrichten: Zeichen, Hinweis, Befehle
pub(crate) const EDIT_MENUS: [(&str, &str, &[&str]); 4] = [
    ("boolUnion", "fly.combine", &["boolUnion", "boolSubtract", "boolIntersect", "splitByLine", "weldScore"]),
    ("imageMask", "fly.image", &["imageMask", "imageSplit", "toImage"]),
    ("rotateLeft", "fly.transform", &["rotateLeft", "rotateRight", "mirrorH", "mirrorV", "shear", "scaleRef", "stretch"]),
    ("alignCenterH", "fly.align", &["alignLeft", "alignCenterH", "alignRight", "alignTop", "alignCenterV", "alignBottom", "distributeH", "distributeV"]),
];

/// Grundtitel der App (tauri.conf.json → app.windows[0].title)
pub fn base_title() -> String {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../../src-tauri/tauri.conf.json")).unwrap_or_default();
    conf.pointer("/app/windows/0/title").and_then(|v| v.as_str()).unwrap_or("CNC Craft").to_string()
}

/// Kästchen wie in der App (macOS, dunkel): an = Haken auf dunklem Feld, aus = Rahmen
pub(crate) fn checkbox(p: &egui::Painter, b: Rect, on: bool, hover: bool, a: f32) {
    if on {
        p.rect_filled(b, 3.5, Color32::from_white_alpha(10));
        let s = Stroke::new(1.7, TEXT.gamma_multiply(a));
        p.line_segment([b.min + vec2(3.2, 6.8), b.min + vec2(5.6, 9.3)], s);
        p.line_segment([b.min + vec2(5.6, 9.3), b.min + vec2(10.0, 3.8)], s);
    } else {
        p.rect_filled(b, 3.5, Color32::from_rgb(0x26, 0x26, 0x2c));
        p.rect_stroke(b, 3.5, Stroke::new(1.3, (if hover { TEXT } else { Color32::from_rgb(0x80, 0x80, 0x8a) }).gamma_multiply(a)), StrokeKind::Inside);
    }
}

/// Doppelpfeil einer Auswahlliste (macOS „⌃⌄“)
pub fn select_arrows(p: &egui::Painter, c: Pos2, col: Color32) {
    let s = Stroke::new(1.1, col);
    p.line_segment([c + vec2(-2.5, -1.5), c + vec2(0.0, -4.0)], s);
    p.line_segment([c + vec2(0.0, -4.0), c + vec2(2.5, -1.5)], s);
    p.line_segment([c + vec2(-2.5, 1.5), c + vec2(0.0, 4.0)], s);
    p.line_segment([c + vec2(0.0, 4.0), c + vec2(2.5, 1.5)], s);
}

/// Auswahlliste der App gemalt (select: bg-input, Rand, Schrift mono) – Rückgabe: Rechteck
pub fn select_box(ui: &egui::Ui, r: Rect, text: &str, size: f32, hover: bool, enabled: bool) {
    let p = ui.painter();
    p.rect_filled(r, 5, BG_INPUT);
    p.rect_stroke(r, 5, Stroke::new(1.0, if hover && enabled { ACCENT } else { BORDER }), StrokeKind::Inside);
    let col = if enabled { TEXT } else { MUTED.gamma_multiply(0.7) };
    let g = p.layout_no_wrap(text.to_string(), theme::mono(size), col);
    let room = Rect::from_min_max(pos2(r.min.x + 6.0, r.min.y), pos2(r.max.x - 16.0, r.max.y));
    p.with_clip_rect(room).galley(pos2(room.min.x, r.center().y - g.size().y / 2.0), g, col);
    select_arrows(p, pos2(r.max.x - 9.0, r.center().y), MUTED);
}

/// Datum wie `toLocaleString(lang, {dateStyle: "medium", timeStyle: "short"})` (Startseite der App, starth.rs)
pub fn medium_date(lang: &str, y: i64, m: u32, d: u32, hh: u32, mm: u32) -> String {
    const MON: [(&str, [&str; 12]); 6] = [
        ("en", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]),
        ("fr", ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."]),
        ("es", ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"]),
        ("it", ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"]),
        ("nl", ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"]),
        ("pl", ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"]),
    ];
    let mi = (m.clamp(1, 12) - 1) as usize;
    match lang {
        "de" => format!("{d:02}.{m:02}.{y}, {hh:02}:{mm:02}"),
        "en" => {
            let (h12, ap) = (if hh % 12 == 0 { 12 } else { hh % 12 }, if hh < 12 { "AM" } else { "PM" });
            format!("{} {d}, {y}, {h12}:{mm:02}\u{202f}{ap}", MON[0].1[mi])
        }
        l => match MON.iter().find(|(k, _)| *k == l) {
            Some((_, names)) => format!("{d} {} {y}, {hh:02}:{mm:02}", names[mi]),
            None => format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}"),
        },
    }
}

/// Abstand der Ortszeit zu UTC in Sekunden (die App zeigt Ortszeit)
pub fn local_offset(secs: i64) -> i64 {
    #[cfg(unix)]
    {
        extern "C" {
            fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
        }
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            mday: i32,
            mon: i32,
            year: i32,
            wday: i32,
            yday: i32,
            isdst: i32,
            gmtoff: std::os::raw::c_long,
            zone: *const std::os::raw::c_char,
        }
        let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
        // SAFETY: localtime_r schreibt nur in `tm`, `secs` lebt für die Dauer des Aufrufs
        let ok = unsafe { !localtime_r(&secs, &mut tm).is_null() };
        if ok {
            return tm.gmtoff as i64;
        }
        0
    }
    #[cfg(not(unix))]
    {
        let _ = secs;
        0
    }
}

impl App {
    /// gemerkte Maße und Konsole wie in der App (beim Start)
    pub(crate) fn chrome_load(&mut self) {
        let s = Settings::load();
        let num = |k: &str| s.get(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
        self.st.panel_w = num(PANEL_W_KEY);
        self.st.console_h = num(CON_H_KEY);
        // wie rpwire.rs: zugeklappt, außer es steht "0" da
        self.st.console_open = s.get(CON_COLLAPSED_KEY).as_deref() == Some("0");
    }

    fn chrome_store(&mut self, key: &str, v: String) {
        let mut st = Store::load();
        st.set(key, v);
        if let Err(e) = st.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
    }

    /// Fenstertitel nachführen (nur wenn er sich ändert)
    pub(crate) fn chrome_title(&mut self, ctx: &egui::Context) {
        let t = self.safe_title();
        if t != self.st.title_now {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.st.title_now = t;
        }
    }

    /// Griff am linken Rand des rechten Felds: ziehen = Breite, Doppelklick = Standardbreite (resizew.rs)
    pub(crate) fn panel_grip(&mut self, ui: &mut egui::Ui, right: Rect, full: Rect) {
        let g = Rect::from_min_max(pos2(right.min.x - 3.0, right.min.y), pos2(right.min.x + 4.0, right.max.y));
        let resp = ui.interact(g, egui::Id::unique("rp-width-grip"), Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            ui.painter().line_segment([pos2(right.min.x - 0.5, right.min.y), pos2(right.min.x - 0.5, right.max.y)], Stroke::new(3.0, ACCENT));
        }
        let resp = resp.on_hover_text(self.tx.t("panel.resizeTip"));
        if resp.double_clicked() {
            self.st.panel_w = 0.0;
            self.chrome_store(PANEL_W_KEY, "0".into());
        } else if resp.dragged() {
            let cur = right.width();
            self.st.panel_w = panel_width(full.width(), cur - resp.drag_delta().x);
        } else if resp.drag_stopped() {
            let w = right.width().round();
            self.chrome_store(PANEL_W_KEY, js_num(w as f64));
        }
    }

    // ------------------------------------------------------------------ Befehlsleiste

    /// Leiste über der Zeichenfläche wie .editor-toolbar: Gruppen umbrechen, wenn der Platz nicht reicht
    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([pos2(r.min.x, r.max.y - 0.5), pos2(r.max.x, r.max.y - 0.5)], Stroke::new(1.0, BORDER));
        let clip = ui.clip_rect();
        ui.set_clip_rect(r.intersect(clip));
        let ctx = ui.ctx().clone();
        // Breiten der Gruppen (Knöpfe 28, Abstand 2; „Datei“: 6 + Symbol 16 + 5 + Text + 12)
        let ff = theme::font(10.14, W::Semi);
        let file_w = 6.0 + 16.0 + 5.0 + text_w(ui, &self.tx.t("fly.fileLabel"), ff.clone()) + 12.0;
        let btns = |n: f32| n * 28.0 + (n - 1.0) * 2.0;
        let sel_w = self.mat_select_w(ui, theme::mono(9.62));
        let ortho_w = text_w(ui, "90°", theme::font(9.1, W::Regular));
        // .tb-options: Gruppe mit Abstand 6; .tb-opt: Abstand 3
        let opts_w = (16.0 + 3.0 + sel_w) + 6.0 + (13.0 + 3.0 + 16.0) + 6.0 + (13.0 + 3.0 + 16.0) + 6.0 + (13.0 + 3.0 + ortho_w) + 6.0 + (13.0 + 3.0 + 16.0) + 6.0 + (13.0 + 3.0 + 16.0 + 3.0 + 44.0);
        let widths = [file_w + 2.0 + btns(2.0), btns(2.0), btns(6.0), btns(2.0), btns(5.0), btns(4.0), opts_w];
        let (at, rows) = flow(r.min.x, r.max.x, r.min.y, &widths);
        self.st.bar_rows = rows;
        // Striche vor den Gruppen
        for a in at.iter().skip(1) {
            p.line_segment([pos2(a.x + 0.5, a.y), pos2(a.x + 0.5, a.y + TB_ROW)], Stroke::new(1.0, BORDER));
        }
        let start = |i: usize| -> Pos2 { at[i] + vec2(if i > 0 { TB_SEP } else { 0.0 }, 0.0) };
        let btn = |me: &mut App, ui: &mut egui::Ui, x: &mut f32, y: f32, icon: &str, tip: &str, enabled: bool, on: bool| -> Response {
            let rect = Rect::from_min_size(pos2(*x, y), vec2(28.0, 30.0));
            *x += 30.0;
            let resp = theme::icon_button(ui, &mut me.icons, Look::Cmd, Slot::At(rect), icon, 16.0, on, enabled, None);
            if enabled {
                resp.on_hover_text(me.tx.t(tip))
            } else {
                resp.on_hover_text(me.not_yet(tip))
            }
        };
        // 1: Datei, Suche, Befehlszeile
        let s = start(0);
        let fr = Rect::from_min_size(s, vec2(file_w, 30.0));
        let resp = ui.allocate_rect(fr, Sense::click());
        if resp.hovered() {
            p.rect_filled(fr, 5, theme::BG_PANEL2);
            p.rect_stroke(fr, 5, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        }
        self.icons.paint(&ctx, &p, "open", Rect::from_min_size(pos2(fr.min.x + 6.0, fr.center().y - 8.0), Vec2::splat(16.0)), TEXT);
        p.text(pos2(fr.min.x + 27.0, fr.center().y), Align2::LEFT_CENTER, self.tx.t("fly.fileLabel"), ff, TEXT);
        theme::fly_tri(ui, fr);
        let resp = resp.on_hover_text(self.tx.t("fly.file"));
        let mut clear = false;
        egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (name, icon) in FILE_MENU {
                let key = if name == "saveProjectAs" { "nat.saveAs".to_string() } else { format!("tip.cmd.{name}") };
                if self.fly_item(ui, icon, &key, ACCENT, self.works(name), 250.0).clicked() {
                    self.command(name);
                }
            }
            // .fly-sep, dann „Alles löschen“ (rot)
            let (sr, _) = ui.allocate_exact_size(vec2(250.0, 3.0), Sense::hover());
            ui.painter().line_segment([pos2(sr.min.x + 2.0, sr.center().y), pos2(sr.max.x - 2.0, sr.center().y)], Stroke::new(1.0, BORDER));
            if self.fly_item_col(ui, "clear", "tip.clearAll", theme::DANGER, true, 250.0, true).clicked() {
                clear = true;
            }
        });
        if clear && !self.project.shapes().is_empty() {
            self.st.confirm_clear = true;
        }
        let mut x = fr.max.x + 2.0;
        let y = s.y;
        if btn(self, ui, &mut x, y, "search", "tip.cmdSearch", true, self.a2.search.open).clicked() {
            self.command("cmdSearch");
        }
        if btn(self, ui, &mut x, y, "console", "tip.cmd.cmdLine", true, self.a2.cl.open).clicked() {
            self.command("cmdLine");
        }
        // 2: Rückgängig, Wiederholen
        let (can_undo, can_redo, has_sel) = (self.ed.can_undo(), self.ed.can_redo(), !self.ed.sel.is_empty());
        let s = start(1);
        let (mut x, y) = (s.x, s.y);
        if btn(self, ui, &mut x, y, "undo", "tip.cmd.undo", can_undo, false).clicked() {
            self.command("undo");
        }
        if btn(self, ui, &mut x, y, "redo", "tip.cmd.redo", can_redo, false).clicked() {
            self.command("redo");
        }
        // 3: Kopieren … Ähnliches auswählen
        let s = start(2);
        let (mut x, y) = (s.x, s.y);
        for (icon, tip, cmd, ok) in [
            ("copy", "tip.cmd.copy", "copy", has_sel),
            ("paste", "tip.cmd.paste", "paste", true),
            ("duplicate", "tip.cmd.duplicateDialog", "duplicateDialog", has_sel),
            ("xmark", "tip.cmd.delete", "delete", has_sel),
            ("selectAll", "tip.cmd.selectAll", "selectAll", true),
        ] {
            if btn(self, ui, &mut x, y, icon, tip, ok, false).clicked() {
                self.command(cmd);
            }
        }
        let resp = btn(self, ui, &mut x, y, "selectSim", "fly.selectSim", true, false);
        theme::fly_tri(ui, resp.rect);
        egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| {
            for name in SELECT_MENU {
                if self.fly_item(ui, name, &format!("tip.cmd.{name}"), ACCENT, self.works(name), 250.0).clicked() {
                    self.command(name);
                }
            }
        });
        // 4: Gruppieren
        let s = start(3);
        let (mut x, y) = (s.x, s.y);
        if btn(self, ui, &mut x, y, "group", "tip.cmd.group", self.ed.sel.len() > 1, false).clicked() {
            self.command("group");
        }
        if btn(self, ui, &mut x, y, "ungroup", "tip.cmd.ungroup", has_sel, false).clicked() {
            self.command("ungroup");
        }
        // 5: Verbinden, Bearbeiten, Bild, Umformen, Ausrichten
        let s = start(4);
        let (mut x, y) = (s.x, s.y);
        for (i, (icon, fly, items)) in EDIT_MENUS.into_iter().enumerate() {
            if i == 1 {
                let resp = btn(self, ui, &mut x, y, "offset", "fly.edit", true, false);
                theme::fly_tri(ui, resp.rect);
                crate::lookscene::menu(ui.ctx(), &resp);
                egui::Popup::menu(&resp).align(RectAlign::BOTTOM_START).gap(4.0).frame(fly_frame()).show(|ui| self.board(ui, EDIT));
            }
            let resp = btn(self, ui, &mut x, y, icon, fly, true, false);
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
        // 6: Einpassen, 3D, Ausformen, frei hinlegen
        let s = start(5);
        let (mut x, y) = (s.x, s.y);
        if btn(self, ui, &mut x, y, "zoomFit", "tip.cmd.zoomFit", true, false).clicked() {
            self.command("zoomFit");
        }
        // „3D“: Entwurf in 3D (design3d.rs) – Knopf wie die Nachbarn, an = hervorgehoben (.active)
        let r3 = Rect::from_min_size(pos2(x, y), vec2(28.0, 30.0));
        x += 30.0;
        let on3 = self.d3_on();
        let resp = ui.allocate_rect(r3, Sense::click());
        let fill = if on3 { theme::ACCENT_GLOW } else if resp.hovered() { theme::BG_PANEL2 } else { Color32::TRANSPARENT };
        let rr = if resp.is_pointer_button_down_on() { r3.shrink(r3.width() * 0.025) } else { r3 };
        p.rect_filled(rr, 5, fill);
        if on3 || resp.hovered() {
            p.rect_stroke(rr, 5, Stroke::new(1.0, if on3 { ACCENT } else { BORDER }), StrokeKind::Inside);
        }
        p.text(rr.center(), Align2::CENTER_CENTER, "3D", theme::font(10.4, W::Bold), TEXT);
        if resp.on_hover_text(self.tx.t("d3.tip")).clicked() {
            self.d3_toggle();
        }
        if btn(self, ui, &mut x, y, "extrude3d", "tip.cmd.extrude", has_sel, false).clicked() {
            self.command("extrude");
        }
        if btn(self, ui, &mut x, y, "placeFree", "stock.placeTip", has_sel, false).clicked() {
            self.command("placeFree");
        }
        // 7: Ansicht und Fang (.tb-options)
        let s = start(6);
        let cy = s.y + TB_ROW / 2.0;
        let mut x = s.x;
        let wr = Rect::from_min_size(pos2(x, cy - 8.0), Vec2::splat(16.0));
        self.icons.paint(&ctx, &p, "wood", wr, DIM);
        x += 19.0;
        let mr = Rect::from_min_size(pos2(x, cy - 11.0), vec2(sel_w, 22.0));
        self.mat_select(ui, wr, mr, 9.62);
        x = mr.max.x + 6.0;
        let check = |me: &mut App, ui: &mut egui::Ui, x: &mut f32, on: bool, what: Result<(&'static str, &'static str), &str>, tip: &str| -> bool {
            let w = match what {
                Ok(_) => 13.0 + 3.0 + 16.0,
                Err(t) => 13.0 + 3.0 + text_w(ui, t, theme::font(9.1, W::Regular)),
            };
            let rect = Rect::from_min_size(pos2(*x, cy - 12.0), vec2(w, 24.0));
            *x += w + 6.0;
            let resp = ui.allocate_rect(rect, Sense::click());
            let p = ui.painter();
            let b = Rect::from_min_size(pos2(rect.min.x, cy - 6.5), Vec2::splat(13.0));
            checkbox(p, b, on, resp.hovered(), 1.0);
            match what {
                Ok((name, body)) => me.icons.paint_own(ui.ctx(), p, name, body, 1.7, Rect::from_min_size(pos2(b.max.x + 3.0, cy - 8.0), Vec2::splat(16.0)), MUTED),
                Err(t) => {
                    p.text(pos2(b.max.x + 3.0, cy), Align2::LEFT_CENTER, t, theme::font(9.1, W::Regular), MUTED);
                }
            }
            resp.on_hover_text(me.tx.t(tip)).clicked()
        };
        if check(self, ui, &mut x, self.a2.show_tools, Ok(("showTools", ICO_SHOW_TOOLS)), "tip.showTools") {
            self.toggle_show_tools();
        }
        let on = self.dt.opts.snap_objects;
        if check(self, ui, &mut x, on, Ok(("snapObj", ICO_SNAP_OBJ)), "tip.snapObjects") {
            self.dt.opts.snap_objects = !on;
            self.dt_save();
        }
        let on = self.dt.opts.ortho;
        if check(self, ui, &mut x, on, Err("90°"), "tip.ortho") {
            self.dt.opts.ortho = !on;
            self.dt_save();
        }
        if check(self, ui, &mut x, self.dt.opts.rulers, Ok(("ruler", ICO_RULER)), "nat.gd.tip") {
            self.toggle_rulers();
        }
        // Raster: Kästchen, Zeichen und Feld gehören zu einem .tb-opt
        let on = self.st.snap_grid;
        let gx = x;
        if check(self, ui, &mut x, on, Ok(("snapGrid", ICO_SNAP_GRID)), "tip.snapGrid") {
            self.st.snap_grid = !on;
            self.dt_save();
        }
        let nr = Rect::from_min_size(pos2(gx + 13.0 + 3.0 + 16.0 + 3.0, cy - 12.0), vec2(44.0, 24.0));
        let tip = self.tx.t("tip.snapGrid");
        if let Some(v) = tb_num(ui, "tb-grid-step", nr, self.st.grid_step, &mut self.st.grid_text, &tip) {
            // min="0.1" wie das Feld der App
            self.st.grid_step = v.max(0.1);
            self.dt_save();
        }
        self.dt_options_row(ui, nr.max.x + 6.0, cy - 12.0);
        ui.set_clip_rect(clip);
    }

    /// „Wirklich alles löschen?“ wie main.ts (confirm), danach rückgängig machbar
    pub(crate) fn clear_confirm(&mut self, ctx: &egui::Context) {
        if !self.st.confirm_clear {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm-clear")).show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.label(egui::RichText::new(self.tx.t("main.confirmClear")).font(theme::font(10.4, W::Regular)).color(TEXT));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(110.0, 28.0)), Some("clear"), &self.tx.t("cm.delete"), true).clicked() {
                    answer = Some(true);
                }
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(110.0, 28.0)), None, &self.tx.t("dlg.cancel"), true).clicked() {
                    answer = Some(false);
                }
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                answer = Some(false);
            }
        });
        match answer {
            Some(true) => {
                self.st.confirm_clear = false;
                self.ed.select_all(&self.project);
                self.ed.delete(&mut self.project);
                self.refresh(false);
            }
            Some(false) => self.st.confirm_clear = false,
            None => {}
        }
    }

    // ------------------------------------------------------------------ Statuszeile

    /// Zeile unten in der Zeichenfläche wie draw_status_bar (ovdraw.rs): Lage der Maus in mm (bleibt stehen, wenn die
    /// Maus die Fläche verlässt), dahinter der Hinweis zum Werkzeug, mit Auswahl „n ausgewählt · …“
    pub(crate) fn status_bar(&mut self, p: &egui::Painter, vr: Rect, hint: String) {
        if let Some(c) = self.view.cursor_mm {
            self.st.last_mm = Some(c);
        }
        let c = self.st.last_mm.unwrap_or_else(|| {
            let w = self.view.to_world(vr, vr.min);
            [(w[0] / crate::project::MM_TO_PX) as f32, (w[1] / crate::project::MM_TO_PX) as f32]
        });
        let y = vr.max.y - STATUS_H;
        p.rect_filled(Rect::from_min_max(pos2(vr.min.x, y), vr.max), 0.0, Color32::from_rgba_unmultiplied(23, 23, 28, 235));
        let pad8 = |s: String| format!("{s:>8}");
        let pos = format!("X {}  Y {} {}", pad8(crate::unitfld::fmt_len(c[0] as f64, 2.0)), pad8(crate::unitfld::fmt_len(c[1] as f64, 2.0)), crate::unitfld::unit());
        let g = p.layout_no_wrap(pos, theme::mono(11.0), TEXT);
        let gw = g.size().x;
        let ty = y + STATUS_H / 2.0;
        p.galley(pos2(vr.min.x + 8.0, ty - g.size().y / 2.0), g, TEXT);
        let n = self.ed.sel.len();
        let hint = if self.ed.tool == Tool::Select && n > 0 { format!("{} · {hint}", self.tx.tv("status.selected", &[("n", n.to_string())])) } else { hint };
        let hg = p.layout_no_wrap(hint, theme::font(11.0, W::Regular), MUTED);
        let room = Rect::from_min_max(pos2(vr.min.x + gw + 22.0, y), pos2(vr.max.x - 8.0, vr.max.y));
        p.with_clip_rect(room).galley(pos2(room.min.x, ty - hg.size().y / 2.0), hg, MUTED);
    }

    // ------------------------------------------------------------------ Konsole

    /// Konsole unten im rechten Feld (.rp-console): Kopfzeile zum Auf-/Zuklappen, Meldungen, Eingabe mit „Senden“;
    /// Griff an der Oberkante zieht die Höhe (Doppelklick = Standardhöhe)
    pub(crate) fn console(&mut self, ui: &mut egui::Ui, r: Rect, panel: Rect) {
        let p = ui.painter().clone();
        let ctx = ui.ctx().clone();
        p.rect_filled(r, 0.0, BG_PANEL);
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, BORDER));
        if self.st.console_open {
            let g = Rect::from_min_max(pos2(r.min.x, r.min.y - 3.0), pos2(r.max.x, r.min.y + 4.0));
            let gr = ui.interact(g, egui::Id::unique("console-grip"), Sense::click_and_drag());
            if gr.hovered() || gr.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                p.line_segment([pos2(r.min.x, r.min.y + 0.5), pos2(r.max.x, r.min.y + 0.5)], Stroke::new(3.0, ACCENT));
            }
            let gr = gr.on_hover_text(self.tx.t("panel.consoleResizeTip"));
            if gr.double_clicked() {
                self.st.console_h = 0.0;
                self.chrome_store(CON_H_KEY, "0".into());
            } else if gr.dragged() {
                let h = r.height() - gr.drag_delta().y;
                self.st.console_h = console_height(ctx.content_rect().height(), panel.height(), h);
            } else if gr.drag_stopped() {
                let h = r.height().round();
                self.chrome_store(CON_H_KEY, js_num(h as f64));
            }
        }
        let head = Rect::from_min_size(r.min, vec2(r.width(), CON_HEAD));
        let resp = ui.allocate_rect(head, Sense::click());
        let col = if resp.hovered() { MUTED } else { DIM };
        let cy = head.center().y;
        self.icons.paint(&ctx, &p, "console", Rect::from_min_size(pos2(r.min.x + 10.0, cy - 7.0), Vec2::splat(14.0)), col);
        let title = self.tx.t("rp.console").to_uppercase();
        let tf = theme::font(9.36, W::Bold);
        let tw = text_w(ui, &title, tf.clone()) + title.chars().count() as f32 * 0.56;
        // letter-spacing 0.06em: Buchstaben einzeln setzen
        let mut tx = r.min.x + 30.0;
        for ch in title.chars() {
            let g = p.layout_no_wrap(ch.to_string(), tf.clone(), col);
            let w = g.size().x;
            p.galley(pos2(tx, cy - g.size().y / 2.0), g, col);
            tx += w + 0.56;
        }
        if !self.st.console_open {
            let last = self.st.log.last().cloned().unwrap_or_else(|| self.tx.t("rp.ready"));
            let g = p.layout_no_wrap(last, theme::mono(9.1), MUTED);
            let x0 = r.min.x + 30.0 + tw + 8.0;
            let clip = p.with_clip_rect(Rect::from_min_max(pos2(x0, head.min.y), pos2(r.max.x - 24.0, head.max.y)));
            clip.galley(pos2(x0, cy - g.size().y / 2.0), g, MUTED);
        }
        // Pfeil: offen nach unten, zugeklappt nach rechts gedreht
        let a = pos2(r.max.x - 14.0, cy);
        let tri = if self.st.console_open { vec![a + vec2(-3.5, -2.0), a + vec2(3.5, -2.0), a + vec2(0.0, 2.5)] } else { vec![a + vec2(-2.0, -3.5), a + vec2(-2.0, 3.5), a + vec2(2.5, 0.0)] };
        p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        // ganze Konsole in die Zwischenablage (markieren geht nur zeilenweise)
        if self.st.console_open && !self.st.log.is_empty() {
            let cr = Rect::from_center_size(pos2(r.max.x - 36.0, cy), Vec2::splat(20.0));
            let cresp = ui.interact(cr, egui::Id::unique("console-copy"), Sense::click());
            if cresp.hovered() {
                p.rect_filled(cr, 4, Color32::from_white_alpha(14));
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            self.icons.paint(&ctx, &p, "copy", cr.shrink(4.0), if cresp.hovered() { MUTED } else { DIM });
            if cresp.on_hover_text(self.tx.t("rp.copyLog")).clicked() {
                ctx.copy_text(self.st.log.join("\n"));
                self.log(self.tx.t("rp.copiedLog"));
            }
        }
        if resp.on_hover_text(self.tx.t("rp.consoleTip")).clicked() {
            self.st.console_open = !self.st.console_open;
            let v = if self.st.console_open { "0" } else { "1" };
            self.chrome_store(CON_COLLAPSED_KEY, v.into());
        }
        if !self.st.console_open {
            return;
        }
        // .rp-console-body: Rand 0 8 8; Eingabe 28 hoch, 6 darüber
        let body = Rect::from_min_max(pos2(r.min.x + 8.0, head.max.y), pos2(r.max.x - 8.0, r.max.y - 8.0));
        let log = Rect::from_min_max(body.min, pos2(body.max.x, body.max.y - 34.0));
        p.rect_filled(log, 5, BG_INPUT);
        ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(log.min + vec2(8.0, 6.0), log.max - vec2(4.0, 6.0))), |ui| {
            egui::ScrollArea::vertical().id_salt("console").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let f = theme::mono(11.5);
                ui.add(egui::Label::new(egui::RichText::new(self.tx.t("rp.ready")).font(f.clone()).color(MUTED)).wrap());
                for l in &self.st.log {
                    ui.add(egui::Label::new(egui::RichText::new(l).font(f.clone()).color(MUTED)).wrap());
                }
            });
        });
        let send_w = text_w(ui, &self.tx.t("rp.send"), theme::font(10.14, W::Semi)) + 24.0;
        let ir = Rect::from_min_max(pos2(body.min.x, body.max.y - 28.0), pos2(body.max.x - send_w - 4.0, body.max.y));
        let br = Rect::from_min_max(pos2(ir.max.x + 4.0, ir.min.y), pos2(body.max.x, body.max.y));
        let id = egui::Id::unique("console-cmd");
        let te = ui.put(
            ir,
            crate::theme::line(&mut self.st.cmd).id(id).font(theme::mono(10.4)).margin(vec2(8.0, 5.0)).hint_text(egui::RichText::new(self.tx.t("rp.cmdPh")).font(theme::mono(10.4)).color(DIM)),
        );
        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let click = theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::At(br), None, &self.tx.t("rp.send"), true).clicked();
        if enter || click {
            self.console_send();
            if enter {
                te.request_focus();
            }
        }
    }

    /// Zeile aus der Konsole schicken wie send_command (connw.rs)
    fn console_send(&mut self) {
        let cmd = self.st.cmd.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        // Einstellung mit Zeichen, die GRBL unterwegs abfängt (! ? ~ oder Umlaute): nicht schicken
        if ((cmd.starts_with('$') || cmd.starts_with("[ESP")) && cmd.contains('=')) || cmd.starts_with("[ESP") {
            let rest = cmd.find(['=', ']']).map_or(cmd.as_str(), |i| &cmd[i + 1..]);
            let r = crate::wifiplan::analyze(rest);
            if !r.realtime.is_empty() || !r.non_ascii.is_empty() {
                let c = r.realtime.iter().chain(r.non_ascii.iter()).cloned().collect::<Vec<_>>().join(" ");
                self.log(self.tx.tv("wifi.consoleWarn", &[("c", c)]));
                return;
            }
        }
        // ein Werkzeugwechsel fährt gerade: nichts dazwischen (auch kein „~“) – nur über sein Fenster
        if self.link.connected() && cmd != "?" && cmd != "!" && self.tc.busy() {
            self.log(self.tx.t("tc.useDialog"));
            return;
        }
        self.st.cmd.clear();
        if !self.link.connected() {
            self.log(format!("> {}", crate::mach::mask_typed(&cmd)));
            self.log(self.tx.t("m.demoCmd"));
            return;
        }
        let res = match cmd.as_str() {
            // Echtzeit-Kürzel: Halt und Weiter über dieselben Wege wie die Knöpfe; „?“ fragt die Lage ohnehin laufend ab
            "?" => Ok(()),
            "!" => self.link.pause(),
            "~" => self.link.resume(),
            _ => self.link.send(&cmd),
        };
        if cmd.len() == 1 && "?!~".contains(cmd.as_str()) {
            self.log(format!("> {cmd}"));
        }
        if let Err(e) = res {
            self.err_line(e);
        }
    }
}

/// Zahlenfeld der Leiste (.tb-num: 44 × 24, Mitte, mono 0.75rem); gibt den neuen Wert nach Enter / Verlassen
pub fn tb_num(ui: &mut egui::Ui, id: &str, r: Rect, val: f64, buf: &mut String, tip: &str) -> Option<f64> {
    let id = egui::Id::unique(id);
    let focused = crate::calcnum::typing(ui, id);
    if !focused {
        *buf = js_num(val);
    }
    let resp = ui
        .put(r, crate::theme::line(buf).id(id).font(theme::mono(9.75)).align(egui::Align2::CENTER_CENTER).margin(vec2(4.0, 2.0)))
        .on_hover_text(tip);
    if resp.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
        return crate::calcnum::eval(buf).filter(|v| v.is_finite() && *v > 0.0);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_width_like_the_app() {
        // clamp(320px, 27vw, 430px)
        assert_eq!(panel_width(1000.0, 0.0), 320.0);
        assert!((panel_width(1440.0, 0.0) - 388.8).abs() < 1e-3);
        assert_eq!(panel_width(2000.0, 0.0), 430.0);
        // gezogen: 466 bleibt, wenn Platz ist; sonst so, dass 52 + 360 links bleiben
        assert_eq!(panel_width(1280.0, 466.0), 466.0);
        assert_eq!(panel_width(800.0, 466.0), 388.0);
        assert_eq!(panel_width(600.0, 466.0), 320.0);
        assert_eq!(panel_width(1280.0, 100.0), 320.0);
    }

    #[test]
    fn console_height_like_the_app() {
        assert_eq!(console_height(800.0, 700.0, 0.0), 176.0);
        assert_eq!(console_height(400.0, 300.0, 0.0), 120.0);
        assert_eq!(console_height(1400.0, 1300.0, 0.0), 240.0);
        assert_eq!(console_height(800.0, 700.0, 202.0), 202.0);
        assert_eq!(console_height(800.0, 250.0, 202.0), 90.0);
        assert_eq!(console_height(800.0, 700.0, 30.0), 90.0);
    }

    #[test]
    fn toolbar_wraps_like_flex() {
        // 1280 breites Fenster, Feld 466: die Leiste hat 761 Punkte; die letzte Gruppe (Ansicht, Fangen, Raster) rutscht in Zeile 2
        let w = [91.0, 58.0, 178.0, 58.0, 148.0, 118.0, 330.0];
        let (at, rows) = flow(53.0, 53.0 + 761.0, 46.0, &w);
        assert_eq!(rows, 2);
        assert_eq!(at[0], pos2(61.0, 51.0));
        assert_eq!(at[1].x, 61.0 + 91.0 + 7.0);
        assert_eq!(at[5].y, 51.0);
        assert_eq!(at[6], pos2(61.0, 85.0));
        assert_eq!(bar_height(2), 75.0);
        assert_eq!(bar_height(1), 41.0);
        // breit genug: alles in einer Zeile
        let (_, rows) = flow(0.0, 3000.0, 0.0, &w);
        assert_eq!(rows, 1);
    }

    #[test]
    fn dates_like_to_locale_string() {
        assert_eq!(medium_date("de", 2026, 12, 13, 12, 12), "13.12.2026, 12:12");
        assert_eq!(medium_date("en", 2026, 12, 13, 12, 12), "Dec 13, 2026, 12:12\u{202f}PM");
        assert_eq!(medium_date("en", 2026, 1, 2, 0, 5), "Jan 2, 2026, 12:05\u{202f}AM");
        assert_eq!(medium_date("fr", 2026, 12, 13, 9, 3), "13 déc. 2026, 09:03");
        assert_eq!(medium_date("pl", 2026, 5, 1, 18, 55), "1 maj 2026, 18:55");
    }

    #[test]
    fn title_like_the_app() {
        assert!(base_title().starts_with("CNC Craft"));
    }
}
