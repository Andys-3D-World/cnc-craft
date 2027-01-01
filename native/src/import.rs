//! DATEI-IMPORT im Probestück – dasselbe wie die Import-Zentrale der App (src-ui/impmgr.rs, build_shapes/insert_result),
//! nur ohne Fenster: Bytes oder Text hinein, fertige Formen (Welt-Pixel, mm × 2, Y nach oben) und Meldungen heraus.
//! - Leser: DXF (importdxf.rs), SVG (svgdoc.rs), PDF/AI (importpdf.rs), EPS (importeps.rs), HPGL/PLT und G-Code (importplt.rs) – unverändert aus der App
//! - Linien zu Konturen verbinden (importjoin.rs, Toleranz 0,01 mm), Außen/Innen nach Verschachtelung (G-Code: „auf der Linie“),
//!   jedes Teil eine Gruppe (editmath.rs, Teile erkennen), liegt etwas außerhalb des Betts: alles nach X10/Y10
//! - Bilder liest picture.rs, 3D-Modelle stlwin.rs (auch beim Neu-Einlesen), Platinen pcbwin.rs – der Aufrufer leitet
//!   sie vorher um; hier kommen sie an, gibt es `nat.notYet`.
//! - DXF-Texte (TEXT/MTEXT/ATTRIB, Formatierung entfernt in importdxf.rs) werden wie in der App mit der Schrift Arial in
//!   Konturen umgewandelt (fontlib.rs/textshape.rs statt Browser-Bild), je Text eine Gruppe „text-…“, Herkunft mit Handle#n
//! Fremde Dateien: kein unwrap auf Leser-Ergebnissen, Punkte ohne Zahl fallen weg; Dateinamen stehen nur im Feld `source`
//! und in Meldungen, nie in etwas Ausführbarem.
use crate::edit::{circle, new_id, polyline};
use crate::importjoin::{self, ImpPath, Origin};
use crate::modelcore::EXTS as MODEL;
use crate::texts::Texts;
use crate::textshape::{TextParams, Traced};
use crate::{editmath, importdxf, importeps, importpdf, importplt, shapes, svgdoc};
use serde_json::{json, Value};

/// Welt-Pixel je Millimeter (MM_TO_PIXEL der App)
const MM_TO_PX: f64 = 2.0;
/// Toleranz beim Verbinden offener Linien (mm), wie `joinPaths(res.paths, 0.01)`
const JOIN_TOL: f64 = 0.01;
/// größte Datei, die das Probestück einliest (die App hat keine feste Grenze; das hier schützt vor Speicherüberlauf)
pub const MAX_FILE: u64 = 256 * 1024 * 1024;

pub const VECTOR: [&str; 9] = ["svg", "dxf", "pdf", "ai", "eps", "ps", "plt", "hpgl", "hpg"];
/// so groß wird eine Bohrung aus G-Code gezeichnet (mm, Radius); gebohrt wird die Mitte
const BORE_R: f64 = 1.5;
pub const GCODE: [&str; 6] = ["nc", "gcode", "gc", "tap", "ngc", "cnc"];
pub const IMAGE: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "avif", "tif", "tiff"];
const PCB: [&str; 17] = ["gbr", "ger", "gtl", "gbl", "gko", "gm1", "gm3", "gml", "cmp", "sol", "pho", "drl", "xln", "exc", "drd", "zip", "txt"];

/// Ergebnis eines Imports: fertige Formen und die Meldungen für die Konsole (schon übersetzt, in der Reihenfolge der App)
pub struct Out {
    pub shapes: Vec<Value>,
    pub lines: Vec<String>,
}

/// Was ein Leser findet (mm, Y nach oben), noch ohne Formen
struct Res {
    /// Linien mit ihrer Herkunft in der Datei (DXF-Handle bzw. SVG-id, Ebene) für „Zeichnung neu einlesen“
    paths: Vec<(Vec<[f64; 2]>, bool, Origin)>,
    circles: Vec<([f64; 3], Origin)>,
    /// Texte (nur DXF): werden mit der Schrift Arial in Konturen umgewandelt
    texts: Vec<importdxf::Text>,
    warnings: Vec<String>,
    info: String,
}

/// Bild-Datei? (die liest picture.rs, nicht `import`)
pub fn is_image(name: &str) -> bool {
    IMAGE.contains(&ext_of(name).as_str())
}

/// Nachgezeichnete Linien (mm, Y nach oben) wie ein Vektor-Import einfügen: verbinden, Außen/Innen, aufs Bett
pub fn from_trace(tx: &Texts, paths: Vec<(Vec<[f64; 2]>, bool)>, info: String, name: &str, bed: [f64; 2], seed: &mut u64) -> Out {
    let paths = paths.into_iter().map(|(p, c)| (p, c, Origin::default())).collect();
    build(tx, Res { paths, circles: Vec::new(), texts: Vec::new(), warnings: Vec::new(), info }, name, true, bed, seed)
}

/// Farbig nachgezeichnetes Bild (mm, Y nach oben): je Farbe eine Liste von Umrissen (Punkte, ist ein Loch). Jede Farbe wird für
/// sich in Teile gruppiert (Umriss mit seinen Löchern)
pub fn from_colors(colors: &[Vec<(Vec<[f64; 2]>, bool)>], name: &str, seed: &mut u64) -> Vec<Vec<Value>> {
    let source: String = name.chars().take(120).collect();
    colors
        .iter()
        .map(|rings| {
            let mut made: Vec<Value> = rings
                .iter()
                .map(|(pts, hole)| {
                    let px: Vec<shapes::Pt> = pts.iter().map(|p| shapes::Pt { x: p[0] * MM_TO_PX, y: p[1] * MM_TO_PX }).collect();
                    let mut s = polyline(seed, &px, true, if *hole { "inside" } else { "outside" });
                    s["source"] = source.clone().into();
                    s
                })
                .collect();
            assign_parts(&mut made, seed);
            made
        })
        .collect()
}

/// Endung klein, ohne Punkt (`name.split(".").pop().toLowerCase()`)
pub fn ext_of(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_lowercase()
}

/// Endungen für den Dateidialog (klein und groß, wie die App)
pub fn dialog_exts(list: &[&str]) -> Vec<String> {
    list.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect()
}

/// Dateidialog „Importieren“: Text-Schlüssel und Endungen je Zeile, zuerst alle zusammen. Was hier fehlt, kann man nicht
/// auswählen (so war es mit den Platinen-Dateien, Issue #49)
pub fn dialog_filters() -> Vec<(&'static str, Vec<String>)> {
    let kinds: [(&str, Vec<&str>); 7] = [
        ("imp.fVector", VECTOR.to_vec()),
        ("imp.fImage", IMAGE.to_vec()),
        ("stl.dlgFilter", MODEL.to_vec()),
        ("pcb.filter", crate::pcbcore::EXTS.to_vec()),
        ("rp.gcode", GCODE.to_vec()),
        ("imp.fProject", vec!["cncc"]),
        ("lb.filter", crate::lbrnopen::EXTS.to_vec()),
    ];
    let all: Vec<&str> = kinds.iter().flat_map(|k| k.1.iter().copied()).collect();
    std::iter::once(("imp.fAll", all)).chain(kinds).map(|(k, e)| (k, dialog_exts(&e))).collect()
}

/// Text einer Datei: erst UTF-8 (eine Marke am Anfang fällt weg), sonst Windows-1252 (ältere DXF-Dateien)
pub fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.strip_prefix('\u{feff}').unwrap_or(s).to_string(),
        Err(_) => bytes.iter().map(|&b| cp1252(b)).collect(),
    }
}

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜',
        '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

fn fixed1(x: f64) -> String {
    format!("{x:.1}")
}

fn to_pts(list: &[importplt::Pt]) -> Vec<[f64; 2]> {
    list.iter().map(|p| [p.x, p.y]).collect()
}

/// Herkunft aus dem DXF-Leser (Handles, Ebene)
fn dxf_origin(o: &importdxf::Origin) -> Origin {
    Origin { keys: o.keys.clone(), layer: o.layer.clone() }
}
/// Herkunft aus dem SVG-Leser wie `origin(key, layer)` in svgImport.ts
fn svg_origin(key: &Option<String>, layer: &Option<String>) -> Origin {
    Origin { keys: key.clone().map(|k| vec![k]), layer: layer.clone() }
}

// =====================================================================
// LESER (je Format eine Funktion: Text/Bytes → Res oder Fehlertext)
// =====================================================================

/// Was die DXF-Datei selbst nicht zeigt: „12× Hilfslinien, 3× Papierbereich“. Ebenen-Namen sind fremder Text: gekürzt, ohne Steuerzeichen
fn hidden_list(tx: &Texts, h: &importdxf::Hidden) -> String {
    const MAX: usize = 12;
    let name = |s: &str| -> String {
        let mut t: String = s.chars().filter(|c| !c.is_control()).take(60).collect();
        if s.chars().count() > 60 {
            t.push('…');
        }
        t
    };
    let mut l: Vec<String> = h.layers.iter().take(MAX).map(|(k, n)| format!("{n}× {}", name(k))).collect();
    if h.layers.len() > MAX {
        l.push("…".into());
    }
    for (n, key) in [(h.paper, "dxf.hiddenPaper"), (h.single, "dxf.hiddenSingle")] {
        if n > 0 {
            l.push(format!("{n}× {}", tx.t(key)));
        }
    }
    l.join(", ")
}

fn read_dxf(tx: &Texts, text: &str) -> Result<Res, String> {
    let p = importdxf::parse_dxf(text).map_err(|e| if e == "tooBig" { tx.t("dxf.errTooBig") } else { e })?;
    if p.binary {
        return Err(tx.t("dxf.errBinary"));
    }
    let unit = |u: f64| -> String {
        let (key, name): (&str, &str) = match u as i64 {
            1 => ("dxf.unit.inch", ""),
            2 => ("dxf.unit.feet", ""),
            4 => ("", "mm"),
            5 => ("", "cm"),
            6 => ("", "m"),
            8 => ("", "µin"),
            9 => ("", "mil"),
            10 => ("", "yd"),
            13 => ("", "µm"),
            14 => ("", "dm"),
            _ => ("dxf.unit.none", ""),
        };
        if key.is_empty() { name.to_string() } else { tx.t(key) }
    };
    let skipped: Vec<&str> = p.skipped.iter().map(|(k, _)| k.as_str()).collect();
    let list = |v: &[(String, usize)], skip: bool| -> String {
        v.iter().filter(|(k, _)| !skip || !skipped.contains(&k.as_str())).map(|(k, n)| format!("{n}× {k}")).collect::<Vec<_>>().join(", ")
    };
    let mut warnings = Vec::new();
    let skipped_list = list(&p.skipped, false);
    if !skipped_list.is_empty() {
        warnings.push(tx.tv("dxf.skipped", &[("list", skipped_list)]));
    }
    if !p.hidden.is_empty() {
        warnings.push(tx.tv(if p.hidden.all { "dxf.hiddenAll" } else { "dxf.hidden" }, &[("list", hidden_list(tx, &p.hidden))]));
    }
    if p.units == 0.0 {
        warnings.push(tx.t("dxf.noUnits"));
    }
    Ok(Res {
        paths: p.paths.iter().map(|q| (to_pts(&q.pts), q.closed, dxf_origin(&q.origin))).collect(),
        circles: p.circles.iter().map(|c| ([c.cx, c.cy, c.r], dxf_origin(&c.origin))).collect(),
        texts: p.texts,
        warnings,
        info: format!("DXF ({}): {}", unit(p.units), list(&p.counts, true)),
    })
}

fn read_svg(tx: &Texts, text: &str) -> Result<Res, String> {
    let d = svgdoc::read(text).map_err(|e| tx.t(if e == "tooBig" { "svg.errTooBig" } else { "svg.errInvalid" }))?;
    let mut warnings = Vec::new();
    for (n, key) in [(d.skipped_path, "svg.pathSkipped"), (d.skipped_text, "svg.textSkipped"), (d.skipped_image, "svg.imageSkipped"), (d.clipped, "imp.clipped")] {
        if n > 0 {
            warnings.push(tx.tv(key, &[("n", n.to_string())]));
        }
    }
    let res_paths = d.paths.len();
    let res_circles = d.circles.len();
    let mut info = tx.tv("svg.info", &[("paths", res_paths.to_string()), ("circles", res_circles.to_string())]);
    // Größe laut Datei (0 oder fehlend: Pixel zu 96 DPI)
    match d.w_mm.filter(|w| *w != 0.0 && !w.is_nan()) {
        Some(w) => info.push_str(&format!(", {}", tx.tv("svg.doc", &[("w", fixed1(w)), ("h", fixed1(d.h_mm.unwrap_or(0.0)))]))),
        None => info.push_str(&format!(", {}", tx.t("svg.px"))),
    }
    Ok(Res {
        paths: d.paths.iter().map(|s| (s.pts.iter().map(|&(x, y)| [x, y]).collect(), s.closed, svg_origin(&s.key, &s.layer))).collect(),
        circles: d.circles.iter().map(|c| (c.c, svg_origin(&c.key, &c.layer))).collect(),
        texts: Vec::new(),
        warnings,
        info,
    })
}

fn read_pdf(tx: &Texts, bytes: &[u8]) -> Result<Res, String> {
    let p = importpdf::parse_pdf(bytes);
    match p.kind {
        // alte .ai-Datei: PostScript wie in einer EPS
        "postscript" => return read_eps(tx, bytes),
        "notpdf" => return Err(tx.t("pdf.errNotPdf")),
        _ => {}
    }
    let missing = (p.missing > 0).then(|| tx.tv("pdf.missing", &[("n", p.missing.to_string())]));
    let hidden = (p.hidden > 0).then(|| tx.tv("pdf.hidden", &[("n", p.hidden.to_string())]));
    if p.contents == 0 || (p.paths.is_empty() && hidden.is_some()) {
        return Err([Some(tx.t("pdf.errNoVectors")), missing, hidden].into_iter().flatten().collect::<Vec<_>>().join(" "));
    }
    let mut warnings: Vec<String> = missing.into_iter().chain(hidden).collect();
    if p.clipped > 0 {
        warnings.push(tx.tv("imp.clipped", &[("n", p.clipped.to_string())]));
    }
    if p.off_page > 0 {
        warnings.push(tx.tv("pdf.offPage", &[("n", p.off_page.to_string())]));
    }
    if p.text_blocks > 0 {
        warnings.push(tx.t("pdf.textSkipped"));
    }
    if p.skipped_filters > 0 {
        warnings.push(tx.tv("pdf.filterSkipped", &[("n", p.skipped_filters.to_string())]));
    }
    if p.contents > 1 {
        warnings.push(tx.tv("pdf.multiple", &[("n", p.contents.to_string())]));
    }
    Ok(Res {
        info: tx.tv("pdf.info", &[("n", p.paths.len().to_string())]),
        paths: p.paths.iter().map(|q| (to_pts(&q.pts), q.closed, Origin::default())).collect(),
        circles: vec![],
        texts: Vec::new(),
        warnings,
    })
}

/// EPS, PS und alte AI-Dateien. Manche Programme schreiben ein PDF mit der Endung .eps
fn read_eps(tx: &Texts, bytes: &[u8]) -> Result<Res, String> {
    if bytes.starts_with(b"%PDF") {
        return read_pdf(tx, bytes);
    }
    let p = importeps::parse_eps(bytes);
    if !p.ps {
        return Err(tx.t("eps.errNot"));
    }
    if p.paths.is_empty() {
        return Err(tx.t(if p.cut { "eps.errBig" } else if p.images > 0 { "eps.errPicture" } else { "eps.errNone" }));
    }
    let mut warnings: Vec<String> = [(p.cut, "eps.cut"), (p.texts > 0, "eps.text"), (p.images > 0, "eps.picture"), (p.pages, "eps.pages")].iter().filter(|w| w.0).map(|w| tx.raw(w.1).to_string()).collect();
    if p.clipped > 0 {
        warnings.push(tx.tv("imp.clipped", &[("n", p.clipped.to_string())]));
    }
    Ok(Res {
        info: tx.tv("eps.info", &[("n", p.paths.len().to_string())]),
        paths: p.paths.iter().map(|q| (to_pts(&q.pts), q.closed, Origin::default())).collect(),
        circles: vec![],
        texts: Vec::new(),
        warnings,
    })
}

/// G-Code als Formen (gcodeshapes.rs): Tiefe in der Herkunft („layer“, siehe build_in), Bohrungen als Kreise mit Radius 0
fn read_gcode(tx: &Texts, text: &str) -> Res {
    let f = crate::gcodeshapes::read(text);
    if f.paths.is_empty() && f.circles.is_empty() && f.holes.is_empty() {
        return read_plot(tx, text, true);
    }
    let deep = |z: f64| Origin { keys: None, layer: (z < -1e-6).then(|| crate::jsmath::to_fixed(z, 3)) };
    let mut warnings = vec![tx.t("gcodeImp.warn")];
    if f.sloped > 0 {
        warnings.push(tx.tv("gcodeImp.sloped", &[("n", f.sloped.to_string())]));
    }
    if !f.holes.is_empty() {
        warnings.push(tx.tv("gcodeImp.holes", &[("n", f.holes.len().to_string())]));
    }
    if f.too_many {
        warnings.push(tx.t("gcodeImp.many"));
    }
    let n = f.paths.len() + f.circles.len() + f.holes.len();
    Res {
        info: tx.tv("gcodeImp.made", &[("n", n.to_string()), ("runs", (f.runs + f.holes.len()).to_string())]),
        paths: f.paths.into_iter().map(|p| (p.pts, p.closed, deep(p.z))).collect(),
        circles: f.circles.into_iter().map(|(c, r, z)| ([c[0], c[1], r], deep(z))).chain(f.holes.into_iter().map(|(c, z)| ([c[0], c[1], 0.0], deep(z)))).collect(),
        texts: Vec::new(),
        warnings,
    }
}

fn read_plot(tx: &Texts, text: &str, gcode: bool) -> Res {
    let p = if gcode { importplt::parse_gcode(text) } else { importplt::parse_hpgl(text) };
    let mut warnings = Vec::new();
    let info = if gcode {
        if !p.paths.is_empty() {
            warnings.push(tx.t("gcodeImp.warn"));
        }
        tx.tv("gcodeImp.info", &[("n", p.paths.len().to_string()), ("lines", p.n.to_string())])
    } else {
        tx.tv("hpgl.info", &[("paths", p.paths.len().to_string()), ("circles", p.circles.len().to_string()), ("n", p.n.to_string())])
    };
    Res {
        paths: p.paths.iter().map(|q| (to_pts(&q.pts), q.closed, Origin::default())).collect(),
        circles: p.circles.iter().map(|c| ([c.cx, c.cy, c.r], Origin::default())).collect(),
        texts: Vec::new(),
        warnings,
        info,
    }
}

// =====================================================================
// FORMEN BAUEN (wie build_shapes + insert_result der App)
// =====================================================================

struct Closed {
    idx: usize,
    area: f64,
    probe: [f64; 2],
    bx: [f64; 4],
    /// Punkte (Kontur) oder Kreis (cx, cy, r)
    pts: Option<Vec<shapes::Pt>>,
    circ: [f64; 3],
}
impl Closed {
    fn inside(&self, q: [f64; 2]) -> bool {
        match &self.pts {
            Some(p) => shapes::point_in_path(q[0], q[1], p),
            None => (q[0] - self.circ[0]).hypot(q[1] - self.circ[1]) < self.circ[2],
        }
    }
}

/// Verschachtelungstiefe je geschlossener Kontur/Kreis: Schlüssel (false = Pfad, true = Kreis) und Nummer → Tiefe
pub(crate) fn depths(paths: &[(Vec<[f64; 2]>, bool)], circles: &[[f64; 3]]) -> std::collections::HashMap<(bool, usize), f64> {
    let mut closed: Vec<(bool, Closed)> = Vec::new();
    for (idx, (pts, cl)) in paths.iter().enumerate() {
        if !*cl || pts.len() < 3 {
            continue;
        }
        let sp: Vec<shapes::Pt> = pts.iter().map(|p| shapes::Pt { x: p[0], y: p[1] }).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pts {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        closed.push((false, Closed { idx, area: shapes::path_area(&sp).abs(), probe: pts[0], bx: [x0, y0, x1, y1], pts: Some(sp), circ: [0.0; 3] }));
    }
    for (idx, c) in circles.iter().enumerate() {
        closed.push((
            true,
            Closed { idx, area: std::f64::consts::PI * c[2] * c[2], probe: [c[0] + c[2], c[1]], bx: [c[0] - c[2], c[1] - c[2], c[0] + c[2], c[1] + c[2]], pts: None, circ: *c },
        ));
    }
    // größte zuerst (stabil wie Array.sort in der App)
    closed.sort_by(|a, b| b.1.area.partial_cmp(&a.1.area).unwrap_or(std::cmp::Ordering::Equal));
    let mut depth = std::collections::HashMap::new();
    for i in 0..closed.len() {
        let cl = &closed[i].1;
        let mut d = 0.0;
        for (_, o) in &closed[..i] {
            let [x0, y0, x1, y1] = o.bx;
            if cl.probe[0] < x0 || cl.probe[0] > x1 || cl.probe[1] < y0 || cl.probe[1] > y1 {
                continue;
            }
            if o.area > cl.area && o.inside(cl.probe) {
                d += 1.0;
            }
        }
        depth.insert((closed[i].0, cl.idx), d);
    }
    depth
}

/// Jedes Teil (Außenkontur + Löcher) eine eigene Gruppe „part-…“ – wie `assignPartGroups` in der App (editmath::part_groups)
pub(crate) fn assign_parts(list: &mut [Value], seed: &mut u64) -> usize {
    let Ok(job) = serde_json::from_value::<editmath::Job>(json!({ "op": "partGroups", "shapes": list.to_vec() })) else { return 0 };
    let r = editmath::run(&job);
    let groups = r["groups"].as_array().cloned().unwrap_or_default();
    if groups.len() != list.len() {
        return 0;
    }
    let mut ids: std::collections::HashMap<u64, String> = std::collections::HashMap::new();
    for (s, g) in list.iter_mut().zip(&groups) {
        if g.as_str() == Some("same") {
            continue;
        }
        match g.as_u64() {
            Some(n) => {
                let id = ids.entry(n).or_insert_with(|| format!("part-{}", new_id(seed))).clone();
                s["groupId"] = id.into();
            }
            None => {
                if let Some(o) = s.as_object_mut() {
                    o.remove("groupId");
                }
            }
        }
    }
    r["parts"].as_u64().unwrap_or(0) as usize
}

fn build(tx: &Texts, res: Res, name: &str, auto_modes: bool, bed: [f64; 2], seed: &mut u64) -> Out {
    build_in(tx, res, name, auto_modes, bed, seed, None, &trace_text)
}

/// Schrift der DXF-Texte (die App nimmt immer Arial, fehlt sie: die Ersatzschrift)
pub const DXF_FONT: &str = "Arial";

/// Einstellungen für einen DXF-Text, wie `build_shapes` sie an traceText gibt (Höhe ungeprüft wie dort)
pub fn dxf_text_params(text: &str, height: f64) -> TextParams {
    TextParams {
        text: text.to_string(),
        font: DXF_FONT.into(),
        height_mm: height,
        bold: false,
        italic: false,
        align: "left".into(),
        line_spacing: 170.0,
        letter_spacing: 0.0,
        width_mm: 0.0,
    }
}

/// Text in Konturen (mm, linke untere Ecke 0/0) mit der Schrift wie das Text-Werkzeug (fontlib.rs); None = nicht möglich.
/// Die App zeichnet den Text im Browser in ein Bild und fährt die Kanten nach – hier kommen die Umrisse direkt aus der
/// Schrift (textshape.rs), Maße und Lage sind gleich gemeint
fn trace_text(p: &TextParams) -> Option<Traced> {
    crate::fontlib::trace(p, true).ok().map(|(t, _)| t)
}

/// Linie eines umgewandelten Textes (mm, Datei-Lage)
struct TextPath {
    idx: usize,
    keys: Option<Vec<String>>,
    layer: Option<String>,
    pts: Vec<[f64; 2]>,
}

/// Herkunft als Notiz für stampImport: {f, k, l} (fehlende weg wie `undefined`)
fn origin_meta(run: &str, keys: &Option<Vec<String>>, layer: &Option<String>) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("f".into(), run.into());
    if let Some(k) = keys {
        m.insert("k".into(), json!(k));
    }
    if let Some(l) = layer {
        m.insert("l".into(), json!(l));
    }
    Value::Object(m)
}

/// re = Some(Name der Formen): neu einlesen (reimpwin.rs) – Formen bleiben, wie die Datei sie hat (kein Verschieben).
/// trace: Text → Konturen (DXF-Texte), wie traceText der App
#[allow(clippy::too_many_arguments)]
fn build_in(tx: &Texts, res: Res, name: &str, auto_modes: bool, bed: [f64; 2], seed: &mut u64, re: Option<&str>, trace: &dyn Fn(&TextParams) -> Option<Traced>) -> Out {
    // Herkunfts-Notiz (reimport.rs) nur für Formate, die sich neu einlesen lassen – wie `run` in src-ui/impmgr.rs
    let run = VECTOR.contains(&ext_of(name).as_str()).then(|| new_id(seed));
    let mut lines = Vec::new();
    let note = |lines: &mut Vec<String>, res: &Res| {
        for w in &res.warnings {
            lines.push(format!("{} {w}", tx.t("log.note")));
        }
    };
    // Text in Konturen umwandeln (DXF-Texte). Jeder Text bleibt als Ganzes zusammen; gleiche Texte nur einmal nachzeichnen
    let mut text_paths: Vec<TextPath> = Vec::new();
    let mut traced: std::collections::HashMap<String, Option<Traced>> = std::collections::HashMap::new();
    for (text_idx, t) in res.texts.iter().enumerate() {
        let key = format!("{DXF_FONT}\u{0}{}\u{0}{}", crate::jsmath::js_num(t.height), t.text);
        let tr = traced.entry(key).or_insert_with(|| trace(&dxf_text_params(&t.text, t.height)));
        let Some(tr) = tr else { continue };
        let rad = t.rotation * std::f64::consts::PI / 180.0;
        let (c, s) = (crate::jsmath::cos(rad), crate::jsmath::sin(rad));
        for (k, lp) in tr.loops.iter().enumerate() {
            text_paths.push(TextPath {
                idx: text_idx,
                keys: t.origin.keys.as_ref().map(|ks| ks.iter().map(|x| format!("{x}#{k}")).collect()),
                layer: t.origin.layer.clone(),
                pts: lp.iter().map(|q| [t.x + q[0] * c - q[1] * s, t.y + q[0] * s + q[1] * c]).collect(),
            });
        }
    }
    // verbinden (Punkte ohne Zahl fallen dabei weg), Kreise ohne Zahl lassen wir gleich weg
    let raw: Vec<ImpPath> = res.paths.iter().map(|(pts, closed, o)| ImpPath { pts: pts.clone(), closed: *closed, origin: o.clone() }).collect();
    // G-Code: die Bahnen sind schon verbunden, und Stücke mit anderer Tiefe dürfen nicht zusammenwachsen
    let joined = if auto_modes { importjoin::join(&raw, JOIN_TOL) } else { raw.into_iter().filter(|p| p.pts.iter().flatten().all(|v| v.is_finite())).collect() };
    let origins: Vec<Origin> = joined.iter().map(|p| p.origin.clone()).collect();
    let paths: Vec<(Vec<[f64; 2]>, bool)> = joined.into_iter().map(|p| (p.pts, p.closed)).collect();
    let (circles, circle_from): (Vec<[f64; 3]>, Vec<Origin>) =
        res.circles.iter().filter(|(c, _)| c.iter().all(|v| v.is_finite()) && (c[2] > 0.0 || !auto_modes)).map(|(c, o)| (*c, o.clone())).unzip();

    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in paths.iter().flat_map(|(pts, _)| pts).chain(text_paths.iter().flat_map(|t| &t.pts)) {
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    for c in &circles {
        min_x = min_x.min(c[0] - c[2]);
        max_x = max_x.max(c[0] + c[2]);
        min_y = min_y.min(c[1] - c[2]);
        max_y = max_y.max(c[1] + c[2]);
    }
    if min_x == f64::INFINITY {
        lines.push(tx.tv("imp.noShapes", &[("name", name.to_string())]));
        note(&mut lines, &res);
        return Out { shapes: Vec::new(), lines };
    }

    // Platzierung: liegt alles auf dem Bett, bleibt es, wo es ist; sonst nach X10/Y10
    let inside = min_x >= -1e-6 && min_y >= -1e-6 && max_x <= bed[0] + 1e-6 && max_y <= bed[1] + 1e-6;
    let (dx, dy) = if inside || re.is_some() { (0.0, 0.0) } else { (10.0 - min_x, 10.0 - min_y) };
    let depth = depths(&paths, &circles);
    let mode_for = |circle: bool, idx: usize| -> &'static str {
        if !auto_modes {
            return "on-line";
        }
        if depth.get(&(circle, idx)).copied().unwrap_or(0.0) % 2.0 == 0.0 { "outside" } else { "inside" }
    };
    let source: String = re.unwrap_or(name).chars().take(120).collect();
    let px = |pts: &[[f64; 2]]| -> Vec<shapes::Pt> { pts.iter().map(|p| shapes::Pt { x: (p[0] + dx) * MM_TO_PX, y: (p[1] + dy) * MM_TO_PX }).collect() };
    // wo die Form in der Datei liegt (Bett → Datei nur verschoben)
    let to_file: Option<[f64; 6]> = (dx != 0.0 || dy != 0.0).then_some([1.0, 0.0, 0.0, 1.0, -dx * MM_TO_PX, -dy * MM_TO_PX]);
    let stamp = |s: &mut Value, keys: &Option<Vec<String>>, layer: &Option<String>| {
        if let Some(r) = &run {
            crate::reimport::stamp_import(s, to_file.as_ref(), &origin_meta(r, keys, layer));
        }
    };
    let deepen = |s: &mut Value, z: &Option<String>| {
        if let Some(z) = z.as_ref().filter(|_| !auto_modes).and_then(|z| z.parse::<f64>().ok()) {
            s["millingDepth"] = z.into();
        }
    };
    let mut made: Vec<Value> = Vec::new();
    for (idx, (pts, closed)) in paths.iter().enumerate() {
        if pts.len() < 2 {
            continue;
        }
        let mode = if *closed { mode_for(false, idx) } else { "on-line" };
        let mut s = polyline(seed, &px(pts), *closed, mode);
        s["source"] = source.clone().into();
        deepen(&mut s, &origins[idx].layer);
        stamp(&mut s, &origins[idx].keys, &origins[idx].layer);
        made.push(s);
    }
    for (idx, c) in circles.iter().enumerate() {
        // Radius 0 = Bohrung aus G-Code: Der Durchmesser steht nicht im Programm
        let bore = c[2] == 0.0;
        let mut s = circle(seed, (c[0] + dx) * MM_TO_PX, (c[1] + dy) * MM_TO_PX, if bore { BORE_R } else { c[2] } * MM_TO_PX);
        s["millingMode"] = if bore { "drill" } else { mode_for(true, idx) }.into();
        deepen(&mut s, &circle_from[idx].layer);
        s["source"] = source.clone().into();
        stamp(&mut s, &circle_from[idx].keys, &circle_from[idx].layer);
        made.push(s);
    }
    let parts = assign_parts(&mut made, seed);
    // Texte: je Text eine Gruppe „text-…“, Konturen „auf der Linie“ (wie das Text-Werkzeug)
    let mut groups: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    for p in &text_paths {
        let gid = match groups.get(&p.idx) {
            Some(g) => g.clone(),
            None => {
                let g = format!("text-{}", new_id(seed));
                groups.insert(p.idx, g.clone());
                g
            }
        };
        let mut s = polyline(seed, &px(&p.pts), true, "on-line");
        s["groupId"] = gid.into();
        s["isText"] = true.into();
        s["source"] = source.clone().into();
        stamp(&mut s, &p.keys, &p.layer);
        made.push(s);
    }

    let open = paths.iter().filter(|(_, c)| !*c).count();
    lines.push(format!("[Import] {name}: {}", res.info));
    let mut msg = tx.tv(
        "imp.inserted",
        &[("parts", (parts + groups.len()).to_string()), ("n", made.len().to_string()), ("w", fixed1(max_x - min_x)), ("h", fixed1(max_y - min_y))],
    );
    if open > 0 {
        msg.push_str(", ");
        msg.push_str(&tx.tv("imp.openLines", &[("n", open.to_string())]));
    }
    if !inside {
        msg.push(' ');
        msg.push_str(&tx.t("imp.moved"));
    }
    lines.push(msg);
    if !res.texts.is_empty() {
        lines.push(tx.tv("imp.texts", &[("n", res.texts.len().to_string())]));
    }
    if max_x - min_x > bed[0] || max_y - min_y > bed[1] {
        lines.push(tx.t("imp.tooLarge"));
    }
    note(&mut lines, &res);
    Out { shapes: made, lines }
}

/// Neu einlesen: eine Vektor-Datei als Formen, wie die Datei sie hat (Welt-Pixel, nicht verschoben), Name `source`.
/// Gibt Formen und Hinweise des Lesers zurück (build_shapes(…, "file") in src-ui/impmgr.rs)
pub fn read_for_reimport(tx: &Texts, source: &str, name: &str, bytes: &[u8], seed: &mut u64) -> Result<(Vec<Value>, Vec<String>), String> {
    let ext = ext_of(name);
    let e = ext.as_str();
    if !VECTOR.contains(&e) {
        // 3D-Modelle gehen über das 3D-Fenster (reimpwin.rs reimport_bytes → stlwin.rs), nicht hierher
        return Err(tx.tv("imp.errType", &[("ext", ext.clone())]));
    }
    let res = match e {
        "svg" => read_svg(tx, &decode_text(bytes))?,
        "dxf" => read_dxf(tx, &decode_text(bytes))?,
        "pdf" | "ai" => read_pdf(tx, bytes)?,
        "eps" | "ps" => read_eps(tx, bytes)?,
        _ => read_plot(tx, &decode_text(bytes), false),
    };
    let warnings = res.warnings.clone();
    let out = build_in(tx, res, name, true, [f64::INFINITY, f64::INFINITY], seed, Some(source), &trace_text);
    Ok((out.shapes, warnings))
}

/// Eine Datei einlesen und als Formen für das Bett (Größe in mm) liefern. Fehler: fertiger Text (ohne Dateinamen).
/// `.cncc` (Projekt) macht der Aufrufer selbst.
pub fn import(tx: &Texts, name: &str, bytes: &[u8], bed: [f64; 2], seed: &mut u64) -> Result<Out, String> {
    import_traced(tx, name, bytes, bed, seed, &trace_text)
}

/// Wie `import`, Texte über `trace` in Konturen (Tests setzen einen festen Ersatz ein)
fn import_traced(tx: &Texts, name: &str, bytes: &[u8], bed: [f64; 2], seed: &mut u64, trace: &dyn Fn(&TextParams) -> Option<Traced>) -> Result<Out, String> {
    let ext = ext_of(name);
    let e = ext.as_str();
    let res = if VECTOR.contains(&e) {
        match e {
            "svg" => read_svg(tx, &decode_text(bytes))?,
            "dxf" => read_dxf(tx, &decode_text(bytes))?,
            "pdf" | "ai" => read_pdf(tx, bytes)?,
        "eps" | "ps" => read_eps(tx, bytes)?,
            _ => read_plot(tx, &decode_text(bytes), false),
        }
    } else if GCODE.contains(&e) {
        read_gcode(tx, &decode_text(bytes))
    } else if IMAGE.contains(&e) || MODEL.contains(&e) || PCB.contains(&e) {
        return Err(tx.t("nat.notYet"));
    } else if e == "dwg" {
        return Err(tx.t("imp.errDwg"));
    } else {
        return Err(tx.tv("imp.errType", &[("ext", ext.clone())]));
    };
    // Vektoren: Außen/Innen nach Verschachtelung; G-Code-Bahnen bleiben „auf der Linie“
    Ok(build_in(tx, res, name, !GCODE.contains(&e), bed, seed, None, trace))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BED: [f64; 2] = [300.0, 200.0];

    fn run(name: &str, bytes: &[u8]) -> Out {
        let tx = Texts::new("en");
        let mut seed = 12345u64;
        match import(&tx, name, bytes, BED, &mut seed) {
            Ok(o) => o,
            Err(e) => panic!("{name}: {e}"),
        }
    }
    fn pts(s: &Value) -> Vec<(f64, f64)> {
        s["points"].as_array().unwrap().iter().map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect()
    }
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// EPS: Größe in mm, Loch im Teil wird innen geschnitten, Hinweise und Absagen; auch .ai als PostScript und ein PDF mit falscher Endung
    /// Everything that can be dropped on the window can also be chosen in the dialog
    #[test]
    fn dialog_offers_every_kind() {
        let f = dialog_filters();
        let all = &f[0].1;
        assert_eq!(f[0].0, "imp.fAll");
        for e in VECTOR.iter().chain(&IMAGE).chain(&MODEL).chain(&GCODE).chain(&PCB).chain(&crate::pcbcore::EXTS).chain(&["cncc", "lbrn", "lbrn2"]) {
            assert!(all.iter().any(|x| x == e) && all.contains(&e.to_uppercase()), "{e} cannot be chosen");
            assert!(f[1..].iter().any(|k| k.1.iter().any(|x| x == e)), "{e} has no line of its own");
        }
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            assert!(f.iter().all(|k| tx.has(k.0)), "{lang}");
        }
    }

    #[test]
    fn eps_becomes_shapes() {
        let ps = b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 300 300\n/b { 4 2 roll moveto dup 0 exch rlineto exch 0 rlineto neg 0 exch rlineto closepath stroke } def\n72 72 144 72 b 100 90 20 20 b /Courier findfont 9 scalefont setfont 0 0 moveto (x) show showpage";
        for n in ["a.eps", "a.PS", "a.ai"] {
            let o = run(n, ps);
            assert_eq!(o.shapes.len(), 2, "{n}");
            let b = pts(&o.shapes[0]).iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
            assert!(near((b[2] - b[0]) / 2.0, 50.8) && near((b[3] - b[1]) / 2.0, 25.4), "{b:?}");
            assert_eq!((o.shapes[0]["millingMode"].as_str(), o.shapes[1]["millingMode"].as_str()), (Some("outside"), Some("inside")));
            assert!(o.lines.iter().any(|l| l.contains(&Texts::new("en").t("eps.text"))), "{:?}", o.lines);
        }
        let tx = Texts::new("en");
        let err = |n: &str, b: &[u8]| import(&tx, n, b, BED, &mut 1).err();
        assert_eq!(err("a.eps", b"hello"), Some(tx.t("eps.errNot")));
        assert_eq!(err("a.eps", b"%!PS\n(x) show"), Some(tx.t("eps.errNone")));
        assert_eq!(err("a.eps", b"%PDF-1.4"), Some(tx.t("pdf.errNoVectors")));
    }

    /// Was fehlt, wird gesagt: ausgeblendete Ebenen einer DXF, nicht lesbare Gruppen eines PDFs
    #[test]
    fn missing_parts_are_named() {
        let tx = Texts::new("en");
        let line = |l: &str, x: i32| format!("0\nLINE\n8\n{l}\n10\n{x}\n20\n0\n11\n{x}\n21\n9\n");
        let dxf = |ent: &str| format!("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nHelp <b>\n62\n-3\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{ent}0\nENDSEC\n0\nEOF\n");
        let o = run("a.dxf", dxf(&(line("A", 5) + &line("Help <b>", 9) + &line("Help <b>", 12))).as_bytes());
        assert_eq!(o.shapes.len(), 1);
        let text = tx.tv("dxf.hidden", &[("list", "2× Help <b>".into())]);
        assert!(o.lines.iter().any(|l| l.ends_with(&text)), "{:?}", o.lines);
        let o = run("a.dxf", dxf(&(line("Help <b>", 9) + &line("A\n67\n1", 5))).as_bytes());
        assert_eq!(o.shapes.len(), 2);
        let text = tx.tv("dxf.hiddenAll", &[("list", format!("1× Help <b>, 1× {}", tx.t("dxf.hiddenPaper")))]);
        assert!(o.lines.iter().any(|l| l.ends_with(&text)), "{:?}", o.lines);
        // viele Ebenen mit langen Namen bleiben eine lesbare Zeile
        let many = importdxf::Hidden { layers: (0..500).map(|i| (format!("{i}{}", "x".repeat(900)), 1)).collect(), ..Default::default() };
        assert!(hidden_list(&tx, &many).chars().count() < 900);

        let pdf = |c: &str| format!("%PDF-1.4\n1 0 obj <</Type/Page/Contents 2 0 R>> endobj\n2 0 obj <<>> stream\n{c}\nendstream\n3 0 obj <</Subtype/Form>> stream\n0 0 m 9 9 l S\nendstream\n");
        let o = run("a.pdf", pdf("0 0 m 99 0 l S /X Do").as_bytes());
        assert!(o.shapes.len() == 1 && o.lines.iter().any(|l| l.ends_with(&tx.tv("pdf.missing", &[("n", "1".into())]))), "{:?}", o.lines);
        assert!(import(&tx, "a.pdf", pdf("/X Do").as_bytes(), BED, &mut 1).err().unwrap().contains(&tx.tv("pdf.missing", &[("n", "1".into())])));
    }

    /// DXF: ein geschlossenes Rechteck 40 × 30 mm (LWPOLYLINE) und ein Kreis r 5 darin
    /// SVG-Datei lesen und zusammenfassen wie in der Aufzeichnung: Prüfsumme über alle Punkte (6 Stellen), Meldungen, Angaben
    fn svg_summary(tx: &Texts, text: &str) -> Value {
        let fnv = |s: &str| s.encode_utf16().fold(0x811c_9dc5u32, |h, c| (h ^ c as u32).wrapping_mul(0x0100_0193));
        let f = |v: f64| crate::jsmath::to_fixed(if v == 0.0 { 0.0 } else { v }, 6);
        let r = match read_svg(tx, text) {
            Ok(r) => r,
            Err(e) => return json!({ "error": e }),
        };
        let from = |o: &Origin| (json!(o.keys), json!(o.layer));
        json!({
            "paths": r.paths.iter().map(|(p, closed, o)| {
                let (keys, layer) = from(o);
                let all: Vec<String> = p.iter().map(|q| format!("{},{}", f(q[0]), f(q[1]))).collect();
                json!({ "n": p.len(), "closed": closed, "keys": keys, "layer": layer, "h": fnv(&all.join(";")) })
            }).collect::<Vec<_>>(),
            "circles": r.circles.iter().map(|(c, o)| {
                let (keys, layer) = from(o);
                json!({ "c": format!("{},{},{}", f(c[0]), f(c[1]), f(c[2])), "keys": keys, "layer": layer })
            }).collect::<Vec<_>>(),
            "warnings": r.warnings,
            "info": r.info,
        })
    }

    /// Aufgezeichnet vom früheren Leser im Browser: Einheiten und viewBox, Transformationen, Ebenen (Inkscape), <use> und <symbol>,
    /// doppelte Kennungen, Schleifen und „Bomben“ aus <use>, Entitäten (Illustrator), kaputtes XML in vielen Formen
    #[test]
    fn svg_files_read_as_recorded() {
        use std::io::Read;
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/svgdoc-pinned.json.gz")).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(f).read_to_string(&mut text).unwrap();
        let fix: Value = serde_json::from_str(&text).unwrap();
        let tx = Texts::new(fix["lang"].as_str().unwrap());
        let cases = fix["cases"].as_array().unwrap();
        assert!(cases.len() >= 70);
        for c in cases {
            let mut want = c["want"].clone();
            // Bewusst anders als das alte Programm: Der Kreis (9, 9) in <svg x="10" y="10" viewBox="0 0 1 1"> liegt weit außerhalb
            // dieses Ausschnitts, kein Browser zeigt ihn
            if c["name"] == "inkscape layers" {
                let gone = want["circles"].as_array_mut().unwrap().pop().unwrap();
                assert_eq!(gone["c"], "9.000000,288.000000,1.000000");
                want["warnings"] = json!([tx.tv("imp.clipped", &[("n", "1".into())])]);
                want["info"] = json!(want["info"].as_str().unwrap().replace("11 Kreis", "10 Kreis"));
            }
            assert_eq!(svg_summary(&tx, c["text"].as_str().unwrap()), want, "{}", c["name"]);
        }
    }

    #[test]
    fn svg_entities_deep_nesting_and_big_files() {
        let tx = Texts::new("en");
        let svg = |inner: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">{inner}</svg>"#);
        let count = |text: &str, what: &str| svg_summary(&tx, text)[what].as_array().map(Vec::len);
        // eine Entität mit Elementen darin gehört zur Datei
        assert_eq!(count(&format!(r#"<!DOCTYPE svg [<!ENTITY dot "<circle cx='1' cy='1' r='1'/>">]>{}"#, svg("&dot;&dot;")), "circles"), Some(2));
        // „billion laughs“: abgelehnt statt den Speicher zu füllen
        let mut dt = format!(r#"<!ENTITY a0 "{}">"#, "x".repeat(100));
        for i in 1..10 {
            dt += &format!(r#"<!ENTITY a{i} "{}">"#, format!("&a{};", i - 1).repeat(10));
        }
        assert!(svg_summary(&tx, &format!("<!DOCTYPE svg [{dt}]>{}", svg(r#"<g id="&a9;"/>"#)))["error"].is_string());
        // viel tiefer verschachtelt als jede Zeichnung: kein Absturz, die Formen darüber bleiben
        assert_eq!(count(&svg(&format!(r#"{}<circle r="1"/>{}<circle r="2"/>"#, "<g>".repeat(5000), "</g>".repeat(5000))), "circles"), Some(1));
        assert_eq!(count(&svg(&r#"<path d="M0 0 L1 1"/>"#.repeat(20000)), "paths"), Some(20000));
        // fremde DTD: unbekannte Entitäten fallen weg wie im Browser
        let dtd = r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#;
        assert!(svg_summary(&tx, &format!("{dtd}{}", svg("<title>a&nbsp;b</title>")))["error"].is_null());
    }

    #[test]
    fn dxf() {
        let text = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
            0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n10\n20\n20\n10\n50\n20\n20\n10\n50\n20\n50\n10\n10\n20\n50\n\
            0\nCIRCLE\n8\n0\n10\n30\n20\n35\n40\n5\n0\nENDSEC\n0\nEOF\n";
        let o = run("part.dxf", text.as_bytes());
        assert_eq!(o.shapes.len(), 2, "{:?}", o.lines);
        let poly = &o.shapes[0];
        assert_eq!(poly["type"], "polyline");
        assert_eq!(poly["closed"], true);
        assert_eq!(poly["millingMode"], "outside");
        assert!(pts(poly).iter().any(|&(x, y)| near(x, 20.0) && near(y, 40.0)), "{:?}", pts(poly)); // 10/20 mm × 2
        let c = &o.shapes[1];
        assert_eq!((c["type"].as_str(), c["millingMode"].as_str()), (Some("circle"), Some("inside")));
        assert!(near(c["x"].as_f64().unwrap(), 60.0) && near(c["w"].as_f64().unwrap(), 10.0));
        // Teil: Außenkontur und Loch in einer Gruppe
        assert_eq!(poly["groupId"], c["groupId"]);
        assert!(o.lines.iter().any(|l| l.starts_with("[Import] part.dxf: DXF (mm)")), "{:?}", o.lines);
    }

    /// SVG: Rechteck 20 × 10 mm in einem Dokument 100 × 50 mm; Y wird gedreht (oben = 50)
    #[test]
    fn svg() {
        let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
            <rect x="10" y="10" width="20" height="10"/><circle cx="60" cy="25" r="5"/></svg>"#;
        let o = run("logo.svg", text.as_bytes());
        assert_eq!(o.shapes.len(), 2, "{:?}", o.lines);
        let r = &o.shapes[0];
        assert_eq!(r["closed"], true);
        let p = pts(r);
        assert!(p.iter().any(|&(x, y)| near(x, 20.0) && near(y, 80.0)), "{p:?}"); // x 10 mm, y 50 - 10 = 40 mm
        assert!(p.iter().any(|&(x, y)| near(x, 60.0) && near(y, 60.0)), "{p:?}"); // x 30 mm, y 30 mm
        assert_eq!(o.shapes[1]["type"], "circle");
        assert!(o.lines.iter().any(|l| l.contains("document 100.0 × 50.0 mm")), "{:?}", o.lines);
    }

    /// Kaputte SVG: Fehlertext statt Absturz
    #[test]
    fn svg_broken() {
        let tx = Texts::new("en");
        let mut seed = 1;
        let e = import(&tx, "x.svg", b"<svg><g></svg>", BED, &mut seed).err().unwrap();
        assert_eq!(e, tx.t("svg.errInvalid"));
        assert!(import(&tx, "x.dxf", &[0xff, 0xfe, 0x00, 0x41, 0x80], BED, &mut seed).is_ok());
        assert!(import(&tx, "x.pdf", b"nope", BED, &mut seed).is_err());
    }

    /// PDF: ein Quadrat von 10 bis 82 pt (= 3,53 … 28,93 mm), Seitenursprung unten links
    #[test]
    fn pdf() {
        let body = "10 10 m 82 10 l 82 82 l 10 82 l h S";
        let text = format!("%PDF-1.4\n1 0 obj\n<< /Length {} >>\nstream\n{body}\nendstream\nendobj\n%%EOF\n", body.len());
        let o = run("drawing.pdf", text.as_bytes());
        assert_eq!(o.shapes.len(), 1, "{:?}", o.lines);
        assert_eq!(o.shapes[0]["closed"], true);
        let mm = 25.4 / 72.0;
        assert!(pts(&o.shapes[0]).iter().any(|&(x, y)| near(x, 10.0 * mm * 2.0) && near(y, 10.0 * mm * 2.0)), "{:?}", pts(&o.shapes[0]));
    }

    /// HPGL: Quadrat 10 mm (400 Einheiten zu 0,025 mm) – die Enden treffen sich, also geschlossen
    #[test]
    fn hpgl() {
        let o = run("cut.plt", b"IN;SP1;PU0,0;PD400,0,400,400,0,400,0,0;PU;");
        assert_eq!(o.shapes.len(), 1, "{:?}", o.lines);
        assert_eq!(o.shapes[0]["closed"], true);
        let p = pts(&o.shapes[0]);
        assert!(p.iter().any(|&(x, y)| near(x, 20.0) && near(y, 20.0)), "{p:?}"); // 10 mm
        // liegt am Bettrand (x ab 0): bleibt, wo es ist
        assert!(p.iter().any(|&(x, y)| near(x, 0.0) && near(y, 0.0)), "{p:?}");
    }

    /// G-Code: Bahn als Konturen, immer „auf der Linie“; außerhalb des Betts → nach X10/Y10 mit Hinweis
    #[test]
    fn gcode() {
        let o = run("part.nc", b"G21\nG90\nG0 X-5 Y-5\nG1 Z-1 F100\nG1 X15 Y-5\nG1 X15 Y15\nG1 X-5 Y15\nG1 X-5 Y-5\nG0 Z5\n");
        assert_eq!(o.shapes.len(), 1, "{:?}", o.lines);
        assert_eq!(o.shapes[0]["millingMode"], "on-line");
        assert_eq!(o.shapes[0]["closed"], true);
        let p = pts(&o.shapes[0]);
        assert!(p.iter().any(|&(x, y)| near(x, 20.0) && near(y, 20.0)), "{p:?}"); // (-5,-5) mm + Verschiebung (15,15) = 10 mm = 20 px
        assert!(o.lines.iter().any(|l| l.contains("(moved to X10/Y10)")), "{:?}", o.lines);
    }

    #[test]
    fn gcode_keeps_depths_circles_and_holes() {
        // Kreis r 5 um (30, 20) 2 tief, Bohrung bei (60, 20) 4 tief, offene Linie 1 tief, die genau am Kreis-Anfang endet
        let o = run("part.nc", b"G21 G90 G17\nM3 S1000\nG0 Z5\nG0 X35 Y20\nG1 Z-2 F100\nG3 X35 Y20 I-5 J0\nG0 Z5\nG0 X60\nG1 Z-4\nG0 Z5\nG0 X80 Y20\nG1 Z-1\nG1 X90\nG0 Z5\nM5\n");
        let get = |m: &str, t: &str| o.shapes.iter().find(|s| s["millingMode"] == m && s["type"] == t).unwrap_or_else(|| panic!("{m} {t}: {:?}", o.shapes));
        assert_eq!(o.shapes.len(), 3, "{:?}", o.lines);
        let c = get("on-line", "circle");
        assert_eq!(c["millingDepth"].as_f64(), Some(-2.0));
        let b = get("drill", "circle");
        assert_eq!(b["millingDepth"].as_f64(), Some(-4.0));
        let l = o.shapes.iter().find(|s| s["type"] != "circle").unwrap();
        assert_eq!((l["millingDepth"].as_f64(), l["millingMode"].as_str()), (Some(-1.0), Some("on-line")));
        assert!(o.lines.iter().any(|l| l.contains("3 shape(s)")), "{:?}", o.lines);
    }

    #[test]
    fn unsupported() {
        let tx = Texts::new("en");
        let mut seed = 1;
        // Bilder liest picture.rs (der Aufrufer fragt vorher: gravieren oder nachzeichnen)
        assert!(is_image("a.PNG") && is_image("b.webp") && is_image("tiefe.TIFF") && !is_image("c.svg"));
        assert_eq!(import(&tx, "a.stl", b"x", BED, &mut seed).err(), Some(tx.t("nat.notYet")));
        assert_eq!(import(&tx, "a.dwg", b"x", BED, &mut seed).err(), Some(tx.t("imp.errDwg")));
        assert!(import(&tx, "a.xyz", b"x", BED, &mut seed).is_err());
    }

    /// Ersatz für traceText im Zwilling (wie STUB in dxf-text-fixtures.ts): je Zeile ein Kasten n·0,6·h breit, h hoch,
    /// Zeilen 1,7·h auseinander, linke untere Ecke 0/0
    fn stub(p: &TextParams) -> Option<Traced> {
        let h = p.height_mm;
        let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
        for (i, line) in p.text.replace('\r', "").split('\n').enumerate() {
            let n = line.chars().count();
            if n == 0 {
                continue;
            }
            let (w, y0) = (n as f64 * 0.6 * h, -(i as f64) * h * 1.7);
            let y1 = y0 + h;
            loops.push(vec![[0.0, y0], [w, y0], [w, y1], [0.0, y1]]);
        }
        let min_y = loops.iter().flatten().fold(f64::INFINITY, |m, q| m.min(q[1]));
        let loops: Vec<Vec<[f64; 2]>> = loops.into_iter().map(|l| l.into_iter().map(|q| [q[0], q[1] - min_y]).collect()).collect();
        Some(Traced { holes: vec![false; loops.len()], closed: vec![true; loops.len()], loops, width: 0.0, height: 0.0 })
    }

    /// Zahlen wie nach JSON.parse (ganze Kommazahlen als ganze Zahlen), Kennungen in Reihenfolge nummeriert
    fn normalized(list: &[Value]) -> Vec<Value> {
        let mut ids: Vec<String> = vec![];
        let mut gids: Vec<String> = vec![];
        list.iter()
            .map(|s| {
                let mut s = crate::libdata::js_json(s.clone());
                let id = s["id"].as_str().unwrap_or("").to_string();
                ids.push(id);
                s["id"] = json!(format!("#{}", ids.len()));
                if let Some(g) = s.get("groupId").and_then(Value::as_str).map(String::from) {
                    let k = gids.iter().position(|x| *x == g).unwrap_or_else(|| {
                        gids.push(g.clone());
                        gids.len() - 1
                    });
                    s["groupId"] = json!(format!("g#{}", k + 1));
                }
                if s.get("imp").is_some() {
                    s["imp"]["f"] = json!("RUN");
                }
                s
            })
            .collect()
    }

    /// Zwilling: DXF mit TEXT/MTEXT/ATTRIB wie build_shapes/insert_result der App (dxf-text-fixtures.ts), Schrift durch
    /// denselben festen Ersatz auf beiden Seiten – Lesen, Formatierung, Lage, Drehung, Gruppen, Herkunft und Meldungen exakt
    #[test]
    fn dxf_text_like_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/dxf-text-twins.json")).expect("recorded results in native/tests/fixtures");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 6, "{} cases", cases.len());
        let mut bad = vec![];
        let mut texts = 0;
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let bed = [c["bed"][0].as_f64().unwrap(), c["bed"][1].as_f64().unwrap()];
            let mut seed = 99u64;
            let o = match import_traced(&tx, c["file"].as_str().unwrap(), c["dxf"].as_str().unwrap().as_bytes(), bed, &mut seed, &stub) {
                Ok(o) => o,
                Err(e) => {
                    bad.push(format!("{name}: error {e}"));
                    continue;
                }
            };
            texts += c["texts"].as_array().map_or(0, Vec::len);
            let want_log: Vec<String> = c["log"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            if o.lines != want_log {
                bad.push(format!("{name}: messages {:?} / app {want_log:?}", o.lines));
            }
            let got = normalized(&o.shapes);
            let want: Vec<Value> = c["shapes"].as_array().unwrap().iter().map(|s| crate::libdata::js_json(s.clone())).collect();
            if got != want {
                let at = got.iter().zip(&want).position(|(a, b)| a != b);
                bad.push(format!("{name}: {} / {} shapes, first difference {at:?}: native {:?} / app {:?}", got.len(), want.len(), at.map(|i| &got[i]), at.map(|i| &want[i])));
            }
        }
        assert!(texts >= 10, "{texts} texts");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// LOOSE (gemessen, nicht exakt): die echten Umrisse. Die App zeichnet die Schrift im Browser in ein Bild und fährt die
    /// Kanten nach, das Probestück nimmt die Umrisse aus der Schrift (textshape.rs). Gleich gemeint sind Höhe (Oberkante „H“
    /// = Texthöhe der DXF), Lage (linke untere Ecke am Einfügepunkt) und Drehung – das wird hier mit der Ersatzschrift geprüft.
    #[test]
    fn dxf_text_real_outlines_height_and_turn() {
        let tx = Texts::new("en");
        let dxf = "0\nSECTION\n2\nENTITIES\n0\nTEXT\n5\nA1\n8\n0\n10\n20\n20\n30\n40\n10\n1\nHEH\n\
                   0\nTEXT\n5\nA2\n8\n0\n10\n100\n20\n30\n40\n10\n50\n90\n1\nHEH\n0\nENDSEC\n0\nEOF\n";
        let font = |p: &TextParams| crate::fontlib::trace(&TextParams { font: crate::textshape::FALLBACK_FONT.into(), ..p.clone() }, true).ok().map(|(t, _)| t);
        let mut seed = 5;
        let o = import_traced(&tx, "t.dxf", dxf.as_bytes(), BED, &mut seed, &font).unwrap();
        let groups: std::collections::BTreeSet<&str> = o.shapes.iter().filter_map(|s| s["groupId"].as_str()).collect();
        assert_eq!(groups.len(), 2, "{:?}", o.lines);
        assert!(o.shapes.iter().all(|s| s["isText"] == true && s["millingMode"] == "on-line" && s["closed"] == true));
        let bx = |k: usize| {
            let g = o.shapes.iter().filter_map(|s| s["groupId"].as_str()).collect::<std::collections::BTreeSet<_>>().into_iter().nth(k).unwrap().to_string();
            let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            for s in o.shapes.iter().filter(|s| s["groupId"] == g.as_str()) {
                for (x, y) in pts(s) {
                    b = [b[0].min(x / 2.0), b[1].min(y / 2.0), b[2].max(x / 2.0), b[3].max(y / 2.0)];
                }
            }
            b
        };
        let (mut flat, mut turned) = (bx(0), bx(1));
        if flat[0] > turned[0] {
            std::mem::swap(&mut flat, &mut turned);
        }
        // waagrecht: unten links am Einfügepunkt, Höhe der Großbuchstaben = 10 mm (gemessen: < 0,05 mm Abweichung)
        assert!((flat[0] - 20.0).abs() < 0.05 && (flat[1] - 30.0).abs() < 0.05, "{flat:?}");
        assert!((flat[3] - flat[1] - 10.0).abs() < 0.05, "{flat:?}");
        // um 90° gedreht: Breite wird Höhe, die Grundlinie liegt bei x = 100
        assert!((turned[2] - 100.0).abs() < 0.05 && (turned[2] - turned[0] - 10.0).abs() < 0.05, "{turned:?}");
        assert!(((turned[3] - turned[1]) - (flat[2] - flat[0])).abs() < 0.05, "{turned:?} {flat:?}");
    }

    #[test]
    fn windows_1252() {
        assert_eq!(decode_text(&[0x4d, 0xfc, 0x80]), "Mü€");
        assert_eq!(decode_text("\u{feff}ab".as_bytes()), "ab");
    }
}
