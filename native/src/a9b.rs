//! PAKET A9b im Probestück: verknüpfte Kopien (linked.rs), mm/Zoll (unitfld.rs) und Neu-Importieren (reimpwin.rs).
//! Hier nur der Zustand (ein Feld in App), die Befehle und der Aufruf je Bild.
use crate::editcmd::Msg;
use crate::linked;
use crate::App;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};

/// Befehle, die das Paket bedient
pub const WORKS: [&str; 5] = ["duplicateLinked", "unlink", "selectOriginal", "selectLinked", "reimport"];

pub fn works(name: &str) -> bool {
    WORKS.contains(&name)
}

#[derive(Default)]
pub struct A9b {
    /// Zeichnung neu einlesen (reimpwin.rs)
    pub re: crate::reimpwin::Reimp,
}

impl A9b {
    /// beim Start: gespeicherte Einheit (mm/Zoll) einstellen
    pub fn new() -> Self {
        crate::unitfld::load(&crate::settings::Settings::load());
        A9b::default()
    }
}

/// Farbe der Verknüpfungen (LINK in linkedw.rs)
const LINK: Color32 = Color32::from_rgb(0xb4, 0x8c, 0xff);

impl App {
    /// einmal je Bild
    pub(crate) fn a9b_windows(&mut self, ctx: &egui::Context) {
        self.reimport_windows(ctx);
        // „Größe von der Steuerung lesen“: Antwort auf $$ (rpjob.rs)
        self.rp_sync_poll();
        // Meldungen der verknüpften Kopien aus dem letzten Rückgängig-Schritt
        if !self.ed.notes.is_empty() {
            let n = std::mem::take(&mut self.ed.notes);
            self.edit_log(n);
        }
        // Schritt über mehrere Betten: dort seitdem geändert, nicht mitgenommen (move_tagged in src-ui/bedst.rs)
        if !self.ed.stuck.is_empty() {
            let beds: Vec<String> = std::mem::take(&mut self.ed.stuck).into_iter().map(|i| self.bed_label(i)).collect();
            self.log(self.tx.tv("reimp.undoStuck", &[("beds", beds.join(", "))]));
        }
    }

    /// Tasten (Entwurfs-Seite, vor a2_keys, sonst nähme Strg+D das Alt+Strg+D): Alt+Strg/⌘+D = verknüpft duplizieren
    pub(crate) fn a9b_keys(&mut self, ctx: &egui::Context) {
        if self.a2.search.open || self.a2.dup.open || self.a2.start.open || self.safe_asking() || ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if ctx.input_mut(|i| crate::basecmd::take_key(i, egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::D)) {
            self.a9b_command("duplicateLinked");
        }
    }

    /// Befehl aus einer Leiste oder dem Rechtsklick-Menü; false = nicht von hier
    pub(crate) fn a9b_command(&mut self, name: &str) -> bool {
        match name {
            "duplicateLinked" => self.edit_run(linked::duplicate_linked),
            "reimport" => self.reimport_open(),
            "unlink" => {
                let sel = self.ed.sel.clone();
                self.edit_run(|s, _, _| linked::unlink(s, &sel));
            }
            "selectOriginal" => match linked::select_original(&self.project, &self.ed.sel) {
                Ok(s) => self.ed.sel = s,
                Err(m) if m.key == "link.originalElsewhere" => {
                    let bed = match linked::original_bed(&self.project, &self.ed.sel) {
                        Some(i) => self.bed_label(i),
                        None => "?".into(),
                    };
                    self.edit_log(vec![Msg::new("link.originalElsewhere").var("bed", bed)]);
                }
                Err(m) => self.edit_log(vec![m]),
            },
            "selectLinked" => match linked::select_family(self.project.shapes(), &self.ed.sel) {
                Ok(s) => {
                    let n = s.len();
                    self.ed.sel = s;
                    self.edit_log(vec![Msg::new("link.selected").var("n", n.to_string())]);
                }
                Err(m) => self.edit_log(vec![m]),
            },
            _ => return false,
        }
        true
    }

    /// Einheit wählen und merken (unit_choose in src-ui/unitset.rs); nur Anzeige und Eingabe
    pub(crate) fn unit_choose(&mut self, inch: bool) {
        if inch == crate::unitfld::inch() {
            return;
        }
        crate::unitfld::set(inch);
        crate::rpanel::store_keys(self, &[(crate::unitfld::KEY, if inch { "in" } else { "mm" }.into())]);
    }

    /// Name eines Bettes (bed_name in src-ui/bedst.rs)
    pub(crate) fn bed_label(&self, i: usize) -> String {
        // nur den einen Namen lesen: infos() zählt alle Teile aller Betten (je Bild und Bett viel zu teuer)
        let name = self.project.bed_name(i);
        if name.is_empty() {
            self.tx.tv("bed.name", &[("n", (i + 1).to_string())])
        } else {
            name
        }
    }

    /// Punkte-Werkzeug: eine verknüpfte Kopie darf es nicht nehmen (lk_guard). true = gesperrt
    pub(crate) fn guard_linked(&mut self, i: usize) -> bool {
        let locked = self.project.shapes().get(i).is_some_and(crate::linkedcopies::is_linked);
        if locked {
            self.edit_log(vec![Msg::new("link.nodeBlocked")]);
        }
        locked
    }

    /// Ketten-Abzeichen an Kopien (hohl) und Originalen mit Kopien (gefüllt); gestrichelter Umriss der Familie (lk_draw)
    pub(crate) fn link_overlay(&self, p: &egui::Painter, vr: Rect) {
        let list = self.project.shapes();
        if !crate::facts::of(&self.project).linked {
            return;
        }
        let refs = linked::referenced(&self.project);
        if refs.is_empty() {
            return;
        }
        let v = &self.view;
        let scr = |x: f64, y: f64| v.to_screen(vr, x as f32, y as f32);
        let id = |s: &serde_json::Value| s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let is_l = crate::linkedcopies::is_linked;
        // Teile in der Reihenfolge, in der sie zuerst vorkommen
        let mut units: Vec<(String, Vec<serde_json::Value>, bool)> = Vec::new();
        for s in list.iter().filter(|s| !crate::drawlayers::hidden(s) && !crate::laserview::hidden(s)) {
            let copy = is_l(s);
            let orig = refs.contains(&id(s));
            if !copy && !orig {
                continue;
            }
            let base = s.get("groupId").filter(|g| crate::shapes::truthy(Some(g))).and_then(|g| g.as_str()).map(String::from).unwrap_or_else(|| id(s));
            let k = format!("{base}{}", if copy { "|c" } else { "|o" });
            match units.iter_mut().find(|u| u.0 == k) {
                Some(u) => u.1.push(s.clone()),
                None => units.push((k, vec![s.clone()], !copy)),
            }
        }
        // Familie der Auswahl gestrichelt
        let sel_ids: Vec<String> = self.ed.selected(&self.project).iter().map(|s| id(s)).collect();
        let roots: Vec<String> = self.ed.selected(&self.project).iter().map(|s| if is_l(s) { s["link"]["of"].as_str().unwrap_or("").to_string() } else { id(s) }).collect();
        if !roots.is_empty() {
            let st = Stroke::new(1.6, LINK);
            for s in list {
                let i = id(s);
                if sel_ids.contains(&i) {
                    continue;
                }
                let own = roots.contains(&i) && refs.contains(&i);
                if !own && !(is_l(s) && s["link"]["of"].as_str().is_some_and(|o| roots.iter().any(|r| r == o))) {
                    continue;
                }
                for path in crate::shapes::shape_to_paths(s) {
                    if path.pts.len() < 2 {
                        continue;
                    }
                    let mut pts: Vec<Pos2> = path.pts.iter().map(|q| scr(q.x, q.y)).collect();
                    if path.closed {
                        pts.push(pts[0]);
                    }
                    p.extend(egui::Shape::dashed_line(&pts, st, 5.0, 4.0));
                }
            }
        }
        for (_, shapes_, original) in units {
            let Some(b) = crate::shapes::group_bounds(&shapes_) else { continue };
            let c = scr(b.min_x, b.max_y);
            chain(p, Pos2::new(c.x - 12.0, c.y - 12.0), original);
        }
    }
}

/// Kleines Ketten-Zeichen: zwei runde Glieder unter 45° (chain in linkedw.rs)
fn chain(p: &egui::Painter, c: Pos2, filled: bool) {
    p.circle(c, 8.0, if filled { LINK } else { Color32::from_rgba_unmultiplied(20, 20, 30, 217) }, Stroke::new(1.2, LINK));
    let col = if filled { Color32::from_rgb(0x1b, 0x10, 0x30) } else { LINK };
    let (s, co) = (-std::f32::consts::FRAC_PI_4).sin_cos();
    for dx in [-2.6f32, 2.6] {
        let pts: Vec<Pos2> = (0..=24)
            .map(|k| {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                let (x, y) = (dx + 3.6 * a.cos(), 2.3 * a.sin());
                Pos2::new(c.x + x * co - y * s, c.y + x * s + y * co)
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(1.6, col)));
    }
}
