//! WERKZEUG-ZEICHNUNG (SVG) – wie die Bilder in Estlcams Werkzeug-Dialog
//!
//! `side`: Seitenansicht maßstäblich – Schaft, Schneiden mit Spiral-Richtung, Spitze je nach Art, auf Wunsch mit Bemaßung.
//! `end`: Draufsicht von unten – man sieht, wie viele Schneiden der Fräser hat.
//! Antwort: { pic, photo: [vor, nach], drawn }. `pic` sagt, welches Bild wie ein Foto das Fenster rechnen lassen soll
//! (toolRender.ts legt es zwischen die beiden Teile von `photo`); gibt es hier keins, zeigt das Fenster die
//! Linien-Zeichnung `drawn`.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{cos, js_num, js_round, sin, tan};
use crate::toolprofile::{cone_height, full_profile, Geom};
use serde_json::{json, Value};
use std::f64::consts::PI;

type P = [f64; 2];

/// Zahl mit höchstens zwei Stellen
fn n(v: f64) -> String {
    js_num(js_round(v * 100.0) / 100.0)
}
/// Maß mit höchstens drei Stellen
fn fmt(v: f64) -> String {
    js_num(js_round(v * 1000.0) / 1000.0)
}

/// Maße, aus denen kein Umriss wird (leeres Feld beim Tippen)?
fn unusable(g: &Value) -> bool {
    ["diameter", "shankDia", "fluteLen", "length", "angle", "tipDia", "cornerR", "pitch", "neckDia", "headH"].iter().any(|k| g.get(k).is_some_and(|v| !v.is_number()))
}

struct Tool {
    g: Geom,
    flutes: f64,
    helix: String,
    cut: Vec<P>,
    all: Vec<P>,
    top: f64,
    total: f64,
    cone: f64,
}
impl Tool {
    fn new(v: &Value) -> Tool {
        let g = Geom::from_json(v);
        let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
        // ohne brauchbare Maße: kleiner gerader Platzhalter
        let (cut, all, top, total) = full_profile(&g);
        let cone = cone_height(&g);
        let fine = |pts: &[P]| pts.iter().flatten().all(|v| v.is_finite());
        let ok = !unusable(v) && fine(&cut) && fine(&all) && top.is_finite() && total.is_finite() && cone.is_finite();
        let (cut, all, top, total, cone) = if !ok {
            (vec![[0.0, 0.0], [1.0, 0.0], [1.0, 2.0]], vec![[0.0, 0.0], [1.0, 0.0], [1.0, 6.0]], 2.0, 6.0, 0.0)
        } else {
            (cut, all, top, total, cone)
        };
        Tool { flutes: mx(1.0, mn(12.0, js_round(num("flutes")))), helix: v.get("helix").and_then(Value::as_str).unwrap_or("").into(), g, cut, all, top, total, cone }
    }
    fn conical(&self) -> bool {
        matches!(self.g.kind.as_str(), "vbit" | "chamfer" | "countersink" | "roundover")
    }
    /// Was das Bild zeigt: Schneiden bis oben an die Nuten, dann der Rest bis zum Schaftende, auf Wunsch der Farbring
    fn picture(&self, ring: Option<&str>, view: &str, frame: [f64; 4], w: f64, h: f64, attrs: String) -> Value {
        if !(w > 0.0 && h > 0.0) {
            return Value::Null;
        }
        let mut cut = self.cut.clone();
        let last = cut[cut.len() - 1];
        if (last[1] - self.top).abs() > 1e-9 {
            cut.push([last[0], self.top]);
        }
        let mut rest = vec![cut[cut.len() - 1]];
        rest.extend_from_slice(&self.all[self.cut.len()..]);
        json!({ "cut": cut, "rest": rest, "ring": ring.and_then(hex_rgb), "view": view, "frame": frame, "w": w, "h": h, "attrs": attrs })
    }
}

/// „#rrggbb“ → Farbe 0…1
fn hex_rgb(hex: &str) -> Option<[f64; 3]> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_or(0.0, |v| f64::from(v) / 255.0);
    Some([c(0), c(2), c(4)])
}

/// rechte Hälfte → ganzer Umriss
fn mirror(half: &[P]) -> Vec<P> {
    let tip = half[0][0] == 0.0;
    let right = &half[usize::from(tip)..];
    let mut out: Vec<P> = if tip { vec![half[0]] } else { vec![] };
    out.extend_from_slice(right);
    out.extend(right.iter().rev().map(|p| [-p[0], p[1]]));
    out
}

pub struct Side<'a> {
    pub w: f64,
    pub h: f64,
    pub dims: bool,
    pub accent: Option<&'a str>,
    /// eigene Kennung (Verläufe und Pfeile im Dokument)
    pub id: &'a str,
    /// Wort für „Schaft“
    pub shank: &'a str,
}

/// Seitenansicht. Spitze unten, Schaft oben
pub fn side(v: &Value, o: &Side) -> Value {
    let t = Tool::new(v);
    let (g, id, top, total) = (&t.g, o.id, t.top, t.total);
    let max_r = mx(g.diameter, g.shank_dia) / 2.0;
    let (pad_x, pad_top, pad_bot) = if o.dims { (64.0, 14.0, 34.0) } else { (4.0, 3.0, 3.0) };
    let s = mn((o.w - 2.0 * pad_x) / (2.0 * max_r), (o.h - pad_top - pad_bot) / total);
    let cx = o.w / 2.0;
    let by = o.h - pad_bot - mx(0.0, (o.h - pad_top - pad_bot - total * s) / 2.0);
    let x = |v: f64| cx + v * s;
    let y = |v: f64| by - v * s;
    let path = |pts: &[P]| format!("M{}Z", pts.iter().map(|p| format!("{},{}", n(x(p[0])), n(y(p[1])))).collect::<Vec<_>>().join("L"));
    let r = g.diameter / 2.0;
    let conical = t.conical();
    let taper = g.kind == "taper";
    let round = g.kind == "roundover";
    let tip = g.tip_dia / 2.0;

    // Bemaßung
    let mut dims = String::new();
    if o.dims {
        let arrow = |x1: f64, y1: f64, x2: f64, y2: f64| {
            format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" marker-start=\"url(#{id}a)\" marker-end=\"url(#{id}a)\" />",
                n(x1),
                n(y1),
                n(x2),
                n(y2)
            )
        };
        let ext = |x1: f64, y1: f64, x2: f64, y2: f64| format!("<line class=\"tg-ext\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" />", n(x1), n(y1), n(x2), n(y2));
        // Ø unten
        let yd = by + 18.0;
        let y_edge = y(if conical { t.cone } else { 0.0 });
        dims += &ext(x(-r), y_edge, x(-r), yd + 4.0);
        dims += &ext(x(r), y_edge, x(r), yd + 4.0);
        dims += &arrow(x(-r), yd, x(r), yd);
        dims += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">Ø {}</text>", n(cx), n(yd + 13.0), fmt(g.diameter));
        // Schneidenlänge rechts
        let xl = x(max_r) + 14.0;
        dims += &ext(x(r) + 2.0, y(top), xl + 4.0, y(top));
        dims += &ext(x(if conical { tip } else { r }) + 2.0, y(0.0), xl + 4.0, y(0.0));
        dims += &arrow(xl, y(0.0), xl, y(top));
        dims += &format!("<text x=\"{}\" y=\"{}\">{}</text>", n(xl + 5.0), n((y(0.0) + y(top)) / 2.0 + 4.0), fmt(top));
        // Gesamtlänge links
        let xt = x(-max_r) - 16.0;
        dims += &ext(x(-g.shank_dia / 2.0) - 2.0, y(total), xt - 4.0, y(total));
        dims += &ext(x(if conical { -g.tip_dia / 2.0 } else { -r }) - 2.0, y(0.0), xt - 4.0, y(0.0));
        dims += &arrow(xt, y(0.0), xt, y(total));
        dims += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>", n(xt - 5.0), n((y(0.0) + y(total)) / 2.0 + 4.0), fmt(total));
        // Schaft-Ø oben
        if (g.shank_dia - g.diameter).abs() > 1e-6 {
            dims += &format!("<text x=\"{}\" y=\"{}\">{} Ø {}</text>", n(x(g.shank_dia / 2.0) + 6.0), n(y(total) + 12.0), o.shank, fmt(g.shank_dia));
        }
        // Winkel
        if (conical && !round) || taper || g.kind == "drill" || g.kind == "spotdrill" {
            dims += &format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" class=\"tg-angle\">{}°</text>", n(cx), n(y(t.cone * 0.5) + 4.0), fmt(g.angle));
        }
        if g.kind == "threadmill" {
            // neben die Schneiden (oberhalb der Schneidenlänge), damit die Zähne sichtbar bleiben
            let some = |v: f64| v != 0.0 && !v.is_nan();
            let lbl = if g.thread_single {
                format!("{}°{}", fmt(g.angle), if some(g.neck_dia) { format!(" · Ø{}", fmt(g.neck_dia)) } else { String::new() })
            } else {
                format!("P{} · {}°", fmt(if some(g.pitch) { g.pitch } else { 1.0 }), fmt(g.angle))
            };
            dims += &format!("<text x=\"{}\" y=\"{}\" class=\"tg-angle\">{lbl}</text>", n(x(r) + 6.0), n(y(top) - 8.0));
        }
        if g.kind == "tslot" && g.neck_dia > 0.0 {
            // neben den Hals: die Zahl gehört zum dünnen Teil über dem Kopf
            dims += &format!("<text x=\"{}\" y=\"{}\" class=\"tg-angle\">Ø{}</text>", n(x(r) + 6.0), n(y(mx(top, g.flute_len)) + 4.0), fmt(g.neck_dia));
        }
        if round && g.corner_r > 0.0 {
            // unter die Maßlinie der Schneidenlänge: neben dem Bogen ist kein Platz
            dims += &format!("<text x=\"{}\" y=\"{}\">R{}</text>", n(xl + 5.0), n(y(0.0) + 13.0), fmt(g.corner_r));
        }
        if g.kind == "bullnose" && g.corner_r > 0.0 {
            dims += &format!("<text x=\"{}\" y=\"{}\" class=\"tg-angle\">R{}</text>", n(x(r) + 4.0), n(y(0.0) - 2.0), fmt(g.corner_r));
        }
        dims = format!("<g class=\"tg-dims\">{dims}</g>");
    }

    // Spiral-/Schneiden-Linien im Schneidenbereich
    let mut stripes = String::new();
    let line = |x1: f64, y1: f64, x2: f64, y2: f64| format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" />", n(x(x1)), n(y(y1)), n(x(x2)), n(y(y2)));
    let fl = t.flutes;
    if t.helix == "straight" || conical || taper {
        let mut i = 0.0;
        while i < fl {
            let xr = cos((i + 0.5) / fl * PI);
            if !(xr.abs() > 0.97) {
                // Abrundfräser: senkrecht über dem Bogen, eine schräge Linie läge neben der gewölbten Schneide
                let (x0, y0) = if round { (r, g.edge_height(r * xr.abs())) } else { (if conical || taper { tip } else { r }, 0.0) };
                stripes += &line(x0 * xr, y0, r * xr, top);
            }
            i += 1.0;
        }
    } else {
        let k = 2.0 * r * tan(35.0 * PI / 180.0); // Steigung über die Breite (Drallwinkel ~35°)
        let step = mx(top / 14.0, (2.0 * r * 1.1) / fl);
        let split = top * 0.35;
        let mut q = -k;
        while q < top + k {
            let up = t.helix == "up" || (t.helix == "compression" && q < split);
            let (y1, y2) = if up { (q, q + k) } else { (q + k, q) };
            stripes += &line(-r, y1, r, y2);
            q += step;
        }
    }

    // Bild wie ein Foto (genau der Bereich −max_r…max_r × 0…Gesamtlänge); sonst die Linien-Zeichnung
    let (wi, hi) = (2.0 * max_r * s, total * s);
    let attrs = format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\"", n(x(-max_r)), n(y(total)), n(wi), n(hi));
    let pic = t.picture(o.accent, "side", [-max_r, max_r, 0.0, total], wi, hi, attrs);
    let accent = o.accent.filter(|a| !a.is_empty()).unwrap_or("#ffb547");
    let body = path(&mirror(&t.all));
    let mut cut = t.cut.clone();
    cut.push([cut[cut.len() - 1][0], top]);
    let cut_poly = path(&mirror(&cut));
    let drawn = format!(
        r##"<path d="{body}" fill="url(#{id}s)" stroke="#2b3036" stroke-width="0.8"/>
    <path d="{cut_poly}" fill="url(#{id}c)" stroke="#2b3036" stroke-width="0.8"/>
    <g clip-path="url(#{id}k)" stroke="rgba(30,25,15,0.7)" stroke-width="{}">{stripes}</g>"##,
        if o.dims { "1.6" } else { "0.9" }
    );
    let defs = format!(
        r##"<linearGradient id="{id}s" x1="0" x2="1"><stop offset="0" stop-color="#6b737d"/><stop offset="0.45" stop-color="#d6dce3"/><stop offset="1" stop-color="#5a616a"/></linearGradient>
      <linearGradient id="{id}c" x1="0" x2="1"><stop offset="0" stop-color="#7d6a45"/><stop offset="0.45" stop-color="{accent}"/><stop offset="1" stop-color="#6e5a33"/></linearGradient>
      <clipPath id="{id}k"><path d="{cut_poly}"/></clipPath>"##
    );
    let (w, h) = (js_num(o.w), js_num(o.h));
    let head = |defs: &str| {
        format!(
            r##"<svg class="tool-svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" xmlns="http://www.w3.org/2000/svg">
    <defs>
      {defs}
      <marker id="{id}a" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path d="M0,1 L9,5 L0,9 z" fill="currentColor"/></marker>
    </defs>
    "##
        )
    };
    let tail = format!("\n    {dims}\n  </svg>");
    json!({ "pic": pic, "photo": [head(""), tail], "drawn": format!("{}{drawn}{tail}", head(&defs)) })
}

/// Ansicht von unten: Kreis mit N Schneiden
pub fn end(v: &Value, size: f64, accent: &str) -> Value {
    let t = Tool::new(v);
    let (c, r) = (size / 2.0, size / 2.0 - 4.0);
    // Bild wie ein Foto: Blick von unten auf die Spitze, der größte Ø füllt den Kreis
    let rm = mx(t.g.diameter, 0.1) / 2.0;
    let d = 2.0 * r;
    let attrs = format!("x=\"{0}\" y=\"{0}\" width=\"{1}\" height=\"{1}\"", n(c - r), n(d));
    // NaN (leeres Feld) kann JSON nicht tragen: dann die Linien-Zeichnung
    let pic = if rm.is_nan() { Value::Null } else { t.picture(None, "end", [-rm, rm, -rm, rm], d, d, attrs) };
    let sz = js_num(size);
    let head = format!("<svg class=\"tool-svg tool-end\" viewBox=\"0 0 {sz} {sz}\" width=\"{sz}\" height=\"{sz}\" xmlns=\"http://www.w3.org/2000/svg\">");
    let fl = t.flutes;
    let mut parts = String::new();
    let mut i = 0.0;
    while i < fl {
        let a0 = i / fl * PI * 2.0 - PI / 2.0;
        let span = mn(0.55, 0.42 * (PI * 2.0 / fl));
        let r0 = r * 0.22;
        // Spanraum (dunkle Nut) hinter der Schneide
        let p1 = [c + r0 * cos(a0), c + r0 * sin(a0)];
        let p2 = [c + r * cos(a0), c + r * sin(a0)];
        let p3 = [c + r * cos(a0 - span), c + r * sin(a0 - span)];
        let q = [c + r * 0.45 * cos(a0 - span * 0.6), c + r * 0.45 * sin(a0 - span * 0.6)];
        let m = |p: &P| format!("{},{}", n(p[0]), n(p[1]));
        parts += &format!(
            "<path d=\"M{} L{} A{},{} 0 0 0 {} Q{} {}Z\" fill=\"#1d2126\"/>",
            m(&p1),
            m(&p2),
            n(r),
            n(r),
            m(&p3),
            m(&q),
            m(&p1)
        );
        // Schneide
        parts += &format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{accent}\" stroke-width=\"2.2\" stroke-linecap=\"round\"/>",
            n(p1[0]),
            n(p1[1]),
            n(p2[0]),
            n(p2[1])
        );
        i += 1.0;
    }
    let cs = js_num(c);
    let drawn = format!(
        "{head}\n    <circle cx=\"{cs}\" cy=\"{cs}\" r=\"{}\" fill=\"#9aa3ad\" stroke=\"#2b3036\" stroke-width=\"1\"/>\n    {parts}\n    <circle cx=\"{cs}\" cy=\"{cs}\" r=\"{}\" fill=\"#5a616a\"/>\n  </svg>",
        js_num(r),
        n(r * 0.12)
    );
    json!({ "pic": pic, "photo": [head, "</svg>"], "drawn": drawn })
}

/// Auftrag: { view: "side", g, w, h, dims, accent, id, shank } oder { view: "end", g, size, accent }
pub fn run(a: &Value) -> Value {
    let num = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let txt = |k: &str| a.get(k).and_then(Value::as_str);
    if txt("view") == Some("end") {
        return end(&a["g"], num("size"), txt("accent").unwrap_or("#ffb547"));
    }
    side(&a["g"], &Side { w: num("w"), h: num("h"), dims: a.get("dims").and_then(Value::as_bool) == Some(true), accent: txt("accent"), id: txt("id").unwrap_or("tg"), shank: txt("shank").unwrap_or("") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_and_end_view() {
        let g = json!({ "type": "endmill", "diameter": 6, "shankDia": 8, "fluteLen": 20, "length": 50, "flutes": 2, "helix": "up", "angle": 90, "tipDia": 0, "cornerR": 0 });
        let r = run(&json!({ "view": "side", "g": g, "w": 250, "h": 300, "dims": true, "id": "tg1", "shank": "Shank", "accent": "#ff0000" }));
        let svg = r["drawn"].as_str().unwrap();
        assert!(svg.contains(">Ø 6<") && svg.contains(">Shank Ø 8<") && svg.contains("url(#tg1a)") && svg.ends_with("</svg>"), "{svg}");
        assert_eq!(r["pic"]["ring"], json!([1.0, 0.0, 0.0]));
        assert_eq!(r["pic"]["frame"], json!([-4.0, 4.0, 0.0, 50.0]));
        let e = run(&json!({ "view": "end", "g": g, "size": 84 }));
        assert_eq!(e["drawn"].as_str().unwrap().matches("<line").count(), 2);
        // leeres Feld beim Tippen: Platzhalter statt Absturz
        let mut bad = g.clone();
        bad["diameter"] = Value::Null;
        assert!(run(&json!({ "view": "side", "g": bad, "w": 22, "h": 44, "id": "x" }))["pic"].is_null());
    }
}
