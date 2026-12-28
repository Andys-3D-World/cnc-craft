//! SERIENNUMMERN / VARIABLER TEXT im Probestück (Extras → „Seriennummern / CSV“) – Fenster wie src-ui/serialw.rs,
//! Kopien wie src-ui/serialrun.rs. Die Auswahl ist die Vorlage: Texte (textData) und QR-/Strichcodes (qrData) dürfen
//! Platzhalter enthalten ({n}, {Spalte}, {1} …). Lesen der CSV, Platzhalter und Werte: core/src/serialtext.rs (unverändert
//! eingebunden). Texte werden mit ihrer Schrift neu gezeichnet (fontlib.rs), Codes mit qrencode.rs/barcode.rs.
//! Nur Formen, nichts an der Maschine. Werte gemerkt unter `cnc_craft_serial` (nur im Probestück gespeichert).
use crate::jsmath::{js_num, js_round};
use crate::serialtext::{fill_in, names, parse_csv, vars_for, Csv};
use crate::shapes::{group_bounds, translate_shape, Pt};
use crate::texts::Texts;
use crate::textshape::{self, TextParams};
use crate::theme;
use eframe::egui::{self, RichText};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const KEY: &str = "cnc_craft_serial";
const MAX_COPIES: f64 = 500.0;
const KEEP: [&str; 4] = ["laserLayerId", "toolId", "plasmaCutId", "millingDepth"];
const MM: f64 = crate::project::MM_TO_PX;
/// Höhe eines Strichcodes ohne Angabe (DEF_HEIGHT in qrshapes.rs)
const DEF_HEIGHT: f64 = 15.0;
const FIELDS: [(&str, &str, &str); 6] =
    [("start", "ser.start", "1"), ("step", "ser.step", "1"), ("digits", "ser.digits", "3"), ("count", "ser.count", "10"), ("cols", "ser.cols", "5"), ("gap", "ser.gap", "5")];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    pub start: f64,
    pub step: f64,
    pub digits: f64,
    pub count: f64,
    pub cols: f64,
    pub gap: f64,
}

impl Opts {
    pub fn json(&self) -> String {
        format!(
            "{{\"start\":{},\"step\":{},\"digits\":{},\"count\":{},\"cols\":{},\"gap\":{}}}",
            js_num(self.start),
            js_num(self.step),
            js_num(self.digits),
            js_num(self.count),
            js_num(self.cols),
            js_num(self.gap)
        )
    }
}

/// gespeicherte Werte über die Vorgaben (`{ ...DEF, ...JSON.parse(…) }`), angezeigt wie `String(v)`
pub fn stored(raw: Option<&str>) -> Vec<String> {
    let saved: Option<Map<String, Value>> = raw.filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str::<Value>(r).ok()).and_then(|v| v.as_object().cloned());
    FIELDS
        .iter()
        .map(|(k, _, d)| match saved.as_ref().and_then(|m| m.get(*k)) {
            Some(Value::Number(n)) => n.as_f64().map(js_num).unwrap_or_else(|| d.to_string()),
            Some(Value::String(s)) => s.clone(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Null) => "null".to_string(),
            _ => d.to_string(),
        })
        .collect()
}

/// `parseFloat(v)`, sonst Vorgabe
fn num(v: &str, d: f64) -> f64 {
    let x = crate::rpanel::parse_float(v);
    if x.is_finite() {
        x
    } else {
        d
    }
}

/// read() des Fensters: gerundet und begrenzt
pub fn read(f: &[String]) -> Opts {
    let v = |i: usize, d: f64| num(&f[i], d);
    Opts {
        start: js_round(v(0, 1.0)),
        step: js_round(v(1, 1.0)),
        digits: js_round(v(2, 0.0)).min(12.0).max(0.0),
        count: js_round(v(3, 1.0)).min(MAX_COPIES).max(1.0),
        cols: js_round(v(4, 1.0)).min(100.0).max(1.0),
        gap: v(5, 0.0).max(0.0),
    }
}

/// Texte bzw. Code-Inhalte der Auswahl (Reihenfolge der Auswahl) – ser_open in serialrun.rs
pub fn template_texts(sel: &[Value]) -> Vec<String> {
    sel.iter()
        .filter_map(|s| {
            let a = s.get("textData").filter(|d| !d.is_null()).and_then(|d| d.get("text")).filter(|v| !v.is_null());
            let v = a.or_else(|| s.get("qrData").filter(|d| !d.is_null()).and_then(|d| d.get("text")));
            v.and_then(|v| v.as_str()).map(String::from)
        })
        .collect()
}

/// Anzahl der Kopien: mit CSV die Zeilen (höchstens 500), sonst „Anzahl“
pub fn total(o: &Opts, csv: Option<&Csv>) -> f64 {
    csv.map(|c| (c.rows.len() as f64).min(MAX_COPIES)).unwrap_or(o.count)
}

/// Vorschau-Text wie preview() in serialw.rs
pub fn preview(o: &Opts, csv: Option<&Csv>, texts: &[String], ph: &[String], tx: &Texts) -> String {
    let n = total(o, csv);
    let ni = n as i64;
    let mut idx: Vec<i64> = Vec::new();
    for i in [0, 1, ni - 1] {
        if i >= 0 && i < ni && !idx.contains(&i) {
            idx.push(i);
        }
    }
    let mut lines: Vec<String> = idx
        .iter()
        .map(|&i| {
            let (header, row) = match csv {
                Some(c) => (c.header.clone(), c.rows.get(i as usize).cloned()),
                None => (Vec::new(), None),
            };
            let vars = vars_for(i as f64, o.start, o.step, o.digits as usize, &header, row.as_deref());
            let ex: Vec<String> = texts.iter().map(|x| fill_in(x, &vars).replace('\n', " ⏎ ")).collect();
            format!("{}: {}", i + 1, ex.join("  |  "))
        })
        .collect();
    if n > 3.0 {
        lines.insert(2, "…".into());
    }
    let missing: Vec<String> = match csv {
        Some(c) => ph
            .iter()
            .filter(|p| p.as_str() != "n" && !c.header.iter().any(|h| h.to_lowercase() == p.to_lowercase()) && !(!p.is_empty() && p.chars().all(|x| x.is_ascii_digit())))
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    let mut s = format!("{}\n{}", tx.tv("ser.total", &[("n", js_num(n))]), lines.join("\n"));
    if !missing.is_empty() {
        s.push_str(&format!("\n⚠ {}", tx.tv("ser.missing", &[("list", missing.join(", "))])));
    }
    s
}

// ------------------------------------------------------------------ Kopien (serialrun.rs)

/// Vorlage zerlegen: Texte und Codes (je Gruppe + Inhalt) und übrige Formen
fn units(sel: &[Value]) -> (Vec<Vec<Value>>, Vec<Vec<Value>>, Vec<Value>) {
    fn put(list: &mut Vec<(String, Vec<Value>)>, k: String, s: &Value) {
        match list.iter().position(|e| e.0 == k) {
            Some(i) => list[i].1.push(s.clone()),
            None => list.push((k, vec![s.clone()])),
        }
    }
    let (mut texts, mut qrs, mut others) = (Vec::new(), Vec::new(), Vec::new());
    let truthy = |v: Option<&Value>| crate::shapes::truthy(v);
    for s in sel {
        let base = if truthy(s.get("groupId")) { &s["groupId"] } else { &s["id"] };
        let base = base.as_str().map(String::from).unwrap_or_else(|| base.to_string());
        if truthy(s.get("textData")) {
            put(&mut texts, format!("{base}{}", s["textData"]), s);
        } else if truthy(s.get("qrData")) {
            put(&mut qrs, format!("{base}{}", s["qrData"]), s);
        } else {
            others.push(s.clone());
        }
    }
    (texts.into_iter().map(|e| e.1).collect(), qrs.into_iter().map(|e| e.1).collect(), others)
}

/// `{ ...data, text }`
fn with_text(data: &Value, text: String) -> Value {
    let mut o = data.as_object().cloned().unwrap_or_default();
    o.insert("text".into(), Value::String(text));
    Value::Object(o)
}

/// `{ ...keepProps(s), groupId }` auf die neuen Formen legen
fn keep_props(made: &mut [Value], from: &Value, gid: Option<&str>) {
    for s in made.iter_mut() {
        let Some(o) = s.as_object_mut() else { continue };
        for k in KEEP {
            if let Some(v) = from.get(k) {
                o.insert(k.into(), v.clone());
            }
        }
        match gid {
            Some(g) => o.insert("groupId".into(), g.into()),
            None => o.remove("groupId"),
        };
    }
}

/// Formen eines QR- oder Strichcodes (code_shapes in qrshapes.rs), linke untere Ecke bei (x0, y0); None = passt nicht
pub fn code_shapes(d: &Value, x0: f64, y0: f64, gid: &str, seed: &mut u64) -> Option<Vec<Value>> {
    let kind = d.get("kind").and_then(Value::as_str).unwrap_or("qr");
    let bars = crate::gens::qr::is_bars(kind);
    let n = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let text = d.get("text").and_then(Value::as_str).unwrap_or("");
    let props = |s: &mut Value, source: &str| {
        if let Some(o) = s.as_object_mut() {
            o.insert("groupId".into(), gid.into());
            o.insert("qrData".into(), d.clone());
            o.insert("source".into(), source.into());
        }
    };
    let mut out = Vec::new();
    if bars {
        let code = crate::barcode::parts(&json!({ "op": "bars", "kind": d["kind"], "text": text })).ok().map(|v| v["code"].clone()).filter(|v| !v.is_null())?;
        let m = (n(d, "size") / n(&code, "width")) * MM;
        let hh = if crate::shapes::truthy(d.get("height")) { n(d, "height") } else { DEF_HEIGHT };
        let h = hh.max(1.0) * MM;
        for k in code["bars"].as_array().into_iter().flatten() {
            let (kx, kw) = (n(k, "x"), n(k, "w"));
            let pts: Vec<Pt> = [(kx, 0.0), (kx + kw, 0.0), (kx + kw, 1.0), (kx, 1.0)].iter().map(|&(x, y)| Pt { x: x0 + x * m, y: y0 + y * h }).collect();
            let mut s = crate::edit::polyline(seed, &pts, true, "on-line");
            props(&mut s, "Barcode");
            out.push(s);
        }
        return Some(out);
    }
    let ecc = d.get("ecc").and_then(Value::as_str).unwrap_or("M");
    let (dots, _) = crate::gens::qr::dots(kind, text, ecc)?;
    let size = dots.len() as f64;
    let md = (n(d, "size") / size) * MM;
    for lp in crate::qrencode::qr_outlines(&dots) {
        let pts: Vec<Pt> = lp.iter().map(|q| Pt { x: x0 + q.x as f64 * md, y: y0 + (size - q.y as f64) * md }).collect();
        let mut s = crate::edit::polyline(seed, &pts, true, "on-line");
        props(&mut s, if kind == "datamatrix" { "Data Matrix" } else { "QR" });
        out.push(s);
    }
    Some(out)
}

/// Kopien bauen (make_copies in serialrun.rs). `trace` zeichnet einen Text (Einstellungen → Linien)
pub fn make_copies(
    sel: &[Value],
    o: &Opts,
    csv: Option<&Csv>,
    n: f64,
    seed: &mut u64,
    tx: &Texts,
    trace: &dyn Fn(&TextParams) -> Result<textshape::Traced, String>,
) -> Result<Vec<Value>, String> {
    let (texts, qrs, others) = units(sel);
    let mut copies: Vec<Vec<Value>> = Vec::new();
    let mut i = 0.0;
    while i < n {
        let (header, row) = match csv {
            Some(c) => (c.header.clone(), c.rows.get(i as usize).cloned()),
            None => (Vec::new(), None),
        };
        let vars = vars_for(i, o.start, o.step, o.digits as usize, &header, row.as_deref());
        // neue Gruppen je Kopie: gleiche alte Gruppe → gleiche neue
        let mut gids: Vec<(String, String)> = Vec::new();
        let mut gid = |old: Option<&Value>, seed: &mut u64| -> Option<String> {
            let old = old.filter(|v| crate::shapes::truthy(Some(v)))?;
            let key = old.as_str().map(String::from).unwrap_or_else(|| old.to_string());
            if let Some((_, v)) = gids.iter().find(|(k, _)| *k == key) {
                return Some(v.clone());
            }
            let head = key.split('-').next().unwrap_or("").to_string();
            let v = format!("{head}-{}", crate::edit::new_id(seed));
            gids.push((key, v.clone()));
            Some(v)
        };
        let mut made: Vec<Value> = Vec::new();
        for m in &texts {
            let Some(tb) = group_bounds(m) else { continue };
            let m0 = &m[0];
            let td = &m0["textData"];
            let p = with_text(td, fill_in(td.get("text").and_then(Value::as_str).unwrap_or(""), &vars));
            let params = TextParams::from_json(&p);
            let traced = trace(&params)?;
            if traced.loops.is_empty() {
                continue;
            }
            let mode = m0.get("millingMode").filter(|v| crate::shapes::truthy(Some(v))).and_then(Value::as_str);
            let mut s = textshape::text_shapes(&params, &traced, tb.min_x, tb.min_y, mode, seed);
            // textData wie übergeben (die App legt das Objekt `p` an die Formen)
            for x in s.iter_mut() {
                x["textData"] = p.clone();
            }
            let g = gid(m0.get("groupId"), seed);
            keep_props(&mut s, m0, g.as_deref());
            made.extend(s);
        }
        for m in &qrs {
            let Some(qb) = group_bounds(m) else { continue };
            let m0 = &m[0];
            let qd = &m0["qrData"];
            let d = with_text(qd, fill_in(qd.get("text").and_then(Value::as_str).unwrap_or(""), &vars));
            let g = gid(m0.get("groupId"), seed).unwrap_or_else(|| format!("qr-{}", crate::edit::new_id(seed)));
            let Some(mut s) = code_shapes(&d, qb.min_x, qb.min_y, &g, seed) else {
                return Err(tx.t("qr.tooLong"));
            };
            for x in s.iter_mut() {
                if let Some(o) = x.as_object_mut() {
                    for k in KEEP {
                        if let Some(v) = m0.get(k) {
                            o.insert(k.into(), v.clone());
                        }
                    }
                }
            }
            made.extend(s);
        }
        // Bezüge untereinander (Inseln, Abstände) zeigen auf die Kopie
        let map: HashMap<String, String> = others.iter().filter_map(|s| s.get("id")?.as_str()).map(|id| (id.to_string(), crate::edit::new_id(seed))).collect();
        for s in &others {
            let mut c = s.clone();
            if let Some(ob) = c.as_object_mut() {
                let id = ob.get("id").and_then(Value::as_str).and_then(|id| map.get(id)).cloned().unwrap_or_else(|| crate::edit::new_id(seed));
                ob.insert("id".into(), id.into());
                ob.remove("gen"); // Kopie ist kein Generator-Lauf mehr
            }
            crate::insertproj::point_to_copies(&mut c, &map);
            if let Some(g) = gid(s.get("groupId"), seed) {
                c["groupId"] = g.into();
            }
            made.push(c);
        }
        copies.push(made);
        i += 1.0;
    }
    // nach der größten Kopie im Raster verteilen: nach rechts, dann nach oben
    let (mut w, mut h) = (0.0f64, 0.0f64);
    for c in &copies {
        if let Some(b) = group_bounds(c) {
            w = w.max(b.max_x - b.min_x);
            h = h.max(b.max_y - b.min_y);
        }
    }
    let (cw, ch) = (w + o.gap * MM, h + o.gap * MM);
    let mut all = Vec::new();
    for (i, c) in copies.into_iter().enumerate() {
        let i = i as f64;
        let (dx, dy) = ((i % o.cols) * cw, (i / o.cols).floor() * ch);
        for mut s in c {
            if (dx != 0.0 && !dx.is_nan()) || (dy != 0.0 && !dy.is_nan()) {
                translate_shape(&mut s, dx, dy);
            }
            all.push(s);
        }
    }
    Ok(all)
}

// ------------------------------------------------------------------ Fenster

pub struct SerialWin {
    pub fields: Vec<String>,
    texts: Vec<String>,
    ph: Vec<String>,
    pub csv: Option<Csv>,
    csv_info: String,
    clear_shown: bool,
}

pub enum Act {
    None,
    Close,
    /// Kopien bauen: Werte, Anzahl
    Create(Opts, f64),
}

impl SerialWin {
    /// None = keine Vorlage mit Platzhalter (ser.needTemplate)
    pub fn new(sel: &[Value], saved: Option<&str>) -> Option<Self> {
        let texts = template_texts(sel);
        let ph = names(&texts.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        if sel.is_empty() || ph.is_empty() {
            return None;
        }
        let mut uniq: Vec<String> = Vec::new();
        for x in texts {
            if !uniq.contains(&x) {
                uniq.push(x);
            }
        }
        Some(SerialWin { fields: stored(saved), texts: uniq, ph, csv: None, csv_info: String::new(), clear_shown: false })
    }

    fn load_csv(&mut self, tx: &Texts) {
        let Some(path) = crate::filedlg::FileDialog::new().set_title(tx.t("ser.csvLoad")).add_filter("CSV", &["csv", "txt", "tsv"]).pick_file() else { return };
        match std::fs::read(&path) {
            Ok(b) => {
                let c = parse_csv(&String::from_utf8_lossy(&b));
                let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                self.csv_info = tx.tv("ser.csvInfo", &[("file", file), ("n", c.rows.len().to_string()), ("cols", c.header.join(", "))]);
                self.csv = Some(c);
                self.clear_shown = true;
            }
            Err(e) => {
                self.csv = None;
                self.csv_info = tx.tv("ser.csvError", &[("e", e.to_string())]);
            }
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let (mut open, mut act) = (true, Act::None);
        crate::theme::window(format!("#️⃣ {}", tx.t("ser.title"))).id(egui::Id::unique("serial-win")).open(&mut open).collapsible(false).resizable(false).default_width(520.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(tx.t("ser.desc")).color(theme::MUTED)).wrap());
            let found = tx.tv("ser.found", &[("list", self.ph.iter().map(|x| format!("{{{x}}}")).collect::<Vec<_>>().join(" "))]);
            ui.add(egui::Label::new(RichText::new(found).color(theme::MUTED)).wrap());
            ui.add_space(4.0);
            egui::Grid::new("ser-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                for (i, (_, key, _)) in FIELDS.iter().enumerate() {
                    if i == 3 && self.csv.is_some() {
                        continue; // mit CSV: „Anzahl“ ausgeblendet
                    }
                    if i == 4 {
                        ui.label(tx.t("ser.csv"));
                        ui.horizontal(|ui| {
                            if !self.csv_info.is_empty() {
                                ui.label(RichText::new(&self.csv_info).color(theme::MUTED));
                            }
                            if ui.button(format!("📄 {}", tx.t("ser.csvLoad"))).clicked() {
                                self.load_csv(tx);
                            }
                            if self.clear_shown && ui.button("✕").clicked() {
                                self.csv = None;
                                self.csv_info.clear();
                                self.clear_shown = false;
                            }
                        });
                        ui.end_row();
                    }
                    ui.label(tx.t(key));
                    ui.horizontal(|ui| {
                        let r = ui.add(crate::theme::line(&mut self.fields[i]).desired_width(90.0));
                        if r.lost_focus() {
                            self.fields[i] = crate::calcnum::resolve(&self.fields[i]);
                        }
                        if i == 5 {
                            ui.label("mm");
                        }
                    });
                    ui.end_row();
                }
            });
            let o = read(&self.fields);
            let text = preview(&o, self.csv.as_ref(), &self.texts, &self.ph, tx);
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(text).monospace().color(theme::MUTED)).wrap());
            });
            ui.add(egui::Label::new(RichText::new(tx.t("ser.hint")).color(theme::MUTED)).wrap());
            let n = total(&o, self.csv.as_ref());
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("ser.create")), n >= 1.0, |_| {});
            if c {
                act = Act::Close;
            }
            if k {
                act = Act::Create(o, n);
            }
        });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Act::Close;
        }
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textshape::{FontSrc, SINGLE_LINE_FONT};

    fn single(p: &TextParams) -> Result<textshape::Traced, String> {
        textshape::trace(FontSrc::SingleLine, p)
    }

    #[test]
    fn options_like_the_app() {
        assert_eq!(stored(None), vec!["1", "1", "3", "10", "5", "5"]);
        assert_eq!(stored(Some(r#"{"start":7,"gap":"2.5","cols":null}"#)), vec!["7", "1", "3", "10", "null", "2.5"]);
        let o = read(&["2.6".into(), "x".into(), "20".into(), "900".into(), "null".into(), "-1".into()]);
        assert_eq!(o, Opts { start: 3.0, step: 1.0, digits: 12.0, count: 500.0, cols: 1.0, gap: 0.0 });
        assert_eq!(o.json(), r#"{"start":3,"step":1,"digits":12,"count":500,"cols":1,"gap":0}"#);
        let tx = Texts::new("en");
        let o = Opts { start: 8.0, step: 2.0, digits: 3.0, count: 5.0, cols: 5.0, gap: 5.0 };
        let p = preview(&o, None, &["No. {n}".into()], &["n".into()], &tx);
        assert_eq!(p, "5 copies:\n1: No. 008\n2: No. 010\n…\n5: No. 016");
        let csv = parse_csv("name;city\nAnna;Berlin\n");
        let p = preview(&o, Some(&csv), &["{name} {zip}".into()], &["name".into(), "zip".into()], &tx);
        assert!(p.starts_with("1 copies:\n1: Anna {zip}\n⚠ "), "{p}");
    }

    #[test]
    fn copies_like_the_app() {
        let tx = Texts::new("en");
        let mut seed = 7u64;
        let p = TextParams { text: "No. {n}".into(), font: SINGLE_LINE_FONT.into(), height_mm: 10.0, ..TextParams::from_json(&json!({})) };
        let t = single(&p).unwrap();
        let mut tpl = textshape::text_shapes(&p, &t, 20.0, 40.0, None, &mut seed);
        for s in tpl.iter_mut() {
            s["toolId"] = json!("t1");
        }
        let frame = crate::edit::polyline(&mut seed, &[Pt { x: 0.0, y: 0.0 }, Pt { x: 300.0, y: 0.0 }, Pt { x: 300.0, y: 100.0 }], true, "outside");
        let mut sel = tpl.clone();
        sel.push(frame);
        assert_eq!(template_texts(&sel)[0], "No. {n}");
        let o = Opts { start: 1.0, step: 1.0, digits: 2.0, count: 3.0, cols: 2.0, gap: 5.0 };
        let all = make_copies(&sel, &o, None, 3.0, &mut seed, &tx, &single).unwrap();
        let texts: Vec<&Value> = all.iter().filter(|s| s.get("textData").is_some()).collect();
        let datas: Vec<String> = texts.iter().map(|s| s["textData"]["text"].as_str().unwrap().to_string()).collect();
        assert!(datas.contains(&"No. 01".to_string()) && datas.contains(&"No. 03".to_string()));
        assert!(texts.iter().all(|s| s["toolId"] == "t1" && s["groupId"].as_str().unwrap().starts_with("text-")));
        // Rahmen je Kopie, neue Kennungen, Raster: 2 nach rechts, dann nach oben
        let frames: Vec<&Value> = all.iter().filter(|s| s["millingMode"] == "outside").collect();
        assert_eq!(frames.len(), 3);
        let b: Vec<_> = frames.iter().map(|f| crate::shapes::shape_bounds(f).unwrap()).collect();
        let cw = 300.0 + 5.0 * MM;
        assert!((b[1].min_x - b[0].min_x - cw).abs() < 1e-9 && b[1].min_y == b[0].min_y);
        assert!(b[2].min_x == b[0].min_x && b[2].min_y > b[0].min_y);
        let ids: std::collections::BTreeSet<&str> = all.iter().map(|s| s["id"].as_str().unwrap()).collect();
        assert_eq!(ids.len(), all.len());
        // an island belongs to the pocket of its own copy
        let part = |id: &str| json!({ "id": id, "type": "rect", "x": 0, "y": 0, "w": 20, "h": 20 });
        let mut pocket = part("p");
        pocket["islandFor"] = json!(["i"]);
        let all = make_copies(&[pocket, part("i")], &o, None, 2.0, &mut seed, &tx, &single).unwrap();
        assert_eq!((&all[0]["islandFor"][0], &all[2]["islandFor"][0]), (&all[1]["id"], &all[3]["id"]));
        // QR mit Platzhalter
        let mut q = code_shapes(&json!({ "text": "ID {n}", "size": 20, "ecc": "M" }), 0.0, 0.0, "qr-x", &mut seed).unwrap();
        assert!(!q.is_empty() && q[0]["source"] == "QR" && q[0]["groupId"] == "qr-x");
        q.truncate(1);
        let all = make_copies(&q, &o, None, 2.0, &mut seed, &tx, &single).unwrap();
        assert!(all.iter().any(|s| s["qrData"]["text"] == "ID 02"));
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let t = Texts::new(l);
            for k in ["ser.title", "ser.desc", "ser.found", "ser.start", "ser.step", "ser.digits", "ser.count", "ser.csv", "ser.csvLoad", "ser.csvInfo", "ser.csvError", "ser.cols", "ser.gap", "ser.total", "ser.missing", "ser.hint", "ser.create", "ser.needTemplate", "ser.done", "ser.error", "qr.tooLong", "dlg.cancel"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
