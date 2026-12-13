//! EXTRAS-TAFEL im Probestück (linke Leiste → Extras): welche Einträge schon gehen und ihre Fenster.
//! Die Befehle heißen wie in der App (`data-cmd`, src-ui/edcmd.rs). Was es noch nicht gibt, bleibt grau.
use crate::settings::Settings;
use crate::{facewin, nameswin, shapelibwin, stripswin, App};
use eframe::egui;

/// Einträge der Extras-Tafel, die hier (nicht über `gens`) bedienbar sind
pub const WORKS: &[&str] = &["shapeLib", "surface", "strips", "dimNames"];

/// Zustand der Fenster
#[derive(Default)]
pub struct ExWin {
    shape_lib: Option<shapelibwin::SlWin>,
    face: Option<facewin::FaceWin>,
    strips: Option<stripswin::StripsWin>,
    names: Option<nameswin::NamesWin>,
}

impl App {
    /// Befehl aus der Extras-Tafel; `false` = nicht von hier
    pub(crate) fn extras_command(&mut self, name: &str) -> bool {
        match name {
            "shapeLib" => {
                let size = shapelibwin::saved_size(crate::settings::Settings::load().get(shapelibwin::KEY_SIZE).as_deref());
                self.ex.shape_lib = Some(shapelibwin::SlWin::new(size));
            }
            // Opferplatte planen: nur Fräse, das ganze Bett (surface in edcmd.rs)
            "surface" => {
                match facewin::open_spoil(&self.project, &Settings::load(), &self.tx) {
                    Ok(f) => self.ex.face = Some(facewin::FaceWin::new(f)),
                    Err(m) => self.log(m),
                }
            }
            // Verbindungsstege (open_strips_dialog in edcmd.rs)
            "strips" => {
                if self.project.shapes().is_empty() {
                    self.log(self.tx.t("nest.empty"));
                    return true;
                }
                let mode = self.project.bed_mode(self.project.active).to_string();
                let o = stripswin::options(&Settings::load(), &mode);
                self.ex.strips = Some(stripswin::StripsWin::new(o, &mode, self.ed.sel.len()));
            }
            "dimNames" => self.ex.names = Some(nameswin::NamesWin::new(Settings::load().get(nameswin::KEY).as_deref())),
            _ => return false,
        }
        true
    }

    /// Fenster der Extras (jedes Bild)
    pub(crate) fn extras_windows(&mut self, ctx: &egui::Context) {
        self.face_window(ctx);
        self.strips_window(ctx);
        if let Some(w) = self.ex.names.as_mut() {
            let (open, changed) = w.ui(ctx, &self.tx);
            if changed {
                let mut own = crate::natstore::Store::load();
                own.set(nameswin::KEY, nameswin::text(&w.list));
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
            }
            if !open {
                self.ex.names = None;
            }
        }
        if let Some(w) = self.ex.shape_lib.as_mut() {
            let (open, ins, keep) = w.ui(ctx, &self.tx, self.project.bed);
            if !open {
                self.ex.shape_lib = None;
            }
            if let Some(v) = keep {
                let mut s = crate::natstore::Store::load();
                s.set(shapelibwin::KEY_SIZE, crate::jsmath::js_num(v));
                let _ = s.save();
            }
            if let Some(i) = ins {
                match crate::import::import(&self.tx, &i.file, i.svg.as_bytes(), self.project.bed, &mut self.seed) {
                    Ok(out) => {
                        if !out.shapes.is_empty() {
                            self.ed.add(&mut self.project, out.shapes);
                            self.refresh(false);
                        }
                        for l in out.lines {
                            self.log(l);
                        }
                        let m = self.tx.tv("sl.inserted", &[("name", i.name), ("size", crate::jsmath::js_num(i.size))]);
                        self.log(m);
                    }
                    Err(e) => {
                        let m = format!("{} {}: {e}", self.tx.t("imp.error"), i.file);
                        self.log(m);
                    }
                }
            }
        }
    }
}

impl App {
    fn face_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.face.take() else { return };
        match w.ui(ctx, &self.tx) {
            facewin::Act::None => self.ex.face = Some(w),
            facewin::Act::Close => {}
            facewin::Act::Load => {
                // Drehrichtung wie spindleCode("M3"): erst beim Laden lesen
                let spindle = if Settings::load().get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
                let Some(g) = w.f.gcode(&self.tx, spindle) else { return self.ex.face = Some(w) };
                let mut own = crate::natstore::Store::load();
                own.set(facewin::KEY, w.f.stored());
                if let Err(e) = own.save() {
                    self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
                }
                let name = w.f.job_name(&self.tx);
                if self.load_text_job(&name, &g) {
                    self.log(w.f.loaded(&self.tx));
                } else {
                    self.ex.face = Some(w);
                }
            }
        }
    }
}

impl App {
    fn strips_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.strips.take() else { return };
        let (open, run) = w.ui(ctx, &self.tx);
        let mode = w.mode.clone();
        if open {
            self.ex.strips = Some(w);
        }
        let Some(o) = run else { return };
        let mut own = crate::natstore::Store::load();
        own.set(&stripswin::key(&mode), stripswin::stored(&o));
        if let Err(e) = own.save() {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        // gemerkt und wieder gelesen (geklemmt) wie strip_options
        let st = Settings::load();
        let o = stripswin::options(&st, &mode);
        let lib = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.libraries();
        let sheet = stripswin::sheet(&st, &mode, self.project.active, self.project.bed);
        let n = self.project.shapes().len();
        let mine: Vec<usize> = if self.ed.sel.is_empty() { (0..n).collect() } else { self.ed.sel.iter().copied().filter(|&i| i < n).collect() };
        let mut msgs = Vec::new();
        self.ed.change(&mut self.project, |all, _, _| {
            let env = stripswin::Env { mode: &mode, lib: &lib, sheet };
            msgs = stripswin::place(all, &lib.bed, &mine, &o, &env);
        });
        self.refresh(false);
        self.edit_log(msgs);
    }
}
