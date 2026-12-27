//! FENSTER „INFO UND UPDATES“ (Knopf ⓘ, vorher about.rs/abouth.rs) und der Knopf „⬆ v…“ oben: zeigt, was updater.rs
//! gefunden hat. Geladen und installiert wird nur auf Klick, nie während eines Jobs; Texte aus dem Netz (Name und Text
//! des Releases) werden nur als reiner Text gezeigt.
use crate::a2::open_url;
use crate::pagelook::{self as look, Note, Tone};
use crate::theme::{self, Btn, Slot, ACCENT, MUTED, TEXT, W};
use crate::updater;
use crate::App;
use eframe::egui::{self, vec2, RichText};

const RELEASES: &str = "https://github.com/Andys-3D-World/cnc-craft/releases";

/// Lizenztexte (tools/licenses/generate.py): Knopf-Text und Datei in public/licenses
const LICENSES: [(&str, &str); 3] = [("about.licGpl", "LICENSE.txt"), ("about.licNotices", "THIRD_PARTY_NOTICES.md"), ("about.licLibs", "THIRD_PARTY_LICENSES.txt")];

#[derive(Default)]
pub struct AboutUi {
    /// gezeigter Lizenztext: Datei und Zeilen (nur die sichtbaren werden gezeichnet – die Liste hat über 10.000)
    lic: Option<(&'static str, Vec<String>)>,
    opened: bool,
}

fn license(file: &str) -> Option<Vec<String>> {
    let p = crate::fontlib::root()?.parent()?.join("licenses").join(file);
    std::fs::read_to_string(p).ok().map(|t| t.lines().map(String::from).collect())
}

/// nur Seiten des eigenen Repositorys öffnen (die Adresse kommt aus der Antwort von GitHub)
fn safe_page(u: &str) -> &str {
    if u.starts_with("https://github.com/Andys-3D-World/cnc-craft/releases/") && !u.contains("..") {
        u
    } else {
        RELEASES
    }
}

fn pill_w(tag: &str) -> f32 {
    34.0 + tag.chars().count() as f32 * 6.4
}

impl App {
    /// Läuft irgendetwas, das ein Neustart stören würde? (Job, auch pausiert; Messen; Werkzeugwechsel; Plotter)
    pub(crate) fn upd_blocked(&self) -> bool {
        self.link.has_job() || self.probe.busy() || self.tc.busy() || self.plot.sending() || self.slots.any_working()
    }

    /// Jedes Bild: Antworten abholen, nach dem Installieren auf normalem Weg beenden
    pub(crate) fn upd_poll(&mut self, ctx: &egui::Context) {
        let busy = self.upd_blocked();
        let s = self.upd.poll(ctx, &self.tx, busy);
        for l in s.log {
            self.log(l);
        }
        if s.close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Knopf „⬆ v0.6.0“ in der Kopfleiste; Breite 0 = nichts zu zeigen
    /// Platz, den der Knopf „neue Version“ in der Kopfleiste braucht (0 = keiner da)
    pub(crate) fn upd_pill_w(&self) -> f32 {
        self.upd.pill().map_or(0.0, |t| pill_w(t) + 8.0)
    }

    pub(crate) fn upd_pill(&mut self, ui: &mut egui::Ui, right: f32, y: f32) {
        let Some(tag) = self.upd.pill().map(String::from) else { return };
        let w = pill_w(&tag);
        let r = egui::Rect::from_min_size(egui::pos2(right - w, y), vec2(w, 26.0));
        let tip = self.tx.tv("upd.pillTip", &[("v", tag.clone())]);
        if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::At(r), None, &format!("⬆ {tag}"), true).on_hover_text(tip).clicked() {
            self.a2.about = true;
        }
    }

    pub(crate) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.a2.about {
            self.about.opened = false;
            return;
        }
        let st = crate::settings::Settings::load();
        let mut prefs = updater::prefs(&st);
        let was = prefs;
        // beim Öffnen gleich nachsehen, wenn noch nichts bekannt ist (wie die App)
        if !self.about.opened {
            self.about.opened = true;
            if self.upd.found.is_none() && !cfg!(test) {
                self.upd.start_check(ctx, prefs.betas, false);
            }
        }
        let (mut bug, mut works) = (false, false);
        let (mut open, mut gpu, mut check, mut install, mut skip) = (true, false, false, false, None);
        let blocked = self.upd_blocked();
        let can = updater::target().is_some();
        let box_id = updater::flatpak();
        let tx = &self.tx;
        let icons = &mut self.icons;
        let upd = &mut self.upd;
        let about = &mut self.about;
        let h = |ui: &mut egui::Ui, s: String| ui.label(RichText::new(s).font(theme::font(14.0, W::Bold)).color(TEXT));
        let small = |ui: &mut egui::Ui, s: String| ui.add(egui::Label::new(RichText::new(s).font(theme::font(10.2, W::Regular)).color(MUTED)).wrap());
        let max_h = (crate::theme::room(ctx).height() - 90.0).max(240.0);
        crate::theme::window(tx.t("upd.aboutTip")).id(egui::Id::unique("about-win")).open(&mut open).collapsible(false).resizable(false).default_width(540.0).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
            ui.set_width(540.0);
            egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                // Kopf: Name und Version, darunter System und Lizenz
                h(ui, format!("CNC Craft – {}", tx.tv("upd.version", &[("v", updater::version())])));
                small(ui, format!("{} {} · {} · {}", std::env::consts::OS, std::env::consts::ARCH, tx.t("about.license"), tx.t("about.noWarranty")));
                ui.add_space(12.0);

                let idle = !upd.busy() && upd.at_exit.is_none();
                look::section(ui, icons, "refresh", &tx.t("upd.title"), |ui| {
                    look::set_row(ui, &tx.t("upd.auto"), "", 40.0, |ui| look::toggle(ui, &mut prefs.auto));
                    look::set_row(ui, &tx.t("upd.betas"), "", 40.0, |ui| look::toggle(ui, &mut prefs.betas));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        check = look::button_w(ui, &tx.t("upd.check"), Tone::Primary, idle, 0.0).clicked();
                        if look::button_w(ui, &tx.t("upd.page"), Tone::Plain, true, 0.0).clicked() {
                            open_url(RELEASES);
                        }
                    });
                    let line = if upd.busy() && !upd.installing() { tx.t("upd.checking") } else { upd.status.clone() };
                    if !line.is_empty() {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(line).font(theme::font(10.4, W::Regular)).color(TEXT)).wrap());
                    }
                    let found = upd.found.clone().filter(|f| f.newer);
                    if let Some((f, l)) = found.as_ref().and_then(|f| f.latest.as_ref().map(|l| (f, l))) {
                        ui.add_space(6.0);
                        egui::Frame::NONE.fill(ACCENT.gamma_multiply(0.08)).stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.6))).corner_radius(8).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(if l.name.is_empty() { &l.tag } else { &l.name }).font(theme::font(12.0, W::Bold)).color(TEXT));
                            small(ui, format!("{}{}", l.date, if l.beta { " · Beta" } else { "" }));
                            egui::ScrollArea::vertical().id_salt("upd-notes").max_height(150.0).show(ui, |ui| {
                                small(ui, l.body.clone());
                            });
                            ui.add_space(8.0);
                            let direct = can && f.manifest.is_some();
                            if let Some(id) = &box_id {
                                small(ui, tx.tv("upd.flatpak", &[("c", format!("flatpak update {id}"))]));
                                ui.add_space(4.0);
                            }
                            ui.horizontal_wrapped(|ui| {
                                if box_id.is_some() {
                                    return;
                                }
                                if direct {
                                    install = look::button_w(ui, &tx.t("upd.install"), Tone::Primary, idle, 0.0).clicked();
                                }
                                match f.asset.as_ref().filter(|a| updater::own_url(&a.url)) {
                                    Some(a) => {
                                        let t = format!("{} ({})", tx.t("upd.download"), updater::mb(a.size));
                                        let kind = if direct { Tone::Plain } else { Tone::Primary };
                                        if look::button_w(ui, &t, kind, true, 0.0).on_hover_text(&a.name).clicked() {
                                            open_url(&a.url);
                                            upd.note = tx.t("upd.after.dl");
                                        }
                                    }
                                    None => {
                                        small(ui, tx.t("upd.noAsset"));
                                        if look::button_w(ui, &tx.t("upd.page"), Tone::Plain, true, 0.0).clicked() {
                                            open_url(safe_page(&l.page));
                                        }
                                    }
                                }
                            });
                            if ui.link(tx.t("upd.skip")).clicked() {
                                skip = Some(l.tag.clone());
                            }
                        });
                    }
                    if !upd.note.is_empty() {
                        ui.add_space(6.0);
                        look::bar_note(ui, Note::Info, &upd.note);
                    }
                    // Datenschutz: unter den Schaltern, auf die sich der Text bezieht
                    ui.add_space(8.0);
                    small(ui, tx.t("about.privacy"));
                    ui.add_space(4.0);
                });

                look::section(ui, icons, "file", &tx.t("store.title"), |ui| {
                    small(ui, tx.t("store.info"));
                    if let Some(d) = crate::settings::app_dir() {
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(RichText::new(d.display().to_string()).monospace().size(9.5).color(TEXT)).wrap());
                    }
                    ui.add_space(4.0);
                });
                look::section(ui, icons, "check", &tx.t("ok.aboutTitle"), |ui| {
                    small(ui, tx.t("ok.aboutText"));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        works = look::button_w(ui, &tx.t("ok.title"), Tone::Plain, true, 0.0).clicked();
                        if look::button_w(ui, &tx.t("ok.list"), Tone::Plain, true, 0.0).clicked() {
                            open_url(&crate::okreport::list_url(&tx.lang));
                        }
                    });
                    ui.add_space(4.0);
                });
                look::section(ui, icons, "bug", &tx.t("bug.aboutTitle"), |ui| {
                    small(ui, tx.t("bug.aboutText"));
                    ui.add_space(6.0);
                    bug = look::button_w(ui, &tx.t("bug.title"), Tone::Plain, true, 0.0).clicked();
                    ui.add_space(4.0);
                });
                look::section(ui, icons, "heart", &tx.t("about.support"), |ui| {
                    small(ui, tx.t("about.supportText"));
                    ui.add_space(6.0);
                    if look::button_w(ui, &tx.t("about.supportBtn"), Tone::Primary, true, 0.0).clicked() {
                        open_url(crate::a2::KOFI_URL);
                    }
                    ui.add_space(4.0);
                });
                look::section(ui, icons, "books", &tx.t("about.licTitle"), |ui| {
                    small(ui, tx.t("about.licText"));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (key, file) in LICENSES {
                            let on = about.lic.as_ref().is_some_and(|l| l.0 == file);
                            if look::chip(ui, &tx.t(key), ACCENT, on, false).clicked() {
                                about.lic = if on { None } else { Some((file, license(file).unwrap_or_else(|| vec![tx.t("about.licError")]))) };
                            }
                        }
                    });
                    if let Some((file, lines)) = &about.lic {
                        ui.add_space(6.0);
                        let rh = 13.0;
                        egui::ScrollArea::both().id_salt(*file).max_height(220.0).auto_shrink([false, true]).show_rows(ui, rh, lines.len(), |ui, rows| {
                            for l in &lines[rows] {
                                ui.add(egui::Label::new(RichText::new(l).monospace().size(9.0).color(MUTED)).extend());
                            }
                        });
                    }
                    ui.add_space(4.0);
                });
                look::section(ui, icons, "monitor", &tx.t("nat.gpu"), |ui| {
                    gpu = look::set_row(ui, &tx.t("nat.gpuList"), "", 140.0, |ui| look::button_w(ui, &tx.t("nat.gpu"), Tone::Plain, true, 0.0)).clicked();
                });
            });
        });
        if prefs.auto != was.auto {
            updater::save_pref("auto", prefs.auto.into());
        }
        if prefs.betas != was.betas {
            updater::save_pref("betas", prefs.betas.into());
            check = true;
        }
        if let Some(tag) = skip {
            updater::save_pref("skip", tag.clone().into());
            self.upd.status = self.tx.tv("upd.skipped", &[("v", tag)]);
            self.upd.found = None;
        } else if check {
            self.upd.note.clear();
            self.upd.start_check(ctx, prefs.betas, false);
        }
        if install {
            if blocked {
                self.upd.note = self.tx.t("upd.jobRunning");
            } else {
                self.upd.note = self.tx.t("upd.installing");
                self.upd.start_install(ctx);
            }
        }
        if gpu {
            self.gpu_open = true;
            if let Some(i) = &self.instance {
                self.gpu_list = crate::gpu::list(i);
            }
        }
        if bug {
            self.bug_open();
            open = false;
        }
        if works {
            self.ok_open(None);
            open = false;
        }
        if !open {
            self.a2.about = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licenses_are_found_and_pages_are_ours() {
        for (_, f) in LICENSES {
            assert!(license(f).is_some_and(|l| l.len() > 20), "{f}");
        }
        // the list is for all three systems, not only for the one it was made on (tools/licenses/generate.py)
        let libs = license("THIRD_PARTY_LICENSES.txt").unwrap();
        for name in ["objc2 ", "windows ", "windows-sys ", "wayland-client ", "x11rb ", "zbus ", "nokhwa ", "serialport ", "libusb ", "Rust standard library"] {
            assert!(libs.iter().any(|l| l.starts_with(&format!("  - {name}"))), "{name} is missing in the list of licences");
        }
        assert_eq!(safe_page("https://evil.example/x"), RELEASES);
        assert_eq!(safe_page(&format!("{RELEASES}/tag/v1")), format!("{RELEASES}/tag/v1"));
    }
}
