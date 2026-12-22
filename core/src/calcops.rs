//! KLEINE RECHNUNGEN – Zwilling von
//!   `src/editor/fontFit.ts`  Passt der Fräser in die Schrift? (Abstandskarte nach Felzenszwalb, erreichbare Fläche)
//!   `src/cutLoad.ts`         Belastung des Fräsers (Zahnvorschub, Spanvolumen, Leistung bei Metall)
//!   `src/costCore.ts`        Kosten und Preis eines Auftrags (mit Mengenrabatt)
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was angezeigt wird, bestimmt weiter das Fenster
//! (fontTester.ts, toolEditor.ts, costCalc.ts). Gemeinsame Fälle: `tests/fixtures/calcops-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{self, js_round};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::f64::consts::PI;

// =====================================================================
// PASST DER FRÄSER? (fontFit.ts)
// =====================================================================

/// Quadrat des Abstands zum nächsten Punkt außerhalb (Felzenszwalb, exakt); `inside` = Wert, der als „innen“ gilt
pub fn distance2(mask: &[u8], w: usize, h: usize, inside: u8) -> Vec<f64> {
    const INF: f64 = 1e12;
    let mut f = vec![0.0f64; w * h];
    let m = w.max(h);
    if m == 0 {
        return f;
    }
    let (mut v, mut z, mut g, mut d) = (vec![0i64; m], vec![0.0f64; m + 1], vec![0.0f64; m], vec![0.0f64; m]);
    for i in 0..f.len() {
        f[i] = if (if mask[i] != 0 { 1 } else { 0 }) == inside { INF } else { 0.0 };
    }
    let line = |n: usize, v: &mut [i64], z: &mut [f64], g: &[f64], d: &mut [f64]| {
        let mut k: usize = 0;
        v[0] = 0;
        z[0] = -INF;
        z[1] = INF;
        let par = |q: usize, vk: i64| {
            let (qf, vf) = (q as f64, vk as f64);
            (g[q] + qf * qf - g[vk as usize] - vf * vf) / (2.0 * qf - 2.0 * vf)
        };
        for q in 1..n {
            let mut s = par(q, v[k]);
            while s <= z[k] {
                k -= 1;
                s = par(q, v[k]);
            }
            k += 1;
            v[k] = q as i64;
            z[k] = s;
            z[k + 1] = INF;
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            let dq = q as f64 - v[k] as f64;
            d[q] = dq * dq + g[v[k] as usize];
        }
    };
    for x in 0..w {
        for y in 0..h {
            g[y] = f[y * w + x];
        }
        line(h, &mut v, &mut z, &g, &mut d);
        for y in 0..h {
            f[y * w + x] = d[y];
        }
    }
    for y in 0..h {
        for x in 0..w {
            g[x] = f[y * w + x];
        }
        line(w, &mut v, &mut z, &g, &mut d);
        for x in 0..w {
            f[y * w + x] = d[x];
        }
    }
    f
}

/// Anteil der Fläche, den ein Kreis mit Radius r (Pixel) erreicht
pub fn reachable(mask: &[u8], w: usize, h: usize, r: f64, dist: &[f64]) -> f64 {
    let mut core = vec![0u8; w * h];
    let (mut area, mut any) = (0usize, false);
    for i in 0..core.len() {
        if mask[i] != 0 {
            area += 1;
        }
        if mask[i] != 0 && dist[i] >= r * r {
            core[i] = 1;
            any = true;
        }
    }
    if area == 0 || !any {
        return 0.0;
    }
    let back = distance2(&core, w, h, 0);
    let mut n = 0usize;
    for i in 0..core.len() {
        if mask[i] != 0 && back[i] <= r * r + 1e-9 {
            n += 1;
        }
    }
    n as f64 / area as f64
}

/// kleinste Schrifthöhe (mm, Höhe der Großbuchstaben), bei der ein Fräser mit d mm durchpasst; unendlich = passt nie
pub fn min_height(d: f64, tool_px: f64, cap_px: f64) -> f64 {
    if tool_px > 0.5 && cap_px > 0.0 {
        d * cap_px / tool_px
    } else {
        f64::INFINITY
    }
}

/// größter Durchmesser (Pixel), der mindestens `share` der Fläche erreicht
pub fn largest_tool(mask: &[u8], w: usize, h: usize, share: f64) -> f64 {
    let dist = distance2(mask, w, h, 1);
    let mut max = 0.0;
    for i in 0..dist.len() {
        if mask[i] != 0 && dist[i] < 1e11 && dist[i] > max {
            max = dist[i];
        }
    }
    let (mut lo, mut hi) = (0.0, max.sqrt());
    if reachable(mask, w, h, hi, &dist) >= share {
        return hi * 2.0;
    }
    for _ in 0..12 {
        let m = (lo + hi) / 2.0;
        if reachable(mask, w, h, m, &dist) >= share {
            lo = m;
        } else {
            hi = m;
        }
    }
    lo * 2.0
}

/// Maske aus Lauflängen: abwechselnd so viele 0, so viele 1, … (beginnt mit 0)
fn from_runs(runs: &[usize], len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    for (k, &n) in runs.iter().enumerate() {
        if out.len() + n > len {
            return None;
        }
        out.extend(std::iter::repeat_n((k % 2) as u8, n));
    }
    if out.len() != len {
        return None;
    }
    Some(out)
}

// =====================================================================
// BELASTUNG DES FRÄSERS (cutLoad.ts)
// =====================================================================

const MC: f64 = 0.25;

/// fehlende Zahl oder null (NaN kommt aus dem Fenster als null) = NaN, wie `undefined` im TypeScript
fn nan() -> f64 {
    f64::NAN
}
fn num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}
const MILLS: [&str; 3] = ["endmill", "bullnose", "ball"];

fn kc1(material: &str) -> Option<[f64; 2]> {
    match material {
        "alu" => Some([350.0, 800.0]),
        "brass" => Some([500.0, 800.0]),
        "copper" => Some([1000.0, 1400.0]),
        "steel" => Some([1400.0, 3100.0]),
        "stainless" => Some([1800.0, 2850.0]),
        _ => None,
    }
}

#[derive(Deserialize)]
pub struct LoadTool {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default = "nan", deserialize_with = "num")]
    diameter: f64,
    #[serde(default = "nan", deserialize_with = "num")]
    flutes: f64,
    #[serde(rename = "fluteLen")]
    #[serde(default = "nan", deserialize_with = "num")]
    flute_len: f64,
    #[serde(default = "nan", deserialize_with = "num")]
    rpm: f64,
    #[serde(default = "nan", deserialize_with = "num")]
    feedrate: f64,
    #[serde(rename = "stepZ")]
    #[serde(default = "nan", deserialize_with = "num")]
    step_z: f64,
}

#[derive(Deserialize)]
pub struct Rec {
    #[serde(default = "nan", deserialize_with = "num")]
    fz: f64,
    #[serde(rename = "stepZ")]
    #[serde(default = "nan", deserialize_with = "num")]
    step_z: f64,
    /// Zahnvorschub ohne die Höchstwerte des Anbieters (cutdata.rs, `fzHi`): Grenze für „zu viel“; fehlt er, gilt fz
    #[serde(default, rename = "fzHi")]
    fz_hi: f64,
}

/// Ergebnis wie `cutLoad` (fz, q, watt, avail, warn) oder null
pub fn cut_load(tl: &LoadTool, material: &str, rec: &Rec, spindle_w: f64, max_rpm: f64) -> Value {
    if !MILLS.contains(&tl.kind.as_str()) {
        return Value::Null;
    }
    let z = mx(1.0, js_round(tl.flutes));
    if !(tl.rpm > 0.0) || !(tl.feedrate > 0.0) || !(tl.step_z > 0.0) || !(tl.diameter > 0.0) {
        return Value::Null;
    }
    let fz = tl.feedrate / (tl.rpm * z);
    let qmm = tl.step_z * tl.diameter * tl.feedrate;
    let kc = kc1(material);
    let f = jsmath::pow(mx(1e-4, fz * 2.0 / PI), -MC);
    let watt = kc.map(|k| [qmm * k[0] * f / 60000.0, qmm * k[1] * f / 60000.0]);
    let avail = if spindle_w > 0.0 { spindle_w * (if max_rpm > 0.0 { mn(1.0, tl.rpm / max_rpm) } else { 1.0 }) } else { 0.0 };
    let mut warn: Vec<&str> = Vec::new();
    if rec.fz > 0.0 && fz < rec.fz * 0.4 {
        warn.push("rub");
    }
    if rec.fz > 0.0 && fz > mx(rec.fz, rec.fz_hi) * 2.0 {
        warn.push("fast");
    }
    if rec.step_z > 0.0 && tl.step_z > rec.step_z * 2.0 {
        warn.push("deep");
    }
    if tl.flute_len > 0.0 && tl.step_z > tl.flute_len {
        warn.push("flute");
    }
    if let Some(wt) = watt {
        if avail > 0.0 && wt[1] > avail {
            warn.push("power");
        }
    }
    json!({ "fz": fz, "q": qmm / 1000.0, "watt": watt, "avail": avail, "warn": warn })
}

// =====================================================================
// KOSTEN (costCore.ts)
// =====================================================================

#[derive(Deserialize)]
pub struct Tier {
    qty: f64,
    markup: f64,
}

#[derive(Deserialize)]
pub struct CostOptions {
    #[serde(rename = "machineRate")]
    machine_rate: f64,
    #[serde(rename = "matPrice")]
    mat_price: f64,
    waste: f64,
    #[serde(rename = "setupMin")]
    setup_min: f64,
    #[serde(rename = "pieceMin")]
    piece_min: f64,
    #[serde(rename = "laborRate")]
    labor_rate: f64,
    extra: f64,
    qty: f64,
    markup: f64,
    #[serde(rename = "tiersOn")]
    tiers_on: bool,
    tiers: Vec<Tier>,
}

/// Aufschlag für die Stückzahl: größte Staffel, deren „ab“ erreicht ist
fn markup_for(o: &CostOptions) -> (f64, bool) {
    if !o.tiers_on {
        return (o.markup, false);
    }
    let mut best: Option<&Tier> = None;
    for x in &o.tiers {
        if x.qty > 1.0 && o.qty >= x.qty && best.is_none_or(|b| x.qty > b.qty) {
            best = Some(x);
        }
    }
    match best {
        Some(b) => (b.markup, true),
        None => (o.markup, false),
    }
}

/// Kosten aus Laufzeit (s) und Fläche (m² ohne Verschnitt) für ein Stück
pub fn calc_cost(time_s: f64, raw_area_m2: f64, o: &CostOptions) -> Value {
    let qty = mx(1.0, js_round(o.qty));
    let area_m2 = raw_area_m2 * (1.0 + o.waste / 100.0);
    let machine = time_s / 3600.0 * o.machine_rate * qty;
    let material = area_m2 * o.mat_price * qty;
    let labor = (o.setup_min + o.piece_min * qty) / 60.0 * o.labor_rate;
    let extras = o.extra * qty;
    let total = machine + material + labor + extras;
    let per_piece = total / qty;
    let (markup, tier) = markup_for(o);
    let price_piece = per_piece * (1.0 + markup / 100.0);
    json!({
        "timeS": time_s, "areaM2": area_m2, "machine": machine, "material": material, "labor": labor, "extras": extras,
        "total": total, "perPiece": per_piece, "pricePiece": price_piece, "priceTotal": price_piece * qty, "markup": markup, "tier": tier,
    })
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// Maske als Lauflängen (from_runs), w × h Pixel
    #[serde(rename = "largestTool")]
    LargestTool { w: usize, h: usize, runs: Vec<usize>, share: f64 },
    /// kleinste Schrifthöhe für einen Fräser mit d mm (Ø in Pixeln toolPx, Großbuchstaben capPx hoch)
    #[serde(rename = "minHeight")]
    /// Zahlen wie im Fenster (`Number(…)`: fehlt = NaN, keine endliche als Text)
    MinHeight {
        #[serde(default)]
        d: Option<Value>,
        #[serde(rename = "toolPx", default)]
        tool_px: Option<Value>,
        #[serde(rename = "capPx", default)]
        cap_px: Option<Value>,
    },
    #[serde(rename = "cutLoad")]
    CutLoad {
        tool: LoadTool,
        material: String,
        rec: Rec,
        // im TypeScript Vorgabe 0, wenn nicht angegeben
        #[serde(rename = "spindleW", default, deserialize_with = "num")]
        spindle_w: f64,
        #[serde(rename = "maxRpm", default, deserialize_with = "num")]
        max_rpm: f64,
    },
    #[serde(rename = "cost")]
    Cost {
        #[serde(rename = "timeS")]
        time_s: f64,
        #[serde(rename = "areaM2")]
        area_m2: f64,
        o: CostOptions,
    },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::LargestTool { w, h, runs, share } => match from_runs(runs, w * h) {
            Some(mask) => json!(largest_tool(&mask, *w, *h, *share)),
            None => json!({ "error": "runs do not match w × h" }),
        },
        // keine endliche Zahl (passt nie: Infinity) als Text wie String() im Fenster
        Job::MinHeight { d, tool_px, cap_px } => {
            let n = |v: &Option<Value>| crate::jobtext::js_number(v.as_ref());
            let v = min_height(n(d), n(tool_px), n(cap_px));
            if v.is_finite() { json!(v) } else { json!(jsmath::js_num(v)) }
        }
        Job::CutLoad { tool, material, rec, spindle_w, max_rpm } => cut_load(tool, material, rec, *spindle_w, *max_rpm),
        Job::Cost { time_s, area_m2, o } => calc_cost(*time_s, *area_m2, o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn min_height_of_a_font() {
        assert_eq!(min_height(3.0, 20.0, 100.0), 15.0);
        assert_eq!(min_height(3.0, 0.5, 100.0), f64::INFINITY);
        assert_eq!(min_height(3.0, 20.0, 0.0), f64::INFINITY);
        assert!(min_height(f64::NAN, 20.0, 100.0).is_nan());
        let j: Job = serde_json::from_value(json!({ "op": "minHeight", "d": 2, "toolPx": 0, "capPx": 9 })).unwrap();
        assert_eq!(run(&j), json!("Infinity"));
        let j: Job = serde_json::from_value(json!({ "op": "minHeight", "d": "NaN", "toolPx": 4, "capPx": 9 })).unwrap();
        assert_eq!(run(&j), json!("NaN"));
    }

    #[test]
    fn same_small_calcs_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/calcops-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 20, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    #[test]
    fn runs_must_fit_the_size() {
        assert_eq!(from_runs(&[2, 3], 5), Some(vec![0, 0, 1, 1, 1]));
        assert_eq!(from_runs(&[2, 3], 6), None);
        assert_eq!(from_runs(&[9], 5), None);
    }
}
