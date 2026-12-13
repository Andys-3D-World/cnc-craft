//! STARTSEITE MIT DEN ZULETZT BENUTZTEN PROJEKTEN WIE IN DER APP – src-ui/starth.rs (Ablauf), menuw.rs mount_start_page
//! (Bild) und src-tauri/src/recent.rs (Liste: nur absolute Pfade auf .cncc, die neuesten zuerst, höchstens 12).
//! Beim Start nur, wenn es Projekte gibt, die Zeichnung leer ist und „Beim Start zeigen“ an ist (cnc_craft_start_page);
//! über „Datei → Zuletzt benutzt“ jederzeit. Die Liste des Probestücks steht nur in trial-settings.json (natstore,
//! Schlüssel nat_recent_projects), nie in der recent.json der App. Vorschaubild: die Linien der Datei selbst.
use crate::natstore::Store;
use crate::project::{Project, Seg};
use crate::settings::Settings;
use crate::theme::{self, Btn, Slot, BG_INPUT, BORDER, DANGER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const KEY: &str = "nat_recent_projects";
pub const START_KEY: &str = "cnc_craft_start_page";
pub const KEEP: usize = 12;
const MAX_FILE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: String,
    /// Sekunden seit 1970
    pub used: u64,
}

/// Nur absolute Pfade auf .cncc-Dateien (valid_path in recent.rs)
pub fn valid_path(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty() && p.len() < 4096 && !p.contains('\0') && path.is_absolute() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cncc"))
}

pub fn parse(text: Option<&str>) -> Vec<Recent> {
    let list: Vec<Value> = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    list.iter()
        .filter_map(|r| Some(Recent { path: r.get("path")?.as_str()?.to_string(), used: r.get("used").and_then(Value::as_u64).unwrap_or(0) }))
        .filter(|r| valid_path(&r.path))
        .take(KEEP)
        .collect()
}

pub fn to_text(list: &[Recent]) -> String {
    serde_json::to_string(&list.iter().map(|r| json!({ "path": r.path, "used": r.used })).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

/// Projekt nach vorn (neu oder wieder benutzt)
pub fn add(list: &mut Vec<Recent>, path: &str, used: u64) -> bool {
    if !valid_path(path) {
        return false;
    }
    list.retain(|r| r.path != path);
    list.insert(0, Recent { path: path.to_string(), used });
    list.truncate(KEEP);
    true
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Datum „JJJJ-MM-TT HH:MM“ (UTC – das Probestück kennt die Zeitzone nicht)
pub fn date_text(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rest = secs % 86400;
    // Tage seit 1970 → Kalenderdatum (Howard Hinnant, civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rest / 3600, rest % 3600 / 60)
}

/// eine Karte: Name, Ordner, Datum, Linien fürs Bild
struct Card {
    path: PathBuf,
    name: String,
    folder: String,
    sub: String,
    exists: bool,
    lines: Vec<Seg>,
}

#[derive(Default)]
pub struct StartPage {
    pub open: bool,
    at_start: bool,
    cards: Vec<Card>,
}

fn load_list() -> Vec<Recent> {
    parse(Store::load().get(KEY))
}

fn save_list(list: &[Recent]) {
    let mut st = Store::load();
    st.set(KEY, to_text(list));
    let _ = st.save();
}

/// Linien der Datei fürs Vorschaubild (nur kleine Dateien)
fn preview(p: &Path) -> Vec<Seg> {
    if std::fs::metadata(p).map(|m| m.len() > MAX_FILE).unwrap_or(true) {
        return Vec::new();
    }
    std::fs::read_to_string(p).ok().and_then(|t| Project::parse(&t).ok()).map(|pr| pr.segments().0).unwrap_or_default()
}

impl App {
    /// Datei geöffnet oder gespeichert: nach vorn in die Liste
    pub(crate) fn recent_note(&mut self, p: &Path) {
        let Some(s) = p.to_str() else { return };
        let mut list = load_list();
        if add(&mut list, s, now_s()) {
            save_list(&list);
        }
    }

    pub(crate) fn start_open(&mut self, at_start: bool) {
        let tx = &self.tx;
        let cards = load_list()
            .into_iter()
            .map(|r| {
                let path = PathBuf::from(&r.path);
                let exists = path.is_file();
                Card {
                    name: path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                    folder: path.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default(),
                    sub: if exists { date_text(r.used) } else { tx.t("start.gone") },
                    lines: if exists { preview(&path) } else { Vec::new() },
                    exists,
                    path,
                }
            })
            .collect();
        self.a2.start = StartPage { open: true, at_start, cards };
    }

    /// beim Programmstart: nur mit Projekten, leerer Zeichnung und eingeschalteter Startseite
    pub(crate) fn start_at_launch(&mut self) {
        let on = Settings::load().get(START_KEY).as_deref() != Some("0");
        if on && self.project.shapes().is_empty() && !load_list().is_empty() {
            self.start_open(true);
        }
    }

    pub(crate) fn start_window(&mut self, ctx: &egui::Context) {
        if !self.a2.start.open {
            return;
        }
        let mut open = true;
        let mut go: Option<PathBuf> = None;
        let mut remove: Option<usize> = None;
        let mut close = false;
        let mut dialog = false;
        let mut on = Settings::load().get(START_KEY).as_deref() != Some("0");
        let was = on;
        let tx = &self.tx;
        let icons = &mut self.icons;
        let sp = &self.a2.start;
        egui::Window::new(tx.t("start.title")).open(&mut open).collapsible(false).resizable(false).default_width(640.0).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            if sp.cards.is_empty() {
                ui.label(egui::RichText::new(tx.t("start.empty")).color(MUTED));
            }
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for (i, c) in sp.cards.iter().enumerate() {
                        let (r, resp) = ui.allocate_exact_size(vec2(196.0, 178.0), if c.exists { Sense::click() } else { Sense::hover() });
                        let p = ui.painter();
                        let hov = c.exists && resp.hovered();
                        p.rect_filled(r, 8, if hov { theme::BG_PANEL2 } else { BG_INPUT });
                        p.rect_stroke(r, 8, Stroke::new(1.0, if hov { theme::ACCENT } else { BORDER }), StrokeKind::Inside);
                        let img = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(r.width() - 16.0, 110.0));
                        p.rect_filled(img, 5, theme::CANVAS_BED);
                        draw_preview(p, img.shrink(6.0), &c.lines);
                        let a = if c.exists { 1.0 } else { 0.5 };
                        let name = p.layout(c.name.clone(), theme::font(10.6, W::Semi), TEXT.gamma_multiply(a), r.width() - 16.0);
                        p.with_clip_rect(r).galley(pos2(r.min.x + 8.0, img.max.y + 6.0), name, TEXT);
                        p.text(pos2(r.min.x + 8.0, r.max.y - 26.0), Align2::LEFT_TOP, &c.sub, theme::font(9.0, W::Regular), if c.exists { MUTED } else { DANGER });
                        p.with_clip_rect(r.shrink(6.0)).text(pos2(r.min.x + 8.0, r.max.y - 13.0), Align2::LEFT_TOP, &c.folder, theme::font(8.4, W::Regular), theme::DIM);
                        // entfernen (die Datei bleibt)
                        let x = Rect::from_min_size(pos2(r.max.x - 26.0, r.min.y + 4.0), vec2(22.0, 22.0));
                        let xr = ui.interact(x, egui::Id::unique(("start-rm", i)), Sense::click());
                        if hov || xr.hovered() || !c.exists {
                            ui.painter().text(x.center(), Align2::CENTER_CENTER, "×", theme::font(14.0, W::Regular), if xr.hovered() { DANGER } else { MUTED });
                        }
                        if xr.on_hover_text(tx.t("start.remove")).clicked() {
                            remove = Some(i);
                        } else if resp.clicked() {
                            go = Some(c.path.clone());
                        }
                        if c.exists {
                            resp.on_hover_text(c.path.to_string_lossy());
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut on, tx.t("start.atStart"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(150.0, 30.0)), Some("folder"), &tx.t("start.open"), true).clicked() {
                        dialog = true;
                    }
                    if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(130.0, 30.0)), None, &tx.t(if sp.at_start { "start.new" } else { "dlg.close" }), true).clicked() {
                        close = true;
                    }
                });
            });
        });
        if on != was {
            let mut st = Store::load();
            st.set(START_KEY, if on { "1".into() } else { "0".into() });
            let _ = st.save();
        }
        if let Some(i) = remove {
            let mut list = load_list();
            let path = self.a2.start.cards[i].path.to_string_lossy().to_string();
            list.retain(|r| r.path != path);
            save_list(&list);
            self.a2.start.cards.remove(i);
        }
        if let Some(p) = go {
            self.a2.start.open = false;
            self.open_path(p);
            return;
        }
        if dialog {
            self.a2.start.open = false;
            self.open_dialog();
            return;
        }
        if !open || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.a2.start.open = false;
        }
    }
}

/// Linien einpassen (Y nach oben wie die Zeichenfläche)
fn draw_preview(p: &egui::Painter, r: Rect, lines: &[Seg]) {
    if lines.is_empty() {
        return;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for s in lines {
        for q in [s.a, s.b] {
            x0 = x0.min(q[0]);
            y0 = y0.min(q[1]);
            x1 = x1.max(q[0]);
            y1 = y1.max(q[1]);
        }
    }
    let k = (r.width() / (x1 - x0).max(1e-3)).min(r.height() / (y1 - y0).max(1e-3));
    let ox = r.center().x - (x0 + x1) / 2.0 * k;
    let oy = r.center().y + (y0 + y1) / 2.0 * k;
    let step = (lines.len() / 4000).max(1);
    for s in lines.iter().step_by(step) {
        let c = Color32::from_rgba_unmultiplied(s.rgba[0], s.rgba[1], s.rgba[2], s.rgba[3].max(160));
        p.line_segment([pos2(ox + s.a[0] * k, oy - s.a[1] * k), pos2(ox + s.b[0] * k, oy - s.b[1] * k)], Stroke::new(1.0, c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_like_the_app() {
        let mut l = Vec::new();
        let abs = if cfg!(windows) { "C:\\a\\" } else { "/a/" };
        assert!(!add(&mut l, "rel/x.cncc", 1));
        assert!(!add(&mut l, &format!("{abs}x.svg"), 1));
        for i in 0..14 {
            assert!(add(&mut l, &format!("{abs}p{i}.cncc"), i));
        }
        assert_eq!(l.len(), KEEP);
        assert_eq!(l[0].path, format!("{abs}p13.cncc"));
        add(&mut l, &format!("{abs}p5.cncc"), 99);
        assert_eq!(l[0].used, 99);
        assert_eq!(l.len(), KEEP);
        let back = parse(Some(&to_text(&l)));
        assert_eq!(back, l);
        assert!(parse(Some("kaputt")).is_empty());
        assert_eq!(date_text(0), "1970-01-01 00:00");
        assert_eq!(date_text(1_765_627_200), "2025-12-13 12:00");
        assert_eq!(date_text(951_782_400), "2000-02-29 00:00");
    }
}
