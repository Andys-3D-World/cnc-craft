//! HANDBUCH IM PROGRAMM: Seiten zum Nachlesen mit Suche (Knopf „?“ oben rechts, F1, Befehlssuche „Handbuch“).
//! Die Seiten stehen in den Sprachdateien als `hb.<seite>.title` und `hb.<seite>.body`. Einfache Schreibweise im Text:
//! `## Überschrift`, `- Aufzählung`, `**fett**`, leere Zeile = neuer Absatz. Suchen wie die Befehlssuche: Kleinschreibung
//! ohne Akzente, alle Wörter müssen vorkommen, Treffer im Titel zählen mehr.
use crate::cmdsearch::fold_text;
use crate::theme::{self, ACCENT, BG_INPUT, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, text::LayoutJob, vec2, Align, Color32, Key, Layout, Modifiers, TextFormat};

/// Seiten in der Reihenfolge des Inhaltsverzeichnisses
pub const PAGES: [&str; 18] = [
    "start", "screen", "keys", "draw", "edit", "files", "generators", "mill", "laser", "plasma", "relief", "sim", "connect", "run", "library",
    "setup", "safety", "trouble",
];

#[derive(Default)]
pub struct Handbook {
    pub open: bool,
    page: usize,
    query: String,
    /// beim nächsten Bild das Suchfeld wählen
    focus: bool,
}

/// Ein Treffer: Seite, Punkte, Ausschnitt um die erste Fundstelle
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub score: usize,
    pub snippet: String,
}

/// Markierungen (`## `, `- `, `**`) für Suche und Ausschnitt entfernen
fn plain(body: &str) -> String {
    body.lines().map(|l| l.trim_start_matches("## ").trim_start_matches("- ").replace("**", "")).collect::<Vec<_>>().join(" ")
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

/// Text einer Seite zeigen (in einer Spalte von oben nach unten)
fn show_body(ui: &mut egui::Ui, body: &str) {
    let col = TEXT.gamma_multiply(0.88);
    for block in body.split("\n\n") {
        for line in block.lines() {
            let line = line.trim_end();
            if let Some(h) = line.strip_prefix("## ") {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(h).font(theme::font(13.5, W::Bold)).color(TEXT));
                ui.add_space(2.0);
            } else if let Some(b) = line.strip_prefix("- ") {
                ui.horizontal_top(|ui| {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("•").font(theme::font(12.0, W::Bold)).color(ACCENT));
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(rich(b, 11.6, col)).wrap());
                });
                ui.add_space(2.0);
            } else if !line.is_empty() {
                ui.add(egui::Label::new(rich(line, 11.6, col)).wrap());
            }
        }
        ui.add_space(8.0);
    }
}

/// Kapitel des Inhaltsverzeichnisses: Text und erste Seite (Nummer in PAGES)
const CHAPTERS: [(&str, usize); 5] = [("hb.ch.basics", 0), ("hb.ch.design", 3), ("hb.ch.ops", 7), ("hb.ch.machine", 12), ("hb.ch.help", 16)];

/// Breite des Inhaltsverzeichnisses und größte Breite des Textes (lesbar wie eine Buchseite)
const LIST_W: f32 = 220.0;
const TEXT_W: f32 = 640.0;

impl App {
    /// Handbuch öffnen (Knopf „?“, F1, Befehlssuche)
    pub(crate) fn handbook_open(&mut self) {
        self.a2.hb.open = true;
        self.a2.hb.focus = true;
    }

    fn handbook_pages(&self) -> Vec<(String, String)> {
        PAGES.iter().map(|p| (self.tx.t(&format!("hb.{p}.title")), self.tx.t(&format!("hb.{p}.body")))).collect()
    }

    pub(crate) fn handbook_window(&mut self, ctx: &egui::Context) {
        // F1 öffnet und schließt das Handbuch, überall
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            if self.a2.hb.open {
                self.a2.hb.open = false;
            } else {
                self.handbook_open();
            }
        }
        if !self.a2.hb.open {
            return;
        }
        let pages = self.handbook_pages();
        let chapters: Vec<(String, usize)> = CHAPTERS.iter().map(|(k, p)| (self.tx.t(k), *p)).collect();
        let tx = &self.tx;
        let hb = &mut self.a2.hb;
        let mut open = true;
        let screen = ctx.content_rect().size();
        let size = vec2((LIST_W + TEXT_W + 60.0).min(screen.x - 40.0), 620f32.min(screen.y - 80.0));
        egui::Window::new(tx.t("hb.title"))
            .id(egui::Id::unique("handbook"))
            .open(&mut open)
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
                        egui::TextEdit::singleline(&mut hb.query)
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
                            for (k, (title, _)) in pages.iter().enumerate() {
                                if let Some((ch, _)) = chapters.iter().find(|c| c.1 == k) {
                                    ui.add_space(if k == 0 { 0.0 } else { 8.0 });
                                    ui.label(egui::RichText::new(ch.to_uppercase()).font(theme::font(8.8, W::Bold)).color(MUTED));
                                    ui.add_space(2.0);
                                }
                                let on = k == hb.page;
                                let t = egui::RichText::new(title).font(theme::font(11.0, if on { W::Bold } else { W::Regular })).color(if on { TEXT } else { TEXT.gamma_multiply(0.8) });
                                if ui.add_sized([LIST_W - 14.0, 22.0], egui::Button::selectable(on, t).right_text("").frame_when_inactive(false)).clicked() {
                                    picked = Some(k);
                                }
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
                    hb.page = k;
                }
                // Trennlinie
                let x = left.max.x + 10.0;
                ui.painter().vline(x, full.y_range(), egui::Stroke::new(1.0, BORDER));
                // ---- rechts: die Seite, lesbar breit, mit Zurück/Weiter
                let right = egui::Rect::from_min_max(egui::pos2(x + 14.0, full.min.y), full.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::top_down(Align::LEFT)), |ui| {
                    egui::ScrollArea::vertical().id_salt(("hb-page", hb.page)).auto_shrink([false, false]).show(ui, |ui| {
                        let w = ui.available_width().min(TEXT_W);
                        ui.set_max_width(w);
                        let k = hb.page.min(pages.len() - 1);
                        let (title, body) = &pages[k];
                        if let Some((ch, _)) = chapters.iter().rev().find(|c| c.1 <= k) {
                            ui.label(egui::RichText::new(ch.to_uppercase()).font(theme::font(8.8, W::Bold)).color(ACCENT));
                        }
                        ui.label(egui::RichText::new(title).font(theme::font(19.0, W::Bold)).color(TEXT));
                        ui.add_space(6.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.cursor().left()..=ui.cursor().left() + w, y, egui::Stroke::new(1.0, BORDER));
                        ui.add_space(12.0);
                        show_body(ui, body);
                        // Zurück / Weiter wie im Buch
                        ui.add_space(4.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.cursor().left()..=ui.cursor().left() + w, y, egui::Stroke::new(1.0, BORDER));
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(vec2(w, 24.0), Layout::left_to_right(Align::Center), |ui| {
                            if k > 0 && ui.button(format!("← {}", pages[k - 1].0)).clicked() {
                                hb.page = k - 1;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if k + 1 < pages.len() && ui.button(format!("{} →", pages[k + 1].0)).clicked() {
                                    hb.page = k + 1;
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
        if !open {
            self.a2.hb.open = false;
        }
    }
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
            for k in ["hb.title", "hb.searchPh", "hb.none", "hb.btnTip", "hb.ch.basics", "hb.ch.design", "hb.ch.ops", "hb.ch.machine", "hb.ch.help"] {
                assert!(v[k].as_str().is_some_and(|s| !s.is_empty()), "{lang} {k}");
            }
            for page in PAGES {
                for part in ["title", "body"] {
                    let k = format!("hb.{page}.{part}");
                    assert!(v[&k].as_str().is_some_and(|s| s.len() > 3), "{lang} {k}");
                }
                assert!(!v[&format!("hb.{page}.body")].as_str().unwrap().contains('<'), "{lang} {page}: no HTML");
            }
        }
    }
}
