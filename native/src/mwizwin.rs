//! MASCHINEN-ASSISTENT UND MASCHINEN-ART IM PROBESTÜCK – wie src-ui/mwz.rs (Fenster) und src-ui/mwflow.rs (Ablauf).
//!
//! Fenster: Reiter je Art, Suche, Marken, Modelle, Einzelheiten (Arbeitsfläche, Z-Hub, Baudrate, S-Max, M4, Nullpunkt,
//! K40-Board), Übernehmen. Übernehmen merkt die Maschine je Art (`cnc_craft_machine_profile_<art>`), stellt die Art des
//! aktiven Betts, die Bettgröße, die Baudrate und beim Laser S-Max/M4 ein – gespeichert nur in der Datei des
//! Probestücks (natstore.rs). „$$-Werte mitschreiben“ ($32/$30) geht wie in der App nur verbunden und erst nach
//! „Übernehmen“ (setpage.rs, run_wizard; FluidNC: nichts schicken, nur sagen). „GRBL aufspielen“ übernimmt und öffnet
//! die Seite „Board flashen“ mit der mitgelieferten GRBL (flashpage.rs) – geflasht wird erst dort nach Rückfrage.
//! Die Material-Platte bekommt die neue Größe, solange darauf nichts eingetragen ist (platejob.rs).
//!
//! Art wechseln (Umschalter rechts oben, Bett-Wechsel): wie setMachineMode + switch_to_mode – die zur Art gemerkte
//! Maschine wird eingestellt (Bett, Baudrate, Laser-Werte). Es wird nie etwas an die Maschine geschickt.
use crate::machprof::{self, Wiz, K40_BOARDS, KINDS, ORIGINS};
use crate::rpanel::{jn, store_keys};
use crate::settings::Settings;
use crate::theme::{self, W};
use crate::theme::{ACCENT, BG_INPUT, DANGER, MUTED, SUCCESS, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Color32, RichText};
use serde_json::{json, Value};

/// Baudraten der Verbindungs-Auswahl (machtab.rs)
const CONN_BAUDS: [u32; 5] = [115200, 250000, 230400, 57600, 9600];

#[derive(Default)]
pub struct MachSet {
    /// offenes Fenster
    pub wiz: Option<Wiz>,
    /// gemerkte Maschine der aktuellen Art (saved in mwflow.rs)
    pub saved: Option<Value>,
    /// erster Start schon geprüft (mw_welcome)
    welcome_done: bool,
    /// zuletzt gespeicherte Werte der Seite „Programm“ (progset.rs): Rasterfang, Verlaufsleiste
    pub(crate) grid: Option<(bool, f64)>,
    pub(crate) hist: Option<bool>,
    /// Haken „$$-Werte mitschreiben“ (mw-write, ab Werk aus)
    pub write_grbl: bool,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn num(v: &Value, k: &str) -> f64 {
    crate::jobtext::js_number(v.get(k))
}
pub fn support_color(sp: &str) -> Color32 {
    match sp {
        "ok" => SUCCESS,
        "check" => WARNING,
        "no" => DANGER,
        _ => MUTED,
    }
}

enum Act {
    Tab(&'static str),
    Brand(String),
    Model(String),
    Search(String),
    Apply,
    /// übernehmen und zur Seite „Board flashen“ mit der mitgelieferten GRBL (wiz_flash)
    Flash,
    Close,
}

/// Text der Maschinen-Zeile: Name aus dem Profil (sonst der gemerkte), Maße in der gewählten Einheit
pub fn machine_line_text(tx: &crate::texts::Texts, sv: &Value) -> String {
    let name = match machprof::profile_by_id(s(sv, "id")) {
        Some(p) => machprof::profile_name(tx, p),
        None => s(sv, "name").to_string(),
    };
    let len = |k: &str| crate::units::fmt_len_short(num(sv, k), 1.0, crate::unitfld::inch());
    format!("{} · {} × {} {}", tx.tv("mw.current", &[("name", name)]), len("w"), len("h"), crate::unitfld::unit())
}

impl App {
    pub(crate) fn cur_mode(&self) -> String {
        self.project.machine_mode(self.project.active).to_string()
    }

    fn set_bed_size(&mut self, w: f64, h: f64) {
        if w > 0.0 && h > 0.0 && [w, h] != self.project.bed {
            self.project.bed = [w, h];
            self.project.data.insert("bed".into(), json!({ "w": jn(w), "h": jn(h) }));
            self.refresh(true);
        }
    }

    fn set_conn_baud(&mut self, b: f64) {
        if let Some(b) = CONN_BAUDS.iter().copied().find(|x| *x as f64 == b) {
            self.mui.baud = b;
        }
    }

    /// Laser-Werte S-Max / M4 der Maschine setzen (set_laser)
    fn set_laser_from(&mut self, m: &Value) {
        let st = Settings::load();
        let writes = machprof::laser_writes(&st, &self.tx, m.get("sMax").unwrap_or(&Value::Null), m.get("dynamic").unwrap_or(&Value::Null));
        store_keys(self, &writes);
    }

    /// gemerkte Maschine speichern (store)
    fn store_saved(&mut self) {
        if let Some(sv) = self.mset.saved.clone() {
            store_keys(self, &[(&machprof::key_for(s(&sv, "kind")), sv.to_string())]);
        }
    }

    /// Beim Start (mw_restore): gemerkte Art und Maschine einstellen, bevor etwas die Bettgröße liest
    pub fn mw_restore(&mut self) {
        let st = Settings::load();
        if let Some(m) = st.get(machprof::MODE_KEY).filter(|m| crate::project::MODES.contains(&m.as_str())) {
            self.project.data.insert("machineMode".into(), json!(m));
        }
        let mode = self.cur_mode();
        self.mset.saved = machprof::load(&st, &mode);
        if let Some(sv) = self.mset.saved.clone() {
            self.project.bed = [num(&sv, "w"), num(&sv, "h")];
            self.project.data.insert("bed".into(), json!({ "w": sv["w"], "h": sv["h"] }));
            self.set_conn_baud(num(&sv, "baud"));
        }
    }

    /// Umschalter oben rechts: Art des aktiven Betts wechseln (setMachineMode + MODE_CHANGED in bedst.rs und mwflow.rs)
    pub fn set_machine_mode(&mut self, m: &str) {
        if m == self.cur_mode() || !crate::project::MODES.contains(&m) {
            return;
        }
        let i = self.project.active;
        if self.project.beds.len() > 1 || self.project.bed_entry(i).is_some() {
            self.project.set_bed_field(i, "mode", Some(json!(m)));
        }
        self.project.data.insert("machineMode".into(), json!(m));
        if self.project.beds.len() > 1 {
            let b = &self.project.infos()[i];
            let name = if b.name.is_empty() { self.tx.tv("bed.name", &[("n", (i + 1).to_string())]) } else { b.name.clone() };
            let line = self.tx.tv("bed.modeSet", &[("name", name), ("mode", self.tx.t(&format!("mode.{m}")))]);
            self.log(line);
        }
        self.mode_taken();
        self.refresh(false);
    }

    /// Die Art des aktiven Betts gilt jetzt (auch nach einem Bett-Wechsel, take_mode): merken, Maschine dazu einstellen
    pub fn mode_taken(&mut self) {
        let m = self.cur_mode();
        store_keys(self, &[(machprof::MODE_KEY, m.clone())]);
        self.switch_to_mode(&m);
    }

    /// switch_to_mode in mwflow.rs
    fn switch_to_mode(&mut self, mode: &str) {
        if self.mset.saved.as_ref().is_some_and(|sv| s(sv, "kind") == mode) {
            return;
        }
        let proto = |sv: &Option<Value>| sv.as_ref().map(|v| s(v, "protocol").to_string()).filter(|p| !p.is_empty()).unwrap_or_else(|| "grbl".into());
        let before = proto(&self.mset.saved);
        let st = Settings::load();
        self.mset.saved = machprof::load(&st, mode);
        if let Some(sv) = self.mset.saved.clone() {
            self.set_bed_size(num(&sv, "w"), num(&sv, "h"));
            self.set_conn_baud(num(&sv, "baud"));
            if s(&sv, "kind") == "laser" {
                self.set_laser_from(&sv);
            }
            if let Some(net) = sv.get("net").filter(|n| crate::gcode::truthy(Some(n))) {
                store_keys(self, &[("cnc_craft_net_addr", crate::jobtext::js_string(net))]);
            }
            let line = self.tx.tv("mw.switched", &[("mode", self.tx.t(&format!("mode.{mode}"))), ("name", crate::jobtext::js_string(sv.get("name").unwrap_or(&Value::Null)))]);
            self.log(line);
        }
        if self.link.connected() && proto(&self.mset.saved) != before {
            self.log(self.tx.t("mw.reconnect"));
        }
    }

    /// Andere Maschine ausgewählt (slots.rs): ihre Art und ihre gemerkte Maschine gelten wieder (Bett, Laser-Werte) – auch
    /// wenn zwei Maschinen derselben Art verbunden sind
    pub(crate) fn mw_take(&mut self, mode: &str, saved: Option<Value>) {
        if mode == self.cur_mode() && saved == self.mset.saved {
            return;
        }
        self.mset.saved = saved.clone();
        match &saved {
            Some(_) => self.store_saved(),
            // keine gemerkt: auch in der Datei nicht die der anderen Maschine lassen (Spannplätze gelten je Maschine)
            None => store_keys(self, &[(&machprof::key_for(mode), "null".into())]),
        }
        self.set_machine_mode(mode);
        if let Some(sv) = saved {
            self.set_bed_size(num(&sv, "w"), num(&sv, "h"));
            if s(&sv, "kind") == "laser" {
                self.set_laser_from(&sv);
            }
        }
    }

    /// Bettgröße von Hand geändert: in der gemerkten Maschine nachziehen (remember in mw_init)
    pub fn mw_bed_changed(&mut self) {
        let [w, h] = self.project.bed;
        let Some(sv) = self.mset.saved.as_mut() else { return };
        if !(w > 0.0 && h > 0.0) || (num(sv, "w") == w && num(sv, "h") == h) {
            return;
        }
        sv["w"] = jn(w);
        sv["h"] = jn(h);
        self.store_saved();
    }

    /// Nullpunkt gewählt (Seite „Programm“, Auftrag → Einstellungen): nur in der gemerkten Maschine
    pub fn mw_set_origin(&mut self, o: &str) {
        let Some(sv) = self.mset.saved.as_mut() else { return };
        if s(sv, "origin") != o {
            sv["origin"] = json!(o);
            self.store_saved();
        }
    }

    /// Zeile „Maschine: … · 600 × 400 mm“ mit dem Knopf „Maschine wählen“ (machineLineHtml, refresh_line in mwflow.rs)
    pub(crate) fn machine_line(&mut self, ui: &mut egui::Ui) {
        let line = self.mset.saved.as_ref().map(|sv| machine_line_text(&self.tx, sv));
        let (text, col) = match line {
            Some(t) => (t, TEXT),
            None => (self.tx.t("mw.none"), crate::theme::WARNING),
        };
        let t = self.tx.t("mw.open");
        let bw = ui.painter().layout_no_wrap(t.clone(), theme::font(9.9, W::Regular), TEXT).size().x + 33.0;
        let mut open = false;
        ui.horizontal(|ui| {
            let w = (ui.available_width() - bw - 6.0).max(40.0);
            // Name und Maße: zu lang = mit „…“ abgeschnitten, ganz im Hinweis. Reiner Text, nichts wird ausgewertet
            ui.allocate_ui_with_layout(egui::vec2(w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(w);
                ui.add(egui::Label::new(RichText::new(&text).font(theme::font(9.62, W::Regular)).color(col)).truncate()).on_hover_text(&text);
            });
            let r = theme::text_button(ui, &mut self.icons, theme::Btn::Secondary, theme::Slot::Flow(egui::vec2(bw, 24.0)), Some("compass"), &t, true);
            open = r.on_hover_text(self.tx.t("mw.openTip")).clicked();
        });
        if open {
            self.mw_open(false);
        }
    }

    /// Assistent öffnen (Knopf „Maschine wählen“)
    pub fn mw_open(&mut self, welcome: bool) {
        let st = Settings::load();
        let mode = self.cur_mode();
        self.mset.wiz = Wiz::start(&st, &mode, self.mset.saved.as_ref(), welcome);
    }

    /// Übernehmen (wiz_apply + apply_machine ohne $$ schreiben)
    fn mw_apply(&mut self, w: &Wiz) {
        let Some(m) = w.result(&self.tx) else { return };
        self.mset.saved = Some(m.clone());
        self.store_saved();
        if let Some(net) = m.get("net").filter(|n| crate::gcode::truthy(Some(n))) {
            let net = crate::jobtext::js_string(net);
            store_keys(self, &[("cnc_craft_net_addr", net.clone()), ("cnc_craft_last_port", "__net__".into())]);
            self.mui.port = crate::machtab::NET.into();
            self.mui.ip = net;
        }
        let kind = s(&m, "kind").to_string();
        // $32/$30 schreiben: nur mit Haken, nur verbunden, nur bei GRBL-Profilen (wiz_apply: checked && connected)
        let write = self.mset.write_grbl && self.link.connected() && w.current().is_some_and(|p| crate::gcode::truthy(p.get("grbl")));
        self.mset.write_grbl = false;
        // die Art (switch_to_mode tut danach nichts mehr: die Maschine passt schon)
        self.set_machine_mode(&kind);
        self.set_bed_size(num(&m, "w"), num(&m, "h"));
        self.plate_fit_machine(&kind, num(&m, "w"), num(&m, "h"));
        self.set_conn_baud(num(&m, "baud"));
        if kind == "laser" {
            self.set_laser_from(&m);
        }
        let line = self.tx.tv("mw.applied", &[("name", s(&m, "name").to_string()), ("w", crate::jobtext::js_string(&m["w"])), ("h", crate::jobtext::js_string(&m["h"]))]);
        self.log(line);
        if write {
            self.sp_wizard_write(kind.clone(), crate::jobtext::js_string(&m["sMax"]));
        }
        if w.welcome {
            // erster Start: als Nächstes kommt das Verbinden
            self.st.rp_tab = 2;
            self.st.rp_sub[2] = 0;
        }
    }

    /// Jedes Bild: erster Start, gemerkte Baudrate, Seite „Programm“ nachziehen, Fenster zeichnen
    pub fn mw_window(&mut self, ctx: &egui::Context) {
        if !self.mset.welcome_done {
            self.mset.welcome_done = true;
            // mw_welcome: nur beim allerersten Start ohne gemerkte Maschine
            let st = Settings::load();
            if st.get("cnc_craft_first_start_done").is_none_or(|v| v.is_empty()) {
                store_keys(self, &[("cnc_craft_first_start_done", "1".into())]);
                if !KINDS.iter().any(|k| machprof::load(&st, k).is_some()) && self.mset.wiz.is_none() {
                    self.mw_open(true);
                }
            }
        }
        // Baudrate in der Verbindung geändert: merken (change an baud-select)
        if let Some(sv) = self.mset.saved.as_mut() {
            let b = num(sv, "baud");
            if b != self.mui.baud as f64 && CONN_BAUDS.iter().any(|x| *x as f64 == b) {
                sv["baud"] = json!(self.mui.baud);
                self.store_saved();
            }
        }
        self.prog_frame(ctx);
        let Some(mut w) = self.mset.wiz.take() else { return };
        let connected = self.link.connected();
        let act = wiz_ui(ctx, &self.tx, &mut w, connected, &mut self.mset.write_grbl);
        match act {
            Some(Act::Close) => {}
            Some(Act::Apply) => self.mw_apply(&w),
            Some(Act::Flash) => {
                let nano = w.current == "estlcam-nano" || w.current == "nano-shield-v4";
                self.mw_apply(&w);
                self.show_flash_page();
                self.fl_bundled(Some(if nano { "arduino-nano" } else { "arduino-uno" }));
            }
            Some(a) => {
                let st = Settings::load();
                match a {
                    Act::Tab(k) => w.tab(&st, k),
                    Act::Brand(id) => w.brand(&self.tx, &id),
                    Act::Model(id) => w.current = id,
                    Act::Search(t) => w.search(&t),
                    _ => {}
                }
                w.lists(&self.tx);
                w.refresh(&st);
                self.mset.wiz = Some(w);
            }
            None => self.mset.wiz = Some(w),
        }
    }

}

fn label_w(ui: &mut egui::Ui, text: &str, w: f32) {
    ui.add_sized(vec2(w, 20.0), egui::Label::new(RichText::new(text).color(MUTED)).truncate());
}

/// Das Fenster (mwz.rs); gibt die Aktion des Nutzers zurück
fn wiz_ui(ctx: &egui::Context, tx: &crate::texts::Texts, w: &mut Wiz, connected: bool, write: &mut bool) -> Option<Act> {
    let mut act = None;
    let mut open = true;
    let title = tx.t(if w.welcome { "mw.welcomeTitle" } else { "mw.title" });
    let (brands, models) = w.lists(tx);
    let p = w.current();
    crate::theme::window(title).id(egui::Id::unique("nat-machine-wizard")).open(&mut open).collapsible(false).resizable(false).default_width(680.0).show(ctx, |ui| {
        ui.set_width(680.0);
        // Reiter je Art
        ui.horizontal(|ui| {
            for k in KINDS {
                let on = w.kind == k;
                let b = egui::Button::new(RichText::new(tx.t(&format!("mode.{k}"))).color(if on { Color32::WHITE } else { MUTED })).fill(if on { ACCENT } else { BG_INPUT }).corner_radius(6);
                if ui.add(b).clicked() && !on {
                    act = Some(Act::Tab(k));
                }
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new(tx.t("mw.intro")).color(MUTED).font(theme::font(9.6, W::Regular)));
        let mut q = w.filter.clone();
        let r = ui.add(crate::theme::line(&mut q).id(egui::Id::unique("mw-search")).hint_text(tx.t("mw.search")).desired_width(f32::INFINITY));
        if r.changed() {
            act = Some(Act::Search(q));
        }
        ui.add_space(4.0);
        // Marken und Modelle; darunter die Werte: beides rollt, wenn das Programmfenster klein ist
        let lists = theme::tall(ctx, 170.0, 290.0);
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical().id_salt("mw-brands").max_height(lists).auto_shrink([false, true]).show(&mut cols[0], |ui| {
                if brands.is_empty() {
                    ui.label(RichText::new(tx.t("mw.nothing")).color(MUTED));
                }
                for b in &brands {
                    let id = s(b, "id");
                    if ui.selectable_label(id == w.brand, machprof::brand_name(tx, id)).clicked() && id != w.brand {
                        act = Some(Act::Brand(id.to_string()));
                    }
                }
            });
            egui::ScrollArea::vertical().id_salt("mw-models").max_height(lists).auto_shrink([false, true]).show(&mut cols[1], |ui| {
                for m in &models {
                    let id = s(m, "id");
                    let r = ui.selectable_label(id == w.current, format!("    {}", machprof::model_name(tx, m)));
                    let c = r.rect.left_center() + vec2(8.0, 0.0);
                    ui.painter().circle_filled(c, 4.0, support_color(s(m, "support")));
                    if r.clicked() && id != w.current {
                        act = Some(Act::Model(id.to_string()));
                    }
                }
            });
        });
        ui.separator();
        let Some(p) = p else { return };
        let sup = s(p, "support");
        ui.horizontal(|ui| {
            ui.label(RichText::new(machprof::profile_name(tx, p)).font(theme::font(12.0, W::Bold)).color(TEXT));
            ui.label(RichText::new(tx.t(&format!("mw.sup.{sup}"))).color(support_color(sup)));
        });
        if let Some(Value::Array(notes)) = p.get("notes") {
            for n in notes {
                ui.label(RichText::new(format!("· {}", tx.t(n.as_str().unwrap_or("")))).color(MUTED).font(theme::font(9.6, W::Regular)));
            }
        }
        if sup != "ok" && sup != "check" {
            ui.label(RichText::new(tx.t("mw.noSend")).color(WARNING));
        }
        let values = theme::tall(ctx, 400.0, lists + 140.0);
        theme::roll_area(ui, "mw-values", values).show(ui, |ui| {
            let laser = s(p, "kind") == "laser";
            let lw = 150.0;
            let f = &mut w.f;
            ui.horizontal(|ui| {
                label_w(ui, &tx.t("mw.area"), lw);
                let r = ui.add(crate::theme::line(&mut f.w).desired_width(70.0));
                crate::calcnum::leave(&mut f.w, &r);
                ui.label("×");
                let r = ui.add(crate::theme::line(&mut f.h).desired_width(70.0));
                crate::calcnum::leave(&mut f.h, &r);
                ui.label("mm");
        });
        if !laser {
            ui.horizontal(|ui| {
                label_w(ui, &tx.t("mw.zTravel"), lw);
                let r = ui.add(crate::theme::line(&mut f.z).desired_width(70.0));
                crate::calcnum::leave(&mut f.z, &r);
                ui.label("mm");
            });
        }
        ui.horizontal(|ui| {
            label_w(ui, &tx.t("mw.baud"), lw);
            crate::controls::combo("mw-baud").selected_text(f.baud.clone()).width(120.0).show_ui(ui, |ui| {
                for b in f.bauds.clone() {
                    let t = crate::jsmath::js_num(b);
                    ui.selectable_value(&mut f.baud, t.clone(), t);
                }
            });
        });
        if laser {
            ui.horizontal(|ui| {
                label_w(ui, &tx.t("mw.sMax"), lw);
                let r = ui.add(crate::theme::line(&mut f.s_max).desired_width(70.0)).on_hover_text(tx.t("laser.sMaxTip"));
                crate::calcnum::leave(&mut f.s_max, &r);
            });
            ui.horizontal(|ui| {
                label_w(ui, &tx.t("mw.dynamic"), lw);
                crate::controls::check(ui, &mut f.dynamic, "").on_hover_text(tx.t("laser.dynamicTip"));
            });
        }
        ui.horizontal(|ui| {
            label_w(ui, &tx.t("mw.origin"), lw);
            let shown = ORIGINS.iter().find(|o| **o == f.origin).map(|o| tx.t(machprof::origin_key(o))).unwrap_or_else(|| f.origin.clone());
            crate::controls::combo("mw-origin").selected_text(shown).width(160.0).show_ui(ui, |ui| {
                for o in ORIGINS {
                    ui.selectable_value(&mut f.origin, o.to_string(), tx.t(machprof::origin_key(o)));
                }
            });
        });
        if s(p, "protocol") == "k40" {
            ui.horizontal(|ui| {
                label_w(ui, &tx.t("mw.k40board"), lw);
                crate::controls::combo("mw-board").selected_text(machprof::k40_label(&f.board)).width(120.0).show_ui(ui, |ui| {
                    for b in K40_BOARDS {
                        ui.selectable_value(&mut f.board, b.to_string(), machprof::k40_label(b));
                    }
                });
            });
        }
        // GRBL aufspielen: übernehmen, dann Seite „Board flashen“ mit der mitgelieferten GRBL (geflasht wird erst dort)
        if s(p, "action") == "flash-grbl" && ui.button(tx.t("mw.flashGrbl")).clicked() {
            act = Some(Act::Flash);
        }
        if crate::gcode::truthy(p.get("grbl")) {
            if !connected {
                *write = false;
            }
            ui.add_enabled(connected, crate::controls::Check::new(write, tx.t("mw.writeGrbl"))).on_disabled_hover_text(tx.t("mw.writeOffline"));
            ui.label(RichText::new(machprof::write_hint(tx, s(p, "kind"), &f.s_max)).color(MUTED).font(theme::font(9.4, W::Regular)));
        }
        ui.add_space(4.0);
        ui.label(RichText::new(tx.tv("mw.verify", &[("btn", tx.t("rp.syncBed"))])).color(MUTED).font(theme::font(9.6, W::Regular)));
        if let Some(url) = p.get("src").and_then(Value::as_str).filter(|u| u.starts_with("https://")) {
            ui.hyperlink_to(tx.t("mw.source"), url);
        }
        });
        // Grund, warum der Hauptknopf blass ist, immer lesbar statt nur beim Darüberfahren
        if sup == "no" {
            ui.label(RichText::new(tx.t("mw.noSend")).color(theme::WARNING));
        }
        let (c, k) = crate::pagelook::footer(ui, &tx.t("mw.cancel"), &format!("✓ {}", tx.t("mw.apply")), sup != "no", |_| {});
        if k {
            act = Some(Act::Apply);
        } else if c {
            act = Some(Act::Close);
        }
    });
    if !open && act.is_none() {
        act = Some(Act::Close);
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zeile unter „Verbinden“ und „Arbeitsfläche“ wie refresh_line in mwflow.rs: Name aus dem Profil, sonst der gemerkte
    #[test]
    fn machine_line_like_the_app() {
        let tx = crate::texts::Texts::new("de");
        let name = |n: &str| tx.tv("mw.current", &[("name", n.to_string())]);
        // fremder Name bleibt reiner Text
        let own = json!({ "id": "gibt-es-nicht", "name": "Meine <b>Fräse</b>", "w": 600, "h": 400.5 });
        assert_eq!(machine_line_text(&tx, &own), format!("{} · 600 × 400.5 mm", name("Meine <b>Fräse</b>")));
        let p = &machprof::profiles()[0];
        let known = json!({ "id": s(p, "id"), "name": "alt", "w": 300, "h": 200 });
        assert_eq!(machine_line_text(&tx, &known), format!("{} · 300 × 200 mm", name(&machprof::profile_name(&tx, p))));
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in ["mw.open", "mw.openTip", "rp.origin", "rp.workArea", "unit.select", "unit.selectTip", "unit.mm", "unit.in"] {
                assert!(tx.has(k), "{l}: {k}");
            }
        }
    }

    #[test]
    fn wizard_texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(l);
            for k in [
                "mw.title", "mw.welcomeTitle", "mw.intro", "mw.search", "mw.nothing", "mw.apply", "mw.cancel", "mw.area", "mw.zTravel", "mw.baud", "mw.sMax",
                "mw.dynamic", "mw.origin", "mw.source", "mw.current", "mw.none", "mw.applied", "mw.verify", "mw.noSend", "mw.writeGrbl", "mw.writeLaser",
                "mw.writeMill", "mw.writeOffline", "mw.switched", "mw.reconnect", "mw.k40board", "mw.flashGrbl", "bed.modeSet", "rp.syncBed", "laser.sMaxTip", "laser.dynamicTip",
            ] {
                assert!(tx.has(k), "{l}: {k}");
            }
            for p in machprof::profiles() {
                assert!(tx.has(&format!("mw.sup.{}", s(p, "support"))), "{l}: {}", s(p, "id"));
                for n in p.get("notes").and_then(Value::as_array).into_iter().flatten() {
                    assert!(tx.has(n.as_str().unwrap()), "{l}: {n}");
                }
                if let Some(k) = p.get("modelKey").and_then(Value::as_str) {
                    assert!(tx.has(k), "{l}: {k}");
                }
            }
            for o in ORIGINS {
                assert!(tx.has(machprof::origin_key(o)), "{l}: {o}");
            }
        }
    }

    #[test]
    fn the_window_draws_without_a_screen() {
        let ctx = egui::Context::default();
        let tx = crate::texts::Texts::new("de");
        let st = Settings::from_map(Default::default());
        for k in KINDS {
            let mut w = Wiz::start(&st, k, None, true).unwrap();
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(wiz_ui(ui.ctx(), &tx, &mut w, false, &mut false).is_none());
            });
        }
    }
}
