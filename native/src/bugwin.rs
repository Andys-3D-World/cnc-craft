//! FEHLER MELDEN (src-ui/bug.rs und bugh.rs): Titel, Bereich, wie schlimm, was passiert ist, Schritte, Erwartung; zum
//! Abwählen System, Maschine und Konsole; Vorschau mit genau dem Text, der mitgeht. Bereinigt wird mit demselben Modul wie
//! in der App (bugrep.rs: keine IPs, WLAN-Namen, Passwörter, Benutzernamen).
//!
//! Von hier wird nichts abgeschickt: „Auf GitHub öffnen“ öffnet nur den Browser mit der ausgefüllten Seite „Neues Issue“,
//! „Kopieren“ legt den Bericht in die Zwischenablage. Absenden tut der Nutzer selbst auf GitHub.
//!
//! Haken „Projekt beilegen“: Zeichnung und geladener G-Code kommen als Zip in den Download-Ordner, der Ordner geht mit der
//! Datei markiert auf, und das Feld „Files“ auf GitHub sagt, dass man sie hineinziehen soll. Hochladen kann ein Link nicht
//! (GitHub nimmt Anhänge nur im Browser an) – auch hier schickt das Programm selbst nichts ab.
use std::path::{Path, PathBuf};
use crate::bugrep::{self, BugInfo, BugReport};
use crate::pagelook::{self, Tone};
use crate::texts::Texts;
use crate::theme::{self, DANGER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, vec2, RichText};

/// so lang darf die Adresse sein: Windows nimmt beim Öffnen nur gut 2000 Zeichen
const MAX_URL: usize = if cfg!(windows) { 2000 } else { bugrep::MAX_URL };

/// Name der Zip im Download-Ordner (wird jedes Mal überschrieben)
pub const ZIP_NAME: &str = "cnc-craft-bug-report.zip";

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
    /// Projekt und G-Code als Zip beilegen
    zip: bool,
}

/// Zip (Deflate) aus (Name, Inhalt); nur ASCII-Namen, kleine Dateien (< 4 GB, kein Zip64)
pub fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    use flate2::{write::DeflateEncoder, Compression, Crc};
    use std::io::Write;
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for (name, data) in files {
        let mut crc = Crc::new();
        crc.update(data);
        let mut e = DeflateEncoder::new(Vec::new(), Compression::best());
        let _ = e.write_all(data);
        let packed = e.finish().unwrap_or_default();
        let at = out.len() as u32;
        // feste Zeit 1.1.2026 0:00 (DOS-Format), damit gleiche Inhalte gleiche Bytes geben
        let (time, date) = (0u16, ((2026 - 1980) << 9 | 1 << 5 | 1) as u16);
        let head = |v: &mut Vec<u8>, central: bool| {
            le32(v, if central { 0x02014b50 } else { 0x04034b50 });
            if central {
                le16(v, 20);
            }
            for x in [20u16, 0, 8, time, date] {
                le16(v, x);
            }
            for x in [crc.sum(), packed.len() as u32, data.len() as u32] {
                le32(v, x);
            }
            le16(v, name.len() as u16);
            le16(v, 0);
        };
        head(&mut out, false);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        head(&mut dir, true);
        for x in [0u16, 0, 0] {
            le16(&mut dir, x);
        }
        le32(&mut dir, 0);
        le32(&mut dir, at);
        dir.extend_from_slice(name.as_bytes());
    }
    let at = out.len() as u32;
    let n = files.len() as u16;
    out.extend_from_slice(&dir);
    le32(&mut out, 0x06054b50);
    for x in [0u16, 0, n, n] {
        le16(&mut out, x);
    }
    le32(&mut out, dir.len() as u32);
    le32(&mut out, at);
    le16(&mut out, 0);
    out
}

/// Download-Ordner (sonst Benutzerordner, sonst Temp)
pub(crate) fn downloads() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|h| h.is_absolute());
    match home {
        Some(h) if h.join("Downloads").is_dir() => h.join("Downloads"),
        Some(h) if h.is_dir() => h,
        _ => std::env::temp_dir(),
    }
}

/// Ordner öffnen und die Datei darin markieren
fn reveal(p: &Path) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(target_os = "windows")]
    let r = {
        // die Anführungszeichen gehören nur um den Pfad: um alles herum versteht sie der Explorer bei Leerzeichen nicht
        use std::os::windows::process::CommandExt;
        let mut a = std::ffi::OsString::from("/select,\"");
        a.push(p);
        a.push("\"");
        std::process::Command::new("explorer").raw_arg(a).spawn()
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(p)).spawn();
    let _ = r;
}

/// Text für ein Feld der GitHub-Adresse (alles außer A–Z a–z 0–9 - _ . ~ als %XX)
fn url_text(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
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
        BugWin { con: !lines.is_empty(), lines, info, sys: true, mach: true, focus: true, zip: true, ..Default::default() }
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
    /// `room`: so viel Platz bleibt frei (für das Feld „Files“ mit dem Zip-Hinweis)
    fn url(&mut self, room: usize) -> Option<(String, bool)> {
        self.bad = [bugrep::is_blank(&self.r.title), bugrep::is_blank(&self.r.what)];
        if self.bad[0] || self.bad[1] {
            return None;
        }
        Some(bugrep::issue_url(&self.report(), MAX_URL - room))
    }
}

fn pick(ui: &mut egui::Ui, tx: &Texts, id: &str, key: &str, n: usize, v: &mut Option<usize>, w: f32) {
    let shown = v.map_or_else(|| tx.t("bug.choose"), |i| tx.t(&format!("{key}.{i}")));
    crate::controls::combo(id).selected_text(shown).width(w).truncate().height(360.0).show_ui(ui, |ui| {
        ui.selectable_value(v, None, tx.t("bug.choose"));
        for i in 0..n {
            ui.selectable_value(v, Some(i), tx.t(&format!("{key}.{i}")));
        }
    });
}

impl App {
    /// Zip mit Projekt (und geladenem G-Code) in den Download-Ordner; gibt den Pfad zurück
    fn bug_zip(&self) -> Result<PathBuf, String> {
        let proj = self.project_text();
        let gcode = self.runner.job.as_ref().map(|j| j.lines.join("\n") + "\n");
        let mut files: Vec<(&str, &[u8])> = vec![("project.cncc", proj.as_bytes())];
        if let Some(g) = &gcode {
            files.push(("program.nc", g.as_bytes()));
        }
        let p = downloads().join(ZIP_NAME);
        crate::projsafe::write_atomic(&p, &make_zip(&files))?;
        Ok(p)
    }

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
                let r = ui.add(crate::theme::line(&mut w.r.title).char_limit(200).hint_text(tx.t("bug.ph.title")).desired_width(full));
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
                    crate::controls::check(ui, &mut w.sys, tx.t("bug.sys"));
                    ui.label(val(format!("({} · {})", bugrep::clean_text(&w.info.version), bugrep::os_text(&w.info.os, &w.info.arch))));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled(w.sys, crate::controls::Check::new(&mut w.mach, tx.t("bug.mach")));
                    let m = bugrep::machine_text(&w.info);
                    if !m.is_empty() {
                        ui.label(val(format!("({m})")));
                    }
                });
                ui.add_enabled(!w.lines.is_empty(), crate::controls::Check::new(&mut w.con, tx.tv("bug.console", &[("n", w.lines.len().to_string())])));
                crate::controls::check(ui, &mut w.zip, tx.t("bug.zip"));
                if w.zip {
                    note(ui, tx.tv("bug.zipNote", &[("name", ZIP_NAME.to_string())]));
                }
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
        let mut go = None;
        if open {
            // Hinweis im Feld „Files“: höchstens gut 200 Zeichen, %-kodiert bis zu 9 je Zeichen
            match w.url(if w.zip { 900 } else { 0 }) {
                None => w.status = tx.t("bug.need"),
                Some((url, full)) => {
                    // passt nicht alles in die Adresse: kompletter Bericht liegt in der Zwischenablage
                    if !full {
                        ctx.copy_text(bugrep::report_markdown(&w.report()));
                        w.status = tx.t("bug.tooLong");
                    }
                    close |= full;
                    go = Some((url, w.zip));
                }
            }
        }
        if let Some((mut url, zip)) = go {
            if zip {
                match self.bug_zip() {
                    Ok(p) => {
                        url += "&files=";
                        url += &url_text(&self.tx.tv("bug.zipField", &[("name", ZIP_NAME.to_string())]));
                        reveal(&p);
                        self.log(self.tx.tv("bug.zipDone", &[("name", ZIP_NAME.to_string())]));
                    }
                    Err(e) => {
                        let t = self.tx.tv("bug.zipFail", &[("err", e)]);
                        self.log(t.clone());
                        if let Some(w) = self.rest.bug.as_mut() {
                            w.status = t;
                        }
                        close = false;
                    }
                }
            }
            crate::a2::open_url(&url);
            self.log(self.tx.t("bug.log"));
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
        let (url, full) = w.url(0).unwrap();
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
        assert!(w.url(0).is_none());
        assert_eq!(w.bad, [false, true]);
    }

    /// Zip von Hand zurücklesen: Kopf, Prüfsumme, Inhalt, Verzeichnis
    #[test]
    fn zip_reads_back() {
        use std::io::Read;
        let big = "G1 X1 Y2\n".repeat(5000);
        let files: [(&str, &[u8]); 2] = [("project.cncc", b"{\"format\":\"cnc-craft-project\"}"), ("program.nc", big.as_bytes())];
        let z = make_zip(&files);
        assert!(z.len() < big.len() / 10, "packt nicht: {}", z.len());
        assert_eq!(z, make_zip(&files), "gleiche Bytes bei gleichem Inhalt");
        let u16_at = |i: usize| u16::from_le_bytes([z[i], z[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes([z[i], z[i + 1], z[i + 2], z[i + 3]]) as usize;
        let end = z.len() - 22;
        assert_eq!(u32_at(end), 0x06054b50);
        assert_eq!(u16_at(end + 10), 2);
        let mut c = u32_at(end + 16);
        for (name, data) in files {
            assert_eq!(u32_at(c), 0x02014b50);
            let at = u32_at(c + 42);
            assert_eq!(&z[c + 46..c + 46 + u16_at(c + 28)], name.as_bytes());
            assert_eq!(u32_at(at), 0x04034b50);
            assert_eq!(u16_at(at + 8), 8);
            let start = at + 30 + u16_at(at + 26) + u16_at(at + 28);
            let mut got = vec![];
            flate2::read::DeflateDecoder::new(&z[start..start + u32_at(at + 18)]).read_to_end(&mut got).unwrap();
            assert_eq!(got, data);
            let mut crc = flate2::Crc::new();
            crc.update(data);
            assert_eq!(u32_at(at + 14), crc.sum() as usize);
            assert_eq!(u32_at(at + 22), data.len());
            c += 46 + name.len();
        }
    }

    #[test]
    fn field_text_is_safe_in_the_address() {
        let t = url_text("Bitte „cnc-craft-bug-report.zip“ hier & rein? #1");
        assert!(t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~%".contains(&b)), "{t}");
        assert!(t.starts_with("Bitte%20%E2%80%9Ecnc-craft-bug-report.zip"));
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
            for k in ["bug.zip", "bug.zipNote", "bug.zipField", "bug.zipDone", "bug.zipFail", "bug.intro", "bug.need", "bug.tooLong", "bug.copied", "bug.privacy", "bug.github", "bug.preview", "bug.attach", "bug.log", "lang.load", "lang.template", "support.milestone", "support.toastText", "support.never"] {
                assert!(tx.has(k), "{l} {k}");
            }
        }
    }
}
