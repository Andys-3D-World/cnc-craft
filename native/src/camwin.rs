//! KAMERA IM PROBESTÜCK – BILD, FADENKREUZ, OFFSET MESSEN UND AUSRICHTEN:
//! - Bild der IP-Kamera im Reiter „Fahren“ beim Kamera-Nullpunkt (wie das Kamera-Fenster der App mit Fadenkreuz,
//!   src-ui/camtech.rs + camzerow.rs): Adresse, Live/Standbild, ↻, Drehen, Spiegeln, Foto, Fadenkreuz an/aus,
//!   Mitte verschieben (Klick/Ziehen ins Bild, cameraoffset.rs), zurück in die Mitte,
//! - Assistent „Offset messen“ (camzerow.rs): Marke merken, Fadenkreuz auf die Marke fahren, Offset rechnen – fährt nichts,
//! - Fenster „Kamera ausrichten“ wie src-ui/camalign.rs: Linse (k1), 4 Punkte (Laser-Kreuze oder eigene), Prüfen mit
//!   entzerrtem Bett, Speichern in cnc_craft_camera (über natstore.rs). Entzerrt wird auf dem Prozessor (camcore.rs).
//! - Quelle: IP-Kamera (Adresse) oder USB-Kamera (usbcam.rs, Liste wie die Auswahl der App), Bild unter der Zeichnung
//!   „▦ Auf Arbeitsfläche“ mit Deckkraft (camunder.rs).
//! Anders als in der App: „Kreuze lasern“ legt den G-Code nur als Job bereit – gestartet wird mit Start (die App startet
//! nach der Rückfrage sofort); keine Videoaufnahme, keine Material-Erkennung. Nicht mit einer echten Kamera oder Maschine
//! ausprobiert.
use crate::camcore::{self, Feed, Frame, Start, Warp, P};
use crate::cameramath as cm;
use crate::cameraoffset as co;
use crate::jsmath::{js_num, to_fixed};
use crate::probeio::CAM_KEY;
use crate::theme::{self, Slot, W};
use crate::theme::{BORDER, MUTED, SUCCESS, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// Werte der Laser-Kreuze ({power, speed, size}, wie localStorage in camalign.rs)
const KEY_MARK: &str = "cnc_craft_camera_marks";

/// Assistent „Offset messen“ (camzerow.rs)
struct Meas {
    step: u8,
    mark: [f64; 2],
    target: String,
    result: (f64, f64),
}

/// offenes Fenster „Kamera ausrichten“ (St in camalign.rs)
struct Align {
    frame: Option<Arc<Frame>>,
    /// Bild-Nummer des Feeds, ab der ein neues Standbild genommen wird
    want: Option<u64>,
    step: u8,
    k1: f64,
    grid: bool,
    laser: bool,
    mark: [String; 3],
    laser_pts: [P; 4],
    manual_pts: [P; 4],
    pt_bufs: [[String; 2]; 4],
    clicks: [Option<P>; 4],
    dragging: i32,
    bed: (f64, f64),
    rot180: bool,
    mirror: bool,
    /// gerechnetes Bild: (Schlüssel, Textur)
    tex: Option<(String, TextureHandle)>,
    ask_burn: bool,
    msg: Option<String>,
}

#[derive(Default)]
pub struct CamUi {
    pub feed: Feed,
    tex: Option<(u64, TextureHandle)>,
    url: Option<String>,
    adjusting: bool,
    /// Meldung unter dem Bild (Text, Warnung)
    status: Option<(String, bool)>,
    meas: Option<Meas>,
    align: Option<Align>,
    /// Bild unter der Zeichnung (camunder.rs)
    pub under: crate::camunder::Under,
    /// gefundene USB-Kameras (None = noch nicht gesucht; Err = Fehler-Schlüssel wie usbcam::err_key)
    usb_list: Option<Result<Vec<crate::usbcam::CamInfo>, String>>,
    /// wann der Abschnitt mit dem Kamerabild zuletzt zu sehen war (USB-Kamera aus, wenn nicht mehr und kein Bild auf dem Bett)
    shown: Option<std::time::Instant>,
    /// laufende Videoaufnahme (camrec.rs)
    pub(crate) rec: Option<crate::camrec::Recorder>,
    /// Zeitraffer bei jedem Auftrag (lapse.rs)
    auto: crate::lapse::Auto,
}

impl CamUi {
    /// Meldung unter dem Bild
    pub(crate) fn set_status(&mut self, text: String, warn: bool) {
        self.status = Some((text, warn));
    }
}

fn small_text(ui: &mut egui::Ui, t: String, c: Color32) {
    // „🎯 Ausrichten“: mit dem Symbol der App, die Schrift hat dieses Zeichen nicht
    crate::emotext::label(ui, &t, theme::font(9.6, W::Regular), c);
}

/// Länge des Zeitraffers aus `n` Bildern
fn secs_text(n: usize) -> String {
    format!("{:.1}", n as f64 / crate::lapse::FPS)
}

/// Bild als PNG, wie angezeigt: 180° = in X und Y gespiegelt, dazu ggf. noch in X (take_photo in camtech.rs)
fn png_as_shown(f: &Frame, rot: bool, mir: bool) -> Result<Vec<u8>, String> {
    let mut img = image::RgbaImage::from_raw(f.w as u32, f.h as u32, f.rgba.clone()).ok_or("size")?;
    if rot != mir {
        image::imageops::flip_horizontal_in_place(&mut img);
    }
    if rot {
        image::imageops::flip_vertical_in_place(&mut img);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn truthy(cam: &Value, k: &str) -> bool {
    crate::camcalc::truthy(cam.get(k))
}
fn mm(v: f64) -> String {
    to_fixed(if v == 0.0 { 0.0 } else { v }, 3)
}
fn signed(v: f64) -> String {
    format!("{}{}", if v > 0.0 { "+" } else { "" }, mm(v))
}
/// Bild so groß wie möglich in `r`, mittig, Seitenverhältnis `ar`
fn fit_rect(r: Rect, ar: f32) -> Rect {
    let (w, h) = if r.width() / r.height().max(1.0) > ar { (r.height() * ar, r.height()) } else { (r.width(), r.width() / ar) };
    Rect::from_center_size(r.center(), vec2(w, h))
}

impl App {
    fn cam_url(&self) -> String {
        crate::camcalc::norm_url(&self.probe.cam.get("url").and_then(Value::as_str).unwrap_or("").to_string())
    }
    fn cam_is_ip(&self) -> bool {
        self.probe.cam.get("source").and_then(Value::as_str) == Some("ip") && !self.cam_url().is_empty()
    }
    /// gewählte USB-Kamera (Kennung aus usbcam::list), nur bei Quelle „device“
    fn cam_usb_id(&self) -> Option<String> {
        if self.probe.cam.get("source").and_then(Value::as_str) != Some("device") {
            return None;
        }
        self.probe.cam.get("natUsb").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
    }
    /// Quelle weiterlaufen lassen: IP-Kamera live/Standbild, USB-Kamera öffnen, falls noch zu
    pub(crate) fn cam_keep_feed(&mut self, live: bool) {
        if let Some(id) = self.cam_usb_id() {
            let c = &mut self.probe.camv;
            if !c.feed.is_usb() && c.feed.err.is_none() {
                c.feed.start_usb(&id);
            }
            c.feed.tick("", live);
        } else if self.cam_is_ip() {
            let url = self.cam_url();
            self.probe.camv.feed.tick(&url, live);
        }
    }
    /// Fehler einer USB-Kamera als Text (cam_error in camtech.rs; ohne Recht der Hinweis fürs Probestück)
    fn cam_usb_err_text(&self, e: &str) -> String {
        match e {
            "denied" => self.tx.t("nat.cam.denied"),
            "busy" => self.tx.t("cam.err.busy"),
            "notFound" => self.tx.t("cam.err.notFound"),
            _ => self.tx.tv("cam.err.other", &[("e", e.strip_prefix("other:").unwrap_or(e).to_string())]),
        }
    }
    pub(crate) fn camv_save(&mut self) {
        let mut own = crate::natstore::Store::load();
        own.set(CAM_KEY, self.probe.cam.to_string());
        if let Err(e) = own.save() {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }
    /// Fehler der IP-Kamera als Text (ip_err in camtech.rs)
    fn cam_err_text(&self, e: &str) -> String {
        let k = format!("cam.ipErr.{e}");
        let m = if self.tx.has_key(&k) { self.tx.t(&k) } else { e.to_string() };
        self.tx.tv("cam.err.ip", &[("e", m)])
    }
    /// „Ausgerichtet am …“ / „Noch nicht ausgerichtet“ (calib_text)
    fn cam_calib_text(&self) -> String {
        match self.probe.cam.get("calib").filter(|c| c.is_object()) {
            None => self.tx.t("cam.notAligned"),
            Some(c) => {
                let d = c.get("date").and_then(Value::as_str).unwrap_or("");
                // toLocaleDateString: Tag.Monat.Jahr aus dem ISO-Datum
                let p: Vec<&str> = d.get(..10).unwrap_or("").split('-').collect();
                let s = if p.len() == 3 { format!("{}.{}.{}", p[2].trim_start_matches('0'), p[1].trim_start_matches('0'), p[0]) } else { String::new() };
                self.tx.tv("cam.aligned", &[("d", s)])
            }
        }
    }

    /// jedes Bild: Antworten der Kamera abholen und das Fenster „Ausrichten“ zeigen
    pub(crate) fn cam_poll(&mut self, ctx: &egui::Context) {
        let overlay = truthy(&self.probe.cam, "overlay") && truthy(&self.probe.cam, "calib");
        let need = self.probe.matw.open || self.probe.camv.rec.is_some();
        let c = &mut self.probe.camv;
        // USB-Kamera aus, wenn ihr Bild nirgends mehr gebraucht wird (Abschnitt zu, kein Bild auf dem Bett, kein Assistent)
        if c.feed.is_usb() && !overlay && !need && c.align.is_none() && c.shown.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            c.feed.stop_usb();
            c.feed.reset();
            c.tex = None;
        }
        if c.feed.poll() {
            ctx.request_repaint();
        }
        // Videoaufnahme: jedes neue Bild in den Faden; Kamera weg oder Datei voll → anhalten und speichern
        let mut rec_end = false;
        if let Some(r) = c.rec.as_mut().filter(|r| r.beat.is_none()) {
            ctx.request_repaint_after(Duration::from_millis(500));
            match c.feed.frame.clone() {
                Some(f) if c.feed.is_usb() => rec_end = !r.push(f, c.feed.gen),
                _ => rec_end = !c.feed.is_usb(),
            }
        }
        if rec_end {
            self.cam_rec_stop();
        }
        let c = &mut self.probe.camv;
        if c.feed.is_usb() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        if c.feed.busy() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        // Standbild für den Assistenten
        if let Some(a) = c.align.as_mut() {
            if a.want.is_some_and(|g| c.feed.gen > g) {
                a.frame = c.feed.frame.clone();
                a.want = None;
                a.tex = None;
                a.msg = None;
            } else if a.want.is_some() && !c.feed.busy() {
                if let Some(e) = c.feed.err.clone() {
                    a.want = None;
                    a.msg = Some(e);
                }
            }
        }
        // Messen abbrechen, wenn die gemerkte Lage nichts mehr wert ist
        if let Some(m) = &self.probe.camv.meas {
            let st = self.link.watch.snap().state;
            if m.step >= 2 && (!self.link.connected() || self.link.target != m.target || st.starts_with("Alarm") || st.starts_with("Home")) {
                self.probe.camv.meas = None;
                self.log(self.tx.t("camz.wAborted"));
            }
        }
        self.cam_align_window(ctx);
        self.mat_poll(ctx);
        self.mat_window(ctx);
    }

    /// ⏺ / ⏹ (start_recording / stop_recording in camtech.rs)
    fn cam_rec_toggle(&mut self) {
        if self.probe.camv.rec.is_some() {
            return self.cam_rec_stop();
        }
        let lapse = truthy(&self.probe.cam, "lapse").then(|| crate::lapse::every(&self.probe.cam));
        self.cam_rec_start(lapse);
    }
    fn cam_rec_start(&mut self, every: Option<f64>) {
        match crate::camrec::Recorder::start(self.probe.camv.feed.gen.saturating_sub(1), every) {
            Ok(r) => {
                self.probe.camv.rec = Some(r);
                self.log(self.tx.t(if every.is_some() { "cam.lapseStarted" } else { "cam.recStarted" }));
            }
            Err(e) => self.log(self.tx.tv("cam.recFailed", &[("e", e)])),
        }
    }

    // ------------------------------------------------------------------ Zeitraffer

    /// jedes Bild, auch mit verdecktem Fenster (machine_tick): Aufnahme mit dem Auftrag anfangen und beenden, im Takt ein
    /// Bild holen. Schaut den Maschinen nur zu
    pub(crate) fn lapse_tick(&mut self, ctx: &egui::Context) {
        let (mut jobs, mut held) = (vec![], vec![]);
        for (n, l) in std::iter::once((self.slots.n, &self.link)).chain(self.slots.bg.iter().map(|b| (b.watch().0, b.watch().1))) {
            if l.has_job() && !l.checking {
                jobs.push(n as u64);
                if l.job.as_ref().is_some_and(|j| j.paused) || l.state.starts_with("Hold") || l.state.starts_with("Door") {
                    held.push(n as u64);
                }
            }
        }
        if !jobs.is_empty() {
            self.probe.load();
        }
        let want = truthy(&self.probe.cam, "lapse") && truthy(&self.probe.cam, "lapseJob") && (self.cam_usb_id().is_some() || self.cam_is_ip());
        let rec = self.probe.camv.rec.is_some();
        match self.probe.camv.auto.step(want, rec, &jobs) {
            crate::lapse::Do::Start => self.cam_rec_start(Some(crate::lapse::every(&self.probe.cam))),
            crate::lapse::Do::Stop => return self.lapse_save(),
            crate::lapse::Do::Nothing => {}
        }
        let slot = self.probe.camv.auto.slot;
        // Pause des Auftrags: nichts bewegt sich, kein Bild
        if slot.is_some_and(|s| held.contains(&s)) {
            return;
        }
        let Some(r) = &self.probe.camv.rec else { return };
        let Some(b) = r.beat else { return };
        let t = r.started.elapsed().as_secs_f64();
        let wait = b.wait(t);
        if wait > 0.0 {
            return ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let asked = r.asked;
        // ohne Antwort (Kamera weg oder besetzt): nach zehn Sekunden neu öffnen
        if asked.is_some_and(|a| t - a.1 > 10.0) {
            self.probe.camv.feed.stop_usb();
            self.probe.camv.feed.reset();
        }
        self.cam_keep_feed(crate::camcalc::view(&self.probe.cam).live);
        let url = self.cam_url();
        let c = &mut self.probe.camv;
        c.feed.poll();
        let gen = c.feed.gen;
        let mut end = false;
        if let Some(r) = c.rec.as_mut() {
            match (r.asked, &c.feed.frame) {
                // nach dem Neuöffnen zählt der Feed wieder von vorn: jedes andere Bild ist neu
                (Some((g, at)), Some(f)) if gen != g && t - at <= 10.0 => {
                    end = !r.push(f.clone(), gen);
                    r.asked = None;
                    r.beat = Some(b).map(|mut b| {
                        b.taken(t);
                        b
                    });
                }
                (a, _) if a.is_none_or(|a| t - a.1 > 10.0) => {
                    r.asked = Some((gen, t));
                    c.feed.request(&url);
                }
                _ => {}
            }
        }
        // Datei voll oder Platte voll: speichern, was da ist
        if end {
            if slot.is_some() { self.lapse_save() } else { self.cam_rec_stop() }
        }
    }
    /// Zeitraffer eines Auftrags ohne Nachfrage in den gewählten Ordner legen
    fn lapse_save(&mut self) {
        let Some(r) = self.probe.camv.rec.take() else { return };
        let (tmp, n) = match r.stop() {
            Ok(x) => x,
            Err(e) => return self.log(self.tx.tv("cam.recFailed", &[("e", e)])),
        };
        let to = std::path::PathBuf::from(self.probe.cam["lapseDir"].as_str().unwrap_or("")).join(crate::camrec::file_name(true));
        // nie eine vorhandene Datei überschreiben
        let done = !to.exists() && (std::fs::rename(&tmp, &to).is_ok() || std::fs::copy(&tmp, &to).is_ok_and(|_| std::fs::remove_file(&tmp).is_ok()));
        if done {
            self.log(self.tx.tv("cam.lapseSaved", &[("n", n.to_string()), ("s", secs_text(n)), ("p", to.display().to_string())]));
        } else {
            self.log(self.tx.tv("cam.lapseKept", &[("p", tmp.display().to_string())]));
        }
    }
    /// Programmende: den Zeitraffer eines Auftrags noch speichern
    pub(crate) fn lapse_exit(&mut self) {
        if self.probe.camv.auto.slot.is_some() {
            self.lapse_save();
        }
    }
    /// Einstellungen unter dem Kamerabild
    fn lapse_controls(&mut self, ui: &mut egui::Ui) {
        let busy = self.probe.camv.rec.is_some();
        let mut on = truthy(&self.probe.cam, "lapse");
        let mut save = false;
        let r = ui.add_enabled(!busy, egui::Checkbox::new(&mut on, self.tx.t("cam.lapse"))).on_hover_text(self.tx.t("cam.lapseTip"));
        if r.changed() {
            self.probe.cam["lapse"] = json!(on);
            save = true;
        }
        if on {
            let mut every = crate::lapse::every(&self.probe.cam);
            ui.horizontal(|ui| {
                ui.label(self.tx.t("cam.lapseEvery"));
                let d = egui::DragValue::new(&mut every).range(crate::lapse::EVERY[0]..=crate::lapse::EVERY[1]).speed(0.2).max_decimals(0).suffix(" s");
                if ui.add_enabled(!busy, d).changed() {
                    self.probe.cam["lapseEvery"] = json!(every.round());
                    save = true;
                }
            });
            small_text(ui, self.tx.tv("cam.lapseLen", &[("s", format!("{:.0}", crate::lapse::video_secs(3600.0, every)))]), MUTED);
            let mut auto = truthy(&self.probe.cam, "lapseJob");
            if ui.checkbox(&mut auto, self.tx.t("cam.lapseJob")).on_hover_text(self.tx.t("cam.lapseJobTip")).changed() {
                if auto && self.probe.cam["lapseDir"].as_str().unwrap_or("").is_empty() {
                    auto = self.lapse_folder();
                }
                self.probe.cam["lapseJob"] = json!(auto);
                save = true;
            }
            if auto {
                let dir = self.probe.cam["lapseDir"].as_str().unwrap_or("").to_string();
                ui.horizontal(|ui| {
                    if ui.button(self.tx.t("cam.lapseDir")).clicked() && self.lapse_folder() {
                        save = true;
                    }
                    ui.add(egui::Label::new(RichText::new(&dir).font(theme::font(9.6, W::Regular)).color(MUTED)).truncate()).on_hover_text(&dir);
                });
            }
        }
        if save {
            self.camv_save();
        }
    }
    /// Ordner wählen; false = abgebrochen
    fn lapse_folder(&mut self) -> bool {
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("cam.lapseDir")).pick_folder() else { return false };
        self.probe.cam["lapseDir"] = json!(p.display().to_string());
        true
    }
    /// Aufnahme beenden, Datei speichern lassen (Pfad aus dem Dialog unverändert)
    fn cam_rec_stop(&mut self) {
        let Some(r) = self.probe.camv.rec.take() else { return };
        let lapse = r.beat.is_some();
        let (tmp, _) = match r.stop() {
            Ok(x) => x,
            Err(e) => return self.log(format!("{} {e}", self.tx.t("log.error"))),
        };
        let pick = crate::filedlg::FileDialog::new().set_title(self.tx.t("cam.video")).add_filter("AVI (MJPEG)", &["avi"]).set_file_name(crate::camrec::file_name(lapse)).save_file();
        let Some(p) = pick else {
            let _ = std::fs::remove_file(&tmp);
            return;
        };
        let res = std::fs::rename(&tmp, &p).or_else(|_| std::fs::copy(&tmp, &p).map(|_| ()));
        let _ = std::fs::remove_file(&tmp);
        match res {
            Ok(()) => self.log(self.tx.tv("cam.saved", &[("p", p.display().to_string())])),
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }

    /// Textur zum neuesten Bild des Feeds
    fn cam_texture(&mut self, ctx: &egui::Context) -> Option<(TextureHandle, usize, usize)> {
        let c = &mut self.probe.camv;
        let f = c.feed.frame.clone()?;
        if c.tex.as_ref().is_none_or(|t| t.0 != c.feed.gen) {
            let img = egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba);
            c.tex = Some((c.feed.gen, ctx.load_texture("nat-cam-live", img, TextureOptions::LINEAR)));
        }
        c.tex.as_ref().map(|t| (t.1.clone(), f.w, f.h))
    }

    /// Bild, Fadenkreuz und Knöpfe im Abschnitt „Kamera-Nullpunkt“ (probetab.rs)
    pub(crate) fn cam_picture(&mut self, ui: &mut egui::Ui) {
        let small = |ui: &mut egui::Ui, t: String, c: Color32| {
            ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.6, W::Regular)).color(c)).wrap());
        };
        self.probe.camv.shown = Some(std::time::Instant::now());
        self.cam_source_choice(ui);
        if let Some(id) = self.cam_usb_id() {
            return self.cam_picture_body(ui, Some(id));
        }
        if self.probe.cam.get("source").and_then(Value::as_str) == Some("device") {
            small(ui, self.tx.t("cam.pickSource"), MUTED);
            return;
        }
        // Adresse der IP-Kamera
        let url_now = self.probe.cam.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        let buf = self.probe.camv.url.get_or_insert_with(|| url_now.clone());
        let mut apply = false;
        ui.horizontal(|ui| {
            let r = ui.add(crate::theme::line(buf).hint_text("http://…").desired_width(ui.available_width() - 40.0));
            let r = r.on_hover_text(self.tx.t("cam.urlTip"));
            apply |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            apply |= ui.button("OK").clicked();
        });
        if apply {
            let v = self.probe.camv.url.clone().unwrap_or_default().trim().to_string();
            self.probe.cam["source"] = json!("ip");
            self.probe.cam["url"] = json!(v);
            self.camv_save();
            self.probe.camv.feed.reset();
            self.probe.camv.tex = None;
            let s = if v.is_empty() { self.tx.t("cam.ipHint") } else { self.cam_calib_text() };
            self.probe.camv.status = Some((s, false));
        }
        if !self.cam_is_ip() {
            small(ui, self.tx.t("cam.ipHint"), MUTED);
            return;
        }
        self.cam_picture_body(ui, None);
    }

    /// Auswahl der Quelle (fill_sources in camtech.rs): USB-Kameras der Liste, dann „IP-Kamera (Adresse) …“
    fn cam_source_choice(&mut self, ui: &mut egui::Ui) {
        if self.probe.camv.usb_list.is_none() {
            self.probe.camv.usb_list = Some(crate::usbcam::list());
        }
        let list = match &self.probe.camv.usb_list {
            Some(Ok(l)) => l.clone(),
            _ => Vec::new(),
        };
        let src = self.probe.cam.get("source").and_then(Value::as_str).unwrap_or("").to_string();
        let cur_id = self.cam_usb_id().unwrap_or_default();
        let name_of = |i: usize, c: &crate::usbcam::CamInfo, tx: &crate::texts::Texts| {
            if c.name.trim().is_empty() {
                tx.tv("cam.cameraN", &[("n", (i + 1).to_string())])
            } else {
                c.name.clone()
            }
        };
        let shown = if src == "ip" {
            self.tx.t("cam.ipCam")
        } else if let Some((i, c)) = list.iter().enumerate().find(|(_, c)| src == "device" && c.id == cur_id) {
            name_of(i, c, &self.tx)
        } else if src == "device" && !cur_id.is_empty() {
            self.probe.cam.get("natUsbName").and_then(Value::as_str).unwrap_or(&cur_id).to_string()
        } else {
            self.tx.t("cam.choose")
        };
        let mut pick: Option<Option<(String, String)>> = None;
        let mut rescan = false;
        ui.horizontal(|ui| {
            let r = crate::rpsect::combo("nat-cam-src").selected_text(crate::rpsect::combo_text(shown)).width(ui.available_width() - 40.0).show_ui(ui, |ui| {
                for (i, c) in list.iter().enumerate() {
                    if ui.selectable_label(src == "device" && c.id == cur_id, name_of(i, c, &self.tx)).clicked() {
                        pick = Some(Some((c.id.clone(), c.name.clone())));
                    }
                }
                if ui.selectable_label(src == "ip", self.tx.t("cam.ipCam")).clicked() {
                    pick = Some(None);
                }
            });
            r.response.on_hover_text(self.tx.t("cam.srcTip"));
            rescan = ui.button("↻").on_hover_text(self.tx.t("cam.choose")).clicked();
        });
        if rescan {
            self.probe.camv.usb_list = Some(crate::usbcam::list());
        }
        match &self.probe.camv.usb_list {
            Some(Err(e)) => {
                let t = self.cam_usb_err_text(e);
                small_text(ui, t, WARNING);
            }
            Some(Ok(l)) if l.is_empty() && src == "device" => small_text(ui, self.tx.t("cam.err.notFound"), WARNING),
            _ => {}
        }
        let Some(pick) = pick else { return };
        let c = &mut self.probe.camv;
        c.feed.stop_usb();
        c.feed.reset();
        c.tex = None;
        c.under = Default::default();
        c.status = None;
        match pick {
            Some((id, name)) => {
                self.probe.cam["source"] = json!("device");
                self.probe.cam["natUsb"] = json!(id);
                self.probe.cam["natUsbName"] = json!(name);
                c.feed.start_usb(&id);
            }
            None => self.probe.cam["source"] = json!("ip"),
        }
        self.camv_save();
    }

    /// Knöpfe, Bild, Fadenkreuz (IP-Kamera: `usb` = None)
    fn cam_picture_body(&mut self, ui: &mut egui::Ui, usb: Option<String>) {
        let small = |ui: &mut egui::Ui, t: String, c: Color32| small_text(ui, t, c);
        let vw = crate::camcalc::view(&self.probe.cam);
        let url = self.cam_url();
        // live alle 900 ms, sonst ein Standbild (↻ holt ein neues); USB: läuft, bis eine andere Quelle gewählt wird
        let recording = self.probe.camv.rec.is_some();
        let lapse = truthy(&self.probe.cam, "lapse");
        if usb.is_some() {
            self.cam_keep_feed(vw.live || recording);
        } else {
            self.probe.camv.feed.tick(&url, vw.live);
            if vw.live {
                ui.ctx().request_repaint_after(Duration::from_millis(camcore::LIVE_MS));
            }
        }
        // Knopfleiste
        let mut act = "";
        let busy = self.probe.camv.feed.busy();
        let can_photo = (usb.is_some() || !vw.photo_disabled) && self.probe.camv.feed.frame.is_some();
        let (tx, icons) = (&self.tx, &mut self.icons);
        ui.horizontal_wrapped(|ui| {
            let mut ib = |ui: &mut egui::Ui, icon: &str, on: bool, enabled: bool, tip: String| {
                theme::icon_button(ui, icons, theme::Look::Cmd, Slot::Flow(vec2(26.0, 24.0)), icon, 15.0, on, enabled, None).on_hover_text(tip).clicked()
            };
            if ib(ui, "refresh", false, !busy, tx.t("cam.refreshTip")) {
                act = "refresh";
            }
            if ib(ui, "rotateRight", vw.rot, true, tx.t("cam.rotTip")) {
                act = "rot";
            }
            if ib(ui, "mirrorH", vw.mir, true, tx.t("cam.mirTip")) {
                act = "mir";
            }
            if ib(ui, "camera", false, can_photo, format!("{} – {}", tx.t("cam.photo"), tx.t("cam.photoTip"))) {
                act = "photo";
            }
            // Foto gleich als Vorlage: nachzeichnen, Kanten finden, gravieren, Relief (Wahl wie beim Öffnen eines Bildes)
            if ib(ui, "image", false, can_photo, format!("{} – {}", tx.t("cam.use"), tx.t("cam.useTip"))) {
                act = "use";
            }
            let rec_tip = if recording { tx.t("cam.recStop") } else { format!("{} – {}", tx.t("cam.rec"), tx.t("cam.recTip")) };
            if ib(ui, if recording { "stop" } else { "record" }, recording, recording || ((usb.is_some() || lapse) && can_photo), rec_tip) {
                act = "rec";
            }
            if ib(ui, "target", vw.xh, true, format!("{} – {}", tx.t("camz.xh"), tx.t("camz.xhTip"))) {
                act = "xh";
            }
            if ui.add(egui::Button::new(tx.t(if vw.live { "cam.live" } else { "cam.still" })).selected(vw.live)).on_hover_text(tx.t("cam.liveTip")).clicked() {
                act = "live";
            }
            if ui.button(format!("{} …", tx.t("cam.align"))).on_hover_text(tx.t("cam.alignTip")).clicked() {
                act = "align";
            }
            if ui.button(tx.t("mat.btn")).on_hover_text(tx.t("mat.btnTip")).clicked() {
                act = "mat";
            }
        });
        match act {
            "live" | "rot" | "mir" | "xh" => {
                let k = match act {
                    "live" => "live",
                    "rot" => "rot180",
                    "mir" => "mirror",
                    _ => "xh",
                };
                let on = truthy(&self.probe.cam, k);
                self.probe.cam[k] = json!(!on);
                if k == "xh" && on {
                    self.probe.camv.adjusting = false;
                }
                self.camv_save();
            }
            "refresh" => self.probe.camv.feed.request(&url),
            "photo" => self.cam_photo(),
            "use" => self.cam_use(),
            "align" => self.cam_align_open(),
            "rec" => self.cam_rec_toggle(),
            "mat" => self.mat_open(),
            _ => {}
        }
        self.cam_under_controls(ui);
        // Bild
        let w = ui.available_width();
        let tex = self.cam_texture(ui.ctx());
        let ar = tex.as_ref().map_or(4.0 / 3.0, |t| t.1 as f32 / t.2 as f32);
        let h = (w / ar).clamp(80.0, 420.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6, Color32::BLACK);
        let (rot, mir) = (truthy(&self.probe.cam, "rot180"), truthy(&self.probe.cam, "mirror"));
        match &tex {
            Some((t, iw, ih)) => {
                let (rx, ry, rw, rh) = co::fitted_rect(w as f64, h as f64, *iw as f64, *ih as f64);
                let img = Rect::from_min_size(rect.min + vec2(rx as f32, ry as f32), vec2(rw as f32, rh as f32));
                // wie angezeigt: 180° = in X und Y gespiegelt, dazu ggf. noch in X
                let fx = rot != mir;
                let uv = Rect::from_min_max(pos2(if fx { 1.0 } else { 0.0 }, if rot { 1.0 } else { 0.0 }), pos2(if fx { 0.0 } else { 1.0 }, if rot { 0.0 } else { 1.0 }));
                p.image(t.id(), img, uv, Color32::WHITE);
                if vw.xh {
                    let (cx, cy) = (co::clamp_centre(self.probe.cam.get("xhX")), co::clamp_centre(self.probe.cam.get("xhY")));
                    let (px, py) = co::crosshair_to_pixel(cx, cy, w as f64, h as f64, *iw as f64, *ih as f64, rot, mir);
                    let c = rect.min + vec2(px as f32, py as f32);
                    for (col, wd) in [(Color32::from_black_alpha(160), 3.0), (Color32::from_rgb(255, 60, 60), 1.2)] {
                        p.line_segment([pos2(rect.min.x, c.y), pos2(rect.max.x, c.y)], Stroke::new(wd, col));
                        p.line_segment([pos2(c.x, rect.min.y), pos2(c.x, rect.max.y)], Stroke::new(wd, col));
                        p.circle_stroke(c, 7.0, Stroke::new(wd, col));
                    }
                    // Mitte verschieben: Klick oder Ziehen ins Bild
                    if self.probe.camv.adjusting && (resp.clicked() || resp.dragged()) {
                        if let Some(at) = resp.interact_pointer_pos() {
                            let (nx, ny) = co::pixel_to_crosshair((at.x - rect.min.x) as f64, (at.y - rect.min.y) as f64, w as f64, h as f64, *iw as f64, *ih as f64, rot, mir);
                            self.cam_set_centre(nx, ny);
                        }
                    }
                }
            }
            None => {
                let t = if self.probe.camv.feed.busy() { self.tx.t("cam.starting") } else { self.tx.t("cam.noImage") };
                p.text(rect.center(), Align2::CENTER_CENTER, t, theme::font(10.0, W::Regular), MUTED);
            }
        }
        if let Some(r) = &self.probe.camv.rec {
            let at = rect.min + vec2(10.0, 10.0);
            let g = p.layout_no_wrap(if r.beat.is_some() { format!("⏺ {}", self.tx.tv("cam.lapseNow", &[("n", r.shots.to_string()), ("s", secs_text(r.shots))])) } else { crate::camrec::clock(r.secs()) }, theme::font(10.5, W::Semi), Color32::WHITE);
            p.rect_filled(egui::Rect::from_min_size(at - vec2(4.0, 2.0), g.size() + vec2(8.0, 4.0)), 4, Color32::from_rgb(200, 40, 40));
            p.galley(at, g, Color32::WHITE);
        }
        if let Some(e) = self.probe.camv.feed.err.clone() {
            let t = if usb.is_some() { self.cam_usb_err_text(&e) } else { self.cam_err_text(&e) };
            small(ui, t, WARNING);
        } else if let Some((s, warn)) = self.probe.camv.status.clone() {
            small(ui, s, if warn { WARNING } else { MUTED });
        } else {
            small(ui, self.cam_calib_text(), MUTED);
        }
        self.lapse_controls(ui);
        if vw.xh {
            ui.horizontal(|ui| {
                let on = self.probe.camv.adjusting;
                if ui.add(egui::Button::new(format!("⊕ {}", self.tx.t("camz.adjust"))).selected(on)).on_hover_text(self.tx.t("camz.adjustTip")).clicked() {
                    self.probe.camv.adjusting = !on;
                }
                if ui.button("↺").on_hover_text(self.tx.t("camz.resetTip")).clicked() {
                    self.cam_set_centre(0.0, 0.0);
                }
            });
            if self.probe.camv.adjusting {
                small(ui, self.tx.t("camz.adjustHint"), MUTED);
            }
        }
    }

    fn cam_set_centre(&mut self, x: f64, y: f64) {
        let c = &mut self.probe.cam;
        if co::clamp_centre(c.get("xhX")) == x && co::clamp_centre(c.get("xhY")) == y && c.get("xhX").is_some() {
            return;
        }
        c["xhX"] = json!(x);
        c["xhY"] = json!(y);
        self.camv_save();
        // der gemessene Offset gehört zur alten Mitte
        if self.probe.off.0.is_some() && self.probe.off.1.is_some() {
            self.probe.camv.status = Some((self.tx.t("camz.remeasure"), true));
        }
    }

    /// Kamerabild ohne Speichern gleich in die Wahl „Was soll mit dem Bild geschehen?“
    fn cam_use(&mut self) {
        let Some(f) = self.probe.camv.feed.frame.clone() else { return self.probe.camv.status = Some((self.tx.t("cam.noImage"), true)) };
        let iso = crate::project::now_iso();
        let ext = if f.jpeg.is_empty() { "png" } else { "jpg" };
        let name = format!("kamera-{}-{}.{ext}", &iso[..10], iso[11..19].replace(':', ""));
        let bytes = if f.jpeg.is_empty() { png_as_shown(&f, truthy(&self.probe.cam, "rot180"), truthy(&self.probe.cam, "mirror")) } else { Ok(f.jpeg.clone()) };
        match bytes {
            Ok(b) => self.import_image(name, b),
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }

    fn cam_photo(&mut self) {
        let Some(f) = self.probe.camv.feed.frame.clone() else { return self.probe.camv.status = Some((self.tx.t("cam.noImage"), true)) };
        let iso = crate::project::now_iso();
        let stamp = format!("{}-{}", &iso[..10], iso[11..19].replace(':', ""));
        // IP-Kamera: das JPEG wie geliefert; USB-Kamera: PNG wie angezeigt (gedreht/gespiegelt), wie take_photo in camtech.rs
        let ext = if f.jpeg.is_empty() { "png" } else { "jpg" };
        let name = format!("cnc-craft-foto-{stamp}.{ext}");
        let Some(p) = crate::filedlg::FileDialog::new().set_title(self.tx.t("cam.photo")).set_file_name(&name).add_filter(ext.to_uppercase(), &[ext]).save_file() else { return };
        let bytes = if f.jpeg.is_empty() { png_as_shown(&f, truthy(&self.probe.cam, "rot180"), truthy(&self.probe.cam, "mirror")) } else { Ok(f.jpeg.clone()) };
        match bytes.and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())) {
            Ok(()) => self.log(self.tx.tv("cam.saved", &[("p", p.display().to_string())])),
            Err(e) => self.log(format!("{} {e}", self.tx.t("log.error"))),
        }
    }

    // ------------------------------------------------------------------ Offset messen (camzerow.rs)

    /// Knopf „Offset messen“ und die Schritte; `why` = Sperrgrund (zero_block_reason)
    pub(crate) fn cam_measure(&mut self, ui: &mut egui::Ui, why: &str, driving: bool) {
        let open = self.probe.camv.meas.is_some();
        let r = ui.add_enabled(!driving && (open || why.is_empty()), egui::Button::new(self.tx.t("camz.measure")).selected(open));
        if r.on_hover_text(self.tx.t("camz.measureTip")).clicked() {
            self.probe.camv.meas = if open { None } else { Some(Meas { step: 1, mark: [0.0; 2], target: String::new(), result: (0.0, 0.0) }) };
        }
        let Some(m) = &self.probe.camv.meas else { return };
        let (step, result) = (m.step, m.result);
        let text = match step {
            1 => self.tx.t("camz.w1"),
            2 => self.tx.t("camz.w2"),
            _ => self.tx.tv("camz.w3", &[("x", signed(result.0)), ("y", signed(result.1))]),
        };
        ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.6, W::Regular)).color(TEXT)).wrap());
        let mut next = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let label = self.tx.t(match step {
                1 => "camz.w1btn",
                2 => "camz.w2btn",
                _ => "camz.w3ok",
            });
            next = ui.add_enabled(step == 3 || why.is_empty(), egui::Button::new(label)).clicked();
            cancel = ui.button(self.tx.t("camz.cancel")).clicked();
        });
        if cancel {
            self.probe.camv.meas = None;
            return;
        }
        if !next {
            return;
        }
        if step == 3 {
            self.probe.off = (Some(result.0), Some(result.1));
            self.probe.cam["offX"] = json!(result.0);
            self.probe.cam["offY"] = json!(result.1);
            self.camv_save();
            self.log(self.tx.tv("camz.log.saved", &[("x", signed(result.0)), ("y", signed(result.1))]));
            self.probe.camv.meas = None;
            return;
        }
        if !why.is_empty() {
            return;
        }
        let pos = self.link.watch.snap().mpos;
        let target = self.link.target.clone();
        let Some(m) = self.probe.camv.meas.as_mut() else { return };
        if step == 1 {
            m.mark = [pos[0], pos[1]];
            m.target = target;
            m.step = 2;
        } else {
            let (ox, oy) = co::measure_offset(&m.mark, &pos);
            if !co::measure_is_plausible(ox, oy) {
                self.probe.camv.status = Some((self.tx.t("camz.wTooSmall"), true));
                return;
            }
            m.result = (ox, oy);
            m.step = 3;
        }
    }

    // ------------------------------------------------------------------ Ausrichten (camalign.rs)

    pub(crate) fn cam_align_open(&mut self) {
        let bed = (self.project.bed[0], self.project.bed[1]);
        let st = crate::settings::Settings::load();
        let marks = st.json(KEY_MARK);
        let laser_mode = self.project.bed_mode(self.project.active) == "laser";
        let Start { k1, laser, laser_pts, manual_pts, clicks, mark } = camcore::start(&self.probe.cam, bed, laser_mode, marks.as_ref());
        let pt_bufs = manual_pts.map(|p| [js_num(p[0]), js_num(p[1])]);
        let c = &mut self.probe.camv;
        let want = Some(c.feed.gen);
        let url = crate::camcalc::norm_url(&self.probe.cam.get("url").and_then(Value::as_str).unwrap_or("").to_string());
        c.feed.request(&url);
        c.align = Some(Align {
            frame: None,
            want,
            step: 1,
            k1,
            grid: true,
            laser,
            mark,
            laser_pts,
            manual_pts,
            pt_bufs,
            clicks,
            dragging: -1,
            bed,
            rot180: truthy(&self.probe.cam, "rot180"),
            mirror: truthy(&self.probe.cam, "mirror"),
            tex: None,
            ask_burn: false,
            msg: None,
        });
    }

    fn cam_align_window(&mut self, ctx: &egui::Context) {
        if self.probe.camv.align.is_none() {
            return;
        }
        let mut open = true;
        let mut act = "";
        crate::theme::window(format!("{}", self.tx.t("camw.title")))
            .id(egui::Id::unique("nat-cam-align"))
            .open(&mut open)
            .collapsible(false)
            .default_size(vec2(980.0, 600.0))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    let side = 280.0;
                    let pw = (ui.available_width() - side - 12.0).max(300.0);
                    let ph = (ui.available_height().max(420.0)).min(640.0);
                    ui.allocate_ui(vec2(pw, ph), |ui| self.cam_align_view(ui, pw, ph));
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        act = self.cam_align_side(ui);
                    });
                });
            });
        if !open || act == "close" {
            self.probe.camv.align = None;
        }
        if act == "save" {
            self.cam_align_save();
        }
        self.cam_burn_dialog(ctx);
    }

    /// Bild des Assistenten (draw in camalign.rs)
    fn cam_align_view(&mut self, ui: &mut egui::Ui, pw: f32, ph: f32) {
        let (area, resp) = ui.allocate_exact_size(vec2(pw, ph), Sense::click_and_drag());
        let p = ui.painter_at(area);
        p.rect_filled(area, 6, Color32::from_rgb(0x16, 0x16, 0x1c));
        let loading = self.tx.t("camw.loading");
        let no_img = self.tx.t("camw.noImage");
        let Some(a) = self.probe.camv.align.as_mut() else { return };
        let Some(f) = a.frame.clone() else {
            let t = if a.want.is_some() { loading } else { no_img };
            p.text(area.center(), Align2::CENTER_CENTER, t, theme::font(11.0, W::Regular), MUTED);
            return;
        };
        let pts = if a.laser { a.laser_pts } else { a.manual_pts };
        let h = if a.step == 3 { camcore::current_h(&pts, &a.clicks) } else { None };
        if a.step == 3 && h.is_none() {
            return;
        }
        // Schlüssel des gerechneten Bilds: neu nur bei Änderungen
        let key = format!("{:p}|{}|{}|{}|{}|{:?}", Arc::as_ptr(&f), a.step == 3, a.k1, a.rot180, a.mirror, h);
        if a.tex.as_ref().is_none_or(|t| t.0 != key) {
            let (ow, oh) = if a.step == 3 { camcore::bed_out(a.bed.0, a.bed.1) } else { camcore::lens_out(f.w, f.h) };
            let o = Warp { bed: a.step == 3, k1: a.k1, rot180: a.rot180, mirror: a.mirror, h: h.unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]), bed_w: a.bed.0, bed_h: a.bed.1, out_w: ow, out_h: oh };
            let px = camcore::warp_image(&f, &o);
            let img = egui::ColorImage::from_rgba_unmultiplied([o.out_w.max(1), o.out_h.max(1)], &px);
            a.tex = Some((key, ui.ctx().load_texture("nat-cam-align", img, TextureOptions::LINEAR)));
        }
        let Some((_, tex)) = &a.tex else { return };
        let ar = if a.step == 3 { (a.bed.0 / a.bed.1) as f32 } else { (f.w as f64 / f.h as f64) as f32 };
        let r = fit_rect(area.shrink(8.0), ar);
        p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let far = f.w as f64 / f.h as f64;
        let to_uv = |q: egui::Pos2| [((q.x - r.min.x) / r.width()) as f64, ((q.y - r.min.y) / r.height()) as f64];
        if a.step < 3 {
            if a.step == 1 && a.grid {
                let s = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 220, 255, 140));
                for i in 1..8 {
                    let x = r.min.x + r.width() * i as f32 / 8.0;
                    p.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], s);
                }
                for i in 1..6 {
                    let y = r.min.y + r.height() * i as f32 / 6.0;
                    p.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], s);
                }
            }
            if a.step == 2 {
                // Klicken setzt den nächsten Punkt, Ziehen verschiebt einen (wie pointer_down/move/up)
                if resp.drag_started() || resp.clicked() {
                    a.dragging = -1;
                    if let Some(q) = resp.interact_pointer_pos().filter(|q| r.contains(*q)) {
                        let [u, v] = to_uv(q);
                        let hh = camcore::hit(&a.clicks, far, u, v, r.width() as f64, r.height() as f64);
                        if hh >= 0 {
                            a.dragging = hh;
                        } else {
                            let n = camcore::next_index(&a.clicks);
                            if n >= 0 {
                                a.clicks[n as usize] = Some(cm::to_norm(u, v, far));
                                a.dragging = n;
                            }
                        }
                    }
                }
                if resp.dragged() && a.dragging >= 0 {
                    if let Some(q) = resp.interact_pointer_pos().filter(|q| r.contains(*q)) {
                        let [u, v] = to_uv(q);
                        a.clicks[a.dragging as usize] = Some(cm::to_norm(u, v, far));
                    }
                }
                if resp.drag_stopped() || resp.clicked() {
                    a.dragging = -1;
                }
                let n = camcore::next_index(&a.clicks);
                for (i, c) in a.clicks.iter().enumerate() {
                    let Some(c) = c else { continue };
                    let [u, v] = cm::from_norm(c[0], c[1], far);
                    marker(&p, pos2(r.min.x + u as f32 * r.width(), r.min.y + v as f32 * r.height()), i + 1, i as i32 == n, Color32::from_rgb(0xff, 0xb5, 0x47));
                }
                // Lupe: 4-fach um den Zeiger
                if let Some(q) = resp.hover_pos().filter(|q| r.contains(*q)) {
                    let (size, zoom) = (140.0, 4.0);
                    let s = size / zoom / 2.0;
                    let [u, v] = to_uv(q);
                    let (du, dv) = (s / r.width(), s / r.height());
                    let mut lx = q.x + 24.0;
                    let mut ly = q.y - size - 12.0;
                    if lx + size > area.max.x {
                        lx = q.x - size - 24.0;
                    }
                    if ly < area.min.y {
                        ly = q.y + 24.0;
                    }
                    let lr = Rect::from_min_size(pos2(lx, ly), vec2(size, size));
                    p.rect_filled(lr, 0, Color32::BLACK);
                    p.image(tex.id(), lr, Rect::from_min_max(pos2(u as f32 - du, v as f32 - dv), pos2(u as f32 + du, v as f32 + dv)), Color32::WHITE);
                    p.line_segment([pos2(lr.center().x, lr.min.y), pos2(lr.center().x, lr.max.y)], Stroke::new(1.0, Color32::WHITE));
                    p.line_segment([pos2(lr.min.x, lr.center().y), pos2(lr.max.x, lr.center().y)], Stroke::new(1.0, Color32::WHITE));
                    p.rect_stroke(lr, 0, Stroke::new(1.0, BORDER), StrokeKind::Outside);
                }
            }
        } else {
            // 50-mm-Raster, Rand und Sollpunkte
            let (bw, bh) = a.bed;
            let sx = |x: f64| r.min.x + (x / bw) as f32 * r.width();
            let sy = |y: f64| r.max.y - (y / bh) as f32 * r.height();
            let s = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 220, 255, 115));
            let mut x = 50.0;
            while x < bw {
                p.line_segment([pos2(sx(x), r.min.y), pos2(sx(x), r.max.y)], s);
                x += 50.0;
            }
            let mut y = 50.0;
            while y < bh {
                p.line_segment([pos2(r.min.x, sy(y)), pos2(r.max.x, sy(y))], s);
                y += 50.0;
            }
            p.rect_stroke(r.shrink(1.0), 0, Stroke::new(2.0, Color32::from_rgb(0xff, 0x4d, 0x4d)), StrokeKind::Inside);
            for (i, [x, y]) in pts.iter().enumerate() {
                marker(&p, pos2(sx(*x), sy(*y)), i + 1, false, SUCCESS);
            }
        }
    }

    /// Seitenleiste (body in camalign.rs); gibt "save" / "close" zurück
    fn cam_align_side(&mut self, ui: &mut egui::Ui) -> &'static str {
        let tx = &self.tx;
        let small = |ui: &mut egui::Ui, t: String, c: Color32| {
            ui.add(egui::Label::new(RichText::new(t).font(theme::font(9.6, W::Regular)).color(c)).wrap());
        };
        let laser_mode = self.project.bed_mode(self.project.active) == "laser";
        let (connected, running) = (self.link.connected(), self.link.has_job());
        let url = self.cam_url();
        let msg = self.probe.camv.align.as_ref().and_then(|a| a.msg.clone()).map(|e| self.cam_err_text(&e));
        let c = &mut self.probe.camv;
        let Some(a) = c.align.as_mut() else { return "" };
        ui.horizontal(|ui| {
            for (n, k) in [(1u8, "camw.s1"), (2, "camw.s2"), (3, "camw.s3")] {
                let t = RichText::new(format!("{n} · {}", tx.t(k))).font(theme::font(9.8, if a.step == n { W::Bold } else { W::Regular }));
                ui.label(if a.step == n { t.color(TEXT) } else { t.color(MUTED) });
            }
        });
        ui.separator();
        let mut grab = false;
        if a.step == 1 {
            small(ui, tx.t("camw.s1Text"), TEXT);
            ui.horizontal(|ui| {
                ui.label(tx.t("camw.k1"));
                let mut k = a.k1;
                if ui.add(egui::Slider::new(&mut k, -0.6..=0.4).step_by(0.005).fixed_decimals(3)).changed() {
                    a.k1 = k;
                    a.clicks = [None; 4];
                }
            });
            ui.horizontal(|ui| {
                if ui.button(tx.t("camw.k1Reset")).clicked() {
                    a.k1 = 0.0;
                    a.clicks = [None; 4];
                }
                ui.checkbox(&mut a.grid, tx.t("camw.grid"));
            });
            grab = ui.button(tx.t("camw.newImage")).clicked();
            small(ui, tx.t("camw.s1Hint"), MUTED);
        } else if a.step == 2 {
            let n = camcore::next_index(&a.clicks);
            ui.radio_value(&mut a.laser, true, tx.t("camw.mLaser"));
            ui.radio_value(&mut a.laser, false, tx.t("camw.mManual"));
            if a.laser {
                small(ui, tx.t("camw.laserText"), TEXT);
                egui::Grid::new("nat-cw-mark").num_columns(3).show(ui, |ui| {
                    for (i, (k, unit)) in [("laser.power", "%"), ("laser.speed", "mm/min"), ("camw.size", "mm")].iter().enumerate() {
                        ui.label(tx.t(k));
                        ui.add(crate::theme::line(&mut a.mark[i]).desired_width(60.0));
                        ui.label(*unit);
                        ui.end_row();
                    }
                });
                let laser_ok = laser_mode && connected && !running;
                if ui.add_enabled(laser_ok, egui::Button::new(tx.t("camw.burn"))).clicked() {
                    a.ask_burn = true;
                }
                if !laser_ok {
                    let w = if !laser_mode {
                        "camw.needLaserMode"
                    } else if running {
                        "camw.jobRunning"
                    } else {
                        "camw.needConnect"
                    };
                    small(ui, tx.t(w), WARNING);
                }
            } else {
                small(ui, tx.t("camw.manualText"), TEXT);
            }
            egui::Grid::new("nat-cw-pts").num_columns(4).show(ui, |ui| {
                for i in 0..4 {
                    let col = if i as i32 == n { TEXT } else { MUTED };
                    ui.label(RichText::new(format!("{} {}", i + 1, tx.t(&format!("camw.corner.{i}")))).color(col));
                    if a.laser {
                        ui.label(format!("X {} · Y {}", js_num(a.laser_pts[i][0]), js_num(a.laser_pts[i][1])));
                        ui.label("");
                    } else {
                        for k in 0..2 {
                            let r = ui.add(crate::theme::line(&mut a.pt_bufs[i][k]).desired_width(52.0));
                            if r.lost_focus() || r.changed() {
                                let v = crate::rpanel::parse_float(&a.pt_bufs[i][k]);
                                a.manual_pts[i][k] = if v.is_nan() { 0.0 } else { v };
                            }
                        }
                    }
                    ui.label(if a.clicks[i].is_some() { RichText::new("✓").color(SUCCESS) } else { RichText::new("") });
                    ui.end_row();
                }
            });
            let pts = if a.laser { a.laser_pts } else { a.manual_pts };
            let hint = if n >= 0 {
                let q = pts[n as usize];
                tx.tv("camw.clickNext", &[("n", (n + 1).to_string()), ("name", tx.t(&format!("camw.corner.{n}"))), ("x", js_num(q[0])), ("y", js_num(q[1]))])
            } else {
                tx.t("camw.allSet")
            };
            small(ui, hint, MUTED);
            ui.horizontal(|ui| {
                grab = ui.button(tx.t("camw.newImage")).clicked();
                if ui.button(format!("↺ {}", tx.t("camw.resetPts"))).clicked() {
                    a.clicks = [None; 4];
                }
            });
        } else {
            let pts = if a.laser { a.laser_pts } else { a.manual_pts };
            small(ui, tx.t("camw.s3Text"), TEXT);
            if camcore::current_h(&pts, &a.clicks).is_none() {
                small(ui, tx.t("camw.badPoints"), WARNING);
            }
            small(ui, tx.t("camw.s3Hint"), MUTED);
        }
        if let Some(m) = msg {
            small(ui, m, WARNING);
        }
        if grab {
            a.want = Some(c.feed.gen);
            c.feed.request(&url);
        }
        ui.add_space(8.0);
        let mut out = "";
        ui.horizontal(|ui| {
            if a.step > 1 && ui.button(format!("← {}", tx.t("camw.back"))).clicked() {
                a.step = a.step.max(2) - 1;
            }
            let has = a.frame.is_some();
            let pts = if a.laser { a.laser_pts } else { a.manual_pts };
            let (label, enabled) = match a.step {
                1 => (format!("{} →", tx.t("camw.next")), has),
                2 => (format!("{} →", tx.t("camw.check")), has && camcore::next_index(&a.clicks) < 0),
                _ => (format!("✓ {}", tx.t("camw.save")), camcore::current_h(&pts, &a.clicks).is_some()),
            };
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                match a.step {
                    1 => a.step = 2,
                    2 => {
                        if camcore::points_ok(&pts, &a.clicks) {
                            a.step = 3;
                        } else {
                            a.msg = None;
                            out = "bad";
                        }
                    }
                    _ => out = "save",
                }
            }
            if ui.button(tx.t("dlg.cancel")).clicked() {
                out = "close";
            }
        });
        if out == "bad" {
            self.log(self.tx.t("camw.badPoints"));
            if let Some(a) = self.probe.camv.align.as_mut() {
                a.msg = None;
            }
            self.probe.camv.status = Some((self.tx.t("camw.badPoints"), true));
            return "";
        }
        if let Some((s, true)) = self.probe.camv.status.clone().filter(|s| s.0 == self.tx.t("camw.badPoints")) {
            small(ui, s, WARNING);
        }
        out
    }

    /// Speichern (next() Schritt 3 in camalign.rs): Ausrichtung und k1 in cnc_craft_camera
    fn cam_align_save(&mut self) {
        let Some(a) = self.probe.camv.align.as_ref() else { return };
        let Some(f) = a.frame.clone() else { return };
        let pts = if a.laser { a.laser_pts } else { a.manual_pts };
        match camcore::calib(&pts, &a.clicks, a.k1, f.w, f.h, &crate::project::now_iso()) {
            Ok(c) => {
                let k1 = a.k1;
                self.probe.cam["calib"] = c;
                self.probe.cam["k1"] = json!(k1);
                self.camv_save();
                self.probe.camv.status = Some((self.cam_calib_text(), false));
                self.log(self.tx.t("camw.saved"));
                self.probe.camv.align = None;
            }
            Err(k) => {
                self.probe.camv.status = Some((self.tx.t(k), true));
                self.log(self.tx.t(k));
            }
        }
    }

    /// Rückfrage „Kreuze lasern“ – danach liegt der G-Code als Job bereit (Start bleibt ein eigener Klick)
    fn cam_burn_dialog(&mut self, ctx: &egui::Context) {
        let Some(a) = self.probe.camv.align.as_ref().filter(|a| a.ask_burn) else { return };
        let (p, sp, sz) = (camcore::num_or(&a.mark[0], 8.0), camcore::num_or(&a.mark[1], 1500.0), camcore::num_or(&a.mark[2], 10.0));
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("nat-cam-burn")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.add(egui::Label::new(self.tx.tv("camw.burnConfirm", &[("p", js_num(p))])).wrap());
            ui.add(egui::Label::new(RichText::new(self.tx.t("nat.camw.burnLoad")).color(MUTED)).wrap());
            ui.horizontal(|ui| {
                if ui.button(self.tx.t("camw.burn")).clicked() {
                    answer = Some(true);
                }
                if ui.button(self.tx.t("dlg.cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(yes) = answer else { return };
        let laser_pts = a.laser_pts;
        if let Some(a) = self.probe.camv.align.as_mut() {
            a.ask_burn = false;
            a.mark = [js_num(p), js_num(sp), js_num(sz)];
        }
        // Werte merken (wie localStorage in camalign.rs)
        let jn = |v: f64| if v.is_finite() { json!(v) } else { Value::Null };
        let mut own = crate::natstore::Store::load();
        own.set(KEY_MARK, json!({ "power": jn(p), "speed": jn(sp), "size": jn(sz) }).to_string());
        if let Err(e) = own.save() {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
        if !yes {
            return;
        }
        // nur cameramath.rs schreibt den G-Code der Kreuze; ohne brauchbare Werte wird nichts geladen
        let st = crate::settings::Settings::load();
        let s_max = crate::gcode::laser_s_max(&st, &self.tx);
        let dynamic = crate::gcode::laser_dynamic(&st, &self.tx);
        let code = match dynamic {
            Some(d) if [p, sp, sz, s_max].iter().all(|v| v.is_finite()) => cm::mark_gcode(&laser_pts, p, sp, sz, s_max, d),
            _ => String::new(),
        };
        if code.trim().is_empty() {
            self.log(self.tx.t("camw.noRust"));
            return;
        }
        // erneut prüfen: Laser, verbunden, kein Job
        if self.project.bed_mode(self.project.active) != "laser" || !self.link.connected() || self.link.has_job() {
            return;
        }
        let name = self.tx.t("camw.jobName");
        if self.load_gcode_bytes(&name, code.as_bytes()) {
            self.log(self.tx.t("nat.camw.burnLoaded"));
        }
    }
}

/// Kreuz mit Kreis und Nummer (marker in camalign.rs)
fn marker(p: &egui::Painter, c: egui::Pos2, n: usize, active: bool, color: Color32) {
    let cross = |s: Stroke| {
        p.line_segment([c - vec2(14.0, 0.0), c + vec2(14.0, 0.0)], s);
        p.line_segment([c - vec2(0.0, 14.0), c + vec2(0.0, 14.0)], s);
    };
    cross(Stroke::new(4.0, Color32::from_black_alpha(178)));
    let col = if active { Color32::WHITE } else { color };
    cross(Stroke::new(2.0, col));
    p.circle_stroke(c, 9.0, Stroke::new(2.0, col));
    let f = theme::font(13.0, W::Bold);
    p.text(c + vec2(12.0, -9.0), Align2::LEFT_BOTTOM, n.to_string(), f.clone(), Color32::BLACK);
    p.text(c + vec2(11.0, -10.0), Align2::LEFT_BOTTOM, n.to_string(), f, col);
}

#[cfg(test)]
mod tests {
    use crate::texts::{Texts, LANGS};

    #[test]
    fn texts_exist_in_every_language() {
        let keys = [
            "cam.urlTip", "cam.err.unsupported", "cam.ipHint", "cam.live", "cam.still", "cam.liveTip", "cam.refreshTip", "cam.rotTip", "cam.mirTip",
            "cam.photo", "cam.photoTip", "cam.use", "cam.useTip", "cam.align", "cam.alignTip", "cam.starting", "cam.noImage", "cam.err.ip", "cam.notAligned", "cam.aligned",
            "cam.saved", "camz.xh", "camz.xhTip", "camz.adjust", "camz.adjustTip", "camz.adjustHint", "camz.resetTip", "camz.remeasure", "camz.measure",
            "camz.measureTip", "camz.w1", "camz.w1btn", "camz.w2", "camz.w2btn", "camz.w3", "camz.w3ok", "camz.wTooSmall", "camz.wAborted", "camz.log.saved",
            "camw.title", "camw.s1", "camw.s2", "camw.s3", "camw.back", "camw.next", "camw.check", "camw.save", "camw.loading", "camw.noImage",
            "camw.newImage", "camw.s1Text", "camw.s1Hint", "camw.k1", "camw.k1Reset", "camw.grid", "camw.mLaser", "camw.mManual", "camw.laserText",
            "camw.manualText", "camw.size", "camw.burn", "camw.burnConfirm", "camw.jobName", "camw.needLaserMode", "camw.needConnect", "camw.jobRunning",
            "camw.corner.0", "camw.corner.1", "camw.corner.2", "camw.corner.3", "camw.clickNext", "camw.allSet", "camw.resetPts", "camw.s3Text",
            "camw.s3Hint", "camw.badPoints", "camw.saved", "camw.noRust", "laser.power", "laser.speed", "dlg.cancel", "log.error",
            "nat.camw.burnLoad", "nat.camw.burnLoaded", "nat.cam.denied", "cam.ovl", "cam.ovlTip", "cam.opacity", "cam.needAlign",
            "cam.formatChanged", "cam.srcTip", "cam.choose", "cam.cameraN", "cam.ipCam", "cam.pickSource", "cam.err.busy", "cam.err.notFound",
            "cam.err.other",
        ];
        for (lang, _) in LANGS {
            let t = Texts::new(lang);
            for k in keys {
                assert!(t.has(k), "{lang}: {k}");
            }
        }
        for e in ["https-not-supported", "auth-not-supported", "bad-url", "no-jpeg", "no-answer"] {
            assert!(Texts::new("en").has(&format!("cam.ipErr.{e}")));
        }
    }
}
