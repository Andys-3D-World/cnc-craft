//! SIMULATION: was am Programm auffällt (update_notes in src-ui/simw.rs) und Text zum Rohteil der Drehbank (latheStock).
//! Unterteil von simtab.rs. Die Liste zeigt die nicht nachgebildeten Befehle und – bei einer geöffneten Datei – die
//! Funde der Datei-Prüfung (jobwins.rs, Texte `fcheck.*`); ein Klick springt zur Zeile. Schickt nichts.
use super::*;
use crate::settings::Settings;

/// so viele Funde der Datei werden gezeigt
const MAX_ISSUES: usize = 50;

#[derive(Default)]
pub struct Found {
    prog: Option<Arc<Program>>,
    /// Funde der Datei: Zeile (0-basiert), Regel
    issues: Vec<(u32, String)>,
    /// die Prüfung läuft noch
    rx: Option<mpsc::Receiver<Vec<(u32, String)>>>,
    /// „Rohteil Ø …“ zum Drehbank-Programm
    lathe: String,
    /// so heißt die Fremddatei, die gerade der Job ist (Kennung des Ladens); eigener G-Code wird nicht geprüft
    pub file_job: Option<u64>,
}

/// Funde aus check_file_lines in Zeilen und Regeln
pub fn issue_rows(v: &[Value]) -> Vec<(u32, String)> {
    v.iter().filter_map(|i| Some((u32::try_from(i["line"].as_u64()?.checked_sub(1)?).ok()?, i["rule"].as_str()?.to_string()))).collect()
}

/// „Rohteil Ø 30 mm, 60 mm vor dem Futter“ aus den Einstellungen von „Drehen“
pub fn lathe_text(st: &Settings, tx: &crate::texts::Texts) -> String {
    let raw = st.get(crate::lathewin::KEY).and_then(|r| serde_json::from_str::<Value>(&r).ok()).unwrap_or(Value::Null);
    let set = crate::latheset::clean(&raw);
    let n = |k: &str| crate::jsmath::js_num(set["job"][k].as_f64().unwrap_or(0.0));
    tx.tv("sim.latheStock", &[("d", n("stockD")), ("l", n("stickOut"))])
}

impl App {
    /// einmal je Programm: Funde und Rohteil-Text
    fn sim_found(&mut self) {
        if let Some(rows) = self.rest.found.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            (self.rest.found.issues, self.rest.found.rx) = (rows, None);
        }
        let Some(d) = &self.sim.data else { return };
        if self.rest.found.prog.as_ref().is_some_and(|p| Arc::ptr_eq(p, &d.prog)) {
            return;
        }
        let st = Settings::load();
        let mode = self.project.bed_mode(self.project.active).to_string();
        let job = self.runner.job.as_ref().filter(|j| d.source == Source::Job && self.rest.found.file_job == Some(j.id) && d.text.split('\n').eq(j.lines.iter().map(String::as_str)));
        let s_max = crate::gcode::laser_s_max(&st, &self.tx);
        // ein Job aus einer Datei ist hier Zeile für Zeile derselbe Text
        let check = match (d.source, job) {
            (Source::File, _) => Some(mode),
            (_, Some(j)) => Some(j.mode.clone()),
            _ => None,
        };
        // im eigenen Faden: bei Millionen Zeilen dauert das Sekunden
        let rx = check.and_then(|mode| {
            let (tx, rx) = mpsc::channel();
            let (text, ctx) = (d.text.clone(), self.sim.ctx.clone());
            let run = move || {
                let lines: Vec<String> = text.lines().map(str::to_string).collect();
                drop(text);
                let _ = tx.send(issue_rows(&crate::jobwins::check_file_lines(&lines, &mode, s_max)));
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            };
            std::thread::Builder::new().name("sim-found".into()).spawn(run).ok().map(|_| rx)
        });
        let f = &mut self.rest.found;
        f.prog = Some(d.prog.clone());
        f.issues = vec![];
        f.rx = rx;
        f.lathe = lathe_text(&st, &self.tx);
    }

    /// Legende unten links in der Drehteil-Ansicht
    pub(super) fn sim_lathe_legend(&mut self, ui: &egui::Ui, r: Rect) {
        self.sim_found();
        let p = ui.painter_at(r);
        let g = p.layout_no_wrap(self.rest.found.lathe.clone(), theme::font(9.4, W::Regular), MUTED);
        let box_r = Rect::from_min_size(pos2(r.min.x + 12.0, r.max.y - 32.0), g.size() + vec2(16.0, 10.0));
        p.rect_filled(box_r, 6.0, Color32::from_rgba_unmultiplied(14, 14, 18, 204));
        p.galley(box_r.min + vec2(8.0, 5.0), g, MUTED);
    }

    pub(super) fn sim_notes_box(&mut self, ui: &mut egui::Ui) {
        self.sim_found();
        let Some(p) = self.sim.prog() else { return };
        let issues = &self.rest.found.issues;
        let total = p.notes.len() + issues.len();
        if total == 0 {
            return;
        }
        let tx = &self.tx;
        let mut rows: Vec<(u32, String)> = p.notes.iter().map(|n| (n.line, self.note_text(n))).collect();
        let title = tx.t(if rows.is_empty() { "sim.fileTitle" } else { "sim.noteTitle" });
        rows.extend(issues.iter().take(MAX_ISSUES).map(|(l, rule)| (*l, tx.t(&format!("fcheck.{rule}")))));
        let more = issues.len().saturating_sub(MAX_ISSUES);
        let mut jump = None;
        sim_box(ui, &format!("⚠ {title}"), &total.to_string(), WARNING, |ui| {
            egui::ScrollArea::vertical().id_salt("sim-notes").max_height(130.0).auto_shrink([false, true]).show(ui, |ui| {
                for (line, text) in &rows {
                    let mut job = LayoutJob::default();
                    let lf = TextFormat { font_id: theme::mono(9.4), color: WARNING, ..Default::default() };
                    job.append(&tx.tv("sim.warnLine", &[("n", (line + 1).to_string())]), 0.0, lf);
                    job.append(text, 6.0, TextFormat { font_id: theme::font(9.4, W::Regular), color: MUTED, ..Default::default() });
                    let bg = ui.painter().add(egui::Shape::Noop);
                    let resp = ui.add(egui::Label::new(job).wrap().sense(Sense::click()));
                    if resp.hovered() {
                        ui.painter().set(bg, egui::Shape::rect_filled(resp.rect.expand(2.0), 3.0, Color32::from_white_alpha(13)));
                    }
                    if resp.clicked() {
                        jump = Some(*line);
                    }
                }
                if more > 0 {
                    ui.label(RichText::new(format!("… +{more}")).color(DIM));
                }
            });
        });
        if let Some(l) = jump {
            self.sim.jump_to_line(l, true);
        }
    }

    /// Drehachse: in der Konsole sagen, was die Simulation zeigt (btn-simulate in main.ts)
    pub(crate) fn sim_rotary_note(&mut self, st: &Settings) {
        let mode = self.project.bed_mode(self.project.active);
        if !matches!(mode, "mill" | "laser") {
            return;
        }
        if let Some(t) = rotary_note(&crate::rpjob::rotary_load(st), &self.tx) {
            self.log(t);
        }
    }
}

pub fn rotary_note(rot: &Value, tx: &crate::texts::Texts) -> Option<String> {
    if rot["on"] != true {
        return None;
    }
    let shape = rot["shape"].as_str().unwrap_or("round");
    Some(if shape == "round" {
        tx.tv("rot.simFlat", &[("d", crate::jsmath::js_num(rot["diameter"].as_f64().unwrap_or(0.0)))])
    } else {
        tx.tv("rot.simShape", &[("name", tx.t(&format!("rot.shape.{shape}")))])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_of_a_file_point_to_their_lines() {
        let lines: Vec<String> = ["G21", "G0 X1", "G1 XNaN F100", "M3 S1000"].iter().map(|s| s.to_string()).collect();
        let rows = issue_rows(&crate::jobwins::check_file_lines(&lines, "mill", 1000.0));
        assert!(rows.iter().any(|(l, r)| *l == 2 && r == "broken-value"), "{rows:?}");
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for (_, r) in &rows {
                assert!(tx.has_key(&format!("fcheck.{r}")), "{l} {r}");
            }
        }
    }

    #[test]
    fn lathe_and_rotary_texts() {
        let tx = crate::texts::Texts::new("de");
        let st = Settings::from_map([(crate::lathewin::KEY.to_string(), r#"{"job":{"stockD":42,"stickOut":80}}"#.to_string())].into_iter().collect());
        let t = lathe_text(&st, &tx);
        assert!(t.contains("42") && t.contains("80") && !t.contains('{'), "{t}");
        assert_eq!(rotary_note(&json!({ "on": false }), &tx), None);
        let t = rotary_note(&json!({ "on": true, "shape": "round", "diameter": 60 }), &tx).unwrap();
        assert!(t.contains("60") && !t.contains('{'), "{t}");
        let t = rotary_note(&json!({ "on": true, "shape": "rect" }), &tx).unwrap();
        assert!(!t.contains('{') && !t.contains("rot.shape"), "{t}");
    }
}
