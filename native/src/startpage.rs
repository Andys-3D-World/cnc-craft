//! STARTSEITE MIT DEN ZULETZT BENUTZTEN PROJEKTEN WIE IN DER APP – src-ui/starth.rs (Ablauf), menuw.rs mount_start_page
//! (Bild) und core/src/recent.rs (Liste: nur absolute Pfade auf .cncc, die neuesten zuerst, höchstens 12).
//! Beim Start nur, wenn es Projekte gibt, die Zeichnung leer ist und „Beim Start zeigen“ an ist (cnc_craft_start_page);
//! über „Datei → Zuletzt benutzt“ jederzeit. Die Liste des Probestücks steht nur in trial-settings.json (natstore,
//! Schlüssel nat_recent_projects), nie in der recent.json der App. Vorschaubild: die Linien der Datei selbst.
//! Zweiter Reiter „Beispiele“: fertige kleine Projekte (examples.rs); ohne eigene Projekte steht er gleich offen.
use crate::natstore::Store;
use crate::project::{Project, Seg};
use crate::settings::Settings;
use crate::theme::{self, Btn, Slot, BORDER, DANGER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Vec2};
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
        .fold(Vec::<Recent>::new(), |mut out, r| {
            if !out.iter().any(|o| same_path(&o.path, &r.path)) {
                out.push(r);
            }
            out
        })
        .into_iter()
        .take(KEEP)
        .collect()
}

/// gleicher Pfad, auch wenn Umlaute einmal zerlegt (NFD) und einmal zusammengesetzt (NFC) gespeichert sind
fn same_path(a: &str, b: &str) -> bool {
    use unicode_normalization::UnicodeNormalization;
    a == b || a.nfc().eq(b.nfc())
}

pub fn to_text(list: &[Recent]) -> String {
    serde_json::to_string(&list.iter().map(|r| json!({ "path": r.path, "used": r.used })).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

/// Projekt nach vorn (neu oder wieder benutzt)
pub fn add(list: &mut Vec<Recent>, path: &str, used: u64) -> bool {
    if !valid_path(path) {
        return false;
    }
    // macOS liefert Pfade je nach Weg zerlegt (NFD, Datei-Dialog) oder zusammengesetzt (NFC): beides ist dieselbe Datei
    list.retain(|r| !same_path(&r.path, path));
    list.insert(0, Recent { path: path.to_string(), used });
    list.truncate(KEEP);
    true
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Datum „JJJJ-MM-TT HH:MM“ zu diesen Sekunden, ohne Zeitzone (für Ortszeit vorher `local_offset` dazuzählen)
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

/// gespeicherte Zeit (ISO, UTC) als Ortszeit: „JJJJ-MM-TT HH:MM:SS“. Nicht lesbar = None
pub(crate) fn iso_local(iso: &str) -> Option<String> {
    let s = crate::flashpage::iso_secs(iso)? as i64;
    let t = crate::boardinfo::iso_of((s + crate::chrome::local_offset(s)).max(0) * 1000);
    Some(t.get(..19)?.replace('T', " "))
}
/// jetzt, Ortszeit, für Dateinamen: („JJJJ-MM-TT“, „HHMMSS“)
pub(crate) fn file_stamp() -> (String, String) {
    let t = iso_local(&crate::project::now_iso()).unwrap_or_default();
    (t.get(..10).unwrap_or("").into(), t.get(11..).unwrap_or("").replace(':', ""))
}

/// Datum wie die App (Ortszeit, `toLocaleString(Sprache, {dateStyle: "medium", timeStyle: "short"})`)
pub fn local_date(lang: &str, secs: u64) -> String {
    let local = secs as i64 + crate::chrome::local_offset(secs as i64);
    let t = date_text(local.max(0) as u64);
    // „JJJJ-MM-TT HH:MM“ zerlegen
    let n = |a: usize, b: usize| t.get(a..b).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    crate::chrome::medium_date(lang, n(0, 4) as i64, n(5, 7), n(8, 10), n(11, 13), n(14, 16))
}

/// eine Karte: Name, Ordner, Datum, Linien fürs Bild
struct Card {
    path: PathBuf,
    name: String,
    folder: String,
    sub: String,
    exists: bool,
    lines: Vec<Seg>,
    /// Kennung eines Beispiels (dann ohne Datei)
    example: Option<&'static str>,
}

#[derive(Default)]
pub struct StartPage {
    pub open: bool,
    at_start: bool,
    cards: Vec<Card>,
    /// liest die Dateien im Hintergrund: gibt es sie noch, und ihre Linien
    rx: Option<std::sync::mpsc::Receiver<Found>>,
    /// Reiter „Beispiele“: seine Karten, gerechnet wird im Hintergrund
    examples: bool,
    ex: Vec<Card>,
    ex_rx: Option<std::sync::mpsc::Receiver<Drawn>>,
}

type Found = (PathBuf, bool, Vec<Seg>);
/// Kennung, Größe in mm, Linien
type Drawn = (&'static str, [f64; 2], Vec<Seg>);

/// Beispiele nacheinander rechnen, mit der Bibliothek des Nutzers
fn draw_examples(ids: Vec<&'static str>, lang: String, bed: [f64; 2], wake: impl Fn() + Send + 'static) -> std::sync::mpsc::Receiver<Drawn> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let texts = crate::texts::Texts::new(&lang);
        let libs = crate::libdata::Libs::load(&Settings::load(), &texts);
        for id in ids {
            let Some(p) = crate::examples::picture(id, &texts, &libs, bed) else { continue };
            let lines = p.segments(&crate::linelook::LineLook::of_file(&p)).0;
            if tx.send((id, crate::examples::size(&p), lines)).is_err() {
                return;
            }
            wake();
        }
    });
    rx
}

/// Dateien nacheinander in einem eigenen Faden ansehen. Nie im Faden des Fensters: fragt macOS nach dem Zugriff auf einen
/// Ordner, holt iCloud die Datei erst oder schläft das Netzlaufwerk, stünde sonst das ganze Programm
fn look_up(paths: Vec<PathBuf>, wake: impl Fn() + Send + 'static) -> std::sync::mpsc::Receiver<Found> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for p in paths {
            let exists = p.is_file();
            let lines = if exists { preview(&p) } else { Vec::new() };
            if tx.send((p, exists, lines)).is_err() {
                return; // Startseite ist schon zu
            }
            wake();
        }
    });
    rx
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
    std::fs::read_to_string(p).ok().and_then(|t| Project::parse(&t).ok()).map(|pr| pr.segments(&crate::linelook::LineLook::of_file(&pr)).0).unwrap_or_default()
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

    /// `examples`: gleich mit den Beispielen (sonst nur, wenn es noch keine eigenen Projekte gibt)
    pub(crate) fn start_open(&mut self, at_start: bool, examples: bool) {
        let tx = &self.tx;
        let cards: Vec<Card> = load_list()
            .into_iter()
            .map(|r| {
                let path = PathBuf::from(&r.path);
                Card {
                    name: path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                    folder: path.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default(),
                    sub: local_date(&tx.lang, r.used),
                    lines: Vec::new(),
                    exists: true,
                    example: None,
                    path,
                }
            })
            .collect();
        // die Beispiele für die eigene Maschinenart zuerst
        let mode = self.cur_mode();
        let mut list: Vec<&crate::examples::Example> = crate::examples::LIST.iter().collect();
        list.sort_by_key(|e| e.mode != mode);
        let ex = list
            .into_iter()
            .map(|e| Card {
                path: PathBuf::new(),
                name: tx.t(&format!("ex.{}.name", e.id)),
                folder: tx.t(&format!("ex.{}.what", e.id)),
                sub: tx.t(&format!("mode.{}", e.mode)),
                exists: true,
                lines: Vec::new(),
                example: Some(e.id),
            })
            .collect();
        self.a2.start = StartPage { open: true, at_start, examples: examples || cards.is_empty(), cards, rx: None, ex, ex_rx: None };
    }

    /// beim Programmstart: nur mit leerer Zeichnung und eingeschalteter Startseite. Ohne eigene Projekte zeigt sie die
    /// Beispiele, aber nicht beim allerersten Start: da fragt erst der Assistent nach der Maschine (mwizwin.rs)
    pub(crate) fn start_at_launch(&mut self) {
        let st = Settings::load();
        let on = st.get(START_KEY).as_deref() != Some("0");
        let known = st.get("cnc_craft_first_start_done").is_some_and(|v| !v.is_empty()) && self.mset.wiz.is_none() && !self.safe_off();
        if on && self.project.shapes().is_empty() && (known || !load_list().is_empty()) {
            self.start_open(true, false);
        }
    }

    pub(crate) fn start_window(&mut self, ctx: &egui::Context) {
        if !self.a2.start.open {
            return;
        }
        let gone = self.tx.t("start.gone");
        let bed = self.project.bed;
        let sp = &mut self.a2.start;
        let cards = &mut sp.cards;
        let rx = sp.rx.get_or_insert_with(|| {
            let cx = ctx.clone();
            look_up(cards.iter().map(|c| c.path.clone()).collect(), move || cx.request_repaint())
        });
        for (path, exists, lines) in rx.try_iter() {
            if let Some(c) = cards.iter_mut().find(|c| c.path == path) {
                (c.exists, c.lines) = (exists, lines);
                if !exists {
                    c.sub = gone.clone();
                }
            }
        }
        if sp.examples {
            let ex = &mut sp.ex;
            let rx = sp.ex_rx.get_or_insert_with(|| {
                let cx = ctx.clone();
                draw_examples(ex.iter().filter_map(|c| c.example).collect(), self.tx.lang.clone(), bed, move || cx.request_repaint())
            });
            for (id, [w, h], lines) in rx.try_iter() {
                if let Some(c) = ex.iter_mut().find(|c| c.example == Some(id)) {
                    c.sub = format!("{} · {:.0} × {:.0} mm", c.sub, w, h);
                    c.lines = lines;
                }
            }
        }
        let mut open = true;
        let mut tab = sp.examples;
        let mut show: Option<&'static str> = None;
        let mut go: Option<PathBuf> = None;
        let mut remove: Option<usize> = None;
        let mut close = false;
        let mut dialog = false;
        let mut on = Settings::load().get(START_KEY).as_deref() != Some("0");
        let was = on;
        let tx = &self.tx;
        let icons = &mut self.icons;
        let sp = &self.a2.start;
        // wie mount_start_page (menuw.rs): .dlg-box min(820px, 100vw − 32px), Titel mit Ordner, Karten-Raster
        // (auto-fill, mindestens 180 breit, Abstand 10), Knöpfe links, „Beim Start zeigen“ rechts; dunkler Hintergrund
        let scr = ctx.content_rect();
        let w = 820.0f32.min(scr.width() - 32.0);
        let modal = crate::theme::modal("start-page").show(ctx, |ui| {
            let inner_w = w - 36.0;
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing = vec2(9.0, 9.0);
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "open", Rect::from_center_size(ir.center() + vec2(0.0, 1.0), vec2(16.0, 16.0)), theme::ACCENT);
                ui.add_space(-3.0);
                // zwei Reiter: eigene Projekte und Beispiele
                for (ex, key) in [(false, "start.title"), (true, "ex.title")] {
                    let on = tab == ex;
                    let g = ui.painter().layout_no_wrap(tx.t(key), theme::font(13.0, W::Bold), if on { TEXT } else { MUTED });
                    let (r, q) = ui.allocate_exact_size(g.size() + vec2(6.0, 8.0), Sense::click());
                    let c = if q.hovered() && !on { TEXT } else { MUTED };
                    ui.painter().galley_with_override_text_color(r.min + vec2(3.0, 2.0), g, if on { TEXT } else { c });
                    if on {
                        ui.painter().rect_filled(Rect::from_min_max(pos2(r.min.x + 3.0, r.max.y - 2.0), pos2(r.max.x - 3.0, r.max.y)), 1, theme::ACCENT);
                    }
                    if q.clicked() {
                        tab = ex;
                    }
                }
            });
            let cols = (((inner_w + 10.0) / 190.0).floor() as usize).max(1);
            let max_h = (scr.height() * 0.58).min(520.0);
            // Karte: Breite, Höhe des Bildes, Höhe; muss man rollen, bleibt rechts Platz für den Balken
            let card = |bar: f32| {
                let cw = (inner_w - bar - 10.0 * (cols - 1) as f32) / cols as f32;
                let img_h = (cw - 16.0) * 5.0 / 8.0;
                (cw, img_h, 8.0 + img_h + 4.0 + 17.0 + 2.0 + 13.0 + 2.0 + 13.0 + 8.0)
            };
            let rows = (if sp.examples { &sp.ex } else { &sp.cards }).len().div_ceil(cols) as f32;
            let rolls = rows * (card(0.0).2 + 10.0) - 10.0 > max_h;
            let (cw, img_h, ch) = card(if rolls { 12.0 } else { 0.0 });
            egui::ScrollArea::vertical().id_salt(sp.examples).max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                for row in (if sp.examples { &sp.ex } else { &sp.cards }).chunks(cols).enumerate() {
                    ui.horizontal(|ui| {
                        for (j, c) in row.1.iter().enumerate() {
                            let i = row.0 * cols + j;
                            let (r, resp) = ui.allocate_exact_size(vec2(cw, ch), if c.exists { Sense::click() } else { Sense::hover() });
                            let p = ui.painter();
                            let hov = c.exists && resp.hovered();
                            let a = if c.exists { 1.0 } else { 0.55 };
                            p.rect_filled(r, 5, theme::BG_PANEL2.gamma_multiply(a));
                            p.rect_stroke(r, 5, Stroke::new(1.0, if hov { theme::ACCENT } else { BORDER }), StrokeKind::Inside);
                            let img = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(cw - 16.0, img_h));
                            p.rect_filled(img, 4, Color32::from_rgb(0x16, 0x16, 0x1c));
                            // wie recent_thumb (recentw.rs): grüne Linien, 8 von 240 Rand
                            draw_preview(p, img.shrink(img.width() * 8.0 / 240.0), &c.lines);
                            let clip = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.max.x - 8.0, r.max.y)));
                            let mut y = img.max.y + 4.0;
                            for (text, f, col) in [
                                (c.name.clone(), theme::font(13.0, W::Bold), TEXT),
                                (c.sub.clone(), theme::font(9.36, W::Regular), MUTED),
                                (c.folder.clone(), theme::font(9.36, W::Regular), MUTED),
                            ] {
                                let g = p.layout_no_wrap(text, f, col.gamma_multiply(a));
                                let gh = g.size().y;
                                let room = r.max.x - 8.0 - (r.min.x + 8.0);
                                if g.size().x > room {
                                    // text-overflow: ellipsis
                                    let mut t: String = g.job.text.clone();
                                    while !t.is_empty() && p.layout_no_wrap(format!("{t}…"), g.job.sections[0].format.font_id.clone(), col).size().x > room {
                                        t.pop();
                                    }
                                    clip.text(pos2(r.min.x + 8.0, y), Align2::LEFT_TOP, format!("{t}…"), g.job.sections[0].format.font_id.clone(), col.gamma_multiply(a));
                                } else {
                                    clip.galley(pos2(r.min.x + 8.0, y), g, col);
                                }
                                y += gh + 2.0;
                            }
                            if let Some(id) = c.example {
                                if resp.clicked() {
                                    show = Some(id);
                                }
                                resp.on_hover_text(tx.t(&format!("ex.{id}.how")));
                                continue;
                            }
                            // entfernen (die Datei bleibt): runder Knopf oben rechts beim Überfahren
                            let x = Rect::from_min_size(pos2(r.max.x - 28.0, r.min.y + 4.0), vec2(24.0, 24.0));
                            let xr = ui.interact(x, egui::Id::unique(("start-rm", i)), Sense::click());
                            if resp.hovered() || xr.hovered() || !c.exists {
                                ui.painter().circle_filled(x.center(), 12.0, Color32::from_rgba_unmultiplied(14, 14, 18, 179));
                                ui.painter().text(x.center(), Align2::CENTER_CENTER, "×", theme::font(14.0, W::Regular), if xr.hovered() { DANGER } else { Color32::WHITE });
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
                }
            });
            if sp.examples {
                ui.label(egui::RichText::new(tx.t("ex.note")).font(theme::font(9.36, W::Regular)).color(MUTED));
            } else if sp.cards.is_empty() {
                ui.label(egui::RichText::new(tx.t("start.empty")).font(theme::font(9.36, W::Regular)).color(MUTED));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let nt = tx.t(if sp.at_start { "start.new" } else { "dlg.close" });
                let ot = tx.t("start.open");
                let (nw, ow) = (crate::shell::text_w(ui, &nt, theme::font(10.14, W::Semi)) + 26.0, crate::shell::text_w(ui, &ot, theme::font(10.14, W::Semi)) + 26.0);
                if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(nw, 30.0)), None, &nt, true).clicked() {
                    close = true;
                }
                if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(ow, 30.0)), None, &ot, true).clicked() {
                    dialog = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(tx.t("start.atStart")).font(theme::font(10.14, W::Regular)).color(TEXT));
                    let (b, r) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::click());
                    if r.clicked() {
                        on = !on;
                    }
                    let p = ui.painter();
                    let bx = Rect::from_center_size(b.center(), Vec2::splat(13.0));
                    if on {
                        let s = Stroke::new(1.7, TEXT);
                        p.line_segment([bx.min + vec2(3.2, 6.8), bx.min + vec2(5.6, 9.3)], s);
                        p.line_segment([bx.min + vec2(5.6, 9.3), bx.min + vec2(10.0, 3.8)], s);
                    } else {
                        p.rect_stroke(bx, 3.5, Stroke::new(1.3, Color32::from_rgb(0x80, 0x80, 0x8a)), StrokeKind::Inside);
                    }
                });
            });
        });
        if modal.should_close() {
            open = false;
        }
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
        self.a2.start.examples = tab;
        if let Some(id) = show {
            self.a2.start.open = false;
            self.open_example(id);
            return;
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
        // wie recent_thumb (recentw.rs): alle Linien #34d17b, 1.2 breit
        p.line_segment([pos2(ox + s.a[0] * k, oy - s.a[1] * k), pos2(ox + s.b[0] * k, oy - s.b[1] * k)], Stroke::new(1.0, theme::SUCCESS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_looked_up_in_the_background() {
        let d = std::env::temp_dir().join(format!("cnc-start-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.cncc"), d.join("gone.cncc"));
        let text = r#"{"format":"cnc-craft-project","version":1,"bed":{"w":300,"h":200},"shapes":[{"id":"a","type":"rect","x":0,"y":0,"w":10,"h":10}]}"#;
        std::fs::write(&a, text).unwrap();
        let got: Vec<Found> = look_up(vec![a.clone(), b.clone()], || {}).iter().collect();
        assert_eq!((got[0].0.clone(), got[0].1, got[0].2.is_empty()), (a, true, false));
        assert_eq!((got[1].0.clone(), got[1].1, got[1].2.is_empty()), (b, false, true));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn examples_are_drawn_in_the_background() {
        let ids: Vec<&'static str> = crate::examples::LIST.iter().map(|e| e.id).collect();
        let got: Vec<Drawn> = draw_examples(ids.clone(), "en".into(), [300.0, 200.0], || {}).iter().collect();
        assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), ids);
        assert!(got.iter().all(|g| !g.2.is_empty() && g.1[0] > 20.0 && g.1[1] > 20.0));
    }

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
        // stored in UTC, shown in the time of this computer (whatever zone the test runs in)
        let here = |s: i64| date_text((s + crate::chrome::local_offset(s)) as u64);
        assert_eq!(iso_local("2025-12-13T12:00:07.250Z").unwrap(), here(1_765_627_200) + ":07");
        assert_eq!(iso_local("gestern"), None);
        let (day, time) = file_stamp();
        assert!(day.len() == 10 && time.len() == 6 && time.bytes().all(|b| b.is_ascii_digit()), "{day} {time}");
        // „ä“ zusammengesetzt und zerlegt: ein Eintrag
        let mut l = Vec::new();
        add(&mut l, &format!("{abs}cnc-fr\u{e4}se.cncc"), 1);
        add(&mut l, &format!("{abs}cnc-fra\u{308}se.cncc"), 2);
        assert_eq!(l.len(), 1);
        let twice = format!(r#"[{{"path":"{0}a\u00e4.cncc","used":2}},{{"path":"{0}aa\u0308.cncc","used":1}}]"#, abs.replace('\\', "\\\\"));
        assert_eq!(parse(Some(&twice)).len(), 1);
    }
}
