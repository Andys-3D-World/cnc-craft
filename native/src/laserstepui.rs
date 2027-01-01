//! FRÄSEN UND LASERN IN EINEM AUFTRAG – Bedienung: Haken „Mit dem Laser“ an der Form, die zwei Schritte unter der Job-Leiste,
//! Abschnitt im Reiter „Auftrag“ (Zustand der Maschine, Umstellen, Lage des Laser-Kopfs). Regeln: laserstep.rs.
//!
//! SICHERHEIT: Der Schritt lässt sich nur wechseln, solange nichts läuft. „Umstellen“ fährt nichts und startet nichts: Spindel
//! aus, dann eine Zeile, dann `$$` lesen. Das Messen des Kopfs liest nur Positionen, gefahren wird mit den gewöhnlichen
//! Tasten.
use crate::laserstep::{self, Head, Tool};
use crate::probeio::Pio;
use crate::rpanel::store_keys;
use crate::setpage::Done;
use crate::settings::Settings;
use crate::theme::{self, ACCENT, BG_INPUT, BORDER, MUTED, TEXT, WARNING, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind};

const STRIP_H: f32 = 30.0;
const WRITE_MS: f64 = 5000.0;

#[derive(Default)]
pub struct StepUi {
    /// Maschinen-Position mit dem Fräser bzw. dem Laserpunkt über der Marke
    cutter: Option<[f64; 2]>,
    dot: Option<[f64; 2]>,
    /// Texte der Felder: Versatz X, Y, Nummer Laser, Nummer Spindel
    bufs: [String; 4],
}

/// Zeilen schicken, dann `$$` lesen. Ein Stopp dazwischen beendet die Reihe
pub fn run_switch(io: &Pio, lines: &[String]) -> Done {
    for l in lines {
        if io.stopped() {
            return Done::Step { ok: false };
        }
        let a = io.send_and_wait(l, WRITE_MS, false);
        if !a.ok {
            return Done::Step { ok: false };
        }
    }
    if io.stopped() {
        return Done::Step { ok: false };
    }
    let a = io.send_and_wait("$$", 6000.0, false);
    Done::Step { ok: a.ok }
}

impl App {
    fn mill_bed(&self) -> bool {
        self.project.machine_mode(self.project.active) == "mill"
    }

    /// Schritt des Programms, das jetzt gebaut würde: 1 Fräsen (der Laser kommt noch), 2 Lasern, 0 gewöhnlicher Job
    pub(crate) fn step_now(&self) -> u8 {
        if self.project.laser_step() {
            2
        } else if self.mill_bed() && crate::facts::of(&self.project).steps.1 > 0 {
            1
        } else {
            0
        }
    }

    /// Name des Programms mit dem Schritt
    pub(crate) fn step_label(&self, name: String) -> String {
        match self.step_now() {
            0 => name,
            n => format!("{name} – {}", self.tx.t(&format!("lst.step{n}"))),
        }
    }

    /// Warum der Schritt gerade nicht gewechselt werden darf: nie, solange etwas läuft oder gefragt wird. Dieselbe Prüfung wie
    /// beim Start (cmdgate.rs) – der stille Abgleich des Koordinatensystems nach einem Job zählt nicht
    fn step_held(&self) -> Option<String> {
        if self.link.has_job() || self.link.job.is_some() || self.runner.busy() {
            return Some(self.tx.t("m.why.job running"));
        }
        self.busy_text()
    }

    pub(crate) fn step_show(&mut self, laser: bool) {
        if let Some(t) = self.step_held() {
            self.log(t);
            return;
        }
        if self.project.set_laser_step(laser) {
            self.refresh(false);
        }
    }

    /// Zwei Schritte unter der Job-Leiste; gibt die Höhe zurück (0 = es gibt nichts für den Laser)
    pub(crate) fn step_strip(&mut self, ui: &mut egui::Ui, at: Pos2, w: f32) -> f32 {
        if !self.mill_bed() {
            return 0.0;
        }
        let (mill, laser) = crate::facts::of(&self.project).steps;
        let two = self.project.laser_step();
        if laser == 0 && !two {
            return 0.0;
        }
        let bw = (w - 4.0) / 2.0;
        let mut hit = None;
        for (i, (key, n)) in [("lst.step1", mill), ("lst.step2", laser)].into_iter().enumerate() {
            let on = two == (i == 1);
            let r = Rect::from_min_size(pos2(at.x + i as f32 * (bw + 4.0), at.y + 2.0), vec2(bw, 24.0));
            let text = format!("{} · {} ({n})", i + 1, self.tx.t(key));
            let resp = ui.allocate_rect(r, Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &text));
            let p = ui.painter();
            p.rect_filled(r, 7, if on { ACCENT } else { BG_INPUT });
            if !on {
                p.rect_stroke(r, 7, Stroke::new(1.0, BORDER), StrokeKind::Inside);
            }
            p.text(r.center(), Align2::CENTER_CENTER, &text, theme::font(10.0, W::Semi), if on { Color32::WHITE } else { TEXT });
            if resp.on_hover_text(self.tx.t("lst.stepTip")).clicked() && !on {
                hit = Some(i == 1);
            }
        }
        if let Some(l) = hit {
            self.step_show(l);
        }
        STRIP_H
    }

    /// Haken „Mit dem Laser“ für die Auswahl (Fräs-Bett). true = alles Gewählte macht der Laser
    pub(crate) fn step_check(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.mill_bed() {
            return false;
        }
        let shapes = self.project.shapes();
        let can: Vec<bool> = crate::facts::kinds(&self.ed, &self.project).iter().filter_map(|&(i, _)| shapes.get(i)).filter(|s| laserstep::can(s)).map(laserstep::flag).collect();
        if can.is_empty() {
            return false;
        }
        let all = can.iter().all(|f| *f);
        let mut on = all;
        let (t, tip) = (self.tx.t("lst.with"), self.tx.t("lst.withTip"));
        if crate::rpsect::check_icon(ui, &mut self.icons, "laser", &t, &mut on, true).on_hover_text(tip).changed() {
            self.rp_change(|shapes, sel, _| {
                laserstep::mark(shapes, sel, on);
            });
        }
        ui.add_space(4.0);
        all
    }

    // ------------------------------------------------------------ Abschnitt im Reiter „Auftrag“

    pub(crate) fn step_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("lst.title");
        crate::rpsect::show(ui, "lst.title", &t, true, |ui| self.step_body(ui));
    }

    fn step_body(&mut self, ui: &mut egui::Ui) {
        crate::rpjob::hint(ui, &self.tx.t("lst.how"));
        if self.step_now() == 0 {
            return;
        }
        let two = self.project.laser_step();
        let grbl = self.link.connected() && crate::run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some());
        if grbl {
            let now = laserstep::tool_now(&self.link.settings);
            let (key, good) = match now {
                Tool::Mill => ("lst.now.mill", !two),
                Tool::Laser => ("lst.now.laser", two),
                Tool::Unknown => ("lst.now.unknown", false),
            };
            crate::rpsect::hint(ui, &self.tx.t(key), if good { MUTED } else { WARNING });
            if !good {
                let t = self.tx.t(if two { "lst.toLaser" } else { "lst.toMill" });
                let free = self.sp_free();
                if crate::rpsect::wide(ui, &mut self.icons, Some("refresh"), &t, free).on_hover_text(self.tx.t("lst.switchTip")).clicked() {
                    self.step_switch(two);
                }
            }
        } else {
            crate::rpjob::hint(ui, &self.tx.t(if self.link.connected() { "lst.no.grbl" } else { "lst.now.offline" }));
        }
        let fluid = self.sp_fw().0 == "FluidNC";
        self.head_fields(ui, fluid);
    }

    /// Lage des Laser-Kopfs: zwei Felder, zwei Knöpfe zum Messen, bei FluidNC die Nummern der Ausgänge
    fn head_fields(&mut self, ui: &mut egui::Ui, fluid: bool) {
        let old = Head::load(&Settings::load());
        let mut h = old;
        crate::rpsect::rule(ui);
        crate::rpjob::hint(ui, &self.tx.t("lst.off"));
        let num = |v: Option<u32>| v.map_or(String::new(), |n| n.to_string());
        let shown = [crate::jsmath::js_num(h.off[0]), crate::jsmath::js_num(h.off[1]), num(h.tool), num(h.spindle)];
        for (i, key) in ["lst.offX", "lst.offY", "lst.toolNo", "lst.spindleNo"].into_iter().enumerate() {
            if i > 1 && !fluid {
                break;
            }
            let id = egui::Id::unique(("laser-head", i));
            let mm = i < 2;
            if !crate::calcnum::typing(ui, id) {
                self.rest.step.bufs[i] = if mm { crate::unitfld::to_field(&shown[i]) } else { shown[i].clone() };
            }
            let (l, tip) = (self.tx.t(key), self.tx.t(if mm { "lst.offTip" } else { "lst.noTip" }));
            let l = if mm { crate::unitfld::label(&l) } else { l };
            let buf = &mut self.rest.step.bufs[i];
            let r = crate::rpsect::plain_row(ui, &l, &tip, |ui| ui.add(crate::rpsect::field(buf).id(id)));
            if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                let t = self.rest.step.bufs[i].trim().to_string();
                if mm {
                    match crate::shell::parse_num(&crate::unitfld::from_field(&t, &shown[i])).filter(|v| v.is_finite() && v.abs() <= laserstep::MAX_OFF) {
                        Some(v) => h.off[i] = v,
                        None => self.log(self.tx.t("lst.badOffset")),
                    }
                } else {
                    let n = t.parse::<u32>().ok().filter(|n| *n <= 99_999_999);
                    if i == 2 { h.tool = n } else { h.spindle = n }
                }
            }
        }
        crate::rpjob::hint(ui, &self.tx.t("lst.measure"));
        let ready = self.link.connected() && self.link.state == "Idle" && self.link.mpos.is_some();
        for (k, key) in ["lst.atCutter", "lst.atDot"].into_iter().enumerate() {
            let done = if k == 0 { self.rest.step.cutter } else { self.rest.step.dot };
            let t = match done {
                Some(_) => format!("✓ {}", self.tx.t(key)),
                None => self.tx.t(key),
            };
            if crate::rpsect::wide(ui, &mut self.icons, Some("target"), &t, ready).on_hover_text(self.tx.t("lst.measureTip")).clicked() {
                let at = self.link.mpos.map(|m| [m[0], m[1]]);
                if k == 0 { self.rest.step.cutter = at } else { self.rest.step.dot = at }
            }
        }
        if let (Some(a), Some(b)) = (self.rest.step.cutter, self.rest.step.dot) {
            (self.rest.step.cutter, self.rest.step.dot) = (None, None);
            match Head::measured(a, b) {
                Some(o) => {
                    h.off = o;
                    self.log(self.tx.tv("lst.measured", &[("x", crate::jsmath::js_num(o[0])), ("y", crate::jsmath::js_num(o[1]))]));
                }
                None => self.log(self.tx.t("lst.badOffset")),
            }
        }
        if h != old {
            store_keys(self, &[(laserstep::KEY, h.stored())]);
        }
    }

    /// Maschine auf Laser bzw. Fräse umstellen (eigener Klick, nur im Stillstand)
    pub(crate) fn step_switch(&mut self, laser: bool) {
        let state = self.link.watch.snap().state;
        if state != "Idle" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", state)]));
            return;
        }
        if let Some(t) = self.step_held().or_else(|| (!self.sp_free()).then(|| self.tx.t("m.why.job running"))) {
            self.log(t);
            return;
        }
        let fluid = self.sp_fw().0 == "FluidNC";
        let lines = match laserstep::switch_lines(laser, fluid, &Head::load(&Settings::load()), &self.mill_off_lines()) {
            Ok(l) => l,
            Err(k) => {
                self.log(self.tx.t(k));
                return;
            }
        };
        if self.sp_spawn(move |io, _, _| run_switch(io, &lines)) {
            // bis die Steuerung es neu gemeldet hat, ist der Modus unbekannt
            self.link.settings.remove("$32");
            self.link.settings.remove("$30");
        }
    }

    /// Umstellen ist zu Ende (setpage.rs): sagen, was die Steuerung jetzt meldet
    pub(crate) fn step_switched(&mut self, ok: bool) {
        let key = match laserstep::tool_now(&self.link.settings) {
            Tool::Laser if ok => "lst.now.laser",
            Tool::Mill if ok => "lst.now.mill",
            _ => "lst.switchBad",
        };
        self.log(self.tx.t(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::texts::Texts;

    fn board() -> (Link, Board, Pio) {
        let (b, r, w) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(r, w);
        let t0 = std::time::Instant::now();
        while link.welcomes == 0 && t0.elapsed().as_secs() < 3 {
            link.poll(&Texts::new("en"));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(|_| {}));
        (link, b, io)
    }

    /// Spindel aus, umstellen, neu lesen – und danach weiß das Programm, was die Steuerung meldet
    #[test]
    fn switching_turns_the_spindle_off_first_and_reads_back() {
        let (mut link, b, io) = board();
        let lines = laserstep::switch_lines(true, false, &Head::default(), &["M9".into(), "M5".into()]).unwrap();
        assert_eq!(run_switch(&io, &lines), Done::Step { ok: true });
        assert_eq!(b.lines(), ["M9", "M5", "$32=1", "$$"]);
        link.poll(&Texts::new("en"));
        assert_eq!(laserstep::tool_now(&link.settings), Tool::Laser);
    }

    /// Stopp gedrückt: danach geht keine Zeile mehr hinaus
    #[test]
    fn stop_ends_the_switch() {
        let (link, b, io) = board();
        link.stop().unwrap();
        assert_eq!(run_switch(&io, &["M5".into(), "$32=1".into()]), Done::Step { ok: false });
        assert!(b.lines().iter().all(|l| l.starts_with('<')), "{:?}", b.lines());
    }

    /// Bilder mit sichtbarem Fenster, bis `done` gilt (hinter einem verdeckten Fenster endet ein vorbereiteter Start)
    fn visible(t: &mut crate::slots::tests::T, what: &str, done: impl Fn(&App) -> bool) {
        let t0 = std::time::Instant::now();
        while !done(&t.app) {
            let (app, ctx) = (&mut t.app, t.ctx.clone());
            t.ctx.run_ui(Default::default(), |_| {
                app.machine_tick(&ctx);
                app.run_frame(&ctx);
            }).textures_delta.clear();
            assert!(t0.elapsed().as_secs() < 20, "{what}: {} {:?}", t.app.link.state, t.app.st.log);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }

    /// Liste vor dem Start abwarten, alles abhaken, starten und den Job zu Ende laufen lassen; gibt seine Zeilen ans Board zurück
    fn run_with_list(t: &mut crate::slots::tests::T, b: &Board, kind: &str) -> Vec<String> {
        use crate::run::{Pending, Phase};
        let before = b.lines().len();
        t.app.start_click();
        visible(t, "list", |a| matches!(&a.runner.pending, Some(Pending { phase: Phase::Checklist { .. }, .. })) || !a.runner.busy());
        match t.app.runner.pending.as_mut() {
            Some(Pending { phase: Phase::Checklist { kind: k, ticks }, .. }) => {
                assert_eq!(k, kind);
                ticks.iter_mut().for_each(|x| *x = true);
            }
            _ => panic!("no list for {kind}: {:?}", t.app.st.log),
        }
        // solange gefragt wird (oder etwas läuft), bleibt der Schritt, wie er ist
        let step = t.app.step_now();
        t.app.step_show(step == 1);
        assert_eq!(t.app.step_now(), step);
        assert!(b.lines()[before..].iter().all(|l| l.starts_with('$')), "nothing before the list is confirmed: {:?}", &b.lines()[before..]);
        let print = t.app.print_now();
        let out = t.app.runner.confirm(&mut t.app.link, &print, &t.app.tx);
        // a new job being calculated blocks Start, but never the buttons of the one that runs
        let hang = t.app.work_hang();
        assert!(t.app.link.has_job() || t.app.link.job.is_some());
        assert!(t.app.work_start_wait().is_none());
        t.until("job done", |a| a.link.last_done.is_some() && !a.link.has_job() && a.link.job.is_none() && a.link.state == "Idle");
        assert!(t.app.work_start_wait().is_some());
        t.app.work_stop();
        drop(hang);
        let l = b.lines()[before..].to_vec();
        assert!(l.iter().any(|x| x.contains("M5")), "{out:?} {l:?}");
        l
    }

    /// Der ganze Ablauf mit dem ganzen Programm: fräsen, Schritt wechseln, umstellen, lasern. Zwischen den Schritten geht
    /// nichts von selbst los, und Schritt 2 startet erst, wenn die Steuerung den Laser-Modus meldet
    #[test]
    fn milling_then_laser_from_start_to_end() {
        let mut t = crate::slots::tests::app();
        t.app.project.shapes_mut().clear();
        for (id, x) in [("a", 20.0), ("b", 60.0)] {
            let pts: Vec<_> = [(0.0, 0.0), (30.0, 0.0), (30.0, 30.0), (0.0, 30.0)].iter().map(|(u, v)| serde_json::json!({ "x": x + u, "y": 20.0 + v })).collect();
            t.app.project.shapes_mut().push(serde_json::json!({ "id": id, "type": "polyline", "closed": true, "x": x, "y": 20.0, "w": 30.0, "h": 30.0, "rotation": 0, "millingMode": "outside", "millingDepth": -2, "points": pts }));
        }
        assert_eq!(t.app.step_now(), 0);
        laserstep::mark(t.app.project.shapes_mut(), &[1usize].into_iter().collect(), true);
        assert_eq!(t.app.step_now(), 1);
        let b = t.connect("/dev/cu.a");
        {
            let mut s = b.sim.lock().unwrap();
            s.speed = 200.0;
            s.settings.push_str("$30=1000\r\n");
        }
        let said = |t: &crate::slots::tests::T, k: &str| {
            // beide Seiten gleich geschrieben (Debug maskiert z. B. das Zeichen ⚠️)
            let want: String = format!("{:?}", t.app.tx.t(k).chars().take(30).collect::<String>());
            t.app.st.log.iter().any(|l| format!("{l:?}").contains(want.trim_matches('"')))
        };

        // Schritt 1: gewöhnliches Fräsen, der Laser kommt darin nicht vor
        t.app.to_machine();
        assert_eq!(t.app.runner.job.as_ref().unwrap().step, 1);
        // the list before the start belongs to the old job: a new one closes it, and nothing has started
        t.app.start_click();
        visible(&mut t, "list", |a| matches!(&a.runner.pending, Some(crate::run::Pending { phase: crate::run::Phase::Checklist { .. }, .. })) || !a.runner.busy());
        let (old, n) = (t.app.runner.job.as_ref().unwrap().id, b.lines().len());
        assert!(t.app.runner.busy());
        t.app.to_machine();
        assert!(!t.app.runner.busy() && t.app.link.job.is_none() && !t.app.link.has_job());
        assert!(t.app.runner.job.as_ref().unwrap().id > old && b.lines().len() == n);
        let mill = run_with_list(&mut t, &b, "millStep");
        assert!(mill.iter().any(|l| l.starts_with("M3 ")) && !mill.iter().any(|l| l.starts_with("M4")), "{mill:?}");

        // Schritt 2 zeigen: schickt nichts, und Start nimmt nicht den alten Fräs-Job
        let n = b.lines().len();
        t.app.step_show(true);
        t.app.start_click();
        t.run_for(200);
        assert!(!t.app.runner.busy() && t.app.link.job.is_none());
        // still gelesen werden darf ($G nach dem Job), sonst nichts
        assert!(b.lines()[n..].iter().all(|l| l.starts_with('$') && !l.contains('=')), "{:?}", &b.lines()[n..]);

        // „Zur Maschine“ und Start, aber die Steuerung ist noch auf Fräsen: abgelehnt
        t.app.to_machine();
        assert_eq!(t.app.runner.job.as_ref().unwrap().step, 2);
        t.app.start_click();
        visible(&mut t, "refused", |a| !a.runner.busy());
        t.run_for(100);
        assert!(t.app.link.job.is_none() && said(&t, "lst.no.mode"), "{:?}", t.app.st.log);
        assert!(b.lines()[n..].iter().all(|l| l.starts_with('$')), "{:?}", &b.lines()[n..]);

        // Umstellen: erst Spindel aus, nichts fährt
        let (n, at) = (b.lines().len(), b.pos());
        t.app.step_switch(true);
        t.until("switched", |a| laserstep::tool_now(&a.link.settings) == Tool::Laser && !a.probe.busy());
        t.run_for(100);
        let l = b.lines()[n..].to_vec();
        let i = |s: &str| l.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s}: {l:?}"));
        assert!(i("M5") < i("$32=1") && i("$32=1") < i("$$"), "{l:?}");
        assert_eq!(b.pos(), at);
        assert!(t.app.link.job.is_none() && !t.app.runner.busy(), "nothing starts by itself");

        // Lasern: Z bleibt, wo es ist
        t.app.to_machine();
        let laser = run_with_list(&mut t, &b, "laserStep");
        assert!(laser.iter().any(|l| l.starts_with("M4")) && !laser.iter().any(|l| l.contains('Z') || l == "M3" || l.starts_with("M3 ")), "{laser:?}");
        assert_eq!(b.pos()[2], at[2]);

        // zurück zu Schritt 1, die Maschine steht noch auf Laser: gefräst wird so nicht
        t.app.step_show(false);
        assert_eq!(t.app.step_now(), 1, "{:?}", t.app.st.log);
        t.app.to_machine();
        let n = b.lines().len();
        t.app.start_click();
        visible(&mut t, "refused", |a| !a.runner.busy());
        t.run_for(100);
        assert!(t.app.link.job.is_none() && said(&t, "stream.laserModeMill"), "{:?}", t.app.st.log);
        assert!(b.lines()[n..].iter().all(|l| l.starts_with('$')));
        t.app.close_all_blocking();
    }
}
