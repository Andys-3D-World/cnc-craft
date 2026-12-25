//! TEXT-FENSTER (Probestück) – wie src-ui/txtw.rs (Fenster) und src-ui/texttool.rs (Einfügen, Bearbeiten):
//! Klick mit dem Text-Werkzeug öffnet das Fenster für einen neuen Text an dieser Stelle (linke untere Ecke), Doppelklick
//! auf einen Text (Auswahl-Werkzeug) öffnet ihn wieder. Text, Schrift (Liste mit Suche: mitgelieferte nach Art, dann
//! Systemschriften), Höhe der Großbuchstaben, Zeilen- und Buchstabenabstand, feste Breite, Fett, Kursiv, Ausrichtung;
//! Vorschau und Maße wie in der App. „Einfügen“ ist ein Rückgängig-Schritt (beim Bearbeiten: alter Text weg, neuer dazu).
//! Die Linien rechnet textshape.rs aus der Schrift selbst (die App zeichnet ein Bild nach) – sie weichen leicht ab.
use crate::fontlib::{self, Fail, SysList, CATS};
use crate::linkedcopies::{self, Mat};
use crate::project::Project;
use crate::shapes;
use crate::textshape::{self, TextParams, Traced, FALLBACK_FONT};
use crate::texts::Texts;
use crate::theme::{MUTED, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Color32, Key, Modifiers, RichText, Sense, Stroke};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// neuer Text, linke untere Ecke in Welt-Pixeln
    New([f64; 2]),
    /// Text bearbeiten: Kennungen der alten Formen, linke untere Ecke, Bahn-Art und – gedreht oder gespiegelt – seine Lage
    Edit { ids: Vec<String>, at: [f64; 2], mode: Option<String>, turn: Option<Mat> },
}

/// Ergebnis von „Einfügen“
pub struct Done {
    pub p: TextParams,
    pub traced: Traced,
    /// diese Formen (Kennungen) fallen weg
    pub replace: Vec<String>,
    pub at: [f64; 2],
    pub mode: Option<String>,
    /// gedrehter oder gespiegelter Text: Lage statt `at`
    pub turn: Option<Mat>,
}
impl Done {
    /// die neuen Formen an ihrer Stelle
    fn shapes(&self, seed: &mut u64) -> Vec<serde_json::Value> {
        let at = if self.turn.is_some() { [0.0, 0.0] } else { self.at };
        let mut out = textshape::text_shapes(&self.p, &self.traced, at[0], at[1], self.mode.as_deref(), seed);
        if let Some(m) = &self.turn {
            out.iter_mut().for_each(|s| linkedcopies::apply_rigid(s, m));
        }
        out
    }
}

/// Wie liegt ein Text jetzt da? Seine Linien noch einmal gezeichnet und mit denen auf dem Bett verglichen: (Vergrößerung,
/// Lage). None = passt nicht (verzerrt, Punkte bearbeitet, Schrift fehlt) – dann gilt wie bisher nur die Ecke
fn lies(p: &TextParams, now: &[&serde_json::Value]) -> Option<(f64, Mat)> {
    let (t, false) = fontlib::trace(p, true).ok()? else { return None };
    let pts = |l: &mut dyn Iterator<Item = &serde_json::Value>| l.flat_map(linkedcopies::control_points).collect::<Vec<_>>();
    let mut a = pts(&mut textshape::text_shapes(p, &t, 0.0, 0.0, None, &mut 1).iter());
    let b = pts(&mut now.iter().copied());
    if a.len() != b.len() || a.len() < 2 {
        return None;
    }
    let spread = |l: &[shapes::Pt]| {
        let n = l.len() as f64;
        let c = l.iter().fold([0.0, 0.0], |c, q| [c[0] + q.x / n, c[1] + q.y / n]);
        (l.iter().map(|q| (q.x - c[0]).powi(2) + (q.y - c[1]).powi(2)).sum::<f64>() / n).sqrt()
    };
    let (sa, sb) = (spread(&a), spread(&b));
    let k = sb / sa;
    if !(k.is_finite() && k > 1e-3) {
        return None;
    }
    a.iter_mut().for_each(|q| *q = shapes::Pt { x: q.x * k, y: q.y * k });
    Some((k, linkedcopies::fit_rigid(&a, &b, (sb * 1e-3).clamp(0.01, 0.2))?))
}

type Res = Result<(Traced, bool), Fail>;

pub struct TextWin {
    target: Option<Target>,
    p: TextParams,
    /// Einstellungen des letzten Textes (für den nächsten neuen, wie LAST in texttool.rs)
    last: TextParams,
    search: String,
    result: Option<(TextParams, Res)>,
    focus: bool,
}

impl Default for TextWin {
    fn default() -> Self {
        TextWin { target: None, p: TextParams::default(), last: TextParams::default(), search: String::new(), result: None, focus: false }
    }
}

impl TextWin {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }

    /// neuer Text an `at` (Welt-Pixel) mit den Einstellungen des letzten Textes
    /// (ist schon ein neuer Text offen, wandert nur die Stelle – das Getippte bleibt)
    /// Schrift für den nächsten neuen Text (text_next_font in texttool.rs, aus dem Fenster „Schriften“)
    pub fn set_next_font(&mut self, font: &str) {
        self.last.font = font.to_string();
    }

    pub fn open_new(&mut self, at: [f64; 2]) {
        if !matches!(self.target, Some(Target::New(_))) {
            self.p = self.last.clone();
            self.focus = true;
        }
        self.target = Some(Target::New(at));
    }

    /// Text der Form `i` (und ihrer Gruppe) bearbeiten; false = keine Text-Form
    pub fn open_edit(&mut self, p: &Project, i: usize) -> bool {
        let Some(s) = p.shapes().get(i) else { return false };
        if !textshape::is_text(s) {
            return false;
        }
        let gid = s.get("groupId").and_then(|g| g.as_str()).filter(|g| !g.is_empty());
        let members = text_members(p.shapes(), s, gid);
        // Text auf Pfad hat in der App ein eigenes Fenster
        if members.iter().any(|m| m.get("textPath").is_some_and(|v| !v.is_null() && v != &serde_json::Value::Bool(false))) {
            return false;
        }
        let list: Vec<serde_json::Value> = members.iter().map(|m| (*m).clone()).collect();
        let at = shapes::group_bounds(&list).map(|b| [b.min_x, b.min_y]).unwrap_or([0.0, 0.0]);
        let ids = members.iter().filter_map(|m| m.get("id").and_then(|v| v.as_str()).map(String::from)).collect();
        let mode = s.get("millingMode").and_then(|m| m.as_str()).map(String::from);
        self.p = textshape::params_of(s);
        // seit dem Einfügen gedreht, gespiegelt oder vergrößert: so bleibt er auch nach dem Ändern
        let mut turn = None;
        if let Some((k, m)) = lies(&self.p, &members) {
            if (k - 1.0).abs() > 1e-4 {
                for v in [&mut self.p.height_mm, &mut self.p.letter_spacing, &mut self.p.width_mm] {
                    *v = (*v * k * 1000.0).round() / 1000.0;
                }
            }
            turn = Some(m).filter(|m| (m[0] - 1.0).abs() > 1e-6 || m[1].abs() > 1e-6 || (m[3] - 1.0).abs() > 1e-6);
        }
        self.target = Some(Target::Edit { ids, at, mode, turn });
        self.focus = true;
        true
    }

    /// Linien zur aktuellen Eingabe (nur neu, wenn sich etwas geändert hat oder die Systemschriften noch fehlten)
    fn compute(&mut self) {
        let stale = match &self.result {
            Some((p, r)) => *p != self.p || matches!(r, Err(Fail::Pending)),
            None => true,
        };
        if stale {
            let r = fontlib::trace(&self.p, false);
            self.result = Some((self.p.clone(), r));
        }
    }

    /// Fenster zeigen; Some = „Einfügen“ gedrückt
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Option<Done> {
        let target = self.target.clone()?;
        // Strg/⌘ + Enter = Einfügen (vor dem Textfeld abholen, sonst wird es ein Zeilenumbruch)
        let mut ok = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let mut close = false;
        let mut open = true;
        crate::theme::window(tx.t("text.title")).id(egui::Id::unique("native-text-window")).open(&mut open).collapsible(false).resizable(false).default_width(580.0).show(ctx, |ui| {
            let te = egui::TextEdit::multiline(&mut self.p.text).hint_text(tx.t("text.placeholder")).desired_rows(3).desired_width(f32::INFINITY).show(ui);
            if self.focus {
                self.focus = false;
                te.response.request_focus();
                let mut st = te.state;
                st.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&self.p.text)));
                st.store(ui.ctx(), te.response.id);
            }
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.label(format!("{}: {}", tx.t("text.font"), self.p.font));
                    font_list(ui, tx, "txt", &mut self.p.font, &mut self.search, 190.0);
                });
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    egui::Grid::new("txt-grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        let p = &mut self.p;
                        ui.label(tx.t("text.height"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut p.height_mm)).range(0.5..=10000.0).speed(0.5).max_decimals(2));
                        ui.end_row();
                        ui.label(tx.t("text.lineSpacing"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut p.line_spacing)).range(50.0..=2000.0).speed(5.0).max_decimals(1));
                        ui.end_row();
                        ui.label(tx.t("text.letterSpacing"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut p.letter_spacing)).range(-1000.0..=1000.0).speed(0.1).max_decimals(2));
                        ui.end_row();
                        ui.label(tx.t("text.width")).on_hover_text(tx.t("text.widthTip"));
                        ui.add(crate::calcnum::dv(egui::DragValue::new(&mut p.width_mm)).range(0.0..=100000.0).speed(5.0).max_decimals(1)).on_hover_text(tx.t("text.widthTip"));
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        crate::controls::check(ui, &mut self.p.bold, RichText::new(tx.t("text.bold")).strong());
                        crate::controls::check(ui, &mut self.p.italic, RichText::new(tx.t("text.italic")).italics());
                    });
                    ui.add_space(4.0);
                    let label = |a: &str| tx.t(match a {
                        "center" => "text.alignCenter",
                        "right" => "text.alignRight",
                        _ => "text.alignLeft",
                    });
                    crate::controls::combo("txt-align").selected_text(label(&self.p.align)).width(170.0).show_ui(ui, |ui| {
                        for a in ["left", "center", "right"] {
                            ui.selectable_value(&mut self.p.align, a.to_string(), label(a));
                        }
                    });
                });
            });
            ui.add_space(8.0);
            self.compute();
            let Some((_, res)) = &self.result else { return };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(300.0), 150.0), Sense::hover());
            let empty = Traced::default();
            let traced = match res {
                Ok((t, _)) => t,
                Err(_) => &empty,
            };
            preview(&ui.painter_at(rect), rect, traced);
            match res {
                Ok((_, true)) => {
                    ui.colored_label(WARNING, tx.tv("text.fontMissing", &[("font", self.p.font.clone()), ("fallback", FALLBACK_FONT.into())]));
                }
                Err(Fail::NoFonts) => {
                    ui.colored_label(WARNING, tx.t("nat.fontsMissing"));
                }
                Err(Fail::Load(e)) => {
                    ui.colored_label(WARNING, tx.tv("text.fontLoadError", &[("e", e.clone())]));
                }
                Err(Fail::Pending) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(tx.t("text.fontLoading")).color(MUTED));
                    });
                }
                Ok(_) => {}
            }
            let n = traced.loops.len();
            let info = if n > 0 {
                format!("{} × {} mm · {}", fix1(traced.width), fix1(traced.height), tx.tv("text.contours", &[("n", n.to_string())]))
            } else {
                tx.t("text.empty")
            };
            ui.label(RichText::new(info).color(MUTED));
            let ready = res.is_ok();
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("dlg.insert")), ready, |_| {});
            if c {
                close = true;
            }
            if k {
                ok = true;
            }
        });
        if matches!(self.result.as_ref().map(|r| &r.1), Some(Err(Fail::Pending))) {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        if !open || close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.target = None;
            return None;
        }
        if !ok {
            return None;
        }
        // nur mit fertig gerechnetem Text der aktuellen Eingabe
        self.compute();
        let traced = match &self.result {
            Some((_, Ok((t, _)))) => t.clone(),
            _ => return None,
        };
        let p = self.p.clone().clamped();
        self.last = p.clone();
        self.target = None;
        Some(match target {
            Target::New(at) => Done { p, traced, replace: Vec::new(), at, mode: None, turn: None },
            Target::Edit { ids, at, mode, turn } => Done { p, traced, replace: ids, at, mode, turn },
        })
    }
}

fn fix1(v: f64) -> String {
    crate::jsmath::to_fixed(v, 1)
}

/// Vorschau wie paint() in txtw.rs: eingepasst, Y nach oben, Linien türkis
fn preview(p: &egui::Painter, rect: egui::Rect, t: &Traced) {
    p.rect_filled(rect, 6, Color32::from_rgb(0x12, 0x12, 0x16));
    if t.loops.is_empty() {
        return;
    }
    let pad = 14.0;
    let (w, h) = (t.width.max(1e-6), t.height.max(1e-6));
    let s = ((rect.width() as f64 - pad * 2.0) / w).min((rect.height() as f64 - pad * 2.0) / h);
    let ox = rect.min.x as f64 + (rect.width() as f64 - w * s) / 2.0;
    let oy = rect.min.y as f64 + (rect.height() as f64 + h * s) / 2.0;
    let stroke = Stroke::new(1.2, Color32::from_rgb(0x00, 0xff, 0xcc));
    for (i, l) in t.loops.iter().enumerate() {
        let pts: Vec<egui::Pos2> = l.iter().map(|q| egui::pos2((ox + q[0] * s) as f32, (oy - q[1] * s) as f32)).collect();
        if t.closed.get(i).copied().unwrap_or(true) && pts.len() > 2 {
            p.add(egui::Shape::closed_line(pts, stroke));
        } else if pts.len() > 1 {
            p.add(egui::Shape::line(pts, stroke));
        }
    }
}

/// eine Zeile der Schriftliste
enum Row {
    Head(String),
    Font(String),
    Note(String),
}

fn matches(name: &str, q: &str) -> bool {
    q.is_empty() || name.to_lowercase().contains(q)
}

/// Schriftliste mit Suche: mitgelieferte nach Art, dann Systemschriften (werden beim ersten Zeigen gesucht).
/// true = eine Schrift wurde gewählt
pub fn font_list(ui: &mut egui::Ui, tx: &Texts, id: &str, font: &mut String, search: &mut String, height: f32) -> bool {
    ui.horizontal(|ui| {
        if ui.small_button("↻").on_hover_text(tx.t("text.fontRefresh")).clicked() {
            fontlib::refresh_system();
        }
        ui.add(crate::theme::line(search).hint_text(tx.t("text.fontSearch")).desired_width(f32::INFINITY));
    });
    if fontlib::root().is_none() {
        ui.label(RichText::new(tx.t("nat.fontsMissing")).color(WARNING).small());
    }
    let q = search.trim().to_lowercase();
    let mut rows: Vec<Row> = Vec::new();
    let own = crate::userfonts::names();
    let favs = favourites(ui);
    let fav: Vec<String> = favs.into_iter().filter(|f| matches(f, &q) && known(f, &own)).collect();
    if !fav.is_empty() {
        rows.push(Row::Head(format!("★ {}", tx.t("ft.favs"))));
        rows.extend(fav.into_iter().map(Row::Font));
    }
    for cat in CATS {
        // gesucht wird auch nach der Art (wie fontpick.rs)
        let in_cat = matches(&tx.t(&format!("text.cat.{cat}")), &q);
        let list: Vec<&fontlib::Bundled> = fontlib::bundled().iter().filter(|b| b.cat == cat && (in_cat || matches(&b.family, &q))).collect();
        if !list.is_empty() {
            rows.push(Row::Head(tx.t(&format!("text.cat.{cat}"))));
            rows.extend(list.into_iter().map(|b| Row::Font(b.family.clone())));
        }
    }
    let own: Vec<String> = own.into_iter().filter(|f| matches(f, &q)).collect();
    if !own.is_empty() {
        rows.push(Row::Head(tx.t("text.fontCustom")));
        rows.extend(own.into_iter().map(Row::Font));
    }
    let before = rows.len();
    match fontlib::system(true) {
        SysList::Ready(l) => {
            let fams: Vec<String> = l.families.iter().filter(|f| matches(f, &q)).cloned().collect();
            if !fams.is_empty() {
                rows.push(Row::Head(tx.t("text.fontSystem")));
                rows.extend(fams.into_iter().map(Row::Font));
            }
        }
        _ => {
            rows.push(Row::Head(tx.t("text.fontSystem")));
            rows.push(Row::Note(tx.t("text.fontLoading")));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    if before == 0 && rows.iter().all(|r| !matches!(r, Row::Font(_))) {
        rows.insert(0, Row::Note(tx.t("text.fontNone")));
    }
    let mut picked = false;
    let row_h = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt(("font-list", id)).max_height(height).auto_shrink([false, true]).show_rows(ui, row_h, rows.len(), |ui, range| {
        for r in &rows[range] {
            match r {
                Row::Head(h) => {
                    ui.add_sized([ui.available_width(), row_h], egui::Label::new(RichText::new(h.as_str()).font(crate::theme::font(10.4, crate::theme::W::Semi)).color(MUTED)));
                }
                Row::Note(n) => {
                    ui.add_sized([ui.available_width(), row_h], egui::Label::new(RichText::new(n).color(MUTED)));
                }
                Row::Font(f) => {
                    let on = font.eq_ignore_ascii_case(f);
                    let resp = ui.add_sized([ui.available_width(), row_h], egui::Button::selectable(on, f.as_str()));
                    if resp.clicked() && !on {
                        *font = f.clone();
                        picked = true;
                    }
                }
            }
        }
    });
    font_file_row(ui, tx, id, font) || picked
}

/// Favoriten der Schriftprobe (cnc_craft_font_favs), alle 2 s neu gelesen
fn favourites(ui: &egui::Ui) -> Vec<String> {
    let key = egui::Id::unique("font-favs");
    let now = ui.input(|i| i.time);
    if let Some((t, l)) = ui.data(|d| d.get_temp::<(f64, Vec<String>)>(key)) {
        if now - t < 2.0 {
            return l;
        }
    }
    let l: Vec<String> = crate::settings::Settings::load()
        .json("cnc_craft_font_favs")
        .and_then(|v| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()))
        .unwrap_or_default();
    ui.data_mut(|d| d.insert_temp(key, (now, l.clone())));
    l
}

/// Schrift ist da: mitgeliefert, eigene oder im System
fn known(f: &str, own: &[String]) -> bool {
    let sys = || match fontlib::system(false) {
        SysList::Ready(l) => l.families.iter().any(|x| x == f),
        _ => false,
    };
    fontlib::find_bundled(f).is_some() || own.iter().any(|x| x == f) || sys()
}

/// Unter der Liste: eigene Schriftdatei laden (bleibt gespeichert, die erste neue ist danach gewählt) und der Hinweis dazu
fn font_file_row(ui: &mut egui::Ui, tx: &Texts, id: &str, font: &mut String) -> bool {
    let key = egui::Id::unique(("font-file-err", id));
    let mut got = false;
    if ui.button(tx.t("text.fontLoadFile")).clicked() {
        if let Some((names, _)) = crate::userfonts::choose_and_add(&tx.t("text.fontLoadFile"), &tx.t("text.fontFileFilter")) {
            match names.first() {
                Some(n) => {
                    *font = n.clone();
                    got = true;
                    ui.data_mut(|d| d.remove::<String>(key));
                }
                None => {
                    ui.data_mut(|d| d.insert_temp(key, tx.tv("text.fontLoadError", &[("e", "no-font".into())])));
                }
            }
        }
    }
    let err = ui.data(|d| d.get_temp::<String>(key));
    let col = if err.is_some() { WARNING } else { MUTED };
    ui.label(RichText::new(err.unwrap_or_else(|| tx.t("text.fontInstallHint"))).small().color(col));
    got
}

/// Schriftwahl als Aufklapp-Feld (Generatoren): Name, darunter Suche und Liste
pub fn font_combo(ui: &mut egui::Ui, tx: &Texts, id: &str, font: &mut String) -> bool {
    let mut picked = false;
    crate::controls::combo(("font-combo", id))
        .selected_text(font.clone())
        .width(crate::gens::form::COL)
        .height(360.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_min_width(240.0);
            let sid = egui::Id::unique(("font-combo-search", id));
            let mut search: String = ui.data_mut(|d| d.get_temp(sid)).unwrap_or_default();
            if font_list(ui, tx, id, font, &mut search, 260.0) {
                picked = true;
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(sid, search));
        });
    picked
}

/// Was ein geänderter Text vom alten behält: Werkzeug, Ebene, Tiefe und die übrigen Einstellungen seines ersten Buchstabens
const KEEP: [&str; 13] =
    ["toolId", "laserLayerId", "laserOverride", "plasmaCutId", "millingDepth", "source", "tabN", "tabLen", "tabH", "skinH", "skinCut", "skinFeed", "millStart"];

fn keep_settings(old: Option<&serde_json::Value>, new: &mut [serde_json::Value]) {
    let Some(old) = old else { return };
    for s in new.iter_mut() {
        for k in KEEP {
            if let Some(v) = old.get(k) {
                s[k] = v.clone();
            }
        }
    }
}

/// Teile, die zu DIESEM Text gehören: gleiche Gruppe und gleiche Text-Angaben. Liegt er mit anderen Teilen in einer Gruppe
/// (Schild mit Rahmen und Löchern), bleiben die beim Bearbeiten stehen. Ein Text ohne Gruppe ist nur er selbst
pub fn text_members<'a>(list: &'a [serde_json::Value], s: &'a serde_json::Value, gid: Option<&str>) -> Vec<&'a serde_json::Value> {
    match gid {
        Some(g) => list.iter().filter(|x| x.get("groupId").and_then(|v| v.as_str()) == Some(g) && x.get("textData") == s.get("textData")).collect(),
        None => vec![s],
    }
}
/// Neue Teile eines geänderten Textes: Lagen in der Gruppe noch andere Teile, gehören sie wieder dazu
pub fn back_in_group(list: &[serde_json::Value], old: &dyn Fn(&serde_json::Value) -> bool, new: &mut [serde_json::Value]) {
    let Some(g) = list.iter().find(|s| old(s)).and_then(|s| s.get("groupId")).filter(|g| g.as_str().is_some_and(|g| !g.is_empty())) else { return };
    if list.iter().any(|s| s.get("groupId") == Some(g) && !old(s)) {
        new.iter_mut().for_each(|s| s["groupId"] = g.clone());
    }
}

impl App {
    /// Klick mit dem Text-Werkzeug (Welt-Pixel): Fenster für einen neuen Text
    pub(crate) fn text_click(&mut self, at: [f64; 2]) {
        self.text.open_new(at);
    }

    /// Doppelklick auf Form `i`: ist sie ein Text, diesen bearbeiten
    pub(crate) fn text_edit(&mut self, i: usize) -> bool {
        self.text.open_edit(&self.project, i)
    }

    /// Fenster zeigen; „Einfügen“ = ein Rückgängig-Schritt (beim Bearbeiten alte Formen weg, neue dazu)
    pub(crate) fn text_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = self.text.ui(ctx, &self.tx) else { return };
        let mut shapes = d.shapes(&mut self.ed.seed);
        let remove: BTreeSet<usize> =
            self.project.shapes().iter().enumerate().filter(|(_, s)| s.get("id").and_then(|v| v.as_str()).is_some_and(|id| d.replace.iter().any(|r| r == id))).map(|(i, _)| i).collect();
        // ohne Linien (leerer Text) bleibt alles, wie es war
        if shapes.is_empty() {
            return;
        }
        keep_settings(remove.first().map(|&i| &self.project.shapes()[i]), &mut shapes);
        back_in_group(self.project.shapes(), &|s| s.get("id").and_then(|v| v.as_str()).is_some_and(|id| d.replace.iter().any(|r| r == id)), &mut shapes);
        self.ed.replace(&mut self.project, &remove, shapes);
        self.refresh(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::texts::LANGS;

    #[test]
    fn every_text_key_exists_in_every_language() {
        let mut keys: Vec<String> = [
            "text.title", "text.placeholder", "text.font", "text.height", "text.lineSpacing", "text.letterSpacing", "text.width", "text.widthTip", "text.bold",
            "text.italic", "text.alignLeft", "text.alignCenter", "text.alignRight", "text.contours", "text.empty", "text.fontMissing", "text.fontLoadError",
            "text.fontLoading", "text.fontSearch", "text.fontSystem", "text.fontNone", "dlg.cancel", "dlg.insert", "nat.fontsMissing", "tip.tool.text", "hint.text",
            "part.text", "ch.text", "orn.line2", "orn.line2Ph", "orn.textSize", "ch.inner",
        ]
        .map(String::from)
        .to_vec();
        keys.extend(CATS.iter().map(|c| format!("text.cat.{c}")));
        keys.extend(["engrave", "score"].iter().map(|k| format!("orn.inner.{k}")));
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }

    fn project_with_text() -> (Project, TextParams) {
        let mut p = Project::empty();
        let tp = TextParams { text: "Ab\nO".into(), font: "Lobster".into(), align: "center".into(), height_mm: 12.0, letter_spacing: 0.5, ..TextParams::default() };
        let (t, missing) = fontlib::trace(&tp, true).ok().unwrap();
        assert!(!missing);
        let mut seed = 5;
        let mut shapes = textshape::text_shapes(&tp, &t, 40.0, 60.0, None, &mut seed);
        shapes.insert(0, crate::edit::circle(&mut seed, 10.0, 10.0, 5.0));
        p.shapes_mut().extend(shapes);
        (p, tp)
    }

    #[test]
    fn saved_project_keeps_the_text_editable() {
        let (p, tp) = project_with_text();
        let again = Project::parse(&p.to_text()).ok().unwrap();
        assert_eq!(again.shapes().len(), p.shapes().len());
        let mut w = TextWin::default();
        assert!(!w.open_edit(&again, 0), "ein Kreis ist kein Text");
        assert!(w.open_edit(&again, 2));
        assert_eq!(w.p, tp);
        let Some(Target::Edit { ids, at, mode, turn: None }) = &w.target else { panic!() };
        assert_eq!(ids.len(), again.shapes().len() - 1);
        assert!((at[0] - 40.0).abs() < 1e-9 && (at[1] - 60.0).abs() < 1e-9, "{at:?}");
        assert_eq!(mode.as_deref(), Some("on-line"));
    }

    /// Ein Tippfehler wird verbessert: Werkzeug, Ebene und Tiefe bleiben
    #[test]
    fn an_edited_text_keeps_its_tool() {
        let old = serde_json::json!({ "id": "a", "toolId": "t7", "laserLayerId": "L2", "millingDepth": -4.5, "x": 9 });
        let mut new = vec![serde_json::json!({ "id": "n1", "millingDepth": -2, "x": 1 }), serde_json::json!({ "id": "n2" })];
        keep_settings(Some(&old), &mut new);
        for s in &new {
            assert_eq!((&s["toolId"], &s["laserLayerId"], &s["millingDepth"]), (&old["toolId"], &old["laserLayerId"], &old["millingDepth"]));
        }
        assert!(new[0]["id"] == "n1" && new[0]["x"] == 1);
    }

    /// Turned, mirrored and enlarged after inserting: a changed text lies the same way, with the size it has now
    #[test]
    fn a_turned_text_stays_turned() {
        let edit = |change: &dyn Fn(&mut serde_json::Value)| {
            let (mut p, _) = project_with_text();
            p.shapes_mut().remove(0);
            p.shapes_mut().iter_mut().for_each(change);
            let mut w = TextWin::default();
            assert!(w.open_edit(&p, 0));
            let Some(Target::Edit { at, turn, .. }) = w.target.clone() else { panic!() };
            let traced = fontlib::trace(&w.p, true).ok().unwrap().0;
            let new = Done { p: w.p.clone(), traced, replace: vec![], at, mode: None, turn }.shapes(&mut 9);
            let (a, b) = (shapes::group_bounds(p.shapes()).unwrap(), shapes::group_bounds(&new).unwrap());
            let off = (a.min_x - b.min_x).abs().max((a.min_y - b.min_y).abs()).max((a.max_x - b.max_x).abs()).max((a.max_y - b.max_y).abs());
            (off, w.p.height_mm, w.p.letter_spacing, turn.is_some())
        };
        let (off, h, _, turned) = edit(&|_| {});
        assert!(off < 1e-9 && h == 12.0 && !turned);
        for ang in [0.5, 1.5707963267948966, 3.0] {
            let (off, h, _, turned) = edit(&|s| shapes::rotate_shape(s, 30.0, 40.0, ang));
            assert!(off < 0.02 && h == 12.0 && turned, "{ang}: {off} {h}");
        }
        let (off, _, _, turned) = edit(&|s| shapes::scale_shape(s, 0.0, 0.0, -1.0, 1.0));
        assert!(off < 0.02 && turned, "{off}");
        let (off, h, l, turned) = edit(&|s| shapes::scale_shape(s, 5.0, 5.0, 2.5, 2.5));
        assert!(off < 0.5 && (h, l) == (30.0, 1.25) && !turned, "{off} {h} {l}");
        // stretched in one direction: no size fits, it starts from the old values as before
        let (_, h, _, turned) = edit(&|s| shapes::scale_shape(s, 0.0, 0.0, 2.0, 1.0));
        assert!(h == 12.0 && !turned);
    }

    #[test]
    fn editing_replaces_the_group_in_one_step() {
        let (mut p, _) = project_with_text();
        let n_old = p.shapes().len() - 1;
        let mut w = TextWin::default();
        assert!(w.open_edit(&p, 1));
        w.p.text = "O".into();
        let Some(Target::Edit { ids, at, mode, .. }) = w.target.clone() else { panic!() };
        let (t, _) = fontlib::trace(&w.p, true).ok().unwrap();
        let mut seed = 3;
        let new = textshape::text_shapes(&w.p, &t, at[0], at[1], mode.as_deref(), &mut seed);
        let n_new = new.len();
        assert!(n_new >= 1);
        let remove: BTreeSet<usize> = p.shapes().iter().enumerate().filter(|(_, s)| ids.iter().any(|i| s["id"] == i.as_str())).map(|(i, _)| i).collect();
        assert_eq!(remove.len(), n_old);
        let mut ed = Editor::new(1);
        ed.replace(&mut p, &remove, new);
        assert_eq!((p.shapes().len(), ed.steps().len()), (1 + n_new, 1));
        assert_eq!(p.shapes()[0]["type"], "circle");
        assert_eq!(ed.sel, (1..1 + n_new).collect());
        assert!(ed.undo(&mut p));
        assert_eq!(p.shapes().len(), n_old + 1);
    }

    /// A sign: text, frame and hole in one group. Changing the text leaves the others where they are, all in one group again
    #[test]
    fn a_text_in_a_group_leaves_the_other_parts() {
        let (mut p, _) = project_with_text();
        p.shapes_mut().iter_mut().for_each(|s| s["groupId"] = serde_json::json!("sign"));
        let mut w = TextWin::default();
        assert!(!w.open_edit(&p, 0), "the circle is still no text");
        assert!(w.open_edit(&p, 2));
        let Some(Target::Edit { ids, .. }) = w.target.clone() else { panic!() };
        assert_eq!(ids.len(), p.shapes().len() - 1);
        assert!(!ids.iter().any(|i| p.shapes()[0]["id"] == i.as_str()));
        let mut new = vec![serde_json::json!({ "id": "n", "groupId": "text-9" })];
        back_in_group(p.shapes(), &|s| s["id"].as_str().is_some_and(|id| ids.iter().any(|i| i == id)), &mut new);
        assert_eq!(new[0]["groupId"], "sign");
        // the text alone in its group: it gets a group of its own as before
        p.shapes_mut().remove(0);
        new[0]["groupId"] = serde_json::json!("text-9");
        back_in_group(p.shapes(), &|s| s["id"].as_str().is_some_and(|id| ids.iter().any(|i| i == id)), &mut new);
        assert_eq!(new[0]["groupId"], "text-9");
    }
}
