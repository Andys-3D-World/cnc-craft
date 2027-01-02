//! SZENEN FÜR BILDER (Webseite, README, Handbuch): `CNC_NATIVE_SCENE=szene.json` baut beim Start eine Zeichnung auf und öffnet
//! das passende Fenster; `CNC_NATIVE_SHOT` (pagelook.rs) schreibt danach das Bild. So entstehen alle Bilder jederzeit neu
//! und immer gleich, ohne Maus und ohne fremde Dateien. Beispiele: tools/website/shots.py.
//!
//! Die Datei ist eine Liste von Schritten, je einer dieser Schlüssel:
//!  - `{"mode": "laser"}`                Maschinen-Art des Betts
//!  - `{"size": [980, 600]}`             Größe des Fensters
//!  - `{"tool": "add_shapes", "args": …}` ein Werkzeug aus mcptools.rs (nur Entwurf)
//!  - `{"gen": "gear", "set": …, "w": 110, "x": 25, "y": 95}`  Generator aufs Bett, Breite und linke untere Ecke in mm
//!  - `{"open": "boxgen", "set": …, "view3d": true, "opened": true, "explode": 0.4, "mat": "oak"}`  Fenster eines Generators,
//!    `"scroll": 600` rollt die Felder links nach unten
//!  - `{"bed": "mill"}` neues Bett dieser Art und dorthin, `{"bed": 1}` zurück zu Bett 1
//!  - `{"nodes": "mandalaSet"}`, `{"wiring": {"board": …, "comp": …}}`, `{"material": "slate"}`, `{"image": "bild.png"}` (`"insert": true`: ohne Fenster, `"scroll": 600`: Regler nach unten gerollt), `{"relief": "tiefe.tif"}` (Fenster Relief),
//!    `{"colors": "mug", "set": {"n": 5, "stacked": true, "apart": true}, "insert": true}` Bild farbig nachzeichnen,
//!    `{"cutOut": "bild.png", "cutTool": "lasso", "auto": true}` Bild freistellen,
//!    `{"liveAsk": true}` Frage nach dem Auftrag, ob verstellte Werte bleiben (livewin.rs),
//!    `{"photoLines": "bild.png", "set": {"kind": "single", "w": 120}, "insert": true}` Foto als Linien,
//!    `{"lathe": 0.7}` (3D, Stelle 0 … 1; mit `"flat": true` in 2D, `"down": 300` gerollt), `{"latheLib": "l5"}` (Bibliothek Drehbank, Werkzeug; "" = „Gängige Werkzeuge“), `{"menu": "edit"}` (oder "shapes"), `{"draw": "spiral"}` (Zeichenwerkzeug wählen), `{"manual": "boxkit", "scroll": 400}` (Seite des Handbuchs), `{"window": "cost"}` oder
//!    `"jobcheck"`,
//!    `{"none": true}` (nichts ausgewählt),
//!    `{"picker": "gens", "query": "bar", "group": "names", "cur": 1, "prefs": {"fav": ["gear"]}}` Auswahlfenster (picker.rs; "tools" = Extras,
//!    Gruppe auch "fav" oder "recent")
//!  - `{"byLaser": [2, 3], "step": 2, "panel": [1, 1], "sim": true}` Fräsen + Laser: Formen für den Laser, gezeigter Schritt,
//!    Reiter rechts (Seite, Unter-Reiter), Simulation
//!  - `{"laserView": [[1, {"hidden": true}], [2, {"locked": true, "opacity": 40}]]}` Auge, Schloss und Deckkraft der Laser-Ebenen (Nummer ab 0)
//!  - `{"pcb": ["ordner/F_Cu.gbr", …], "set": {"side": "both"}, "show": 1, "scroll": 400, "insert": true}` Platine fräsen: Dateien,
//!    Werte, gezeigte Seite; `insert` fügt gleich ein
//!  - `{"act": "x:toMachine", "wait": false}` ein Befehl der Suche; `wait`: false = nicht auf lange Rechnungen warten
//!  - `{"panel": [2, 2], "scroll": 900}` nur der Reiter rechts, 900 nach unten gerollt
//!  - `{"tab": "Schild", "new": true, "dirty": true}` Name des offenen Projekts, `new` = in einem weiteren Reiter
//!  - `{"cut": [true, 0.5]}` Schnittansicht der Simulation (quer zu X?, Stelle 0 … 1), `{"camera": true}` Kamera-Feld,
//!    `{"curve": {"on": true, "kind": "dome", "dia": 90}}` gewölbtes Teil,
//!    `{"jobList": [{"id": 1, "name": "Schild", "want": 3, "done": 1}]}` Auftragsliste (Reiter Auftrag dazu mit `panel`)
//!
//! Hier wird nie verbunden, gesendet oder gestartet.
use crate::App;
use eframe::egui;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static MENU: AtomicBool = AtomicBool::new(false);
static SHAPES: AtomicBool = AtomicBool::new(false);
static PANEL: AtomicU32 = AtomicU32::new(0);

/// so weit soll der Reiter rechts nach unten rollen (Szene `panel`), nur in einem Bild
pub fn panel_scroll() -> Option<f32> {
    Some(PANEL.swap(0, Ordering::Relaxed)).filter(|&v| v > 0).map(|v| v as f32)
}

/// Menü „Bearbeiten“ einmal aufklappen (Szene `menu`)
pub fn menu(ctx: &egui::Context, r: &egui::Response) {
    once(&MENU, ctx, r);
}
/// Liste der Formen links einmal aufklappen (Szene `menu` = "shapes")
pub fn shapes(ctx: &egui::Context, r: &egui::Response) {
    once(&SHAPES, ctx, r);
}
fn once(on: &AtomicBool, ctx: &egui::Context, r: &egui::Response) {
    if on.swap(false, Ordering::Relaxed) {
        egui::Popup::open_id(ctx, egui::Popup::default_response_id(r));
    }
}

impl App {
    pub(crate) fn look_scene(&mut self, ctx: &egui::Context) {
        let Some(p) = std::env::var_os("CNC_NATIVE_SCENE") else { return };
        let steps = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Vec<Value>>(&t).map_err(|e| e.to_string()));
        // wie im Programm vor dem ersten Bild: Die Ebenen stehen schon im Projekt, ein Foto kommt auf „Gravieren“
        self.lib_sync();
        match steps {
            Ok(l) => {
                for s in l {
                    if let Err(e) = self.look_step(ctx, &s) {
                        eprintln!("scene {s}: {e}");
                    }
                    // „wait“: false zeigt das Wartefenster einer langen Rechnung (bgjob.rs)
                    if s["wait"] != false {
                        self.look_wait();
                    }
                }
            }
            Err(e) => eprintln!("scene: {e}"),
        }
        self.st.log.clear();
        self.refresh(true);
    }

    fn look_step(&mut self, ctx: &egui::Context, s: &Value) -> Result<(), String> {
        let text = |k: &str| s[k].as_str();
        if let Some(m) = text("mode") {
            self.set_machine_mode(m);
        } else if let Some(v) = s["tabLine"].as_array().map(|a| a.iter().filter_map(Value::as_f64).map(|v| v * crate::project::MM_TO_PX).collect::<Vec<_>>()).filter(|v| v.len() == 4) {
            crate::tabtool::set_on(true);
            self.tab_line([v[0], v[1]], [v[2], v[3]], 1.0);
        } else if let Some(l) = s["laserView"].as_array() {
            let list: Vec<Value> = l.iter().filter_map(|x| Some(json!({ "id": self.rp_layers().0.get(x[0].as_u64()? as usize)?["id"], "hidden": x[1]["hidden"], "locked": x[1]["locked"], "opacity": x[1]["opacity"] }))).collect();
            self.project.data.insert(crate::laserview::KEY.into(), list.into());
        } else if let Some(t) = text("tool") {
            self.mcp_call(t, &s["args"])?;
        } else if let Some(a) = text("act") {
            self.run_action(ctx, a);
        } else if let Some(g) = text("gen") {
            self.mcp_call("run_generator", &json!({ "generator": g, "settings": s["set"] }))?;
            let ids: Vec<Value> = self.ed.selected(&self.project).iter().map(|x| x["id"].clone()).collect();
            let mut a = json!({ "ids": ids });
            for (k, to) in [("w", "width"), ("x", "x"), ("y", "y")] {
                if s[k].is_number() {
                    a[to] = s[k].clone();
                }
            }
            self.mcp_call("change_shapes", &a)?;
        } else if let Some(g) = text("open") {
            self.command(g);
            self.warp_look(&s["set"]);
            self.gens.look(s);
            self.gear.look(&s["set"], s["view3d"].as_bool() == Some(true));
        } else if let Some(id) = text("manual") {
            self.handbook_open_at(ctx, id);
            self.a2.hb.down = s["scroll"].as_f64().map(|y| y as f32);
        } else if let Some(m) = text("bed") {
            let i = self.project.add_bed();
            self.bed_switch(i);
            self.set_machine_mode(m);
        } else if let Some(n) = s["bed"].as_u64() {
            self.bed_switch((n as usize).saturating_sub(1).min(self.project.beds.len() - 1));
        } else if let Some(t) = text("nodes") {
            self.mcp_call("run_node_graph", &json!({ "template": t, "only_check": true }))?;
            self.ng_open();
            self.ng_look(t);
        } else if s["wiring"].is_object() {
            let st = crate::settings::Settings::load();
            let mut w = crate::setuptab::Wiring::load(&st);
            for (k, f) in [("board", &mut w.board), ("comp", &mut w.comp), ("level", &mut w.level)] {
                if let Some(v) = s["wiring"][k].as_str() {
                    *f = v.into();
                }
            }
            self.st.page = crate::shell::Page::Setup;
            self.setup.look_wiring(w);
        } else if let (Some(w), Some(h)) = (s["size"][0].as_f64(), s["size"][1].as_f64()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w as f32, h as f32)));
        } else if s["picker"].is_string() {
            self.pick.look(s);
        } else if text("window") == Some("cost") {
            self.cost_open();
        } else if text("window") == Some("jobcheck") {
            self.check_design(false);
        } else if text("window") == Some("sdcard") {
            self.sd_scene(s["set"].as_str().unwrap_or("list"));
        } else if text("window") == Some("layers") {
            self.layers_scene(&s["set"]);
        } else if text("window") == Some("panelplan") {
            self.panel_scene(&s["set"]);
        } else if s["pcb"].is_array() {
            self.pcb_scene(s);
        } else if text("window") == Some("reliefmix") {
            self.mix_scene(&s["set"]);
        } else if let Some(m) = text("material") {
            self.mat_set(m);
        } else if let Some(f) = text("image") {
            let b = std::fs::read(f).map_err(|e| e.to_string())?;
            self.insert_engrave_image(ctx, "landscape.png", &b);
            if s["insert"] == true {
                // nur aufs Bett, ohne das Fenster „Bildgravur“
                self.iw.eng = None;
            } else if let Some(w) = &mut self.iw.eng {
                w.down = s["scroll"].as_f64().map(|y| y as f32);
            }
        } else if s["pickImage"] == true {
            // die Wahl „Was soll mit dem Bild geschehen?“
            self.import_image("logo.png".into(), crate::samplewin::png("mug"));
        } else if let Some(f) = text("colors") {
            // Bild farbig nachzeichnen; "sample" = eigenes Beispielbild
            let b = if f == "mug" { crate::samplewin::png("mug") } else { std::fs::read(f).map_err(|e| e.to_string())? };
            self.open_colors("logo.png".into(), &b);
            if let Some(w) = &mut self.iw.colors {
                w.look(&s["set"]);
            }
            if s["insert"] == true {
                self.insert_colors();
            }
        } else if let Some(f) = text("photoLines") {
            let b = if f == "mug" { crate::samplewin::png("mug") } else { std::fs::read(f).map_err(|e| e.to_string())? };
            self.open_photo_lines("photo.png".into(), &b);
            if let Some(w) = &mut self.iw.lines {
                w.look(&s["set"]);
            }
            if s["insert"] == true {
                self.insert_photo_lines();
            }
        } else if s["liveAsk"] == true {
            self.live_look();
        } else if let Some(f) = text("cutOut") {
            let b = if f == "mug" { crate::samplewin::png("mug") } else { std::fs::read(f).map_err(|e| e.to_string())? };
            self.open_cut_out("photo.png".into(), std::sync::Arc::new(b), crate::cutoutwin::To::Choose);
            if let Some(w) = &mut self.iw.cut {
                w.look(text("cutTool").unwrap_or("wand"), s["auto"] == true);
            }
        } else if let Some(f) = text("relief") {
            let d = crate::depthimg::read(&std::fs::read(f).map_err(|e| e.to_string())?).map_err(|e| e.text(&self.tx))?;
            let name = f.rsplit(['/', '\\']).next().unwrap_or(f);
            self.iw.relief = Some(crate::reliefwin::ReliefWin::from_image(name.into(), d));
        } else if let Some(at) = s["lathe"].as_f64() {
            self.lathe_open();
            self.lathe.look(at, s["flat"] != true, s["down"].as_f64().map(|y| y as f32));
        } else if !s["latheLib"].is_null() {
            self.st.page = crate::shell::Page::Library;
            self.lib.look_lathe(s["latheLib"].as_str());
        } else if let Some(l) = s["byLaser"].as_array() {
            self.ed.sel = l.iter().filter_map(Value::as_u64).map(|i| i as usize).collect();
            self.rp_change(|shapes, sel, _| {
                crate::laserstep::mark(shapes, sel, true);
            });
            self.project.set_laser_step(s["step"] == 2);
            if let (Some(a), Some(b)) = (s["panel"][0].as_u64(), s["panel"][1].as_u64()) {
                self.st.rp_tab = (a as usize).min(2);
                self.st.rp_sub[self.st.rp_tab] = (b as usize).min(2);
            }
            if s["sim"] == true {
                self.look_simulate();
            }
        } else if let (Some(a), Some(b)) = (s["panel"][0].as_u64(), s["panel"][1].as_u64()) {
            self.st.rp_tab = (a as usize).min(2);
            self.st.rp_sub[self.st.rp_tab] = (b as usize).min(3);
            PANEL.store(s["scroll"].as_u64().unwrap_or(0) as u32, Ordering::Relaxed);
        } else if let (Some(x), Some(at)) = (s["cut"][0].as_bool(), s["cut"][1].as_f64()) {
            self.sim.section = Some(crate::simcut::Section { x, at });
        } else if let Some(n) = text("tab") {
            if s["new"] == true {
                self.tab_add();
            }
            self.safe.p.suggested = Some(format!("{n}.cncc").into());
            self.safe.p.dirty = s["dirty"] == true;
        } else if s["curve"].is_object() {
            let i = self.project.active;
            self.project.set_bed_field(i, crate::curvewin::KEY, Some(s["curve"].clone()));
        } else if s["camera"] == true {
            self.a2.camera = true;
        } else if s["jobList"].is_array() {
            self.look_joblist(&s["jobList"]);
        } else if let Some(m) = text("menu") {
            if m == "shapes" { &SHAPES } else { &MENU }.store(true, Ordering::Relaxed);
        } else if let Some(t) = text("draw").and_then(crate::edit::Tool::from_name) {
            self.st.shape_tool = t;
            self.set_tool(t);
        } else if s["none"].is_boolean() {
            self.ed.sel.clear();
        } else {
            return Err("unknown step".into());
        }
        Ok(())
    }
}
