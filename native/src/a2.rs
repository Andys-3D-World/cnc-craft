//! BEDIEN-EXTRAS DES PROBESTÜCKS (Paket A2): Befehlssuche (cmdsearch.rs), Befehlszeile (cmdline.rs), Duplizieren und
//! „Auf freie Stelle“ (dupwin.rs), Rechtsklick-Menü (ctxmenu.rs), Startseite (startpage.rs), Werkzeug-Ansicht
//! (toolview.rs), helles Thema (lighttheme.rs) und die Knöpfe oben rechts (Unterstützen, Thema, Über).
//! Hier nur der Zustand, die Verteilung der Befehle und die kleinen Fenster der Kopfleiste. Alle Befehle laufen über
//! App::command – dieselben wie Leiste und Menü.
use crate::cmdline::CmdLine;
use crate::cmdsearch::Search;
use crate::ctxmenu::Entry;
use crate::dupwin::{self, DupWin};
use crate::edit::Tool;
use crate::natstore::Store;
use crate::settings::Settings;
use crate::shell::Page;
use crate::startpage::StartPage;
use crate::theme::{self, Btn, Slot, MUTED, W};
use crate::App;
use eframe::egui::{self, vec2, Key, Modifiers, RichText};

const KOFI_URL: &str = "https://ko-fi.com/andys3dworld";
const SPONSORS_URL: &str = "https://github.com/sponsors/Andys-3D-World";
const ISSUES_URL: &str = "https://github.com/Andys-3D-World/cnc-craft/issues/new";

/// Befehle, die dieses Paket ausführt
pub const OWN: [&str; 10] = ["cmdSearch", "cmdLine", "duplicateDialog", "duplicate", "cut", "toFront", "toBack", "placeFree", "recentProjects", "editGenerator"];

#[derive(Default)]
pub struct A2 {
    pub search: Search,
    pub cl: CmdLine,
    pub dup: DupWin,
    pub start: StartPage,
    pub ctx_on_sel: bool,
    pub ctx_entries: Option<Vec<Entry>>,
    pub support: bool,
    pub about: bool,
    /// Kamera-Fenster (Knopf 📷 oben rechts, camera_toggle in camtech.rs)
    pub camera: bool,
    /// helles Thema (cnc_craft_theme = "light")
    pub light: bool,
    /// Werkzeug-Ansicht (cnc_craft_editor_options.showTools)
    pub show_tools: bool,
    /// Startseite beim ersten Bild schon geprüft
    launched: bool,
    /// Materialansicht (matview.rs): gewähltes Material und seine Kachel als Textur
    pub mat_view: Option<crate::matview::Mat>,
    pub mat_tiles: crate::matview::Tiles,
    /// Fräserbreite als Fläche, zwischengespeichert (toolview.rs)
    pub bands: std::cell::RefCell<crate::toolview::BandCache>,
}

impl A2 {
    pub fn new() -> Self {
        let st = Settings::load();
        A2 { light: st.get(crate::lighttheme::KEY).as_deref() == Some("light"), show_tools: crate::toolview::shown(&st), mat_view: crate::matview::by_id(&crate::matview::load(st.get(crate::matview::KEY))), ..Default::default() }
    }
}

/// Seite im Browser öffnen (feste Adressen der App)
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/c", "start", "", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    let _ = r;
}

impl App {
    /// Befehl im Probestück bedienbar? (Leisten, Suche, Rechtsklick)
    pub(crate) fn a2_works(&self, name: &str) -> bool {
        OWN.contains(&name) || self.works(name)
    }

    /// Befehle dieses Pakets; false = nicht von hier
    pub(crate) fn a2_own(&mut self, name: &str) -> bool {
        match name {
            "cmdSearch" => self.search_open(),
            "cmdLine" => self.cl_toggle(),
            "duplicateDialog" => self.dup_open(),
            "duplicate" => self.edit_run(dupwin::duplicate_once),
            "cut" => {
                if self.ed.copy(&self.project) > 0 {
                    self.ed.delete(&mut self.project);
                    self.refresh(false);
                }
            }
            "toFront" | "toBack" => self.edit_run(|s, sel, _| {
                dupwin::reorder(s, sel, name == "toFront");
                Vec::new()
            }),
            "placeFree" => self.place_free(),
            "recentProjects" => self.start_open(false),
            "editGenerator" => self.gen_edit(),
            _ => return false,
        }
        true
    }

    /// Eintrag der Befehlssuche: Werkzeug, Seite oder Befehl
    pub(crate) fn run_action(&mut self, ctx: &egui::Context, act: &str) {
        // Knöpfe, die es schon im Fenster gibt (Auftrag-Reiter, Einrichten, Programm-Einstellungen)
        if let Some(x) = act.strip_prefix("x:") {
            match x {
                "toMachine" => self.to_machine(),
                "simulate" => self.job_act(ctx, "simulate"),
                "saveGcode" => self.job_act(ctx, "gcodeSave"),
                "cost" => self.cost_open(),
                "loadGcode" => self.load_gcode_file(),
                "machines" => self.mw_open(false),
                "calibrate" => {
                    self.st.page = Page::Setup;
                    self.setup.sub = crate::setuptab::Sub::Calibrate;
                }
                "flash" => self.show_flash_page(),
                _ => {}
            }
            return;
        }
        if let Some(t) = act.strip_prefix("tool:") {
            if let Some(tool) = Tool::from_name(t) {
                self.st.page = Page::Design;
                self.set_tool(tool);
            }
            return;
        }
        if let Some(p) = act.strip_prefix("page:") {
            self.st.page = match p {
                "sim" => Page::Sim,
                "library" => Page::Library,
                "setup" => Page::Setup,
                _ => Page::Design,
            };
            return;
        }
        self.command(act);
    }

    /// Tasten des Pakets (nur auf der Entwurfs-Seite): Strg/⌘+K Suche, Strg/⌘+D Duplizieren, Enter Befehlszeile
    pub(crate) fn a2_keys(&mut self, ctx: &egui::Context) {
        if self.a2.search.open || self.a2.dup.open || self.a2.start.open {
            return;
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        let (k, d) = ctx.input_mut(|i| (i.consume_key(Modifiers::COMMAND, Key::K), !typing && i.consume_key(Modifiers::COMMAND, Key::D)));
        if k {
            self.search_open();
        }
        if d {
            self.a2_own("duplicate");
        }
        // Enter auf der Zeichenfläche (nicht beim Zeichnen einer Linie) öffnet die Befehlszeile
        if !typing && !self.a2.cl.open && self.ed.line.is_empty() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.cl_open();
        }
    }

    /// Fenster des Pakets, am Ende jedes Bildes
    pub(crate) fn a2_windows(&mut self, ctx: &egui::Context) {
        if !self.a2.launched {
            self.a2.launched = true;
            self.start_at_launch();
        }
        self.dup_window(ctx);
        self.start_window(ctx);
        self.about_window(ctx);
        self.camera_window(ctx);
        self.search_window(ctx);
        if self.a2.light {
            crate::lighttheme::recolor(ctx);
        }
    }

    /// Sonne: hell / dunkel
    pub(crate) fn toggle_theme(&mut self) {
        self.a2.light = !self.a2.light;
        let mut st = Store::load();
        st.set(crate::lighttheme::KEY, if self.a2.light { "light".into() } else { "dark".into() });
        let _ = st.save();
    }

    pub(crate) fn toggle_show_tools(&mut self) {
        self.a2.show_tools = !self.a2.show_tools;
        crate::toolview::set_shown(self.a2.show_tools);
    }

    /// Werkzeug-Ansicht über die Zeichenfläche
    pub(crate) fn tools_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        // Materialansicht: keine Fräserbreite (wie die App)
        if !self.a2.show_tools || self.a2.mat_view.is_some() {
            return;
        }
        let tools = crate::toolview::Tools::load(&Settings::load());
        let mode = self.project.bed_mode(self.project.active).to_string();
        crate::toolview::paint(p, &self.view, vr, &mode, self.project.shapes(), &tools, &mut self.a2.bands.borrow_mut());
    }

    /// Herz: Unterstützen (wie die Blase der App, topw.rs)
    pub(crate) fn support_popup(&mut self, resp: &egui::Response) {
        if resp.clicked() {
            self.a2.support = !self.a2.support;
        }
        if !self.a2.support {
            return;
        }
        let tx = &self.tx;
        let icons = &mut self.icons;
        let mut close = false;
        let ar = egui::Area::new(egui::Id::unique("support-pop")).order(egui::Order::Foreground).fixed_pos(resp.rect.left_bottom() + vec2(-120.0, 8.0)).show(&resp.ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(14).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(tx.t("about.support")).font(theme::font(12.0, W::Bold)));
                ui.add_space(4.0);
                ui.label(RichText::new(tx.t("about.supportText")).color(MUTED));
                ui.add_space(8.0);
                if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(300.0, 30.0)), Some("heart"), &tx.t("about.supportBtn"), true).clicked() {
                    open_url(KOFI_URL);
                    close = true;
                }
                ui.add_space(4.0);
                if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(300.0, 28.0)), None, &tx.t("support.sponsors"), true).clicked() {
                    open_url(SPONSORS_URL);
                    close = true;
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tx.t("support.free")).font(theme::font(9.4, W::Regular)).color(MUTED));
            });
        });
        let outside = resp.ctx.input(|i| i.pointer.any_pressed()) && !ar.response.contains_pointer() && !resp.hovered();
        if close || outside || resp.ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.a2.support = false;
        }
    }

    /// Kamera: zuschauen, Foto, Bild auf der Arbeitsfläche, am Laser ausrichten – dasselbe Bild und dieselben Knöpfe wie
    /// im Abschnitt „Kamera-Nullpunkt“ (camwin.rs). Videos aufnehmen kann das Probestück noch nicht
    fn camera_window(&mut self, ctx: &egui::Context) {
        if !self.a2.camera {
            return;
        }
        let mut open = true;
        let title = self.tx.t("cam.title");
        egui::Window::new(title).id(egui::Id::unique("nat-camera-win")).open(&mut open).collapsible(true).resizable(true).default_width(420.0).show(ctx, |ui| {
            self.cam_picture(ui);
        });
        if !open {
            self.a2.camera = false;
        }
    }

    /// „Über CNC Craft“: Version, Lizenz, Datenschutz, Fehler melden, Unterstützen, Grafikkarte
    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.a2.about {
            return;
        }
        let mut open = true;
        let mut gpu = false;
        let tx = &self.tx;
        let icons = &mut self.icons;
        egui::Window::new(tx.t("upd.aboutTip")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).show(ctx, |ui| {
            ui.label(RichText::new(format!("CNC Craft {}", env!("CARGO_PKG_VERSION"))).font(theme::font(14.0, W::Bold)));
            ui.label(RichText::new(tx.t("nat.title")).color(MUTED));
            ui.label(RichText::new(tx.t("nat.trial")).font(theme::font(9.4, W::Regular)).color(theme::WARNING));
            ui.add_space(6.0);
            ui.label(format!("{} · {}", tx.t("about.license"), tx.t("about.noWarranty")));
            ui.label(RichText::new(tx.t("about.privacy")).font(theme::font(9.4, W::Regular)).color(MUTED));
            ui.separator();
            ui.label(RichText::new(tx.t("bug.aboutTitle")).font(theme::font(11.0, W::Semi)));
            ui.label(RichText::new(tx.t("bug.aboutText")).color(MUTED));
            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(200.0, 28.0)), None, &tx.t("bug.title"), true).clicked() {
                open_url(ISSUES_URL);
            }
            ui.separator();
            ui.label(RichText::new(tx.t("about.support")).font(theme::font(11.0, W::Semi)));
            ui.label(RichText::new(tx.t("about.supportText")).color(MUTED));
            if theme::text_button(ui, icons, Btn::Primary, Slot::Flow(vec2(240.0, 28.0)), Some("heart"), &tx.t("about.supportBtn"), true).clicked() {
                open_url(KOFI_URL);
            }
            ui.separator();
            ui.label(RichText::new(tx.t("about.licTitle")).font(theme::font(11.0, W::Semi)));
            ui.label(RichText::new(tx.t("about.licText")).font(theme::font(9.4, W::Regular)).color(MUTED));
            ui.separator();
            if theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(vec2(200.0, 28.0)), Some("info"), &tx.t("nat.gpu"), true).clicked() {
                gpu = true;
            }
        });
        if gpu {
            self.gpu_open = true;
            if let Some(i) = &self.instance {
                self.gpu_list = crate::gpu::list(i);
            }
        }
        if !open {
            self.a2.about = false;
        }
    }
}
