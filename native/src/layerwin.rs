//! Fenster „Zeichen-Ebenen“: Liste mit Farbe, Ausblenden, Sperren und „nur Zeichnung“, Menü je Ebene, dazu die Anzeige unten links auf der
//! Zeichenfläche. Die Regeln stehen in drawlayers.rs.
use crate::ctxmenu::Entry;
use crate::drawlayers::{self as dl, Layer};
use crate::theme::{self, ACCENT, MUTED, TEXT, WARNING};
use crate::App;
use crate::shapes::{self, truthy};
use eframe::egui::{self, vec2, RichText, Sense, Vec2};
use serde_json::Value;

/// Durchgestrichenes Auge
pub(crate) const EYE_OFF: &str = r#"<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z" opacity=".55"/><path d="M4 4l16 16"/>"#;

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
    /// alles auf dieser Ebene auswählen
    Select(String),
    /// Auswahl auf eine neue Ebene
    FromSel(String),
    Merge(String, String),
    Double(String, String),
    /// Zeichnung aufteilen nach …
    Split(&'static str),
    View(&'static str),
    /// Deckkraft einer Ebene in Prozent
    Fade(String, u8),
}

/// Wonach sich die Zeichnung aufteilen lässt (Text nat.dl.by.…)
const SPLITS: [&str; 5] = ["mode", "tool", "depth", "laser", "kind"];

/// Deckkraft in einem Menü (Zeichen-Ebenen und Laser-Ebenen); Some = geändert
pub(crate) fn fade_slider(ui: &mut egui::Ui, tx: &crate::texts::Texts, now: u8) -> Option<u8> {
    let mut v = f64::from(now);
    ui.label(RichText::new(tx.t("laser.view.fade")).color(MUTED));
    let r = ui.add(egui::Slider::new(&mut v, f64::from(crate::laserview::MIN_FADE)..=100.0).step_by(5.0).suffix(" %")).on_hover_text(tx.t("laser.view.fadeTip"));
    (r.changed() && v.round() as u8 != now).then(|| v.round() as u8)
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
    pub(crate) fn layers_scene(&mut self, set: &Value) {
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
        if let Some(k) = set["split"].as_str().and_then(|k| SPLITS.into_iter().find(|s| *s == k)) {
            self.split_layers(k);
        }
        if let Some(v) = set["view"].as_str() {
            dl::set_view(&mut self.project, v);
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
            Act::Select(id) => {
                let on = |s: &Value| dl::free(s) && s[dl::ID] == id.as_str();
                self.ed.sel = self.project.shapes().iter().enumerate().filter(|(_, s)| on(s)).map(|(i, _)| i).collect();
            }
            Act::FromSel(name) => {
                let (first, sel) = (self.layer_nth(1), self.ed.sel.clone());
                self.ed.layer_step(&mut self.project, |p, seed| dl::from_sel(p, &sel, &first, &name, seed));
                if let Some(l) = dl::of(&self.project).last() {
                    dl::choose(&mut self.project, &l.id);
                }
            }
            Act::Merge(a, b) => self.ed.layer_step(&mut self.project, |p, _| dl::merge(p, &a, &b)),
            Act::Double(id, name) => self.ed.layer_step(&mut self.project, |p, seed| dl::double(p, &id, &name, seed)),
            Act::Split(by) => self.split_layers(by),
            Act::View(v) => dl::set_view(&mut self.project, v),
            Act::Fade(id, v) => dl::set_fade(&mut self.project, &id, v),
        }
        self.refresh(false);
    }

    /// Geht das Aufteilen bei der Maschinen-Art des Bettes?
    fn split_ways(&self) -> Vec<&'static str> {
        let mode = self.project.bed_mode(self.project.active);
        SPLITS.into_iter().filter(|k| match *k {
            "mode" => matches!(mode, "mill" | "plasma"),
            "tool" | "depth" => mode == "mill",
            "laser" => mode == "laser",
            _ => true,
        }).collect()
    }

    pub(crate) fn split_layers(&mut self, by: &'static str) {
        let first = self.layer_nth(1);
        let st = crate::settings::Settings::load();
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.lists();
        let tx = &self.tx;
        let named = |list: &[Value], id: &Value, active: Option<usize>| {
            let l = list.iter().find(|t| id.is_string() && t["id"] == *id).or_else(|| list.get(active?))?;
            l["name"].as_str().map(String::from)
        };
        let name = |_: usize, _: usize, s: &Value| -> Option<String> {
            let kind = s["type"].as_str().unwrap_or("");
            match by {
                "mode" => {
                    let m = s["millingMode"].as_str().filter(|m| !m.is_empty()).unwrap_or("outside");
                    if kind == "image" || truthy(s.get("noMill")) {
                        return Some(tx.t(if kind == "image" { "nat.dl.k.image" } else { "nat.dl.k.none" }));
                    }
                    crate::shell::PATH_MODES.iter().find(|p| p.0 == m).map(|p| tx.t(p.1))
                }
                "tool" => named(&lib.tools, &s["toolId"], lib.tool),
                "depth" => s["millingDepth"].as_f64().map(|d| tx.tv("nat.dl.k.depth", &[("d", format!("{} {}", crate::unitfld::fmt_len(d.abs(), 2.0), crate::unitfld::unit()))])),
                "laser" => named(&lib.layers, &s["laserLayerId"], lib.layer),
                _ => {
                    let text = s["groupId"].as_str().is_some_and(|g| g.starts_with("text-")) || s["textData"].is_object();
                    let open = || shapes::shape_to_paths(s).iter().all(|p| !p.closed);
                    Some(tx.t(if text { "nat.dl.k.text" } else if kind == "image" { "nat.dl.k.image" } else if open() { "nat.dl.k.open" } else { "nat.dl.k.closed" }))
                }
            }
        };
        let was = self.ed.pos;
        self.ed.layer_step(&mut self.project, |p, seed| dl::split(p, &first, seed, name));
        let n = dl::of(&self.project).len();
        self.log(if self.ed.pos == was { self.tx.t("nat.dl.splitSame") } else { self.tx.tv("nat.dl.splitDone", &[("n", n.to_string())]) });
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
        let (view, ways) = (dl::view(&self.project), self.split_ways());
        let here: Vec<usize> = list.iter().map(|l| self.project.shapes().iter().filter(|s| s[dl::ID] == l.id.as_str()).count()).collect();
        let (tx, seed, icons, edit) = (&self.tx, &mut self.seed, &mut self.icons, &mut self.lay.edit);
        let from_file = dl::has_file_layers(&self.project);
        theme::window(tx.t("nat.dl.title")).id(egui::Id::unique("draw-layers")).open(&mut open).collapsible(true).resizable(false).default_width(490.0).show(ctx, |ui| {
            ui.set_width(490.0);
            ui.add(egui::Label::new(RichText::new(tx.t("nat.dl.hint")).color(MUTED)).wrap());
            ui.add_space(6.0);
            if !list.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(tx.t("nat.dl.view")).on_hover_text(tx.t("nat.dl.viewTip"));
                    let mut v = view;
                    crate::controls::combo("layer-view").selected_text(tx.t(&format!("nat.dl.view.{v}"))).width(210.0).show_ui(ui, |ui| {
                        for k in dl::VIEWS {
                            ui.selectable_value(&mut v, k, tx.t(&format!("nat.dl.view.{k}")));
                        }
                    });
                    if v != view {
                        act = Some(Act::View(v));
                    }
                    if list.iter().any(|l| l.hidden) && ui.button(tx.t("nat.dl.showAll")).clicked() {
                        act = Some(Act::Set(list.iter().map(|l| Layer { hidden: false, ..l.clone() }).collect()));
                    }
                    if list.iter().any(|l| l.locked) && ui.button(tx.t("nat.dl.unlockAll")).clicked() {
                        act = Some(Act::Set(list.iter().map(|l| Layer { locked: false, ..l.clone() }).collect()));
                    }
                });
                ui.add_space(4.0);
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (i, l) in list.iter().enumerate() {
                    ui.push_id(&l.id, |ui| {
                        ui.horizontal(|ui| {
                            let on = l.id == now;
                            let r = ui.add_enabled_ui(l.free(), |ui| crate::controls::radio(ui, on, "")).inner.on_hover_text(tx.t("nat.dl.nowTip")).on_disabled_hover_text(tx.t("nat.dl.nowOff"));
                            if r.clicked() {
                                act = Some(Act::Choose(l.id.clone()));
                            }
                            let c = l.paint(i);
                            let resp = ui.menu_button("      ", |ui| {
                                egui::Grid::new("layer-colors").spacing(vec2(4.0, 4.0)).show(ui, |ui| {
                                    for (k, hex) in dl::COLORS.iter().enumerate() {
                                        let q = Layer { color: (*hex).into(), ..Default::default() }.paint(0);
                                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                        ui.painter().rect_filled(r.shrink(2.0), 5.0, egui::Color32::from_rgb(q[0], q[1], q[2]));
                                        if q == c || resp.hovered() {
                                            ui.painter().rect_stroke(r, 6.0, egui::Stroke::new(1.5, TEXT), egui::StrokeKind::Inside);
                                        }
                                        if resp.clicked() {
                                            let mut n = list.clone();
                                            n[i].color = (*hex).into();
                                            act = Some(Act::Set(n));
                                            ui.close();
                                        }
                                        if k % 6 == 5 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            })
                            .response;
                            ui.painter().rect_filled(resp.rect.shrink(4.0), 4.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
                            resp.on_hover_text(tx.t("nat.dl.colorTip"));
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
                            // offen lassen, bis etwas gewählt ist: Der Regler für die Deckkraft braucht mehrere Klicks
                            let stay = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                            let more = egui::containers::menu::MenuButton::new("…").config(stay).ui(ui, |ui| {
                                ui.set_min_width(200.0);
                                if ui.add_enabled(l.free() && here[i] > 0, egui::Button::new(tx.t("nat.dl.select"))).clicked() {
                                    act = Some(Act::Select(l.id.clone()));
                                }
                                ui.separator();
                                if ui.button(tx.t("nat.dl.only")).on_hover_text(tx.t("nat.dl.onlyTip")).clicked() {
                                    act = Some(Act::Set(dl::only(&list, &l.id)));
                                }
                                if ui.button(tx.t("nat.dl.lockOthers")).clicked() {
                                    act = Some(Act::Set(dl::lock_others(&list, &l.id)));
                                }
                                ui.separator();
                                if let Some(v) = fade_slider(ui, tx, l.fade.unwrap_or(100)) {
                                    act = Some(Act::Fade(l.id.clone(), v));
                                }
                                ui.separator();
                                for (up, key) in [(true, "nat.dl.up"), (false, "nat.dl.down")] {
                                    let to = dl::shifted(&list, &l.id, up);
                                    if ui.add_enabled(to.is_some(), egui::Button::new(tx.t(key))).clicked() {
                                        act = to.map(Act::Set);
                                    }
                                }
                                ui.separator();
                                let can = count[i] > 0 && !l.hidden && list.len() < dl::MAX;
                                if ui.add_enabled(can, egui::Button::new(tx.t("nat.dl.double"))).on_hover_text(tx.t("nat.dl.doubleTip")).clicked() {
                                    let name = (2..).map(|n| format!("{} {n}", l.name)).find(|n| !list.iter().any(|o| &o.name == n)).unwrap_or_default();
                                    act = Some(Act::Double(l.id.clone(), name));
                                }
                                if list.len() > 1 {
                                    ui.menu_button(tx.t("nat.dl.merge"), |ui| {
                                        for o in list.iter().filter(|o| o.id != l.id) {
                                            let ok = dl::can_merge(&list, &l.id, &o.id, count[i]);
                                            if ui.add_enabled(ok, egui::Button::new(&o.name)).on_disabled_hover_text(tx.t("nat.dl.mergeNo")).clicked() {
                                                act = Some(Act::Merge(l.id.clone(), o.id.clone()));
                                            }
                                        }
                                    });
                                }
                                if act.as_ref().is_some_and(|a| !matches!(a, Act::Fade(..))) {
                                    ui.close();
                                }
                            });
                            more.0.on_hover_text(tx.t("nat.dl.more"));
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
                if ui.add_enabled(n_sel > 0 && list.len() < dl::MAX, egui::Button::new(tx.t("nat.dl.fromSel"))).on_disabled_hover_text(tx.t("nat.dl.putNone")).clicked() {
                    act = Some(Act::FromSel(if list.is_empty() { first_two[1].clone() } else { next.clone() }));
                }
                ui.menu_button(tx.t("nat.dl.split"), |ui| {
                    for k in &ways {
                        if ui.button(tx.t(&format!("nat.dl.by.{k}"))).clicked() {
                            act = Some(Act::Split(k));
                        }
                    }
                })
                .response
                .on_hover_text(tx.t("nat.dl.splitTip"));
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

    /// Anzeigen unten links auf der Zeichenfläche, von unten nach oben: Zeichen-Ebene, was unsichtbar gelasert wird, Drehachse
    pub(crate) fn canvas_chips(&mut self, ui: &mut egui::Ui, vr: egui::Rect) {
        let mut at = vr.left_bottom() + vec2(30.0, -58.0);
        self.layers_chip(ui, &mut at);
        let n = crate::laserview::in_secret(self.project.shapes());
        if n > 0 && self.chip(ui, &mut at, "laser-view-chip", &[(&self.tx.tv("laser.view.chip", &[("n", n.to_string())]), WARNING)], "laser.view.chipTip") {
            let all: Vec<String> = crate::laserview::of(&self.project).into_iter().map(|x| x.0).collect();
            self.laser_view_set(&all, |_, f| f.hidden = false);
        }
        if crate::bandview::shown() && self.chip(ui, &mut at, "rotary-chip", &[(&self.tx.t("rot.chip"), TEXT), (&self.tx.t("rot.chipOff"), theme::ACCENT_HOVER)], "rot.chipTip") {
            self.rotary_off();
        }
    }

    /// Ein Schild; die Teile nebeneinander, jeder in seiner Farbe. true = angeklickt
    fn chip(&self, ui: &mut egui::Ui, at: &mut egui::Pos2, id: &str, parts: &[(&str, egui::Color32)], tip: &str) -> bool {
        let gs: Vec<_> = parts.iter().map(|(t, c)| ui.painter().layout_no_wrap(t.to_string(), theme::font(10.5, theme::W::Semi), *c)).collect();
        let w = gs.iter().map(|g| g.size().x).sum::<f32>() + 12.0 * (gs.len() - 1) as f32;
        let r = egui::Rect::from_min_size(*at, vec2(w + 18.0, gs[0].size().y + 10.0));
        let resp = ui.interact(r, egui::Id::unique(id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(self.tx.t(tip));
        let label = parts.iter().map(|p| p.0).collect::<Vec<_>>().join(" ");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        ui.painter().rect(r, 6.0, theme::BG_PANEL, egui::Stroke::new(1.0, if resp.hovered() || resp.has_focus() { ACCENT } else { theme::BORDER }), egui::StrokeKind::Inside);
        let mut x = r.min + vec2(9.0, 5.0);
        for (i, (g, (_, c))) in gs.into_iter().zip(parts).enumerate() {
            if i > 0 {
                ui.painter().line_segment([x + vec2(-6.0, 1.0), x + vec2(-6.0, g.size().y - 1.0)], egui::Stroke::new(1.0, theme::BORDER));
            }
            let dx = g.size().x + 12.0;
            ui.painter().galley(x, g, *c);
            x.x += dx;
        }
        at.y -= r.height() + 5.0;
        resp.clicked()
    }

    /// gewählte Zeichen-Ebene und was nicht gefertigt wird; Klick öffnet das Fenster
    fn layers_chip(&mut self, ui: &mut egui::Ui, at: &mut egui::Pos2) {
        let list = dl::of(&self.project);
        let Some(now) = dl::target(&self.project, &list) else { return };
        let left = crate::facts::of(&self.project).left_out;
        let mut text = self.tx.tv("nat.dl.chip", &[("name", now.name.clone())]);
        if left > 0 {
            text += &format!("  ·  {}", self.tx.tv("nat.dl.chipLeft", &[("n", left.to_string())]));
        }
        if self.chip(ui, at, "draw-layer-chip", &[(&text, if left > 0 { WARNING } else { TEXT })], "nat.dl.chipTip") {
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
    #[test]
    fn every_choice_has_a_name_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            let keys = dl::VIEWS.iter().map(|k| format!("nat.dl.view.{k}")).chain(SPLITS.iter().map(|k| format!("nat.dl.by.{k}")));
            for k in keys.chain(["none", "image", "text", "open", "closed", "depth"].iter().map(|k| format!("nat.dl.k.{k}"))) {
                assert_ne!(tx.t(&k), k, "{lang}");
            }
        }
    }
}
