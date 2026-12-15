//! G-CODE NACHSCHLAGEN IM PROBESTÜCK – wie das Fenster src-ui/gref.rs der App (Knopf 📚 im G-Code-Kasten der
//! Simulation): alle Befehle nach Gruppen, Suche nach Befehl („g01“ findet auch G1) oder Text, Angabe, ob GRBL sie
//! kennt. Die Liste kommt unverändert aus src-wasm/gcoderef.rs, die Texte aus „gref.*“.
//! Dazu die Erklärung zu einem Wort einer G-Code-Zeile (refFor/refTip in src/gcodeRef.ts, src/ui/gcodeRefDialog.ts):
//! die Liste der Simulation zeigt sie beim Zeigen auf das Wort. Nur Anzeige – nichts geht an die Maschine.
use crate::texts::Texts;
use crate::theme::{self, W};
use crate::theme::{DIM, MUTED, SUCCESS, TEXT, WARNING};
use eframe::egui::{self, RichText};
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq)]
pub struct RefEntry {
    pub id: String,
    pub code: String,
    pub group: String,
    pub support: String,
    pub example: Option<String>,
}

/// Gruppen in der Reihenfolge des Fensters
pub const GROUPS: [&str; 7] = ["move", "plane", "pos", "cycle", "tool", "m", "word"];

/// alle Befehle (GCODE_REF der App, einmal gelesen)
pub fn entries() -> &'static [RefEntry] {
    static L: OnceLock<Vec<RefEntry>> = OnceLock::new();
    L.get_or_init(|| {
        let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        crate::gcoderef::table()
            .as_array()
            .map(|a| a.iter().map(|v| RefEntry { id: s(v, "id"), code: s(v, "code"), group: s(v, "group"), support: s(v, "support"), example: v["example"].as_str().map(String::from) }).collect())
            .unwrap_or_default()
    })
}

/// wie `q.replace(/^([gm])0+(?=\d)/, "$1")`: führende Nullen nach G/M weg, solange danach noch eine Ziffer steht
/// (strip_zeros in src-ui/gref.rs)
pub fn strip_zeros(q: &str) -> String {
    let mut ch = q.chars();
    match ch.next() {
        Some(c @ ('g' | 'm')) => {
            let rest: Vec<char> = ch.collect();
            let z = rest.iter().take_while(|&&c| c == '0').count();
            let digit_after = rest.get(z).is_some_and(|c| c.is_ascii_digit());
            let drop = if z == 0 {
                0
            } else if digit_after {
                z
            } else {
                z - 1
            };
            std::iter::once(c).chain(rest[drop..].iter().copied()).collect()
        }
        _ => q.to_string(),
    }
}

/// Treffer nach Gruppen (leere Gruppen fallen weg); `text` = Erklärung eines Eintrags in der gewählten Sprache
pub fn search<'a>(all: &'a [RefEntry], q: &str, text: impl Fn(&RefEntry) -> String) -> Vec<(&'static str, Vec<&'a RefEntry>)> {
    let q = q.trim().to_lowercase();
    let code = strip_zeros(&q);
    let hit = |r: &RefEntry| q.is_empty() || r.code.to_lowercase().starts_with(&code) || text(r).to_lowercase().contains(&q);
    GROUPS
        .iter()
        .filter_map(|g| {
            let rows: Vec<&RefEntry> = all.iter().filter(|r| r.group == *g && hit(r)).collect();
            (!rows.is_empty()).then_some((*g, rows))
        })
        .collect()
}

/// Eintrag zu einem Wort der Zeile: „G01“ → G1, „G55“ → G54, „X12.5“ → X (refFor in src/gcodeRef.ts)
pub fn ref_for<'a>(all: &'a [RefEntry], letter: char, value: &str) -> Option<&'a RefEntry> {
    let l = letter.to_ascii_uppercase();
    let by = |c: &str| all.iter().find(|r| r.code == c);
    if l == 'G' || l == 'M' {
        let v = crate::importdxf::parse_float(value);
        if !v.is_finite() {
            return None;
        }
        let mut code = format!("{l}{}", crate::jsmath::js_num(crate::importdxf::parse_float(&crate::jsmath::to_fixed(v, 1))));
        if l == 'G' && (54.0..60.0).contains(&v) {
            code = "G54".into();
        }
        if l == 'G' && v > 38.0 && v < 39.0 {
            code = "G38.2".into();
        }
        return by(&code);
    }
    by(&l.to_string())
}

/// Erklärung in einer Zeile (refTip in src/ui/gcodeRefDialog.ts)
pub fn tip(tx: &Texts, r: &RefEntry) -> String {
    let s = format!("{} – {}", r.code, tx.t(&format!("gref.{}", r.id)));
    if r.support == "yes" {
        s
    } else {
        format!("{s} · {}", tx.t(&format!("gref.support.{}", r.support)))
    }
}

/// Erklärung zu einem Teil einer Zeile (Buchstabe + Zahl); Kommentare und Text haben keine
pub fn tip_for_token(tx: &Texts, tok: &str) -> Option<String> {
    let mut ch = tok.chars();
    let letter = ch.next().filter(|c| c.is_ascii_alphabetic())?;
    let value = ch.as_str().trim_start();
    if value.is_empty() {
        return None;
    }
    ref_for(entries(), letter, value).map(|r| tip(tx, r))
}

/// Fenster offen: Suchtext
#[derive(Default)]
pub struct GrefWin {
    pub q: String,
    focused: bool,
}

/// Farbe der Angabe rechts (.gref-yes/conv/no)
fn support_color(s: &str) -> egui::Color32 {
    match s {
        "yes" => SUCCESS,
        "conv" => WARNING,
        _ => DIM,
    }
}

/// Fenster zeichnen; false = geschlossen
pub fn show(ctx: &egui::Context, tx: &Texts, w: &mut GrefWin) -> bool {
    let mut open = true;
    let mut close = false;
    let width = (ctx.content_rect().width() - 32.0).clamp(280.0, 720.0);
    crate::theme::window(format!("📚 {}", tx.t("gref.title")))
        .id(egui::Id::unique("nat-gref"))
        .open(&mut open)
        .collapsible(false)
        .default_width(width)
        .default_height(520.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(tx.t("gref.hint")).font(theme::font(9.8, W::Regular)).color(MUTED));
            let r = ui.add(egui::TextEdit::singleline(&mut w.q).hint_text(tx.t("gref.search")).desired_width(f32::INFINITY));
            if !w.focused {
                r.request_focus();
                w.focused = true;
            }
            ui.add_space(4.0);
            let groups = search(entries(), &w.q, |e| tx.t(&format!("gref.{}", e.id)));
            egui::ScrollArea::vertical().id_salt("gref-list").max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                if groups.is_empty() {
                    ui.label(RichText::new(tx.t("gref.none")).color(MUTED));
                }
                for (g, rows) in groups {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tx.t(&format!("gref.group.{g}"))).font(theme::font(10.4, W::Bold)).color(TEXT));
                    for r in rows {
                        ui.horizontal(|ui| {
                            ui.add_sized([64.0, 18.0], egui::Label::new(RichText::new(&r.code).font(theme::mono(10.2)).strong().color(TEXT)));
                            let sup = tx.t(&format!("gref.support.{}", r.support));
                            let right = 130.0;
                            let avail = (ui.available_width() - right).max(80.0);
                            ui.allocate_ui(egui::vec2(avail, 18.0), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(tx.t(&format!("gref.{}", r.id))).font(theme::font(9.8, W::Regular)).color(MUTED));
                                    if let Some(e) = &r.example {
                                        ui.label(RichText::new(e).font(theme::mono(9.6)).color(TEXT).background_color(egui::Color32::from_white_alpha(10)));
                                    }
                                });
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(sup).font(theme::font(9.2, W::Semi)).italics().color(support_color(&r.support)));
                            });
                        });
                    }
                }
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui.button(tx.t("dlg.close")).clicked();
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    open && !close
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gleiche Fälle wie der Regex der App
    #[test]
    fn zeros_like_the_regex() {
        assert_eq!(strip_zeros("g01"), "g1");
        assert_eq!(strip_zeros("g00"), "g0");
        assert_eq!(strip_zeros("g0"), "g0");
        assert_eq!(strip_zeros("m003"), "m3");
        assert_eq!(strip_zeros("g10"), "g10");
        assert_eq!(strip_zeros("x01"), "x01");
        assert_eq!(strip_zeros("g"), "g");
        assert_eq!(strip_zeros(""), "");
    }

    #[test]
    fn search_by_code_or_text() {
        let all = entries();
        assert_eq!(all.len(), 71);
        let tx = Texts::new("en");
        let t = |e: &RefEntry| tx.t(&format!("gref.{}", e.id));
        // leer: alle Gruppen
        assert_eq!(search(all, "", t).len(), GROUPS.len());
        // „g01“ findet G1 (Code beginnt mit „g1“: auch G17, G18, G19 …)
        let g = search(all, " G01 ", t);
        assert!(g.iter().flat_map(|(_, r)| r.iter()).any(|r| r.code == "G1"));
        assert!(!g.iter().flat_map(|(_, r)| r.iter()).any(|r| r.code == "G0"));
        // nach Text
        let d = search(all, "drill", t);
        assert!(d.iter().any(|(g, _)| *g == "cycle"), "{d:?}");
        assert!(search(all, "zzzzqq", t).is_empty());
    }

    #[test]
    fn word_of_a_line_finds_its_entry() {
        let all = entries();
        assert_eq!(ref_for(all, 'g', "01").map(|r| r.code.as_str()), Some("G1"));
        assert_eq!(ref_for(all, 'G', "55").map(|r| r.code.as_str()), Some("G54"));
        assert_eq!(ref_for(all, 'G', "38.3").map(|r| r.code.as_str()), Some("G38.2"));
        assert_eq!(ref_for(all, 'G', "91.1").map(|r| r.code.as_str()), Some("G91.1"));
        assert_eq!(ref_for(all, 'M', "3").map(|r| r.code.as_str()), Some("M3"));
        assert_eq!(ref_for(all, 'x', "12.5").map(|r| r.code.as_str()), Some("X"));
        assert_eq!(ref_for(all, 'G', "7"), None);
        assert_eq!(ref_for(all, 'B', "1"), None);
        let tx = Texts::new("en");
        assert_eq!(tip_for_token(&tx, "G1"), Some(format!("G1 – {}", tx.t("gref.G1"))));
        assert_eq!(tip_for_token(&tx, "G41"), Some(format!("G41 – {} · {}", tx.t("gref.G41"), tx.t("gref.support.no"))));
        assert_eq!(tip_for_token(&tx, "(G1)"), None);
        assert_eq!(tip_for_token(&tx, "G"), None);
    }

    #[test]
    fn every_entry_has_a_text_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for e in entries() {
                assert!(tx.has_key(&format!("gref.{}", e.id)), "{l} gref.{}", e.id);
            }
            for g in GROUPS {
                assert!(tx.has_key(&format!("gref.group.{g}")), "{l} {g}");
            }
        }
    }
}
