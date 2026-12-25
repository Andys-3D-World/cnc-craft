//! Fenster „Zeichen-Ebenen“: Liste mit Ausblenden, Sperren und „nur Zeichnung“, dazu die Anzeige unten links auf der
//! Zeichenfläche. Die Regeln stehen in drawlayers.rs.
use crate::ctxmenu::Entry;
use crate::drawlayers::{self as dl, Layer};
use crate::theme::{self, ACCENT, MUTED, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, vec2, RichText, Sense, Vec2};

/// Durchgestrichenes Auge
const EYE_OFF: &str = r#"<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z" opacity=".55"/><path d="M4 4l16 16"/>"#;

#[derive(Default)]
pub struct LayerWin {
    pub open: bool,
    /// Name, der gerade geschrieben wird
    edit: Option<(String, String)>,
}

/// Was in der Liste geklickt wurde
enum Act {
    Set(Vec<Layer>),
    Choose(String),
    Put(String),
    File,
}

/// Name für die nächste Ebene: „Ebene n“, der noch frei ist
fn next_name(list: &[Layer], nth: impl Fn(usize) -> String) -> String {
    (list.len() + 1..).map(nth).find(|n| !list.iter().any(|l| &l.name == n)).unwrap_or_default()
}

impl App {
    pub(crate) fn layers_toggle(&mut self) {
        self.lay.open = !self.lay.open;
    }

    pub(crate) fn layer_nth(&self, n: usize) -> String {
        self.tx.tv("nat.dl.nth", &[("n", n.to_string())])
    }

    /// Untermenü „Auf Zeichen-Ebene legen“ im Rechtsklick-Menü; ohne Ebenen nichts
    pub(crate) fn draw_layer_entries(&self) -> Option<Entry> {
        let list = dl::of(&self.project);
        if list.is_empty() {
            return None;
        }
        let sel = self.ed.selected(&self.project);
        let items = list
            .iter()
            .map(|l| {
                let here = !sel.is_empty() && sel.iter().all(|s| s[dl::ID] == l.id.as_str());
                Entry::Item(format!("{}{}", l.name, if here { "  ✓" } else { "" }), format!("dlayer:{}", l.id).into(), None, false)
            })
            .collect();
        Some(Entry::Sub(self.tx.t("nat.dl.move"), items, false))
    }

    pub(crate) fn put_on_layer(&mut self, id: &str) {
        let list = dl::of(&self.project);
        let Some(l) = list.iter().find(|l| l.id == id) else { return };
        let n = self.ed.sel.len();
        if n == 0 {
            return;
        }
        self.ed.to_layer(&mut self.project, id);
        self.log(self.tx.tv(if l.hidden { "nat.dl.movedHidden" } else { "nat.dl.moved" }, &[("n", n.to_string()), ("name", l.name.clone())]));
        self.refresh(false);
    }

    /// Bild für Handbuch und Prüfung (lookscene.rs): Ebenen als JSON, `sel` = Auswahl kommt auf Ebene Nummer n
    pub(crate) fn layers_scene(&mut self, set: &serde_json::Value) {
        self.lay.open = set["open"] != false;
        let list = dl::parse(set.get("list"));
        if !list.is_empty() {
            self.ed.set_layers(&mut self.project, &list);
        }
        if let Some(id) = set["put"].as_str() {
            self.put_on_layer(id);
        }
        if let Some(id) = set["now"].as_str() {
            dl::choose(&mut self.project, id);
        }
        self.refresh(false);
    }

    fn layer_act(&mut self, a: Act) {
        match a {
            Act::Set(l) => self.ed.set_layers(&mut self.project, &l),
            Act::Choose(id) => dl::choose(&mut self.project, &id),
            Act::Put(id) => return self.put_on_layer(&id),
            Act::File => {
                let first = self.layer_nth(1);
                self.ed.file_layers(&mut self.project, &first);
            }
        }
        self.refresh(false);
    }

    /// jedes Bild: Fenster und Anzeige; was gesperrt oder ausgeblendet ist, kann nicht ausgewählt bleiben
    pub(crate) fn layers_frame(&mut self, ctx: &egui::Context) {
        self.ed.prune(&self.project);
        if !self.lay.open {
            return;
        }
        let list = dl::of(&self.project);
        let count = dl::counts(&self.project, &list);
        let now = dl::target(&self.project, &list).map(|l| l.id.clone()).unwrap_or_default();
        let n_sel = self.ed.sel.len();
        let mut open = true;
        let mut act = None;
        let first_two = [self.layer_nth(1), self.layer_nth(2)];
        let next = next_name(&list, |n| self.layer_nth(n));
        let (tx, seed, icons, edit) = (&self.tx, &mut self.seed, &mut self.icons, &mut self.lay.edit);
        let from_file = dl::has_file_layers(&self.project);
        theme::window(tx.t("nat.dl.title")).id(egui::Id::unique("draw-layers")).open(&mut open).collapsible(true).resizable(false).default_width(430.0).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.add(egui::Label::new(RichText::new(tx.t("nat.dl.hint")).color(MUTED)).wrap());
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (i, l) in list.iter().enumerate() {
                    ui.push_id(&l.id, |ui| {
                        ui.horizontal(|ui| {
                            let on = l.id == now;
                            let r = ui.add_enabled_ui(l.free(), |ui| crate::controls::radio(ui, on, "")).inner.on_hover_text(tx.t("nat.dl.nowTip")).on_disabled_hover_text(tx.t("nat.dl.nowOff"));
                            if r.clicked() {
                                act = Some(Act::Choose(l.id.clone()));
                            }
                            let mut name = edit.as_ref().filter(|e| e.0 == l.id).map_or_else(|| l.name.clone(), |e| e.1.clone());
                            let r = ui.add(theme::line(&mut name).char_limit(40).desired_width(150.0));
                            if r.has_focus() || r.changed() {
                                *edit = Some((l.id.clone(), name.clone()));
                            }
                            if r.lost_focus() {
                                *edit = None;
                                let name = dl::clean_name(&name);
                                if !name.is_empty() && name != l.name && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    let mut n = list.clone();
                                    n[i].name = name;
                                    act = Some(Act::Set(n));
                                }
                            }
                            // die letzte freie Ebene bleibt sichtbar und offen
                            let last = l.free() && list.iter().filter(|o| o.free()).count() == 1;
                            let mut flip = |ui: &mut egui::Ui, what: &str, on: bool, tip: &str, set: fn(&mut Layer, bool)| {
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), if last { Sense::hover() } else { Sense::click() });
                                let hot = resp.hovered() && !last;
                                if hot {
                                    ui.painter().rect_filled(r, 5.0, ui.visuals().widgets.hovered.weak_bg_fill);
                                }
                                let col = if on { WARNING } else if hot { TEXT } else { MUTED };
                                let col = if last { col.gamma_multiply(0.45) } else { col };
                                let sq = egui::Rect::from_center_size(r.center(), vec2(16.0, 16.0));
                                if what == "eye" && on {
                                    icons.paint_own(ui.ctx(), ui.painter(), "eyeOff", EYE_OFF, 1.7, sq, col);
                                } else {
                                    icons.paint(ui.ctx(), ui.painter(), if what == "eye" { "eye" } else if on { "lock" } else { "unlock" }, sq, col);
                                }
                                let resp = resp.on_hover_text(tx.t(if last { "nat.dl.lastFree" } else { tip }));
                                if resp.clicked() {
                                    let mut n = list.clone();
                                    set(&mut n[i], !on);
                                    act = Some(Act::Set(n));
                                }
                            };
                            flip(ui, "eye", l.hidden, if l.hidden { "nat.dl.show" } else { "nat.dl.hide" }, |l, v| l.hidden = v);
                            flip(ui, "lock", l.locked, if l.locked { "nat.dl.unlock" } else { "nat.dl.lock" }, |l, v| l.locked = v);
                            let mut make = !l.off;
                            if crate::controls::check(ui, &mut make, tx.t("nat.dl.make")).on_hover_text(tx.t("nat.dl.makeTip")).changed() {
                                let mut n = list.clone();
                                n[i].off = !make;
                                act = Some(Act::Set(n));
                            }
                            ui.add_sized([26.0, 20.0], egui::Label::new(RichText::new(count[i].to_string()).color(MUTED))).on_hover_text(tx.tv("nat.dl.count", &[("n", count[i].to_string())]));
                            let gone = dl::without(&list, &l.id, count[i]);
                            let why = if count[i] > 0 && (l.hidden || l.off) { "nat.dl.delFull" } else { "nat.dl.lastFree" };
                            if ui.add_enabled(gone.is_some(), egui::Button::new("×")).on_hover_text(tx.t("nat.dl.del")).on_disabled_hover_text(tx.t(why)).clicked() {
                                act = gone.map(Act::Set);
                            }
                        });
                    });
                }
            });
            if list.is_empty() {
                ui.label(tx.t("nat.dl.none"));
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(list.len() < dl::MAX, egui::Button::new(format!("+ {}", tx.t("nat.dl.new")))).on_hover_text(tx.t("nat.dl.newTip")).clicked() {
                    let mut n = list.clone();
                    let mut new = |name: &str| Layer::new(crate::edit::new_id(seed), name.into());
                    if n.is_empty() {
                        // alles, was schon da ist, kommt auf die erste
                        n = vec![new(&first_two[0]), new(&first_two[1])];
                    } else {
                        n.push(new(&next));
                    }
                    act = Some(Act::Set(n));
                }
                if let Some(l) = list.iter().find(|l| l.id == now) {
                    let text = tx.tv("nat.dl.put", &[("name", l.name.clone())]);
                    if ui.add_enabled(n_sel > 0, egui::Button::new(text)).on_disabled_hover_text(tx.t("nat.dl.putNone")).clicked() {
                        act = Some(Act::Put(l.id.clone()));
                    }
                }
                if from_file && ui.button(tx.t("nat.dl.file")).on_hover_text(tx.t("nat.dl.fileTip")).clicked() {
                    act = Some(Act::File);
                }
            });
        });
        self.lay.open = open;
        if let Some(a) = act {
            // neue Ebene: gleich die, auf die gezeichnet wird
            let fresh = match &a {
                Act::Set(n) if n.len() > list.len() => n.last().map(|l| l.id.clone()),
                _ => None,
            };
            self.layer_act(a);
            if let Some(id) = fresh {
                dl::choose(&mut self.project, &id);
            }
        }
    }

    /// Anzeige unten links auf der Zeichenfläche: gewählte Ebene und was nicht gefertigt wird; Klick öffnet das Fenster
    pub(crate) fn layers_chip(&mut self, ui: &mut egui::Ui, vr: egui::Rect) {
        let list = dl::of(&self.project);
        let Some(now) = dl::target(&self.project, &list) else { return };
        let left = dl::left_out(self.project.shapes());
        let mut text = self.tx.tv("nat.dl.chip", &[("name", now.name.clone())]);
        if left > 0 {
            text += &format!("  ·  {}", self.tx.tv("nat.dl.chipLeft", &[("n", left.to_string())]));
        }
        let g = ui.painter().layout_no_wrap(text, theme::font(10.5, theme::W::Semi), if left > 0 { WARNING } else { TEXT });
        let r = egui::Rect::from_min_size(vr.left_bottom() + vec2(30.0, -58.0), g.size() + vec2(18.0, 10.0));
        let resp = ui.interact(r, egui::Id::unique("draw-layer-chip"), Sense::click()).on_hover_text(self.tx.t("nat.dl.chipTip"));
        ui.painter().rect(r, 6.0, theme::BG_PANEL, egui::Stroke::new(1.0, if resp.hovered() { ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
        ui.painter().galley(r.min + vec2(9.0, 5.0), g, TEXT);
        if resp.clicked() {
            self.lay.open = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_names_are_free() {
        let l = |n: &str| Layer::new(n.into(), n.into());
        let nth = |n: usize| format!("Ebene {n}");
        assert_eq!(next_name(&[l("Ebene 1"), l("Ebene 2")], nth), "Ebene 3");
        assert_eq!(next_name(&[l("Ebene 1"), l("Ebene 3")], nth), "Ebene 4");
    }
}
