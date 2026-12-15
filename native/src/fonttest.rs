//! SCHRIFTEN (Extras → „Schriften“) im Probestück – wie font_tester_open in src-ui/fonth.rs (Fenster src-ui/font.rs):
//! der eigene Text in jeder Schrift, Filter (Favoriten, Art, Herkunft, polnische Buchstaben), Favoriten, Spalten, Größe,
//! gefüllt/Umriss und „Passt der Fräser?“ (größter Fräser über calcops.rs wie die App, gemessen an den Umrissen der
//! Schrift statt an einem Browser-Bild). Ein Klick nimmt die Schrift für den nächsten neuen Text. Nichts geht an die Maschine.
//! Eigene Schriftdateien („Eigene Schriften“, Löschen an der Kachel) über userfonts.rs im Ordner des Probestücks.
use crate::fontlib::{self, SysList};
use crate::textshape::{TextParams, Traced, SINGLE_LINE_FONT};
use crate::texts::Texts;
use crate::theme::{MUTED, TEXT, WARNING};
use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const KEY: &str = "cnc_craft_font_test";
/// FAV_KEY in src/editor/fonts.ts
pub const FAV_KEY: &str = "cnc_craft_font_favs";
const CATS: [&str; 7] = ["sans", "serif", "script", "stencil", "display", "mono", "single"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub text: String,
    pub cols: f64,
    pub size: f64,
    pub filled: bool,
    pub cat: String,
    pub src: String,
    pub show: String,
    pub pl: bool,
    pub fit: bool,
    pub d: f64,
    pub h: f64,
}

/// gemerkte Einstellungen, sonst Standard (load_opts in fonth.rs); tools = Werkzeugliste der App
pub fn load_opts(raw: Option<&str>, tools: &[Value], sample: &str) -> Opts {
    let saved: Value = raw.filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str(r).ok()).filter(|v: &Value| !v.is_null() && v != &json!(false)).unwrap_or(json!({}));
    let mut dias: Vec<f64> = vec![];
    for x in tools {
        if matches!(x["type"].as_str(), Some("endmill" | "ball" | "bullnose")) {
            let d = crate::jobtext::js_number(x.get("diameter"));
            if d > 0.0 && !dias.contains(&d) {
                dias.push(d);
            }
        }
    }
    dias.sort_by(f64::total_cmp);
    let n = |k: &str| crate::jobtext::js_number(saved.get(k));
    let num_or = |k: &str, def: f64| {
        let v = n(k);
        if v.is_nan() || v == 0.0 {
            def
        } else {
            v
        }
    };
    let text = saved.get("text").filter(|v| crate::shapes::truthy(Some(v))).map(crate::jobtext::js_string).unwrap_or_else(|| sample.to_string());
    Opts {
        text,
        cols: 6f64.min(1f64.max(num_or("cols", 2.0))),
        size: 90f64.min(14f64.max(num_or("size", 34.0))),
        filled: saved.get("filled") != Some(&Value::Bool(false)),
        cat: String::new(),
        src: String::new(),
        show: "all".into(),
        pl: false,
        fit: false,
        d: if n("d") > 0.0 { n("d") } else { dias.first().copied().unwrap_or(3.0) },
        h: if n("h") > 0.0 { n("h") } else { 30.0 },
    }
}

/// was gemerkt wird (keep_opts)
pub fn stored(o: &Opts) -> String {
    json!({ "text": o.text, "cols": o.cols, "size": o.size, "filled": o.filled, "d": o.d, "h": o.h }).to_string()
}

/// Favoriten (fontFavs: nur Texte, höchstens 500)
pub fn favs(raw: Option<&str>) -> Vec<String> {
    raw.and_then(|r| serde_json::from_str::<Value>(r).ok())
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).take(500).collect())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub family: String,
    pub source: &'static str,
    pub cat: Option<String>,
    pub no_pl: bool,
}

/// alle Schriften: eigene, mitgelieferte, System (jede nur einmal)
pub fn entries(custom: &[String], sys: &[String]) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for f in custom {
        if !out.iter().any(|x| &x.family == f) {
            out.push(Entry { family: f.clone(), source: "custom", cat: None, no_pl: false });
        }
    }
    let table = crate::fonttable::bundled().unwrap_or_default();
    for b in table.as_array().into_iter().flatten() {
        let Some(f) = b["family"].as_str() else { continue };
        if !out.iter().any(|x| x.family == f) {
            out.push(Entry { family: f.into(), source: "bundled", cat: b["cat"].as_str().map(String::from), no_pl: b["noPl"] == true });
        }
    }
    for f in sys {
        if !out.iter().any(|x| &x.family == f) {
            out.push(Entry { family: f.clone(), source: "system", cat: None, no_pl: false });
        }
    }
    out
}

/// Passt die Schrift zu den Filtern? skip = dieser Filter zählt nicht (für die Zahlen an den Knöpfen)
pub fn matches(o: &Opts, q: &str, e: &Entry, favs: &[String], skip: &str) -> bool {
    (q.is_empty() || e.family.to_lowercase().contains(q))
        && (skip == "show" || o.show != "fav" || favs.contains(&e.family))
        && (skip == "cat" || o.cat.is_empty() || e.cat.as_deref() == Some(o.cat.as_str()))
        && (skip == "src" || o.src.is_empty() || e.source == o.src)
        && (!o.pl || (e.source == "bundled" && !e.no_pl))
}

/// Text des Musters für die Messung (measure in fonth.rs: Leerraum zusammen, höchstens 14 Zeichen)
pub fn sample_of(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // slice(0, 14) zählt UTF-16-Einheiten wie JavaScript
    let s = String::from_utf16_lossy(&t.encode_utf16().take(14).collect::<Vec<u16>>());
    if s.is_empty() {
        "Hamburg".into()
    } else {
        s
    }
}

/// Umrisse gerade-ungerade in eine Maske (1 = Fläche); k = Pixel je Einheit, Rand pad
pub fn mask_of(t: &Traced, k: f64, pad: f64) -> (Vec<u8>, usize, usize) {
    let w = ((t.width * k + 2.0 * pad).ceil() as usize).clamp(1, 2400);
    let h = ((t.height * k + 2.0 * pad).ceil() as usize).max(1);
    let mut m = vec![0u8; w * h];
    let (x0, y0) = t.loops.iter().flatten().fold((f64::INFINITY, f64::INFINITY), |a, q| (a.0.min(q[0]), a.1.min(q[1])));
    for row in 0..h {
        let y = row as f64 + 0.5;
        let mut xs: Vec<f64> = vec![];
        for (i, l) in t.loops.iter().enumerate() {
            if !t.closed.get(i).copied().unwrap_or(true) || l.len() < 3 {
                continue;
            }
            for j in 0..l.len() {
                let (a, b) = (l[j], l[(j + 1) % l.len()]);
                let (ay, by) = ((a[1] - y0) * k + pad, (b[1] - y0) * k + pad);
                if (ay <= y) != (by <= y) {
                    let ax = (a[0] - x0) * k + pad;
                    let bx = (b[0] - x0) * k + pad;
                    xs.push(ax + (y - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for c in xs.chunks(2) {
            if let [a, b] = c {
                let (s, e) = ((a + 0.5).floor().max(0.0) as usize, ((b - 0.5).ceil().max(0.0) as usize).min(w.saturating_sub(1)));
                for x in s..=e.min(w - 1) {
                    if (x as f64 + 0.5) >= *a && (x as f64 + 0.5) <= *b {
                        m[row * w + x] = 1;
                    }
                }
            }
        }
    }
    (m, w, h)
}

/// Messung einer Schrift: (Fräser-Ø in Pixeln, Großbuchstaben-Höhe in Pixeln); None = Einzellinie oder nicht messbar
fn measure(family: &str, sample: &str) -> Option<(f64, f64)> {
    if family == SINGLE_LINE_FONT {
        return None;
    }
    // Großbuchstaben 105 px hoch (wie 150 px Schriftgröße im Fenster der App)
    let cap = 105.0;
    let p = TextParams { text: sample.into(), font: family.into(), height_mm: cap, ..TextParams::default() };
    let (t, missing) = fontlib::trace(&p, false).ok()?;
    if missing || t.loops.is_empty() {
        return None;
    }
    let (m, w, h) = mask_of(&t, 1.0, 75.0);
    // den größten Fräser sucht calcops.rs wie in der App
    let tool = crate::calcops::largest_tool(&m, w, h, 0.93);
    (tool > 0.0).then_some((tool, cap))
}

enum Fit {
    Single,
    From(f64),
    Unknown,
}

pub struct FontTest {
    pub o: Opts,
    search: String,
    favs: Vec<String>,
    saved: String,
    /// Umrisse je (Schrift, Text); None = nicht lesbar
    traced: HashMap<(String, String), Option<Traced>>,
    /// Messung je (Schrift, Muster)
    fit: HashMap<(String, String), Option<(f64, f64)>>,
    /// Frage „eigene Schrift löschen?“
    ask_remove: Option<String>,
}

pub enum Act {
    None,
    Close,
    Pick(String),
    Log(String),
}

fn fmt_num(v: f64) -> String {
    crate::jsmath::js_num(v)
}

impl FontTest {
    pub fn new(o: Opts, favs: Vec<String>) -> FontTest {
        let saved = stored(&o);
        FontTest { o, search: String::new(), favs, saved, traced: HashMap::new(), fit: HashMap::new(), ask_remove: None }
    }

    fn sys() -> Option<Vec<String>> {
        match fontlib::system(true) {
            SysList::Ready(l) => {
                let mut v = l.families.clone();
                v.sort_by_key(|a| a.to_lowercase());
                Some(v)
            }
            _ => None,
        }
    }

    fn fit_of(&mut self, family: &str, budget: &mut usize) -> Option<Fit> {
        if family == SINGLE_LINE_FONT {
            return Some(Fit::Single);
        }
        let key = (family.to_string(), sample_of(&self.o.text));
        if !self.fit.contains_key(&key) {
            if *budget == 0 {
                return None;
            }
            *budget -= 1;
            let m = measure(family, &key.1);
            self.fit.insert(key.clone(), m);
        }
        Some(match self.fit[&key] {
            Some((tool, cap)) => Fit::From(crate::calcops::min_height(self.o.d, tool, cap)),
            None => Fit::Unknown,
        })
    }

    /// Zeichnet die Kachel-Vorschau; budget = höchstens so viele neue Schriften je Bild
    fn tile_preview(&mut self, ui: &mut egui::Ui, family: &str, width: f32, budget: &mut usize) {
        let size = self.o.size as f32;
        let hgt = size * 1.6;
        let (rect, _) = ui.allocate_exact_size(vec2(width, hgt), Sense::hover());
        let key = (family.to_string(), if self.o.text.trim().is_empty() { " ".to_string() } else { self.o.text.clone() });
        if !self.traced.contains_key(&key) {
            if *budget == 0 {
                ui.ctx().request_repaint();
                return;
            }
            *budget -= 1;
            let p = TextParams { text: key.1.clone(), font: family.into(), height_mm: 10.0, ..TextParams::default() };
            match fontlib::trace(&p, false) {
                Ok((t, _)) => {
                    self.traced.insert(key.clone(), Some(t));
                }
                Err(fontlib::Fail::Pending) => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    return;
                }
                Err(_) => {
                    self.traced.insert(key.clone(), None);
                }
            }
        }
        let Some(Some(t)) = self.traced.get(&key) else { return };
        if t.loops.is_empty() {
            return;
        }
        // Großbuchstaben ≈ 0,7 der Schriftgröße; zu breit: verkleinern
        let k = ((size as f64 * 0.7) / 10.0).min((width as f64 - 8.0) / t.width.max(1e-6));
        let ox = rect.min.x as f64 + 4.0;
        let oy = rect.min.y as f64 + (hgt as f64 + t.height * k) / 2.0;
        let p = ui.painter_at(rect);
        let col = Color32::from_rgb(0xe8, 0xe8, 0xee);
        let rings: Vec<Vec<egui::Pos2>> = t.loops.iter().map(|l| l.iter().map(|q| pos2((ox + q[0] * k) as f32, (oy - q[1] * k) as f32)).collect()).collect();
        let all_closed = t.closed.iter().all(|c| *c);
        if self.o.filled && all_closed {
            let r: Vec<Vec<(f32, f32)>> = rings.iter().map(|l| l.iter().map(|q| (q.x, q.y)).collect()).collect();
            crate::decowin::fill_evenodd(&p, &r, col);
        } else {
            for (i, l) in rings.into_iter().enumerate() {
                if t.closed.get(i).copied().unwrap_or(true) && l.len() > 2 {
                    p.add(egui::Shape::closed_line(l, egui::Stroke::new(1.0, col)));
                } else if l.len() > 1 {
                    p.add(egui::Shape::line(l, egui::Stroke::new(1.0, col)));
                }
            }
        }
    }

    /// eigene Schriftdateien wählen und aufnehmen (add_fonts in src-ui/fonth.rs); Meldung fürs Protokoll
    fn add_fonts(&mut self, tx: &Texts) -> Option<String> {
        let files = crate::filedlg::FileDialog::new().set_title(tx.t("ft.add")).add_filter(tx.t("text.fontFileFilter"), &["ttf", "otf", "woff", "woff2", "zip", "TTF", "OTF", "WOFF", "WOFF2", "ZIP"]).pick_files()?;
        let mut read: Vec<(String, Vec<u8>)> = vec![];
        let mut unreadable = 0;
        for p in files {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match std::fs::metadata(&p).ok().filter(|m| m.len() as usize <= crate::user_fonts::MAX_BYTES * 10).and_then(|_| std::fs::read(&p).ok()) {
                Some(d) => read.push((name, d)),
                None => unreadable += 1,
            }
        }
        let (names, bad) = crate::userfonts::add_files(read);
        let bad = bad + unreadable;
        if !names.is_empty() {
            self.o.src = "custom".into();
            self.o.cat = String::new();
            self.o.show = "all".into();
            self.search.clear();
        }
        let mut m = tx.tv("ft.added", &[("n", names.len().to_string())]);
        if bad > 0 {
            m += &format!(" {}", tx.tv("ft.addedBad", &[("n", bad.to_string())]));
        }
        Some(m)
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let mut act = Act::None;
        let mut open = true;
        let sys = Self::sys();
        let custom = crate::userfonts::names();
        let list = entries(&custom, sys.as_deref().unwrap_or(&[]));
        let q = self.search.trim().to_lowercase();
        let mut budget = 4usize;
        egui::Window::new(tx.t("ft.title")).id(egui::Id::unique("native-font-test")).open(&mut open).collapsible(false).resizable(true).default_size([820.0, 640.0]).show(ctx, |ui| {
            ui.label(RichText::new(tx.t("ft.desc")).color(MUTED));
            ui.horizontal(|ui| {
                ui.label(tx.t("ft.sampleLabel"));
                ui.add(egui::TextEdit::singleline(&mut self.o.text).char_limit(60).desired_width(260.0));
                ui.label(tx.t("ft.cols"));
                ui.add(egui::DragValue::new(&mut self.o.cols).range(1.0..=6.0).speed(0.05).max_decimals(0));
                ui.label(tx.t("ft.size"));
                ui.add(egui::DragValue::new(&mut self.o.size).range(14.0..=90.0).speed(0.5).max_decimals(0));
                ui.checkbox(&mut self.o.filled, tx.t("ft.filled"));
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tx.t("text.fontSearch")).desired_width(200.0));
                ui.checkbox(&mut self.o.pl, tx.t("ft.polish"));
                if ui.button(format!("+ {}", tx.t("ft.add"))).on_hover_text(tx.t("ft.addTip")).clicked() {
                    if let Some(m) = self.add_fonts(tx) {
                        act = Act::Log(m);
                    }
                }
            });
            if let Some(f) = self.ask_remove.clone() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tx.tv("ft.confirmRemove", &[("font", f.clone())])).color(WARNING));
                    if ui.button(tx.t("lathe.remove")).clicked() {
                        self.ask_remove = None;
                        if let Err(e) = crate::userfonts::remove(&f) {
                            act = Act::Log(format!("{} {e}", tx.t("log.error")));
                        }
                        self.traced.retain(|k, _| k.0 != f);
                        self.fit.retain(|k, _| k.0 != f);
                    }
                    if ui.button(tx.t("dlg.cancel")).clicked() {
                        self.ask_remove = None;
                    }
                });
            }
            // Filterknöpfe mit Anzahl (leere fallen weg, außer „alle“, Favoriten und der gewählte)
            let base = |skip: &str, o: &Opts, favs: &[String]| -> Vec<Entry> { list.iter().filter(|e| matches(o, &q, e, favs, skip)).cloned().collect() };
            let (s0, c0, r0) = (base("show", &self.o, &self.favs), base("cat", &self.o, &self.favs), base("src", &self.o, &self.favs));
            let row = |ui: &mut egui::Ui, title: String, cur: &mut String, items: Vec<(String, String, usize)>| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(title).color(MUTED));
                    for (v, label, n) in items {
                        if n == 0 && !v.is_empty() && v != "fav" && *cur != v {
                            continue;
                        }
                        if ui.selectable_label(*cur == v, format!("{label} {n}")).clicked() {
                            *cur = v;
                        }
                    }
                });
            };
            let fav_n = s0.iter().filter(|e| self.favs.contains(&e.family)).count();
            row(ui, tx.t("ft.show"), &mut self.o.show, vec![("all".into(), tx.t("ft.all"), s0.len()), ("fav".into(), tx.t("ft.favs"), fav_n)]);
            let mut cats = vec![(String::new(), tx.t("ft.all"), c0.len())];
            for c in CATS {
                cats.push((c.into(), tx.t(&format!("text.cat.{c}")), c0.iter().filter(|e| e.cat.as_deref() == Some(c)).count()));
            }
            row(ui, tx.t("ft.kind"), &mut self.o.cat, cats);
            let srcs = vec![
                (String::new(), tx.t("ft.all"), r0.len()),
                ("bundled".into(), tx.t("text.fontBundled"), r0.iter().filter(|e| e.source == "bundled").count()),
                ("custom".into(), tx.t("text.fontCustom"), r0.iter().filter(|e| e.source == "custom").count()),
                ("system".into(), tx.t("text.fontSystem"), r0.iter().filter(|e| e.source == "system").count()),
            ];
            row(ui, tx.t("ft.source"), &mut self.o.src, srcs);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("ft.fitTitle")).color(MUTED));
                ui.checkbox(&mut self.o.fit, tx.t("ft.fitOnly")).on_hover_text(tx.t("ft.fitTip"));
                {
                    ui.label(tx.t("ft.fitD"));
                    let mut d = self.o.d;
                    if ui.add(crate::calcnum::dv(egui::DragValue::new(&mut d)).speed(0.1).max_decimals(2).suffix(" mm")).changed() && d > 0.0 {
                        self.o.d = d;
                    }
                    ui.label(tx.t("ft.fitH"));
                    let mut h = self.o.h;
                    if ui.add(crate::calcnum::dv(egui::DragValue::new(&mut h)).speed(0.5).max_decimals(1).suffix(" mm")).changed() && h > 0.0 {
                        self.o.h = h;
                    }
                }
            });
            if fontlib::root().is_none() {
                ui.label(RichText::new(tx.t("nat.fontsMissing")).color(WARNING).small());
            }
            if sys.is_none() {
                ui.label(RichText::new(tx.t("text.fontLoading")).color(MUTED).small());
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            let mut shown: Vec<Entry> = list.iter().filter(|e| matches(&self.o, &q, e, &self.favs, "")).cloned().collect();
            // „Passt der Fräser?“: nur, was passt (gemessene Schriften, die nicht passen, fallen weg)
            let mut fits: HashMap<String, Fit> = HashMap::new();
            if self.o.fit {
                let mut keep = vec![];
                for e in shown {
                    match self.fit_of(&e.family, &mut budget) {
                        Some(Fit::From(h)) if h > self.o.h => {}
                        // nicht messbar: fällt wie in der App weg (Mindesthöhe unendlich)
                        Some(Fit::Unknown) => {}
                        Some(f) => {
                            fits.insert(e.family.clone(), f);
                            keep.push(e);
                        }
                        None => keep.push(e),
                    }
                }
                if budget == 0 {
                    ctx.request_repaint();
                }
                shown = keep;
            }
            ui.label(RichText::new(tx.tv("ft.count", &[("n", shown.len().to_string())])).color(TEXT));
            ui.separator();
            let cols = self.o.cols.round().clamp(1.0, 6.0) as usize;
            let gap = 8.0;
            let tile_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).max(80.0);
            let row_h = self.o.size as f32 * 1.6 + 46.0;
            let rows = shown.len().div_ceil(cols);
            egui::ScrollArea::vertical().id_salt("ft-grid").auto_shrink([false, false]).max_height(ui.available_height() - 40.0).show_rows(ui, row_h, rows, |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        for e in shown.iter().skip(r * cols).take(cols) {
                            ui.allocate_ui_with_layout(vec2(tile_w, row_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(tile_w);
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(tile_w - 14.0);
                                    ui.horizontal(|ui| {
                                        let fav = self.favs.contains(&e.family);
                                        if ui.small_button(if fav { "✓" } else { "+" }).clicked() {
                                            if fav {
                                                self.favs.retain(|f| f != &e.family);
                                            } else {
                                                self.favs.push(e.family.clone());
                                            }
                                            let mut st = crate::natstore::Store::load();
                                            st.set(FAV_KEY, json!(self.favs).to_string());
                                            let _ = st.save();
                                        }
                                        let name = crate::simtab::clean_line(&e.family);
                                        if ui.add(egui::Label::new(RichText::new(name).strong().color(TEXT)).sense(Sense::click())).on_hover_text(tx.t("ft.desc")).clicked() {
                                            act = Act::Pick(e.family.clone());
                                        }
                                        if e.source == "custom" && crate::userfonts::find(&e.family).is_some() && ui.small_button("×").on_hover_text(tx.t("lathe.remove")).clicked() {
                                            self.ask_remove = Some(e.family.clone());
                                        }
                                    });
                                    let sub = match e.source {
                                        "bundled" => tx.t(&format!("text.cat.{}", e.cat.clone().unwrap_or_default())),
                                        "custom" => tx.t("text.fontCustom"),
                                        _ => tx.t("text.fontSystem"),
                                    };
                                    ui.label(RichText::new(sub).small().color(MUTED));
                                    let resp = ui.scope(|ui| self.tile_preview(ui, &e.family, tile_w - 14.0, &mut budget)).response.interact(Sense::click());
                                    if resp.clicked() {
                                        act = Act::Pick(e.family.clone());
                                    }
                                    match fits.get(&e.family) {
                                        Some(Fit::Single) => {
                                            ui.label(RichText::new(tx.t("ft.fitSingle")).small().color(Color32::from_rgb(0x69, 0xdb, 0x7c)));
                                        }
                                        Some(Fit::From(h)) => {
                                            let hs = if *h < 10.0 { crate::jsmath::to_fixed(*h, 1) } else { fmt_num(h.ceil()) };
                                            ui.label(RichText::new(tx.tv("ft.fitFrom", &[("d", fmt_num(self.o.d)), ("h", hs)])).small().color(Color32::from_rgb(0x69, 0xdb, 0x7c)));
                                        }
                                        _ => {}
                                    }
                                });
                            });
                            ui.add_space(gap);
                        }
                    });
                }
            });
            ui.label(RichText::new(tx.t("ft.licHint")).small().color(MUTED));
        });
        let s = stored(&self.o);
        if s != self.saved {
            let mut st = crate::natstore::Store::load();
            st.set(KEY, s.clone());
            let _ = st.save();
            self.saved = s;
        }
        if !open {
            act = Act::Close;
        }
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_and_filters_like_the_app() {
        let tools = vec![json!({ "type": "ball", "diameter": 6 }), json!({ "type": "endmill", "diameter": 3 }), json!({ "type": "vbit", "diameter": 1 })];
        let o = load_opts(None, &tools, "Andy");
        assert_eq!((o.text.as_str(), o.cols, o.size, o.filled, o.d, o.h), ("Andy", 2.0, 34.0, true, 3.0, 30.0));
        let o = load_opts(Some(r#"{"text":"","cols":9,"size":"5","filled":false,"d":2.5,"h":0}"#), &[], "S");
        assert_eq!((o.text.as_str(), o.cols, o.size, o.filled, o.d, o.h), ("S", 6.0, 14.0, false, 2.5, 30.0));
        assert_eq!(favs(Some(r#"["A",3,"B"]"#)), vec!["A".to_string(), "B".to_string()]);
        let e = Entry { family: "Lobster".into(), source: "bundled", cat: Some("script".into()), no_pl: true };
        let mut o = load_opts(None, &[], "x");
        assert!(matches(&o, "lob", &e, &[], ""));
        o.pl = true;
        assert!(!matches(&o, "", &e, &[], ""));
        o.pl = false;
        o.show = "fav".into();
        assert!(!matches(&o, "", &e, &[], ""));
        assert!(matches(&o, "", &e, &["Lobster".into()], ""));
        assert!(matches(&o, "", &e, &[], "show"));
        assert_eq!(sample_of("  Andy's   Workshop and more  "), "Andy's Worksho");
        assert_eq!(sample_of("   "), "Hamburg");
    }

    #[test]
    fn mask_fills_inside_and_leaves_holes() {
        let sq = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
        let t = Traced { loops: vec![sq(0.0, 10.0), sq(3.0, 7.0)], holes: vec![false, true], closed: vec![true, true], width: 10.0, height: 10.0 };
        let (m, w, h) = mask_of(&t, 1.0, 0.0);
        assert_eq!((w, h), (10, 10));
        assert_eq!(m.iter().filter(|&&v| v == 1).count(), 100 - 16);
        assert_eq!(m[5 * w + 5], 0);
        assert_eq!(m[w + 1], 1);
    }
}
