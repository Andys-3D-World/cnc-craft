//! HANDBUCH IM PROGRAMM: Seiten zum Nachlesen mit Suche (Knopf „?“ oben rechts, F1, Befehlssuche „Handbuch“).
//! Die Seiten stehen in den Sprachdateien als `hb.<seite>.title` und `hb.<seite>.body`. Einfache Schreibweise im Text:
//! `## Überschrift`, `- Aufzählung`, `1. Schritt`, `**fett**`, leere Zeile = neuer Absatz, `![name]` = Bild (hbpics.rs),
//! `[[schlüssel]]` = Name aus dem Programm, `{{schlüssel}}` = Text aus dem Programm. Suchen wie die Befehlssuche:
//! Kleinschreibung ohne Akzente, alle Wörter müssen vorkommen, Treffer im Titel zählen mehr. Kapitel: hbpages.rs.
use crate::cmdsearch::{fold_text, label_of};
use crate::hbpages::{self, CHAPTERS};
use crate::hbpics::{marker, Pics};
use crate::imgwin::no_icons;
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BG_INPUT, BORDER, MUTED, TEXT, W};
use crate::shell::Page;
use crate::App;
use eframe::egui::{self, text::LayoutJob, vec2, Align, Color32, Key, Layout, Modifiers, TextFormat};

#[derive(Default)]
pub struct Handbook {
    pub open: bool,
    pub(crate) page: usize,
    query: String,
    /// beim nächsten Bild das Suchfeld wählen
    focus: bool,
    /// Kapitel, die von Hand aufgeklappt sind (das Kapitel der offenen Seite ist es immer)
    unfolded: Vec<usize>,
    /// Liste zur offenen Seite rollen
    scroll: bool,
    /// fertige Texte: Sprache, Seiten (Titel, Text)
    texts: Option<(String, Vec<(String, String)>)>,
    pics: Pics,
    /// Bild vom Programm, das gerade groß gezeigt wird
    big: Option<String>,
    /// Seite so weit nach unten gerollt (nur für Bilder, lookscene.rs)
    pub(crate) down: Option<f32>,
}

/// Name eines Knopfs oder Felds, wie er im Programm steht: ohne Symbole, Doppelpunkt und „…“. Von einem Hinweis der
/// Leiste („Name: Erklärung (Taste)“) nur der Name.
pub fn name_text(tx: &Texts, key: &str) -> String {
    let t = tx.t(key);
    let t = if key.starts_with("tip.") || key.starts_with("fly.") { label_of(&t).0 } else { t };
    no_icons(&t).trim_end_matches([':', '…', ' ']).trim_end_matches("...").to_string()
}
/// Name im Satz: ohne Klammer am Ende („Schnittspalt / Kerf (mm)“) und ohne Zusatz („Aufhängung: Schraubenkopf Ø (0 = keine)“)
fn short_name(tx: &Texts, key: &str) -> String {
    let n = name_text(tx, key);
    let n = match n.find(" (") {
        Some(i) if i > 2 && n.ends_with(')') => &n[..i],
        _ => &n,
    };
    n.split(": ").next().unwrap_or(n).trim_end_matches([' ', ':', 'Ø']).to_string()
}
/// `[[schlüssel]]` wird der Name aus dem Programm (fett), `{{schlüssel}}` der ganze Text dahinter. So stimmen die Namen in
/// jeder Sprache immer mit den Knöpfen überein.
fn fill_in(tx: &Texts, body: &str) -> String {
    let mut out = String::with_capacity(body.len() + 200);
    let mut rest = body;
    loop {
        let next = ["[[", "{{"].iter().filter_map(|m| rest.find(m).map(|i| (i, *m))).min();
        let Some((i, m)) = next else { break };
        let end = if m == "[[" { "]]" } else { "}}" };
        let Some(j) = rest[i..].find(end) else { break };
        let key = &rest[i + 2..i + j];
        out.push_str(&rest[..i]);
        if m == "[[" {
            out.push_str("**");
            out.push_str(&short_name(tx, key));
            out.push_str("**");
        } else {
            // Pfeile zwischen zwei Namen („Auftrag → Material“) bleiben, Zeichen vor einem Text nicht
            let parts: Vec<String> = tx.t(key).split('→').map(no_icons).filter(|p| !p.is_empty()).collect();
            out.push_str(&parts.join(" → "));
        }
        rest = &rest[i + j + 2..];
    }
    out.push_str(rest);
    out
}

/// Ein Treffer: Seite, Punkte, Ausschnitt um die erste Fundstelle
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub score: usize,
    pub snippet: String,
}

/// Markierungen (`## `, `- `, `> `, `**`) für Suche und Ausschnitt entfernen
fn plain(body: &str) -> String {
    body.lines().filter(|l| marker(l).is_none()).map(|l| l.trim_start_matches("## ").trim_start_matches("- ").trim_start_matches("> ").replace("**", "")).collect::<Vec<_>>().join(" ")
}

/// Alle Wörter der Suche müssen im Titel oder im Text vorkommen. Sortiert: meiste Punkte zuerst, sonst Reihenfolge der Seiten
pub fn search(pages: &[(String, String)], query: &str) -> Vec<Hit> {
    let words: Vec<String> = fold_text(query).split_whitespace().map(String::from).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (k, (title, body)) in pages.iter().enumerate() {
        let (t, text) = (fold_text(title), plain(body));
        let b = fold_text(&text);
        if !words.iter().all(|w| t.contains(w.as_str()) || b.contains(w.as_str())) {
            continue;
        }
        let score = words.iter().map(|w| t.matches(w.as_str()).count() * 10 + b.matches(w.as_str()).count()).sum();
        hits.push(Hit { page: k, score, snippet: snippet(&text, &b, &words) });
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.page.cmp(&b.page)));
    hits
}

/// etwa 90 Zeichen um die erste Fundstelle im Text (Zeichen, nicht Bytes: gefaltet und original haben gleich viele,
/// außer bei ß – dann einfach vom Anfang)
fn snippet(text: &str, folded: &str, words: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let fchars: Vec<char> = folded.chars().collect();
    let first = words.iter().filter_map(|w| folded.find(w.as_str()).map(|b| folded[..b].chars().count())).min();
    let at = match first {
        Some(c) if fchars.len() == chars.len() => c,
        _ => 0,
    };
    let from = at.saturating_sub(30);
    let to = (from + 90).min(chars.len());
    let mut s: String = chars[from..to].iter().collect();
    if from > 0 {
        s = format!("…{}", s.trim_start());
    }
    if to < chars.len() {
        s = format!("{}…", s.trim_end());
    }
    s
}

/// Eine Zeile mit **fett** als Text mit zwei Schriften
fn rich(line: &str, size: f32, col: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (k, part) in line.split("**").enumerate() {
        if part.is_empty() {
            continue;
        }
        let w = if k % 2 == 1 { W::Bold } else { W::Regular };
        job.append(part, 0.0, TextFormat { font_id: theme::font(size, w), color: if k % 2 == 1 { TEXT } else { col }, ..Default::default() });
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

/// Zeile „3. Text“: Nummer und Rest
fn step(line: &str) -> Option<(&str, &str)> {
    let (n, rest) = line.split_once(". ")?;
    (!n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())).then_some((n, rest))
}

/// Text einer Seite zeigen (in einer Spalte von oben nach unten); zurück kommt ein angeklicktes Bild
fn show_body(ui: &mut egui::Ui, tx: &Texts, pics: &mut Pics, body: &str, w: f32) -> Option<String> {
    let col = TEXT.gamma_multiply(0.88);
    let mut hit = None;
    for block in body.split("\n\n") {
        for line in block.lines() {
            let line = line.trim_end();
            if let Some(name) = marker(line) {
                if pics.show(ui, tx, name, w) {
                    hit = Some(name.to_string());
                }
            } else if let Some(h) = line.strip_prefix("## ") {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(h.replace("**", "")).font(theme::font(13.5, W::Bold)).color(TEXT));
                ui.add_space(2.0);
            } else if let Some((mark, b)) = line.strip_prefix("- ").map(|b| ("•", b)).or_else(|| step(line)) {
                ui.horizontal_top(|ui| {
                    ui.add_space(4.0);
                    // Nummern stehen in einer Spalte untereinander
                    let slot = if mark == "•" { 8.0 } else { 16.0 };
                    let (r, _) = ui.allocate_exact_size(vec2(slot, 16.0), egui::Sense::hover());
                    ui.painter().text(egui::pos2(r.max.x, r.min.y), egui::Align2::RIGHT_TOP, mark, theme::font(12.0, W::Bold), ACCENT);
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(rich(b, 11.6, col)).wrap());
                });
                ui.add_space(2.0);
            } else if let Some(b) = line.strip_prefix("> ") {
                // Hinweis: Strich links daneben
                let r = ui.horizontal_top(|ui| {
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(rich(b, 11.6, col)).wrap());
                });
                let r = r.response.rect;
                ui.painter().rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + 3.0, r.max.y)), 1.5, ACCENT);
            } else if !line.is_empty() {
                ui.add(egui::Label::new(rich(line, 11.6, col)).wrap());
            }
        }
        ui.add_space(8.0);
    }
    hit
}

/// Breite des Inhaltsverzeichnisses und größte Breite des Textes (lesbar wie eine Buchseite)
const LIST_W: f32 = 230.0;
const TEXT_W: f32 = 640.0;

impl App {
    /// Handbuch öffnen (Knopf „?“, F1, Befehlssuche)
    pub(crate) fn handbook_open(&mut self) {
        self.a2.hb.open = true;
        self.a2.hb.focus = true;
    }

    /// Handbuch auf einer bestimmten Seite öffnen („?“ in den Fenstern)
    pub(crate) fn handbook_open_at(&mut self, ctx: &egui::Context, id: &str) {
        if let Some(k) = hbpages::index(id) {
            self.a2.hb.open = true;
            self.a2.hb.query.clear();
            self.a2.hb.go(k);
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("handbook")));
        }
    }

    pub(crate) fn handbook_window(&mut self, ctx: &egui::Context) {
        // F1 öffnet und schließt das Handbuch, überall; ist ein Fenster offen, gleich auf dessen Seite
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            if self.a2.hb.open {
                self.a2.hb.open = false;
            } else {
                self.handbook_open();
                if let Some(p) = self.top_window_page(ctx) {
                    self.handbook_open_at(ctx, p);
                }
            }
        }
        if !self.a2.hb.open {
            return;
        }
        let tx = &self.tx;
        let hb = &mut self.a2.hb;
        if hb.texts.as_ref().is_none_or(|(l, _)| *l != tx.lang) {
            hb.texts = Some((tx.lang.clone(), texts_of(tx)));
        }
        let Some((_, pages)) = hb.texts.take() else { return };
        let mut open = true;
        let mut run = None;
        let screen = ctx.content_rect().size();
        let size = vec2((LIST_W + TEXT_W + 60.0).min(screen.x - 40.0), 620f32.min(screen.y - 80.0));
        egui::Window::new(tx.t("hb.title"))
            .id(egui::Id::unique("handbook"))
            .open(&mut open)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_size(size)
            .min_size(vec2(520.0, 340.0))
            .resizable(true)
            .collapsible(false)
            .scroll([false, false])
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                // ---- links: Suche und Inhaltsverzeichnis bzw. Treffer
                let left = egui::Rect::from_min_size(full.min, vec2(LIST_W, full.height()));
                let mut picked = None;
                ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(Layout::top_down(Align::LEFT)), |ui| {
                    let resp = ui.add(
                        crate::theme::line(&mut hb.query)
                            .desired_width(LIST_W - 8.0)
                            .hint_text(egui::RichText::new(tx.t("hb.searchPh")).color(MUTED))
                            .background_color(BG_INPUT),
                    );
                    if std::mem::take(&mut hb.focus) {
                        resp.request_focus();
                    }
                    let hits = search(&pages, &hb.query);
                    // Enter springt zum besten Treffer
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        if let Some(h) = hits.first() {
                            picked = Some(h.page);
                            hb.query.clear();
                        }
                    }
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().id_salt("hb-list").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(LIST_W - 12.0);
                        if hb.query.trim().is_empty() {
                            let mine = hbpages::chapter_of(hb.page);
                            let scroll = std::mem::take(&mut hb.scroll);
                            let mut k = 0;
                            for (n, ch) in CHAPTERS.iter().enumerate() {
                                let unfolded = n == mine || hb.unfolded.contains(&n);
                                ui.add_space(if n == 0 { 0.0 } else { 6.0 });
                                if chapter_row(ui, &tx.t(ch.name), ch.pages.len(), unfolded).clicked() {
                                    if n == mine {
                                        // das Kapitel der offenen Seite bleibt offen; ein Klick geht auf seine erste Seite
                                        picked = Some(k);
                                    } else if unfolded {
                                        hb.unfolded.retain(|x| *x != n);
                                    } else {
                                        hb.unfolded.push(n);
                                    }
                                }
                                for (i, _) in ch.pages.iter().enumerate().filter(|_| unfolded) {
                                    let on = k + i == hb.page;
                                    let t = egui::RichText::new(&pages[k + i].0).font(theme::font(11.0, if on { W::Bold } else { W::Regular })).color(if on { TEXT } else { TEXT.gamma_multiply(0.8) });
                                    let r = ui.add_sized([LIST_W - 14.0, 21.0], egui::Button::selectable(on, t).right_text("").frame_when_inactive(false).truncate());
                                    if on && scroll {
                                        r.scroll_to_me(None);
                                    }
                                    if r.clicked() {
                                        picked = Some(k + i);
                                    }
                                }
                                k += ch.pages.len();
                            }
                        } else if hits.is_empty() {
                            ui.label(egui::RichText::new(tx.t("hb.none")).color(MUTED));
                        } else {
                            for hit in &hits {
                                let on = hit.page == hb.page;
                                let t = egui::RichText::new(&pages[hit.page].0).font(theme::font(11.0, W::Bold));
                                if ui.add_sized([LIST_W - 14.0, 22.0], egui::Button::selectable(on, t).right_text("").frame_when_inactive(false)).clicked() {
                                    picked = Some(hit.page);
                                }
                                ui.add(egui::Label::new(egui::RichText::new(&hit.snippet).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap());
                                ui.add_space(6.0);
                            }
                        }
                    });
                });
                if let Some(k) = picked {
                    hb.go(k);
                }
                // Trennlinie
                let x = left.max.x + 10.0;
                ui.painter().vline(x, full.y_range(), egui::Stroke::new(1.0, BORDER));
                // ---- rechts: die Seite, lesbar breit, mit Zurück/Weiter
                let right = egui::Rect::from_min_max(egui::pos2(x + 14.0, full.min.y), full.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::LEFT)), |ui| {
                    let page = egui::ScrollArea::vertical().id_salt(("hb-page", hb.page)).auto_shrink([false, false]);
                    let page = if let Some(y) = hb.down { page.vertical_scroll_offset(y) } else { page };
                    page.show(ui, |ui| {
                        let w = ui.available_width().min(TEXT_W);
                        ui.set_max_width(w);
                        let k = hb.page.min(pages.len() - 1);
                        let (title, body) = &pages[k];
                        ui.label(egui::RichText::new(tx.t(CHAPTERS[hbpages::chapter_of(k)].name).to_uppercase()).font(theme::font(8.8, W::Bold)).color(ACCENT));
                        ui.allocate_ui_with_layout(vec2(w, 26.0), Layout::right_to_left(Align::Center), |ui| {
                            let act = hbpages::all().nth(k).map_or("", |p| p.open);
                            if !act.is_empty() && crate::pagelook::button(ui, &tx.t("hb.open"), false, false, true).clicked() {
                                run = Some(act);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(egui::RichText::new(title).font(theme::font(19.0, W::Bold)).color(TEXT)).truncate()));
                        });
                        ui.add_space(6.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.cursor().left()..=ui.cursor().left() + w, y, egui::Stroke::new(1.0, BORDER));
                        ui.add_space(12.0);
                        if let Some(name) = show_body(ui, tx, &mut hb.pics, body, w) {
                            hb.big = Some(name);
                        }
                        // Zurück / Weiter wie im Buch
                        ui.add_space(4.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.cursor().left()..=ui.cursor().left() + w, y, egui::Stroke::new(1.0, BORDER));
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(vec2(w, 24.0), Layout::left_to_right(Align::Center), |ui| {
                            if k > 0 && ui.button(format!("← {}", pages[k - 1].0)).clicked() {
                                hb.go(k - 1);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if k + 1 < pages.len() && ui.button(format!("{} →", pages[k + 1].0)).clicked() {
                                    hb.go(k + 1);
                                }
                                ui.label(egui::RichText::new(format!("{} / {}", k + 1, pages.len())).font(theme::font(9.6, W::Regular)).color(MUTED));
                            });
                        });
                        ui.add_space(8.0);
                    });
                });
                // die ganze Fläche gehört dem Fenster (sonst schrumpft es auf den Inhalt)
                ui.expand_to_include_rect(full);
            });
        if hb.big.as_deref().is_some_and(|n| !hb.pics.big(ctx, tx, n)) {
            hb.big = None;
        }
        hb.texts = Some((tx.lang.clone(), pages));
        if !open {
            hb.open = false;
        }
        if let Some(act) = run {
            // die Werkzeuge gehören zur Entwurfs-Seite
            if !act.contains(':') {
                self.st.page = Page::Design;
            }
            self.run_action(ctx, act);
        }
    }
}

impl Handbook {
    /// zu einer Seite blättern
    fn go(&mut self, k: usize) {
        self.page = k;
        self.scroll = true;
        self.pics.tidy();
    }
}

/// Titel und fertiger Text aller Seiten
fn texts_of(tx: &Texts) -> Vec<(String, String)> {
    hbpages::all().map(|p| (fill_in(tx, &tx.t(&format!("hb.{}.title", p.id))).replace("**", ""), fill_in(tx, &tx.t(&format!("hb.{}.body", p.id))))).collect()
}

/// Kapitel im Inhaltsverzeichnis: Dreieck, Name, Zahl der Seiten
fn chapter_row(ui: &mut egui::Ui, name: &str, n: usize, unfolded: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(LIST_W - 14.0, 22.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let col = if resp.hovered() { TEXT } else { MUTED };
    let p = ui.painter();
    let c = egui::pos2(r.min.x + 6.0, r.center().y);
    let tri = if unfolded { [[-3.5, -2.0], [3.5, -2.0], [0.0, 3.0]] } else { [[-2.0, -3.5], [3.0, 0.0], [-2.0, 3.5]] };
    p.add(egui::Shape::convex_polygon(tri.iter().map(|q| c + vec2(q[0], q[1])).collect(), col, egui::Stroke::NONE));
    p.text(egui::pos2(r.min.x + 16.0, r.center().y), egui::Align2::LEFT_CENTER, name.to_uppercase(), theme::font(8.8, W::Bold), col);
    p.text(egui::pos2(r.max.x - 4.0, r.center().y), egui::Align2::RIGHT_CENTER, n.to_string(), theme::font(8.8, W::Regular), MUTED);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<(String, String)> {
        vec![
            ("Fräsen".into(), "## Tiefe\n- **Frästiefe** im Feld rechts\nDer Fräser fährt außen.".into()),
            ("Laser".into(), "Leistung und Geschwindigkeit je Ebene. Auch fräsen geht nicht.".into()),
            ("Simulation".into(), "Leertaste spielt ab.".into()),
        ]
    }

    /// all words must match, accents and case do not matter, a title hit ranks first
    #[test]
    fn search_finds_pages() {
        let p = pages();
        let h = search(&p, "FRASEN");
        assert_eq!(h.iter().map(|h| h.page).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(search(&p, "leertaste abspielen").len(), 0, "abspielen is not in the text");
        assert_eq!(search(&p, "leertaste spielt")[0].page, 2);
        assert!(search(&p, "   ").is_empty());
        assert!(search(&p, "xyz").is_empty());
    }

    /// the snippet has no markup and shows the place of the hit
    #[test]
    fn snippet_without_markup() {
        let p = pages();
        assert_eq!(search(&p, "aussen")[0].page, 0, "ß folds to ss");
        let h = search(&p, "fährt");
        assert_eq!(h[0].page, 0);
        assert!(!h[0].snippet.contains("**") && !h[0].snippet.contains("##"));
        assert!(h[0].snippet.contains("fährt"), "{}", h[0].snippet);
    }

    /// every page has a title and a body in every language, with the same pages everywhere
    #[test]
    fn every_page_in_every_language() {
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let p = format!("{}/../src/i18n/lang/{lang}.json", env!("CARGO_MANIFEST_DIR"));
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            for k in ["hb.title", "hb.searchPh", "hb.none", "hb.btnTip", "hb.open"].into_iter().chain(CHAPTERS.iter().map(|c| c.name)) {
                assert!(v[k].as_str().is_some_and(|s| !s.is_empty()), "{lang} {k}");
            }
            for page in hbpages::all().map(|p| p.id) {
                for part in ["title", "body"] {
                    let k = format!("hb.{page}.{part}");
                    assert!(v[&k].as_str().is_some_and(|s| s.len() > 3), "{lang} {k}");
                }
                assert!(!v[&format!("hb.{page}.body")].as_str().unwrap().contains('<'), "{lang} {page}: no HTML");
            }
        }
    }

    /// marks of a page: pictures, program texts, headings, bullets and steps
    fn marks(body: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in body.lines() {
            if let Some(m) = marker(l) {
                out.push(format!("![{m}]"));
            } else if l.starts_with("## ") {
                out.push("##".into());
            } else if l.starts_with("- ") {
                out.push("-".into());
            } else if step(l).is_some() {
                out.push("1.".into());
            } else if l.starts_with("> ") {
                out.push(">".into());
            }
        }
        // die Reihenfolge der Namen im Satz darf je Sprache anders sein
        let mut keys: Vec<String> = Vec::new();
        for (a, z) in [("[[", "]]"), ("{{", "}}")] {
            keys.extend(body.split(a).skip(1).filter_map(|r| r.split_once(z)).map(|(k, _)| format!("{a}{k}")));
        }
        keys.sort();
        out.extend(keys);
        out
    }

    /// Every language has the same pictures, headings, steps and program names on a page as the English one; every named
    /// program text and picture exists, and bold marks come in pairs.
    #[test]
    fn the_same_marks_in_every_language() {
        let en = Texts::new("en");
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let tx = Texts::new(lang);
            for p in hbpages::all() {
                let k = format!("hb.{}.body", p.id);
                let (body, want) = (tx.t(&k), marks(&en.t(&k)));
                assert_eq!(marks(&body), want, "{lang} {k}");
                for m in &want {
                    if let Some(key) = m.strip_prefix("[[").or_else(|| m.strip_prefix("{{")) {
                        assert!(tx.has_key(key), "{lang} {k}: no text {key}");
                        assert!(!name_text(&tx, key).is_empty(), "{lang} {k}: {key} is empty");
                    }
                    if let Some(pic) = marker(m) {
                        assert!(crate::hbpics::pic(pic).is_some(), "{k}: no picture {pic}");
                    }
                }
                // Fenstertexte mit Zahlen darin ("{t} mm") gehören nicht auf eine Seite: dort setzt niemand etwas ein.
                // Bei Seriennummern und QR-Code ist {n} selbst das, was man eintippt.
                for m in want.iter().filter_map(|m| m.strip_prefix("[[").or_else(|| m.strip_prefix("{{"))) {
                    let v = tx.t(m);
                    let open = v.split('{').skip(1).any(|r| r.split_once('}').is_some_and(|(x, _)| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric())));
                    assert!(!open || ["qr.desc", "tip.cmd.serial"].contains(&m), "{lang} {k}: {m} has a value to fill in: {v}");
                }
                let full = fill_in(&tx, &body);
                for l in full.lines() {
                    assert!(l.matches("**").count() % 2 == 0 && !l.contains("****"), "{lang} {k}: bold marks in: {l}");
                }
                assert!(!full.contains("[[") && !full.contains("{{") && !full.contains("]]") && !full.contains("}}"), "{lang} {k}: open mark");
            }
        }
    }

    /// the button "open" of a page runs something that exists
    #[test]
    fn every_open_button_works() {
        for p in hbpages::all().filter(|p| !p.open.is_empty()) {
            let known = crate::cmdsearch::CMDS.contains(&p.open) || crate::cmdsearch::EXTRAS.iter().any(|(a, _)| *a == p.open);
            assert!(known, "{}: {}", p.id, p.open);
        }
    }

    #[test]
    fn names_come_from_the_program() {
        let tx = Texts::new("de");
        assert_eq!(fill_in(&tx, "Mit [[tip.cmd.undo]] zurück, {{box.type.open}}."), "Mit **Rückgängig** zurück, Offene Kiste.");
        assert!(fill_in(&tx, "- {{trc.plateTip}}").contains("Auftrag → Material"));
        assert_eq!(step("12. Los"), Some(("12", "Los")));
        assert_eq!(step("a. Los"), None);
        assert_eq!(hbpages::chapter_of(0), 0);
        assert_eq!(hbpages::chapter_of(hbpages::all().count() - 1), CHAPTERS.len() - 1);
    }
}
