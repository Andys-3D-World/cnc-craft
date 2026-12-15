//! FEHLER MELDEN (src-ui/bug.rs und bugh.rs): Titel, Bereich, wie schlimm, was passiert ist, Schritte, Erwartung; zum
//! Abwählen System, Maschine und Konsole; Vorschau mit genau dem Text, der mitgeht. Bereinigt wird mit demselben Modul wie
//! in der App (bugrep.rs: keine IPs, WLAN-Namen, Passwörter, Benutzernamen).
//!
//! Von hier wird nichts abgeschickt: „Auf GitHub öffnen“ öffnet nur den Browser mit der ausgefüllten Seite „Neues Issue“,
//! „Kopieren“ legt den Bericht in die Zwischenablage. Absenden tut der Nutzer selbst auf GitHub.
use crate::bugrep::{self, BugInfo, BugReport};
use crate::pagelook::{self, Tone};
use crate::texts::Texts;
use crate::theme::{self, DANGER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, vec2, RichText};

/// so lang darf die Adresse sein: Windows nimmt beim Öffnen nur gut 2000 Zeichen
const MAX_URL: usize = if cfg!(windows) { 2000 } else { bugrep::MAX_URL };

#[derive(Default)]
pub struct BugWin {
    r: BugReport,
    area: Option<usize>,
    sev: Option<usize>,
    sys: bool,
    mach: bool,
    con: bool,
    info: BugInfo,
    lines: Vec<String>,
    /// rot: Titel, „Was ist passiert?“
    bad: [bool; 2],
    status: String,
    focus: bool,
}

/// `tcp://…` oder eine IP → "net", sonst "usb"; nicht verbunden = ""
pub fn connection(connected: bool, target: &str) -> &'static str {
    if !connected {
        return "";
    }
    let host = target.split(':').next().unwrap_or("");
    let ip = host.split('.').count() == 4 && host.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if target.starts_with("tcp://") || ip {
        "net"
    } else {
        "usb"
    }
}

impl BugWin {
    pub fn new(info: BugInfo, log: &[String]) -> BugWin {
        let lines = bugrep::console_tail(log, 50);
        BugWin { con: !lines.is_empty(), lines, info, sys: true, mach: true, focus: true, ..Default::default() }
    }

    /// Felder → Bericht (make_report)
    pub fn report(&self) -> BugReport {
        let pick = |i: Option<usize>, l: &[&str]| i.and_then(|i| l.get(i)).map_or(String::new(), |s| s.to_string());
        BugReport {
            area: pick(self.area, &bugrep::AREAS),
            severity: pick(self.sev, &bugrep::SEVERITIES),
            info: self.sys.then(|| self.info.clone()),
            machine: self.mach && self.sys,
            console_lines: if self.con { self.lines.clone() } else { vec![] },
            ..self.r.clone()
        }
    }

    /// Adresse der GitHub-Seite; None = Titel oder Beschreibung fehlt (rot markiert)
    fn url(&mut self) -> Option<(String, bool)> {
        self.bad = [bugrep::is_blank(&self.r.title), bugrep::is_blank(&self.r.what)];
        if self.bad[0] || self.bad[1] {
            return None;
        }
        Some(bugrep::issue_url(&self.report(), MAX_URL))
    }
}

fn pick(ui: &mut egui::Ui, tx: &Texts, id: &str, key: &str, n: usize, v: &mut Option<usize>, w: f32) {
    let shown = v.map_or_else(|| tx.t("bug.choose"), |i| tx.t(&format!("{key}.{i}")));
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(w).truncate().height(360.0).show_ui(ui, |ui| {
        ui.selectable_value(v, None, tx.t("bug.choose"));
        for i in 0..n {
            ui.selectable_value(v, Some(i), tx.t(&format!("{key}.{i}")));
        }
    });
}

impl App {
    pub(crate) fn bug_open(&mut self) {
        let last = crate::boardinfo::last_seen(&crate::settings::Settings::load());
        let text = |k: &str| last.as_ref().and_then(|v| v[k].as_str()).unwrap_or("").to_string();
        let name = self.link.info.name.clone();
        let fw = self.link.firmware.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| text("firmware"));
        let info = BugInfo {
            version: crate::updater::version(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            mode: self.project.bed_mode(self.project.active).to_string(),
            board: if name.is_empty() { text("name") } else { name },
            firmware: fw,
            connection: connection(self.link.connected(), &self.link.target).into(),
        };
        self.rest.bug = Some(BugWin::new(info, &self.st.log));
    }

    pub(crate) fn bug_window(&mut self, ctx: &egui::Context) {
        let Some(w) = self.rest.bug.as_mut() else { return };
        let tx = &self.tx;
        let (mut close, mut copy, mut open) = (false, false, false);
        let small = theme::font(9.6, W::Regular);
        let height = (ctx.content_rect().height() - 170.0).max(200.0);
        pagelook::modal(ctx, "bug", 620.0, |ui| {
            ui.label(RichText::new(tx.t("bug.title")).font(theme::font(14.0, W::Bold)));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt("bug-scroll").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.0);
                let full = ui.available_width();
                let note = |ui: &mut egui::Ui, t: String| {
                    ui.add(egui::Label::new(RichText::new(t).font(small.clone()).color(MUTED)).wrap());
                };
                note(ui, tx.t("bug.intro"));
                let name = |ui: &mut egui::Ui, k: &str, bad: bool| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tx.t(k)).font(small.clone()).color(if bad { DANGER } else { TEXT }));
                };
                name(ui, "bug.f.title", w.bad[0]);
                let r = ui.add(egui::TextEdit::singleline(&mut w.r.title).char_limit(200).hint_text(tx.t("bug.ph.title")).desired_width(full));
                if r.changed() {
                    w.bad[0] = false;
                }
                if std::mem::take(&mut w.focus) {
                    r.request_focus();
                }
                let half = (full - 10.0) / 2.0;
                ui.horizontal(|ui| {
                    for (k, key, n) in [("bug.f.area", "bug.area", bugrep::AREAS.len()), ("bug.f.severity", "bug.sev", bugrep::SEVERITIES.len())] {
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            name(ui, k, false);
                            pick(ui, tx, k, key, n, if key == "bug.area" { &mut w.area } else { &mut w.sev }, half - 8.0);
                        });
                    }
                });
                name(ui, "bug.f.what", w.bad[1]);
                if ui.add(egui::TextEdit::multiline(&mut w.r.what).char_limit(20000).hint_text(tx.t("bug.ph.what")).desired_rows(3).desired_width(full)).changed() {
                    w.bad[1] = false;
                }
                name(ui, "bug.f.steps", false);
                ui.add(egui::TextEdit::multiline(&mut w.r.steps).char_limit(20000).hint_text(tx.t("bug.ph.steps")).desired_rows(3).desired_width(full));
                name(ui, "bug.f.expected", false);
                ui.add(egui::TextEdit::multiline(&mut w.r.expected).char_limit(20000).desired_rows(2).desired_width(full));
                ui.add_space(6.0);
                ui.label(RichText::new(tx.t("bug.attach")).font(theme::font(10.4, W::Semi)));
                let val = |t: String| RichText::new(t).font(theme::font(9.4, W::Regular)).color(MUTED);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut w.sys, tx.t("bug.sys"));
                    ui.label(val(format!("({} · {})", bugrep::clean_text(&w.info.version), bugrep::os_text(&w.info.os, &w.info.arch))));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(w.sys, egui::Checkbox::new(&mut w.mach, tx.t("bug.mach")));
                    let m = bugrep::machine_text(&w.info);
                    if !m.is_empty() {
                        ui.label(val(format!("({m})")));
                    }
                });
                ui.add_enabled(!w.lines.is_empty(), egui::Checkbox::new(&mut w.con, tx.tv("bug.console", &[("n", w.lines.len().to_string())])));
                egui::CollapsingHeader::new(RichText::new(tx.t("bug.preview")).font(small.clone())).id_salt("bug-prev").default_open(true).show(ui, |ui| {
                    let mut md = bugrep::report_markdown(&w.report());
                    ui.add(egui::TextEdit::multiline(&mut md).font(theme::mono(9.4)).desired_width(full - 20.0).interactive(false));
                });
                crate::emotext::label(ui, &format!("🔒 {}", tx.t("bug.privacy")), small.clone(), MUTED);
                note(ui, tx.t("bug.github"));
                if !w.status.is_empty() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(&w.status).font(theme::font(10.2, W::Semi))).wrap());
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                close = pagelook::button(ui, &tx.t("dlg.cancel"), false, false, true).clicked();
                copy = pagelook::button(ui, &format!("📋 {}", tx.t("bug.copy")), false, false, true).clicked();
                let rest = ui.available_width();
                open = pagelook::button_w(ui, &format!("🌐 {}", tx.t("bug.open")), Tone::Primary, true, rest).clicked();
            });
            close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
        if copy {
            ctx.copy_text(bugrep::report_markdown(&w.report()));
            w.status = tx.t("bug.copied");
        }
        if open {
            match w.url() {
                None => w.status = tx.t("bug.need"),
                Some((url, full)) => {
                    // passt nicht alles in die Adresse: kompletter Bericht liegt in der Zwischenablage
                    if !full {
                        ctx.copy_text(bugrep::report_markdown(&w.report()));
                        w.status = tx.t("bug.tooLong");
                    }
                    close |= full;
                    crate::a2::open_url(&url);
                    self.log(self.tx.t("bug.log"));
                }
            }
        }
        if close {
            self.rest.bug = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win() -> BugWin {
        let log: Vec<String> = ["Connected to 192.168.1.40:8080", "$54=geheim123", "[ESP401]P=53 T=S V=MeinNetz", "/Users/max/teil.svg geladen"].iter().map(|s| s.to_string()).collect();
        let info = BugInfo { version: "0.1.2".into(), os: "macos".into(), arch: "aarch64".into(), mode: "mill".into(), board: "MKS DLC32".into(), firmware: "Grbl 1.1h".into(), connection: "net".into() };
        let mut w = BugWin::new(info, &log);
        w.r.title = "Kaputt".into();
        w.r.what = "Datei /Users/max/a.svg über 10.0.0.5".into();
        w
    }

    #[test]
    fn nothing_private_leaves_the_program() {
        let mut w = win();
        let md = bugrep::report_markdown(&w.report());
        let (url, full) = w.url().unwrap();
        for s in ["192.168", "10.0.0.5", "geheim123", "MeinNetz", "max"] {
            assert!(!md.contains(s), "{s}: {md}");
            assert!(!url.contains(s), "{s}: {url}");
        }
        assert!(full || cfg!(windows));
        assert!(url.starts_with("https://github.com/Andys-3D-World/cnc-craft/issues/new?template="));
        assert!(md.contains("MKS DLC32") && md.contains("0.1.2"));
        // keine Zeichen, an denen ein Startbefehl hängen bleibt
        assert!(url.bytes().all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\''));
    }

    #[test]
    fn unticked_parts_stay_out_and_empty_fields_stop() {
        let mut w = win();
        (w.sys, w.con) = (false, false);
        let md = bugrep::report_markdown(&w.report());
        assert!(!md.contains("0.1.2") && !md.contains("MKS") && !md.contains("Console"), "{md}");
        w.r.what = "  ".into();
        assert!(w.url().is_none());
        assert_eq!(w.bad, [false, true]);
    }

    #[test]
    fn connection_kind() {
        assert_eq!(connection(false, "tcp://x:23"), "");
        assert_eq!(connection(true, "tcp://x:23"), "net");
        assert_eq!(connection(true, "10.0.0.7:23"), "net");
        assert_eq!(connection(true, "/dev/cu.usbserial"), "usb");
    }

    #[test]
    fn texts_exist() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for i in 0..bugrep::AREAS.len() {
                assert!(tx.has(&format!("bug.area.{i}")), "{l} {i}");
            }
            for i in 0..bugrep::SEVERITIES.len() {
                assert!(tx.has(&format!("bug.sev.{i}")), "{l} {i}");
            }
            for k in ["bug.intro", "bug.need", "bug.tooLong", "bug.copied", "bug.privacy", "bug.github", "bug.preview", "bug.attach", "bug.log", "lang.load", "lang.template", "support.milestone", "support.toastText", "support.never"] {
                assert!(tx.has(k), "{l} {k}");
            }
        }
    }
}
