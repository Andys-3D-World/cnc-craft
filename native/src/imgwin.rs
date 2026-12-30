//! BILDER: Fenster und Bedienfelder im Probestück
//! - „Bild einfügen“ (askw.rs imguse_open): gravieren, nachzeichnen, an der Fräse auch Relief und Foto mit dem V-Stichel
//!   (reliefwin.rs, photowin.rs)
//! - Gravieren wie insert_engrave_image (src-ui/impmgr.rs): Breite min(100, max(20, Bett/2 − 10)) mm, unten links 10/10 mm,
//!   Füll-Ebene, Meldung `img.inserted`; die Einstellungen stehen danach im Objekt-Reiter
//! - Bildgravur: dieselben Regler wie das Fenster „Bildgravur“ (src-ui/engw.rs) mit denselben Abläufen:
//!   `fill` (Werte → Regler, wie ein HTML-Schieber sie rundet) und `read` (Regler → Werte) Zeile für Zeile übernommen.
//!   Die Regler stehen wie in der App im Fenster „Bildgravur“ (engwin.rs: Vorschau vorher/nachher, Übernehmen = ein
//!   Schritt im Verlauf, Abbrechen ändert nichts); der Objekt-Reiter zeigt Art, Größe, Zeit und öffnet das Fenster
//! - Nachzeichnen wie src-ui/tracew.rs: Graustufen 0…255 (höchstens 2000 Punkte), Schwelle nach Otsu, Rechnung
//!   imagetrace.rs im Hintergrund, Ergebnis in mm wie ein Vektor-Import (import::from_trace)
use crate::picture::{self, Fail};
use crate::texts::Texts;
use crate::theme::{self, MUTED, SUCCESS, TEXT, WARNING};
use crate::{imagetrace, imgextra, imgraster, App};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke};
use serde_json::{json, Map, Value};
use std::sync::{mpsc, Arc};

/// Zeichen ohne Platz in den Schriften des Probestücks (Emoji, Pfeile, Dingbats) weglassen
pub fn no_icons(s: &str) -> String {
    let out: String = s
        .chars()
        .filter(|&c| !matches!(c as u32, 0x2190..=0x21FF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0x1F000..=0x1FFFF))
        .collect();
    out.trim().to_string()
}

// =====================================================================
// Regler wie im Fenster „Bildgravur“ (fill / read in src-ui/engw.rs)
// =====================================================================

/// Nachkommastellen einer Zahl (für das Runden auf die Schrittweite)
fn decimals(v: f64) -> usize {
    let s = crate::jsmath::js_num(v);
    s.split_once('.').map_or(0, |(_, d)| d.len())
}

/// Wert eines HTML-Schiebers (input type=range): keine Zahl → Mitte; in die Grenzen; auf die Schrittweite gerundet
/// (bei Gleichstand nach oben)
pub fn range(v: Option<f64>, min: f64, max: f64, step: f64) -> f64 {
    let v = match v.filter(|v| v.is_finite()) {
        Some(v) => v,
        None if max < min => min,
        None => min + (max - min) / 2.0,
    };
    let v = v.clamp(min, max);
    // der Browser rechnet hier mit Dezimalzahlen: 1,375 liegt genau in der Mitte (nicht 21,4999… Schritte)
    let q = (v - min) / step;
    let q = if (q - q.round()).abs() < 1e-9 || ((q - q.floor()) - 0.5).abs() < 1e-9 { (q * 2.0).round() / 2.0 } else { q };
    let k = (q + 0.5).floor();
    let mut r = min + k * step;
    if r > max + 1e-9 {
        r -= step;
    }
    crate::jsmath::to_fixed(r, decimals(step).max(decimals(min))).parse().unwrap_or(r)
}

/// Stand der Regler
#[derive(Clone, Debug, PartialEq)]
pub struct Ctl {
    pub br: f64,
    pub ct: f64,
    pub ga: f64,
    pub sh: f64,
    pub lc: f64,
    pub dn: f64,
    pub bk: f64,
    pub wh: f64,
    pub inv: bool,
    pub method: String,
    pub cell: f64,
    pub ang: f64,
    pub thr: f64,
    pub bg: bool,
    pub bgt: f64,
    /// Füll-Einstellungen der Laser-Ebene nehmen
    pub lay: bool,
    pub int: f64,
    pub minp: f64,
    pub over: f64,
}

fn truthy(v: Option<&Value>) -> bool {
    crate::shapes::truthy(v)
}

/// `{ ...NO_ADJUST, ...img.adjust }`
pub fn adjust_full(img: &Value) -> Map<String, Value> {
    match img.get("adjust").and_then(Value::as_object) {
        Some(a) => picture::spread(&picture::no_adjust(), a),
        None => picture::no_adjust(),
    }
}

/// `String(v)` als Zahl für ein Eingabefeld (keine Zahl → None)
fn as_num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// fill(): Werte der Form in die Regler
pub fn fill(img: &Value) -> Ctl {
    let a = Value::Object(adjust_full(img));
    let r = img.get("raster").cloned().unwrap_or(Value::Null);
    let pct = |v: Option<f64>| v.map(|v| crate::jsmath::js_round(v * 100.0));
    let local = match a.get("local") {
        None | Some(Value::Null) => Some(0.0),
        v => as_num(v),
    };
    let bg = img.get("bg");
    let tol = match bg.and_then(|b| b.get("tol")) {
        None | Some(Value::Null) => Some(20.0),
        v => as_num(v),
    };
    let field = |k: &str, d: f64| as_num(img.get(k)).filter(|v| v.is_finite()).unwrap_or(d);
    Ctl {
        br: range(as_num(a.get("brightness")), -100.0, 100.0, 1.0),
        ct: range(as_num(a.get("contrast")), -100.0, 100.0, 1.0),
        ga: range(as_num(a.get("gamma")), 0.3, 3.0, 0.05),
        sh: range(as_num(a.get("sharpen")), 0.0, 100.0, 1.0),
        lc: range(local, 0.0, 100.0, 1.0),
        dn: range(as_num(a.get("denoise")), 0.0, 3.0, 1.0),
        bk: range(pct(as_num(a.get("black"))), 0.0, 100.0, 1.0),
        wh: range(pct(as_num(a.get("white"))), 0.0, 100.0, 1.0),
        inv: truthy(a.get("invert")),
        method: match r.get("method") {
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        },
        cell: range(as_num(r.get("cell")), 2.0, 20.0, 1.0),
        ang: range(as_num(r.get("angle")), 0.0, 90.0, 1.0),
        thr: range(pct(as_num(r.get("threshold"))), 1.0, 99.0, 1.0),
        bg: truthy(bg.and_then(|b| b.get("on"))),
        bgt: range(tol, 1.0, 100.0, 1.0),
        lay: crate::imgscan::wants(img),
        int: field("interval", 0.1),
        minp: field("minPower", 0.0),
        over: field("overscan", 2.0),
    }
}

/// read(): Regler → Werte der Form (neues `img`; `src`, Maske und Unbekanntes bleiben)
pub fn read(img: &Value, c: &Ctl) -> Value {
    let mut out = img.as_object().cloned().unwrap_or_default();
    let curve = img.get("adjust").and_then(|a| a.get("curve")).filter(|v| truthy(Some(v))).cloned();
    let mut adj = json!({
        "brightness": picture::jn(c.br), "contrast": picture::jn(c.ct), "gamma": picture::jn(c.ga), "sharpen": picture::jn(c.sh),
        "local": picture::jn(c.lc), "denoise": picture::jn(c.dn), "black": picture::jn(c.bk / 100.0),
        "white": picture::jn((c.bk + 2.0).max(c.wh) / 100.0), "invert": c.inv
    });
    if let Some(cv) = curve {
        adj["curve"] = cv;
    }
    out.insert("adjust".into(), adj);
    let method_now = img.get("raster").and_then(|r| r.get("method")).and_then(Value::as_str).unwrap_or("");
    if c.method != method_now {
        out.insert("preset".into(), "custom".into());
    }
    out.insert(
        "raster".into(),
        json!({ "method": c.method, "cell": picture::jn(c.cell), "angle": picture::jn(c.ang), "threshold": picture::jn(c.thr / 100.0) }),
    );
    out.insert("bg".into(), json!({ "on": c.bg, "tol": picture::jn(c.bgt) }));
    out.insert("interval".into(), picture::jn(c.int.clamp(0.03, 1.0)));
    if c.lay {
        out.insert(crate::imgscan::KEY.into(), true.into());
    } else {
        out.shift_remove(crate::imgscan::KEY);
    }
    out.insert("minPower".into(), picture::jn(c.minp.clamp(0.0, 100.0)));
    out.insert("overscan".into(), picture::jn(c.over.clamp(0.0, 20.0)));
    Value::Object(out)
}

/// Gravurtyp wählen (Knopf): Verfahren der Vorgabe, Verbesserung automatisch oder fest
pub fn apply_preset(img: &Value, p: &str, small: &[f32]) -> Value {
    let mut out = img.clone();
    let (raster, base, auto) = picture::preset_settings(p);
    out["preset"] = p.into();
    out["raster"] = raster;
    out["adjust"] = Value::Object(if auto { picture::auto_adjust(small, &base, false) } else { picture::spread(&picture::no_adjust(), &base) });
    out
}

/// Bildeffekt (Knopf): eigene Einstellung, Verfahren und Zellgröße; Kreuzschraffur gerade
pub fn apply_fx(img: &Value, m: &str, cell: f64) -> Value {
    let mut out = img.clone();
    out["preset"] = "custom".into();
    let mut r = img.get("raster").and_then(Value::as_object).cloned().unwrap_or_default();
    let ang = if m == "crosshatch" { json!(0) } else { r.get("angle").cloned().unwrap_or(Value::Null) };
    r.insert("method".into(), m.into());
    r.insert("cell".into(), picture::jn(cell));
    r.insert("angle".into(), ang);
    out["raster"] = Value::Object(r);
    out
}

/// „Automatisch verbessern“ (behutsam/kräftig): Umkehren bleibt
pub fn apply_auto(img: &Value, small: &[f32], strong: bool) -> Value {
    let mut out = img.clone();
    let inv = adjust_full(img).get("invert").cloned().unwrap_or(Value::Null);
    let mut base = Map::new();
    base.insert("invert".into(), inv);
    out["adjust"] = Value::Object(picture::auto_adjust(small, &base, strong));
    out
}

/// „Zurücksetzen“: NO_ADJUST, Umkehren bleibt
pub fn apply_reset(img: &Value) -> Value {
    let mut out = img.clone();
    let mut o = picture::no_adjust();
    o.insert("invert".into(), adjust_full(img).get("invert").cloned().unwrap_or(Value::Null));
    out["adjust"] = Value::Object(o);
    out
}

/// Bildkurve setzen (set_curve): nur die Diagonale → keine Kurve, sonst Punkte auf 3 Stellen
pub fn apply_curve(img: &Value, c: Option<&[(f64, f64)]>) -> Value {
    let mut out = img.clone();
    let pts: Option<Vec<Vec<f64>>> = c.map(|c| c.iter().map(|&(x, y)| vec![x, y]).collect());
    let ident = pts.as_ref().is_none_or(|p| imgraster::curve_is_identity(Some(p)));
    if !out.get("adjust").is_some_and(Value::is_object) {
        out["adjust"] = json!({});
    }
    let Some(adj) = out.get_mut("adjust").and_then(Value::as_object_mut) else { return out };
    if ident {
        adj.shift_remove("curve");
    } else {
        let r3 = |v: f64| picture::jn(crate::jsmath::to_fixed(v, 3).parse().unwrap_or(v));
        adj.insert("curve".into(), Value::Array(c.unwrap_or_default().iter().map(|&(x, y)| json!([r3(x), r3(y)])).collect()));
    }
    out
}

/// Punkte der Bildkurve (ohne Kurve: Diagonale)
pub fn curve_pts(img: &Value) -> Vec<(f64, f64)> {
    let list = img.get("adjust").and_then(|a| a.get("curve")).and_then(Value::as_array);
    match list.filter(|l| l.len() >= 2) {
        Some(l) => l
            .iter()
            .map(|p| (p.get(0).and_then(Value::as_f64).unwrap_or(f64::NAN), p.get(1).and_then(Value::as_f64).unwrap_or(f64::NAN)))
            .collect(),
        None => vec![(0.0, 0.0), (1.0, 1.0)],
    }
}

/// Zeit wie im Fenster: Zeilen mit gebrannten Punkten × (Breite + 2 × Überlauf) / Vorschub × Durchgänge
pub fn time_text(rows: f64, w_mm: f64, overscan: f64, speed: f64, passes: f64) -> String {
    let mins = (rows * (w_mm + 2.0 * overscan)) / speed.max(1.0) * passes;
    if mins < 1.0 {
        "< 1 min".into()
    } else if mins < 60.0 {
        format!("{} min", crate::jsmath::js_num(crate::jsmath::js_round(mins)))
    } else {
        format!("{} h {} min", crate::jsmath::js_num((mins / 60.0).floor()), crate::jsmath::js_num(crate::jsmath::js_round(mins % 60.0)))
    }
}

/// Zeilen mit mindestens einem gebrannten Punkt (count_rows)
pub fn burned_rows(b: &picture::Burn) -> f64 {
    (0..b.gh).filter(|&y| b.burn[y * b.gw..(y + 1) * b.gw].iter().any(|&v| v >= 0.004)).count() as f64
}

// =====================================================================
// Zustand der Fenster
// =====================================================================

/// kleine Fassung des Quellbilds (für „automatisch“, Bewertung, Verteilung)
pub struct Small {
    pub g: Vec<f32>,
    pub w: usize,
    pub h: usize,
}

#[derive(Default)]
pub struct ImgWin {
    /// Bild-Datei, für die gefragt wird: gravieren oder nachzeichnen
    choose: Option<(String, Arc<Vec<u8>>)>,
    /// das Bild ist schon freigestellt
    cut_done: bool,
    /// Bild freistellen (cutoutwin.rs)
    pub(crate) cut: Option<crate::cutoutwin::CutWin>,
    trace: Option<TraceWin>,
    /// Bild farbig nachzeichnen (colorwin.rs)
    pub(crate) colors: Option<crate::colorwin::ColorWin>,
    /// Foto als Linien (plinewin.rs)
    pub(crate) lines: Option<crate::plinewin::LineWin>,
    /// Fenster „Bildgravur“ (engwin.rs)
    pub(crate) eng: Option<crate::engwin::EngWin>,
    /// Relief, Foto mit dem V-Stichel (reliefwin.rs, photowin.rs); das Relief öffnet danach modelwin.rs
    pub(crate) relief: Option<crate::reliefwin::ReliefWin>,
    /// Relief aus mehreren Teilen (reliefmixwin.rs)
    pub(crate) mix: Option<crate::reliefmixwin::MixWin>,
    pub(crate) photo: Option<crate::photowin::PhotoWin>,
    /// Teil vom Foto (scanwin.rs)
    pub(crate) scan: Option<crate::scanwin::ScanWin>,
}

impl ImgWin {
    /// Bild-Datei angekommen: fragen, was damit geschehen soll
    pub fn ask(&mut self, name: String, bytes: Vec<u8>) {
        self.ask_again(name, Arc::new(bytes), false);
    }
    /// zurück vom Freistellen
    pub fn ask_again(&mut self, name: String, bytes: Arc<Vec<u8>>, cut_done: bool) {
        self.choose = Some((name, bytes));
        self.cut_done = cut_done;
    }
}

// =====================================================================
// Nachzeichnen (src-ui/tracew.rs)
// =====================================================================

pub const TRACE_SIDE: f64 = 2000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct TraceOpts {
    pub threshold: f64,
    pub invert: bool,
    pub blur: f64,
    pub smooth: f64,
    pub min_area: f64,
    pub center: bool,
    /// Kanten finden (Foto, bunte Bilder) mit unterer/oberer Schwelle
    pub edges: bool,
    pub edge_lo: f64,
    pub edge_hi: f64,
    pub width: f64,
}

impl TraceOpts {
    fn opts(&self, w: usize, h: usize) -> imagetrace::Opts {
        imagetrace::Opts { w, h, threshold: self.threshold, invert: self.invert, blur: self.blur as i64, smooth: self.smooth, min_area: self.min_area, center: self.center, edges: self.edges, edge_lo: self.edge_lo, edge_hi: self.edge_hi }
    }
    /// Einstellungen, mit denen gerechnet wird (die Breite zählt nicht)
    fn key(&self) -> String {
        format!("{}|{}|{}|{}|{}|{}|{}|{}|{}", self.threshold, self.invert, self.blur, self.smooth, self.min_area, self.center, self.edges, self.edge_lo, self.edge_hi)
    }
}

/// Graustufen fürs Nachzeichnen wie toGray in imageTrace.ts: höchstens 2000 Punkte, auf Weiß, 0…255
pub fn trace_gray(img: &picture::Rgba) -> (Vec<f32>, usize, usize, picture::Rgba) {
    let scale = 1f64.min(TRACE_SIDE / (img.w.max(img.h) as f64));
    let w = 1f64.max(crate::jsmath::js_round(img.w as f64 * scale)) as u32;
    let h = 1f64.max(crate::jsmath::js_round(img.h as f64 * scale)) as u32;
    let small = picture::resize(&picture::over_white(img), w, h);
    let gray = small.px.chunks_exact(4).map(|d| (0.299 * d[0] as f64 + 0.587 * d[1] as f64 + 0.114 * d[2] as f64) as f32).collect();
    (gray, w as usize, h as usize, small)
}

/// Linien in Bildpunkten → mm (Y nach oben), wie beim Einfügen im Fenster
pub fn trace_to_mm(paths: &[imagetrace::TracePath], w: usize, h: usize, width_mm: f64) -> Vec<(Vec<[f64; 2]>, bool)> {
    let s = width_mm / w as f64;
    paths.iter().map(|p| (p.pts.iter().map(|q| [q.x * s, (h as f64 - q.y) * s]).collect(), p.closed)).collect()
}

pub struct TraceWin {
    name: String,
    gray: Arc<Vec<f32>>,
    w: usize,
    h: usize,
    tex: Option<egui::TextureHandle>,
    small: Option<picture::Rgba>,
    o: TraceOpts,
    paths: Option<(String, Arc<Vec<imagetrace::TracePath>>)>,
    running: Option<String>,
    rx: Option<mpsc::Receiver<(String, Vec<imagetrace::TracePath>)>>,
}

impl TraceWin {
    /// edges = gleich mit „Kanten finden“ (Wahl „Umrisse aus einem Foto“)
    pub fn with_edges(name: String, img: &picture::Rgba, edges: bool) -> Self {
        let (gray, w, h, small) = trace_gray(img);
        let auto = imagetrace::otsu(&gray);
        let width = crate::jsmath::js_round(200f64.min(20f64.max(w as f64 / 10.0)));
        let o = TraceOpts { threshold: range(Some(auto), 1.0, 254.0, 1.0), invert: false, blur: 1.0, smooth: 1.0, min_area: 20.0, center: false, edges, edge_lo: imagetrace::EDGE_LO, edge_hi: imagetrace::EDGE_HI, width };
        TraceWin { name, gray: Arc::new(gray), w, h, tex: None, small: Some(small), o, paths: None, running: None, rx: None }
    }

    /// Ergebnis abholen, neue Rechnung starten, wenn sich die Einstellungen geändert haben (immer nur eine zugleich)
    fn step(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            if let Ok((k, p)) = rx.try_recv() {
                self.paths = Some((k, Arc::new(p)));
                self.running = None;
                self.rx = None;
            }
        }
        let k = self.o.key();
        if self.running.is_none() && self.paths.as_ref().is_none_or(|(pk, _)| *pk != k) {
            let (tx, rx) = mpsc::channel();
            let (gray, opts, ctx2, k2) = (self.gray.clone(), self.o.opts(self.w, self.h), ctx.clone(), k.clone());
            std::thread::spawn(move || {
                let _ = tx.send((k2, imagetrace::trace_all(&gray, &opts)));
                ctx2.request_repaint();
            });
            self.running = Some(k);
            self.rx = Some(rx);
        }
    }

    /// fertig zum Einfügen? (Linien passen zu den Einstellungen)
    fn ready(&self) -> Option<Arc<Vec<imagetrace::TracePath>>> {
        self.paths.as_ref().filter(|(k, _)| *k == self.o.key()).map(|(_, p)| p.clone())
    }
}

// =====================================================================
// Fenster und Objekt-Reiter
// =====================================================================

impl App {
    /// Bild-Datei aus dem Import (Dialog oder Ziehen): erst fragen
    pub(crate) fn import_image(&mut self, name: String, bytes: Vec<u8>) {
        self.iw.ask(name, bytes);
    }

    /// Fenster „Bild einfügen“, „Bild nachzeichnen“ und „Bildgravur“
    pub(crate) fn image_windows(&mut self, ctx: &egui::Context) {
        self.choose_window(ctx);
        self.cut_out_window(ctx);
        self.trace_window(ctx);
        self.colors_window(ctx);
        self.photo_lines_window(ctx);
        self.eng_window(ctx);
        self.relief_windows(ctx);
        self.mix_window(ctx);
        self.photo_window(ctx);
        self.scan_window(ctx);
    }

    fn choose_window(&mut self, ctx: &egui::Context) {
        let Some((name, bytes)) = self.iw.choose.clone() else { return };
        let mill = self.project.bed_mode(self.project.active) == "mill";
        let mut pick: Option<&str> = None;
        let mut open = true;
        let tx = &self.tx;
        let icons = &mut self.icons;
        crate::theme::window(no_icons(&tx.t("img.choose"))).id(egui::Id::unique("img-choose")).open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(crate::simtab::clean_line(&name)).color(MUTED).monospace());
                if self.iw.cut_done {
                    ui.label(egui::RichText::new(format!("✓ {}", tx.t("cot.ready"))).color(SUCCESS));
                }
            });
            ui.add_space(6.0);
            // dieselben Wahlen wie die App (imguse_open in src-ui/askw.rs): gravieren, nachzeichnen, bei der Fräse Relief und
            // V-Stichel; als Kacheln mit Symbol und kurzer Erklärung
            let mut ways: Vec<(&str, &str, String, String)> = vec![];
            for (key, icon) in [("engrave", "laser"), ("trace", "pen"), ("colors", "palette"), ("edges", "image"), ("lines", "spiral")] {
                ways.push((key, icon, no_icons(&tx.t(&format!("img.{key}"))), tx.t(&format!("img.{key}D"))));
            }
            // Foto eines Teils auf dem Blatt mit den Marken (scanwin.rs)
            ways.push(("scan", "photoScan", tx.t("nat.scan.use"), tx.t("nat.scan.useD")));
            if mill {
                ways.push(("relief", "relief", no_icons(&tx.t("img.relief")), tx.t("img.reliefD")));
                ways.push(("vcarve", "endmill", no_icons(&tx.t("img.vcarve")), tx.t("img.vcarveD")));
            }
            let items: Vec<(&str, String, String)> = ways.iter().map(|w| (w.1, w.2.clone(), w.3.clone())).collect();
            if let Some(i) = crate::pagelook::choice_grid(ui, icons, &items, 230.0) {
                pick = Some(ways[i].0);
            }
            let cut = |ui: &mut egui::Ui| {
                if crate::pagelook::button_w(ui, &tx.t("cot.open"), crate::pagelook::Tone::Plain, true, 150.0).on_hover_text(tx.t("cot.openTip")).clicked() {
                    pick = Some("cut");
                }
            };
            if crate::pagelook::footer(ui, &tx.t("dlg.cancel"), "", false, cut).0 {
                pick = Some("");
            }
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            pick = Some("");
        }
        let Some(how) = pick else { return };
        self.iw.choose = None;
        match how {
            "engrave" => self.insert_engrave_image(ctx, &name, &bytes),
            "cut" => self.open_cut_out(name, bytes, crate::cutoutwin::To::Choose),
            // freigestellt: der entfernte Hintergrund liegt unten, nicht oben
            "relief" => match crate::depthimg::read(self.iw.cut_done.then(|| crate::cutoutwin::on_black(&bytes)).flatten().as_ref().unwrap_or(&bytes)) {
                Ok(d) => self.iw.relief = Some(crate::reliefwin::ReliefWin::from_image(name, d)),
                Err(f) => self.image_fail(&name, &f),
            },
            "vcarve" => self.open_photo(name, &bytes),
            "scan" => {
                self.scan_open();
                self.scan_photo(name, &bytes);
            }
            "colors" => self.open_colors(name, &bytes),
            "lines" => self.open_photo_lines(name, &bytes),
            "trace" | "edges" => match picture::decode(&bytes) {
                Ok(img) => self.iw.trace = Some(TraceWin::with_edges(name, &img, how == "edges")),
                Err(f) => self.image_fail(&name, &f),
            },
            _ => {}
        }
    }

    pub(crate) fn image_fail(&mut self, name: &str, f: &Fail) {
        let m = format!("{} {}: {}", self.tx.t("imp.error"), name, f.text(&self.tx));
        self.log(m);
    }

    /// Bild als Gravur-Form einfügen (insert_engrave_image), den Objekt-Reiter zeigen und wie die App gleich das
    /// Fenster „Bildgravur“ öffnen
    pub(crate) fn insert_engrave_image(&mut self, ctx: &egui::Context, name: &str, bytes: &[u8]) {
        let w = 100f64.min(20f64.max(self.project.bed[0] / 2.0 - 10.0));
        let made = picture::load(bytes, picture::MAX_PX).and_then(|l| picture::create_shape(name, &l, w, 10.0, 10.0, &mut self.ed.seed));
        let (mut shape, src) = match made {
            Ok(m) => m,
            Err(f) => return self.image_fail(name, &f),
        };
        if let Some(l) = picture::fill_layer(&self.project) {
            shape["laserLayerId"] = l.into();
        }
        picture::follow_layer(&mut shape);
        if let Some(s) = shape["img"]["src"].as_str() {
            self.imgs.prime(s, src);
        }
        let fx = |v: f64| crate::jsmath::to_fixed(v / crate::project::MM_TO_PX, 1);
        let (sw, sh) = (fx(shape["w"].as_f64().unwrap_or(0.0)), fx(shape["h"].as_f64().unwrap_or(0.0)));
        self.ed.add(&mut self.project, vec![shape]);
        self.refresh(false);
        let m = self.tx.tv("img.inserted", &[("name", name.to_string()), ("w", sw), ("h", sh)]);
        self.log(m);
        if self.project.bed_mode(self.project.active) != "laser" {
            self.log(self.tx.t("img.notLaser"));
        }
        self.st.rp_tab = 0;
        self.st.rp_sub[0] = 0;
        let n = self.project.shapes().len();
        if n > 0 {
            self.open_engrave(ctx, n - 1);
        }
    }

    /// nur zum Ansehen ohne Maus (pagelook.rs): das Bild aus CNC_NATIVE_PHOTO nachzeichnen („trace“) oder als V-Nuten („vcarve“)
    pub(crate) fn look_image(&mut self, how: &str) {
        let Some(b) = std::env::var_os("CNC_NATIVE_PHOTO").and_then(|p| std::fs::read(p).ok()) else { return };
        if how == "vcarve" {
            return self.open_photo("photo.png".into(), &b);
        }
        if let Ok(img) = picture::decode(&b) {
            self.iw.trace = Some(TraceWin::with_edges("photo.png".into(), &img, false));
        }
    }

    fn trace_window(&mut self, ctx: &egui::Context) {
        let Some(tw) = self.iw.trace.as_mut() else { return };
        tw.step(ctx);
        if tw.tex.is_none() {
            if let Some(s) = tw.small.take() {
                tw.tex = Some(ctx.load_texture("trace-img", egui::ColorImage::from_rgba_unmultiplied([s.w as usize, s.h as usize], &s.px), egui::TextureOptions::LINEAR));
            }
        }
        let tx = &self.tx;
        let (mut open, mut done, mut cancel) = (true, false, false);
        let title = format!("{} – {} · {} × {} px", no_icons(&tx.t("trace.title")), crate::simtab::clean_line(&tw.name), tw.w, tw.h);
        crate::theme::window(title).id(egui::Id::unique("img-trace")).open(&mut open).collapsible(false).resizable(false).default_width(600.0).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(crate::theme::fit(ctx, vec2(560.0, 340.0), vec2(60.0, 330.0)), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 8, Color32::from_rgb(0xf4, 0xf4, 0xf4));
            let (w, h) = (tw.w as f32, tw.h as f32);
            let s = ((rect.width() - 10.0) / w).min((rect.height() - 10.0) / h);
            let o = rect.min + vec2((rect.width() - w * s) / 2.0, (rect.height() - h * s) / 2.0);
            if let Some(t) = &tw.tex {
                p.image(t.id(), Rect::from_min_size(o, vec2(w * s, h * s)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(64));
            }
            let shown = tw.ready().or_else(|| tw.paths.as_ref().map(|(_, p)| p.clone()));
            let n_pts: usize = shown.as_ref().map_or(0, |l| l.iter().map(|q| q.pts.len()).sum());
            if let Some(list) = &shown {
                let st = Stroke::new(1.2, Color32::from_rgb(0x20, 0x20, 0x28));
                for l in list.iter() {
                    let mut pts: Vec<Pos2> = l.pts.iter().map(|q| o + vec2(q.x as f32 * s, q.y as f32 * s)).collect();
                    if l.closed && pts.len() > 2 {
                        pts.push(pts[0]);
                    }
                    p.add(egui::Shape::line(pts, st));
                }
            }
            egui::Grid::new("trace-grid").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                let o = &mut tw.o;
                let sl = |ui: &mut egui::Ui, key: &str, v: &mut f64, min: f64, max: f64, step: f64, dec: usize| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(format!("{}  {}", tx.t(key), crate::jsmath::to_fixed(*v, dec))).color(MUTED));
                        ui.add(egui::Slider::new(v, min..=max).step_by(step).show_value(false));
                    });
                };
                if o.edges {
                    // Kanten: zwei Schwellen statt hell/dunkel
                    sl(ui, "trace.edgeLo", &mut o.edge_lo, 5.0, 600.0, 5.0, 0);
                    sl(ui, "trace.edgeHi", &mut o.edge_hi, 10.0, 1000.0, 5.0, 0);
                    ui.end_row();
                    if o.edge_lo > o.edge_hi {
                        o.edge_hi = o.edge_lo;
                    }
                    sl(ui, "trace.blur", &mut o.blur, 0.0, 4.0, 1.0, 0);
                    ui.label("");
                } else {
                    sl(ui, "trace.threshold", &mut o.threshold, 1.0, 254.0, 1.0, 0);
                    sl(ui, "trace.blur", &mut o.blur, 0.0, 4.0, 1.0, 0);
                }
                ui.end_row();
                sl(ui, "trace.smooth", &mut o.smooth, 0.2, 4.0, 0.1, 1);
                sl(ui, "trace.minArea", &mut o.min_area, 0.0, 500.0, 5.0, 0);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                crate::controls::check(ui, &mut tw.o.edges, tx.t("trace.edges")).on_hover_text(tx.t("trace.edgesTip"));
                let plain = !tw.o.edges;
                ui.add_enabled(plain, crate::controls::Check::new(&mut tw.o.invert, tx.t("trace.invert")));
                ui.add_enabled(plain, crate::controls::Check::new(&mut tw.o.center, tx.t("trace.center"))).on_hover_text(tx.t("trace.centerTip"));
                ui.label(tx.t("trace.width"));
                ui.add(crate::calcnum::dv(egui::DragValue::new(&mut tw.o.width)).range(1.0..=10000.0).speed(1.0).suffix(" mm"));
            });
            let n = shown.as_ref().map_or(0, |l| l.len());
            let wm = tw.o.width.max(1.0);
            let info = tx.tv(
                "trace.stats",
                &[("n", n.to_string()), ("pts", n_pts.to_string()), ("w", crate::jsmath::to_fixed(wm, 1)), ("h", crate::jsmath::to_fixed(wm * h as f64 / w as f64, 1))],
            );
            ui.label(egui::RichText::new(info).color(MUTED).monospace());
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("dlg.insert")), tw.ready().is_some(), |_| {});
            if c {
                cancel = true;
            }
            if k {
                done = true;
            }
        });
        if !open || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.iw.trace = None;
            return;
        }
        if !done {
            return;
        }
        let Some(tw) = self.iw.trace.take() else { return };
        let Some(paths) = tw.ready() else { return };
        let wm = tw.o.width.max(1.0);
        let info = self.tx.tv("trace.info", &[("n", paths.len().to_string()), ("w", crate::jsmath::to_fixed(wm, 1))]);
        let out = crate::import::from_trace(&self.tx, trace_to_mm(&paths, tw.w, tw.h, wm), info, &tw.name, self.project.bed, &mut self.seed);
        if !out.shapes.is_empty() {
            self.ed.add(&mut self.project, out.shapes);
            self.refresh(false);
        }
        for l in out.lines {
            self.log(l);
        }
    }

    /// genau ein Bild ausgewählt?
    pub(crate) fn image_selected(&self) -> bool {
        self.selected_image().is_some()
    }

    /// die eine ausgewählte Bild-Form (Stelle im aktiven Bett)
    fn selected_image(&self) -> Option<usize> {
        let mut it = self.ed.sel.iter();
        let i = *it.next()?;
        (it.next().is_none() && self.project.shapes().get(i).is_some_and(picture::is_image)).then_some(i)
    }

    /// Bildgravur im Objekt-Reiter (nur bei genau einem ausgewählten Bild): Art, Größe und Zeit, Knopf zum Fenster.
    /// Eingestellt wird wie in der App im Fenster „Bildgravur“ (engwin.rs, auch per Doppelklick auf das Bild)
    pub(crate) fn image_section(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected_image() else { return };
        let t = no_icons(&self.tx.t("eng.title"));
        crate::rpsect::show(ui, "eng.title", &t, true, |ui| self.image_body(ui, i));
    }

    fn image_body(&mut self, ui: &mut egui::Ui, i: usize) {
        let (shape, img) = lite_of(&self.project.shapes()[i]);
        let tx = &self.tx;
        let preset = img.get("preset").and_then(Value::as_str).unwrap_or("");
        let method = img.get("raster").and_then(|r| r.get("method")).and_then(Value::as_str).unwrap_or("");
        let ty = if preset == "custom" { tx.t(&format!("eng.m.{method}")) } else { tx.t(&format!("eng.p.{preset}")) };
        ui.label(egui::RichText::new(format!("{}: {ty}", tx.t("eng.type"))).color(TEXT));
        let layer = layer_for(&self.project, &shape);
        let id = shape.get("id").and_then(Value::as_str).unwrap_or("");
        if let Some(s) = info_text(tx, &shape, &img, layer.as_ref(), self.imgs.shown_burn(id).as_deref()) {
            ui.label(egui::RichText::new(s).color(MUTED).size(10.0));
        }
        if ui.add(egui::Button::new(format!("{}…", no_icons(&tx.t("eng.title")))).min_size(vec2(ui.available_width(), 26.0))).clicked() {
            let ctx = ui.ctx().clone();
            self.open_engrave(&ctx, i);
        }
        if ui.add(egui::Button::new(self.tx.t("cot.open")).min_size(vec2(ui.available_width(), 26.0))).on_hover_text(self.tx.t("cot.openTip")).clicked() {
            self.cut_out_shape(i);
        }
    }

    /// Fenster „Bildgravur“ für die Form `i` öffnen (wie openEngraveDialog); false = kein Bild
    pub(crate) fn open_engrave(&mut self, ctx: &egui::Context, i: usize) -> bool {
        let Some(s) = self.project.shapes().get(i).filter(|s| picture::is_image(s)) else { return false };
        let src = s["img"].get("src").and_then(Value::as_str).unwrap_or("").to_string();
        let k = crate::imgview::src_key(&src);
        let source = match self.imgs.ready(k) {
            Some(x) => Some(x),
            None => self.imgs.source(ctx, &src),
        };
        let Some(source) = source else {
            let m = match self.imgs.failed_key(k) {
                Some(f) => f.text(&self.tx),
                None => self.tx.t("eng.loading"),
            };
            self.log(m);
            return true;
        };
        let (shape, img) = lite_of(s);
        let file = s.get("source").and_then(Value::as_str).unwrap_or("").to_string();
        let layer = layer_for(&self.project, &shape);
        self.iw.eng = Some(crate::engwin::EngWin::new(shape, img, file, layer, source, &src));
        true
    }

    /// Fenster „Bildgravur“: Übernehmen = ein Schritt im Verlauf, Abbrechen = nichts geändert
    fn eng_window(&mut self, ctx: &egui::Context) {
        let Some(w) = self.iw.eng.as_mut() else { return };
        // die Ebene, wie sie jetzt ist: Ihre Füll-Einstellungen können für das Bild gelten
        w.layer = layer_for(&self.project, &w.shape);
        let (act, logs) = crate::engwin::eng_ui(ctx, &self.tx, w);
        for l in logs {
            self.log(l);
        }
        match act {
            None => {}
            Some(false) => self.iw.eng = None,
            Some(true) => {
                let Some(w) = self.iw.eng.take() else { return };
                if apply_engrave(&mut self.project, &mut self.ed, &w.id, w.img.clone()) {
                    self.refresh(false);
                    let m = self.tx.tv("eng.applied", &[("type", type_name(&self.tx, &w.img))]);
                    self.log(m);
                }
            }
        }
    }
}

/// Form ohne das Bild selbst (`src` kann Megabytes groß sein): (id, Ecken, Ebene) und `img` ohne `src`
pub fn lite_of(s: &Value) -> (Value, Value) {
    let img: Map<String, Value> = s["img"].as_object().map(|o| o.iter().filter(|(k, _)| k.as_str() != "src").map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    let mut lite = json!({ "id": s["id"].clone(), "points": s["points"].clone(), "laserLayerId": s.get("laserLayerId").cloned().unwrap_or(Value::Null) });
    if let Some(o) = s.get("laserOverride") {
        lite["laserOverride"] = o.clone();
    }
    (lite, Value::Object(img))
}

/// Name der Gravur für die Meldung `eng.applied` (Vorgabe oder bei eigener Einstellung das Verfahren)
pub fn type_name(tx: &Texts, img: &Value) -> String {
    let preset = img.get("preset").and_then(Value::as_str).unwrap_or("");
    if preset == "custom" {
        let m = img.get("raster").and_then(|r| r.get("method")).and_then(Value::as_str).unwrap_or("");
        tx.t(&format!("eng.m.{m}"))
    } else {
        tx.t(&format!("eng.p.{preset}"))
    }
}

/// „Übernehmen“: neue Einstellungen in die Form mit der Kennung `id` (das Bild bleibt), ein Schritt im Verlauf.
/// false = die Form gibt es nicht mehr oder sie ist kein Bild
pub fn apply_engrave(project: &mut crate::project::Project, ed: &mut crate::edit::Editor, id: &str, img: Value) -> bool {
    let Some(i) = project.shapes().iter().position(|s| picture::is_image(s) && s.get("id").and_then(Value::as_str) == Some(id)) else { return false };
    let before = project.shapes().to_vec();
    if let Some(s) = project.shapes_mut().get_mut(i) {
        merge_img(&mut s["img"], img);
    }
    ed.record_since(project, before);
    true
}

/// Rastergröße, Maße und Zeit (eng.info, mit Hinweis, wenn gröber gerechnet wird); `burn` = gezeigtes Ergebnis
pub fn info_text(tx: &Texts, shape: &Value, img: &Value, layer: Option<&Value>, burn: Option<&picture::Burn>) -> Option<String> {
    let (gw, gh, step) = picture::grid_at(shape, picture::interval_of(shape, img, layer))?;
    let (w, h) = picture::size_mm(shape).unwrap_or((0.0, 0.0));
    let fill = crate::imgscan::fill_of(img, layer);
    // auf einer Ebene „Füllen + Linie“ graviert das Bild mit den Werten der Fläche
    let key = if layer.and_then(|l| l.get("mode")).and_then(Value::as_str) == Some("fill+line") { "fillSpeed" } else { "speed" };
    let speed = layer.and_then(|l| l.get(key)).and_then(Value::as_f64).filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(3000.0);
    let passes = layer.and_then(|l| l.get("passes")).and_then(Value::as_f64).filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(1.0);
    let rows = burn.filter(|b| b.gw == gw && b.gh == gh).map_or(gh as f64, burned_rows);
    let interval = fill.map_or_else(|| img.get("interval").and_then(Value::as_f64).unwrap_or(f64::NAN), |f| f.interval);
    let overscan = img.get("overscan").and_then(Value::as_f64).unwrap_or(f64::NAN);
    // schräge Zeilen und „über Kreuz“ (imgscan.rs): jeder Durchgang mit seinen Zeilen, im Mittel so lang wie Fläche durch Höhe
    let mut runs = vec![(rows, w)];
    if let Some((f, q)) = fill.zip(crate::imgextra::corners(shape)) {
        let run = |a: f64| crate::imgscan::turn(&q, step, a).map_or((rows, w), |t| (t.gh as f64, w * h / (t.gh as f64 * step)));
        runs = crate::imgscan::angles(&f).into_iter().map(run).collect();
    }
    let (rows, w_row) = (runs.iter().map(|r| r.0).sum::<f64>(), runs.iter().map(|r| r.0 * r.1).sum::<f64>() / runs.iter().map(|r| r.0).sum::<f64>().max(1.0));
    let mut s = tx.tv(
        "eng.info",
        &[
            ("gw", gw.to_string()),
            ("gh", gh.to_string()),
            ("w", crate::jsmath::to_fixed(w, 1)),
            ("h", crate::jsmath::to_fixed(h, 1)),
            ("time", time_text(rows, w_row, overscan, speed, passes)),
        ],
    );
    if step > interval + 1e-9 {
        s += &format!(" · {}", tx.tv("eng.coarser", &[("step", crate::jsmath::to_fixed(step, 3))]));
    }
    Some(s)
}

/// Zwischenstand der Regler-Spalte: Bewertung und Verteilung zum Stand der Verbesserung, gezogener Kurvenpunkt
#[derive(Default)]
pub struct CtlCache {
    rating: Option<(String, Vec<(String, String, String, Option<bool>)>, Vec<f64>)>,
    pub curve_drag: Option<usize>,
}

/// Regler-Spalte des Fensters „Bildgravur“ (rechte Seite in engw.rs): Gravurtyp, Effekte, automatisch, Bewertung,
/// Hintergrund/Maske, Verbesserung, Kurve, Verfahren, Ausgabe. Gibt die neuen Werte (`img` ohne `src`, schon so gelesen,
/// wie die Regler sie zeigen) und eine Meldung zurück
/// `layer` = Laser-Ebene des Bildes: Ihre Füll-Einstellungen können auch für das Bild gelten
pub fn controls(ui: &mut egui::Ui, tx: &Texts, img: &Value, layer: Option<&Value>, small: &Small, cache: &mut CtlCache) -> (Option<Value>, Option<String>) {
    let mut new: Option<Value> = None;
    let c0 = fill(img);
    let mut c = c0.clone();
    let preset = img.get("preset").and_then(Value::as_str).unwrap_or("").to_string();
    // Gravurtyp
    ui.label(egui::RichText::new(tx.t("eng.type")).color(MUTED));
    let bw = (ui.available_width() - 8.0) / 3.0;
    for row in picture::ENGRAVE_PRESETS.chunks(3) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &p in row {
                let on = preset == p;
                if ui.add(egui::Button::selectable(on, tx.t(&format!("eng.p.{p}"))).min_size(vec2(bw, 24.0)).truncate()).clicked() {
                    new = Some(apply_preset(img, p, &small.g));
                }
            }
        });
    }
    let desc = if preset == "custom" { tx.t("eng.p.custom") } else { tx.t(&format!("eng.pd.{preset}")) };
    ui.label(egui::RichText::new(desc).color(MUTED).size(10.0));
    ui.label(egui::RichText::new(tx.t("eng.effects")).color(MUTED));
    let fw = (ui.available_width() - 12.0) / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (m, cell) in picture::FX {
            let on = preset == "custom" && c.method == m;
            if ui.add(egui::Button::selectable(on, tx.t(&format!("eng.m.{m}"))).min_size(vec2(fw, 24.0)).truncate()).on_hover_text(tx.t(&format!("eng.m.{m}"))).clicked() {
                new = Some(apply_fx(img, m, cell));
            }
        }
    });
    // automatisch verbessern
    ui.label(egui::RichText::new(no_icons(&tx.t("eng.auto"))).color(MUTED));
    let mut log: Option<String> = None;
    ui.horizontal(|ui| {
        if ui.button(tx.t("eng.autoGentle")).on_hover_text(tx.t("eng.autoGentleTip")).clicked() {
            new = Some(apply_auto(img, &small.g, false));
            log = Some(tx.t("eng.autoDone"));
        }
        if ui.button(tx.t("eng.autoStrong")).on_hover_text(tx.t("eng.autoStrongTip")).clicked() {
            new = Some(apply_auto(img, &small.g, true));
            log = Some(tx.t("eng.autoDoneStrong"));
        }
        if ui.button(no_icons(&tx.t("eng.reset"))).clicked() {
            new = Some(apply_reset(img));
        }
    });
    // Bewertung vorher → nachher (kleine Fassung)
    let akey = serde_json::to_string(&adjust_full(img)).unwrap_or_default();
    if cache.rating.as_ref().is_none_or(|(k, _, _)| *k != akey) {
        cache.rating = Some((akey.clone(), rating(tx, small, img), histogram(small, img)));
    }
    if let Some((_, rows, _)) = &cache.rating {
        egui::Grid::new("eng-rating").num_columns(2).spacing([10.0, 2.0]).show(ui, |ui| {
            ui.label(egui::RichText::new(tx.t("eng.rating")).color(MUTED).strong());
            ui.end_row();
            for (k, a, b, better) in rows {
                ui.label(egui::RichText::new(k).color(MUTED));
                let col = match better {
                    Some(true) => SUCCESS,
                    Some(false) => WARNING,
                    None => TEXT,
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{a} →"));
                    ui.label(egui::RichText::new(b).color(col).strong());
                });
                ui.end_row();
            }
        });
    }
    // Hintergrund, Maske
    crate::controls::check(ui, &mut c.bg, tx.t("eng.bg"));
    if c.bg {
        slider(ui, tx, "eng.bgTol", &mut c.bgt, 1.0, 100.0, 1.0, crate::jsmath::js_num);
    }
    if picture::mask_of(img).is_some() {
        ui.horizontal(|ui| {
            ui.label(tx.t("eng.maskOn"));
            if ui.button(tx.t("eng.maskOff")).clicked() {
                let mut m = img.clone();
                if let Some(o) = m.as_object_mut() {
                    o.shift_remove("mask");
                }
                new = Some(m);
            }
        });
    }
    // Bild verbessern
    egui::CollapsingHeader::new(tx.t("eng.adjust")).id_salt("eng-adjust").default_open(true).show(ui, |ui| {
        let n = crate::jsmath::js_num;
        slider(ui, tx, "eng.brightness", &mut c.br, -100.0, 100.0, 1.0, n);
        slider(ui, tx, "eng.contrast", &mut c.ct, -100.0, 100.0, 1.0, n);
        slider(ui, tx, "eng.gamma", &mut c.ga, 0.3, 3.0, 0.05, |v| crate::jsmath::to_fixed(v, 2));
        slider(ui, tx, "eng.sharpen", &mut c.sh, 0.0, 100.0, 1.0, n);
        slider(ui, tx, "eng.local", &mut c.lc, 0.0, 100.0, 1.0, n);
        slider(ui, tx, "eng.denoise", &mut c.dn, 0.0, 3.0, 1.0, n);
        slider(ui, tx, "eng.black", &mut c.bk, 0.0, 100.0, 1.0, n);
        slider(ui, tx, "eng.white", &mut c.wh, 0.0, 100.0, 1.0, n);
        crate::controls::check(ui, &mut c.inv, tx.t("eng.invert"));
    });
    // Bildkurve
    let mut curve_new: Option<Option<Vec<(f64, f64)>>> = None;
    egui::CollapsingHeader::new(tx.t("eng.curve")).id_salt("eng-curve").default_open(false).show(ui, |ui| {
        let hist = cache.rating.as_ref().map(|r| r.2.clone()).unwrap_or_default();
        curve_new = curve_editor(ui, img, &hist, &mut cache.curve_drag);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tx.t("eng.curveS")).clicked() {
                curve_new = Some(Some(vec![(0.0, 0.0), (0.25, 0.18), (0.75, 0.84), (1.0, 1.0)]));
            }
            if ui.button(tx.t("eng.curveLight")).clicked() {
                curve_new = Some(Some(vec![(0.0, 0.0), (0.3, 0.42), (1.0, 1.0)]));
            }
            if ui.button(tx.t("eng.curveReset")).clicked() {
                curve_new = Some(None);
            }
        });
        ui.label(egui::RichText::new(tx.t("eng.curveHint")).color(MUTED).size(10.0));
    });
    if let Some(cv) = curve_new {
        new = Some(apply_curve(img, cv.as_deref()));
    }
    // Rasterverfahren
    egui::CollapsingHeader::new(tx.t("eng.expert")).id_salt("eng-expert").default_open(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tx.t("eng.method"));
            crate::controls::combo("eng-m").selected_text(tx.t(&format!("eng.m.{}", c.method))).show_ui(ui, |ui| {
                for m in picture::RASTER_METHODS {
                    ui.selectable_value(&mut c.method, m.to_string(), tx.t(&format!("eng.m.{m}")));
                }
            });
        });
        if picture::CELL_METHODS.contains(&c.method.as_str()) {
            slider(ui, tx, "eng.cell", &mut c.cell, 2.0, 20.0, 1.0, crate::jsmath::js_num);
            slider(ui, tx, "eng.angle", &mut c.ang, 0.0, 90.0, 1.0, |v| format!("{}°", crate::jsmath::js_num(v)));
        }
        if c.method == "threshold" {
            slider(ui, tx, "eng.threshold", &mut c.thr, 1.0, 99.0, 1.0, |v| format!("{} %", crate::jsmath::js_num(v)));
        }
    });
    // Ausgabe
    egui::CollapsingHeader::new(tx.t("eng.output")).id_salt("eng-output").default_open(true).show(ui, |ui| {
        let fill = layer_fill(ui, tx, layer, &mut c.lay);
        ui.add_enabled_ui(!fill, |ui| ui.horizontal(|ui| {
            ui.label(tx.t("eng.interval"));
            ui.label(egui::RichText::new(format!("({} DPI)", crate::jsmath::js_num(crate::jsmath::js_round(25.4 / c0.int.clamp(0.03, 1.0))))).color(MUTED));
            ui.add(crate::calcnum::dv(egui::DragValue::new(&mut c.int)).range(0.03..=1.0).speed(0.005).max_decimals(3));
        }));
        if c.method == "gray" {
            ui.horizontal(|ui| {
                ui.label(tx.t("eng.minPower"));
                ui.add(crate::calcnum::dv(egui::DragValue::new(&mut c.minp)).range(0.0..=100.0).speed(1.0));
            });
        }
        ui.horizontal(|ui| {
            ui.label(tx.t("eng.overscan"));
            ui.add(crate::calcnum::dv(egui::DragValue::new(&mut c.over)).range(0.0..=20.0).speed(0.1).max_decimals(2));
        });
    });
    if new.is_none() && c != c0 {
        new = Some(read(img, &c));
    } else if let Some(n) = new.take() {
        // wie im Fenster: nach einem Knopf die Regler neu gefüllt und wieder gelesen
        new = Some(read(&n, &fill(&n)));
    }
    (new.filter(|n| n != img), log)
}

/// neue Werte (ohne `src`) in `img` übernehmen: `src` bleibt an seiner Stelle, Felder in der bisherigen Reihenfolge,
/// fehlende fallen weg (z. B. die Maske), neue kommen hinten dran – wie `Object.assign` auf das alte Objekt
pub fn merge_img(old: &mut Value, n: Value) {
    let Value::Object(mut n) = n else { return };
    let prev = std::mem::take(old).as_object().cloned().unwrap_or_default();
    let mut out = Map::new();
    for (k, v) in prev {
        if k == "src" {
            out.insert(k, v);
        } else if let Some(nv) = n.shift_remove(&k) {
            out.insert(k, nv);
        }
    }
    for (k, v) in n {
        out.insert(k, v);
    }
    *old = Value::Object(out);
}

/// Laser-Ebene einer Form (layerForShape: eigene, sonst die erste)
fn layer_for(p: &crate::project::Project, s: &Value) -> Option<Value> {
    picture::layer_of(p.data.get("laserLayers")?.as_array()?, picture::active_layer().as_deref(), s)
}

/// Haken „Füll-Einstellungen der Laser-Ebene“ mit dem, was die Ebene vorgibt; true = sie gelten, der eigene Linienabstand nicht
fn layer_fill(ui: &mut egui::Ui, tx: &Texts, layer: Option<&Value>, on: &mut bool) -> bool {
    let Some(l) = layer else { return false };
    let name: String = crate::simtab::clean_line(l.get("name").and_then(Value::as_str).unwrap_or("")).chars().take(40).collect();
    crate::controls::check(ui, on, tx.t("eng.layerFill")).on_hover_text(tx.t("eng.layerFillTip"));
    if !*on {
        return false;
    }
    let fill = crate::imgscan::fill_of(&json!({ crate::imgscan::KEY: true }), layer);
    let note = match &fill {
        Some(f) => tx.tv("eng.layerFillInfo", &[
            ("name", name),
            ("iv", crate::jsmath::js_num(f.interval)),
            ("ang", crate::jsmath::js_num(f.angle)),
            ("kind", tx.t(if f.cross { "laser.fillKind.cross" } else { "laser.fillKind.lines" })),
        ]),
        None => tx.tv("eng.layerNoFill", &[("name", name)]),
    };
    ui.add(egui::Label::new(egui::RichText::new(note).color(MUTED).size(10.0)).wrap());
    fill.is_some()
}

/// Schieber mit Beschriftung „Name Wert“ (wie .eng-sl)
fn slider(ui: &mut egui::Ui, tx: &Texts, key: &str, v: &mut f64, min: f64, max: f64, step: f64, show: impl Fn(f64) -> String) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(format!("{} {}", tx.t(key), show(*v))).color(MUTED).size(10.5));
    });
    let w = ui.available_width();
    ui.spacing_mut().slider_width = w - 8.0;
    ui.add(egui::Slider::new(v, min..=max).step_by(step).show_value(false));
}

/// Bewertung (rating): Kontrast, Detail, Helligkeit, ganz schwarz/weiß – vorher → nachher
fn rating(tx: &Texts, s: &Small, img: &Value) -> Vec<(String, String, String, Option<bool>)> {
    let before = imgextra::stats(&s.g, s.w, s.h);
    let after = match picture::adjust_of(&Value::Object(adjust_full(img))) {
        Some(a) => imgextra::stats(&imgraster::apply_adjust(&s.g, s.w, s.h, &a), s.w, s.h),
        None => before,
    };
    let pct = |v: f64| format!("{} %", crate::jsmath::js_num(crate::jsmath::js_round(v * 100.0)));
    let f1 = |v: f64| crate::jsmath::to_fixed(v * 100.0, 1);
    let (bm, bc, bd, bcl) = (before[0], before[1], before[2], before[3]);
    let (am, ac, ad, acl) = (after[0], after[1], after[2], after[3]);
    vec![
        (tx.t("eng.r.contrast"), pct(bc * 2.0), pct(ac * 2.0), Some(ac >= bc - 0.005)),
        (tx.t("eng.r.detail"), f1(bd), f1(ad), Some(ad >= bd - 0.001)),
        (tx.t("eng.r.mean"), pct(bm), pct(am), None),
        (tx.t("eng.r.clipped"), pct(bcl), pct(acl), Some(acl <= 0.05f64.max(bcl + 0.01))),
    ]
}

/// Verteilung der Helligkeit nach der Verbesserung ohne Kurve (64 Stufen, höchste = 1)
fn histogram(s: &Small, img: &Value) -> Vec<f64> {
    let mut a = adjust_full(img);
    a.shift_remove("curve");
    let Some(adj) = picture::adjust_of(&Value::Object(a)) else { return vec![] };
    let g = imgraster::apply_adjust(&s.g, s.w, s.h, &adj);
    let mut h = vec![0f64; 64];
    for v in g {
        let f = ((v as f64) * 64.0).floor();
        let i = if f.is_nan() { f } else { f.min(63.0) };
        if i >= 0.0 {
            h[i as usize] += 1.0;
        }
    }
    let mx = h.iter().cloned().fold(1.0, f64::max);
    h.iter().map(|v| (v / mx) as f32 as f64).collect()
}

/// Bildkurve zum Ziehen: Klick = Punkt dazu, Ziehen = biegen, Doppelklick = Punkt weg (Anfang/Ende bleiben am Rand).
/// Gibt die neue Kurve, wenn sich etwas geändert hat
fn curve_editor(ui: &mut egui::Ui, img: &Value, hist: &[f64], drag: &mut Option<usize>) -> Option<Option<Vec<(f64, f64)>>> {
    const PAD: f32 = 10.0;
    let w = ui.available_width().min(300.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 0.7), Sense::click_and_drag());
    let to_c = |x: f64, y: f64| pos2(rect.min.x + PAD + x as f32 * (rect.width() - 2.0 * PAD), rect.max.y - PAD - y as f32 * (rect.height() - 2.0 * PAD));
    let from_c = |p: Pos2| {
        (
            (((p.x - rect.min.x - PAD) / (rect.width() - 2.0 * PAD)) as f64).clamp(0.0, 1.0),
            (((rect.max.y - PAD - p.y) / (rect.height() - 2.0 * PAD)) as f64).clamp(0.0, 1.0),
        )
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4, Color32::from_rgb(0x0d, 0x0d, 0x12));
    for (i, v) in hist.iter().enumerate() {
        let (a, b) = (to_c(i as f64 / 64.0, 0.0), to_c((i as f64 + 1.0) / 64.0, v * 0.9));
        p.rect_filled(Rect::from_min_max(pos2(a.x, b.y), pos2(b.x, a.y)), 0.0, Color32::from_rgba_unmultiplied(160, 150, 200, 56));
    }
    let grid = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
    for k in 1..4 {
        let k = k as f64 / 4.0;
        p.line_segment([to_c(k, 0.0), to_c(k, 1.0)], grid);
        p.line_segment([to_c(0.0, k), to_c(1.0, k)], grid);
    }
    p.extend(egui::Shape::dashed_line(&[to_c(0.0, 0.0), to_c(1.0, 1.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 46)), 4.0, 4.0));
    let pts = curve_pts(img);
    let lut = imgraster::curve_lut(&pts.iter().map(|&(x, y)| vec![x, y]).collect::<Vec<_>>());
    let line: Vec<Pos2> = lut.iter().enumerate().map(|(i, &v)| to_c(i as f64 / 255.0, v as f64)).collect();
    p.add(egui::Shape::line(line, Stroke::new(2.0, Color32::from_rgb(0xa7, 0x8b, 0xff))));
    for (i, &(x, y)) in pts.iter().enumerate() {
        let fill = if *drag == Some(i) { Color32::WHITE } else { theme::ACCENT };
        p.circle(to_c(x, y), 5.0, fill, Stroke::new(1.5, Color32::WHITE));
    }
    let near = |q: Pos2| pts.iter().position(|&(x, y)| to_c(x, y).distance(q) < 9.0);
    let mut out = None;
    if resp.double_clicked() {
        if let Some(q) = resp.interact_pointer_pos() {
            if let Some(i) = near(q).filter(|&i| i > 0 && i < pts.len() - 1) {
                let mut list = pts.clone();
                list.remove(i);
                out = Some(Some(list));
            }
        }
        *drag = None;
        return out;
    }
    if resp.drag_started() || (resp.clicked() && drag.is_none()) {
        if let Some(q) = resp.interact_pointer_pos() {
            match near(q) {
                Some(i) => *drag = Some(i),
                None => {
                    let np = from_c(q);
                    let mut list = pts.clone();
                    list.push(np);
                    list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    *drag = list.iter().position(|q| *q == np);
                    out = Some(Some(list));
                }
            }
        }
    }
    if let (Some(i), true) = (*drag, resp.dragged()) {
        if let Some(q) = resp.interact_pointer_pos() {
            let np = from_c(q);
            let mut list = pts.clone();
            let last = list.len() - 1;
            if i <= last {
                let x = if i == 0 {
                    0.0
                } else if i == last {
                    1.0
                } else {
                    (list[i + 1].0 - 0.01).min((list[i - 1].0 + 0.01).max(np.0))
                };
                list[i] = (x, np.1);
                out = Some(Some(list));
            }
        }
    }
    if resp.drag_stopped() || (!resp.dragged() && !ui.input(|i| i.pointer.any_down())) {
        *drag = None;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a photo goes on the layer for engraving, never on the one that cuts: right after the start and in a new project
    #[test]
    fn a_new_image_is_engraved_and_not_cut() {
        let mut t = crate::slots::tests::app();
        for round in 0..2 {
            if round == 1 {
                t.app.new_project();
            }
            let mut frame = eframe::Frame::_new_kittest();
            let app = &mut t.app;
            let _ = t.ctx.run_ui(Default::default(), |ui| eframe::App::ui(app, ui, &mut frame));
            app.insert_engrave_image(&t.ctx, "a.png", &crate::samplewin::png("mug"));
            let s = app.project.shapes().last().unwrap().clone();
            let l = layer_for(&app.project, &s).unwrap();
            assert_eq!((l["mode"].as_str(), l["speed"].as_f64()), (Some("fill"), Some(3000.0)), "{round}: {l}");
            assert_eq!(app.iw.eng.as_ref().unwrap().layer.as_ref().unwrap()["id"], l["id"]);
        }
    }

    #[test]
    fn merge_keeps_the_picture_and_the_order() {
        let mut old = json!({ "src": "data:x", "pw": 1, "mask": [], "interval": 0.1 });
        merge_img(&mut old, json!({ "pw": 2, "interval": 0.2, "bg": { "on": true } }));
        assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"src":"data:x","pw":2,"interval":0.2,"bg":{"on":true}}"#);
    }

    #[test]
    fn range_inputs_round_like_html() {
        assert_eq!(range(Some(1.37), 0.3, 3.0, 0.05), 1.35);
        assert_eq!(range(Some(1.375), 0.3, 3.0, 0.05), 1.4, "Gleichstand: nach oben");
        assert_eq!(range(None, 0.3, 3.0, 0.05), 1.65, "keine Zahl: Mitte");
        assert_eq!(range(Some(250.0), -100.0, 100.0, 1.0), 100.0);
        assert_eq!(range(Some(-0.4), -100.0, 100.0, 1.0), 0.0);
        assert_eq!(range(None, 0.0, 100.0, 1.0), 50.0);
    }

    /// fill und read wie im Fenster: Schwarz-/Weißpunkt auf ganze Prozent, Weißpunkt mindestens Schwarz + 2,
    /// Verfahren geändert → eigene Einstellung, Kurve bleibt, Zahlen in die Grenzen
    #[test]
    fn fill_and_read_like_engw() {
        let img = json!({ "src": "data:x", "pw": 10, "ph": 5, "preset": "photo",
            "raster": { "method": "jarvis", "threshold": 0.5, "cell": 6, "angle": 0 },
            "adjust": { "black": 0.012, "white": 0.013, "gamma": 1.37, "brightness": 0, "contrast": 0, "sharpen": 35, "denoise": 0, "invert": false, "local": 28, "curve": [[0, 0], [0.5, 0.6], [1, 1]] },
            "interval": 0.1, "minPower": 0, "overscan": 2, "mask": [[{ "u": 0, "v": 0 }]] });
        let c = fill(&img);
        assert_eq!((c.bk, c.wh, c.ga, c.lc, c.bgt, c.thr, c.cell), (1.0, 1.0, 1.35, 28.0, 20.0, 50.0, 6.0));
        let out = read(&img, &c);
        assert_eq!(out["adjust"], json!({ "brightness": 0, "contrast": 0, "gamma": 1.35, "sharpen": 35, "local": 28, "denoise": 0,
            "black": 0.01, "white": 0.03, "invert": false, "curve": [[0, 0], [0.5, 0.6], [1, 1]] }));
        assert_eq!(out["raster"], json!({ "method": "jarvis", "cell": 6, "angle": 0, "threshold": 0.5 }));
        assert_eq!(out["bg"], json!({ "on": false, "tol": 20 }));
        assert_eq!((out["preset"].clone(), out["src"].clone(), out["mask"].clone()), (json!("photo"), json!("data:x"), img["mask"].clone()));
        let c2 = Ctl { method: "bayer".into(), int: 5.0, over: -1.0, ..c };
        let out2 = read(&img, &c2);
        assert_eq!((out2["preset"].clone(), out2["interval"].clone(), out2["overscan"].clone()), (json!("custom"), json!(1), json!(0)));
        // gelesen und wieder gezeigt: gleiche Regler
        assert_eq!(fill(&out), Ctl { wh: 3.0, ..fill(&img) });
        // Haken „Füll-Einstellungen der Laser-Ebene“: nur gespeichert, wenn er an ist
        assert!(!c.lay && out.get(crate::imgscan::KEY).is_none());
        let on = read(&img, &Ctl { lay: true, ..fill(&img) });
        assert!(crate::imgscan::wants(&on) && fill(&on).lay);
        let mut shape = on.clone();
        merge_img(&mut shape, read(&on, &Ctl { lay: false, ..fill(&on) }));
        assert!(shape.get(crate::imgscan::KEY).is_none(), "{shape}");
    }

    #[test]
    fn buttons_like_engw() {
        let img = json!({ "raster": { "method": "halftone", "threshold": 0.5, "cell": 5, "angle": 45 }, "adjust": { "invert": true, "curve": [[0, 0], [1, 0.5]] } });
        let fx = apply_fx(&img, "crosshatch", 6.0);
        assert_eq!((fx["preset"].clone(), fx["raster"].clone()), (json!("custom"), json!({ "method": "crosshatch", "threshold": 0.5, "cell": 6, "angle": 0 })));
        assert_eq!(apply_fx(&img, "waves", 6.0)["raster"]["angle"], json!(45));
        let r = apply_reset(&img);
        assert_eq!(r["adjust"], json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": true }));
        let g: Vec<f32> = (0..400).map(|i| (i as f32) / 399.0).collect();
        let a = apply_auto(&img, &g, true);
        assert_eq!((a["adjust"]["invert"].clone(), a["adjust"]["sharpen"].clone()), (json!(true), json!(35)));
        assert!(a["adjust"].get("curve").is_none());
        let p = apply_preset(&img, "bw", &g);
        assert_eq!((p["preset"].clone(), p["raster"]["method"].clone()), (json!("bw"), json!("threshold")));
        assert_eq!(p["adjust"], json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false }));
        // Kurve: auf 3 Stellen, Diagonale = keine Kurve
        let c = apply_curve(&img, Some(&[(0.0, 0.0), (0.33333, 0.5), (1.0, 1.0)]));
        assert_eq!(c["adjust"]["curve"], json!([[0, 0], [0.333, 0.5], [1, 1]]));
        assert!(apply_curve(&img, Some(&[(0.0, 0.0), (1.0, 1.0)]))["adjust"].get("curve").is_none());
        assert!(apply_curve(&img, None)["adjust"].get("curve").is_none());
    }

    #[test]
    fn time_and_rows_like_the_window() {
        assert_eq!(time_text(100.0, 50.0, 2.0, 3000.0, 1.0), "2 min");
        assert_eq!(time_text(10.0, 50.0, 2.0, 3000.0, 1.0), "< 1 min");
        assert_eq!(time_text(5000.0, 100.0, 2.0, 3000.0, 1.0), "2 h 53 min");
        assert_eq!(time_text(5000.0, 100.0, 2.0, 0.0, 2.0), "17333 h 20 min", "Vorschub mindestens 1 mm/min");
        let b = picture::Burn { burn: vec![0.0, 0.0, 0.0, 0.5, 0.0, 0.003], gw: 2, gh: 3, step: 0.1 };
        assert_eq!(burned_rows(&b), 1.0);
        assert_eq!(no_icons("🖼️ Engrave (photo)"), "Engrave (photo)");
        assert_eq!(no_icons("↺ Reset"), "Reset");
    }

    #[test]
    fn trace_gray_and_mm_like_trace_window() {
        let img = picture::Rgba { w: 4, h: 2, px: vec![255, 0, 0, 255, 0, 0, 0, 0, 10, 20, 30, 255, 0, 0, 0, 255, 1, 1, 1, 255, 2, 2, 2, 255, 3, 3, 3, 255, 4, 4, 4, 255] };
        let (g, w, h, _) = trace_gray(&img);
        assert_eq!((w, h), (4, 2));
        assert_eq!(g[0], (0.299 * 255.0) as f32);
        assert_eq!(g[1], 255.0, "durchsichtig = weiß");
        let p = vec![imagetrace::TracePath { pts: vec![crate::importplt::Pt { x: 0.0, y: 0.0 }, crate::importplt::Pt { x: 4.0, y: 2.0 }], closed: false }];
        assert_eq!(trace_to_mm(&p, 4, 2, 40.0), vec![(vec![[0.0, 20.0], [40.0, 0.0]], false)]);
    }
}
