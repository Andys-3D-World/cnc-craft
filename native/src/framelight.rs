//! RAHMEN MIT LASERLICHT: derselbe Rahmen wie „Rahmen abfahren“ (jobtools.rs), aber der Laser leuchtet dabei schwach
//! (ab Werk 5 %), damit man auf dem Material sieht, wo der Auftrag liegt. Einmal herum, solange der Knopf gehalten wird.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nicht an einem echten Laser ausprobiert:
//!  - Nur solange die Maus auf dem Knopf gedrückt bleibt. Loslassen, Verlassen des Knopfs, anderes Fenster vorne, Fenster
//!    verkleinert, Stopp, Trennen und die Zeitgrenze halten an (Halt, dann Reset – wie der Stopp-Knopf); der Reset schaltet
//!    den Laser aus. Danach braucht es ein neues Drücken.
//!  - Wächter im eigenen Faden: meldet sich das Fenster nicht mehr (hängt), hält er die Maschine an.
//!  - Nur wenn die Steuerung selbst sagt, dass sie im Laser-Modus ist (`$32=1`, vor jedem Rahmen frisch gelesen): Dann geht
//!    der Strahl mit M4 im Stand aus. Ohne Laser-Modus bliebe er im Halt an, oder eine Spindel liefe los.
//!  - Licht nur auf den vier Seiten (G1). Der Weg zur ersten Ecke geht mit ausgeschaltetem Laser (M5, G0).
//!  - Höchstens 20 %. Marlin, Ruida und K40 haben keinen solchen Modus: dort gibt es den Knopf nicht.
use crate::jobtools::Frame;
use crate::jsmath::js_num;
use crate::laserstep::board_max;
use crate::mach::Brake;
use crate::press;
use crate::probeio::{wcs_sync, LimitHere, Pio};
use crate::rpsect;
use crate::settings::Settings;
use crate::spindle::{fire_stop, FireCheck};
use crate::theme::{self, Btn, Slot, WARNING, W};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const KEY_POWER: &str = "cnc_craft_frame_light";
const POWER: f64 = 5.0;
const POWER_MAX: f64 = 20.0;
/// mm/min, wenn die Achsen so schnell dürfen: zügig, damit das Licht keine Spur hinterlässt
const FEED: f64 = 3000.0;
/// spätestens dann ist Schluss, auch wenn weiter gedrückt wird
const MAX_MS: f64 = 180_000.0;
/// so lange darf das Fenster schweigen, bis der Wächter anhält
const SILENT_MS: u64 = 800;
/// Wächter: der Rahmen ist vorbei
const OVER: u64 = u64::MAX;
/// Wächter: das Fenster hat den Rahmen aus der Hand gegeben, ohne ihn zu beenden
const GONE: u64 = u64::MAX - 1;

/// Leistung im Feld: 0,1 … 20 %, sonst 5 %
pub fn clean_power(s: &str) -> f64 {
    let v = s.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
    v.unwrap_or(POWER).clamp(0.1, POWER_MAX)
}

/// Vorschub für die Seiten: nie über dem, was die Achsen dürfen ($110/$111). Sonst rechnet GRBL bei M4 die Leistung herunter
pub fn light_feed(set: &HashMap<String, String>) -> f64 {
    ["$110", "$111"].iter().filter_map(|k| set.get(*k)?.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 1.0).fold(FEED, f64::min).floor()
}

/// Die Seiten des Rahmens mit Licht: aus den Eilgängen (G0) werden Fahrten mit Vorschub. Der erste Punkt ist der Anfang
pub fn light_moves(pts: &[String], feed: f64) -> Vec<String> {
    pts.iter().skip(1).map(|l| format!("{} F{}", l.replacen(" G0 ", " G1 ", 1), js_num(feed))).collect()
}

/// Ablauf im eigenen Faden. true = einmal herum, Laser aus. Bei allem anderen steht die Maschine oder wird gerade angehalten
pub fn light_seq(io: &Pio, f: &Frame, percent: f64, home_lost: bool, brake: Brake) -> bool {
    let ask = |l: &str, ms: f64| !io.stopped() && io.send_and_wait(l, ms, true).ok;
    // Erst aus, dann fragen: nach einem Reset gilt G54, die Wahl des Nutzers wird hier wieder eingestellt
    let asked = (!f.m9 || ask("M9", 4000.0)) && ask("M5", 4000.0) && wcs_sync(io, &|| io.stopped()) && ask("$$", 4000.0);
    if !asked {
        if !io.stopped() {
            io.log(io.tx.t("frame.failed"));
        }
        return false;
    }
    let set: HashMap<String, String> = ["$22", "$23", "$27", "$30", "$32", "$110", "$111", "$130", "$131", "$132"].iter().filter_map(|k| Some((k.to_string(), io.w.setting(k)?))).collect();
    let Some(max) = board_max(&set) else {
        io.log(io.tx.t("frame.lightMode"));
        return false;
    };
    io.fresh_status();
    let s = io.snap();
    if s.reports > 0 {
        match f.limits(&LimitHere { settings: &set, mpos: s.mpos, wpos: s.wpos, home_lost }, &io.tx) {
            Ok(warn) => warn.into_iter().for_each(|w| io.log(w)),
            Err(e) => {
                io.log(e);
                return false;
            }
        }
    }
    let (power, feed) = (crate::laserfire::test_s(percent, max), light_feed(&set));
    let drive = |l: &str| ask(l, 8000.0) && io.settled(MAX_MS);
    let mut armed = false;
    let done = f.lift_line().is_none_or(|l| drive(&l))
        && f.pts.first().is_some_and(|l| drive(l))
        && {
            io.log(io.tx.tv("frame.lightOn", &[("p", js_num(percent)), ("s", js_num(power))]));
            // noch gilt G0, die Maschine steht: M4 leuchtet erst mit der ersten Seite
            armed = true;
            ask(&format!("M4 S{}", js_num(power)), 8000.0)
        }
        && light_moves(&f.pts, feed).iter().all(|l| ask(l, 8000.0))
        && io.settled(MAX_MS)
        && ask("M5", MAX_MS);
    if done {
        io.log(io.tx.t("frame.done"));
    } else if !io.stopped() {
        // keine Antwort, Fehler oder zu lange unterwegs: anhalten, der Reset schaltet den Laser aus. Im Alarm ist er es schon
        if io.state() != "Alarm" {
            brake.stop();
        }
        io.log(io.tx.t("frame.failed"));
    } else if armed {
        // Stopp genau zwischen M4 und der ersten Seite: Die Maschine steht, also schickt der Stopp keinen Reset, und M4 bliebe
        // für die nächste Fahrt eingestellt. Kommt doch ein Reset, verwirft er diese Zeile und schaltet selbst aus
        let _ = io.m.send_line("M5");
    }
    done
}

/// Hält an, sobald das Fenster zu lange schweigt. `beat` = letztes Lebenszeichen in ms seit `t0`
fn watch(beat: Arc<AtomicU64>, t0: Instant, brake: Brake) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(50));
        let b = beat.load(Ordering::SeqCst);
        if b == OVER {
            return;
        }
        if (b == GONE || (t0.elapsed().as_millis() as u64).saturating_sub(b) > SILENT_MS) && beat.compare_exchange(b, OVER, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            return brake.stop();
        }
    });
}

/// Rahmen, der gerade gehalten wird
struct Held {
    t0: Instant,
    beat: Arc<AtomicU64>,
    /// Bild, in dem der Knopf zuletzt gedrückt gemeldet wurde
    pass: u64,
}

#[derive(Default)]
pub struct LightUi {
    /// Feld „Leistung“, None = noch nicht geladen
    power: Option<String>,
    held: Option<Held>,
    /// nach einem Rahmen erst loslassen, bevor der nächste geht
    latch: bool,
}

/// andere Maschine gewählt (slots.rs) oder Fenster zu: nichts fährt ohne den Knopf weiter – der Wächter hält sofort an
impl Drop for Held {
    fn drop(&mut self) {
        // hier schreibt nur noch der Ablauf selbst (OVER am Ende); bleibt das stehen, war er schon fertig
        let b = self.beat.load(Ordering::SeqCst);
        if b != OVER {
            let _ = self.beat.compare_exchange(b, GONE, Ordering::SeqCst, Ordering::SeqCst);
        }
    }
}

impl App {
    /// jedes Bild (auch mit verdecktem Fenster): Rahmen fertig, oder muss er enden?
    pub(crate) fn light_poll(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.jt.light.latch = false;
        }
        if self.jt.light.held.is_none() {
            return;
        }
        self.jt_poll();
        let running = self.jt_running();
        let Some(h) = self.jt.light.held.as_ref() else { return };
        if !running || h.beat.load(Ordering::SeqCst) == OVER {
            self.jt.light.held = None;
            return;
        }
        let (focused, minimized) = ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
        let c = FireCheck {
            held: h.pass + 1 >= ctx.cumulative_pass_nr(),
            focused,
            minimized,
            connected: self.link.connected(),
            job: self.link.has_job(),
            elapsed_ms: h.t0.elapsed().as_secs_f64() * 1000.0,
            max_ms: MAX_MS,
        };
        let Some(why) = fire_stop(&c) else {
            h.beat.store(h.t0.elapsed().as_millis() as u64, Ordering::SeqCst);
            ctx.request_repaint_after(Duration::from_millis(40));
            return;
        };
        h.beat.store(OVER, Ordering::SeqCst);
        self.jt.light.held = None;
        if why != "conn" {
            if let Err(e) = self.link.stop() {
                self.err_line(e);
            }
            self.log(if why == "timeout" { self.tx.tv("lf.timeout", &[("s", js_num(MAX_MS / 1000.0))]) } else { self.tx.t("frame.lightStop") });
        }
    }

    fn light_start(&mut self, ctx: &egui::Context) {
        let Some(f) = self.frame_ready() else { return };
        let Some(brake) = self.link.brake() else { return };
        let percent = clean_power(self.jt.light.power.as_deref().unwrap_or(""));
        let (home_lost, t0, beat) = (self.link.home_lost(), Instant::now(), Arc::new(AtomicU64::new(0)));
        watch(beat.clone(), t0, brake.clone());
        self.jt.light.held = Some(Held { t0, beat: beat.clone(), pass: ctx.cumulative_pass_nr() });
        self.jt_spawn(ctx, move |io| {
            light_seq(io, &f, percent, home_lost, brake);
            beat.store(OVER, Ordering::SeqCst);
            None
        });
    }

    /// Leistung, Halte-Knopf und Warnung unter „Rahmen abfahren“ (nur Laser an einer GRBL-Steuerung)
    pub(crate) fn light_rows(&mut self, ui: &mut egui::Ui) {
        let mut p = self.jt.light.power.take().unwrap_or_else(|| js_num(clean_power(&Settings::load().get(KEY_POWER).unwrap_or_default())));
        let (label, tip) = (self.tx.t("frame.lightPower"), self.tx.t("frame.lightPowerTip"));
        if rpsect::plain_row(ui, &label, &tip, |ui| ui.add(rpsect::field(&mut p)).on_hover_text(&tip).lost_focus()) {
            p = js_num(clean_power(&p));
            self.sp_save(KEY_POWER, p.clone());
        }
        self.jt.light.power = Some(p);
        let mine = self.jt.light.held.is_some();
        let live = mine || (self.link.connected() && !self.jt_running() && !self.link.is_braking() && self.jt_can());
        let kind = if mine { Btn::Danger } else { Btn::Secondary };
        let w = ui.available_width();
        let r = theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(w, 28.0)), Some("laser"), &self.tx.t("frame.light"), live).on_hover_text(self.tx.t("frame.lightTip"));
        if press::held(&r) {
            let ctx = ui.ctx().clone();
            if let Some(h) = self.jt.light.held.as_mut() {
                h.pass = ctx.cumulative_pass_nr();
            } else if !self.jt.light.latch {
                self.jt.light.latch = true;
                self.light_start(&ctx);
            }
        }
        ui.add(egui::Label::new(RichText::new(self.tx.t("lf.safety")).font(theme::font(9.4, W::Regular)).color(WARNING)).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(v: &[(&str, &str)]) -> HashMap<String, String> {
        v.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn five_percent_unless_told_otherwise_and_never_more_than_twenty() {
        assert_eq!(["", "x", "0", "-3", "NaN"].map(clean_power), [5.0; 5]);
        assert_eq!([" 2,5 % ", "7", "100", "0.01"].map(clean_power), [2.5, 7.0, 20.0, 0.1]);
    }

    /// M4 rechnet die Leistung nach dem Tempo: der Vorschub liegt nie über dem, was die Achsen schaffen
    #[test]
    fn the_feed_stays_within_the_axes() {
        assert_eq!(light_feed(&set(&[])), 3000.0);
        assert_eq!(light_feed(&set(&[("$110", "6000.000"), ("$111", "1200.500")])), 1200.0);
        assert_eq!(light_feed(&set(&[("$110", "0"), ("$111", "x")])), 3000.0);
    }

    /// Licht nur auf den Seiten: der Weg zur ersten Ecke bleibt ein Eilgang ohne Laser
    #[test]
    fn only_the_sides_are_lit() {
        let pts = ["G21 G90 G0 X1.00 Y2.00", "G21 G90 G0 X3.00 Y2.00", "G21 G90 G0 Y4.00"].map(String::from);
        assert_eq!(light_moves(&pts, 3000.0), ["G21 G90 G1 X3.00 Y2.00 F3000", "G21 G90 G1 Y4.00 F3000"]);
        assert!(light_moves(&pts[..1], 3000.0).is_empty());
    }

    use crate::fakegrbl::Board;
    use crate::jobtools::{frame_lines, Bounds};
    use crate::slots::tests::{app, laser, press_until, T};

    /// Schein-Laser: verbunden, Laser-Modus nach `mode32`, ein Auftrag von 20/20 bis 120/100 geladen, `speed` × echt
    fn ready(mode32: &str, speed: f64) -> (T, Board) {
        let mut t = app();
        laser(&mut t);
        let b = t.connect("/dev/cu.a");
        {
            let mut s = b.sim.lock().unwrap();
            s.speed = speed;
            s.settings = format!("$22=1\r\n$23=0\r\n$27=1.000\r\n$30=1000\r\n$32={mode32}\r\n$110=6000.000\r\n$111=2400.000\r\n$130=300.000\r\n$131=200.000\r\n$132=80.000\r\n");
        }
        let text = "G21 G90\nG0 X20 Y20\nM4 S800\nG1 X120 Y20 F900\nG1 X120 Y100\nG1 X20 Y20\nM5\n";
        let inp = crate::run::LoadIn { text, name: "x", mode: "laser", print: String::new(), s_max: 1000.0, spin: Default::default(), rotary: false, step: 0 };
        assert!(t.app.runner.load(&mut t.app.link, inp, &t.app.tx).1.is_some());
        (t, b)
    }

    fn frame(x1: f64) -> Frame {
        let b = Bounds { x0: 20.0, y0: 20.0, x1, y1: 100.0 };
        Frame { pts: frame_lines(&b, false, false, 0.0), lift: None, m9: false, b, a_axis: false, along_y: false, turn: 0.0 }
    }

    /// Ablauf ohne Fenster: (Ergebnis, was am Board ankam, Meldungen)
    fn run(t: &mut T, b: &Board, f: &Frame) -> (bool, Vec<String>, Vec<String>) {
        let n = b.lines().len();
        let link = &t.app.link;
        let out = Arc::new(std::sync::Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), crate::texts::Texts::new("en"), Box::new(move |s| o.lock().unwrap().push(s)));
        let ok = light_seq(&io, f, 5.0, false, link.brake().unwrap());
        let said = out.lock().unwrap().clone();
        (ok, b.lines()[n..].to_vec(), said)
    }

    const SIDES: [&str; 4] = ["G21 G90 G1 X120.00 Y20.00 F2400", "G21 G90 G1 X120.00 Y100.00 F2400", "G21 G90 G1 X20.00 Y100.00 F2400", "G21 G90 G1 X20.00 Y20.00 F2400"];

    /// Einmal herum: aus, Einstellungen frisch, ohne Licht zur ersten Ecke, dann die Seiten mit 5 %, am Ende aus
    #[test]
    fn once_around_with_the_light_only_on_the_sides() {
        let (mut t, b) = ready("1", 40.0);
        let (ok, sent, said) = run(&mut t, &b, &frame(120.0));
        let mut want = vec!["M5", "$G", "$$", "G21 G90 G0 X20.00 Y20.00", "M4 S50"];
        want.extend(SIDES);
        want.push("M5");
        assert_eq!((ok, sent), (true, want.iter().map(|s| s.to_string()).collect()), "{said:?}");
        assert_eq!(said.last(), Some(&t.app.tx.t("frame.done")));
    }

    /// Kein Laser-Modus (eine Spindel liefe los) oder außerhalb der Maschine: nichts fährt, nichts leuchtet
    #[test]
    fn without_laser_mode_or_beyond_the_limits_nothing_happens() {
        for (mode32, x1) in [("0", 120.0), ("1", 900.0)] {
            let (mut t, b) = ready(mode32, 40.0);
            let (ok, sent, said) = run(&mut t, &b, &frame(x1));
            assert_eq!((ok, sent), (false, ["M5", "$G", "$$"].map(String::from).to_vec()), "{said:?}");
            assert_eq!(said.len(), 1, "{said:?}");
            assert_eq!(said[0] == t.app.tx.t("frame.lightMode"), mode32 == "0", "{said:?}");
        }
    }

    /// Die Steuerung lehnt eine Seite ab, während die vorige schon leuchtet: anhalten, nicht warten
    #[test]
    fn a_refused_side_stops_the_machine() {
        let (mut t, b) = ready("1", 1.0);
        b.sim.lock().unwrap().canned.push((SIDES[1].into(), "error:20\r\n".into()));
        let (ok, sent, said) = run(&mut t, &b, &frame(120.0));
        assert!(!ok && sent.contains(&SIDES[0].to_string()) && !sent.contains(&SIDES[2].to_string()), "{sent:?}");
        assert_eq!(said.last(), Some(&t.app.tx.t("frame.failed")));
        t.until("reset", |_| b.lines().iter().any(|l| l == "<0x18>"));
        let l = b.lines();
        assert!(l.iter().position(|l| l == "<!>") < l.iter().position(|l| l == "<0x18>"), "{l:?}");
    }

    /// Stopp nach M4, bevor die erste Seite hinausgeht: Der Laser bleibt nicht für die nächste Fahrt scharf
    #[test]
    fn a_stop_before_the_first_side_leaves_the_laser_off() {
        let (mut t, b) = ready("1", 40.0);
        // keine Antwort auf M4: der Ablauf wartet genau dort
        b.sim.lock().unwrap().canned.push(("M4 S50".into(), String::new()));
        let ctx = t.ctx.clone();
        t.app.light_start(&ctx);
        let t0 = Instant::now();
        while !b.lines().iter().any(|l| l == "M4 S50") {
            assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", b.lines());
            if let Some(h) = t.app.jt.light.held.as_ref() {
                h.beat.store(h.t0.elapsed().as_millis() as u64, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        t.app.link.stop().unwrap();
        t.until("off", |_| b.lines().iter().skip_while(|l| *l != "M4 S50").any(|l| l == "M5" || l == "<0x18>"));
        assert!(!b.lines().iter().any(|l| l.contains("G1 X")), "{:?}", b.lines());
    }

    /// Mit der Maus: läuft bis zum Loslassen oder Verlassen des Knopfs, dann Halt und Reset, und nie von selbst weiter
    #[test]
    fn the_light_ends_with_the_hand_on_the_button() {
        for leave in [false, true] {
            let (mut t, b) = ready("1", 1.0);
            let label = t.app.tx.t("frame.light");
            let (l, off) = press_until(&mut t, &b, &label, leave, |a, ui| a.position_job_section(ui), &["<!>"]);
            let end = if leave { 1.4 } else { 1.7 };
            assert!(off >= end - 0.01 && off < end + 0.45, "{off} {l:?}");
            let stop = l.iter().position(|l| l == "<!>").unwrap();
            assert!(l[..stop].iter().filter(|l| *l == "$$").count() == 1 && l[..stop].iter().any(|l| l.contains("G0 X20.00")), "{l:?}");
            assert!(l[stop + 1..].iter().any(|l| l == "<0x18>"), "{l:?}");
            assert!(!l[stop..].iter().any(|l| l.contains("G1 ") || l.contains("G0 ") || l.contains("M4")), "{l:?}");
            assert!(t.app.jt.light.held.is_none(), "{:?}", t.app.st.log);
            t.until("over", |a| !a.jt_running());
        }
    }

    /// Das Fenster hängt (kein Bild mehr), oder der Rahmen verschwindet beim Wechsel der Maschine: der Wächter hält an
    #[test]
    fn a_silent_window_stops_the_machine() {
        for gone in [false, true] {
            let (mut t, b) = ready("1", 1.0);
            let ctx = t.ctx.clone();
            t.app.light_start(&ctx);
            assert!(t.app.jt.light.held.is_some(), "{:?}", t.app.st.log);
            let t0 = Instant::now();
            if gone {
                t.app.jt = Default::default();
            }
            while !b.lines().iter().any(|l| l == "<0x18>") {
                assert!(t0.elapsed() < Duration::from_secs(8), "{:?}", b.lines());
                std::thread::sleep(Duration::from_millis(5));
            }
            let n = b.lines().len();
            std::thread::sleep(Duration::from_millis(300));
            assert!(!b.lines()[n..].iter().any(|l| l.contains('X') || l.contains("M4")), "{:?}", b.lines());
        }
    }
}
