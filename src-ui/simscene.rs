//! SZENE DER SIMULATION IN RUST – vorher drawScene/drawCylinder/drawMeasure in src/sim/simView.ts.
//!
//! Unten (unter den Bahnen bzw. dem Material): Hintergrund, Rohteil der Drehachse als Drahtgitter, Bett mit Raster,
//! Sperrzonen und Achsen. Oben: Bahnen mit dem Canvas (nur wenn die Grafikkarte sie nicht zeichnet), die halb gefahrene
//! Bewegung, die hervorgehobene Zeile, das Werkzeug und das Messen.
//! Gemalt wird mit denselben Canvas-Befehlen wie früher – gegen die Aufnahme (overlayRec.ts, Rust malt sie dann über
//! die Grafikkarte) oder, wenn das nicht geht, direkt auf die Fläche des Fensters. Winkel über Math.cos/sin des
//! Fensters, damit jede Zahl genau wie früher herauskommt. Nur Anzeige.
use crate::edcmd::jnum;
use crate::gglue::*;
use js_sys::{Array, Float64Array, Math, Reflect};
use wasm_bindgen::prelude::*;

const DEPTH_COLORS: [&str; 8] = [
    "#7ff3ff", "#4fd8ff", "#36b3ff", "#3b8cff", "#5a68ff", "#7a4dff", "#9b3dff", "#c03ce0",
];
const RAPID_COLOR: &str = "#ff9a3c";
const TRAVEL_COLOR: &str = "#9aa0b4";
const HILITE_COLOR: &str = "#ffd23c";
const MOVE_RAPID: f64 = 0.0;
const MOVE_CUT: f64 = 1.0;
const MOVE_TRAVEL: f64 = 2.0;
const TAU: f64 = std::f64::consts::PI * 2.0;

fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED))
}
fn at(a: &JsValue, i: u32) -> JsValue {
    Reflect::get_u32(a, i).unwrap_or(JsValue::UNDEFINED)
}
fn truthy(o: &JsValue, k: &str) -> bool {
    Reflect::get(o, &k.into())
        .map(|v| v.is_truthy())
        .unwrap_or(false)
}
fn obj(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
/// Math.max/Math.min des Fensters (NaN bleibt NaN)
fn jmax(a: f64, b: f64) -> f64 {
    Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    Math::min(a, b)
}

/// Welt (mm) -> Canvas-Pixel, wie projection() in simView.ts
struct Proj {
    ox: f64,
    oy: f64,
    s: f64,
    cyaw: f64,
    syaw: f64,
    cp: f64,
    sp: f64,
    cx: f64,
    cy: f64,
    cz: f64,
}
impl Proj {
    fn of(f: &JsValue) -> Proj {
        let (yaw, pitch) = (num(f, "yaw"), num(f, "pitch"));
        Proj {
            ox: num(f, "ox"),
            oy: num(f, "oy"),
            s: num(f, "scale"),
            cyaw: Math::cos(yaw),
            syaw: Math::sin(yaw),
            cp: Math::cos(pitch),
            sp: Math::sin(pitch),
            cx: num(f, "cx"),
            cy: num(f, "cy"),
            cz: num(f, "cz"),
        }
    }
    fn px(&self, x: f64, y: f64) -> f64 {
        self.ox + ((x - self.cx) * self.cyaw - (y - self.cy) * self.syaw) * self.s
    }
    fn py(&self, x: f64, y: f64, z: f64) -> f64 {
        self.oy
            - (((x - self.cx) * self.syaw + (y - self.cy) * self.cyaw) * self.cp
                + (z - self.cz) * self.sp)
                * self.s
    }
}

struct C<'a>(&'a JsValue);
impl C<'_> {
    fn call(&self, k: &str, a: &[f64]) -> R<()> {
        let args: Vec<JsValue> = a.iter().map(|v| JsValue::from_f64(*v)).collect();
        mc(self.0, k, &args).map(|_| ())
    }
    fn begin(&self) -> R<()> {
        mc(self.0, "beginPath", &[]).map(|_| ())
    }
    fn mv(&self, x: f64, y: f64) -> R<()> {
        self.call("moveTo", &[x, y])
    }
    fn ln(&self, x: f64, y: f64) -> R<()> {
        self.call("lineTo", &[x, y])
    }
    fn stroke(&self) -> R<()> {
        mc(self.0, "stroke", &[]).map(|_| ())
    }
    fn fill(&self) -> R<()> {
        mc(self.0, "fill", &[]).map(|_| ())
    }
    fn set(&self, k: &str, v: impl Into<JsValue>) {
        set(self.0, k, v);
    }
    fn dash(&self, d: &[f64]) -> R<()> {
        let a: Array = d.iter().map(|v| JsValue::from_f64(*v)).collect();
        mc(self.0, "setLineDash", &[a.into()]).map(|_| ())
    }
}

/// Rasterweite wie gridStep() in simView.ts
fn grid_step(px_per_mm: f64) -> f64 {
    for st in [1.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0] {
        if st * px_per_mm >= 18.0 {
            return st;
        }
    }
    1000.0
}

/// Querschnitt [quer, Höhe] je Punkt (sectionAt aus rotaryStock.ts über das Fenster)
fn section(host: &JsValue, stock: &JsValue, x: f64) -> R<Vec<(f64, f64)>> {
    let a = fcall(
        &pget(host, "sectionAt")?,
        &JsValue::UNDEFINED,
        &[stock.clone(), x.into()],
        "sectionAt",
    )?;
    let a = Array::from(&a);
    Ok(a.iter()
        .map(|q| (jnum(&at(&q, 0)), jnum(&at(&q, 1))))
        .collect())
}

/// Rohteil der Drehachse: Ringe an den Enden und alle 20 mm, Längslinien alle 30°, Achse gestrichelt
#[allow(clippy::too_many_arguments)]
fn draw_cylinder(
    c: &C,
    pr: &Proj,
    host: &JsValue,
    r: f64,
    stock: &JsValue,
    xa: f64,
    xb: f64,
    along_y: bool,
) -> R<()> {
    // Achse entlang Y: gleiche Zeichnung mit getauschten Rollen (a = entlang, q = quer)
    let px = |a: f64, q: f64| if along_y { pr.px(q, a) } else { pr.px(a, q) };
    let py = |a: f64, q: f64, z: f64| {
        if along_y {
            pr.py(q, a, z)
        } else {
            pr.py(a, q, z)
        }
    };
    let pad = jmax(2.0, 0.03 * (xb - xa));
    let (x0, x1) = (xa - pad, xb + pad);
    let pt = |x: f64, q: (f64, f64)| {
        let z = q.1 - r;
        (px(x, q.0), py(x, q.0, z))
    };
    mc(c.0, "save", &[])?;
    c.set("lineWidth", 1.0);
    c.set("strokeStyle", "rgba(210, 180, 140, 0.22)");
    c.begin()?;
    let mut rings = vec![x0, x1];
    let mut x = (x0 / 20.0).ceil() * 20.0;
    while x < x1 {
        if x > x0 + 1.0 && x < x1 - 1.0 {
            rings.push(x);
        }
        x += 20.0;
    }
    for x in rings {
        let sec = section(host, stock, x)?;
        for (k, q) in sec.iter().enumerate() {
            let (u, v) = pt(x, *q);
            if k == 0 {
                c.mv(u, v)?;
            } else {
                c.ln(u, v)?;
            }
        }
        if let Some(q) = sec.first() {
            let (u, v) = pt(x, *q);
            c.ln(u, v)?;
        }
    }
    // Längslinien: an jeder Ecke, beim runden Teil/Kegel alle 30°
    let shape = obj(stock, "shape").as_string().unwrap_or_default();
    let every = if shape == "rect" || shape == "poly" {
        1
    } else {
        6
    };
    let (s0, s1) = (section(host, stock, x0)?, section(host, stock, x1)?);
    let mut k = 0;
    while k < s0.len() {
        let (u0, v0) = pt(x0, s0[k]);
        let (u1, v1) = s1
            .get(k)
            .map(|q| pt(x1, *q))
            .unwrap_or((f64::NAN, f64::NAN));
        c.mv(u0, v0)?;
        c.ln(u1, v1)?;
        k += every;
    }
    c.stroke()?;
    c.set("strokeStyle", "rgba(255, 255, 255, 0.35)");
    c.dash(&[6.0, 5.0])?;
    c.begin()?;
    c.mv(px(x0 - pad, 0.0), py(x0 - pad, 0.0, -r))?;
    c.ln(px(x1 + pad, 0.0), py(x1 + pad, 0.0, -r))?;
    c.stroke()?;
    mc(c.0, "restore", &[])?;
    Ok(())
}

/// Unten: Hintergrund, Drehachsen-Rohteil, Bett mit Raster, Sperrzonen, Achsen.
/// f: { W, H, ox, oy, yaw, pitch, scale, cx, cy, cz, bedW, bedH, zones, cylHidden }; prog darf null sein.
/// host: { sectionAt }
#[wasm_bindgen]
pub fn sim_scene_bg(ctx: JsValue, f: JsValue, prog: JsValue, host: JsValue) -> Result<(), JsValue> {
    let c = C(&ctx);
    let (w, h) = (num(&f, "W"), num(&f, "H"));
    c.set("fillStyle", "#0e0e12");
    c.call("fillRect", &[0.0, 0.0, w, h])?;
    let pr = Proj::of(&f);
    let (bed_w, bed_h) = (num(&f, "bedW"), num(&f, "bedH"));
    let has_prog = prog.is_truthy();
    let rp = if has_prog {
        obj(&prog, "rotary")
    } else {
        JsValue::UNDEFINED
    };
    let rot = rp.is_truthy();
    // ---- Drehachse: rundes Rohteil als Drahtgitter statt Bett (beim Material zeigt die Grafikkarte das Teil) ----
    if rot && !truthy(&f, "cylHidden") {
        let b = obj(&prog, "bounds");
        let stock = obj(&rp, "stock");
        let ay = obj(&rp, "along").as_string().as_deref() == Some("y");
        // Kegel: ganz zeichnen, nicht nur um die Bahnen
        let ext = if obj(&stock, "shape").as_string().as_deref() == Some("cone") {
            num(&stock, "coneLen")
        } else {
            0.0
        };
        let ext_on = ext != 0.0 && !ext.is_nan();
        let lo = jmin(
            num(&b, if ay { "minY" } else { "minX" }),
            if ext_on { 0.0 } else { f64::INFINITY },
        );
        let hi = jmax(num(&b, if ay { "maxY" } else { "maxX" }), ext);
        draw_cylinder(&c, &pr, &host, num(&rp, "R"), &stock, lo, hi, ay)?;
    }
    // ---- Bett mit Raster ----
    c.set("lineWidth", 1.0);
    let step = grid_step(pr.s);
    if !rot {
        c.set("strokeStyle", "rgba(255,255,255,0.05)");
        c.begin()?;
        let mut x = 0.0;
        while x <= bed_w + 1e-6 {
            c.mv(pr.px(x, 0.0), pr.py(x, 0.0, 0.0))?;
            c.ln(pr.px(x, bed_h), pr.py(x, bed_h, 0.0))?;
            x += step;
        }
        let mut y = 0.0;
        while y <= bed_h + 1e-6 {
            c.mv(pr.px(0.0, y), pr.py(0.0, y, 0.0))?;
            c.ln(pr.px(bed_w, y), pr.py(bed_w, y, 0.0))?;
            y += step;
        }
        c.stroke()?;
        c.set("strokeStyle", "rgba(255, 77, 77, 0.7)");
        c.begin()?;
        c.mv(pr.px(0.0, 0.0), pr.py(0.0, 0.0, 0.0))?;
        c.ln(pr.px(bed_w, 0.0), pr.py(bed_w, 0.0, 0.0))?;
        c.ln(pr.px(bed_w, bed_h), pr.py(bed_w, bed_h, 0.0))?;
        c.ln(pr.px(0.0, bed_h), pr.py(0.0, bed_h, 0.0))?;
        mc(&ctx, "closePath", &[])?;
        c.stroke()?;
    }
    // ---- Sperrzonen: Umriss auf Z0 und auf Pratzenhöhe ----
    let zones = Array::from(&obj(&f, "zones"));
    if !rot && zones.length() > 0 {
        mc(&ctx, "save", &[])?;
        c.set("strokeStyle", "rgba(255, 77, 77, 0.9)");
        c.set("fillStyle", "rgba(255, 77, 77, 0.12)");
        for zn in zones.iter() {
            let pts = Array::from(&obj(&zn, "pts"));
            let zh = num(&zn, "height");
            for (lvl, dash) in [(zh, &[][..]), (0.0, &[4.0, 3.0][..])] {
                c.dash(dash)?;
                c.begin()?;
                for (i, p) in pts.iter().enumerate() {
                    let (x, y) = (num(&p, "x"), num(&p, "y"));
                    let (sx, sy) = (pr.px(x, y), pr.py(x, y, lvl));
                    if i > 0 {
                        c.ln(sx, sy)?;
                    } else {
                        c.mv(sx, sy)?;
                    }
                }
                mc(&ctx, "closePath", &[])?;
                if dash.is_empty() {
                    c.fill()?;
                }
                c.stroke()?;
            }
        }
        mc(&ctx, "restore", &[])?;
    }
    // Achsen am Nullpunkt
    let ax_len = jmax(10.0, step * 2.0);
    c.set("lineWidth", 2.0);
    for (col, ax, ay, az) in [
        ("#ff5757", ax_len, 0.0, 0.0),
        ("#34d17b", 0.0, ax_len, 0.0),
        ("#37a6ff", 0.0, 0.0, ax_len),
    ] {
        c.set("strokeStyle", col);
        c.begin()?;
        c.mv(pr.px(0.0, 0.0), pr.py(0.0, 0.0, 0.0))?;
        c.ln(pr.px(ax, ay), pr.py(ax, ay, az))?;
        c.stroke()?;
    }
    Ok(())
}

/// Bewegungen des Programms (alle Felder als Zahlen)
struct Moves {
    x0: Vec<f64>,
    y0: Vec<f64>,
    z0: Vec<f64>,
    x1: Vec<f64>,
    y1: Vec<f64>,
    z1: Vec<f64>,
    ty: Vec<f64>,
}
fn f64s(p: &JsValue, k: &str) -> Vec<f64> {
    Float64Array::new(&obj(p, k)).to_vec()
}

/// Oben: Bahnen mit dem Canvas (nur ohne Grafikkarten-Bild und ohne Material), halb gefahrene Bewegung, hervorgehobene
/// Zeile, Werkzeug. Nur mit Programm (n > 0).
/// f: { …wie unten…, curIdx, live, showRapids, hiLine, tool: {x,y,z}, cyl (Material der Drehachse) }
#[wasm_bindgen]
pub fn sim_scene_top(
    ctx: JsValue,
    f: JsValue,
    p: JsValue,
    gpu_img: bool,
    mat: bool,
) -> Result<(), JsValue> {
    let c = C(&ctx);
    let pr = Proj::of(&f);
    let n = num(&p, "n");
    let nu = if n > 0.0 { n as usize } else { 0 };
    let cur_idx = num(&f, "curIdx");
    let live = truthy(&f, "live");
    let show_rapids = truthy(&f, "showRapids");
    let pitch = num(&f, "pitch");
    // ---- Bahnen, sortiert nach Stil ----
    if !gpu_img && !mat {
        let rp = obj(&p, "rotary");
        let depth = if rp.is_truthy() {
            Some(f64s(&rp, "depth"))
        } else {
            None
        };
        let m = Moves {
            x0: f64s(&p, "x0"),
            y0: f64s(&p, "y0"),
            z0: f64s(&p, "z0"),
            x1: f64s(&p, "x1"),
            y1: f64s(&p, "y1"),
            z1: f64s(&p, "z1"),
            ty: f64s(&p, "type"),
        };
        let (z_lo, z_hi) = (num(&p, "cutMinZ"), num(&p, "cutMaxZ"));
        // Drehachse: Tiefe = Abstand zur Achse − R (nicht die Höhe im Bild)
        let depth_of = |i: usize| match &depth {
            Some(d) => d.get(i).copied().unwrap_or(f64::NAN),
            None => jmin(m.z0[i], m.z1[i]),
        };
        let bucket_of = |z: f64| -> f64 {
            if z_hi - z_lo < 1e-6 {
                return 2.0;
            }
            let t = (z_hi - z) / (z_hi - z_lo);
            jmax(
                0.0,
                jmin(
                    DEPTH_COLORS.len() as f64 - 1.0,
                    Math::floor(t * DEPTH_COLORS.len() as f64),
                ),
            )
        };
        let cur = if cur_idx < 0.0 {
            if live {
                -1.0
            } else {
                n
            }
        } else {
            cur_idx
        };
        let seg = |i: usize| -> R<()> {
            c.mv(pr.px(m.x0[i], m.y0[i]), pr.py(m.x0[i], m.y0[i], m.z0[i]))?;
            c.ln(pr.px(m.x1[i], m.y1[i]), pr.py(m.x1[i], m.y1[i], m.z1[i]))
        };
        for done in [false, true] {
            let from = if done { 0.0 } else { jmax(0.0, cur) };
            let to = if done { jmin(n, cur) } else { n };
            if to <= from {
                continue;
            }
            let (from, to) = (from as usize, (to as usize).min(nu));
            let alpha = if done {
                1.0
            } else if cur_idx < 0.0 {
                0.9
            } else {
                0.28
            };
            // Eilgänge / Leerfahrten
            if show_rapids {
                c.dash(&[4.0, 4.0])?;
                c.set("lineWidth", 1.0);
                for kind in [MOVE_RAPID, MOVE_TRAVEL] {
                    c.set(
                        "strokeStyle",
                        if kind == MOVE_RAPID {
                            RAPID_COLOR
                        } else {
                            TRAVEL_COLOR
                        },
                    );
                    c.set("globalAlpha", alpha * 0.7);
                    c.begin()?;
                    for i in from..to {
                        if m.ty[i] == kind {
                            seg(i)?;
                        }
                    }
                    c.stroke()?;
                }
                c.dash(&[])?;
            }
            // Schnitte nach Tiefe
            c.set("lineWidth", if done { 1.8 } else { 1.4 });
            c.set("globalAlpha", alpha);
            for (b, col) in DEPTH_COLORS.iter().enumerate() {
                c.set("strokeStyle", *col);
                c.begin()?;
                let mut any = false;
                for i in from..to {
                    if m.ty[i] != MOVE_CUT || bucket_of(depth_of(i)) != b as f64 {
                        continue;
                    }
                    seg(i)?;
                    any = true;
                }
                if any {
                    c.stroke()?;
                }
            }
            c.set("globalAlpha", 1.0);
        }
    }
    let tool = obj(&f, "tool");
    let (tx, ty, tz) = (num(&tool, "x"), num(&tool, "y"), num(&tool, "z"));
    let arr = |k: &str| obj(&p, k);
    let g = |a: &JsValue, i: f64| jnum(&at(a, i as u32));
    let (ax0, ay0, az0, ax1, ay1, az1, aty, aline) = (
        arr("x0"),
        arr("y0"),
        arr("z0"),
        arr("x1"),
        arr("y1"),
        arr("z1"),
        arr("type"),
        arr("line"),
    );
    // Aktuelle (halb gefahrene) Bewegung
    if !mat && cur_idx >= 0.0 && cur_idx < n {
        let i = cur_idx;
        c.set(
            "strokeStyle",
            if g(&aty, i) == MOVE_CUT {
                "#ffffff"
            } else {
                RAPID_COLOR
            },
        );
        c.set("lineWidth", 2.0);
        c.begin()?;
        c.mv(
            pr.px(g(&ax0, i), g(&ay0, i)),
            pr.py(g(&ax0, i), g(&ay0, i), g(&az0, i)),
        )?;
        c.ln(pr.px(tx, ty), pr.py(tx, ty, tz))?;
        c.stroke()?;
    }
    // Hervorgehobene Zeile (angeklickt in der Bahn oder in der G-Code-Liste)
    // (nicht beim drehenden Teil der Drehachse – die Bahn liegt dort nicht still)
    let hi_line = num(&f, "hiLine");
    if hi_line >= 0.0 && !(mat && truthy(&f, "cyl")) {
        let (mut lo, mut hi) = (0u32, nu as u32);
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if g(&aline, mid as f64) < hi_line {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let lo = lo as f64;
        if lo < n && g(&aline, lo) == hi_line {
            c.set("strokeStyle", HILITE_COLOR);
            c.set("lineWidth", 4.0);
            c.set("lineCap", "round");
            c.begin()?;
            let mut i = lo;
            while i < n && g(&aline, i) == hi_line {
                c.mv(
                    pr.px(g(&ax0, i), g(&ay0, i)),
                    pr.py(g(&ax0, i), g(&ay0, i), g(&az0, i)),
                )?;
                c.ln(
                    pr.px(g(&ax1, i), g(&ay1, i)),
                    pr.py(g(&ax1, i), g(&ay1, i), g(&az1, i)),
                )?;
                i += 1.0;
            }
            c.stroke()?;
            c.set("lineCap", "butt");
            // Startpunkt markieren (bei sehr kurzen Stücken sonst kaum zu sehen)
            c.set("fillStyle", HILITE_COLOR);
            c.begin()?;
            let (x, y, z) = (g(&ax0, lo), g(&ay0, lo), g(&az0, lo));
            c.call("arc", &[pr.px(x, y), pr.py(x, y, z), 3.5, 0.0, TAU])?;
            c.fill()?;
        }
    }
    // ---- Werkzeug ---- (beim Material zeichnet es die Grafikkarte)
    if !mat && cur_idx >= 0.0 {
        let len = jmax(8.0, 25.0 / jmax(0.2, pr.s));
        let (sx, sy, hx, hy) = (
            pr.px(tx, ty),
            pr.py(tx, ty, tz),
            pr.px(tx, ty),
            pr.py(tx, ty, tz + len),
        );
        c.set("strokeStyle", "rgba(255,255,255,0.85)");
        c.set("lineWidth", 3.0);
        c.begin()?;
        c.mv(sx, sy)?;
        c.ln(hx, hy)?;
        c.stroke()?;
        c.set("fillStyle", if live { "#34d17b" } else { "#ff4d4d" });
        c.begin()?;
        c.call("arc", &[sx, sy, 5.0, 0.0, TAU])?;
        c.fill()?;
        c.set("strokeStyle", "#0e0e12");
        c.set("lineWidth", 1.5);
        c.stroke()?;
        // Schatten auf dem Bett (Hilfe für die Tiefe)
        if pitch > 0.05 {
            c.set("strokeStyle", "rgba(255,255,255,0.25)");
            c.dash(&[2.0, 3.0])?;
            c.set("lineWidth", 1.0);
            c.begin()?;
            c.mv(sx, sy)?;
            c.ln(pr.px(tx, ty), pr.py(tx, ty, 0.0))?;
            c.stroke()?;
            c.dash(&[])?;
        }
    }
    Ok(())
}

/// Messen: Linie zwischen den Punkten mit Länge, Punkte als Kreise. f: { …, measuring, measurePts: [{x,y,z}] }
#[wasm_bindgen]
pub fn sim_scene_measure(ctx: JsValue, f: JsValue) -> Result<(), JsValue> {
    let pts = Array::from(&obj(&f, "measurePts"));
    if !truthy(&f, "measuring") || pts.length() == 0 {
        return Ok(());
    }
    let c = C(&ctx);
    let pr = Proj::of(&f);
    let s = |q: &JsValue| {
        let (x, y, z) = (num(q, "x"), num(q, "y"), num(q, "z"));
        (pr.px(x, y), pr.py(x, y, z))
    };
    mc(&ctx, "save", &[])?;
    c.dash(&[])?;
    c.set("lineWidth", 2.0);
    c.set("strokeStyle", HILITE_COLOR);
    c.set("fillStyle", HILITE_COLOR);
    let (a, b) = (pts.get(0), pts.get(1));
    if b.is_truthy() {
        let ((x0, y0), (x1, y1)) = (s(&a), s(&b));
        let (dx, dy, dz) = (
            num(&b, "x") - num(&a, "x"),
            num(&b, "y") - num(&a, "y"),
            num(&b, "z") - num(&a, "z"),
        );
        let d3 = Math::hypot(Math::hypot(dx, dy), dz);
        let label = format!(
            "{} mm",
            js_sys::Number::from(d3)
                .to_fixed(2)
                .map(String::from)
                .unwrap_or_default()
        );
        c.begin()?;
        c.mv(x0, y0)?;
        c.ln(x1, y1)?;
        c.stroke()?;
        c.set("font", "600 13px system-ui, sans-serif");
        c.set("textAlign", "center");
        let w = jnum(&pget(
            &mc(&ctx, "measureText", &[label.as_str().into()])?,
            "width",
        )?) + 12.0;
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        c.set("fillStyle", "rgba(14,14,18,0.85)");
        c.call("fillRect", &[mx - w / 2.0, my - 20.0, w, 20.0])?;
        c.set("fillStyle", HILITE_COLOR);
        mc(
            &ctx,
            "fillText",
            &[label.as_str().into(), mx.into(), (my - 6.0).into()],
        )?;
    }
    for q in pts.iter() {
        let (x, y) = s(&q);
        c.begin()?;
        c.call("arc", &[x, y, 4.0, 0.0, 7.0])?;
        c.fill()?;
    }
    mc(&ctx, "restore", &[])?;
    Ok(())
}
