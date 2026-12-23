//! UMRISS EINES FRÄSERS FÜR DEN WERKZEUG-DIALOG – wie coneHeight / taperHeight / cutterProfile / fullProfile in
//! src/toolGraphics.ts: rechte Hälfte von der Spitze (y = 0) bis oben an die Schneiden (je Art: flach, Kugel, Eckenradius,
//! V/Fase/Senker, konisch, Bohrer, Gewindefräser mit Zähnen oder Einzahn), dann Übergang und Schaft bis zur Gesamtlänge.
//! Daraus zeichnet das Fenster die Seitenansicht (SVG) und Rust das Bild wie ein Foto (toolmesh.rs). Nur Rechnen.
//! Zahlen wie im Fenster: Math.max/min lassen NaN durch (gcodesim::mx/mn), „|| Ersatz“ greift bei 0 und NaN.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{cos, sin, tan};
use crate::roundbit::{self, RoundBit};
use crate::tslot;
use serde_json::{json, Value};
use std::f64::consts::PI;

type P = [f64; 2];

/// die Maße, die man zum Zeichnen braucht (ToolGeom im Fenster); fehlende Zahlen = NaN wie undefined
pub struct Geom {
    pub kind: String,
    pub diameter: f64,
    pub shank_dia: f64,
    pub flute_len: f64,
    pub length: f64,
    pub angle: f64,
    pub tip_dia: f64,
    pub corner_r: f64,
    /// Abrundfräser: Höhe der Rundung (NaN oder 0 = aus dem Radius)
    pub round_h: f64,
    pub pitch: f64,
    pub thread_single: bool,
    pub neck_dia: f64,
    /// T-Nut-Fräser: Höhe des Kopfs
    pub head_h: f64,
}

impl Geom {
    pub fn from_json(g: &Value) -> Geom {
        let f = |k: &str| g.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
        let kind = g.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        // Abrundfräser: die flache Spitze ergibt sich, wenn sie nicht (oder zu klein) eingetragen ist
        let tip_dia = if kind == roundbit::KIND { 2.0 * RoundBit::new(f("diameter"), f("tipDia"), f("cornerR"), f("roundH")).tip } else { f("tipDia") };
        Geom {
            kind,
            diameter: f("diameter"),
            shank_dia: f("shankDia"),
            flute_len: f("fluteLen"),
            length: f("length"),
            angle: f("angle"),
            tip_dia,
            corner_r: f("cornerR"),
            round_h: f("roundH"),
            pitch: f("pitch"),
            thread_single: g
                .get("threadSingle")
                .is_some_and(|v| v.as_bool().unwrap_or(false) || v.as_f64().is_some_and(|x| x != 0.0)),
            neck_dia: f("neckDia"),
            head_h: f("headH"),
        }
    }
    fn conical(&self) -> bool {
        matches!(self.kind.as_str(), "vbit" | "chamfer" | "countersink")
    }
    /// Abrundfräser: Höhe der Schneide über der Spitze im Abstand d
    pub fn edge_height(&self, d: f64) -> f64 {
        self.round_bit().height(d)
    }
    fn round_bit(&self) -> RoundBit {
        RoundBit::new(self.diameter, self.tip_dia, self.corner_r, self.round_h)
    }
}

/// `v || d` in JavaScript: 0 und NaN nehmen den Ersatz
fn or(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

/// konischer Fräser: Höhe der Schneide über der Spitze im Abstand r (erst Kugelspitze, dann Kegel)
pub fn taper_height(g: &Geom, r: f64) -> f64 {
    let big_r = g.diameter / 2.0;
    let tip = mn(big_r, mx(0.0, g.tip_dia / 2.0));
    let half = mx(0.25, mn(85.0, g.angle / 2.0)) * PI / 180.0;
    let rt = tip * cos(half);
    if r <= rt {
        tip - mx(0.0, tip * tip - r * r).sqrt()
    } else {
        tip - tip * sin(half) + (r - rt) / tan(half)
    }
}

/// Höhe des kegeligen Teils bei V/Fase/Senker/Bohrer/konisch, der Rundung beim Abrundfräser (mm)
pub fn cone_height(g: &Geom) -> f64 {
    let r = g.diameter / 2.0;
    let half = mx(1.0, mn(179.0, g.angle)) / 2.0 * PI / 180.0;
    if g.conical() {
        return mx(0.0, r - g.tip_dia / 2.0) / tan(half);
    }
    match g.kind.as_str() {
        "drill" | "spotdrill" => r / tan(half),
        "taper" => taper_height(g, r),
        roundbit::KIND => g.round_bit().h,
        _ => 0.0,
    }
}

/// rechte Hälfte der Schneiden-Kontur, von der Spitze bis oben an die Schneiden
pub fn cutter_profile(g: &Geom) -> (Vec<P>, f64) {
    let r = g.diameter / 2.0;
    let mut pts: Vec<P> = vec![];
    let mut top = mx(g.flute_len, 0.1);
    match g.kind.as_str() {
        "ball" => {
            for i in 0..=12 {
                let a = i as f64 / 12.0 * PI / 2.0;
                pts.push([r * sin(a), r - r * cos(a)]);
            }
            top = mx(top, r);
            pts.push([r, top]);
        }
        "bullnose" => {
            let c = mn(mx(g.corner_r, 0.0), r);
            pts.push([0.0, 0.0]);
            pts.push([r - c, 0.0]);
            for i in 1..=8 {
                let a = i as f64 / 8.0 * PI / 2.0;
                pts.push([r - c + c * sin(a), c - c * cos(a)]);
            }
            top = mx(top, c);
            pts.push([r, top]);
        }
        "vbit" | "chamfer" | "countersink" => {
            let h = cone_height(g);
            pts.extend([[0.0, 0.0], [g.tip_dia / 2.0, 0.0], [r, h]]);
            top = mx(top, h);
            if top > h + 1e-6 {
                pts.push([r, top]);
            }
        }
        roundbit::KIND => {
            let b = g.round_bit();
            pts.push([0.0, 0.0]);
            if b.tip > 1e-6 {
                pts.push([b.tip, 0.0]);
            }
            pts.extend(b.arc(12));
            // niedriger als der Bogen mit diesem Radius breit wäre: außen ein waagrechter Rand
            if r > b.tip + b.w() + 1e-6 {
                pts.push([r, b.h]);
            }
            top = mx(top, b.h);
            if top > b.h + 1e-6 {
                pts.push([r, top]);
            }
        }
        "taper" => {
            let h = cone_height(g);
            let tip = mn(r, mx(0.0, g.tip_dia / 2.0));
            let rt = tip * cos(mx(0.25, mn(85.0, g.angle / 2.0)) * PI / 180.0);
            if rt > 1e-6 {
                for i in 0..=8 {
                    let x = rt * sin(i as f64 / 8.0 * PI / 2.0);
                    pts.push([x, taper_height(g, x)]);
                }
            } else {
                pts.push([0.0, 0.0]);
            }
            pts.push([r, h]);
            top = mx(top, h);
            if top > h + 1e-6 {
                pts.push([r, top]);
            }
        }
        "drill" | "spotdrill" => {
            let h = cone_height(g);
            pts.extend([[0.0, 0.0], [r, h]]);
            top = mx(top, h);
            pts.push([r, top]);
        }
        tslot::KIND => {
            // breiter Kopf, darüber der dünne Hals bis zum Schaft (siehe full_profile)
            let h = mx(0.1, or(g.head_h, r));
            pts.extend([[0.0, 0.0], [r, 0.0], [r, h]]);
            top = h;
        }
        "threadmill" if g.thread_single => {
            // Einzahn: ein 60°-Zahn unten, darüber der dünnere Hals bis zur Schulterlänge (siehe full_profile)
            let rn = mn(r * 0.95, mx(r * 0.3, or(g.neck_dia, r * 1.4) / 2.0));
            let h = (r - rn) * tan(mx(10.0, mn(170.0, or(g.angle, 60.0))) / 2.0 * PI / 180.0) * 2.0;
            pts.extend([[0.0, 0.0], [rn, 0.0], [r, h / 2.0], [rn, h]]);
            top = h;
        }
        "threadmill" => {
            // Zähne wie ein Gewinde: Flankenwinkel = angle (meist 60°), Zahnhöhe aus der Steigung
            let p = mx(0.2, or(g.pitch, 1.0));
            let half = mx(10.0, mn(170.0, or(g.angle, 60.0))) / 2.0 * PI / 180.0;
            let ri = mx(r * 0.35, r - (p / 2.0) / tan(half));
            let teeth = mx(1.0, (mx(g.flute_len, p) / p).floor());
            pts.extend([[0.0, 0.0], [ri, 0.0]]);
            let mut k = 0.0;
            while k < teeth && k < 60.0 {
                pts.push([r, k * p + p / 2.0]);
                pts.push([ri, (k + 1.0) * p]);
                k += 1.0;
            }
            top = mx(top, teeth * p);
            if top > teeth * p + 1e-6 {
                pts.push([ri, top]);
            }
        }
        _ => pts.extend([[0.0, 0.0], [r, 0.0], [r, top]]),
    }
    (pts, top)
}

/// komplette rechte Hälfte (Schneiden + Übergang + Schaft): cut, all, top, total
pub fn full_profile(g: &Geom) -> (Vec<P>, Vec<P>, f64, f64) {
    let (pts, top) = cutter_profile(g);
    let r = g.diameter / 2.0;
    let rs = mx(0.1, g.shank_dia / 2.0);
    let single = g.kind == "threadmill" && g.thread_single;
    let neck = if (r - rs).abs() < 1e-6 {
        0.0
    } else if (g.conical() || g.kind == roundbit::KIND) && r > rs {
        0.6
    } else {
        mn((r - rs).abs() * 0.8, 4.0)
    };
    // T-Nut: vom Hals zum Schaft
    let slot_neck = (g.kind == tslot::KIND).then(|| mn(r, or(g.neck_dia, r) / 2.0));
    let neck = slot_neck.map_or(neck, |n| mn((n - rs).abs() * 0.8, 4.0));
    let total = mx(g.length, mx(top, if single || slot_neck.is_some() { g.flute_len } else { 0.0 }) + neck + mx(4.0, rs * 2.0));
    let mut all = pts.clone();
    // Einzahn-Gewindefräser: Hals mit kleinerem Ø bis zur Schulterlänge
    let mut top2 = top;
    if single && g.flute_len > top {
        all.push([all[all.len() - 1][0], g.flute_len]);
        top2 = g.flute_len;
    }
    if let Some(n) = slot_neck {
        all.push([n, top]);
        top2 = mx(top, g.flute_len);
        if top2 > top {
            all.push([n, top2]);
        }
    }
    let last_x = all[all.len() - 1][0];
    if (last_x - rs).abs() > 1e-6 {
        all.push([rs, top2 + neck]);
    }
    all.push([rs, total]);
    (pts, all, top, total)
}

/// Antwort für das Fenster: { cut, all, top, total, cone }
pub fn run(g: &Value) -> Value {
    let geom = Geom::from_json(g);
    let (cut, all, top, total) = full_profile(&geom);
    json!({ "cut": cut, "all": all, "top": top, "total": total, "cone": cone_height(&geom) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geom(kind: &str) -> Geom {
        Geom {
            kind: kind.into(),
            diameter: 6.0,
            shank_dia: 6.0,
            flute_len: 15.0,
            length: 50.0,
            angle: 90.0,
            tip_dia: 0.2,
            corner_r: 1.0,
            round_h: f64::NAN,
            pitch: f64::NAN,
            thread_single: false,
            neck_dia: f64::NAN,
            head_h: f64::NAN,
        }
    }

    #[test]
    fn endmill_is_a_plain_rectangle_up_to_the_shank_end() {
        let (cut, all, top, total) = full_profile(&geom("endmill"));
        assert_eq!(cut, vec![[0.0, 0.0], [3.0, 0.0], [3.0, 15.0]]);
        assert_eq!(all, vec![[0.0, 0.0], [3.0, 0.0], [3.0, 15.0], [3.0, 50.0]]);
        assert_eq!((top, total), (15.0, 50.0));
    }

    #[test]
    fn cone_heights_follow_the_angle() {
        // 90° V-Bit: Höhe = (R − Spitze/2) / tan 45°
        assert!((cone_height(&geom("vbit")) - 2.9).abs() < 1e-12);
        // 118° Bohrer
        let d = Geom {
            angle: 118.0,
            ..geom("drill")
        };
        assert!((cone_height(&d) - 3.0 / (59.0f64).to_radians().tan()).abs() < 1e-12);
        assert_eq!(cone_height(&geom("ball")), 0.0);
        // konisch: stetiger Übergang Kugel → Kegel
        let t = Geom {
            angle: 10.0,
            tip_dia: 1.0,
            ..geom("taper")
        };
        let rt = 0.5 * (5.0f64).to_radians().cos();
        assert!((taper_height(&t, rt - 1e-9) - taper_height(&t, rt + 1e-9)).abs() < 1e-6);
    }

    #[test]
    fn a_tslot_bit_is_a_head_on_a_thin_neck() {
        // Kopf Ø 10 × 4, Hals Ø 5 bis 12 mm, dann in 0,4 mm auf den Schaft Ø 6
        let g = Geom { diameter: 10.0, neck_dia: 5.0, head_h: 4.0, flute_len: 12.0, ..geom("tslot") };
        let (cut, all, top, total) = full_profile(&g);
        assert_eq!(cut, vec![[0.0, 0.0], [5.0, 0.0], [5.0, 4.0]]);
        assert_eq!(all, vec![[0.0, 0.0], [5.0, 0.0], [5.0, 4.0], [2.5, 4.0], [2.5, 12.0], [3.0, 12.4], [3.0, 50.0]]);
        assert_eq!((top, total), (4.0, 50.0));
    }

    #[test]
    fn ball_and_thread_mills() {
        let (cut, _, top, _) = full_profile(&geom("ball"));
        assert_eq!(cut.len(), 14);
        assert!((cut[12][0] - 3.0).abs() < 1e-12 && (cut[12][1] - 3.0).abs() < 1e-12);
        assert_eq!(top, 15.0);
        // Gewindefräser M6: Steigung 1, 15 Zähne
        let g = Geom {
            pitch: 1.0,
            angle: 60.0,
            ..geom("threadmill")
        };
        let (cut, _, top, _) = full_profile(&g);
        assert_eq!(cut.len(), 2 + 2 * 15);
        assert_eq!(top, 15.0);
        // ohne Steigung und Winkel: 1 und 60° (wie „|| 1“, „|| 60“ im Fenster)
        let h = Geom {
            pitch: 0.0,
            angle: 0.0,
            ..geom("threadmill")
        };
        assert_eq!(full_profile(&h).0, cut);
        // Einzahn: Hals bis zur Schulterlänge
        let s = Geom {
            thread_single: true,
            angle: 60.0,
            ..geom("threadmill")
        };
        let (cut, all, _, _) = full_profile(&s);
        assert_eq!(cut.len(), 4);
        assert!(all.iter().any(|p| p[1] == 15.0));
    }
}
