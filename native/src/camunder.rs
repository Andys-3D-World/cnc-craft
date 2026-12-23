//! KAMERABILD UNTER DER ZEICHNUNG (wie cameraOverlay.ts + render_overlay in src-ui/camtech.rs + draw_camera in
//! src-ui/images.rs): das neueste Kamerabild wird mit der gespeicherten Ausrichtung (Linse k1, Bett über H, Drehen,
//! Spiegeln) auf das Bett entzerrt – im eigenen Faden auf dem Prozessor (camcore::warp_image, dieselbe Rechnung wie der
//! Shader der App) – und als Textur ins Bett-Rechteck gelegt, unter Raster und Zeichnung, mit der eingestellten Deckkraft.
//! Live: jedes neue Bild der Kamera (IP alle 900 ms, USB laufend); sonst ein Standbild (↻ holt ein neues).
//! Fährt nichts an der Maschine.
use crate::camcore::{self, Frame, Warp};
use crate::theme::{self, W};
use crate::App;
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

type Done = (u64, Warp, Result<(usize, usize, Vec<u8>), &'static str>);

/// Zustand des Bilds auf dem Bett
#[derive(Default)]
pub struct Under {
    /// laufende Rechnung: Bild-Nummer, Entzerrung, Ergebnis
    job: Option<Receiver<Done>>,
    /// zuletzt gerechnet: Bild-Nummer und Entzerrung
    done: Option<(u64, Warp)>,
    tex: Option<TextureHandle>,
    /// letzte Meldung (nur einmal ins Protokoll)
    said: Option<&'static str>,
}

/// Entzerren im Hintergrund
fn spawn(gen: u64, f: Arc<Frame>, w: Warp) -> Receiver<Done> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let img = camcore::warp_image(&f, &w);
        let _ = tx.send((gen, w.clone(), Ok((w.out_w.max(1), w.out_h.max(1), img))));
    });
    rx
}

impl App {
    fn under_bed(&self) -> (f64, f64) {
        (self.project.bed[0], self.project.bed[1])
    }

    /// „Auf Arbeitsfläche“ an/aus (set_overlay in camtech.rs): ohne Ausrichtung Hinweis und Assistent statt An
    pub(crate) fn cam_set_overlay(&mut self, on: bool) {
        if on && !crate::camcalc::truthy(self.probe.cam.get("calib")) {
            self.log(self.tx.t("cam.needAlign"));
            self.cam_align_open();
            return;
        }
        self.probe.cam["overlay"] = json!(on);
        if self.probe.cam.get("opacity").is_none() {
            self.probe.cam["opacity"] = json!(0.85);
        }
        self.camv_save();
        if !on {
            self.probe.camv.under = Under::default();
        }
    }

    /// jedes Bild (vor dem Zeichnen des Betts): Bild holen, entzerren, Textur. None = kein Bild unter der Zeichnung
    pub(crate) fn cam_under(&mut self, ctx: &egui::Context) -> Option<(TextureId, f32)> {
        let cam = &self.probe.cam;
        if !crate::camcalc::truthy(cam.get("overlay")) || !crate::camcalc::truthy(cam.get("calib")) {
            if self.probe.camv.under.tex.is_some() || self.probe.camv.under.job.is_some() {
                self.probe.camv.under = Under::default();
            }
            return None;
        }
        let opacity = camcore::overlay_opacity(cam);
        let live = crate::camcalc::truthy(cam.get("live"));
        // Quelle weiterlaufen lassen (auch wenn der Abschnitt mit dem Kamerabild gerade nicht zu sehen ist)
        self.cam_keep_feed(live);
        let bed = self.under_bed();
        let u = &mut self.probe.camv.under;
        // fertige Rechnung abholen
        if let Some(rx) = &u.job {
            if let Ok((gen, w, r)) = rx.try_recv() {
                u.job = None;
                if let Ok((iw, ih, px)) = r {
                    let img = ColorImage::from_rgba_unmultiplied([iw, ih], &px);
                    match &mut u.tex {
                        Some(t) => t.set(img, TextureOptions::LINEAR),
                        None => u.tex = Some(ctx.load_texture("nat-cam-under", img, TextureOptions::LINEAR)),
                    }
                    ctx.request_repaint();
                }
                u.done = Some((gen, w));
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }
        // neues Bild oder andere Entzerrung (Bett, Drehen, Spiegeln, neue Ausrichtung) → neu rechnen
        let feed = &self.probe.camv.feed;
        let mut note = None;
        if u.job.is_none() {
            if let Some(f) = feed.frame.clone() {
                match camcore::overlay_warp(&self.probe.cam, bed, f.w, f.h) {
                    Ok(w) => {
                        u.said = None;
                        if u.done.as_ref().is_none_or(|(g, dw)| *g != feed.gen || *dw != w) {
                            u.job = Some(spawn(feed.gen, f, w));
                            ctx.request_repaint_after(Duration::from_millis(30));
                        }
                    }
                    Err(k) => {
                        // anderes Bildformat als beim Ausrichten: kein Bild, Hinweis (status in camtech.rs)
                        u.tex = None;
                        if u.said != Some(k) {
                            u.said = Some(k);
                            note = Some(k);
                        }
                    }
                }
            }
        }
        if let Some(k) = note {
            let t = self.tx.t(k);
            self.probe.camv.set_status(t, true);
        }
        self.probe.camv.under.tex.as_ref().map(|t| (t.id(), opacity))
    }

    /// Knopf „▦ Auf Arbeitsfläche“ und darunter die Deckkraft (cam-ovl-row in camw.rs: 10 … 100 %, Schritt 5)
    pub(crate) fn cam_under_controls(&mut self, ui: &mut egui::Ui) {
        let on = crate::camcalc::truthy(self.probe.cam.get("overlay"));
        let r = ui.add(egui::Button::new(self.tx.t("cam.ovl")).selected(on)).on_hover_ui(|ui| {
            ui.set_max_width(320.0);
            crate::emotext::label(ui, &self.tx.t("cam.ovlTip"), theme::font(12.0, W::Regular), theme::TEXT);
        });
        if r.clicked() {
            self.cam_set_overlay(!on);
        }
        if !on {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(self.tx.t("cam.opacity"));
            let mut pct = opacity_pct(&self.probe.cam);
            if !pct.is_finite() {
                pct = 85.0;
            }
            let s = ui.add(egui::Slider::new(&mut pct, 10.0..=100.0).step_by(5.0).suffix(" %"));
            if s.changed() {
                self.probe.cam["opacity"] = json!(pct / 100.0);
            }
            if s.drag_stopped() || s.changed() && !s.dragged() {
                self.camv_save();
            }
        });
    }
}

/// gespeicherter Wert → Zahl in Prozent (zum Anzeigen; wie view().opacity)
pub fn opacity_pct(cam: &Value) -> f64 {
    crate::camcalc::view(cam).opacity.parse::<f64>().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camcore::{bed_to_cam, overlay_opacity, overlay_size, overlay_warp, warp_image, P};

    fn calib_300x200() -> Value {
        let pts: [P; 4] = [[45.0, 30.0], [255.0, 30.0], [255.0, 170.0], [45.0, 170.0]];
        let clicks = [Some([-0.9, 0.7]), Some([0.95, 0.75]), Some([0.85, -0.6]), Some([-0.8, -0.7])];
        camcore::calib(&pts, &clicks, -0.1, 640, 480, "2026-12-14T10:00:00.000Z").unwrap()
    }

    #[test]
    fn size_and_opacity_like_render_overlay() {
        assert_eq!(overlay_size(400.0, 300.0), (1400, 1050));
        assert_eq!(overlay_size(300.0, 400.0), (1050, 1400));
        // sehr schmales Bett: kurze Seite mindestens 64
        assert_eq!(overlay_size(3000.0, 10.0), (1400, 64));
        assert_eq!(overlay_size(10.0, 3000.0), (64, 1400));
        assert_eq!(overlay_opacity(&json!({})), 0.85);
        assert_eq!(overlay_opacity(&json!({ "opacity": 0.4 })), 0.4);
        assert_eq!(overlay_opacity(&json!({ "opacity": "0.5" })), 0.5);
        assert_eq!(overlay_opacity(&json!({ "opacity": 0.01 })), 0.05);
        assert_eq!(overlay_opacity(&json!({ "opacity": 7 })), 1.0);
        assert_eq!(opacity_pct(&json!({ "opacity": 0.85 })), 85.0);
    }

    #[test]
    fn warp_from_the_saved_alignment() {
        let c = calib_300x200();
        // ohne Ausrichtung: Hinweis
        assert_eq!(overlay_warp(&json!({}), (300.0, 200.0), 640, 480), Err("cam.needAlign"));
        assert_eq!(overlay_warp(&json!({ "calib": null }), (300.0, 200.0), 640, 480), Err("cam.needAlign"));
        // anderes Seitenverhältnis (16:9 statt 4:3): passt nicht mehr
        let cam = json!({ "calib": c, "rot180": true, "mirror": false });
        assert_eq!(overlay_warp(&cam, (300.0, 200.0), 1280, 720), Err("cam.formatChanged"));
        // gleiches Verhältnis, andere Auflösung: geht (0,02 Spielraum wie die App)
        let w = overlay_warp(&cam, (300.0, 200.0), 1280, 960).unwrap();
        assert!(w.bed && w.rot180 && !w.mirror);
        assert_eq!((w.k1, w.bed_w, w.bed_h, w.out_w, w.out_h), (-0.1, 300.0, 200.0, 1400, 933));
        let h: Vec<f64> = c["H"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(w.h.to_vec(), h);
        // Text-Zahlen aus einer fremden Einstellungs-Datei wie Number()
        let cam = json!({ "calib": { "k1": "-0.2", "srcW": "640", "srcH": 480, "H": [1, 0, 0, 0, 1, 0, 0, 0, 1] } });
        let w = overlay_warp(&cam, (300.0, 200.0), 640, 480).unwrap();
        assert_eq!(w.k1, -0.2);
        // ohne Größe beim Ausrichten: NaN-Vergleich lässt es durch (wie die App)
        assert!(overlay_warp(&json!({ "calib": { "k1": 0 } }), (300.0, 200.0), 1, 9).is_ok());
    }

    #[test]
    fn the_burned_crosses_land_on_their_clicks() {
        // Kreuz bei (255, 170) mm wurde bei (0,85 | −0,6) normiert angeklickt: im Bild unter der Zeichnung liegt dort genau
        // der Bildpunkt der Kamera, an dem das Kreuz zu sehen war
        let c = calib_300x200();
        let w = overlay_warp(&json!({ "calib": c }), (300.0, 200.0), 640, 480).unwrap();
        let ar = 640.0 / 480.0;
        let got = bed_to_cam(255.0, 170.0, &w, ar).unwrap();
        let d = crate::cameramath::distort(0.85, -0.6, -0.1);
        let want = crate::cameramath::from_norm(d[0], d[1], ar);
        assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9, "{got:?} {want:?}");
        // und im fertigen Bild: Kamera mit einem hellen Fleck genau dort → heller Bildpunkt bei 255/300, 170/200
        let (fw, fh) = (640usize, 480usize);
        let mut rgba = vec![0u8; fw * fh * 4];
        let (px, py) = ((want[0] * fw as f64) as usize, (want[1] * fh as f64) as usize);
        for y in py.saturating_sub(4)..(py + 5).min(fh) {
            for x in px.saturating_sub(4)..(px + 5).min(fw) {
                rgba[(y * fw + x) * 4..(y * fw + x) * 4 + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let f = Frame { w: fw, h: fh, rgba, jpeg: vec![] };
        let small = Warp { out_w: 300, out_h: 200, ..w };
        let out = warp_image(&f, &small);
        // Ausgabe-Zeile 0 = oben = y 200 mm
        let (ox, oy) = (255usize, 200 - 170);
        let k = (oy * 300 + ox) * 4;
        assert!(out[k] > 200 && out[k + 3] > 200, "{:?}", &out[k..k + 4]);
        // weit weg davon: dunkel
        let k = (100 * 300 + 100) * 4;
        assert!(out[k] < 20);
    }
}
