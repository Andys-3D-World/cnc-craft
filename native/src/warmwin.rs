//! SPINDEL WARMLAUFEN LASSEN (Maschine → Werkzeug → Spindel): Fenster mit den Stufen (core/src/warmup.rs) und der Ablauf.
//!
//! Sicherheit: Die Spindel läuft erst nach einer Rückfrage an. Der Ablauf zählt die Zeit selbst (kein G4), darum wirken Stopp,
//! „Spindel aus“ und das Trennen sofort: Er schickt dann M5 und nichts mehr danach. Er gehört zu den Abläufen von probetab.rs;
//! solange er läuft, sind Fahren, Makros und der Start gesperrt. Es bewegt sich keine Achse. Nicht an einer echten Maschine
//! ausprobiert.
use crate::gens::{form, num, stage};
use crate::jsmath::js_num;
use crate::probeio::Pio;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, ACCENT, BORDER, MUTED, SUCCESS, TEXT, WARNING};
use crate::warmup::{self, clock, Warm};
use crate::{rpsect, App};
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, Stroke};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Was der Ablauf gerade tut (für die Anzeige)
#[derive(Default)]
pub struct Live {
    /// Stufe und seit wann
    at: Option<(usize, Instant)>,
}
impl Live {
    pub fn at(&self) -> Option<(usize, Instant)> {
        self.at
    }
}
pub type Shared = Arc<Mutex<Live>>;
/// Stufen, laufende Stufe und seit wann
pub type LiveView = (Vec<(f64, f64)>, Option<(usize, Instant)>);

/// Was der Ablauf braucht
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub plan: Vec<(f64, f64)>,
    /// M3 oder M4 (nach „Drehrichtung umkehren“)
    pub code: String,
    pub m8: bool,
}

/// Restzeit aller Stufen in Sekunden
fn left(plan: &[(f64, f64)], at: Option<(usize, Instant)>) -> f64 {
    let Some((i, t)) = at else { return plan.iter().map(|p| p.1).sum() };
    let here = plan.get(i).map_or(0.0, |p| (p.1 - t.elapsed().as_secs_f64()).max(0.0));
    here + plan.iter().skip(i + 1).map(|p| p.1).sum::<f64>()
}

/// Ablauf im eigenen Faden. true = alle Stufen gelaufen. Am Ende ist die Spindel immer aus, soweit die Leitung noch steht
pub fn sequence(io: &Pio, r: &Run, live: &Shared, cancel: &dyn Fn() -> bool) -> bool {
    let end = || cancel() || io.stopped() || !io.connected();
    let still = || matches!(io.state().split(':').next().unwrap_or(""), "" | "Idle");
    let n = r.plan.len();
    let mut why = None;
    'run: for (i, (rpm, sec)) in r.plan.iter().enumerate() {
        for l in warmup::lines(&r.code, *rpm, i == 0, r.m8) {
            if end() {
                break 'run;
            }
            if !io.send_and_wait(&l, 5000.0, false).ok {
                why = Some("wu.failed");
                break 'run;
            }
        }
        let t0 = Instant::now();
        if let Ok(mut l) = live.lock() {
            l.at = Some((i, t0));
        }
        io.log(io.tx.tv("wu.log.step", &[("i", (i + 1).to_string()), ("n", n.to_string()), ("s", js_num(*rpm)), ("t", clock(*sec))]));
        while t0.elapsed().as_secs_f64() < *sec {
            if end() {
                break 'run;
            }
            // Alarm, Halt oder Tür: die Steuerung hat selbst eingegriffen
            if !still() {
                why = Some("wu.state");
                break 'run;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        if i + 1 == n {
            why = Some("");
        }
    }
    let done = why == Some("");
    // immer ausschalten, auch nach einem Stopp; im Alarm hat GRBL sie schon ausgeschaltet
    let mut off = true;
    for l in crate::spindle::off_lines(r.m8) {
        off &= io.connected() && io.m.send_line(&l).is_ok();
    }
    io.log(io.tx.t(match (off, why) {
        (false, _) => "wu.lost",
        (_, Some("")) => "wu.done",
        (_, Some(k)) => k,
        _ => "wu.stopped",
    }));
    done && off
}

/// Fenster
pub struct WarmWin {
    pub w: Warm,
    /// Rückfrage offen
    ask: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    None,
    Close,
    Save,
    Start,
    Cancel,
}

/// Bild: Drehzahl über der Zeit als Treppe, der laufende Stand gefüllt
fn picture(p: &egui::Painter, area: Rect, tx: &Texts, plan: &[(f64, f64)], max: f64, at: Option<(usize, Instant)>) {
    let total: f64 = plan.iter().map(|s| s.1).sum::<f64>().max(1.0);
    let r = Rect::from_min_max(area.min + vec2(66.0, 26.0), area.max - vec2(22.0, 46.0));
    let top = plan.iter().map(|s| s.0).fold(0.0, f64::max).max(max * 0.5).max(1.0) * 1.08;
    let x = |s: f64| r.left() + (s / total) as f32 * r.width();
    let y = |v: f64| r.bottom() - (v / top) as f32 * r.height();
    let done = total - left(plan, at);
    let (mut t, n) = (0.0, plan.len());
    for (i, (rpm, sec)) in plan.iter().enumerate() {
        let b = Rect::from_min_max(pos2(x(t) + 2.0, y(*rpm)), pos2(x(t + sec) - 2.0, r.bottom()));
        p.rect_filled(b, 4, ACCENT.gamma_multiply(0.22));
        if at.is_some() && done > t {
            let part = Rect::from_min_max(b.min, pos2(x(done.min(t + sec)).min(b.right()).max(b.left()), b.bottom()));
            p.rect_filled(part, 4, SUCCESS.gamma_multiply(0.55));
        }
        p.line_segment([b.left_top(), b.right_top()], Stroke::new(2.6, ACCENT));
        // Drehzahl über der Stufe; bei vielen Stufen nur, wo Platz ist
        if b.width() > 40.0 || i == 0 || i + 1 == n {
            p.text(pos2(b.center().x, b.top() - 6.0), Align2::CENTER_BOTTOM, js_num(*rpm), FontId::proportional(13.0), TEXT);
        }
        if b.width() > 40.0 {
            p.text(pos2(b.center().x, r.bottom() + 8.0), Align2::CENTER_TOP, clock(*sec), FontId::proportional(12.0), MUTED);
        }
        t += sec;
    }
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.2, BORDER));
    p.line_segment([r.left_bottom(), r.left_top() - vec2(0.0, 8.0)], Stroke::new(1.2, BORDER));
    p.text(area.left_top() + vec2(2.0, 0.0), Align2::LEFT_TOP, tx.t("wu.axis"), FontId::proportional(12.0), MUTED);
    p.text(pos2(r.right(), area.bottom()), Align2::RIGHT_BOTTOM, "min:s", FontId::proportional(11.0), MUTED);
}

impl WarmWin {
    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, max: f64) {
        let w = &mut self.w;
        form::card_named(ui, tx.t("wu.sec.speed"), "spindleWarm");
        num(ui, tx.t("wu.from"), &mut w.from, 1.0, max, if max >= 2000.0 { 100.0 } else { 10.0 }, "");
        num(ui, tx.t("wu.to"), &mut w.to, 1.0, max, if max >= 2000.0 { 100.0 } else { 10.0 }, "");
        num(ui, tx.t("wu.steps"), &mut w.steps, 1.0, warmup::STEPS_MAX, 1.0, "");
        num(ui, tx.t("wu.min"), &mut w.min, warmup::MIN.0, warmup::MIN.1, 0.5, "min");
        form::card_named(ui, tx.t("wu.sec.remind"), "bell");
        ui.label(tx.t("wu.remind"));
        form::toggle(ui, true, &mut w.remind);
        ui.end_row();
        form::note(ui, tx.t("wu.remindTip"), MUTED, true);
    }

    /// `block`: warum es gerade nicht geht (Text), `live`: läuft gerade
    #[allow(clippy::too_many_arguments)]
    fn ui(&mut self, ctx: &egui::Context, tx: &Texts, max: f64, block: Option<String>, live: Option<LiveView>, last: Option<String>) -> Act {
        let (mut act, mut open, before) = (Act::None, true, self.w);
        crate::gens::big_window(ctx, tx.t("wu.title"), "spindleWarm", &mut open, |ui, body_h| {
            crate::gens::two_sides(
                ui,
                "spindleWarm",
                body_h,
                Some(tx.t("wu.desc")),
                self,
                |w, ui| {
                    // läuft es, sind die Felder gesperrt (ohne eigene Fläche, sonst bräche das Raster)
                    if live.is_some() {
                        ui.disable();
                    }
                    w.fields(ui, tx, max);
                },
                |w, ui| {
                    let plan = live.as_ref().map_or_else(|| w.w.plan(max), |l| l.0.clone());
                    let mut info = vec![match &live {
                        Some((p, at)) => tx.tv("wu.left", &[("t", clock(left(p, *at)))]),
                        None => tx.tv("wu.total", &[("n", plan.len().to_string()), ("t", clock(plan.iter().map(|p| p.1).sum()))]),
                    }];
                    info.extend(last.clone());
                    let warn: Vec<String> = block.iter().filter(|_| live.is_none()).cloned().collect();
                    let n = stage::Notes::new(ui, &info, &warn, tx.t("wu.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink(16.0), tx, &plan, max, live.as_ref().and_then(|l| l.1));
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            if live.is_some() {
                // wie jeder Stopp: wirkt beim Drücken, nicht erst beim Loslassen
                let mut stop = false;
                let (c, _) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("wu.start"), false, |ui| {
                    stop = crate::press::now(&ui.add(egui::Button::new(egui::RichText::new(tx.t("wu.cancel")).strong().color(theme::DANGER))));
                });
                act = if stop { Act::Cancel } else if c { Act::Close } else { Act::None };
            } else {
                let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("wu.start"), block.is_none(), |_| {});
                if k {
                    self.ask = true;
                }
                if c {
                    act = Act::Close;
                }
            }
        });
        if self.ask {
            let plan = self.w.plan(max);
            let (mut no, mut yes) = (false, false);
            egui::Modal::new(egui::Id::unique("warm-confirm")).show(ctx, |ui| {
                ui.set_max_width(420.0);
                let t = tx.tv("wu.confirm", &[("a", js_num(plan[0].0)), ("b", js_num(plan[plan.len() - 1].0)), ("t", clock(plan.iter().map(|p| p.1).sum()))]);
                ui.add(egui::Label::new(t).wrap());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    no = ui.button(tx.t("dlg.cancel")).clicked();
                    yes = ui.button(egui::RichText::new(tx.t("wu.go")).strong()).clicked();
                });
            });
            if yes || no || live.is_some() || block.is_some() {
                self.ask = false;
            }
            if yes && block.is_none() && live.is_none() {
                act = Act::Start;
            }
            return act;
        }
        if act == Act::None && (!open || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        if act == Act::None && self.w != before {
            act = Act::Save;
        }
        act
    }
}

impl App {
    fn warm_load(&self) -> Warm {
        let st = Settings::load();
        let all = st.json(warmup::KEY);
        Warm::read(all.as_ref().and_then(|a| a.get(crate::gcode::magazine_key(&st))), self.max_spindle())
    }
    fn warm_save(&mut self, w: &Warm) {
        let st = Settings::load();
        let v = warmup::with(st.json(warmup::KEY), &crate::gcode::magazine_key(&st), w).to_string();
        let mut own = crate::natstore::Store::load();
        own.set(warmup::KEY, v);
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.errSave", &[("e", e)]));
        }
    }

    pub(crate) fn warm_open(&mut self) {
        if self.cur_mode() != "mill" || matches!(self.proto_now(), "ruida" | "k40") {
            return self.log(self.tx.t("wu.onlyMill"));
        }
        self.ex.warm = Some(WarmWin { w: self.warm_load(), ask: false });
    }

    /// Warum das Warmlaufen gerade nicht geht
    fn warm_block(&self) -> Option<String> {
        if !self.link.connected() {
            return Some(self.tx.t("conn.connectFirst"));
        }
        if self.cur_mode() != "mill" {
            return Some(self.tx.t("wu.onlyMill"));
        }
        if self.link.has_job() || self.probe.busy() || self.runner.busy() || self.tc.busy() || self.b3.mac.running() || self.sp_firing() {
            return Some(self.tx.t("sp.jobRunning"));
        }
        let s = self.link.watch.snap().state;
        if s == "Alarm" {
            return Some(self.tx.t("m.unlockFirst"));
        }
        if !matches!(s.as_str(), "" | "Idle") {
            return Some(self.tx.tv("m.jogNotIdle", &[("s", s)]));
        }
        // im Laser-Modus wäre es der Strahl
        let laser = !self.link.firmware.as_deref().is_some_and(|f| f.starts_with("Marlin")) && crate::laserstep::tool_now(&self.link.settings) == crate::laserstep::Tool::Laser;
        laser.then(|| self.tx.t("lst.no.spindle"))
    }

    pub(crate) fn warm_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.warm.take() else { return };
        let max = self.max_spindle();
        let live = self.probe.warm_live();
        if live.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let last = (w.w.last > 0).then(|| self.tx.tv("wu.last", &[("d", crate::upkeepwin::day_text(&self.tx.lang, w.w.last))]));
        let act = w.ui(ctx, &self.tx, max, self.warm_block(), live, last);
        match act {
            Act::Close => return,
            Act::None => {}
            Act::Save => self.warm_save(&w.w),
            Act::Cancel => self.warm_cancel(),
            Act::Start => {
                self.warm_save(&w.w);
                self.warm_start(&w.w, ctx);
            }
        }
        self.ex.warm = Some(w);
    }

    fn warm_start(&mut self, w: &Warm, ctx: &egui::Context) {
        if let Some(t) = self.warm_block() {
            return self.log(t);
        }
        let (code, m8) = self.sp_code();
        let run = Run { plan: w.plan(self.max_spindle()), code, m8 };
        self.warm_spawn(run, ctx);
    }

    pub(crate) fn warm_cancel(&mut self) {
        self.probe.map_cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Ablauf zu Ende (probetab.rs): alle Stufen gelaufen = heute warm
    pub(crate) fn warm_done(&mut self, ok: bool) {
        self.sp_forget();
        self.link.note_tool(false);
        if ok {
            let w = Warm { last: crate::upkeepwin::today(), ..self.warm_load() };
            self.warm_save(&w);
            if let Some(win) = &mut self.ex.warm {
                win.w.last = w.last;
            }
        }
    }

    /// Zeile in der Start-Checkliste: heute lief die Spindel noch nicht (nur, wenn die Erinnerung an ist)
    pub(crate) fn warm_hint(&mut self) -> Option<String> {
        if self.runner.job.as_ref().is_none_or(|j| j.mode != "mill") {
            return None;
        }
        let w = self.warm_load();
        let day = crate::upkeepwin::today();
        (w.remind && w.last != day && !self.upkeep_ran_today()).then(|| self.tx.t("wu.cold"))
    }

    /// Zeile im Spindel-Bereich: Knopf zum Fenster, während des Warmlaufens der Stand
    pub(crate) fn warm_row(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        if let Some((plan, at)) = self.probe.warm_live() {
            let i = at.map_or(0, |a| a.0);
            let t = self.tx.tv("wu.step", &[("i", (i + 1).to_string()), ("n", plan.len().to_string()), ("s", js_num(plan.get(i).map_or(0.0, |p| p.0))), ("t", clock(left(&plan, at)))]);
            ui.add(egui::Label::new(egui::RichText::new(t).font(theme::font(10.4, theme::W::Semi)).color(WARNING)).wrap());
            if crate::press::now(&rpsect::stop_button(ui, &mut self.icons, vec2(w, 26.0), &self.tx.t("wu.cancel"), true)) {
                self.warm_cancel();
            }
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("spindleWarm"), &self.tx.t("wu.btn"), true).on_hover_text(self.tx.t("tip.cmd.spindleWarm")).clicked() {
            self.warm_open();
        }
    }

    /// nur für Bilder (pagelook.rs): Zahl = so viele Sekunden läuft es schon (kein Board)
    pub(crate) fn look_warm(&mut self, what: &str) {
        self.warm_open();
        if let Ok(s) = what.parse::<u64>() {
            let plan = Warm::read(None, 24000.0).plan(24000.0);
            self.probe.look_warm(plan, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;

    fn setup() -> (Link, Board, Arc<Mutex<Vec<String>>>, Pio) {
        let (b, rd, wr) = Board::start([-100.0; 3], [-100.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        while link.watch.snap().reports == 0 {
            let _ = link.handle().unwrap().realtime(b'?');
            assert!(t0.elapsed() < Duration::from_secs(30), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(move |s| o.lock().unwrap().push(s)));
        (link, b, out, io)
    }
    fn run(plan: &[(f64, f64)], m8: bool) -> Run {
        Run { plan: plan.to_vec(), code: "M3".into(), m8 }
    }
    fn sent(b: &Board) -> Vec<String> {
        b.lines().into_iter().filter(|l| l.starts_with('M') || l.starts_with('G') || l.starts_with('$')).collect()
    }

    #[test]
    fn all_steps_then_off() {
        let (_link, b, out, io) = setup();
        let live = Shared::default();
        assert!(sequence(&io, &run(&[(8000.0, 0.1), (12000.0, 0.1), (24000.0, 0.1)], true), &live, &|| false));
        // der Umrichter über M8: einmal an, zum Schluss M9 vor M5. Es fährt nichts
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(sent(&b), ["M3 S8000", "M8", "M3 S12000", "M3 S24000", "M9", "M5"]);
        assert_eq!(out.lock().unwrap().last().unwrap(), &Texts::new("en").t("wu.done"));
        assert_eq!(live.lock().unwrap().at.unwrap().0, 2);
    }

    /// Stopp und „Beenden“ mitten in einer Stufe: gleich M5, keine weitere Drehzahl, und es zählt nicht als warmgelaufen
    #[test]
    fn stop_and_cancel_switch_off_at_once() {
        for by_stop in [true, false] {
            let (link, b, out, io) = setup();
            let (live, cancel) = (Shared::default(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            let c = cancel.clone();
            let h = std::thread::spawn(move || sequence(&io, &run(&[(8000.0, 60.0), (12000.0, 60.0)], false), &live, &|| c.load(std::sync::atomic::Ordering::SeqCst)));
            let t0 = Instant::now();
            while sent(&b).is_empty() {
                assert!(t0.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
            let t1 = Instant::now();
            if by_stop {
                link.stop().unwrap();
            } else {
                cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            assert!(!h.join().unwrap());
            assert!(t1.elapsed() < Duration::from_secs(2), "{:?}", t1.elapsed());
            std::thread::sleep(Duration::from_millis(150));
            assert_eq!(sent(&b), ["M3 S8000", "M5"], "stop: {by_stop}");
            assert_eq!(out.lock().unwrap().last().unwrap(), &Texts::new("en").t("wu.stopped"));
        }
    }

    #[test]
    fn time_left() {
        let plan = [(1.0, 10.0), (2.0, 20.0), (3.0, 30.0)];
        assert_eq!(left(&plan, None), 60.0);
        assert!((left(&plan, Some((1, Instant::now()))) - 50.0).abs() < 0.5);
        assert!((left(&plan, Some((2, Instant::now() - Duration::from_secs(40)))) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in ["title", "btn", "desc", "sec.speed", "sec.remind", "from", "to", "steps", "min", "remind", "remindTip", "axis", "left", "total", "last", "hint", "start", "cancel", "go", "confirm", "onlyMill", "cold", "step", "log.step", "failed", "state", "lost", "done", "stopped"] {
                assert!(tx.has_key(&format!("wu.{k}")), "{l} wu.{k}");
            }
        }
    }
}
