//! RECHTSKLICK-MENÜ AUF DER ZEICHENFLÄCHE WIE IN DER APP – src-ui/ctxh.rs (shape_menu / canvas_menu, ctx_canvas_menu).
//! Rechtsklick auf eine Form wählt sie aus (wenn sie es noch nicht ist) und zeigt das Formen-Menü; auf leerer Fläche
//! das Flächen-Menü. Jeder Eintrag ruft denselben Befehl wie Leiste und Menü (App::a2_command → App::command).
//! Einträge, die das Probestück noch nicht kann, sind grau mit Hinweis „noch nicht im Probestück“.
use crate::App;
use eframe::egui::{self, Response};
use serde_json::Value;
use std::borrow::Cow;

/// Ein Eintrag: Text, Befehl, Taste, gesperrt
pub enum Entry {
    Item(String, Cow<'static, str>, Option<String>, bool),
    /// Text, Befehl, Farbe (Laser-Ebene mit Farbfeld)
    Color(String, String, String),
    Sub(String, Vec<Entry>, bool),
    Sep,
}

fn ctrl(k: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{k}")
    } else {
        format!("Ctrl+{k}")
    }
}

fn ty(s: &Value) -> &str {
    s.get("type").and_then(Value::as_str).unwrap_or("")
}

impl App {
    fn it(&self, key: &str, cmd: &'static str, kbd: Option<String>, off: bool) -> Entry {
        Entry::Item(self.tx.t(key), cmd.into(), kbd, off)
    }

    /// Menü für die Auswahl (shape_menu)
    pub(crate) fn shape_menu(&self) -> Vec<Entry> {
        let sel: Vec<&Value> = self.ed.selected(&self.project);
        let n = sel.len();
        // Einheiten: Gruppen zählen einmal
        let mut units = std::collections::BTreeSet::new();
        for s in &sel {
            units.insert(s.get("groupId").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("#{}", s.get("id").and_then(Value::as_str).unwrap_or(""))));
        }
        let units = units.len();
        let grouped = sel.iter().any(|s| s.get("groupId").and_then(Value::as_str).is_some());
        let kind = self.project.bed_mode(self.project.active).to_string();
        let (copies, originals) = crate::linked::state(&self.project, &self.ed.sel);
        let alt_d = if cfg!(target_os = "macos") { format!("⌥{}", ctrl("D")) } else { format!("Alt+{}", ctrl("D")) };
        let mut out = vec![
            self.it("cm.cut", "cut", Some(ctrl("X")), false),
            self.it("cm.copy", "copy", Some(ctrl("C")), false),
            self.it("cm.paste", "paste", Some(ctrl("V")), !self.ed.has_clip()),
            self.it("cm.duplicate", "duplicate", Some(ctrl("D")), false),
            self.it("cm.array", "array", None, false),
            Entry::Sub(
                self.tx.t("cm.linked"),
                vec![
                    self.it("cm.dupLinked", "duplicateLinked", Some(alt_d), false),
                    self.it("cm.selectOriginal", "selectOriginal", None, copies == 0),
                    self.it("cm.selectLinked", "selectLinked", None, copies == 0 && originals == 0),
                    self.it("cm.unlink", "unlink", None, copies == 0),
                ],
                false,
            ),
            Entry::Sep,
            self.it("cm.delete", "delete", Some(self.tx.t("cm.keyDel")), false),
            Entry::Sub(
                self.tx.t("cm.selectSim"),
                vec![self.it("cm.selectOpen", "selectOpen", None, false), self.it("cm.selectSameLayer", "selectSameLayer", None, false), self.it("cm.selectSameSize", "selectSameSize", None, false)],
                false,
            ),
            self.it("cm.autoModes", "autoModes", None, false),
            Entry::Sep,
            self.it("cm.group", "group", Some(ctrl("G")), n < 2),
            self.it("cm.ungroup", "ungroup", Some(ctrl("U")), !grouped),
            Entry::Sep,
            self.it("cm.reimport", "reimport", None, false),
            self.it("cm.heal", "heal", None, false),
        ];
        // Teil eines Musters (patterns.rs)
        if self.pattern_selected() {
            let items = vec![self.it("nat.pat.source", "patternSource", None, false), self.it("nat.pat.all", "patternAll", None, false), self.it("nat.pat.free", "patternFree", None, false)];
            out.splice(0..0, [Entry::Sub(self.tx.t("nat.pat.title"), items, false), Entry::Sep]);
        }
        // Lauf eines Generators in der Auswahl: zuerst „Mit Generator bearbeiten“ (genedit.rs)
        if self.gen_run_selected() {
            out.splice(0..0, [self.it("gen.edit", "editGenerator", None, false), Entry::Sep]);
        }
        if self.card_run_selected() {
            out.insert(1, self.it("tcard.readTitle", "testCardRead", None, false));
        }
        // neu einlesen nur, wenn eine gewählte Form aus einer Datei stammt (canReimport)
        if !sel.iter().any(|s| crate::reimpwin::can_reimport(s)) {
            out.retain(|e| !matches!(e, Entry::Item(_, c, ..) if c == "reimport"));
        }
        if kind == "mill" {
            out.push(self.it("cm.relief", "relief", None, false));
        }
        if kind != "plasma" {
            let mut deco = vec![self.it("deco.texture", "texture", None, false)];
            if kind != "laser" {
                deco.push(self.it("deco.ridge", "ridge", None, false));
                deco.push(self.it("deco.moulding", "moulding", None, false));
            }
            out.push(Entry::Sub(self.tx.t("cm.deco"), deco, false));
        }
        out.extend([
            self.it("cm.keepOut", "keepOut", None, false),
            self.it("cm.front", "toFront", None, false),
            self.it("cm.back", "toBack", None, false),
            Entry::Sep,
            Entry::Sub(
                self.tx.t("cm.transform"),
                vec![
                    self.it("cm.rotateLeft", "rotateLeft", None, false),
                    self.it("cm.rotateRight", "rotateRight", None, false),
                    self.it("cm.mirrorH", "mirrorH", None, false),
                    self.it("cm.mirrorV", "mirrorV", None, false),
                    self.it("cm.shear", "shear", None, false),
                ],
                false,
            ),
            Entry::Sub(
                self.tx.t(if units < 2 { "cm.alignBed" } else { "cm.align" }),
                vec![
                    self.it("cm.alignLeft", "alignLeft", None, false),
                    self.it("cm.alignCenterH", "alignCenterH", None, false),
                    self.it("cm.alignRight", "alignRight", None, false),
                    self.it("cm.alignTop", "alignTop", None, false),
                    self.it("cm.alignCenterV", "alignCenterV", None, false),
                    self.it("cm.alignBottom", "alignBottom", None, false),
                    Entry::Sep,
                    self.it("cm.distributeH", "distributeH", None, units < 3),
                    self.it("cm.distributeV", "distributeV", None, units < 3),
                ],
                false,
            ),
            Entry::Sub(
                self.tx.t("cm.combine"),
                vec![
                    self.it("cm.union", "boolUnion", None, n < 2),
                    self.it("cm.subtract", "boolSubtract", None, n < 2),
                    self.it("cm.intersect", "boolIntersect", None, n < 2),
                    Entry::Sep,
                    self.it("cm.offset", "offset", None, false),
                ],
                false,
            ),
            self.it("cm.toPath", "toPath", None, !sel.iter().any(|s| !matches!(ty(s), "polyline" | "image"))),
            self.it("cm.toImage", "toImage", None, !sel.iter().any(|s| ty(s) != "image")),
            self.it("cm.textOnPath", "textOnPath", None, n < 1),
            self.it("cm.textInShape", "textInShape", None, n < 1),
            self.it("cm.warp", "warp", None, n < 1),
            self.it("cm.centreLine", "centreLine", None, n < 1),
            self.it("cm.simplify", "simplify", None, !sel.iter().any(|s| ty(s) == "polyline")),
            self.it("cm.dedupe", "dedupe", None, false),
            self.it("cm.cutStart", "cutStart", None, false),
            self.it("cm.reverseDir", "reverseDir", None, false),
        ]);
        out.extend(self.layer_entries(&sel));
        out.extend(self.draw_layer_entries());
        out.push(Entry::Sep);
        out.push(self.export_entries(false, self.tx.tv("cm.exportSel", &[("n", n.to_string())]), false));
        out
    }

    /// Menü auf leerer Fläche (canvas_menu)
    pub(crate) fn canvas_menu(&self) -> Vec<Entry> {
        let any = !self.project.shapes().is_empty();
        vec![
            self.it("cm.paste", "paste", Some(ctrl("V")), !self.ed.has_clip()),
            self.it("cm.import", "importFile", Some(ctrl("I")), false),
            self.it("cm.reimport", "reimport", None, crate::reimpwin::known_sources(&self.project).is_empty()),
            Entry::Sep,
            self.it("cm.selectAll", "selectAll", Some(ctrl("A")), !any),
            self.it("cm.dedupe", "dedupe", None, !any),
            self.it("cm.selectOpen", "selectOpen", None, !any),
            self.it("cm.autoModes", "autoModes", None, !any),
            self.export_entries(true, self.tx.t("cm.exportAll"), !any),
            Entry::Sep,
            self.it("cm.zoomFit", "zoomFit", Some("F".into()), false),
        ]
    }

    /// Rechtsklick auf der Zeichenfläche (hit = Form unter der Maus)
    pub(crate) fn ctx_menu(&mut self, resp: &Response, hit: Option<usize>, at: [f64; 2]) {
        if resp.secondary_clicked() {
            let in_box = self.ed.bounds(&self.project).is_some_and(|b| at[0] >= b.min_x && at[0] <= b.max_x && at[1] >= b.min_y && at[1] <= b.max_y);
            if let Some(i) = hit {
                if !self.ed.sel.contains(&i) {
                    self.ed.click(&self.project, Some(i), false, false);
                }
            }
            self.a2.ctx_on_sel = hit.is_some() || (!self.ed.sel.is_empty() && in_box);
            self.a2.ctx_entries = Some(if self.a2.ctx_on_sel { self.shape_menu() } else { self.canvas_menu() });
        }
        let Some(entries) = self.a2.ctx_entries.take() else { return };
        let mut run: Option<String> = None;
        let shown = resp.context_menu(|ui| {
            ui.set_min_width(220.0);
            self.menu_entries(ui, &entries, &mut run);
        });
        if shown.is_some() && run.is_none() {
            self.a2.ctx_entries = Some(entries);
        }
        if let Some(c) = run {
            self.command(&c);
        }
    }

    fn menu_entries(&self, ui: &mut egui::Ui, list: &[Entry], run: &mut Option<String>) {
        for e in list {
            match e {
                Entry::Sep => {
                    ui.separator();
                }
                Entry::Item(label, cmd, kbd, off) => {
                    let ok = !off && self.a2_works(cmd);
                    let mut b = egui::Button::new(label.as_str());
                    if let Some(k) = kbd {
                        b = b.shortcut_text(k.as_str());
                    }
                    let r = ui.add_enabled(ok, b);
                    let r = if !off && !ok { r.on_disabled_hover_text(self.tx.t("nat.notYet")) } else { r };
                    if r.clicked() {
                        *run = Some(cmd.to_string());
                        ui.close();
                    }
                }
                Entry::Color(label, cmd, color) => {
                    // Farbfeld vor dem Namen: Platz im Text freihalten
                    let r = ui.add(egui::Button::new(format!("      {label}")));
                    let sw = egui::Rect::from_center_size(egui::pos2(r.rect.min.x + 13.0, r.rect.center().y), egui::Vec2::splat(11.0));
                    ui.painter().rect_filled(sw, 3, crate::libtab::hex(color));
                    if r.clicked() {
                        *run = Some(cmd.clone());
                        ui.close();
                    }
                }
                Entry::Sub(label, items, off) => {
                    ui.add_enabled_ui(!off, |ui| {
                        ui.menu_button(label.as_str(), |ui| {
                            ui.set_min_width(200.0);
                            self.menu_entries(ui, items, run);
                        });
                    });
                }
            }
        }
    }
}
