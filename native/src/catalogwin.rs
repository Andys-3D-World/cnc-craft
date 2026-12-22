//! „GÄNGIGE FRÄSER“ in der Bibliothek: fertige Fräser je Material zum Übernehmen (Liste und Startwerte:
//! core/src/millcatalog.rs) und die Knöpfe mit Farbpunkt je Material, die auch der Filter der Liste benutzt (libtab.rs).

use crate::icons::Icons;
use crate::libdata::{self, num, text, Kind, Libs};
use crate::millcatalog::{self as cat, Line, Size};
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BG_PANEL, BORDER, MUTED, TEXT, WARNING};
use crate::toolmats;
use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::sync::OnceLock;

/// Farbe einer Material-Gruppe (Punkt im Knopf und in den Zeilen der Liste)
pub fn group_color(g: &str) -> Color32 {
    match g {
        "wood" => Color32::from_rgb(200, 150, 98),
        "plastic" => Color32::from_rgb(79, 179, 217),
        "alu" => Color32::from_rgb(190, 199, 208),
        "brass" => Color32::from_rgb(222, 172, 58),
        _ => Color32::from_rgb(112, 130, 155),
    }
}
pub fn group_name(g: &str, tx: &Texts) -> String {
    tx.t(&format!("tl.grp.{g}"))
}
/// „Alu, Messing“: die Haken eines Werkzeugs als Text
pub fn ticks_text(tool: &Value, tx: &Texts) -> String {
    toolmats::clean(tool.get("mats")).iter().map(|g| group_name(g, tx)).collect::<Vec<_>>().join(", ")
}

/// Knopf eines Materials wie die Filter-Knöpfe der Arten: runder Rand, Farbpunkt, Name
pub fn chip(ui: &mut egui::Ui, on: bool, group: Option<&str>, label: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::font(9.36, W::Regular), TEXT);
    let dot = if group.is_some() { 11.0 } else { 0.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + dot + 18.0, 22.0), Sense::click());
    let p = ui.painter();
    let col = if on { Color32::WHITE } else if resp.hovered() { TEXT } else { MUTED };
    p.rect_filled(r, 11.0, if on { ACCENT } else { BG_PANEL });
    p.rect_stroke(r, 11.0, Stroke::new(1.0, if on { ACCENT } else if resp.hovered() { MUTED } else { BORDER }), StrokeKind::Inside);
    if let Some(k) = group {
        p.circle(pos2(r.min.x + 12.0, r.center().y), 3.5, group_color(k), Stroke::new(1.0, Color32::from_black_alpha(90)));
    }
    p.galley_with_override_text_color(pos2(r.min.x + 9.0 + dot, r.center().y - g.size().y / 2.0), g, col);
    resp
}

fn lines() -> &'static [Line] {
    static L: OnceLock<Vec<Line>> = OnceLock::new();
    L.get_or_init(cat::lines)
}

fn full_name(line: &Line, size: &Size, tx: &Texts) -> String {
    tx.tv("tl.cat.name", &[("name", tx.t(&format!("tl.cat.{}", line.id))), ("size", size.label.clone())])
}
/// Schon in der Bibliothek? Manche Fräser haben dieselben Maße (Einschneider und GFK-Fräser für Kunststoff): dann
/// entscheidet der Name, unter dem dieses Fenster ihn angelegt hat
fn has(libs: &Libs, line: &Line, size: &Size, tx: &Texts) -> bool {
    libs.tools.items.iter().filter(|t| line.is(size, t)).any(|t| {
        let named = |l: &Line, s: &Size| text(t, "name") == full_name(l, s, tx);
        named(line, size) || !lines().iter().any(|o| o.id != line.id && o.sizes.iter().any(|s| o.is(s, t) && named(o, s)))
    })
}

/// Fertiges Werkzeug mit Namen und Notiz (woher die Werte kommen)
pub fn make(libs: &Libs, line: &Line, size: &Size, material: &str, tx: &Texts) -> Value {
    let (mut t, table) = cat::tool(line, size, &libs.materials, material, &libs.limits(), libdata::DEFAULT_RAMP);
    t["name"] = json!(full_name(line, size, tx));
    t["notes"] = json!(tx.tv(if table { "tl.cat.note" } else { "tl.cat.noteOwn" }, &[("mat", libs.material_name(material, tx))]));
    libdata::js_json(t)
}

/// Fenster: offen, gewählte Gruppe und das Material, für das gerechnet wird
#[derive(Default)]
pub struct Cat {
    pub open: bool,
    group: String,
    mat: String,
}

impl Cat {
    /// öffnen mit dem Material, das in der Bibliothek eingestellt ist (eigenes Material: Holz)
    pub fn show(&mut self, material: &str) {
        self.open = true;
        self.pick(toolmats::group_of(material).unwrap_or("wood"), material);
    }
    fn pick(&mut self, group: &str, material: &str) {
        self.group = group.to_string();
        self.mat = if toolmats::group_of(material) == Some(group) { material.to_string() } else { String::new() };
    }
    pub fn group(&self) -> &str {
        &self.group
    }

    /// Zeichnen; Rückgabe: Kennung eines neuen Werkzeugs
    pub fn window(&mut self, ctx: &egui::Context, libs: &mut Libs, icons: &mut Icons, tx: &Texts) -> Option<String> {
        if !self.open {
            return None;
        }
        let set = text(&libs.tools.settings, "material").to_string();
        let mats: Vec<(String, String)> = libs.materials.iter().map(|m| text(m, "id")).filter(|id| toolmats::group_of(id) == Some(self.group.as_str())).map(|id| (id.to_string(), libs.material_name(id, tx))).collect();
        if !mats.iter().any(|m| m.0 == self.mat) {
            self.mat = mats.first().map(|m| m.0.clone()).unwrap_or_default();
        }
        let (mut add, mut close): (Option<(usize, usize)>, bool) = (None, false);
        let small = |s: String, c: Color32| egui::Label::new(RichText::new(plain(&s)).font(theme::font(9.6, W::Regular)).color(c)).wrap();
        let frame = egui::Frame::new().fill(BG_PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(12).inner_margin(18);
        let resp = egui::Modal::new(egui::Id::unique("lib-mill-cat")).frame(frame).backdrop_color(Color32::from_black_alpha(153)).show(ctx, |ui| {
            let w = (ctx.content_rect().width() - 32.0).min(780.0) - 36.0;
            ui.set_width(w);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                icons.paint(ui.ctx(), ui.painter(), "clipboard", r, TEXT);
                ui.label(RichText::new(tx.t("tl.cat.title")).font(theme::font(13.0, W::Bold)).color(TEXT));
            });
            ui.add(small(tx.t("tl.cat.hint"), MUTED));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                for g in toolmats::GROUPS {
                    if chip(ui, self.group == g, Some(g), &group_name(g, tx)).clicked() {
                        self.pick(g, &set);
                    }
                }
                ui.add_space(12.0);
                ui.label(RichText::new(tx.t("tl.cat.vals")).font(theme::font(9.9, W::Regular)).color(MUTED)).on_hover_text(tx.t("tl.cat.valsTip"));
                let shown = mats.iter().find(|m| m.0 == self.mat).map(|m| m.1.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("lib-cat-mat").selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    for (id, name) in &mats {
                        ui.selectable_value(&mut self.mat, id.clone(), name);
                    }
                });
            });
            if self.group == "steel" {
                ui.add_space(4.0);
                ui.add(small(format!("⚠ {}", tx.t("tl.cat.steel")), WARNING));
            }
            ui.add_space(4.0);
            // min_scrolled_height: gleich die volle Höhe, sonst wächst das Fenster über mehrere Bilder und rutscht unter der Maus weg
            let room = (ctx.content_rect().height() - 250.0).max(160.0);
            egui::ScrollArea::vertical().id_salt(("lib-cat", &self.group)).max_height(room).min_scrolled_height(room).auto_shrink([false, true]).show(ui, |ui| {
                for (i, l) in lines().iter().enumerate().filter(|(_, l)| l.mats.contains(&self.group.as_str())) {
                    ui.separator();
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (r, _) = ui.allocate_exact_size(vec2(26.0, 52.0), Sense::hover());
                        // Bild der mittleren Größe
                        let geo = crate::toolpic::side(&l.picture(), 26.0, 52.0, false, "");
                        crate::toolpic::paint_side(ui.painter(), r.min, &geo, None, TEXT, MUTED);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(RichText::new(tx.t(&format!("tl.cat.{}", l.id))).font(theme::font(10.6, W::Semi)).color(TEXT));
                            ui.add(small(tx.t(&format!("tl.cat.{}.for", l.id)), MUTED));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                                for (j, s) in l.sizes.iter().enumerate() {
                                    let got = has(libs, l, s, tx);
                                    let b = egui::Button::new(RichText::new(format!("{} {}", if got { "✓" } else { "+" }, s.label)).font(theme::font(9.8, W::Regular))).corner_radius(7).min_size(vec2(0.0, 23.0));
                                    let tip = |ui: &mut egui::Ui| {
                                        let t = make(libs, l, s, &self.mat, tx);
                                        ui.label(size_text(&t, tx));
                                        ui.label(value_text(&t, tx));
                                        if got {
                                            ui.label(tx.t("tl.cat.got"));
                                        }
                                    };
                                    let b = ui.add_enabled(!got, b).on_hover_ui(tip).on_disabled_hover_ui(tip);
                                    if b.clicked() {
                                        add = Some((i, j));
                                    }
                                }
                            });
                        });
                    });
                }
            });
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let t = tx.t("dlg.close");
                let cw = 30.0 + ui.painter().layout_no_wrap(t.clone(), theme::font(9.9, W::Semi), TEXT).size().x;
                close |= theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(cw, 28.0)), None, &t, true).clicked();
            });
        });
        if close || resp.should_close() {
            self.open = false;
        }
        let (i, j) = add?;
        let l = &lines()[i];
        let t = make(libs, l, &l.sizes[j], &self.mat, tx);
        libs.add(Kind::Tools, &t)
    }
}

/// „Schaft 6 · Schneide 25 · Länge 60 mm“ (Kegel ohne Schneidenlänge)
fn size_text(t: &Value, tx: &Texts) -> String {
    let n = |k: &str| libdata::fmt(num(t, k));
    let v = [("s", n("shankDia")), ("f", n("fluteLen")), ("l", n("length")), ("z", n("flutes"))];
    tx.tv(if num(t, "fluteLen") > 0.0 { "tl.cat.size" } else { "tl.cat.sizeCone" }, &v)
}
fn value_text(t: &Value, tx: &Texts) -> String {
    let n = |k: &str| libdata::fmt(num(t, k));
    tx.tv("tl.cat.values", &[("s", n("rpm")), ("f", n("feedrate")), ("z", n("stepZ"))])
}

/// Farbpunkte der Haken oben rechts in einer Zeile der Liste
pub fn dots(p: &egui::Painter, r: Rect, tool: &Value) {
    for (i, g) in toolmats::clean(tool.get("mats")).iter().rev().enumerate() {
        p.circle_filled(pos2(r.max.x - 11.0 - 8.0 * i as f32, r.min.y + 9.0), 2.6, group_color(g));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn libs() -> Libs {
        Libs::load(&Settings::from_map(Default::default()), &Texts::new("de"))
    }

    #[test]
    fn a_cutter_comes_with_name_ticks_and_source() {
        let tx = Texts::new("de");
        let mut l = libs();
        let (line, before) = (lines().iter().find(|l| l.id == "alu1").unwrap(), l.tools.items.len());
        let s = line.sizes.iter().find(|s| s.label == "6 mm").unwrap();
        assert!(!l.tools.items.iter().any(|t| line.is(s, t)));
        let id = l.add(Kind::Tools, &make(&l, line, s, "alu", &tx)).unwrap();
        let t = l.tools.get(&id).unwrap().clone();
        assert_eq!(l.tools.items.len(), before + 1);
        assert!(text(&t, "name").ends_with("6 mm") && text(&t, "notes").contains("HC-Maschinentechnik") && text(&t, "notes").contains("Aluminium"), "{t}");
        assert_eq!(t["mats"], json!(["alu", "brass"]));
        assert_eq!(ticks_text(&t, &tx), "Alu, Messing/Kupfer");
        // das Fenster erkennt ihn wieder, die Nachbargröße nicht
        assert!(line.is(s, &t) && line.sizes.iter().filter(|x| line.is(x, &t)).count() == 1);
        // höchstens die Drehzahl der Einstellungen
        assert!(num(&t, "rpm") <= num(&l.tools.settings, "maxRpm") && num(&t, "feedrate") <= num(&l.tools.settings, "maxFeed"));
    }

    #[test]
    fn cutters_of_the_same_size_are_told_apart() {
        let tx = Texts::new("de");
        let line = |id: &str| lines().iter().find(|l| l.id == id).unwrap();
        let size = |l: &'static Line| l.sizes.iter().find(|s| s.label == "6 mm").unwrap();
        let (one, burr) = (line("plastic1"), line("burr"));
        for (a, b) in [(one, burr), (burr, one)] {
            let mut l = libs();
            l.tools.items.clear();
            l.add(Kind::Tools, &make(&l, a, size(a), "pom", &tx)).unwrap();
            assert!(has(&l, a, size(a), &tx) && !has(&l, b, size(b), &tx), "{}", a.id);
            l.add(Kind::Tools, &make(&l, b, size(b), "pom", &tx)).unwrap();
            assert!(has(&l, a, size(a), &tx) && has(&l, b, size(b), &tx), "{}", b.id);
        }
        // eigener Fräser ohne Haken, laut Name für Alu: kein GFK-Fräser, aber der Einschneider für Alu
        let mut l = libs();
        l.tools.items.clear();
        l.add(Kind::Tools, &json!({ "name": "Alu Einschneider", "type": "endmill", "diameter": 4, "flutes": 1, "fluteLen": 12, "helix": "up", "coating": "none" })).unwrap();
        let four = |l: &'static Line| l.sizes.iter().find(|s| s.label == "4 mm").unwrap();
        assert!(has(&l, line("alu1"), four(line("alu1")), &tx) && !has(&l, burr, four(burr), &tx));
        // jeder Fräser wird nach dem Übernehmen wiedererkannt
        let mut l = libs();
        for x in lines() {
            for s in &x.sizes {
                let m = l.materials.iter().map(|m| text(m, "id").to_string()).find(|m| toolmats::group_of(m) == Some(x.mats[0])).unwrap();
                l.add(Kind::Tools, &make(&l, x, s, &m, &tx)).unwrap();
                assert!(has(&l, x, s, &tx), "{} {}", x.id, s.label);
            }
        }
    }

    #[test]
    fn the_window_draws_for_every_material() {
        let (tx, ctx) = (Texts::new("de"), egui::Context::default());
        theme::apply(&ctx);
        let mut l = libs();
        for m in ["softwood", "pom", "alu", "copper", "stainless", "c_own"] {
            let mut c = Cat::default();
            c.show(m);
            for _ in 0..2 {
                let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))), ..Default::default() }, |ui| {
                    assert_eq!(c.window(&ui.ctx().clone(), &mut l, &mut Icons::default(), &tx), None);
                });
            }
            assert!(c.open);
            assert_eq!(c.mat, if m == "c_own" { "softwood" } else { m });
        }
    }

    #[test]
    fn texts_exist_in_every_language() {
        let mut keys: Vec<String> = lines().iter().flat_map(|l| [format!("tl.cat.{}", l.id), format!("tl.cat.{}.for", l.id)]).collect();
        keys.extend(toolmats::GROUPS.iter().map(|g| format!("tl.grp.{g}")));
        for k in ["title", "tip", "hint", "vals", "valsTip", "steel", "got", "name", "note", "noteOwn", "size", "sizeCone", "values"] {
            keys.push(format!("tl.cat.{k}"));
        }
        for k in ["tl.grpTip", "tl.grpAllTip", "tl.g.mats", "tl.g.matsTip", "tl.mats.none", "tl.set.allSkip", "tl.set.foldTip", "tl.mats.hidden", "tl.mats.hiddenTip", "tl.mats.suggest", "tl.mats.suggestTip", "tl.mats.done", "tl.mats.wrong", "jc.load.mat"] {
            keys.push(k.into());
        }
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl"] {
            let tx = Texts::new(lang);
            for k in &keys {
                assert!(tx.has(k), "{lang} {k}");
            }
            // die Notiz passt in das Feld (500 Zeichen)
            assert!(tx.t("tl.cat.note").chars().count() < 420, "{lang}");
        }
    }
}
