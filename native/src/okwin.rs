//! „LÄUFT BEI MIR“: Fenster, in dem man sagt, mit welcher Maschine CNC Craft läuft und was damit klappt, und die Karte, die
//! nach einem fertigen Job einmal danach fragt. Rechnung und Texte für GitHub: core/src/okreport.rs.
//!
//! Von hier wird nichts abgeschickt und nichts gezählt: „Auf GitHub öffnen“ öffnet nur den Browser mit der ausgefüllten
//! Seite, absenden tut der Nutzer selbst (wie beim Fehlerbericht, bugwin.rs).
//!
//! Die Karte bleibt stehen, bis jemand antwortet oder der nächste Job losgeht: Nach einem Job steht man an der Maschine und
//! nicht am Bildschirm. Eine Antwort (auch „Nein danke“) gilt für immer, ohne Antwort kommt sie höchstens dreimal.
//! Sie sitzt dort, wo auch der Hinweis „Unterstützen“ sitzt (unten links, keine Maschinen-Knöpfe) und kommt nie mit ihm
//! zusammen; in der Ansicht für Touch-Bildschirme kommt sie nicht.
use crate::bugrep::{self, BugInfo};
use crate::okreport::{self, OkReport};
use crate::pagelook::{self, Tone};
use crate::rpanel::store_keys;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, DANGER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, vec2, RichText};
use std::time::{Duration, Instant};

/// Antwort auf die Nachfrage: Zahl = so oft gesehen, „off“ = nicht mehr fragen
const KEY_ASK: &str = "cnc_craft_works_ask";
const WAIT: Duration = Duration::from_millis(1500);
/// so lange muss die Karte zu sehen sein, damit sie als gesehen zählt (Auftragsliste: Job folgt auf Job)
const SEEN: Duration = Duration::from_secs(20);
/// so lang darf die Adresse sein: Windows nimmt beim Öffnen nur gut 2000 Zeichen
const MAX_URL: usize = if cfg!(windows) { 2000 } else { bugrep::MAX_URL };

pub struct OkWin {
    r: OkReport,
    /// rot: Maschine, nichts angekreuzt
    bad: [bool; 2],
    status: String,
    focus: bool,
}

/// Nachfrage nach einem fertigen Job
pub struct Ask {
    mode: String,
    at: Instant,
    counted: bool,
}

/// Antwort auf der Karte
#[derive(Clone, Copy, PartialEq, Debug)]
enum Answer {
    Good,
    Partly,
    No,
}

impl OkWin {
    pub fn new(r: OkReport) -> OkWin {
        OkWin { focus: r.missing()[0], r, bad: [false; 2], status: String::new() }
    }
}

/// eine Zeile „Name links, vier Stufen rechts“; true = geändert
fn row(ui: &mut egui::Ui, name: &str, states: &[String; 4], v: &mut u8, w: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.min.y, egui::Stroke::new(1.0, theme::BORDER_SUBTLE));
    let mut hit = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(0.0, 2.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        ui.push_id(name, |ui| {
            let items: Vec<(String, bool)> = states.iter().enumerate().map(|(i, t)| (t.clone(), *v as usize == i)).collect();
            hit = pagelook::segmented_pad(ui, &items, 9.0, 24.0);
        });
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(name).font(theme::font(11.0, W::Regular)).color(TEXT)).truncate());
        });
    });
    match hit {
        Some(i) if i != *v as usize => {
            *v = i as u8;
            true
        }
        _ => false,
    }
}

fn conn(ui: &mut egui::Ui, tx: &Texts, v: &mut String, w: f32) {
    let name = |c: &str| tx.t(match c {
        "usb" => "ok.conn.usb",
        "net" => "ok.conn.net",
        _ => "bug.choose",
    });
    crate::controls::combo("ok-conn").selected_text(name(v)).width(w).truncate().show_ui(ui, |ui| {
        for c in ["", "usb", "net"] {
            ui.selectable_value(v, c.to_string(), name(c));
        }
    });
}

impl App {
    /// Version, System, Board und Verbindung (Fehlerbericht und „läuft bei mir“)
    pub(crate) fn report_info(&self) -> BugInfo {
        let last = crate::boardinfo::last_seen(&Settings::load());
        let text = |k: &str| last.as_ref().and_then(|v| v[k].as_str()).unwrap_or("").to_string();
        let name = self.link.info.name.clone();
        let fw = self.link.firmware.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| text("firmware"));
        BugInfo {
            version: crate::updater::version(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            mode: self.project.bed_mode(self.project.active).to_string(),
            board: if name.is_empty() { text("name") } else { name },
            firmware: fw,
            connection: crate::bugwin::connection(self.link.connected(), &self.link.target).into(),
        }
    }

    /// Fenster öffnen; `job`: (Maschinen-Art, alles gut?) nach einem fertigen Job
    pub(crate) fn ok_open(&mut self, job: Option<(&str, bool)>) {
        let info = self.report_info();
        let mode = job.map_or(info.mode.as_str(), |j| j.0);
        // der Bericht ist auf Englisch, also auch „Eigene Maschine“ und Ähnliches
        let machine = crate::machprof::plain(&Texts::new("en"), crate::machprof::load(&Settings::load(), mode).as_ref());
        let mut r = OkReport::new(&info, &machine);
        if let Some((mode, good)) = job {
            r.after_job(mode, good);
        }
        self.rest.ok = Some(OkWin::new(r));
    }

    /// Karte nach einem fertigen Job
    pub(crate) fn ok_ask(&mut self, ctx: &egui::Context) {
        let running = self.link.job.is_some();
        if std::mem::take(&mut self.link.ok_job) && !running && self.rest.ok.is_none() && !self.rest.tip.open() && okreport::ask(Settings::load().get(KEY_ASK).as_deref()).is_some() {
            let mode = self.runner.job.as_ref().map_or_else(|| self.project.bed_mode(self.project.active).to_string(), |j| j.mode.clone());
            self.rest.ok_ask = Some(Ask { mode, at: Instant::now() + WAIT, counted: false });
        }
        // der nächste Job läuft: gefragt wird nach ihm wieder
        if running {
            self.rest.ok_ask = None;
        }
        if self.touch.on {
            return;
        }
        let Some(a) = self.rest.ok_ask.as_mut() else { return };
        let now = Instant::now();
        if now < a.at {
            ctx.request_repaint_after(a.at - now);
            return;
        }
        let mut count = false;
        if !a.counted {
            if now >= a.at + SEEN {
                (a.counted, count) = (true, true);
            } else {
                ctx.request_repaint_after(a.at + SEEN - now + Duration::from_millis(20));
            }
        }
        let mode = a.mode.clone();
        if count {
            if let Some(n) = okreport::ask(Settings::load().get(KEY_ASK).as_deref()) {
                store_keys(self, &[(KEY_ASK, n)]);
            }
        }
        let tx = &self.tx;
        let mut answer = None;
        egui::Area::new(egui::Id::unique("ok-ask")).order(egui::Order::Foreground).anchor(egui::Align2::LEFT_BOTTOM, crate::supporttip::corner(self.st.page)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(14).show(ui, |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new(tx.t("ok.ask.title")).font(theme::font(11.4, W::Bold)));
                ui.add(egui::Label::new(RichText::new(tx.t("ok.ask.text")).color(MUTED)).wrap());
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (k, first, a) in [("ok.ask.yes", true, Answer::Good), ("ok.ask.partly", false, Answer::Partly), ("ok.ask.no", false, Answer::No)] {
                        if pagelook::button(ui, &tx.t(k), first, false, true).clicked() {
                            answer = Some(a);
                        }
                    }
                });
            });
        });
        if let Some(a) = answer {
            self.rest.ok_ask = None;
            store_keys(self, &[(KEY_ASK, okreport::OFF.into())]);
            if a != Answer::No {
                self.ok_open(Some((&mode, a == Answer::Good)));
            }
        }
    }

    pub(crate) fn ok_window(&mut self, ctx: &egui::Context) {
        let Some(w) = self.rest.ok.as_mut() else { return };
        let tx = &self.tx;
        let (mut close, mut copy, mut open) = (false, false, false);
        let small = theme::font(9.6, W::Regular);
        let height = (ctx.content_rect().height() - 190.0).max(200.0);
        pagelook::modal(ctx, "ok", 620.0, |ui| {
            ui.label(RichText::new(tx.t("ok.title")).font(theme::font(14.0, W::Bold)));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt("ok-scroll").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                let full = ui.available_width();
                let note = |ui: &mut egui::Ui, t: String| {
                    ui.add(egui::Label::new(RichText::new(t).font(small.clone()).color(MUTED)).wrap());
                };
                let name = |ui: &mut egui::Ui, k: &str, bad: bool| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tx.t(k)).font(small.clone()).color(if bad { DANGER } else { TEXT }));
                };
                note(ui, tx.t("ok.intro"));
                name(ui, "ok.f.machine", w.bad[0]);
                let r = ui.add(theme::line(&mut w.r.machine).char_limit(okreport::MAX_LINE).hint_text(tx.t("ok.ph.machine")).desired_width(full));
                if r.changed() {
                    w.bad[0] = false;
                }
                if std::mem::take(&mut w.focus) {
                    r.request_focus();
                }
                let third = (full - 20.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (i, k) in ["ok.f.board", "ok.f.firmware", "ok.f.conn"].iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.set_width(third);
                            name(ui, k, false);
                            match i {
                                0 => drop(ui.add(theme::line(&mut w.r.board).char_limit(okreport::MAX_LINE).desired_width(third))),
                                1 => drop(ui.add(theme::line(&mut w.r.firmware).char_limit(okreport::MAX_LINE).desired_width(third))),
                                _ => conn(ui, tx, &mut w.r.connection, third),
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new(tx.t("ok.what")).font(theme::font(10.4, W::Semi)).color(if w.bad[1] { DANGER } else { TEXT }));
                note(ui, tx.t("ok.whatHint"));
                ui.add_space(4.0);
                let states = std::array::from_fn(|i| tx.t(&format!("ok.st.{i}")));
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, v) in w.r.parts.iter_mut().enumerate() {
                        if row(ui, &tx.t(&format!("ok.part.{i}")), &states, v, full) {
                            w.bad[1] = false;
                        }
                    }
                });
                name(ui, "ok.f.note", false);
                ui.add(egui::TextEdit::multiline(&mut w.r.note).char_limit(okreport::MAX_NOTE).hint_text(tx.t("ok.ph.note")).desired_rows(3).desired_width(full));
                egui::CollapsingHeader::new(RichText::new(tx.t("bug.preview")).font(small.clone())).id_salt("ok-prev").default_open(true).show(ui, |ui| {
                    let mut t = w.r.text();
                    ui.add(egui::TextEdit::multiline(&mut t).font(theme::mono(9.4)).desired_width(full - 20.0).interactive(false));
                });
                note(ui, tx.t("ok.public"));
                note(ui, tx.t("bug.github"));
            });
            // unter dem Rollbereich: auf einem kleinen Bildschirm sähe man es sonst nicht
            if !w.status.is_empty() {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(&w.status).font(theme::font(10.2, W::Semi)).color(if w.bad.contains(&true) { DANGER } else { TEXT })).wrap());
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                close = pagelook::button_w(ui, &tx.t("dlg.cancel"), Tone::Plain, true, 90.0).clicked();
                copy = pagelook::button_w(ui, &format!("📋 {}", tx.t("bug.copy")), Tone::Plain, true, 90.0).clicked();
                let rest = ui.available_width();
                open = pagelook::button_w(ui, &format!("🌐 {}", tx.t("bug.open")), Tone::Primary, true, rest).clicked();
            });
            close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if copy {
            ctx.copy_text(w.r.text());
            w.status = tx.t("bug.copied");
        }
        let mut go = None;
        if open {
            w.bad = w.r.missing();
            if w.bad.contains(&true) {
                w.status = tx.t("ok.need");
            } else {
                let (url, full) = w.r.url(MAX_URL);
                if !full {
                    ctx.copy_text(w.r.text());
                    w.status = tx.t("ok.tooLong");
                }
                close |= full;
                go = Some(url);
            }
        }
        if close {
            self.rest.ok = None;
        }
        if let Some(url) = go {
            store_keys(self, &[(KEY_ASK, okreport::OFF.into())]);
            crate::a2::open_url(&url);
            self.log(self.tx.t("ok.log"));
        }
    }
}

impl App {
    /// `CNC_NATIVE_SHOW=win.ok` / `win.okbad` / `win.okask`: Fenster oder Karte ohne Maschine zeigen (nur zum Ansehen),
    /// `win.okasksim`: die Karte auf der Simulations-Seite
    pub(crate) fn ok_look(&mut self, what: &str) {
        if what.starts_with("okask") {
            if what == "okasksim" {
                self.simulate_gcode();
                self.st.page = crate::shell::Page::Sim;
            }
            self.rest.ok_ask = Some(Ask { mode: "mill".into(), at: Instant::now(), counted: true });
            return;
        }
        self.ok_open(Some(("mill", true)));
        if let Some(w) = self.rest.ok.as_mut().filter(|_| what == "okbad") {
            (w.r.machine, w.r.parts, w.bad) = (String::new(), [0; okreport::N], [true, true]);
            w.status = self.tx.t("ok.need");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::tests::{app, T};
    use egui::{Event, PointerButton, Pos2, Rect};

    /// one picture of the card and the window; returns every text with its place
    fn frame(t: &mut T, events: Vec<Event>) -> Vec<(String, Rect)> {
        let (app, ctx) = (&mut t.app, t.ctx.clone());
        let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))), ..Default::default() };
        let out = t.ctx.run_ui(input, |_| {
            app.machine_tick(&ctx);
            app.support_tip(&ctx);
            app.ok_ask(&ctx);
            app.ok_window(&ctx);
        });
        fn walk(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                egui::Shape::Text(x) => out.push((x.galley.text().to_string(), x.visual_bounding_rect())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut texts = vec![];
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        texts
    }
    fn click(t: &mut T, text: &str) {
        frame(t, vec![]);
        let at = frame(t, vec![]).iter().find(|x| x.0 == text).unwrap_or_else(|| panic!("no {text}")).1.center();
        let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(t, vec![Event::PointerMoved(at)]);
        frame(t, vec![b(true)]);
        frame(t, vec![b(false)]);
        frame(t, vec![]);
    }
    fn saved() -> Option<String> {
        Settings::load().get(KEY_ASK).filter(|s| !s.is_empty())
    }
    /// the card is there and its waiting time is over
    fn due(t: &mut T, seen: bool) -> bool {
        let Some(a) = t.app.rest.ok_ask.as_mut() else { return false };
        a.at = Instant::now() - if seen { SEEN } else { Duration::ZERO };
        true
    }

    /// The whole way with a simulated board: a good job, the card, the window, and never again
    #[test]
    fn card_comes_after_a_good_job_and_an_answer_ends_it() {
        let mut t = app();
        let _board = t.connect("/dev/cu.ok");
        t.job("G21 G90\nG1 X2 F600\nG1 X0\n");
        t.until("done", |a| a.link.finished == 1);
        let title = t.app.tx.t("ok.ask.title");
        frame(&mut t, vec![]);
        assert!(!frame(&mut t, vec![]).iter().any(|x| x.0 == title), "the card waits a moment");
        assert!(due(&mut t, false));
        frame(&mut t, vec![]);
        assert!(frame(&mut t, vec![]).iter().any(|x| x.0 == title));
        assert_eq!(saved(), None, "not seen long enough to count");
        let yes = t.app.tx.t("ok.ask.yes");
        click(&mut t, &yes);
        assert!(t.app.rest.ok_ask.is_none());
        let w = t.app.rest.ok.as_ref().expect("the window is open");
        assert_eq!((w.r.parts[0], w.r.parts[3], w.r.connection.as_str()), (1, 1, "usb"));
        assert!(w.r.firmware.to_lowercase().contains("grbl"), "{:?}", w.r);
        assert_eq!(saved().as_deref(), Some(okreport::OFF));
        t.app.rest.ok = None;
        t.job("G21 G90\nG1 X2 F600\nG1 X0\n");
        t.until("done again", |a| a.link.finished == 2);
        frame(&mut t, vec![]);
        assert!(t.app.rest.ok_ask.is_none(), "answered once, never asked again");
        t.app.close_all_blocking();
    }

    #[test]
    fn no_question_after_a_stopped_or_faulty_job_or_a_dry_run() {
        let mut t = app();
        let _board = t.connect("/dev/cu.ok2");
        let tell = |t: &mut T, dry: bool, json: &str| {
            t.app.link.dry = dry;
            t.app.link.tell("machine-job-done", json);
            frame(t, vec![]);
            frame(t, vec![]);
            t.app.rest.ok_ask.take().is_some()
        };
        assert!(!tell(&mut t, false, r#"{"acked":3,"total":10,"errors":0,"aborted":true,"reason":"stopped"}"#));
        assert!(!tell(&mut t, false, r#"{"acked":10,"total":10,"errors":2,"aborted":false}"#));
        assert!(!tell(&mut t, true, r#"{"acked":10,"total":10,"errors":0,"aborted":false}"#));
        assert!(tell(&mut t, false, r#"{"acked":10,"total":10,"errors":0,"aborted":false}"#));
        // big buttons are where the card would be
        t.app.touch.on = true;
        assert!(tell(&mut t, false, r#"{"acked":10,"total":10,"errors":0,"aborted":false}"#));
        t.app.close_all_blocking();
    }

    /// Nobody at the screen: the card stays, counts once per job, goes when the next job starts and comes three times at most
    #[test]
    fn unanswered_card_comes_three_times() {
        let mut t = app();
        let _board = t.connect("/dev/cu.ok3");
        let title = t.app.tx.t("ok.ask.title");
        for n in 1..=4u64 {
            // the state of a running job is set by hand: a real one could be over before the next picture on a slow computer
            t.app.link.job = Some(Default::default());
            frame(&mut t, vec![]);
            assert!(t.app.rest.ok_ask.is_none(), "gone while the next job runs");
            t.app.link.tell("machine-job-done", r#"{"acked":10,"total":10,"errors":0,"aborted":false}"#);
            frame(&mut t, vec![]);
            assert_eq!((t.app.link.job.is_none(), t.app.link.finished), (true, n));
            assert_eq!(due(&mut t, true), n <= 3, "{n}");
            for _ in 0..3 {
                frame(&mut t, vec![]);
            }
            assert_eq!(saved(), Some(n.min(3).to_string()));
            assert_eq!(frame(&mut t, vec![]).iter().any(|x| x.0 == title), n <= 3, "it stays until somebody answers");
        }
        t.app.close_all_blocking();
    }

    #[test]
    fn window_needs_machine_and_mark_before_it_opens_the_page() {
        let mut t = app();
        t.app.ok_open(None);
        t.app.rest.ok.as_mut().unwrap().r.machine.clear();
        let (open, need) = (format!("🌐 {}", t.app.tx.t("bug.open")), t.app.tx.t("ok.need"));
        let texts = frame(&mut t, vec![]);
        for i in 0..okreport::N {
            let name = t.app.tx.t(&format!("ok.part.{i}"));
            assert!(texts.iter().chain(&frame(&mut t, vec![])).any(|x| x.0 == name), "{name}");
        }
        // the button text is drawn in pieces because of the picture: click right of the last button
        let label = t.app.tx.t("bug.open");
        let hit = frame(&mut t, vec![]).iter().find(|x| x.0.contains(&label)).map(|x| x.0.clone()).unwrap_or(open);
        click(&mut t, &hit);
        let w = t.app.rest.ok.as_ref().expect("stays open");
        assert_eq!((w.bad, w.status.as_str()), ([true, true], need.as_str()));
        assert_eq!(saved(), None);
    }

    #[test]
    fn texts_exist() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for i in 0..okreport::N {
                assert!(tx.has(&format!("ok.part.{i}")), "{l} {i}");
            }
            for i in 0..okreport::STATES.len() {
                assert!(tx.has(&format!("ok.st.{i}")), "{l} {i}");
            }
            for k in ["title", "aboutTitle", "aboutText", "list", "intro", "f.machine", "ph.machine", "f.board", "f.firmware", "f.conn", "conn.usb", "conn.net", "what", "whatHint", "f.note", "ph.note", "public", "need", "tooLong", "log", "ask.title", "ask.text", "ask.yes", "ask.partly", "ask.no"] {
                assert!(tx.has(&format!("ok.{k}")), "{l} {k}");
            }
        }
    }
}
