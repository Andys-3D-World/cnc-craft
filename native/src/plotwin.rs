//! PLOTTER im Probestück – der Plotter-Bereich im Reiter „Auftrag“ wie in der App (Felder src-ui/plotw.rs, Ablauf
//! src-ui/plotph.rs, Senden src-ui/pltsend.rs + plotter_send in core/src/lib.rs), der Stift im Reiter „Objekt“ und
//! die Vorschau auf der Zeichenfläche (Messerweg orange, Stift oben gestrichelt).
//!
//! Die Datei rechnet plotter.rs (unverändert eingebunden), den Auftrag plotset.rs (ebenso). Einstellungen stehen in der
//! Datei des Probestücks (natstore.rs), die der App wird nur gelesen.
//!
//! SENDEN an einen Schneideplotter (bewegt eine Maschine, NICHT an einem echten Plotter ausprobiert): nur HPGL, nur nach
//! dem Knopf UND „Ja“ in der Rückfrage, nichts startet von selbst. „Stopp“ (hier und in der Job-Leiste) beendet das
//! Senden nach dem laufenden kleinen Stück, dann geht nur noch `PU;` (Messer hoch) hinaus – was der Plotter schon im
//! eigenen Speicher hat, schneidet er noch (Pause-Taste am Plotter). Ein Anschluss, an dem die Maschine hängt, wird
//! abgelehnt. Beim Schließen des Programms wird ein laufendes Senden gestoppt.
use crate::rpsect;
use crate::jobtext::js_string;
use crate::jsmath::{js_round, to_fixed};
use crate::lathewin::parse_float;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot};
use crate::{gcode::js_roundtrip, gcodeother, plotset, plotsend, plotter, App};
use eframe::egui::{self, vec2, Color32, RichText, Stroke};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const KEY: &str = "cnc_craft_plotter";
pub const SEND_KEY: &str = "cnc_craft_plotter_send";
pub const ONLY_SEL_KEY: &str = "cnc_craft_plotter_only_sel";
const BAUDS: [u32; 5] = [9600, 19200, 38400, 57600, 115200];
/// Fortschritt höchstens so oft (wie plotter_send der App)
const REPORT: Duration = Duration::from_millis(150);

/// Ende eines Sendens (Ereignis „plotter-send“ der App)
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Done,
    Stopped { pen_up: bool },
    Error(String),
}

/// Was der Sende-Faden meldet (sendState der App)
#[derive(Default, Debug)]
pub struct SendState {
    pub sending: bool,
    pub sent: usize,
    pub total: usize,
    pub waiting: bool,
    pub ends: Vec<End>,
}

/// Rechen-Ergebnis für die Vorschau und die Zeilen darunter
pub struct Shown {
    pub out: plotter::Output,
    /// Stand der Zeichenfläche dazu (View::version): Hat sich die Zeichnung geändert, zeigt die Vorschau alte Linien
    version: u64,
}

#[derive(Default)]
pub struct PlotWin {
    /// Einstellungen (plotterSettings), beim ersten Zeigen gelesen
    s: Option<Value>,
    send: Option<Value>,
    only_sel: Option<bool>,
    pub shown: Option<Shown>,
    /// Zeilen unter den Knöpfen, rot = Fehler
    result: Vec<String>,
    bad: bool,
    /// Text der Zahlen- und Textfelder, solange man tippt
    bufs: std::collections::HashMap<&'static str, String>,
    /// Anschlüsse (Wert, Text); None = noch nicht gesucht
    ports: Option<Vec<(String, String)>>,
    pub state: Arc<Mutex<SendState>>,
    /// offene Rückfrage vor dem Senden: Frage, HPGL-Text
    ask: Option<(String, String)>,
}

// ------------------------------------------------------------------ ohne Fenster (prüfbar)

/// Einstellungen ändern wie setPlotterSettings: alles zusammen neu aufräumen
pub fn merged(s: &Value, key: &str, v: Value) -> Value {
    let mut m = s.clone();
    m[key] = v;
    js_roundtrip(plotset::clean(&m))
}
/// Zahl aus einem Feld wie read() in plotw.rs: parseFloat mit Komma als Punkt; leer/ungültig = Vorgabe
pub fn field_num(raw: &str) -> Value {
    let v = parse_float(&raw.replacen(',', ".", 1));
    if v.is_finite() {
        js_roundtrip(json!(v))
    } else {
        Value::Null
    }
}
/// `fmtLenU(mm, d)` in Millimetern (das Probestück kennt kein Zoll)
pub fn len_u(mm: f64, d: usize) -> String {
    format!("{} mm", to_fixed(mm, d))
}
/// Zeilen unter den Knöpfen (calc in plotph.rs): Ergebnis, Stifte, Meldungen („⚠ “); rot, wenn nur Meldungen und kein Text
pub fn result_lines(out: &plotter::Output, images: usize, tx: &Texts) -> (Vec<String>, bool) {
    let st = &out.stats;
    let mut lines = vec![tx.tv("plt.result", &[("n", st.paths.to_string()), ("w", len_u(st.w, 1)), ("h", len_u(st.h, 1)), ("down", len_u(st.down_mm, 0))])];
    if st.pens.len() > 1 {
        let list: Vec<String> = st.pens.iter().map(u32::to_string).collect();
        lines.push(tx.tv("plt.pens", &[("list", list.join(", "))]));
    }
    let mut warns: Vec<String> = out.warnings.iter().map(|w| crate::jobtext::fill(&tx.raw(&w.key), &w.p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>())).collect();
    if images > 0 {
        warns.insert(0, tx.tv("plt.w.images", &[("n", images.to_string())]));
    }
    for w in &warns {
        lines.push(format!("⚠ {w}"));
    }
    let bad = !warns.is_empty() && out.text.as_deref().is_none_or(str::is_empty);
    (lines, bad)
}
/// Fehler des Sendens als Satz (error_text in pltsend.rs)
pub fn error_text(e: &str, tx: &Texts) -> String {
    for (part, key) in [
        ("already-connected", "plt.send.portUsed"),
        ("plotter-busy", "plt.send.busy"),
        ("usb-notfound", "plt.send.usbNotFound"),
        ("usb-access", "plt.send.usbAccess"),
        ("usb-busy", "plt.send.usbBusy"),
        ("usb-noprinter", "plt.send.usbNoPrinter"),
        ("takes no more data", "plt.send.usbStuck"),
    ] {
        if e.contains(part) {
            return tx.t(key);
        }
    }
    tx.tv("plt.send.error", &[("e", e.to_string())])
}
/// Satz zum Ende eines Sendens
pub fn end_text(e: &End, tx: &Texts) -> String {
    match e {
        End::Done => tx.t("plt.send.done"),
        End::Stopped { pen_up: true } => tx.t("plt.send.stopped"),
        End::Stopped { pen_up: false } => tx.t("plt.send.stoppedNoPu"),
        End::Error(e) => error_text(e, tx),
    }
}
/// Liste der Anschlüsse (fill_ports): „wählen“, USB-Drucker, serielle Ports, der gemerkte (auch wenn er fehlt).
/// Ein wieder eingesteckter USB-Plotter bekommt eine neue Adresse: gleiche VID:PID → neue Kennung (zweiter Wert)
pub fn port_list(want: &str, usb: &[plotsend::UsbPrinter], serial: &[crate::serial::PortEntry], tx: &Texts) -> (Vec<(String, String)>, Option<String>) {
    let mut out = vec![(String::new(), tx.t("plt.send.choosePort"))];
    for u in usb {
        let id = format!("{:04x}:{:04x}", u.vid, u.pid);
        out.push((u.id.clone(), tx.tv("plt.send.usb", &[("name", u.product.clone()), ("id", id)])));
    }
    for p in serial {
        let label = if p.chip.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.chip) };
        out.push((p.name.clone(), label));
    }
    let mut want = want.to_string();
    let mut moved = None;
    if plotsend::is_usb_id(&want) && !usb.iter().any(|u| u.id == want) {
        if let Some(u) = usb.iter().find(|u| want.starts_with(&format!("usb:{:04x}:{:04x}:", u.vid, u.pid))) {
            want = u.id.clone();
            moved = Some(want.clone());
        }
    }
    if !want.is_empty() && !serial.iter().any(|p| p.name == want) && !usb.iter().any(|u| u.id == want) {
        out.push((want.clone(), format!("{want} {}", tx.t("plt.send.missing"))));
    }
    (out, moved)
}

/// Senden in einem eigenen Faden (plotter_send der App, ohne Öffnen): meldet Fortschritt und Ende in `state`
pub fn spawn_send(mut dev: Box<dyn plotsend::PlotPort + Send>, text: String, flow: plotsend::Flow, state: Arc<Mutex<SendState>>, repaint: Arc<dyn Fn() + Send + Sync>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut last = Instant::now();
        let mut was_waiting = false;
        let mut report = |p: plotsend::Progress| {
            if p.waiting != was_waiting || last.elapsed() >= REPORT || p.sent == p.total {
                was_waiting = p.waiting;
                last = Instant::now();
                if let Ok(mut s) = state.lock() {
                    s.sent = p.sent;
                    s.total = p.total;
                    s.waiting = p.waiting;
                }
                repaint();
            }
        };
        let r = plotsend::send(&mut *dev, &text, flow, plotsend::stop_flag(), Duration::from_millis(10), &mut report);
        drop(dev);
        plotsend::end();
        let end = match r {
            Ok(plotsend::Outcome::Done) => End::Done,
            Ok(plotsend::Outcome::Stopped { pen_up }) => End::Stopped { pen_up },
            Err(e) => End::Error(e.to_string()),
        };
        if let Ok(mut s) = state.lock() {
            s.sending = false;
            s.waiting = false;
            s.ends.push(end);
        }
        repaint();
    })
}

/// Prüfen und den Anschluss belegen (plotter_send der App bis vor das Öffnen). Ok = (usb, Ablauf)
pub fn send_check(text: &str, send: &Value, machine_port: Option<&str>) -> Result<(bool, plotsend::Flow), String> {
    plotsend::check_hpgl(text)?;
    let port = send["port"].as_str().unwrap_or("");
    let flow = plotsend::Flow::parse(send["flow"].as_str().unwrap_or("software"))?;
    let usb = plotsend::is_usb_id(port);
    let flow = if usb { plotsend::Flow::None } else { flow };
    let baud = send["baud"].as_u64().unwrap_or(0);
    if !usb && !(1200..=921_600).contains(&baud) {
        return Err(format!("baud rate {baud}"));
    }
    if machine_port == Some(port) {
        return Err("already-connected".into());
    }
    Ok((usb, flow))
}

impl PlotWin {
    fn settings(&mut self) -> Value {
        self.s.get_or_insert_with(|| js_roundtrip(gcodeother::plotter_settings(&Settings::load()))).clone()
    }
    fn send_settings(&mut self) -> Value {
        self.send
            .get_or_insert_with(|| {
                let raw = Settings::load().get(SEND_KEY).and_then(|r| serde_json::from_str::<Value>(&r).ok()).unwrap_or(Value::Null);
                plotset::clean_send(&raw)
            })
            .clone()
    }
    fn only(&mut self) -> bool {
        *self.only_sel.get_or_insert_with(|| Settings::load().get(ONLY_SEL_KEY).as_deref() == Some("1"))
    }
    fn clear(&mut self) {
        self.shown = None;
        self.result.clear();
        self.bad = false;
    }
    pub fn sending(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.sending)
    }
}

fn store(key: &str, text: String) -> Result<(), String> {
    let mut own = crate::natstore::Store::load();
    own.set(key, text);
    own.save()
}

// ------------------------------------------------------------------ Fenster

impl App {
    fn plot_shapes(&mut self) -> Option<Vec<Value>> {
        if self.plot.only() {
            let sel: Vec<Value> = self.ed.selected(&self.project).into_iter().filter(|s| crate::drawlayers::made(s)).cloned().collect();
            return (!sel.is_empty()).then_some(sel);
        }
        Some(self.project.shapes().iter().filter(|s| crate::drawlayers::made(s)).cloned().collect())
    }

    /// Rust rechnen lassen (calc): Ergebnis-Zeilen, Vorschau; None = nichts (Grund steht in den Zeilen)
    fn plot_calc(&mut self) -> Option<plotter::Output> {
        let Some(shapes) = self.plot_shapes() else {
            self.plot.shown = None;
            self.plot.result = vec![self.tx.t("plt.noSel")];
            self.plot.bad = true;
            return None;
        };
        let st = Settings::load();
        let (job, images) = gcodeother::plotter_job(&shapes, self.project.bed, &st, &self.tx);
        let out = serde_json::from_value::<plotter::Job>(job).map_err(|e| e.to_string()).and_then(|j| plotter::generate(&j));
        let out = match out {
            Ok(o) => o,
            Err(e) => {
                self.plot.shown = None;
                self.plot.result = vec![self.tx.tv("plt.failed", &[("e", e)])];
                self.plot.bad = true;
                return None;
            }
        };
        let (mut lines, bad) = result_lines(&out, images, &self.tx);
        // Teile auf ausgeblendeten oder „nur Zeichnung“-Ebenen fehlen: hier genauso sagen wie bei den anderen Maschinen
        let left = crate::drawlayers::left_out(self.project.shapes());
        if left > 0 && !self.plot.only() {
            lines.push(format!("⚠ {}", self.tx.tv("nat.dl.leftOut", &[("n", left.to_string())])));
        }
        self.plot.result = lines;
        self.plot.bad = bad;
        self.plot.shown = Some(Shown { out: out.clone(), version: self.view.version() });
        Some(out)
    }

    /// erste eigene Meldung von plotter.rs (plotterWarnTexts[0])
    fn plot_first_warn(&self, out: &plotter::Output) -> Option<String> {
        out.warnings.first().map(|w| crate::jobtext::fill(&self.tx.raw(&w.key), &w.p.iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>()))
    }

    fn plot_save(&mut self) {
        let Some(out) = self.plot_calc() else { return };
        let Some(text) = out.text.clone().filter(|t| !t.is_empty()) else {
            let m = self.plot_first_warn(&out).unwrap_or_else(|| self.tx.t("gcw.noObjects"));
            self.log(plain(&m));
            return;
        };
        let plt = out.ext == "plt";
        let exts: &[&str] = if plt { &["plt", "hpgl"] } else { &["gcode", "nc"] };
        let mut d = crate::filedlg::FileDialog::new()
            .set_title(self.tx.t("plt.saveTitle"))
            .add_filter(self.tx.t(if plt { "plt.filterHpgl" } else { "plt.filterGcode" }), exts)
            .set_file_name(format!("cnc-craft.{}", out.ext));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("plt.saved", &[("p", p.display().to_string())]),
            Err(e) => format!("{} {e}", self.tx.t("log.error")),
        };
        self.log(msg);
    }

    fn plot_set(&mut self, key: &str, v: Value) {
        let s = self.plot.settings();
        let n = merged(&s, key, v);
        if n != s {
            if let Err(e) = store(KEY, serde_json::to_string(&n).unwrap_or_default()) {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            self.plot.s = Some(n);
        }
        // eine alte Vorschau zeigte den falschen Weg
        self.plot.clear();
    }
    fn plot_set_send(&mut self, key: &str, v: Value) {
        let mut s = self.plot.send_settings();
        s[key] = v;
        let n = plotset::clean_send(&s);
        if let Err(e) = store(SEND_KEY, serde_json::to_string(&n).unwrap_or_default()) {
            self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
        }
        self.plot.send = Some(n);
    }
    fn plot_ports(&mut self) {
        let want = js_string(&self.plot.send_settings()["port"]);
        let (list, moved) = port_list(&want, &plotsend::usb_printers(), &crate::mach::Link::ports(), &self.tx);
        if let Some(m) = moved {
            self.plot_set_send("port", json!(m));
        }
        self.plot.ports = Some(list);
    }

    /// Warum Senden gerade nicht geht (Schlüssel), None = geht (sendBlock)
    pub fn plot_send_block(&mut self) -> Option<String> {
        let format = self.plot.settings()["format"].clone();
        let port = self.plot.send_settings()["port"].clone();
        let o = json!({ "inApp": true, "sending": self.plot.sending(), "format": format, "port": port });
        plotset::send_block(&o).as_str().map(String::from)
    }
    /// Schneideplotter mit HPGL: die Job-Leiste zeigt „An Plotter senden“ statt „Zur Maschine“/Start/Pause (only-cut)
    pub fn plot_cut(&mut self) -> bool {
        self.project.bed_mode(self.project.active) == "plotter" && self.plot.settings()["format"] == "hpgl"
    }

    /// Knopf „Senden“: rechnen, nur HPGL, dann FRAGEN – gesendet wird erst nach „Ja“ (plot_send_ok)
    pub fn plot_send_click(&mut self) {
        if let Some(k) = self.plot_send_block() {
            self.log(self.tx.t(&k));
            return;
        }
        let Some(out) = self.plot_calc() else { return };
        let Some(text) = out.text.clone().filter(|t| !t.is_empty() && out.ext == "plt") else {
            let m = self.plot_first_warn(&out).unwrap_or_else(|| self.tx.t("plt.send.onlyHpgl"));
            self.log(plain(&m));
            return;
        };
        let port = js_string(&self.plot.send_settings()["port"]);
        let label = self.plot.ports.as_ref().and_then(|l| l.iter().find(|(v, _)| *v == port).map(|(_, l)| l.clone())).unwrap_or(port);
        let q = self.tx.tv("plt.send.ask", &[("port", label), ("w", len_u(out.stats.w, 1)), ("h", len_u(out.stats.h, 1))]);
        self.plot.ask = Some((q, text));
    }

    /// „Ja, senden“: Anschluss prüfen, öffnen, Faden starten
    fn plot_send_ok(&mut self, text: String, repaint: Arc<dyn Fn() + Send + Sync>) {
        if self.plot.sending() {
            self.log(self.tx.t("plt.send.busy"));
            return;
        }
        let send = self.plot.send_settings();
        let port = js_string(&send["port"]);
        if port.is_empty() {
            self.log(self.tx.t("plt.send.noPort"));
            return;
        }
        // belegt durch irgendeine verbundene Maschine (auch eine im Hintergrund)
        let machine = self.port_taken(&port).then(|| port.clone());
        let r = send_check(&text, &send, machine.as_deref()).and_then(|(usb, flow)| {
            plotsend::begin(&port)?;
            let dev: Result<Box<dyn plotsend::PlotPort + Send>, String> = if usb {
                plotsend::UsbPlot::open(&port, plotsend::stop_flag()).map(|d| Box::new(d) as Box<dyn plotsend::PlotPort + Send>)
            } else {
                plotsend::SerialPlot::open(&port, send["baud"].as_u64().unwrap_or(9600) as u32).map(|d| Box::new(d) as Box<dyn plotsend::PlotPort + Send>)
            };
            match dev {
                Ok(d) => Ok((d, flow)),
                Err(e) => {
                    plotsend::end();
                    Err(e)
                }
            }
        });
        match r {
            Ok((dev, flow)) => {
                let n = text.encode_utf16().count();
                if let Ok(mut s) = self.plot.state.lock() {
                    *s = SendState { sending: true, sent: 0, total: n, waiting: false, ends: vec![] };
                }
                spawn_send(dev, text, flow, self.plot.state.clone(), repaint);
                self.log(self.tx.tv("plt.send.started", &[("port", port), ("n", n.to_string())]));
            }
            Err(e) => {
                let m = error_text(&e, &self.tx);
                self.plot.result = vec![m.clone()];
                self.plot.bad = true;
                self.log(m);
            }
        }
    }

    /// Stopp: das Senden nach dem laufenden Stück beenden (danach nur `PU;`). Schadet nicht, wenn nichts gesendet wird
    pub fn plot_stop(&mut self) {
        let busy = plotsend::busy();
        plotsend::request_stop();
        if busy {
            self.log(self.tx.t("plt.send.stopping"));
        }
    }

    /// jedes Bild: Ende des Sendens melden, Rückfrage zeigen
    pub fn plot_frame(&mut self, ctx: &egui::Context) {
        let ends = self.plot.state.lock().map(|mut s| std::mem::take(&mut s.ends)).unwrap_or_default();
        for e in ends {
            self.log(end_text(&e, &self.tx));
        }
        let Some((q, text)) = self.plot.ask.clone() else { return };
        let (mut open, mut ok, mut cancel) = (true, false, false);
        crate::theme::window(self.tx.t("plt.send.askTitle"))
            .id(egui::Id::unique("nat-plot-ask"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(plain(&q));
                (cancel, ok) = crate::pagelook::footer_ask(ui, &self.tx.t("dlg.cancel"), &self.tx.t("plt.send.askOk"), false);
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if cancel || !open {
            self.plot.ask = None;
        } else if ok {
            self.plot.ask = None;
            let c = ctx.clone();
            self.plot_send_ok(text, Arc::new(move || c.request_repaint()));
        }
    }

    /// Vorschau auf der Zeichenfläche (plot_preview): oben gestrichelt blau, unten orange, Anfang als Punkt
    pub(crate) fn plot_overlay(&self, p: &egui::Painter, vr: egui::Rect) {
        let Some(sh) = self.plot.shown.as_ref().filter(|s| s.version == self.view.version()) else { return };
        if self.project.bed_mode(self.project.active) != "plotter" {
            return;
        }
        let scr = |q: &[f64; 2]| self.view.to_screen(vr, (q[0] * 2.0) as f32, (q[1] * 2.0) as f32);
        let up = Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 160, 255, 179));
        for ab in &sh.out.preview.up {
            p.extend(egui::Shape::dashed_line(&[scr(&ab[0]), scr(&ab[1])], up, 4.0, 4.0));
        }
        let orange = Color32::from_rgba_unmultiplied(255, 150, 40, 242);
        for l in &sh.out.preview.down {
            let pts: Vec<egui::Pos2> = l.iter().map(scr).collect();
            if pts.len() > 1 {
                p.add(egui::Shape::line(pts.clone(), Stroke::new(1.4, orange)));
            }
            if let Some(a) = pts.first() {
                p.circle_filled(*a, 2.5, orange);
            }
        }
    }

    /// Reiter „Objekt“ oben: Drehbank-Bereich (Drehbank) bzw. Stift der Auswahl (Stiftplotter)
    pub fn bed_panels(&mut self, ui: &mut egui::Ui) {
        match self.project.bed_mode(self.project.active) {
            "lathe" => self.lathe_panel(ui),
            "plotter" if !self.ed.sel.is_empty() && self.plot.settings()["kind"] == "pen" => {
                let t = self.tx.t("plt.penTitle");
                rpsect::show(ui, "plt.penTitle", &t, true, |ui| self.pen_body(ui));
            }
            _ => {}
        }
    }

    /// Stift der Auswahl (plt-pen-sec)
    fn pen_body(&mut self, ui: &mut egui::Ui) {
        let first = self.ed.selected(&self.project).first().map(|s| plotset::pen_of(s)).unwrap_or(1);
        let mut pick = None;
        rpsect::plain_row(ui, &self.tx.t("plt.pen"), &self.tx.t("plt.penTip"), |ui| {
            rpsect::combo("plt-pen").selected_text(rpsect::combo_text(first.to_string())).width(80.0).show_ui(ui, |ui| {
                for n in 1..=8u32 {
                    if ui.selectable_label(n == first, n.to_string()).clicked() {
                        pick = Some(n);
                    }
                }
            });
        });
        if let Some(n) = pick {
            // wie die App: nur die Eigenschaft setzen (kein Schritt im Verlauf), Vorschau weg
            let sel: Vec<usize> = self.ed.sel.iter().copied().collect();
            for i in sel {
                if let Some(s) = self.project.shapes_mut().get_mut(i) {
                    s["plotPen"] = json!(js_round(n as f64) as i64);
                }
            }
            self.plot.shown = None;
        }
    }

    /// Plotter-Bereich im Reiter „Auftrag“ (plotterSettings)
    pub fn plot_section(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("plt.title");
        rpsect::show(ui, "plt.title", &t, true, |ui| self.plot_body(ui));
    }

    fn plot_body(&mut self, ui: &mut egui::Ui) {
        let s = self.plot.settings();
        let tx = &self.tx;
        let mut sets: Vec<(&'static str, Value)> = vec![];
        let is = |k: &str, v: &str| s[k] == v;
        let row = |ui: &mut egui::Ui, label: &str, tip: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
            let t = if tip.is_empty() { String::new() } else { tx.t(tip) };
            rpsect::plain_row(ui, &tx.t(label), &t, |ui| add(ui));
        };
        let combo = |ui: &mut egui::Ui, id: &str, cur: &str, opts: &[(&str, String)]| -> Option<String> {
            let shown = opts.iter().find(|o| o.0 == cur).map(|o| o.1.clone()).unwrap_or_default();
            let mut out = None;
            rpsect::combo(("plt", id)).selected_text(rpsect::combo_text(shown)).width(130.0).show_ui(ui, |ui| {
                for (v, l) in opts {
                    if ui.selectable_label(*v == cur, l).clicked() && *v != cur {
                        out = Some(v.to_string());
                    }
                }
            });
            out
        };
        let bufs = &mut self.plot.bufs;
        let num = |ui: &mut egui::Ui, bufs: &mut std::collections::HashMap<&'static str, String>, key: &'static str, label: &str, tip: &str, sets: &mut Vec<(&'static str, Value)>| {
            row(ui, label, tip, &mut |ui| {
                let eid = egui::Id::unique(("plt-num", key));
                let focused = crate::calcnum::typing(ui, eid);
                let b = bufs.entry(key).or_insert_with(|| js_string(&s[key]));
                if !focused {
                    *b = js_string(&s[key]);
                }
                let r = ui.add(rpsect::field(b).id(eid));
                crate::calcnum::leave(b, &r);
                if r.lost_focus() && *b != js_string(&s[key]) {
                    sets.push((key, field_num(b)));
                }
            });
        };
        let o = |pairs: &[(&'static str, &str)]| pairs.iter().map(|(v, k)| (*v, tx.t(k))).collect::<Vec<_>>();
        row(ui, "plt.kind", "plt.kindTip", &mut |ui| {
            if let Some(v) = combo(ui, "kind", s["kind"].as_str().unwrap_or(""), &o(&[("cut", "plt.kind.cut"), ("pen", "plt.kind.pen")])) {
                sets.push(("kind", json!(v)));
            }
        });
        row(ui, "plt.format", "plt.formatTip", &mut |ui| {
            if let Some(v) = combo(ui, "format", s["format"].as_str().unwrap_or(""), &o(&[("hpgl", "plt.format.hpgl"), ("gcode", "plt.format.gcode")])) {
                sets.push(("format", json!(v)));
            }
        });
        num(ui, bufs, "speed", "plt.speed", "plt.speedTip", &mut sets);
        if is("kind", "cut") {
            num(ui, bufs, "knifeOffset", "plt.knifeOffset", "plt.knifeOffsetTip", &mut sets);
            num(ui, bufs, "overcut", "plt.overcut", "plt.overcutTip", &mut sets);
            num(ui, bufs, "swivelAngle", "plt.swivel", "plt.swivelTip", &mut sets);
        }
        let flag = |ui: &mut egui::Ui, key: &'static str, label: &str, tip: &str, sets: &mut Vec<(&'static str, Value)>| {
            let mut on = s[key] == true;
            if rpsect::check(ui, &tx.t(label), &mut on, true).on_hover_text(tx.t(tip)).changed() {
                sets.push((key, json!(on)));
            }
        };
        if is("kind", "cut") {
            flag(ui, "turn", "plt.turn", "plt.turnTip", &mut sets);
        }
        flag(ui, "innerFirst", "plt.innerFirst", "plt.innerFirstTip", &mut sets);
        flag(ui, "optimize", "cam.optOrder", "cam.optOrderTip", &mut sets);
        flag(ui, "join", "plt.join", "plt.joinTip", &mut sets);
        flag(ui, "mirror", "plt.mirror", "plt.mirrorTip", &mut sets);
        flag(ui, "swapXy", "plt.swap", "plt.swapTip", &mut sets);
        flag(ui, "toOrigin", "plt.origin", "plt.originTip", &mut sets);
        let mut only = self.plot.only_sel.unwrap_or(false);
        let only_changed = rpsect::check(ui, &tx.t("plt.onlySel"), &mut only, true).on_hover_text(tx.t("plt.onlySelTip")).changed();
        if is("format", "gcode") {
            num(ui, bufs, "travelSpeed", "plt.travel", "plt.travelTip", &mut sets);
            row(ui, "plt.penMode", "plt.penModeTip", &mut |ui| {
                if let Some(v) = combo(ui, "penMode", s["penMode"].as_str().unwrap_or(""), &o(&[("z", "plt.penMode.z"), ("cmd", "plt.penMode.cmd")])) {
                    sets.push(("penMode", json!(v)));
                }
            });
            if is("penMode", "z") {
                num(ui, bufs, "zUp", "plt.zUp", "plt.zUpTip", &mut sets);
                num(ui, bufs, "zDown", "plt.zDown", "plt.zDownTip", &mut sets);
                num(ui, bufs, "zFeed", "plt.zFeed", "", &mut sets);
            } else {
                for (key, label) in [("upCmd", "plt.upCmd"), ("downCmd", "plt.downCmd")] {
                    ui.label(tx.t(label)).on_hover_text(tx.t("plt.cmdTip"));
                    let eid = egui::Id::unique(("plt-txt", key));
                    let focused = crate::calcnum::typing(ui, eid);
                    let b = bufs.entry(key).or_insert_with(|| js_string(&s[key]));
                    if !focused {
                        *b = js_string(&s[key]);
                    }
                    let r = ui.add(egui::TextEdit::multiline(b).id(eid).desired_rows(1).code_editor().desired_width(f32::INFINITY));
                    if r.lost_focus() && *b != js_string(&s[key]) {
                        sets.push((key, json!(b.clone())));
                    }
                }
                ui.label(RichText::new(tx.t("plt.cmdWarn")).color(theme::WARNING).small());
            }
            num(ui, bufs, "dwell", "plt.dwell", "plt.dwellTip", &mut sets);
        }
        let w = (ui.available_width() - 6.0) / 2.0;
        let (mut preview, mut save) = (false, false);
        ui.horizontal(|ui| {
            preview = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 28.0)), Some("eye"), &self.tx.t("plt.preview"), true).on_hover_text(self.tx.t("plt.previewTip")).clicked();
            let k = if is("format", "gcode") { "plt.saveGcode" } else { "plt.save" };
            save = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 28.0)), Some("save"), &self.tx.t(k), true).on_hover_text(self.tx.t("plt.saveTip")).clicked();
        });
        if !self.plot.result.is_empty() {
            let col = if self.plot.bad { theme::WARNING } else { theme::MUTED };
            for l in &self.plot.result {
                ui.label(RichText::new(plain(l)).color(col).small());
            }
        }
        // Senden: nur HPGL (die Schaltfläche selbst steht in der Job-Leiste)
        if is("format", "hpgl") {
            ui.separator();
            if self.plot.ports.is_none() {
                self.plot_ports();
            }
            let send = self.plot.send_settings();
            let sending = self.plot.sending();
            let port = js_string(&send["port"]);
            let mut new_port = None;
            let mut refresh = false;
            ui.add_enabled_ui(!sending, |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.tx.t("plt.send.port")).on_hover_text(self.tx.t("plt.send.portTip"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        refresh = ui.button("↻").on_hover_text(self.tx.t("plt.send.refreshTip")).clicked();
                        let list = self.plot.ports.clone().unwrap_or_default();
                        let shown = list.iter().find(|(v, _)| *v == port).map(|(_, l)| l.clone()).unwrap_or_else(|| port.clone());
                        rpsect::combo("plt-port").selected_text(shown).width(150.0).show_ui(ui, |ui| {
                            for (v, l) in &list {
                                if ui.selectable_label(*v == port, l).clicked() && *v != port {
                                    new_port = Some(v.clone());
                                }
                            }
                        });
                    });
                });
                if !plotsend::is_usb_id(&port) {
                    let baud = send["baud"].as_u64().unwrap_or(9600) as u32;
                    let mut nb = None;
                    let mut nf = None;
                    ui.horizontal(|ui| {
                        ui.label(self.tx.t("plt.send.baud")).on_hover_text(self.tx.t("plt.send.baudTip"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            rpsect::combo("plt-baud").selected_text(baud.to_string()).width(150.0).show_ui(ui, |ui| {
                                for b in BAUDS {
                                    if ui.selectable_label(b == baud, b.to_string()).clicked() && b != baud {
                                        nb = Some(b);
                                    }
                                }
                            });
                        });
                    });
                    let flow = send["flow"].as_str().unwrap_or("software").to_string();
                    ui.horizontal(|ui| {
                        ui.label(self.tx.t("plt.send.flow")).on_hover_text(self.tx.t("plt.send.flowTip"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let opts = [("software", self.tx.t("plt.send.flow.software")), ("hardware", self.tx.t("plt.send.flow.hardware")), ("none", self.tx.t("plt.send.flow.none"))];
                            let shown = opts.iter().find(|o| o.0 == flow).map(|o| o.1.clone()).unwrap_or_default();
                            rpsect::combo("plt-flow").selected_text(shown).width(150.0).show_ui(ui, |ui| {
                                for (v, l) in &opts {
                                    if ui.selectable_label(*v == flow, l).clicked() && *v != flow {
                                        nf = Some(v.to_string());
                                    }
                                }
                            });
                        });
                    });
                    if let Some(b) = nb {
                        self.plot_set_send("baud", json!(b));
                    }
                    if let Some(f) = nf {
                        self.plot_set_send("flow", json!(f));
                    }
                }
            });
            if let Some(p) = new_port {
                self.plot_set_send("port", json!(p));
            }
            if refresh {
                self.plot_ports();
            }
            // Stopp geht immer (auch wenn nichts gesendet wird, schadet er nicht)
            let sw = ui.available_width();
            let r = theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(sw, 26.0)), Some("stop"), &self.tx.t("rp.stop"), sending).on_hover_text(self.tx.t("plt.send.stopTip"));
            if sending && crate::press::now(&r) {
                self.plot_stop();
            }
            let status = {
                let st = self.plot.state.lock();
                match st {
                    Ok(st) if st.sending => {
                        let pct = if st.total > 0 { (100.0 * st.sent as f64 / st.total as f64).floor() } else { 0.0 };
                        if st.waiting {
                            self.tx.tv("plt.send.waiting", &[("p", pct.to_string())])
                        } else {
                            self.tx.tv("plt.send.progress", &[("p", pct.to_string()), ("a", st.sent.to_string()), ("b", st.total.to_string())])
                        }
                    }
                    _ => String::new(),
                }
            };
            let status = if status.is_empty() && self.plot_send_block().as_deref() == Some("plt.send.noPort") { self.tx.t("plt.send.noPort") } else { status };
            if !status.is_empty() {
                ui.label(RichText::new(status).color(theme::MUTED).small());
            }
            ui.label(RichText::new(self.tx.t("plt.send.note")).color(theme::MUTED).small());
        }
        ui.label(RichText::new(self.tx.t("plt.untested")).color(theme::MUTED).small());
        ui.add_space(6.0);
        for (k, v) in sets {
            self.plot.bufs.remove(k);
            self.plot_set(k, v);
        }
        if only_changed {
            self.plot.only_sel = Some(only);
            if let Err(e) = store(ONLY_SEL_KEY, if only { "1" } else { "0" }.into()) {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            self.plot.clear();
        }
        if preview {
            self.plot_calc();
        }
        if save {
            self.plot_save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_change_like_the_app() {
        let s = plotset::clean(&Value::Null);
        let n = merged(&s, "speed", field_num("12,5"));
        assert_eq!(n["speed"], json!(12.5));
        // leer oder Unsinn: Vorgabe; zu groß: begrenzt
        assert_eq!(merged(&s, "overcut", field_num(""))["overcut"], json!(1));
        assert_eq!(merged(&s, "overcut", field_num("99"))["overcut"], json!(20));
        assert_eq!(merged(&s, "kind", json!("pen"))["kind"], "pen");
        assert_eq!(merged(&s, "kind", json!("laser"))["kind"], "cut");
        assert_eq!(len_u(12.345, 1), "12.3 mm");
    }

    #[test]
    fn error_texts_like_the_app() {
        let tx = Texts::new("en");
        assert_eq!(error_text("already-connected", &tx), tx.t("plt.send.portUsed"));
        assert_eq!(error_text("usb-access: denied", &tx), tx.t("plt.send.usbAccess"));
        assert_eq!(error_text("the plotter takes no more data", &tx), tx.t("plt.send.usbStuck"));
        assert_eq!(error_text("boom", &tx), tx.tv("plt.send.error", &[("e", "boom".into())]));
        assert_eq!(end_text(&End::Stopped { pen_up: false }, &tx), tx.t("plt.send.stoppedNoPu"));
    }

    #[test]
    fn port_list_keeps_the_remembered_port_and_follows_a_replugged_usb_plotter() {
        let tx = Texts::new("en");
        let usb = vec![plotsend::UsbPrinter { id: "usb:0483:5750:2-7".into(), vid: 0x0483, pid: 0x5750, product: "Cutter".into() }];
        let serial = vec![crate::serial::PortEntry { name: "/dev/cu.usbserial-1".into(), vid: None, pid: None, chip: "CH340".into(), product: String::new(), manufacturer: String::new() }];
        let (l, moved) = port_list("usb:0483:5750:1-4", &usb, &serial, &tx);
        assert_eq!(moved.as_deref(), Some("usb:0483:5750:2-7"));
        assert_eq!(l.len(), 3);
        assert_eq!(l[1].1, tx.tv("plt.send.usb", &[("name", "Cutter".into()), ("id", "0483:5750".into())]));
        assert_eq!(l[2].1, "/dev/cu.usbserial-1 (CH340)");
        let (l, moved) = port_list("/dev/cu.gone", &usb, &serial, &tx);
        assert!(moved.is_none());
        assert_eq!(l.last().unwrap().1, format!("/dev/cu.gone {}", tx.t("plt.send.missing")));
    }

    #[test]
    fn send_checks_refuse_before_anything_is_opened() {
        let send = json!({ "port": "/dev/cu.x", "baud": 9600, "flow": "software" });
        assert!(send_check("IN;PU0,0;PD10,10;PU;", &send, None).is_ok());
        assert_eq!(send_check("IN;PU0,0;", &send, Some("/dev/cu.x")).err().as_deref(), Some("already-connected"));
        assert!(send_check("G1 X10", &send, None).is_err(), "only HPGL");
        let usb = json!({ "port": "usb:0483:5750:1-4", "baud": 1, "flow": "hardware" });
        assert_eq!(send_check("IN;PU0,0;", &usb, None).unwrap(), (true, plotsend::Flow::None));
    }

    #[test]
    fn send_block_like_the_app() {
        let b = |sending: bool, format: &str, port: &str| plotset::send_block(&json!({ "inApp": true, "sending": sending, "format": format, "port": port }));
        assert_eq!(b(false, "hpgl", ""), json!("plt.send.noPort"));
        assert_eq!(b(false, "gcode", "x"), json!("plt.send.onlyHpgl"));
        assert_eq!(b(true, "hpgl", "x"), json!("plt.send.busy"));
        assert_eq!(b(false, "hpgl", "x"), Value::Null);
    }

    /// ein Schein-Plotter: nimmt alles an
    struct Fake {
        got: Arc<Mutex<Vec<u8>>>,
        slow: Duration,
    }
    impl plotsend::PlotPort for Fake {
        fn send(&mut self, b: &[u8]) -> std::io::Result<()> {
            std::thread::sleep(self.slow);
            self.got.lock().unwrap().extend_from_slice(b);
            Ok(())
        }
        fn incoming(&mut self, _: &mut [u8]) -> usize {
            0
        }
        fn cts(&mut self) -> bool {
            true
        }
    }

    /// Senden läuft im Faden; Stopp beendet es und schickt `PU;` – danach ist nichts mehr belegt. Nur ein Schein-Plotter
    #[test]
    fn sending_runs_and_stop_ends_it_with_pen_up() {
        let text: String = (0..400).map(|i| format!("PD{i},{i};")).collect::<Vec<_>>().join("") + "PU;";
        // 1) ganz durch
        let got = Arc::new(Mutex::new(vec![]));
        let state = Arc::new(Mutex::new(SendState { sending: true, ..Default::default() }));
        plotsend::begin("fake").unwrap();
        let h = spawn_send(Box::new(Fake { got: got.clone(), slow: Duration::ZERO }), format!("IN;{text}"), plotsend::Flow::None, state.clone(), Arc::new(|| {}));
        h.join().unwrap();
        assert_eq!(state.lock().unwrap().ends, vec![End::Done]);
        assert!(!state.lock().unwrap().sending && !plotsend::busy());
        assert_eq!(String::from_utf8(got.lock().unwrap().clone()).unwrap(), format!("IN;{text}"));
        // 2) Stopp mitten drin
        let got = Arc::new(Mutex::new(vec![]));
        let state = Arc::new(Mutex::new(SendState { sending: true, ..Default::default() }));
        plotsend::begin("fake").unwrap();
        let h = spawn_send(Box::new(Fake { got: got.clone(), slow: Duration::from_millis(5) }), format!("IN;{text}"), plotsend::Flow::None, state.clone(), Arc::new(|| {}));
        std::thread::sleep(Duration::from_millis(30));
        plotsend::request_stop();
        h.join().unwrap();
        assert_eq!(state.lock().unwrap().ends, vec![End::Stopped { pen_up: true }]);
        let sent = String::from_utf8(got.lock().unwrap().clone()).unwrap();
        assert!(sent.len() < text.len() && sent.ends_with("PU;"), "{sent}");
        assert!(!plotsend::busy());
    }

    /// The preview belongs to one drawing: after a change it would show old lines
    #[test]
    fn the_preview_goes_with_the_drawing() {
        let mut t = crate::slots::tests::app();
        t.app.project.shapes_mut().push(json!({ "id": "a", "type": "rect", "x": 20, "y": 20, "w": 40, "h": 40 }));
        t.app.refresh(false);
        assert!(t.app.plot_calc().is_some());
        let fresh = |t: &crate::slots::tests::T| t.app.plot.shown.as_ref().is_some_and(|s| s.version == t.app.view.version());
        assert!(fresh(&t));
        t.app.project.shapes_mut()[0]["x"] = json!(90);
        t.app.refresh(false);
        assert!(!fresh(&t));
        t.app.close_all_blocking();
    }
}
