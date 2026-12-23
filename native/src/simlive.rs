//! SIMULATION FOLGT DEM LAUFENDEN JOB (Issue 25) – wie follow_machine/tick in src-ui/simw.rs: solange der geladene Job
//! läuft, steht das Werkzeug der Simulation dort, wo die Maschine ist. Die bestätigten Zeilen sagen nur, was die Steuerung
//! schon im Puffer hat (sie ist der Maschine voraus); die Stelle darin kommt aus der gemeldeten Lage (WPos). Zwischen zwei
//! Meldungen läuft die Zeit mit dem gemessenen Tempo weiter, höchstens 1 s voraus und nie über die Puffer-Grenze.
//! Passt die Lage zu keiner Bahn (Höhenkarte, Drehachse, andere Steuerung), zählt die Puffer-Grenze.
//!
//! Nur Anzeige: hier wird nichts geschickt. Während der Job läuft, sind Abspielen und Zeit-Regler gesperrt.
use super::{first_move_of_line, Source};
use crate::gcodesim::Program;
use crate::theme::{self, W};
use eframe::egui::{self, vec2, Align2, Color32, Rect};
use std::sync::Arc;
use std::time::Instant;

/// so nah (mm) muss die gemeldete Lage an einer Bahn liegen
const TOL: f64 = 0.1;
/// Zeitkonstante des Gleitens (s)
const EASE: f64 = 0.12;
/// nach so langer Zeit ohne Treffer (s) gilt die Stelle als verloren und wird neu gesucht
const STALE: f64 = 2.0;
/// so viele Zeilen vor der Puffer-Grenze wird beim ersten Treffer zuerst gesucht
const NEAR: u32 = 128;
/// so viele Bahnen werden höchstens durchsucht
const MAX_MOVES: usize = 20_000;

/// Zeit, zu der Zeile `line` beginnt (timeBeforeLine)
pub fn time_before_line(p: &Program, line: u32) -> f64 {
    p.t0.get(first_move_of_line(p, line)).copied().unwrap_or(p.total_time)
}

/// Zeilen des Textes mit einem Befehl: Zeile k des Jobs steht im Text in Zeile `cmd[k]`
pub fn command_lines(text: &str) -> Vec<u32> {
    text.split('\n').enumerate().filter(|(_, l)| crate::run::has_command(l)).map(|(i, _)| i as u32).collect()
}

/// Zeigt der Text genau diesen Job?
pub fn same_job(text: &str, job: &[String]) -> bool {
    let mut it = text.split('\n').map(str::trim).filter(|l| crate::run::has_command(l));
    job.iter().all(|j| it.next() == Some(j.trim())) && it.next().is_none()
}

/// `done` fertige von `total` (Ruida, K40 und SD-Karte zählen anders als in Zeilen) → Zeile im Text
pub fn text_line(cmd: &[u32], done: usize, total: usize) -> u32 {
    let k = if total == cmd.len() || total == 0 { done } else { (done as f64 * cmd.len() as f64 / total as f64) as usize };
    match cmd.get(k) {
        Some(&l) => l,
        None => cmd.last().map_or(0, |l| l + 1),
    }
}

/// Wo die Maschine im Programm ist
#[derive(Debug, Clone)]
pub struct Live {
    /// Bahn des letzten Treffers
    idx: usize,
    /// Zeit im Programm beim letzten Treffer
    t: f64,
    /// wann das war (Uhr der Oberfläche, s); None = keine Stelle gefunden
    at: Option<f64>,
    /// Programm-Sekunden je echter Sekunde
    rate: f64,
}

impl Default for Live {
    fn default() -> Self {
        Live { idx: 0, t: 0.0, at: None, rate: 1.0 }
    }
}

/// erste Bahn in lo..hi, die durch `w` geht: (Bahn, Anteil)
fn find(p: &Program, w: [f64; 3], lo: usize, hi: usize) -> Option<(usize, f64)> {
    (lo..hi).find_map(|i| {
        let a = [p.x0[i] as f64, p.y0[i] as f64, p.z0[i] as f64];
        let d = [p.x1[i] as f64 - a[0], p.y1[i] as f64 - a[1], p.z1[i] as f64 - a[2]];
        let l2: f64 = d.iter().map(|v| v * v).sum();
        let u = if l2 > 1e-12 { ((0..3).map(|k| (w[k] - a[k]) * d[k]).sum::<f64>() / l2).clamp(0.0, 1.0) } else { 0.0 };
        let e2: f64 = (0..3).map(|k| (a[k] + u * d[k] - w[k]).powi(2)).sum();
        (e2 <= TOL * TOL).then_some((i, u))
    })
}

impl Live {
    /// Neue Meldung der Maschine: `line` = Puffer-Grenze (Zeile im Text), `slack` = so ungenau ist sie (Zeilen),
    /// `run` = sie fährt gerade (Halt und Werkzeugwechsel zählen nicht für das Tempo)
    pub fn measure(&mut self, p: &Program, w: [f64; 3], line: u32, slack: u32, now: f64, run: bool) {
        let n = p.t0.len();
        let hi = (first_move_of_line(p, line.saturating_add(slack)) + 1).min(n);
        let far = hi.saturating_sub(MAX_MOVES);
        let known = self.at.is_some_and(|a| now - a < STALE);
        let hit = if known {
            find(p, w, self.idx.max(far), hi)
        } else {
            self.at = None;
            let near = first_move_of_line(p, line.saturating_sub(NEAR + slack)).max(far);
            find(p, w, near, hi).or_else(|| find(p, w, far, near))
        };
        let Some((i, u)) = hit else { return };
        let t = p.t0[i] + u * p.dur[i] as f64;
        if let Some(dt) = self.at.map(|a| now - a).filter(|dt| run && *dt > 0.05 && t >= self.t) {
            self.rate = (0.6 * self.rate + 0.4 * ((t - self.t) / dt)).clamp(0.05, 3.0);
        }
        (self.idx, self.t, self.at) = (i, t, Some(now));
    }

    /// Wo das Werkzeug jetzt stehen soll
    pub fn target(&self, p: &Program, line: u32, slack: u32, now: f64, run: bool) -> f64 {
        let Some(at) = self.at else { return time_before_line(p, line) };
        let ahead = if run { ((now - at) * self.rate).clamp(0.0, 1.0) } else { 0.0 };
        // ein Treffer auf der Bahn der Grenze selbst zählt, nur das Vorauslaufen endet dort
        (self.t + ahead).min(time_before_line(p, line.saturating_add(slack)).max(self.t))
    }
}

/// Nächstes Bild: weich zum Ziel, große Sprünge (Start, Fortsetzen) sofort
pub fn glide(cur: f64, target: f64, dt: f64) -> f64 {
    let d = target - cur;
    if d.abs() > 2.0 || d.abs() <= 1e-4 {
        target
    } else {
        cur + d * (1.0 - (-dt.clamp(0.0, 0.25) / EASE).exp())
    }
}

/// Zustand auf der Simulations-Seite
#[derive(Default)]
pub struct State {
    /// der laufende Job wird gezeigt
    pub on: bool,
    /// die Maschine (oder die Vorführung) fährt gerade
    pub moving: bool,
    /// Vorführung ohne Maschine, und ob sie bis auf die letzte Zeile durch ist
    demo_end: Option<bool>,
    live: Live,
    /// wofür `live` gilt: Programm (Adresse) und Job
    of: (usize, u64),
    /// schon verglichen: Programm, Job, Zeilen → passt?
    same: Option<((usize, u64, usize), bool)>,
    /// für diesen Start (Zähler) ist der Job schon neu eingelesen worden
    reloaded: Option<(u64, u64)>,
    status: Option<Instant>,
    frame: Option<f64>,
}

impl crate::App {
    /// Läuft gerade der hier geladene Job (oder seine Vorführung ohne Maschine)?
    fn sim_live_job(&self) -> Option<u64> {
        let job = self.runner.job.as_ref()?;
        if self.sg.demo.is_some() {
            return Some(job.id);
        }
        let j = self.link.job.as_ref()?;
        (!self.link.checking && !j.found && self.runner.started == Some(job.id)).then_some(job.id)
    }

    /// Ein Bild: folgt die Simulation dem Job? Setzt Zeit und Werkzeug
    pub(super) fn sim_live_tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let id = self.sim_live_job();
        if id.is_none() && self.sim.live.on {
            // zu Ende: ganz durch = ans Ende, abgebrochen = stehen bleiben, wo sie war
            let s = &mut self.sim;
            let done = s.live.demo_end.unwrap_or(!self.link.last_aborted && self.link.connected() && self.link.last_done.is_some());
            s.live = State { reloaded: s.live.reloaded, ..Default::default() };
            if done {
                s.time = s.total();
            }
            return;
        }
        let Some(id) = id else { return };
        if self.sim.pending.is_some() {
            return;
        }
        let editing = self.sim.ed.is_some();
        let lines = self.runner.job.as_ref().map_or(0, |j| j.lines.len());
        // zeigt die Seite diesen Job? (nach „Simulation“ ist es der neueste Entwurf, nicht unbedingt der Job)
        let fits = match (&self.sim.data, &self.runner.job) {
            (Some(d), Some(_)) if d.source == Source::Job && editing => true,
            (Some(d), Some(j)) if d.source == Source::Job => {
                let key = (Arc::as_ptr(&d.prog) as usize, id, lines);
                match self.sim.live.same {
                    Some((k, ok)) if k == key => ok,
                    _ => {
                        let ok = same_job(&d.text, &j.lines);
                        self.sim.live.same = Some((key, ok));
                        ok
                    }
                }
            }
            _ => false,
        };
        if !fits {
            self.sim.live.on = false;
            // einmal je Start den Job selbst zeigen; eine geöffnete Datei oder ein Beispiel bleibt stehen
            let own = self.sim.data.as_ref().is_none_or(|d| d.source == Source::Job);
            let run = Some((id, self.runner.runs));
            if own && !editing && self.sim.live.reloaded != run {
                self.sim.live.reloaded = run;
                if let Some((n, t)) = self.runner.job.as_ref().map(|j| (j.name.clone(), j.lines.join("\n"))) {
                    self.sim_load_text(&n, t);
                }
            }
            return;
        }
        let demo = self.sg.demo.as_ref().map(|d| (d.cur, d.total(), d.paused));
        let Some((done, total, paused)) = demo.or_else(|| self.runner.numbers(&self.link)) else { return };
        let run = !paused && (demo.is_some() || self.link.state.split(':').next() == Some("Run"));
        let card = demo.is_none() && self.link.job.as_ref().is_some_and(|j| j.card);
        let slack = if card { (lines / 20) as u32 + 50 } else { 0 };
        let wpos = self.link.wpos.filter(|_| demo.is_none()).map(|w| if self.link.inches() { w.map(|v| v * 25.4) } else { w }).map(|w| self.runner.drawn(w));
        let status = self.link.last_status;
        let s = &mut self.sim;
        let Some(d) = s.data.as_ref() else { return };
        let p = d.prog.clone();
        if p.t0.is_empty() {
            return;
        }
        let line = text_line(&d.cmd, done, total);
        let l = &mut s.live;
        let first = !l.on;
        let of = (Arc::as_ptr(&p) as usize, id);
        if first || l.of != of {
            (l.live, l.of, l.status) = (Live::default(), of, None);
        }
        (l.on, l.moving, l.demo_end) = (true, run, demo.map(|(a, n, _)| a + 1 >= n));
        if let Some(w) = wpos.filter(|w| status != l.status && w.iter().all(|v| v.is_finite())) {
            l.status = status;
            l.live.measure(&p, w, line, slack, now, run);
        }
        let target = l.live.target(&p, line, slack, now, run);
        let dt = l.frame.map_or(0.0, |f| now - f);
        l.frame = Some(now);
        let next = if first { target } else { glide(s.time, target, dt) };
        let still = (next - target).abs() <= 1e-4 && !run;
        (s.playing, s.started, s.stop, s.time) = (false, true, None, next.clamp(0.0, p.total_time));
        if !still {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    /// Schild oben in der Ansicht, solange sie dem Job folgt
    pub(super) fn sim_live_badge(&self, ui: &egui::Ui, r: Rect) {
        if !self.sim.live.on {
            return;
        }
        let p = ui.painter_at(r);
        let key = if self.sg.demo.is_some() { "nat.demo.badge" } else { "nat.sim.live" };
        let g = p.layout_no_wrap(self.tx.t(key), theme::font(10.5, W::Semi), Color32::WHITE);
        let b = Rect::from_center_size(egui::pos2(r.center().x, r.min.y + 20.0), g.size() + vec2(32.0, 10.0));
        p.rect_filled(b, 12.0, Color32::from_rgba_unmultiplied(14, 14, 18, 220));
        p.circle_filled(egui::pos2(b.min.x + 13.0, b.center().y), 4.0, theme::BED_EDGE);
        p.galley(Align2::LEFT_CENTER.align_size_within_rect(g.size(), b.shrink2(vec2(22.0, 0.0))).min, g, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{build, position_at};
    use super::*;

    // Quadrat zweimal: dieselbe Stelle kommt in jedem Durchgang vor
    const TWICE: &str = "(Test)\nG21 G90\nG0 X0 Y0 Z0\n\nM3 S1000\nG1 X100 F6000\nG1 Y100\nG1 X0\nG1 Y0\n(zweiter)\nG1 X100\nG1 Y100\nG1 X0\nG1 Y0\nM5";

    fn job() -> Vec<String> {
        crate::run::job_lines(TWICE)
    }

    #[test]
    fn job_lines_and_text_lines() {
        let l = build(TWICE.to_string(), None);
        assert_eq!(l.cmd, vec![1, 2, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14]);
        assert_eq!((text_line(&l.cmd, 0, 12), text_line(&l.cmd, 7, 12), text_line(&l.cmd, 12, 12)), (1, 10, 15));
        // andere Zählung (Prozent): anteilig
        assert_eq!(text_line(&l.cmd, 50, 100), 8);
        assert_eq!((text_line(&[], 3, 5), text_line(&l.cmd, 0, 0)), (0, 1));
        assert!(same_job(TWICE, &job()));
        assert!(!same_job(TWICE, &job()[1..]));
        assert!(!same_job(&TWICE.replace("X100", "X90"), &job()));
        assert!(!same_job(&format!("{TWICE}\nG0 X9"), &job()));
    }

    #[test]
    fn follows_the_position_not_the_buffer() {
        let l = build(TWICE.to_string(), None);
        let p = &*l.prog;
        let mut v = Live::default();
        // die Steuerung hat schon beide Durchgänge, die Maschine ist erst im ersten
        v.measure(p, [40.0, 0.0, 0.0], 15, 0, 1.0, true);
        let t = v.target(p, 15, 0, 1.0, true);
        let (i, _, at) = position_at(p, t).unwrap();
        assert_eq!(p.line[i], 5);
        assert!((at[0] - 40.0).abs() < 0.5, "{at:?}");
        // weiter: nie zurück in Bahnen, die schon vorbei sind
        for (k, (w, line)) in [([100.0, 50.0, 0.0], 6), ([50.0, 100.0, 0.0], 7), ([0.0, 50.0, 0.0], 8), ([40.0, 0.0, 0.0], 10), ([100.0, 50.0, 0.0], 11)].into_iter().enumerate() {
            let now = 2.0 + k as f64;
            v.measure(p, w, 15, 0, now, true);
            assert_eq!(p.line[position_at(p, v.target(p, 15, 0, now, true)).unwrap().0], line, "{w:?}");
        }
    }

    #[test]
    fn never_ahead_of_what_the_board_has() {
        let l = build(TWICE.to_string(), None);
        let p = &*l.prog;
        let mut v = Live::default();
        // Grenze: Zeile 5 (G1 X100) ist die nächste, die noch fehlt
        v.measure(p, [0.0, 0.0, 0.0], 5, 0, 0.0, true);
        assert!(v.target(p, 5, 0, 0.9, true) <= time_before_line(p, 5) + 1e-9);
        // angehalten: die Zeit läuft nicht weiter
        v.measure(p, [30.0, 0.0, 0.0], 8, 0, 1.0, true);
        assert_eq!(v.target(p, 8, 0, 1.8, false), v.target(p, 8, 0, 1.0, false));
        assert!(v.target(p, 8, 0, 1.8, true) > v.target(p, 8, 0, 1.0, true));
    }

    #[test]
    fn position_that_fits_nowhere_shows_the_buffer_line() {
        let l = build(TWICE.to_string(), None);
        let p = &*l.prog;
        let mut v = Live::default();
        v.measure(p, [40.0, 40.0, 3.0], 7, 0, 0.0, true);
        assert_eq!(v.target(p, 7, 0, 0.5, true), time_before_line(p, 7));
        // gefunden, dann länger nichts: wieder die Puffer-Grenze statt stehen zu bleiben
        v.measure(p, [40.0, 0.0, 0.0], 7, 0, 1.0, true);
        assert!(v.target(p, 7, 0, 1.0, true) < time_before_line(p, 7));
        v.measure(p, [40.0, 40.0, 3.0], 8, 0, 4.0, true);
        assert_eq!(v.target(p, 8, 0, 4.0, true), time_before_line(p, 8));
        // Programm ganz gesendet: Ende
        assert_eq!(time_before_line(p, 99), p.total_time);
    }

    #[test]
    fn glides_and_jumps() {
        assert_eq!(glide(0.0, 10.0, 0.016), 10.0);
        assert_eq!(glide(5.0, 5.00001, 0.016), 5.00001);
        let a = glide(5.0, 6.0, 0.016);
        assert!(a > 5.0 && a < 6.0);
        assert!(glide(5.0, 6.0, 9.0) < 6.0);
    }
}
