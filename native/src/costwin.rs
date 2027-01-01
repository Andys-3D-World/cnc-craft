//! KOSTENRECHNER im Probestück – wie src-ui/costctl.rs (Ablauf) und src-ui/cost.rs (Fenster) der App.
//! Laufzeit aus dem G-Code (gcodesim.rs mit den Werten von motionLimits.ts), Fläche der Teile + 5 mm Rand oder ganze Platte,
//! Preisliste, Stückzahl, Aufschlag mit Mengenrabatt, Währung. Gerechnet wird in calcops.rs (op "cost", unverändert aus
//! der App); Zahlen werden wie toLocaleString der Sprache geschrieben. Merken: Schlüssel `cnc_craft_cost` im Speicher des
//! Probestücks (natstore.rs). Kopieren und CSV wie in der App; die CSV landet genau unter dem gewählten Pfad.
//! Zwilling: `tests/job-extras-fixtures.ts` → `tests/fixtures/job-extras-twins.json`.
use crate::gcode::Job;
use crate::gcodelint::js_trim;
use crate::calcnum::typed;
use crate::importdxf::parse_float;
use crate::jobtext::{js_number, js_string};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::project::Project;
use crate::settings::Settings;
use crate::texts::{plain, Texts};
use crate::{calcops, gcodesim, shapes, App};
use eframe::egui::{self, RichText};
use serde_json::{json, Map, Value};

pub const KEY: &str = "cnc_craft_cost";
const NUMS: [&str; 9] = ["machineRate", "matPrice", "waste", "setupMin", "pieceMin", "laborRate", "extra", "qty", "markup"];
const DEF_TIERS: [(f64, f64); 3] = [(10.0, 25.0), (50.0, 20.0), (100.0, 15.0)];
/// Welt-Pixel je mm
const MM: f64 = 2.0;

// ------------------------------------------------------------------ Zahlen wie toLocaleString

/// Ziffern der kürzesten Darstellung (wie JavaScript sie schreibt) und Stellen vor dem Komma
fn digits(v: f64) -> (Vec<u8>, i32) {
    let s = format!("{:e}", v.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let d: Vec<u8> = m.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    (d, e.parse::<i32>().unwrap_or(0) + 1)
}

/// auf `keep` Ziffern runden (Hälfte nach oben, wie Intl „halfExpand“); gibt Ziffern und Stellen vor dem Komma
fn round_at(mut d: Vec<u8>, mut p: i32, keep: i32) -> (Vec<u8>, i32) {
    if keep < 0 {
        return (vec![0], 1);
    }
    let k = keep as usize;
    if k >= d.len() {
        return (d, p);
    }
    let up = d[k] >= 5;
    d.truncate(k);
    if up {
        let mut i = k;
        loop {
            if i == 0 {
                d.insert(0, 1);
                p += 1;
                break;
            }
            i -= 1;
            if d[i] == 9 {
                d[i] = 0;
            } else {
                d[i] += 1;
                break;
            }
        }
    }
    if d.is_empty() {
        return (vec![0], 1);
    }
    (d, p)
}

/// Ganzzahl-Teil und Nachkomma-Ziffern (genau `frac` Stellen, oder ohne Nullen am Ende bei None)
fn split_digits(d: &[u8], p: i32, frac: Option<usize>) -> (String, String) {
    let at = |i: i32| if i >= 0 && (i as usize) < d.len() { (b'0' + d[i as usize]) as char } else { '0' };
    let int: String = if p <= 0 { "0".into() } else { (0..p).map(at).collect() };
    let mut f: String = match frac {
        Some(n) => (0..n as i32).map(|i| at(p + i)).collect(),
        None => (p..d.len() as i32).map(|i| at(i)).collect(),
    };
    if frac.is_none() {
        while f.ends_with('0') {
            f.pop();
        }
    }
    let int = int.trim_start_matches('0');
    (if int.is_empty() { "0".into() } else { int.to_string() }, f)
}

/// Tausender-Trenner, Komma und ob schon vierstellige Zahlen getrennt werden (wie Intl in node)
fn seps(lang: &str) -> (&'static str, &'static str, usize) {
    match lang {
        "en" | "zh" => (",", ".", 4),
        "de" | "nl" | "pt" | "tr" => (".", ",", 4),
        "es" | "it" => (".", ",", 5),
        "fr" => ("\u{202f}", ",", 4),
        "pl" => ("\u{a0}", ",", 5),
        "cs" => ("\u{a0}", ",", 4),
        _ => (",", ".", 4),
    }
}

fn group(int: &str, sep: &str, min: usize) -> String {
    if int.len() < min {
        return int.to_string();
    }
    let b = int.as_bytes();
    let mut out = String::new();
    for (i, c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i) % 3 == 0 {
            out.push_str(sep);
        }
        out.push(*c as char);
    }
    out
}

/// `v.toLocaleString(lang, { minimumFractionDigits: 2, maximumFractionDigits: 2 })` (sig = None) oder
/// `{ maximumSignificantDigits: sig }`
pub fn loc(v: f64, lang: &str, sig: Option<i32>) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    let neg = v.is_sign_negative();
    if v.is_infinite() {
        return if neg { "-∞".into() } else { "∞".into() };
    }
    let (d, p) = digits(v);
    let (int, frac) = match sig {
        None => {
            let (d, p) = round_at(d, p, p + 2);
            split_digits(&d, p, Some(2))
        }
        Some(s) => {
            let (d, p) = round_at(d, p, s);
            split_digits(&d, p, None)
        }
    };
    let (g, dec, min) = seps(lang);
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&group(&int, g, min));
    if !frac.is_empty() {
        out.push_str(dec);
        out.push_str(&frac);
    }
    out
}

/// Sprache mit Dezimalkomma? (`(1.5).toLocaleString(lang)` enthält ein Komma)
fn comma_lang(lang: &str) -> bool {
    seps(lang).1 == ","
}

// ------------------------------------------------------------------ Werte (wie costctl.rs)

/// `s.slice(0, n)` in UTF-16-Einheiten
fn slice16(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

#[derive(Clone, Debug, PartialEq)]
pub struct CostO {
    pub nums: [f64; 9],
    pub sheet: bool,
    pub currency: String,
    pub prices: Vec<(String, f64)>,
    pub mat_name: String,
    pub tiers_on: bool,
    pub tiers: [(f64, f64); 3],
}

impl CostO {
    fn n(&self, k: &str) -> f64 {
        NUMS.iter().position(|x| *x == k).map_or(f64::NAN, |i| self.nums[i])
    }
    pub fn def() -> Self {
        CostO { nums: [3.0, 15.0, 15.0, 10.0, 5.0, 20.0, 0.0, 1.0, 30.0], sheet: false, currency: "€".into(), prices: vec![], mat_name: String::new(), tiers_on: false, tiers: DEF_TIERS }
    }
    /// als JSON wie JSON.stringify(o) in der App (Reihenfolge der Schlüssel wie dort)
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (i, k) in NUMS.iter().enumerate() {
            if i == 1 {
                m.insert("matPrice".into(), num(self.nums[1]));
                m.insert("matArea".into(), json!(if self.sheet { "sheet" } else { "parts" }));
                continue;
            }
            m.insert((*k).into(), num(self.nums[i]));
        }
        m.insert("currency".into(), json!(self.currency));
        m.insert("prices".into(), Value::Array(self.prices.iter().map(|(n, p)| json!({ "name": n, "price": num(*p) })).collect()));
        m.insert("matName".into(), json!(self.mat_name));
        m.insert("tiersOn".into(), json!(self.tiers_on));
        m.insert("tiers".into(), Value::Array(self.tiers.iter().map(|(q, mk)| json!({ "qty": num(*q), "markup": num(*mk) })).collect()));
        Value::Object(m)
    }
}

/// Zahl so, wie JSON.stringify sie schreibt (ganze Zahlen ohne „.0“)
fn num(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9e15 {
        json!(v as i64)
    } else if v.is_finite() {
        json!(v)
    } else {
        Value::Null
    }
}

/// Gemerkte Werte laden (load in costctl.rs); Unbrauchbares → Vorgabe
pub fn load(raw: Option<&str>) -> CostO {
    let raw = raw.filter(|s| !s.is_empty()).unwrap_or("{}");
    let Ok(s) = serde_json::from_str::<Value>(raw) else { return CostO::def() };
    if s.is_null() {
        return CostO::def();
    }
    let mut o = CostO::def();
    let n = |v: &Value, k: &str| js_number(v.get(k));
    for (i, k) in NUMS.iter().enumerate() {
        let v = n(&s, k);
        if v.is_finite() && v >= 0.0 {
            o.nums[i] = v;
        }
    }
    o.sheet = s.get("matArea").and_then(Value::as_str) == Some("sheet");
    if let Some(c) = s.get("currency").and_then(Value::as_str) {
        if !js_trim(c).is_empty() {
            o.currency = slice16(js_trim(c), 4);
        }
    }
    o.nums[7] = 1f64.max(js_round(o.nums[7]));
    if let Some(list) = s.get("prices").and_then(Value::as_array) {
        for x in list {
            let Some(name) = x.get("name").and_then(Value::as_str) else { continue };
            let p = n(x, "price");
            if js_trim(name).is_empty() || !(p >= 0.0) {
                continue;
            }
            if o.prices.len() >= 100 {
                break;
            }
            o.prices.push((slice16(js_trim(name), 60), p));
        }
    }
    let mn = s.get("matName").and_then(Value::as_str).unwrap_or("");
    o.mat_name = if o.prices.iter().any(|(x, _)| x == mn) { mn.to_string() } else { String::new() };
    o.tiers_on = s.get("tiersOn") == Some(&Value::Bool(true));
    let st = s.get("tiers").and_then(Value::as_array);
    for (i, (dq, dm)) in DEF_TIERS.iter().enumerate() {
        let x = st.and_then(|a| a.get(i)).cloned().unwrap_or(Value::Null);
        let (q, m) = (n(&x, "qty"), n(&x, "markup"));
        o.tiers[i] = (if q >= 0.0 { js_round(q) } else { *dq }, if m >= 0.0 { m } else { *dm });
    }
    o
}

/// Werte fürs Fenster (window_init): gemerkt, Material aus der Vermutung gewählt, Preis des gewählten Eintrags
pub fn window_init(raw: Option<&str>, guess: &str) -> CostO {
    let mut o = load(raw);
    if !guess.is_empty() {
        let gs = guess.to_lowercase();
        // ein Preis aus einer anderen Sprache („Pappel-Sperrholz 4 mm“) gilt auch für „Poplar plywood 4 mm“
        let en = |s: &str| crate::shipnames::material(s, "en").to_lowercase();
        let g_en = en(guess);
        let like = |a: &str, b: &str| a.contains(b) || b.contains(a);
        let tests: [&dyn Fn(&str) -> bool; 4] = [&|n| n.to_lowercase() == gs, &|n| en(n) == g_en, &|n| like(&n.to_lowercase(), &gs), &|n| like(&en(n), &g_en)];
        let hit = tests.iter().find_map(|t| o.prices.iter().find(|(n, _)| t(n)));
        if let Some((n, _)) = hit {
            o.mat_name = n.clone();
        }
    }
    if let Some((_, p)) = o.prices.iter().find(|(n, _)| *n == o.mat_name) {
        o.nums[1] = *p;
    }
    o
}

/// Felder des Fensters als Text (wie die Eingaben im Fenster der App)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    /// co-mrate, co-mprice, co-waste, co-setup, co-piece, co-lrate, co-extra, co-qty, co-markup
    pub nums: [String; 9],
    pub sheet: bool,
    pub cur: String,
    pub tq: [String; 3],
    pub tm: [String; 3],
    /// gewählter Eintrag der Preisliste ("" = von Hand)
    pub mat: String,
    pub tiers_on: bool,
    /// Name für einen neuen Eintrag
    pub mat_name: String,
}

impl Fields {
    pub fn of(o: &CostO, guess: &str) -> Self {
        Fields {
            nums: o.nums.map(js_num),
            sheet: o.sheet,
            cur: o.currency.clone(),
            tq: o.tiers.map(|t| js_num(t.0)),
            tm: o.tiers.map(|t| js_num(t.1)),
            mat: if o.prices.iter().any(|(n, _)| *n == o.mat_name) { o.mat_name.clone() } else { String::new() },
            tiers_on: o.tiers_on,
            mat_name: guess.to_string(),
        }
    }
}

const NUM_DEF: [f64; 9] = [3.0, 15.0, 15.0, 10.0, 5.0, 20.0, 0.0, 1.0, 30.0];

/// Felder lesen (read_cost); ungültig/negativ → Vorgabe
pub fn read(f: &Fields, prices: &[(String, f64)]) -> CostO {
    let nf = |s: &str, d: f64| {
        let v = typed(s);
        if v.is_finite() && v >= 0.0 {
            v
        } else {
            d
        }
    };
    let mut nums = [0.0; 9];
    for i in 0..9 {
        nums[i] = nf(&f.nums[i], NUM_DEF[i]);
    }
    nums[7] = 1f64.max(js_round(nums[7]));
    let cur = slice16(js_trim(&f.cur), 4);
    let mut tiers = [(0.0, 0.0); 3];
    for i in 0..3 {
        tiers[i] = (js_round(nf(&f.tq[i], 0.0)), nf(&f.tm[i], 0.0));
    }
    CostO { nums, sheet: f.sheet, currency: if cur.is_empty() { "€".into() } else { cur }, prices: prices.to_vec(), mat_name: f.mat.clone(), tiers_on: f.tiers_on, tiers }
}

/// Eintrag der Preisliste speichern (gleicher Name ohne Groß/klein = ändern); gibt den gewählten Namen, None = Name fehlt.
/// Sortiert nach dem Namen (localeCompare: hier ohne Groß/klein, dann wie geschrieben)
pub fn add_price(prices: &mut Vec<(String, f64)>, raw_name: &str, raw_price: &str) -> Option<String> {
    let name = slice16(js_trim(raw_name), 60);
    if name.is_empty() {
        return None;
    }
    let v = typed(raw_price);
    let price = if v.is_finite() && v >= 0.0 { v } else { 0.0 };
    let ln = name.to_lowercase();
    let out = match prices.iter_mut().find(|(n, _)| n.to_lowercase() == ln) {
        Some(hit) => {
            hit.1 = price;
            hit.0.clone()
        }
        None => {
            prices.push((name.clone(), price));
            name
        }
    };
    prices.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.0.cmp(&b.0)));
    Some(out)
}

/// Kosten rechnen (calcops.rs, op "cost")
pub fn calc(time_s: f64, area_m2: f64, o: &CostO) -> Value {
    let job = json!({ "op": "cost", "timeS": time_s, "areaM2": area_m2, "o": o.to_json() });
    match serde_json::from_value::<calcops::Job>(job) {
        Ok(j) => calcops::run(&j),
        Err(_) => Value::Null,
    }
}

/// Zeile der Aufstellung rechts
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Row { k: String, v: String, s: bool },
    Hr,
    Green(Vec<Item>),
}

/// Zelle der CSV: Text oder Zahl (Zahlen bekommen in Komma-Sprachen ein Komma)
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    S(String),
    N(f64),
}

pub struct CostOut {
    pub items: Vec<Item>,
    pub csv: Vec<[Cell; 3]>,
    pub text: String,
}

fn hms(s: f64) -> String {
    let h = (s / 3600.0).floor();
    let m = ((s % 3600.0) / 60.0).floor();
    let sec = js_round(s % 60.0);
    let pad = |v: f64| {
        let t = js_num(v);
        if t.encode_utf16().count() < 2 {
            format!("0{t}")
        } else {
            t
        }
    };
    if h > 0.0 {
        format!("{} h {} min", js_num(h), pad(m))
    } else if m > 0.0 {
        format!("{} min {} s", js_num(m), pad(sec))
    } else {
        format!("{} s", js_num(sec))
    }
}

/// `Number(v.toFixed(d))`
fn fixed(v: f64, d: usize) -> f64 {
    to_fixed(v, d).parse::<f64>().unwrap_or(f64::NAN)
}

/// Ergebnis für Anzeige, Kopieren und CSV (cost_result in costctl.rs)
pub fn result(tx: &Texts, r: &Value, o: &CostO) -> CostOut {
    let lang = tx.lang.as_str();
    let rv = |k: &str| js_number(r.get(k));
    let cur = &o.currency;
    let c = |v: f64| format!("{} {}", loc(v, lang, None), cur);
    let t = |k: &str| tx.raw(k);
    let qty = o.n("qty");
    let qs = js_num(qty);
    let tn = || tx.raw("cost.priceTotal").replace("{n}", &qs);
    let times = |s: String| if qty > 1.0 { format!("{s} × {qs}") } else { s };
    let row = |k: String, v: String, s: bool| Item::Row { k, v, s };
    let mut items = vec![
        row(t("cost.time"), times(hms(rv("timeS"))), false),
        row(t("cost.area"), times(format!("{} m²", loc(rv("areaM2"), lang, Some(3)))), false),
        Item::Hr,
        row(t("cost.gMachine"), c(rv("machine")), false),
        row(t("cost.gMaterial"), c(rv("material")), false),
        row(t("cost.gLabor"), c(rv("labor")), false),
    ];
    if rv("extras") > 0.0 {
        items.push(row(t("cost.extras"), c(rv("extras")), false));
    }
    items.push(Item::Hr);
    items.push(row(t("cost.total"), c(rv("total")), true));
    if qty > 1.0 {
        items.push(row(t("cost.perPiece"), c(rv("perPiece")), false));
    }
    items.push(Item::Hr);
    let tier = shapes::truthy(r.get("tier"));
    items.push(row(t(if tier { "cost.markupTier" } else { "cost.markup" }), format!("{} %", loc(rv("markup"), lang, None)), false));
    let mut green = vec![row(t("cost.pricePiece"), c(rv("pricePiece")), true)];
    if qty > 1.0 {
        green.push(row(tn(), c(rv("priceTotal")), true));
    }
    items.push(Item::Green(green));
    items.push(row(t("cost.profit"), c(rv("priceTotal") - rv("total")), false));

    let s = |v: String| Cell::S(v);
    let mut csv = vec![[s(t("cost.qty")), Cell::N(qty), s(t("cost.pcs"))]];
    csv.push([s(t("cost.time")), Cell::N(fixed(rv("timeS") / 60.0, 2)), s("min".into())]);
    csv.push([s(t("cost.area")), Cell::N(fixed(rv("areaM2"), 5)), s("m²".into())]);
    if !o.mat_name.is_empty() {
        csv.push([s(t("cost.matList")), s(o.mat_name.clone()), s(String::new())]);
    }
    for (k, v) in [("cost.gMachine", "machine"), ("cost.gMaterial", "material"), ("cost.gLabor", "labor"), ("cost.extras", "extras"), ("cost.total", "total"), ("cost.perPiece", "perPiece")] {
        csv.push([s(t(k)), Cell::N(fixed(rv(v), 2)), s(cur.clone())]);
    }
    csv.push([s(t("cost.markup")), Cell::N(fixed(rv("markup"), 2)), s("%".into())]);
    csv.push([s(t("cost.pricePiece")), Cell::N(fixed(rv("pricePiece"), 2)), s(cur.clone())]);
    csv.push([s(tn()), Cell::N(fixed(rv("priceTotal"), 2)), s(cur.clone())]);
    csv.push([s(t("cost.profit")), Cell::N(fixed(rv("priceTotal") - rv("total"), 2)), s(cur.clone())]);

    let mut text = vec![
        format!("{} – {} {}", t("cost.title"), qs, t("cost.pcs")),
        format!("{}: {}", t("cost.time"), hms(rv("timeS"))),
        format!("{}: {}", t("cost.gMachine"), c(rv("machine"))),
        format!("{}: {}", t("cost.gMaterial"), c(rv("material"))),
        format!("{}: {}", t("cost.gLabor"), c(rv("labor"))),
    ];
    if rv("extras") > 0.0 {
        text.push(format!("{}: {}", t("cost.extras"), c(rv("extras"))));
    }
    text.push(format!("{}: {}", t("cost.total"), c(rv("total"))));
    text.push(format!("{}: {}", t("cost.pricePiece"), c(rv("pricePiece"))));
    if qty > 1.0 {
        text.push(format!("{}: {}", tn(), c(rv("priceTotal"))));
    }
    CostOut { items, csv, text: text.join("\n") }
}

/// CSV-Datei (save_csv): Dezimalkomma-Sprachen bekommen „;“ als Trenner, vorne die BOM
pub fn csv_text(tx: &Texts, rows: &[[Cell; 3]]) -> String {
    let comma = comma_lang(&tx.lang);
    let sep = if comma { ";" } else { "," };
    let cell = |c: &Cell| -> String {
        let s = match c {
            Cell::N(v) => {
                let s = js_num(*v);
                if comma {
                    s.replacen('.', ",", 1)
                } else {
                    s
                }
            }
            Cell::S(s) => s.clone(),
        };
        if s.contains(['"', ';', ',', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s
        }
    };
    let head = [Cell::S(tx.raw("cost.csvItem")), Cell::S(tx.raw("cost.csvValue")), Cell::S(tx.raw("cost.csvUnit"))];
    let mut lines = vec![head.iter().map(cell).collect::<Vec<_>>().join(sep)];
    for r in rows {
        lines.push(r.iter().map(cell).collect::<Vec<_>>().join(sep));
    }
    format!("\u{feff}{}\r\n", lines.join("\r\n"))
}

// ------------------------------------------------------------------ was der Rechner aus der Zeichnung braucht

/// Werte für die Laufzeit wie motionLimits.ts: verbundene GRBL-Maschine ($110–$112, $120–$122, $11, $12), sonst die
/// zuletzt gelesenen (cnc_craft_motion_limits), sonst Standardwerte. Gibt auch die Quelle (sim.timeBasis.*)
pub fn motion(st: &Settings, machine: Option<(&std::collections::HashMap<String, String>, Option<&str>)>) -> (gcodesim::Options, &'static str) {
    let lookahead = if machine.and_then(|m| m.1).is_some_and(|f| f.contains("grblHAL")) { 35.0 } else { 16.0 };
    if let Some((s, _)) = machine {
        let num = |k: &str| parse_float(s.get(k).map_or("", String::as_str));
        let a = vec![num("$120"), num("$121"), num("$122")];
        let r = vec![num("$110"), num("$111"), num("$112")];
        let j = num("$11");
        if a.iter().all(|v| *v > 0.0) && r.iter().all(|v| *v > 0.0) {
            let arc = if num("$12") > 0.0 { num("$12") } else { 0.002 };
            let lim = gcodesim::Limits { accel: a, max_rate: r, junction_dev: if j >= 0.0 { j } else { 0.01 }, arc_tol: Some(arc), lookahead };
            return (gcodesim::Options { motion: Some(lim), ..Default::default() }, "machine");
        }
    }
    let saved = st.json("cnc_craft_motion_limits").filter(Value::is_object);
    if let Some(s) = saved {
        let three = |k: &str| -> Option<Vec<f64>> {
            let a = s.get(k)?.as_array()?;
            let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            (a.len() == 3 && v.len() == 3 && v.iter().all(|x| *x > 0.0)).then_some(v)
        };
        let jd = s.get("junctionDev").and_then(Value::as_f64);
        if let (Some(a), Some(r), Some(j)) = (three("accel"), three("maxRate"), jd.filter(|j| *j >= 0.0)) {
            let arc = js_number(s.get("arcTol"));
            let la = js_number(s.get("lookahead"));
            let lim = gcodesim::Limits { accel: a, max_rate: r, junction_dev: j, arc_tol: Some(if arc > 0.0 { arc } else { 0.002 }), lookahead: if la > 0.0 { la } else { 16.0 } };
            return (gcodesim::Options { motion: Some(lim), ..Default::default() }, "saved");
        }
    }
    let lim = gcodesim::Limits { accel: vec![300.0, 300.0, 100.0], max_rate: vec![5000.0, 5000.0, 1500.0], junction_dev: 0.01, arc_tol: None, lookahead };
    (gcodesim::Options { motion: Some(lim), ..Default::default() }, "default")
}

/// Platte der Maschinen-Art und des Bettes (getStock): Breite, Höhe, Dicke; ohne gespeicherte Platte das Bett, Dicke 0
pub fn stock(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> (f64, f64, f64) {
    let key = format!("cnc_craft_stock_{mode}{}", if bed > 0 { format!("_bed{bed}") } else { String::new() });
    if let Some(raw) = st.get(&key) {
        let d = crate::stockgrid::plate_read(&raw, 20);
        let n = |k: &str| d.get(k).and_then(Value::as_f64);
        if let (Some(w), Some(h)) = (n("w"), n("h")) {
            return (w, h, n("thick").unwrap_or(0.0));
        }
    }
    (bed_mm[0], bed_mm[1], 0.0)
}

/// Formen der Vorderseite des aktiven Bettes (state.shapes)
pub fn front(p: &Project) -> Vec<Value> {
    p.shapes().iter().filter(|s| crate::drawlayers::made(s)).cloned().collect()
}

/// wie `front`, auf einem Laser-Bett ohne die Laser-Ebenen ohne Haken (laserout.rs)
pub fn front_made(p: &Project, st: &Settings, tx: &Texts) -> Vec<Value> {
    if crate::laserout::ids(p).is_empty() {
        return front(p);
    }
    let lib = Job { project: p, settings: st, tx, grbl: None }.libraries();
    lib.bed.iter().filter(|s| crate::drawlayers::made(s) && lib.lasered(s)).cloned().collect()
}

/// Fläche der Teile: Umriss aller Formen + 5 mm Rand ringsum (m²); Bilder und Sperrzonen zählen nicht
pub fn parts_m2(list: &[Value]) -> f64 {
    let l: Vec<Value> = list.iter().filter(|s| s.get("type").and_then(Value::as_str) != Some("image") && !shapes::truthy(s.get("keepOut"))).cloned().collect();
    match shapes::group_bounds(&l) {
        Some(b) => ((b.max_x - b.min_x) / MM + 10.0) * ((b.max_y - b.min_y) / MM + 10.0) / 1e6,
        None => 0.0,
    }
}

/// Ebene einer Form (layerForShape): ihre, sonst die gewählte, sonst die erste
pub fn layer_for<'a>(layers: &'a [Value], active: Option<usize>, s: &Value) -> Option<&'a Value> {
    let id = s.get("laserLayerId").and_then(Value::as_str).filter(|i| !i.is_empty());
    id.and_then(|i| layers.iter().find(|l| l.get("id").and_then(Value::as_str) == Some(i))).or_else(|| active.and_then(|i| layers.get(i))).or_else(|| layers.first())
}

/// Ebenen, die die Formen benutzen, in der Reihenfolge der Liste (layersUsedBy)
pub fn layers_used<'a>(layers: &'a [Value], active: Option<usize>, list: &[Value]) -> Vec<&'a Value> {
    let ids: Vec<&str> = list.iter().filter_map(|s| layer_for(layers, active, s)).filter_map(|l| l.get("id").and_then(Value::as_str)).collect();
    layers.iter().filter(|l| l.get("id").and_then(Value::as_str).is_some_and(|i| ids.contains(&i))).collect()
}

/// Material der benutzten Laser-Ebenen, z. B. „Pappel-Sperrholz 4 mm“ (für die Preisliste); sonst ""
pub fn guess(p: &Project, st: &Settings, tx: &Texts) -> String {
    if p.bed_mode(p.active) != "laser" {
        return String::new();
    }
    let lib = Job { project: p, settings: st, tx, grbl: None }.libraries();
    let list: Vec<Value> = lib.bed.iter().filter(|s| crate::drawlayers::made(s) && crate::laserstep::here(p, s) && lib.lasered(s)).cloned().collect();
    for l in layers_used(&lib.layers, lib.layer, &list) {
        let mut parts = vec![];
        if shapes::truthy(l.get("material")) {
            parts.push(js_string(&l["material"]));
        }
        let th = js_number(l.get("thickness"));
        if th > 0.0 {
            parts.push(format!("{} mm", js_num(fixed(th, 2))));
        }
        let x = parts.join(" ");
        if !js_trim(&x).is_empty() {
            return x;
        }
    }
    String::new()
}

// ------------------------------------------------------------------ Fenster

pub struct CostWin {
    f: Fields,
    prices: Vec<(String, f64)>,
    time_s: f64,
    parts_m2: f64,
    sheet_wh: (f64, f64),
    out: Option<CostOut>,
    /// Werte bei der letzten Rechnung (neu rechnen nur nach einer Änderung)
    last: Option<CostO>,
}

/// Laufzeit, Fläche und Startwerte des Fensters; Err = Meldung für die Konsole
fn cost_of(snap: &crate::bgjob::Snap) -> Result<CostWin, String> {
    let (p, st, tx) = (&snap.project, &snap.settings, &snap.tx);
    let made = snap.job().make().map_err(|r| tx.tv("nat.gc.refuse", &[("what", r.what(tx))]))?;
    let Some(gc) = made.gcode else { return Err(plain(&made.none)) };
    let machine = snap.grbl.as_ref().map(|g| (g, snap.firmware.as_deref()));
    let (opts, _) = motion(st, machine);
    let time_s = gcodesim::parse(&gc, &opts).total_time;
    let parts_m2 = parts_m2(&front_made(p, st, tx));
    let g = guess(p, st, tx);
    let (w, h, _) = stock(st, p.machine_mode(p.active), p.active, p.bed);
    let o = window_init(st.get(KEY).as_deref(), &g);
    Ok(CostWin { f: Fields::of(&o, &g), prices: o.prices.clone(), time_s, parts_m2, sheet_wh: (w, h), out: None, last: None })
}

impl App {
    /// „Kosten berechnen“ (cost_open): G-Code machen, Laufzeit lesen, Fenster öffnen
    pub(crate) fn cost_open(&mut self) {
        let snap = self.work_snap();
        self.work(self.tx.t("cost.button"), false, move || {
            let r = cost_of(&snap);
            Box::new(move |app| match r {
                Ok(w) => app.jw.cost = Some(w),
                Err(msg) => app.log(msg),
            })
        });
    }

    pub(crate) fn cost_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.jw.cost.take() else { return };
        // rechnen und merken wie render() in cost.rs (bei jeder Änderung)
        let o = read(&w.f, &w.prices);
        if w.last.as_ref() != Some(&o) {
            let mut s = crate::natstore::Store::load();
            s.set(KEY, o.to_json().to_string());
            let _ = s.save();
            let area = if o.sheet { w.sheet_wh.0 * w.sheet_wh.1 / 1e6 } else { w.parts_m2 };
            let r = calc(w.time_s, area, &o);
            w.out = Some(result(&self.tx, &r, &o));
            w.last = Some(o);
        }
        let tx = &self.tx;
        let mut open = true;
        let (mut close, mut copy, mut csv) = (false, false, false);
        let cur = w.last.as_ref().map(|o| o.currency.clone()).unwrap_or_default();
        crate::theme::window(tx.t("cost.title")).id(egui::Id::unique("nat-cost")).open(&mut open).collapsible(false).default_width(660.0).show(ctx, |ui| {
            ui.label(RichText::new(tx.t("cost.desc")).color(crate::theme::MUTED));
            let high = crate::theme::room(ctx).height() - 200.0;
            ui.horizontal_top(|ui| {
                crate::theme::column(ui, 330.0, high, |ui| self::fields(ui, tx, &mut w, &cur));
                let line = crate::theme::column_gap(ui);
                ui.vertical(|ui| {
                    ui.set_min_width(260.0);
                    if let Some(out) = &w.out {
                        for it in &out.items {
                            item_ui(ui, it, false);
                        }
                    }
                });
                crate::theme::column_line(ui, line);
            });
            ui.label(RichText::new(tx.t("cost.hint")).color(crate::theme::MUTED));
            close = crate::pagelook::footer(ui, &tx.t("dlg.close"), "", false, |ui| {
                csv = crate::pagelook::button_w(ui, &tx.t("cost.csv"), crate::pagelook::Tone::Plain, true, 100.0).clicked();
                copy = crate::pagelook::button_w(ui, &tx.t("cost.copy"), crate::pagelook::Tone::Plain, true, 100.0).clicked();
            })
            .0;
        });
        if copy {
            if let Some(out) = &w.out {
                ctx.copy_text(out.text.clone());
                self.log(self.tx.t("cost.copied"));
            }
        }
        if csv {
            if let Some(out) = &w.out {
                let text = csv_text(&self.tx, &out.csv);
                let d = crate::filedlg::FileDialog::new().set_title(self.tx.t("cost.csv")).add_filter("CSV", &["csv"]).set_file_name(self.tx.t("cost.csvFile"));
                if let Some(p) = d.save_file() {
                    let m = match std::fs::write(&p, text.as_bytes()) {
                        Ok(()) => self.tx.tv("cost.csvSaved", &[("p", p.display().to_string())]),
                        Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
                    };
                    self.log(m);
                }
            }
        }
        if open && !close {
            self.jw.cost = Some(w);
        }
    }
}

fn item_ui(ui: &mut egui::Ui, it: &Item, green: bool) {
    match it {
        Item::Hr => {
            ui.separator();
        }
        Item::Green(rows) => {
            for r in rows {
                item_ui(ui, r, true);
            }
        }
        Item::Row { k, v, s } => {
            ui.horizontal(|ui| {
                let col = if green { crate::theme::SUCCESS } else { crate::theme::TEXT };
                let t = |x: &str| if *s { RichText::new(x).strong().color(col) } else { RichText::new(x).color(col) };
                ui.label(t(k));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(t(v)));
            });
        }
    }
}

/// Felder links (gleiche Gruppen, Grenzen und Hinweise wie cost.rs)
fn fields(ui: &mut egui::Ui, tx: &Texts, w: &mut CostWin, cur: &str) {
    let num = |ui: &mut egui::Ui, label: &str, tip: &str, v: &mut String, unit: String| {
        ui.horizontal(|ui| {
            let l = ui.label(tx.t(label));
            if !tip.is_empty() {
                l.on_hover_text(tx.t(tip));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(unit).color(crate::theme::MUTED));
                let r = ui.add(crate::theme::line(v).desired_width(70.0));
                crate::calcnum::leave(v, &r);
            });
        });
    };
    let head = |ui: &mut egui::Ui, k: &str| {
        crate::theme::section(ui, &tx.t(k));
    };
    head(ui, "cost.gMachine");
    num(ui, "cost.machineRate", "cost.machineRateTip", &mut w.f.nums[0], format!("{cur}/h"));
    head(ui, "cost.gMaterial");
    ui.horizontal(|ui| {
        ui.label(tx.t("cost.matList")).on_hover_text(tx.t("cost.matListTip"));
        let shown = if w.f.mat.is_empty() { tx.t("cost.matManual") } else { w.f.mat.clone() };
        let mut pick: Option<String> = None;
        crate::controls::combo("cost-mat").selected_text(shown).width(160.0).show_ui(ui, |ui| {
            if ui.selectable_label(w.f.mat.is_empty(), tx.t("cost.matManual")).clicked() {
                pick = Some(String::new());
            }
            for (n, _) in &w.prices {
                if ui.selectable_label(w.f.mat == *n, n).clicked() {
                    pick = Some(n.clone());
                }
            }
        });
        if let Some(v) = pick {
            if let Some((_, p)) = w.prices.iter().find(|(n, _)| *n == v) {
                w.f.nums[1] = js_num(*p);
            }
            w.f.mat = v;
        }
    });
    let before = w.f.nums[1].clone();
    num(ui, "cost.matPrice", "cost.matPriceTip", &mut w.f.nums[1], format!("{cur}/m²"));
    // Preis eines gewählten Eintrags ändern = Eintrag ändern
    if w.f.nums[1] != before && !w.f.mat.is_empty() {
        let v = typed(&w.f.nums[1]);
        if let Some(x) = w.prices.iter_mut().find(|(n, _)| *n == w.f.mat) {
            if v.is_finite() && v >= 0.0 {
                x.1 = v;
            }
        }
    }
    if w.f.mat.is_empty() {
        ui.horizontal(|ui| {
            ui.add(crate::theme::line(&mut w.f.mat_name).char_limit(60).hint_text(tx.t("cost.matNamePh")).desired_width(240.0));
            if ui.button("+").on_hover_text(tx.t("cost.matAddTip")).clicked() {
                if let Some(name) = add_price(&mut w.prices, &w.f.mat_name, &w.f.nums[1]) {
                    w.f.mat = name;
                }
            }
        });
    } else if ui.button(tx.t("cost.matDel")).clicked() {
        let sel = std::mem::take(&mut w.f.mat);
        w.prices.retain(|(n, _)| *n != sel);
    }
    ui.horizontal(|ui| {
        ui.label(tx.t("cost.matArea"));
        let sheet = tx.tv("cost.area.sheet", &[("w", js_num(js_round(w.sheet_wh.0))), ("h", js_num(js_round(w.sheet_wh.1)))]);
        crate::controls::combo("cost-area").selected_text(if w.f.sheet { sheet.clone() } else { tx.t("cost.area.parts") }).show_ui(ui, |ui| {
            ui.selectable_value(&mut w.f.sheet, false, tx.t("cost.area.parts"));
            ui.selectable_value(&mut w.f.sheet, true, sheet);
        });
    });
    num(ui, "cost.waste", "cost.wasteTip", &mut w.f.nums[2], "%".into());
    head(ui, "cost.gLabor");
    num(ui, "cost.setupMin", "cost.setupTip", &mut w.f.nums[3], "min".into());
    num(ui, "cost.pieceMin", "cost.pieceTip", &mut w.f.nums[4], "min".into());
    num(ui, "cost.laborRate", "", &mut w.f.nums[5], format!("{cur}/h"));
    num(ui, "cost.extra", "cost.extraTip", &mut w.f.nums[6], cur.to_string());
    head(ui, "cost.gSale");
    num(ui, "cost.qty", "", &mut w.f.nums[7], tx.t("cost.pcs"));
    num(ui, "cost.markup", "cost.markupTip", &mut w.f.nums[8], "%".into());
    crate::controls::check(ui, &mut w.f.tiers_on, tx.t("cost.tiers")).on_hover_text(tx.t("cost.tiersTip"));
    if w.f.tiers_on {
        for i in 0..3 {
            ui.horizontal(|ui| {
                ui.label(tx.t("cost.tierFrom"));
                let r = ui.add(crate::theme::line(&mut w.f.tq[i]).desired_width(50.0));
                crate::calcnum::leave(&mut w.f.tq[i], &r);
                ui.label(RichText::new(tx.t("cost.pcs")).color(crate::theme::MUTED));
                let r = ui.add(crate::theme::line(&mut w.f.tm[i]).desired_width(44.0));
                crate::calcnum::leave(&mut w.f.tm[i], &r);
                ui.label(RichText::new("%").color(crate::theme::MUTED));
            });
        }
    }
    ui.horizontal(|ui| {
        ui.label(tx.t("cost.currency"));
        ui.add(crate::theme::line(&mut w.f.cur).char_limit(4).desired_width(50.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_like_to_locale_string() {
        let two = |v: f64, l: &str| loc(v, l, None);
        assert_eq!(two(1234567.891, "de"), "1.234.567,89");
        assert_eq!(two(1234.5, "en"), "1,234.50");
        assert_eq!(two(1234.5, "es"), "1234,50");
        assert_eq!(two(12345.0, "es"), "12.345,00");
        assert_eq!(two(1234567.5, "fr"), "1\u{202f}234\u{202f}567,50");
        assert_eq!(two(1234.5, "pl"), "1234,50");
        assert_eq!(two(1234.5, "cs"), "1\u{a0}234,50");
        assert_eq!(two(1234.5, "pt"), "1.234,50");
        assert_eq!(two(1234.5, "tr"), "1.234,50");
        assert_eq!(two(-5.678, "it"), "-5,68");
        assert_eq!(two(1.005, "en"), "1.01");
        assert_eq!(two(0.125, "en"), "0.13");
        assert_eq!(two(-0.001, "en"), "-0.00");
        assert_eq!(two(0.0, "en"), "0.00");
        assert_eq!(two(999.999, "de"), "1.000,00");
        let s3 = |v: f64, l: &str| loc(v, l, Some(3));
        assert_eq!(s3(0.0123456, "de"), "0,0123");
        assert_eq!(s3(12345.6, "en"), "12,300");
        assert_eq!(s3(999.95, "de"), "1.000");
        assert_eq!(s3(0.0005, "en"), "0.0005");
        assert_eq!(s3(0.0, "en"), "0");
        assert_eq!(s3(0.1, "en"), "0.1");
    }

    #[test]
    fn stored_values_are_checked() {
        let o = load(Some(r#"{"machineRate":-1,"qty":2.6,"currency":"  CHF$$ ","prices":[{"name":"  Pappel ","price":3},{"name":"","price":1},{"name":"x","price":-1}],"matName":"Pappel","tiers":[{"qty":5.4,"markup":"x"}]}"#));
        assert_eq!(o.nums[0], 3.0);
        assert_eq!(o.nums[7], 3.0);
        assert_eq!(o.currency, "CHF$");
        assert_eq!(o.prices, vec![("Pappel".to_string(), 3.0)]);
        assert_eq!(o.mat_name, "Pappel");
        assert_eq!(o.tiers, [(5.0, 25.0), (50.0, 20.0), (100.0, 15.0)]);
        assert_eq!(load(Some("null")), CostO::def());
        assert_eq!(load(Some("{broken")), CostO::def());
        let mut p = vec![("b".to_string(), 1.0)];
        assert_eq!(add_price(&mut p, " A ", "2"), Some("A".into()));
        assert_eq!(add_price(&mut p, "B", "x"), Some("b".into()));
        assert_eq!(p, vec![("A".to_string(), 2.0), ("b".to_string(), 0.0)]);
        assert_eq!(add_price(&mut p, "  ", "2"), None);
        assert_eq!(add_price(&mut p, "a", "12,75"), Some("A".into()));
        assert_eq!(p[0].1, 12.75);
    }
}
