//! MATERIAL-PLATTE UND MASCHINE (Ablauf aus src-ui/stockw.rs „cnc-job-done“ und src-ui/stockh.rs):
//! - Job an der Maschine fertig: die geschnittene Fläche wird auf der Platte eingetragen (`stock.markedJob`),
//! - abgebrochen oder Verbindung weg: erst fragen, dann nur bis zur letzten angenommenen Zeile eintragen (`stock.partial`);
//!   wurde keine Zeile angenommen, geschieht nichts. Ein Prüf-Lauf (`$C`) und ein fremder Job von der Karte zählen nie,
//! - einmal je Programmstart und Maschinenart: „Liegt die Platte noch auf der Maschine?“, wenn darauf schon etwas fehlt,
//! - Maschinen-Assistent: Platte an die neue Arbeitsfläche anpassen, solange darauf nichts eingetragen ist (mwflow.rs).
//!
//! Gerechnet wird in stockplate.rs (wie stock.ts), im eigenen Faden – lange Programme halten das Fenster nicht an.
use crate::jsmath::{js_num, to_fixed};
use crate::pagelook::{self, Tone};
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::stockplate::{self, now_iso, Plate};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Stroke};
use std::collections::BTreeSet;
use std::sync::mpsc::{channel, Receiver};

/// Maschinenarten mit einer Platte
fn has_plate(mode: &str) -> bool {
    matches!(mode, "mill" | "laser" | "plasma")
}

/// der Job, der gerade an der Maschine läuft
#[derive(Clone, Debug, PartialEq)]
struct Live {
    job: u64,
    bed: usize,
    /// zuletzt gemeldete fertige Zeile (des geladenen Programms)
    line: usize,
}

/// wie ein Job geendet hat
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// läuft noch
    No,
    Done,
    /// abgebrochen nach so vielen Zeilen
    Aborted(usize),
    /// zählt nicht (Prüf-Lauf, nichts angenommen)
    Skip,
}

/// Ende des Jobs aus dem Stand der Verbindung: `done` = „Job fertig“ gemeldet, `finished` = wirklich fertig geworden
/// (kein Abbruch, kein Prüf-Lauf), `line` = fertige Zeilen
pub fn job_end(done: bool, finished: bool, aborted: bool, connected: bool, line: usize) -> End {
    if done {
        if finished {
            End::Done
        } else if aborted && line > 0 {
            End::Aborted(line)
        } else {
            End::Skip
        }
    } else if !connected {
        if line > 0 {
            End::Aborted(line)
        } else {
            End::Skip
        }
    } else {
        End::No
    }
}

/// Laser/Spindel nie an? Das Board hat jedes M3/M4 bis Zeile `up_to` (None = Ende) abgelehnt – dann ist nichts geschnitten.
/// Ohne M3/M4 im Programm (von Hand eingeschaltet) weiß es niemand: false
pub fn never_on(lines: &[String], up_to: Option<usize>, refused: usize) -> bool {
    let n = up_to.unwrap_or(lines.len()).min(lines.len());
    let on = lines[..n].iter().filter(|l| crate::run::has_m3_m4(&crate::run::without_comments(l))).count();
    on > 0 && refused >= on
}

/// was eingetragen werden soll
struct Mark {
    text: String,
    label: String,
    mode: String,
    bed: usize,
    width: f64,
    /// nur bis zu dieser Zeile (Abbruch)
    up_to: Option<usize>,
    total: usize,
}

/// Ergebnis des Fadens: Platte vorher, Platte nachher, neu verbraucht in Prozent
struct Marked {
    key: String,
    before: Plate,
    after: Plate,
    added: f64,
    partial: bool,
    mode: String,
    bed: usize,
}

#[derive(Default)]
pub struct PlateJob {
    runs: u64,
    finished: u64,
    live: Option<Live>,
    ask: Option<Mark>,
    rx: Vec<Receiver<Option<Marked>>>,
    /// schon gefragt (Maschinenart)
    asked: BTreeSet<String>,
    /// offene Frage „Liegt die Platte noch …?“: Art, Bett, Platte
    still: Option<(String, usize, Plate)>,
}

impl PlateJob {
    /// Ein Job läuft oder seine Platte ist noch nicht eingetragen: das Bett behält so lange seine Nummer
    pub fn open(&self) -> bool {
        self.live.is_some() || self.ask.is_some() || self.still.is_some() || !self.rx.is_empty()
    }
    /// Bett i ist weg: was zu ihm gehörte, wird nicht mehr eingetragen, alles dahinter rückt nach
    pub fn bed_out(&mut self, i: usize) {
        self.live = self.live.take().filter(|l| l.bed != i);
        self.ask = self.ask.take().filter(|a| a.bed != i);
        self.still = self.still.take().filter(|s| s.1 != i);
        self.beds(|b| b - usize::from(b > i));
    }
    /// ein Bett kam an Stelle i zurück
    pub fn bed_in(&mut self, i: usize) {
        self.beds(|b| b + usize::from(b >= i));
    }
    fn beds(&mut self, f: impl Fn(usize) -> usize) {
        self.live.iter_mut().for_each(|l| l.bed = f(l.bed));
        self.ask.iter_mut().for_each(|a| a.bed = f(a.bed));
        self.still.iter_mut().for_each(|s| s.1 = f(s.1));
    }
}

/// Eintragen (markFromGcode): None = kein brauchbares Programm oder beim Abbruch nichts geschnitten
fn mark_plate(p: &Plate, m: &Mark, date: &str) -> Option<(Plate, f64)> {
    let mut q = p.clone();
    let added = q.mark(&m.text, &m.label, m.width, m.up_to.map(|n| n as f64), &m.mode, date);
    if q == *p || (m.up_to.is_some() && q.used == p.used) {
        return None;
    }
    Some((q, added))
}

impl App {
    pub(crate) fn plate_job_frame(&mut self, ctx: &egui::Context) {
        self.plate_watch(ctx);
        self.plate_results();
        self.plate_partial_window(ctx);
        self.plate_still_window(ctx);
    }

    /// Verfolgt den gestarteten Job bis zu seinem Ende
    fn plate_watch(&mut self, ctx: &egui::Context) {
        let runs = self.runner.runs;
        if runs != self.rest.plate.runs {
            self.rest.plate.runs = runs;
            self.rest.plate.live = self.runner.started.map(|job| Live { job, bed: self.project.active, line: 0 });
        }
        let done = self.link.last_done.is_some() && self.link.job.is_none();
        let finished = self.link.finished != self.rest.plate.finished;
        self.rest.plate.finished = self.link.finished;
        let Some(live) = self.rest.plate.live.as_mut() else { return };
        if self.link.job.is_some() || done {
            if let Some((n, ..)) = self.runner.numbers(&self.link) {
                live.line = n;
            }
        }
        let end = job_end(done, finished, self.link.last_aborted, self.link.connected(), live.line);
        if end == End::No {
            return;
        }
        let Some(live) = self.rest.plate.live.take() else { return };
        let up_to = match end {
            End::Done => None,
            End::Aborted(n) => Some(n),
            _ => return,
        };
        let Some(job) = self.runner.job.as_ref().filter(|j| j.id == live.job && has_plate(&j.mode) && !j.lines.is_empty() && j.step != 2) else { return };
        if never_on(&job.lines, up_to, self.link.refused_on) {
            return;
        }
        let label = if job.name.is_empty() { "Job".to_string() } else { job.name.clone() };
        let mark = Mark {
            text: job.lines.join("\n"),
            label: if up_to.is_some() { format!("{label} ({})", self.tx.t("stock.partial")) } else { label },
            mode: job.mode.clone(),
            bed: live.bed,
            width: self.stock_width(&job.mode),
            up_to,
            total: job.lines.len(),
        };
        if up_to.is_some() {
            self.rest.plate.ask = Some(mark);
        } else {
            self.plate_mark(ctx, mark);
        }
    }

    fn plate_mark(&mut self, ctx: &egui::Context, m: Mark) {
        let Some(before) = Plate::load(&Settings::load(), &m.mode, m.bed, self.project.bed) else { return };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = mark_plate(&before, &m, &now_iso()).map(|(after, added)| Marked {
                key: stockplate::key(&m.mode, m.bed),
                before,
                after,
                added,
                partial: m.up_to.is_some(),
                mode: m.mode,
                bed: m.bed,
            });
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.rest.plate.rx.push(rx);
    }

    fn plate_results(&mut self) {
        let mut got = Vec::new();
        self.rest.plate.rx.retain(|rx| match rx.try_recv() {
            Ok(m) => {
                got.extend(m);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        self.plates_enter(got);
    }

    /// Betten bekommen gleich andere Nummern: was noch gerechnet wird, vorher fertig eintragen
    pub(crate) fn plate_wait(&mut self) {
        let got = std::mem::take(&mut self.rest.plate.rx).into_iter().filter_map(|rx| rx.recv().ok().flatten()).collect();
        self.plates_enter(got);
    }

    fn plates_enter(&mut self, got: Vec<Marked>) {
        for m in got {
            // inzwischen neue oder anders eingetragene Platte: nichts überschreiben
            if Plate::load(&Settings::load(), &m.mode, m.bed, self.project.bed).as_ref() != Some(&m.before) {
                continue;
            }
            store_keys(self, &[(&m.key, m.after.to_text())]);
            let k = if m.partial { "stock.marked" } else { "stock.markedJob" };
            self.log(self.tx.tv(k, &[("p", to_fixed(m.added, 1)), ("total", to_fixed(m.after.percent(), 1))]));
        }
    }

    /// Nach einem Abbruch: bis dahin Geschnittenes eintragen?
    fn plate_partial_window(&mut self, ctx: &egui::Context) {
        let Some(m) = &self.rest.plate.ask else { return };
        let q = self.tx.tv("stock.confirmPartial", &[("n", m.up_to.unwrap_or(0).to_string()), ("total", m.total.to_string())]);
        let tx = &self.tx;
        let yes = pagelook::modal(ctx, "plate-partial", 400.0, |ui| {
            ui.add(egui::Label::new(q).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pagelook::button_tone(ui, &tx.t("nat.yes"), Tone::Primary, true).clicked() {
                    return Some(true);
                }
                (pagelook::button(ui, &tx.t("dlg.cancel"), false, false, true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))).then_some(false)
            })
            .inner
        });
        if let Some(yes) = yes {
            if let Some(m) = self.rest.plate.ask.take().filter(|_| yes) {
                self.plate_mark(ctx, m);
            }
        }
    }

    /// „Liegt die Platte noch auf der Maschine?“ (stock_ask, plate_question)
    fn plate_still_window(&mut self, ctx: &egui::Context) {
        let mode = self.cur_mode();
        let free = self.bench.is_none() && self.mset.wiz.is_none() && self.rest.plate.ask.is_none() && !self.link.has_job();
        if free && has_plate(&mode) && self.rest.plate.asked.insert(mode.clone()) {
            let bed = self.project.active;
            self.rest.plate.still = Plate::load(&Settings::load(), &mode, bed, self.project.bed).filter(Plate::has_used).map(|p| (mode, bed, p));
        }
        let Some((mode, bed, p)) = &self.rest.plate.still else { return };
        let tx = &self.tx;
        let last = p.jobs.last();
        let get = |k: &str| last.and_then(|j| j.get(k)).and_then(serde_json::Value::as_str).unwrap_or("–").to_string();
        let text = tx.tv(
            "stock.askText",
            &[
                ("mode", tx.t(&format!("mode.{mode}"))),
                ("w", js_num(p.w)),
                ("h", js_num(p.h)),
                ("p", to_fixed(p.percent(), 1)),
                ("date", crate::rpstock::short_date(&get("date"))),
                ("label", get("label")),
            ],
        );
        let fresh = pagelook::modal(ctx, "plate-still", 400.0, |ui| {
            ui.label(RichText::new(tx.t("stock.askTitle")).font(crate::theme::font(13.0, crate::theme::W::Bold)));
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), egui::Sense::hover());
            preview(&ui.painter_at(r), r, p);
            ui.add_space(6.0);
            ui.add(egui::Label::new(text).wrap());
            ui.add(egui::Label::new(RichText::new(tx.t("stock.askHint")).font(crate::theme::font(9.6, crate::theme::W::Regular)).color(crate::theme::MUTED)).wrap());
            ui.add_space(8.0);
            let w = ui.available_width();
            if pagelook::button_w(ui, &format!("✔ {}", tx.t("stock.keep")), Tone::Primary, true, w).clicked() {
                return Some(false);
            }
            if pagelook::button_w(ui, &tx.t("stock.fresh"), Tone::Plain, true, w).clicked() {
                return Some(true);
            }
            ui.input(|i| i.key_pressed(egui::Key::Escape)).then_some(false)
        });
        if let Some(fresh) = fresh {
            let write = p.new_plate(None).filter(|_| fresh).map(|n| (stockplate::key(mode, *bed), n.to_text()));
            self.rest.plate.still = None;
            if let Some((k, t)) = write {
                store_keys(self, &[(&k, t)]);
            }
        }
    }

    /// Maschine übernommen: Platte an die neue Größe anpassen, wenn darauf noch nichts eingetragen ist und keine eigenen
    /// Maße gesetzt sind (apply_machine in mwflow.rs)
    pub(crate) fn plate_fit_machine(&mut self, mode: &str, w: f64, h: f64) {
        if !has_plate(mode) {
            return;
        }
        let bed = self.project.active;
        let Some(p) = Plate::load(&Settings::load(), mode, bed, self.project.bed) else { return };
        if let Some(n) = fitted(&p, w, h) {
            store_keys(self, &[(&stockplate::key(mode, bed), n.to_text())]);
        }
    }
}

/// neue Platte in der Größe der Maschine; None = die alte bleibt
pub fn fitted(p: &Plate, w: f64, h: f64) -> Option<Plate> {
    if p.has_used() || p.own || (p.w == w && p.h == h) {
        return None;
    }
    p.new_plate(Some((w, h)))
}

/// Platte klein gezeichnet (drawStockPreview): verbraucht rot, der Rest frei
fn preview(pt: &egui::Painter, r: Rect, p: &Plate) {
    let k = ((r.width() - 12.0) / p.w as f32).min((r.height() - 12.0) / p.h as f32);
    let size = vec2(p.w as f32 * k, p.h as f32 * k);
    let b = Rect::from_center_size(r.center(), size);
    pt.rect_filled(b, 2, Color32::from_rgb(0x3a, 0x33, 0x28));
    let cell = p.cell as f32 * k;
    for row in 0..p.rows {
        let mut c = 0;
        while c < p.cols {
            if p.used[row * p.cols + c] == 0 {
                c += 1;
                continue;
            }
            let a = c;
            while c < p.cols && p.used[row * p.cols + c] != 0 {
                c += 1;
            }
            // Zeile 0 = unten
            let y1 = b.max.y - row as f32 * cell;
            let run = Rect::from_min_max(pos2(b.min.x + a as f32 * cell, y1 - cell), pos2(b.min.x + c as f32 * cell, y1)).intersect(b);
            pt.rect_filled(run, 0, Color32::from_rgb(0xc8, 0x4a, 0x36));
        }
    }
    pt.rect_stroke(b, 2, Stroke::new(1.0, Color32::from_rgb(0xff, 0xb0, 0x20)), egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: &str = "G0 X10 Y10\nG1 Z-1 F300\nG1 X60 Y10 F500\nG1 X60 Y60\nG1 X10 Y60\nG1 X10 Y10\n";
    fn mark(up_to: Option<usize>) -> Mark {
        Mark { text: G.into(), label: "x".into(), mode: "mill".into(), bed: 0, width: 3.0, up_to, total: 6 }
    }

    /// Betten fallen weg und kommen wieder: der laufende Auftrag bleibt bei seinem Bett
    #[test]
    fn the_running_job_keeps_its_bed_when_the_numbers_change() {
        let live = |bed| Some(Live { job: 1, bed, line: 3 });
        let mut j = PlateJob { live: live(3), ask: Some(mark(Some(2))), ..PlateJob::default() };
        j.bed_out(1);
        assert_eq!((&j.live, j.ask.as_ref().map(|a| a.bed)), (&live(2), Some(0)));
        j.bed_in(1);
        j.bed_in(4);
        assert_eq!(j.live, live(3));
        j.bed_out(3);
        assert!(j.live.is_none() && j.ask.is_some());
    }

    /// M4 abgelehnt (FluidNC, falsche Spindel aktiv): der Laser war nie an, die Platte bleibt frei
    #[test]
    fn refused_laser_leaves_the_plate_alone() {
        let l: Vec<String> = ["G21", "G90", "M4 S0 (dynamic)", "G0 X1", "G1 X9 S500 F900", "M5", "M3 S100", "G1 X20"].iter().map(|s| s.to_string()).collect();
        assert!(never_on(&l, Some(5), 1));
        assert!(!never_on(&l, Some(5), 0));
        // das zweite Einschalten hat geklappt
        assert!(!never_on(&l, None, 1));
        assert!(never_on(&l, None, 2));
        assert!(never_on(&l, Some(99), 2));
        // kein M3/M4 (auch nicht im Kommentar): unbekannt
        assert!(!never_on(&["G1 X1 (M3)".to_string()], None, 1));
    }

    #[test]
    fn ends_like_the_app() {
        // läuft, fertig, abgebrochen, nichts angenommen, Prüf-Lauf, Verbindung weg
        assert_eq!(job_end(false, false, false, true, 5), End::No);
        assert_eq!(job_end(true, true, false, true, 9), End::Done);
        assert_eq!(job_end(true, false, true, true, 4), End::Aborted(4));
        assert_eq!(job_end(true, false, true, true, 0), End::Skip);
        assert_eq!(job_end(true, false, false, true, 9), End::Skip);
        assert_eq!(job_end(false, false, false, false, 3), End::Aborted(3));
        assert_eq!(job_end(false, false, false, false, 0), End::Skip);
    }

    #[test]
    fn marks_all_or_up_to_the_stop_and_never_nothing() {
        let p = Plate::blank(200.0, 100.0).unwrap();
        let (all, a) = mark_plate(&p, &mark(None), "d").unwrap();
        let (part, b) = mark_plate(&p, &mark(Some(3)), "d").unwrap();
        assert!(a > b && b > 0.0, "{a} {b}");
        assert_eq!((all.jobs.len(), part.jobs.len()), (1, 1));
        // nur Eilgang bis zum Abbruch: nichts geschnitten, die Platte bleibt
        assert!(mark_plate(&p, &mark(Some(1)), "d").is_none());
    }

    #[test]
    fn plate_fits_the_new_machine_only_when_free() {
        let mut p = Plate::blank(200.0, 100.0).unwrap();
        p.thick = 4.0;
        let n = fitted(&p, 600.0, 400.0).unwrap();
        assert_eq!((n.w, n.h, n.thick, n.own), (600.0, 400.0, 4.0, false));
        assert!(fitted(&p, 200.0, 100.0).is_none());
        assert!(fitted(&mark_plate(&p, &mark(None), "d").unwrap().0, 600.0, 400.0).is_none());
        p.own = true;
        assert!(fitted(&p, 600.0, 400.0).is_none());
    }
}
