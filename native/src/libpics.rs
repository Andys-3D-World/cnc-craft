//! BILDER DER LASER- UND DREHBANK-BIBLIOTHEK wie in der App: dieselben SVG-Texte wie src-ui/llibh.rs (`preview_svg`:
//! Form mit Loch, umrandet und/oder schraffiert in der Farbe der Ebene, blasser bei wenig Leistung) und src-ui/latlibh.rs
//! (`tool_svg`: Schneide am Teil mit Stahl-, Halter- und Platten-Verlauf, Schraube, Mittellinie). Erst den Text bauen
//! (im Test Stück für Stück mit der App verglichen), dann mit resvg rastern und als Bild zeichnen. resvg ist hier ohne
//! Schriften gebaut: die Plaketten-Texte der Laser-Vorschau (2×, Luft) malt egui darüber. Den Bohrer zeigt die App als
//! gerechnetes Foto (toolImageTag) – hier dasselbe Foto aus toolpic.rs/toolmesh.rs, um 90° gedreht an dieselbe Stelle.
use crate::jsmath::{js_num as js, js_round, to_fixed};
use crate::libdata::{num, text};
use crate::texts::Texts;
use eframe::egui::{self, pos2, vec2, Color32, Rect, TextureHandle};
use serde_json::Value;
use std::f64::consts::PI;

// ------------------------------------------------------------------ Laser

/// Werte für das Bild einer Ebene (Pv in llibh.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Pv {
    pub color: String,
    pub mode: String,
    pub interval: f64,
    pub angle: f64,
    pub power: f64,
    pub passes: f64,
    pub air: bool,
    pub fill_kind: String,
}

/// `v || d`
fn or(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

const LASER_PATH: &str = "M40 45 h120 a14 14 0 0 1 14 14 v82 a14 14 0 0 1 -14 14 h-120 a14 14 0 0 1 -14 -14 v-82 a14 14 0 0 1 14 -14 z M100 74 a26 26 0 1 0 0.01 0 z";

/// Kleines Bild der Ebene (preview_svg in llibh.rs), Zeichen für Zeichen wie die App
pub fn laser_svg(l: &Pv, size: f64) -> String {
    let fill = l.mode != "line";
    let line = l.mode != "fill";
    // Linienabstand übertrieben groß zeigen, sonst sieht man nichts
    let gap = 3.5f64.max(16f64.min(l.interval * 45.0));
    let op = to_fixed(0.35 + 0.65 * 0f64.max(100f64.min(l.power)) / 100.0, 2);
    let path = LASER_PATH;
    let col = &l.color;
    let mut hatch = String::new();
    if fill {
        let mut lines = String::new();
        let mut y = -150.0;
        while y <= 150.0 {
            let v = to_fixed(y, 2);
            lines += &format!(r#"<line x1="-150" y1="{v}" x2="150" y2="{v}"/>"#);
            y += gap;
        }
        let g = |a: f64| format!(r#"<g transform="translate(100 100) rotate({})" stroke="{col}" stroke-width="1.6" opacity="{op}">{lines}</g>"#, js(a));
        let inner = if l.fill_kind == "rings" {
            let mut o = String::new();
            let mut r = 26.0 + gap;
            while r < 120.0 {
                o += &format!(r#"<circle cx="100" cy="100" r="{}"/>"#, to_fixed(r, 1));
                r += gap;
            }
            format!(r#"<g fill="none" stroke="{col}" stroke-width="1.6" opacity="{op}">{o}</g>"#)
        } else {
            g(-l.angle) + &(if l.fill_kind == "cross" { g(90.0 - l.angle) } else { String::new() })
        };
        hatch = format!(r#"<g clip-path="url(#llp-clip)">{inner}</g>"#);
    }
    let outline = if line { format!(r#"<path d="{path}" fill="none" fill-rule="evenodd" stroke="{col}" stroke-width="2.4" opacity="{op}"/>"#) } else { String::new() };
    let mut badges = String::new();
    if l.passes > 1.0 {
        badges += &format!(
            r#"<g transform="translate(150 12)"><rect width="40" height="20" rx="10" fill="rgba(255,255,255,0.12)"/><text x="20" y="14.5" text-anchor="middle">{}×</text></g>"#,
            js(l.passes)
        );
    }
    if l.air {
        badges += r#"<g transform="translate(10 12)"><rect width="40" height="20" rx="10" fill="rgba(80,170,255,0.18)"/><text x="20" y="14.5" text-anchor="middle">💨</text></g>"#;
    }
    let sz = js(size);
    format!(
        "<svg class=\"llp-svg\" viewBox=\"0 0 200 200\" width=\"{sz}\" height=\"{sz}\" xmlns=\"http://www.w3.org/2000/svg\">
    <defs><clipPath id=\"llp-clip\"><path d=\"{path}\" clip-rule=\"evenodd\"/></clipPath></defs>
    <rect x=\"1\" y=\"1\" width=\"198\" height=\"198\" rx=\"12\" fill=\"#121218\" stroke=\"rgba(255,255,255,0.08)\"/>
    {hatch}{outline}
    <g class=\"llp-badge\" font-size=\"11\" fill=\"#ddd\">{badges}</g>
  </svg>"
    )
}

/// Bild der Ebene aus dem Entwurf im Editor (preview_of in llibh.rs: leere Felder → Startwerte)
pub fn laser_pv(d: &Value) -> Pv {
    Pv {
        color: text(d, "color").to_string(),
        mode: text(d, "mode").to_string(),
        interval: or(num(d, "interval"), 0.1),
        angle: or(num(d, "angle"), 0.0),
        power: or(num(d, "power"), 0.0),
        passes: 1f64.max(js_round(or(num(d, "passes"), 1.0))),
        air: d.get("air") == Some(&Value::Bool(true)),
        fill_kind: d.get("fillKind").and_then(Value::as_str).unwrap_or("undefined").to_string(),
    }
}

/// Bild auf einem Art-Knopf (mode_button_html in llibh.rs)
pub fn mode_pv(m: &str) -> Pv {
    Pv { color: "#c9c9d6".into(), mode: m.into(), interval: 0.22, angle: 45.0, power: 100.0, passes: 1.0, air: false, fill_kind: "undefined".into() }
}

/// Zeile unter dem Bild: „Linie · 100 % · 300 mm/min“ (+ „ · 2×“)
pub fn laser_label(d: &Value, tx: &Texts) -> String {
    let p = laser_pv(d);
    let f2 = crate::libdata::fmt;
    let mut s = tx.tv("laser.info", &[("mode", tx.t(&format!("laser.mode.{}", p.mode))), ("p", f2(p.power)), ("f", f2(or(num(d, "speed"), 0.0)))]);
    if p.passes > 1.0 {
        s += &format!(" · {}×", js(p.passes));
    }
    s
}

/// „entspricht ca. 254 DPI“ zum Linienabstand (leer ohne Abstand)
pub fn laser_dpi(d: &Value, tx: &Texts) -> String {
    let iv = num(d, "interval");
    if iv > 0.0 {
        tx.tv("llib.dpi", &[("dpi", js(js_round(25.4 / iv)))])
    } else {
        String::new()
    }
}

// ------------------------------------------------------------------ Drehbank

// Farben: Stahl (Teil, von oben beleuchtet), Halter (dunkel brüniert), Platte (goldfarben beschichtet)
const DEFS: &str = r##"<defs>
  <linearGradient id="ltgPart" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="#8590a2"/><stop offset="0.22" stop-color="#d9dee6"/><stop offset="0.6" stop-color="#9ba6b7"/><stop offset="1" stop-color="#788395"/></linearGradient>
  <linearGradient id="ltgHold" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="#2b2f37"/><stop offset="0.35" stop-color="#656d7a"/><stop offset="0.6" stop-color="#454b56"/><stop offset="1" stop-color="#23262d"/></linearGradient>
  <linearGradient id="ltgIns" x1="0" x2="1" y1="0" y2="1"><stop offset="0" stop-color="#fbe391"/><stop offset="0.45" stop-color="#d9a93a"/><stop offset="1" stop-color="#8f6717"/></linearGradient>
  <radialGradient id="ltgScrew" cx="0.35" cy="0.3" r="0.9"><stop offset="0" stop-color="#8b93a0"/><stop offset="0.6" stop-color="#3a3f48"/><stop offset="1" stop-color="#16181d"/></radialGradient>
</defs>"##;

/// `v.toFixed(1)`
fn n(v: f64) -> String {
    to_fixed(v, 1)
}
fn axis(w: f64, h: f64) -> String {
    format!(r##"<path d="M14 {} H{}" stroke="#fff6" stroke-dasharray="9 4 2 4"/>"##, js(h - 14.0), js(w - 14.0))
}
/// Schraube mit Sternprofil (Torx)
fn screw(cx: f64, cy: f64, r: f64) -> String {
    let mut star = String::new();
    for k in 0..12 {
        let a = k as f64 * PI / 6.0;
        let q = r * (if k % 2 == 1 { 0.3 } else { 0.55 });
        star += &format!("{}{} {}", if k > 0 { "L" } else { "M" }, n(cx + q * crate::jsmath::cos(a)), n(cy + q * crate::jsmath::sin(a)));
    }
    format!(r##"<circle cx="{}" cy="{}" r="{}" fill="url(#ltgScrew)" stroke="#0c0d10"/><path d="{star}z" fill="#0c0d10"/>"##, n(cx), n(cy), js(r))
}
fn svg(w: f64, h: f64, inner: &str) -> String {
    format!(
        r##"<svg viewBox="0 0 {w} {h}" width="{w}" height="{h}" style="max-width:100%" xmlns="http://www.w3.org/2000/svg">{DEFS}<clipPath id="ltgClip"><rect x="1" y="1" width="{w2}" height="{h2}" rx="12"/></clipPath><rect x="1" y="1" width="{w2}" height="{h2}" rx="12" fill="#121218" stroke="rgba(255,255,255,0.08)"/><g clip-path="url(#ltgClip)">{inner}</g></svg>"##,
        w = js(w),
        h = js(h),
        w2 = js(w - 2.0),
        h2 = js(h - 2.0)
    )
}
/// nur die Mittellinie (über dem Foto des Bohrers)
pub fn axis_svg(w: f64, h: f64) -> String {
    format!(r##"<svg viewBox="0 0 {w} {h}" width="{w}" height="{h}" xmlns="http://www.w3.org/2000/svg">{}</svg>"##, axis(w, h), w = js(w), h = js(h))
}

/// Maße des liegenden Bohrers (drill-Zweig von tool_svg): Bild-Ø d, Länge len, Werkzeug-Ø mm, Länge l in mm, Spitze bei tip_x
struct Drill {
    d: f64,
    len: f64,
    mm: f64,
    l: f64,
    flute: f64,
    tip_x: f64,
}
fn drill_dims(x: &Value, w: f64) -> Drill {
    let dia = num(x, "dia");
    let d = 8f64.max(36f64.min(dia * 3.0));
    let len = w / 2.0;
    let mm = 0.3f64.max(dia);
    let l = len / d * mm;
    Drill { d, len, mm, l, flute: l * 0.72, tip_x: w / 2.0 - 20.0 }
}

/// Schneide am Teil (tool_svg in latlibh.rs): oben das Werkzeug, darunter das Material (Z waagerecht, Futter links).
/// `img` = Bild des Bohrers (toolImageTag der App); None = goldfarbener Ersatz wie in der App ohne Bild
pub fn lathe_svg(x: &Value, w: f64, h: f64, img: Option<&str>) -> String {
    let f = |k: &str| num(x, k);
    let (typ, hand) = (text(x, "type"), x.get("hand").and_then(Value::as_str));
    let px = w / 2.0;
    let base = h - 52.0;
    let py = if typ == "turn" { base + 14.0 } else { base };
    let part = format!(
        r##"{}<rect x="14" y="{}" width="{}" height="{}" fill="url(#ltgPart)"/>{}"##,
        if hand == Some("N") { String::new() } else { format!(r##"<rect x="14" y="{}" width="{}" height="15" fill="url(#ltgPart)"/>"##, js(base), js(px - 14.0)) },
        js(base + 14.0),
        js(w - 28.0),
        js(h - base - 28.0),
        axis(w, h)
    );
    if typ == "drill" {
        let dr = drill_dims(x, w);
        let drill = match img {
            Some(img) => format!(r#"<g transform="translate({} {}) rotate(90)">{}</g>"#, n(dr.tip_x), js(h - 14.0), img),
            None => format!(r##"<path d="M{} {} l14 -{} H{} V{} z" fill="url(#ltgIns)" stroke="#6b4d0c"/>"##, js(dr.tip_x), js(h - 14.0), js(dr.d / 2.0), js(w - 20.0), js(h - 14.0)),
        };
        let tool = format!(r##"<rect x="14" y="{}" width="{}" height="{}" fill="url(#ltgPart)"/>{drill}{}"##, js(py), js(w - 90.0), js(h - py - 14.0), axis(w, h));
        return svg(w, h, &tool);
    }
    if ["bore", "thread", "threadIn"].contains(&typ) {
        return svg(w, h, &inner_svg(x, w, h));
    }
    if typ == "groove" {
        // Stechschwert (Halter) mit goldfarbener Stechplatte unten
        let wd = 8f64.max(50f64.min(f("width") * 9.0));
        let x0 = px - wd / 2.0;
        let tip = 26f64.min(wd * 1.6);
        let mut o = format!(r##"<path d="M14 {} H{} V{} H{} V{} H{} V{} H14 z" fill="url(#ltgPart)"/>"##, js(py), n(x0), js(py + 24.0), n(x0 + wd), js(py), js(w - 14.0), js(h - 14.0));
        o += &format!(r##"<rect x="{}" y="14" width="{}" height="{}" fill="url(#ltgHold)" stroke="#14161a"/>"##, n(x0 + 1.0), n(wd - 2.0), n(py + 24.0 - tip - 14.0));
        o += &format!(
            r##"<path d="M{} {} L{} {} H{} L{} {} z" fill="url(#ltgIns)" stroke="#6b4d0c" stroke-linejoin="round"/>"##,
            n(x0 + 1.0),
            n(py + 24.0 - tip),
            n(x0),
            js(py + 24.0),
            n(x0 + wd),
            n(x0 + wd - 1.0),
            n(py + 24.0 - tip)
        );
        o += &format!(r##"<path d="M{} {} H{}" stroke="#fff5"/>{}"##, n(x0 + 2.0), n(py + 24.0 - tip * 0.45), n(x0 + wd - 2.0), axis(w, h));
        return svg(w, h, &o);
    }
    // Kanten ab der Spitze: Hauptschneide unter kappa, Nebenschneide eps weiter (bei L gespiegelt)
    let eps = 10f64.max(f("eps"));
    let k = if hand == Some("N") { (180.0 - eps) / 2.0 } else { f("kappa") };
    let m = if hand == Some("L") { -1.0 } else { 1.0 };
    let l: f64 = 74.0;
    let dir = |deg: f64| {
        let a = deg * PI / 180.0;
        (-crate::jsmath::cos(a) * m, -crate::jsmath::sin(a))
    };
    let (ax, ay) = dir(k);
    let (bx, by) = dir(k + eps);
    let rn = 16f64.min(f("nose") * 14.0);
    let q = (l * 0.6).min(rn / crate::jsmath::tan(eps * PI / 360.0));
    let (a_x, a_y) = (px + ax * l, py + ay * l);
    let (b_x, b_y) = (px + bx * l, py + by * l);
    let (c_x, c_y) = (a_x + bx * l, a_y + by * l);
    let arc = if rn > 0.5 { format!("A{} {} 0 0 {} {} {}", n(rn), n(rn), if m > 0.0 { 0 } else { 1 }, n(px + bx * q), n(py + by * q)) } else { String::new() };
    let p = format!("M{} {} L{} {} {arc} L{} {} L{} {} z", n(a_x), n(a_y), n(px + ax * q), n(py + ay * q), n(b_x), n(b_y), n(c_x), n(c_y));
    let cx = (a_x + b_x) / 2.0;
    let cy = (a_y + b_y) / 2.0;
    // Halter: Schaft nach oben aus dem Bild, unten folgt er der Platte (etwas kleiner, damit die Schneiden frei stehen)
    let hw = 30.0;
    let seat = format!(
        "M{} 2 V{} L{} {} L{} {} L{} {} L{} {} V2 z",
        n(cx - hw),
        n(cy - 6.0),
        n(cx + (a_x - cx) * 0.8),
        n(cy + (a_y - cy) * 0.8),
        n(cx + (px - cx) * 0.62),
        n(cy + (py - cy) * 0.62),
        n(cx + (b_x - cx) * 0.8),
        n(cy + (b_y - cy) * 0.8),
        n(cx + hw),
        n(cy - 6.0)
    );
    let tool = format!(
        r##"<path d="{seat}" fill="url(#ltgHold)" stroke="#14161a" stroke-linejoin="round"/><path d="{p}" fill="url(#ltgIns)" stroke="#6b4d0c" stroke-linejoin="round"/><path d="{p}" transform="translate({} {}) scale(0.7) translate({} {})" fill="#ffffff14" stroke="#fff6" stroke-width="1.4" stroke-linejoin="round"/>{}"##,
        n(cx),
        n(cy),
        n(-cx),
        n(-cy),
        screw(cx, cy, 8.0)
    );
    let body = if m > 0.0 { part } else { format!(r#"<g transform="translate({} 0) scale(-1 1)">{part}</g>"#, js(w)) };
    svg(w, h, &format!("{body}{tool}"))
}

/// Bohrstange und Gewindestähle: die Schneide am Teil. Innen liegt die Wand oben, die Stange kommt von rechts
fn inner_svg(x: &Value, w: f64, h: f64) -> String {
    let (typ, px) = (text(x, "type"), w / 2.0);
    let inside = typ != "thread";
    // Kante des Teils an der Spitze; dir = wohin das Material liegt (−1 = oben)
    let (edge, dir) = if inside { (62.0, -1.0) } else { (h - 48.0, 1.0) };
    let far = if inside { 14.0 } else { h - 14.0 };
    let mut part = format!("M14 {} ", js(far));
    if typ == "bore" {
        // links steht noch, was die Schneide wegnimmt
        part += &format!("V{} H{} V{} H{} ", js(edge + 14.0), js(px), js(edge), js(w - 14.0));
    } else {
        // Gewinde rechts von der Schneide fertig: Steigung 20, Zahn 60°, Spitze gekappt
        let (p, deep) = (20.0, 13.0);
        part += &format!("V{} H{} ", js(edge), n(px - deep / 1.732));
        let mut k = px;
        while k < w - 14.0 {
            part += &format!("L{} {} L{} {} H{} ", n(k), js(edge + dir * deep), n((k + deep / 1.732).min(w - 14.0)), js(edge), n((k + p - deep / 1.732).min(w - 14.0)));
            k += p;
        }
        part += &format!("H{} ", js(w - 14.0));
    }
    let mut o = format!(r##"<path d="{part}V{} z" fill="url(#ltgPart)"/>{}"##, js(far), axis(w, h));
    let bore = typ == "bore";
    let tip = if bore { edge } else { edge + dir * 13.0 };
    // Punkt der Platte: x ab der Spitze, y von der Spitze weg vom Material
    let at = |a: f64, b: f64| format!("{} {}", n(px + a), n(tip - dir * b));
    let ins = if bore {
        let (k, e) = (f64::to_radians(num(x, "kappa")), f64::to_radians(num(x, "eps").max(10.0)));
        let ray = |a: f64| (-crate::jsmath::cos(a) * 44.0, crate::jsmath::sin(a) * 44.0);
        let (a, b) = (ray(k), ray(k + e));
        format!("M{} L{} L{} L{} z", at(0.0, 0.0), at(a.0, a.1), at(a.0 + b.0, a.1 + b.1), at(b.0, b.1))
    } else {
        format!("M{} L{} L{} L{} L{} z", at(0.0, 0.0), at(22.0, 38.1), at(22.0, 58.0), at(-22.0, 58.0), at(-22.0, 38.1))
    };
    o += &if inside {
        let left = px + if bore { 14.0 } else { -14.0 };
        format!(r##"<rect x="{}" y="{}" width="{}" height="46" rx="5" fill="url(#ltgHold)" stroke="#14161a"/>"##, n(left), n(tip + 18.0), js(w))
    } else {
        format!(r##"<rect x="{}" y="2" width="60" height="{}" rx="3" fill="url(#ltgHold)" stroke="#14161a"/>"##, n(px - 20.0), n(tip - 44.0))
    };
    let c = if bore { (22.0, 24.0) } else { (0.0, 46.0) };
    o + &format!(r##"<path d="{ins}" fill="url(#ltgIns)" stroke="#6b4d0c" stroke-linejoin="round"/>{}"##, screw(px + c.0, tip - dir * c.1, 7.0))
}

/// Foto des Bohrers wie toolImageTag(spec, "side", frame, d, len) der App: 2 Schneiden, Spitze 118°, Drall rechts
pub fn drill_photo(x: &Value, w: f64) -> crate::toolpic::Photo {
    let dr = drill_dims(x, w);
    let mm = dr.mm;
    let hh = (mm / 2.0) / crate::jsmath::tan(59.0 * PI / 180.0);
    crate::toolpic::Photo {
        tool: crate::toolmesh::Tool { kind: "drill".into(), diameter: mm, flutes: 2.0, helix: Some("up".into()), coating: None },
        cut: vec![[0.0, 0.0], [mm / 2.0, hh], [mm / 2.0, dr.flute]],
        rest: vec![[mm / 2.0, dr.flute], [mm / 2.0, dr.l]],
        view: "side",
        frame: [-mm / 2.0, mm / 2.0, 0.0, dr.l],
        at: [0.0, 0.0, dr.d, dr.len],
    }
}

/// Ecken des gedrehten Bohrer-Fotos im Bild (rotate(90) um die Spitze): Bildpunkte oben links, oben rechts, unten rechts,
/// unten links des Fotos → Stellen im w × h-Bild
pub fn drill_quad(x: &Value, w: f64, h: f64) -> [[f64; 2]; 4] {
    let dr = drill_dims(x, w);
    let cy = h - 14.0;
    [[dr.tip_x + dr.len, cy - dr.d / 2.0], [dr.tip_x + dr.len, cy + dr.d / 2.0], [dr.tip_x, cy + dr.d / 2.0], [dr.tip_x, cy - dr.d / 2.0]]
}

// ------------------------------------------------------------------ Rastern und zeichnen

/// SVG-Text als Bild (gemerkt: gleicher Text + gleiche Größe = gleiches Bild). None = nicht lesbar
pub fn svg_texture(ctx: &egui::Context, svg: &str, w: f32, h: f32) -> Option<TextureHandle> {
    let k = ctx.pixels_per_point().max(2.0);
    let (pw, ph) = ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32);
    let key = format!("{pw}x{ph}|{svg}");
    let id = egui::Id::unique("libpics-svg");
    type Cache = std::collections::HashMap<String, Option<TextureHandle>>;
    if let Some(hit) = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(id).get(&key).cloned()) {
        return hit;
    }
    let img = raster(svg, pw, ph);
    let tex = img.map(|i| ctx.load_texture("libpics", i, egui::TextureOptions::LINEAR));
    ctx.data_mut(|d| {
        let m = d.get_temp_mut_or_default::<Cache>(id);
        if m.len() > 200 {
            m.clear();
        }
        m.insert(key, tex.clone());
    });
    tex
}

/// SVG mit resvg auf pw × ph Bildpunkte rastern (viewBox füllt das Bild)
pub fn raster(svg: &str, pw: u32, ph: u32) -> Option<egui::ColorImage> {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pm = resvg::tiny_skia::Pixmap::new(pw, ph)?;
    let s = tree.size();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(pw as f32 / s.width(), ph as f32 / s.height()), &mut pm.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pm.data()))
}

/// SVG an die Stelle r zeichnen
pub fn paint_svg(p: &egui::Painter, svg: &str, r: Rect) {
    if let Some(t) = svg_texture(p.ctx(), svg, r.width(), r.height()) {
        p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

/// Bild der Ebene (size × size) mit den Plaketten-Texten
pub fn paint_laser(p: &egui::Painter, icons: &mut crate::icons::Icons, pv: &Pv, at: egui::Pos2, size: f32) {
    let r = Rect::from_min_size(at, vec2(size, size));
    paint_svg(p, &laser_svg(pv, f64::from(size)), r);
    let s = size / 200.0;
    let to = |x: f32, y: f32| pos2(at.x + x * s, at.y + y * s);
    if pv.passes > 1.0 {
        p.text(to(170.0, 22.0), egui::Align2::CENTER_CENTER, format!("{}×", js(pv.passes)), crate::theme::font(11.0 * s, crate::theme::W::Regular), Color32::from_rgb(0xdd, 0xdd, 0xdd));
    }
    if pv.air {
        let c = to(30.0, 22.0);
        icons.paint(p.ctx(), p, "wind", Rect::from_center_size(c, egui::Vec2::splat(12.0 * s)), Color32::from_rgb(0xdd, 0xdd, 0xdd));
    }
}

/// Bild des Drehwerkzeugs (w × h) an die Stelle `at`; der Bohrer als gerechnetes Foto
pub fn paint_lathe(p: &egui::Painter, x: &Value, at: egui::Pos2, w: f32, h: f32) {
    let r = Rect::from_min_size(at, vec2(w, h));
    let (wf, hf) = (f64::from(w), f64::from(h));
    if text(x, "type") != "drill" {
        paint_svg(p, &lathe_svg(x, wf, hf, None), r);
        return;
    }
    let tex = crate::toolpic::photo_texture(p.ctx(), &drill_photo(x, wf), None);
    let Some(tex) = tex else {
        paint_svg(p, &lathe_svg(x, wf, hf, None), r);
        return;
    };
    paint_svg(p, &lathe_svg(x, wf, hf, Some("")), r);
    let q = drill_quad(x, wf, hf);
    let pt = |i: usize| pos2(at.x + q[i][0] as f32, at.y + q[i][1] as f32);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for (i, uv) in [(0, pos2(0.0, 0.0)), (1, pos2(1.0, 0.0)), (2, pos2(1.0, 1.0)), (3, pos2(0.0, 1.0))] {
        mesh.vertices.push(egui::epaint::Vertex { pos: pt(i), uv, color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.with_clip_rect(r.shrink(1.0)).add(egui::Shape::mesh(mesh));
    paint_svg(p, &axis_svg(wf, hf), r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Laser-Bild wie preview_svg der App: Linienabstand übertrieben, Deckkraft nach Leistung, Schraffur gedreht
    #[test]
    fn laser_picture_like_the_app() {
        let pv = Pv { color: "#ef4444".into(), mode: "line".into(), interval: 0.1, angle: 0.0, power: 100.0, passes: 1.0, air: false, fill_kind: "lines".into() };
        let s = laser_svg(&pv, 210.0);
        assert!(s.starts_with("<svg class=\"llp-svg\" viewBox=\"0 0 200 200\" width=\"210\" height=\"210\""), "{s}");
        assert!(s.contains(&format!(r##"<path d="{LASER_PATH}" fill="none" fill-rule="evenodd" stroke="#ef4444" stroke-width="2.4" opacity="1.00"/>"##)));
        assert!(!s.contains("<line"));
        // Füllen mit 40 %: Deckkraft 0.35 + 0.26 = 0.61 (toFixed 2), Abstand 0.1·45 = 4.5 → 67 Linien
        let pv = Pv { mode: "fill".into(), power: 40.0, interval: 0.1, angle: 30.0, ..pv };
        let s = laser_svg(&pv, 200.0);
        assert!(s.contains(r##"<g transform="translate(100 100) rotate(-30)" stroke="#ef4444" stroke-width="1.6" opacity="0.61">"##), "{s}");
        assert_eq!(s.matches("<line ").count(), 67);
        assert!(s.contains(r#"<line x1="-150" y1="-150.00" x2="150" y2="-150.00"/><line x1="-150" y1="-145.50""#));
        assert!(!s.contains("stroke-width=\"2.4\""));
        // Kreuz: zweite Schar um 90° − Winkel; Ringe statt Linien
        let s = laser_svg(&Pv { fill_kind: "cross".into(), ..pv.clone() }, 200.0);
        assert!(s.contains("rotate(60)"));
        let s = laser_svg(&Pv { fill_kind: "rings".into(), ..pv.clone() }, 200.0);
        assert!(s.contains(r#"<circle cx="100" cy="100" r="30.5"/>"#) && !s.contains("<line"));
        // Plaketten
        let s = laser_svg(&Pv { passes: 3.0, air: true, ..pv }, 200.0);
        assert!(s.contains(">3×</text>") && s.contains("rgba(80,170,255,0.18)"));
        // Knopf-Bild der Art
        assert!(laser_svg(&mode_pv("fill+line"), 40.0).contains(r##"rotate(-45)" stroke="#c9c9d6" stroke-width="1.6" opacity="1.00""##));
    }

    #[test]
    fn laser_values_and_texts_like_the_app() {
        let tx = Texts::new("de");
        let d = json!({ "color": "#22c55e", "mode": "fill", "interval": 0, "power": 30, "speed": 1500, "passes": 2.4 });
        let pv = laser_pv(&d);
        assert_eq!((pv.interval, pv.passes, pv.fill_kind.as_str()), (0.1, 2.0, "undefined"));
        assert_eq!(laser_label(&d, &tx), "Füllen · 30 % · 1500 mm/min · 2×");
        assert_eq!(laser_dpi(&d, &tx), "");
        assert_eq!(laser_dpi(&json!({ "interval": 0.1 }), &tx), "entspricht ca. 254 DPI");
    }

    /// Drehmeißel-Bild wie tool_svg der App (CCMT 80 R0.4 rechts, 260 × 190)
    #[test]
    fn lathe_picture_like_the_app() {
        let t = json!({ "type": "turn", "hand": "R", "kappa": 95, "eps": 80, "nose": 0.4 });
        let s = lathe_svg(&t, 260.0, 190.0, None);
        assert!(s.starts_with(r#"<svg viewBox="0 0 260 190" width="260" height="190""#));
        // Teil: Absatz links bis zur Mitte, darunter der volle Stab, Mittellinie
        assert!(s.contains(r##"<rect x="14" y="138" width="116" height="15" fill="url(#ltgPart)"/><rect x="14" y="152" width="232" height="24" fill="url(#ltgPart)"/><path d="M14 176 H246" stroke="#fff6" stroke-dasharray="9 4 2 4"/>"##), "{s}");
        // Platte: Spitze bei (130, 152), Radius 0.4·14 = 5.6
        assert!(s.contains("A5.6 5.6 0 0 0"), "{s}");
        assert!(s.contains("fill=\"url(#ltgIns)\"") && s.contains("fill=\"url(#ltgScrew)\""));
        // links: Teil gespiegelt, Bogen andersherum; neutral: kein Absatz
        let s = lathe_svg(&json!({ "type": "turn", "hand": "L", "kappa": 95, "eps": 55, "nose": 0.2 }), 260.0, 190.0, None);
        assert!(s.contains(r#"<g transform="translate(260 0) scale(-1 1)">"#) && s.contains(" 0 0 1 "));
        let s = lathe_svg(&json!({ "type": "turn", "hand": "N", "kappa": 95, "eps": 35, "nose": 0.4 }), 260.0, 190.0, None);
        assert!(!s.contains(r#"height="15""#));
        // Stechstahl 2 mm: Schwert 18 breit
        let s = lathe_svg(&json!({ "type": "groove", "width": 2 }), 260.0, 190.0, None);
        assert!(s.contains(r##"<path d="M14 138 H121.0 V162 H139.0 V138 H246 V176 H14 z" fill="url(#ltgPart)"/>"##), "{s}");
        // Bohrer ohne Foto: goldfarbener Ersatz; mit Foto: gedreht an der Spitze
        let d = json!({ "type": "drill", "dia": 5 });
        assert!(lathe_svg(&d, 260.0, 190.0, None).contains(r##"<path d="M110 176 l14 -7.5 H240 V176 z""##));
        assert!(lathe_svg(&d, 260.0, 190.0, Some("")).contains(r#"<g transform="translate(110.0 176) rotate(90)"></g>"#));
        let ph = drill_photo(&d, 260.0);
        assert_eq!(ph.at, [0.0, 0.0, 15.0, 130.0]);
        assert_eq!(ph.frame, [-2.5, 2.5, 0.0, 130.0 / 15.0 * 5.0]);
        assert_eq!(drill_quad(&d, 260.0, 190.0), [[240.0, 168.5], [240.0, 183.5], [110.0, 183.5], [110.0, 168.5]]);
    }

    /// Die Bilder lassen sich rastern (resvg ohne Schriften überspringt die Texte der Plaketten)
    #[test]
    fn pictures_raster() {
        let pv = Pv { color: "#ef4444".into(), mode: "fill+line".into(), interval: 0.2, angle: 10.0, power: 80.0, passes: 2.0, air: true, fill_kind: "lines".into() };
        let img = raster(&laser_svg(&pv, 200.0), 200, 200).expect("laser");
        // Mitte des Lochs bleibt dunkel, der Rand der Form ist rot
        let px = |x: usize, y: usize| img.pixels()[y * 200 + x];
        assert!(px(100, 100).r() < 40, "{:?}", px(100, 100));
        assert!(px(25, 100).r().max(px(26, 100).r()) > 100, "{:?}", px(26, 100));
        // innen: die Wand oben ist hell, darunter in der Bohrung liegt die Stange; Gewinde außen: Teil unten hell
        for (t, y) in [("bore", 30), ("threadIn", 30), ("thread", 160)] {
            let img = raster(&lathe_svg(&crate::latheset::new_tool(t).unwrap(), 260.0, 190.0, None), 260, 190).expect("lathe");
            assert!(img.pixels()[y * 260 + 30].g() > 120, "{t}");
            if let Ok(dir) = std::env::var("LATHE_PICS") {
                let raw: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
                std::fs::write(format!("{dir}/{t}.ppm"), [b"P6 260 190 255\n".as_slice(), &raw].concat()).unwrap();
            }
            assert!(img.pixels()[(if t == "thread" { 125 } else { 68 }) * 260 + 136].r() > 150, "{t}: insert");
        }
        for t in [json!({ "type": "turn", "hand": "R", "kappa": 95, "eps": 80, "nose": 0.4 }), json!({ "type": "groove", "width": 3 }), json!({ "type": "drill", "dia": 8 })] {
            let img = raster(&lathe_svg(&t, 260.0, 190.0, None), 260, 190).expect("lathe");
            // Stahl des Teils unten ist hell
            assert!(img.pixels()[160 * 260 + 30].g() > 120, "{t}");
        }
        assert!(raster(&axis_svg(260.0, 190.0), 260, 190).is_some());
    }
}
