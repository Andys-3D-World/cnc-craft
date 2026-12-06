//! MATERIAL-TESTRASTER ALS RUST-FENSTER (Generatoren → Materialtest, Laser) – vorher das Fenster in
//! src/editor/materialTest.ts (gleiche Kennungen, Klassen, Vorschau, gemerkte Werte).
//! Hier: gemerkte Werte prüfen, Felder, Prüfung der Grenzen, die Vorschau (Raster aus testcard.rs) und der Hinweis.
//! Einfügen (Ebenen anlegen, Felder mit ihren Werten, Beschriftung) macht wie vorher insertTest im Fenster, das Raster
//! dafür rechnet Rust (material_test_check). Nichts geht an die Maschine.
use crate::dlg;
use crate::fixw::{fixed, get, js_str, obj, Host};
use crate::testcard::{layout_test, step, MatOpts};
use js_sys::{JsString, JSON};
use leptos::html::{Input, Select};
use leptos::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEY: &str = "cnc_craft_material_test";

/// MaterialTestOptions; mode/row_var so, wie sie gespeichert waren (auch unbekannte Werte)
#[derive(Clone)]
struct Mt {
    mode: String,
    row_var: String,
    n: [f64; 14], // cols pMin pMax rows rMin rMax speed interval passes cell gap textH labelPower labelSpeed
    labels: bool,
}
const NUM_KEYS: [&str; 14] =
    ["cols", "pMin", "pMax", "rows", "rMin", "rMax", "speed", "interval", "passes", "cell", "gap", "textH", "labelPower", "labelSpeed"];
const COLS: usize = 0;
const PMIN: usize = 1;
const PMAX: usize = 2;
const ROWS: usize = 3;
const RMIN: usize = 4;
const RMAX: usize = 5;
const SPEED: usize = 6;
const INTERVAL: usize = 7;
const PASSES: usize = 8;
const CELL: usize = 9;
const GAP: usize = 10;
const TEXTH: usize = 11;
const LPOWER: usize = 12;
const LSPEED: usize = 13;
const DEF_N: [f64; 14] = [10.0, 10.0, 100.0, 8.0, 1000.0, 6000.0, 3000.0, 0.1, 1.0, 10.0, 2.0, 3.0, 20.0, 2000.0];

impl Mt {
    fn def() -> Mt {
        Mt { mode: "fill".into(), row_var: "speed".into(), n: DEF_N, labels: true }
    }
    fn js(&self) -> JsValue {
        let mut kv: Vec<(&str, JsValue)> = vec![("mode", self.mode.clone().into()), ("rowVar", self.row_var.clone().into())];
        // Reihenfolge wie im Fenster vorher
        for i in [COLS, PMIN, PMAX, ROWS, RMIN, RMAX, SPEED, INTERVAL, PASSES, CELL, GAP] {
            kv.push((NUM_KEYS[i], self.n[i].into()));
        }
        kv.push(("labels", self.labels.into()));
        for i in [TEXTH, LPOWER, LSPEED] {
            kv.push((NUM_KEYS[i], self.n[i].into()));
        }
        obj(&kv)
    }
}

/// `{ ...DEF, ...matchDefaults(DEF, raw) }`
fn load(raw: &JsValue) -> Mt {
    let mut o = Mt::def();
    if !raw.is_truthy() || !raw.is_object() {
        return o;
    }
    let s = |k: &str| {
        let v = get(raw, k);
        v.is_string().then(|| String::from(JsString::from(v).slice(0, 4000)))
    };
    if let Some(v) = s("mode") {
        o.mode = v;
    }
    if let Some(v) = s("rowVar") {
        o.row_var = v;
    }
    for (i, k) in NUM_KEYS.iter().enumerate() {
        if let Some(v) = get(raw, k).as_f64().filter(|v| v.is_finite()) {
            o.n[i] = v;
        }
    }
    if let Some(b) = get(raw, "labels").as_bool() {
        o.labels = b;
    }
    o
}

fn valid(o: &Mt) -> bool {
    let n = &o.n;
    let ok = |i: usize, lo: f64, hi: f64| n[i].is_finite() && n[i] >= lo && n[i] <= hi;
    ok(COLS, 1.0, 30.0)
        && ok(ROWS, 1.0, 30.0)
        && ok(PMIN, 0.0, 100.0)
        && ok(PMAX, 0.0, 100.0)
        && ok(CELL, 1.0, 200.0)
        && ok(GAP, 0.0, 100.0)
        && ok(PASSES, 1.0, 100.0)
        && ok(TEXTH, 0.5, 50.0)
        && ok(LPOWER, 0.0, 100.0)
        && ok(LSPEED, 1.0, 100000.0)
        && if o.row_var == "speed" {
            ok(RMIN, 1.0, 100000.0) && ok(RMAX, 1.0, 100000.0) && ok(INTERVAL, 0.01, 10.0)
        } else {
            ok(RMIN, 0.01, 10.0) && ok(RMAX, 0.01, 10.0) && ok(SPEED, 1.0, 100000.0)
        }
}

/// Math.round wie im Fenster (x.5 nach oben)
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Generatoren → Materialtest. host: { t, log, done, isLaser, loadSettings, saveSettings, insertTest }
#[wasm_bindgen]
pub fn material_test_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let raw = h.call("loadSettings", &[KEY.into()]).as_string().filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    let o = JSON::parse(&raw).map(|v| load(&v)).unwrap_or_else(|_| Mt::def());
    let laser = h.call("isLaser", &[]).is_truthy();

    let (mode_in, rowvar_in) = (NodeRef::<Select>::new(), NodeRef::<Select>::new());
    let inputs: [NodeRef<Input>; 14] = std::array::from_fn(|_| NodeRef::new());
    let labels_in = NodeRef::<Input>::new();
    let last_row_var = Rc::new(RefCell::new(o.row_var.clone()));
    let (fill, set_fill) = signal(true);
    let (row_speed, set_row_speed) = signal(true);
    let (labs, set_labs) = signal(o.labels);
    let (vb, set_vb) = signal("0 0 100 100".to_string());
    let (svg, set_svg) = signal(String::new());
    let (info, set_info) = signal(String::new());
    let (off, set_off) = signal(false);

    let read = move || -> Mt {
        let n = |i: usize| js_sys::parse_float(&inputs[i].get_untracked().map(|e| e.value()).unwrap_or_default());
        let mode = if mode_in.get_untracked().map(|e| e.value()).as_deref() == Some("line") { "line" } else { "fill" };
        let row_var = if mode == "fill" && rowvar_in.get_untracked().map(|e| e.value()).as_deref() == Some("interval") {
            "interval"
        } else {
            "speed"
        };
        let mut v: [f64; 14] = std::array::from_fn(n);
        for i in [COLS, ROWS, PASSES] {
            v[i] = js_round(v[i]);
        }
        Mt {
            mode: mode.into(),
            row_var: row_var.into(),
            n: v,
            labels: labels_in.get_untracked().map(|e| e.checked()).unwrap_or(false),
        }
    };
    let h2 = h.clone();
    let preview = move || {
        let mut m = read();
        // Zeilen-Größe gewechselt: passende Standardwerte (mm/min <-> mm)
        if m.row_var != *last_row_var.borrow() {
            let d = if m.row_var == "speed" { ["1000", "6000"] } else { ["0.05", "0.3"] };
            if let (Some(a), Some(b)) = (inputs[RMIN].get_untracked(), inputs[RMAX].get_untracked()) {
                a.set_value(d[0]);
                b.set_value(d[1]);
            }
            *last_row_var.borrow_mut() = m.row_var.clone();
            m = read();
        }
        set_fill.set(m.mode == "fill");
        set_row_speed.set(m.row_var == "speed");
        set_labs.set(m.labels);
        let ok = valid(&m);
        set_off.set(!ok);
        if !ok {
            set_svg.set(String::new());
            set_info.set(h2.t("mt.invalid"));
            return;
        }
        let n = &m.n;
        let (cells, labels, w, hh) = layout_test(&MatOpts {
            fill: m.mode == "fill",
            row_speed: m.row_var == "speed",
            cols: n[COLS],
            pmin: n[PMIN],
            pmax: n[PMAX],
            rows: n[ROWS],
            rmin: n[RMIN],
            rmax: n[RMAX],
            speed: n[SPEED],
            interval: n[INTERVAL],
            cell: n[CELL],
            gap: n[GAP],
            text_h: n[TEXTH],
        });
        let (lm, tm) = if m.labels { (n[TEXTH] * 4.5, n[TEXTH] * 4.0) } else { (0.0, 0.0) };
        set_vb.set(format!("{} {} {} {}", js_str(-lm - 1.0), js_str(-tm - 1.0), js_str(w + lm + 2.0), js_str(hh + tm + 2.0)));
        let sy = |y: f64| hh - y;
        let (cell, fs) = (n[CELL], n[TEXTH]);
        let mut s = String::new();
        for c in &cells {
            let a = fixed(0.1 + 0.85 * c.power / 100.0, 2);
            let (x, y, cw) = (js_str(c.x), js_str(sy(c.y + cell)), js_str(cell));
            if m.mode == "fill" {
                s += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"{cw}\" height=\"{cw}\" fill=\"#8a5a2b\" fill-opacity=\"{a}\" stroke=\"#555\" stroke-width=\"0.2\"/>");
            } else {
                let sw = js_str((cell / 15.0).max(0.3));
                s += &format!("<rect x=\"{x}\" y=\"{y}\" width=\"{cw}\" height=\"{cw}\" fill=\"none\" stroke=\"#8a5a2b\" stroke-opacity=\"{a}\" stroke-width=\"{sw}\"/>");
            }
        }
        if m.labels {
            for lb in &labels {
                let rot = lb.rot == Some(true);
                let anchor = if rot {
                    "start"
                } else {
                    match lb.align {
                        "right" => "end",
                        "center" => "middle",
                        _ => "start",
                    }
                };
                let tr = if rot { format!(" transform=\"rotate(-90 {} {})\"", js_str(lb.x + fs * 0.35), js_str(sy(lb.y))) } else { String::new() };
                let x = if rot { lb.x + fs * 0.35 } else { lb.x };
                let text: String = lb.text.chars().filter(|c| *c != '<' && *c != '&').collect();
                s += &format!(
                    "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"currentColor\" text-anchor=\"{anchor}\"{tr}>{text}</text>",
                    js_str(x),
                    js_str(sy(lb.y)),
                    js_str(fs)
                );
            }
        }
        set_svg.set(s);
        let pitch = n[CELL] + n[GAP];
        set_info.set(h2.tv(
            "mt.info",
            &[
                ("n", (cells.len() as f64).into()),
                ("w", fixed(w + lm, 0).into()),
                ("h", fixed(hh + tm, 0).into()),
                ("dp", (step(n[PMIN], n[PMAX], 1.0, n[COLS], 1) - n[PMIN]).into()),
                ("pitch", fixed(pitch, 1).into()),
            ],
        ));
    };
    let preview = StoredValue::new_local(Rc::new(preview) as Rc<dyn Fn()>);
    let close = StoredValue::new_local(Rc::new(dlg::close) as Rc<dyn Fn()>);
    let h3 = h.clone();
    let ok = move || {
        let m = read();
        if !valid(&m) {
            return;
        }
        let mj = m.js();
        h3.call("saveSettings", &[KEY.into(), mj.clone()]);
        close.with_value(|c| c());
        let h = h3.clone();
        spawn_local(async move {
            let p = h.call("insertTest", &[mj]);
            match JsFuture::from(js_sys::Promise::resolve(&p)).await {
                Ok(n) => h.log(&h.tv("mt.done", &[("n", n)])),
                Err(e) => {
                    // String(e): bei einem Error „Error: …“
                    let s = e
                        .dyn_ref::<js_sys::Error>()
                        .map(|er| String::from(er.to_string()))
                        .or_else(|| e.as_string())
                        .unwrap_or_default();
                    h.log(&h.t(if s.contains("Rust") { "mt.noRust" } else { "mt.fontError" }));
                }
            }
            h.call("done", &[]);
        });
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);

    let hv = h.clone();
    let o2 = o.clone();
    dlg::open(move || {
        let h = hv;
        let t = |k: &str| h.t(k);
        let pv = move |_| preview.with_value(|p| p());
        let unit_txt = move || if row_speed.get() { "mm/min" } else { "mm" };
        // Zahlenfeld; show = wann die Zeile zu sehen ist
        let numrow = |i: usize, id: &'static str, key: &str, step: &'static str, unit: AnyView, data: Option<(&'static str, Signal<bool>)>| {
            let shown = data.map(|(_, s)| s);
            let (df, di, ds, dl) = match data.map(|(k, _)| k) {
                Some("iv") => (None, Some("1"), None, None),
                Some("sp") => (None, None, Some("1"), None),
                Some("lab") => (None, None, None, Some("1")),
                _ => (None::<&str>, None::<&str>, None::<&str>, None::<&str>),
            };
            let _ = df;
            view! {
                <label class="dlg-row" data-iv=di data-sp=ds data-lab=dl
                    style:display=move || if shown.map(|s| s.get()).unwrap_or(true) { "" } else { "none" }><span>{t(key)}</span>
                    <span class="dlg-num"><input id=id type="number" value=js_str(o2.n[i]) step=step node_ref=inputs[i] on:input=pv/><em>{unit}</em></span></label>
            }
        };
        let iv_on = Signal::derive(move || !row_speed.get());
        let sp_on = Signal::derive(move || fill.get() && row_speed.get());
        let lab_on = Signal::derive(move || labs.get());
        let plain = |s: &'static str| view! { {s} }.into_any();
        let rows = (
            numrow(COLS, "mt-cols", "mt.cols", "1", plain(""), None),
            numrow(PMIN, "mt-pmin", "mt.pMin", "1", plain("%"), None),
            numrow(PMAX, "mt-pmax", "mt.pMax", "1", plain("%"), None),
            numrow(ROWS, "mt-rows", "mt.rows", "1", plain(""), None),
            numrow(RMIN, "mt-rmin", "mt.rMin", "any", view! { <span id="mt-u1">{unit_txt}</span> }.into_any(), None),
            numrow(RMAX, "mt-rmax", "mt.rMax", "any", view! { <span id="mt-u2">{unit_txt}</span> }.into_any(), None),
            numrow(SPEED, "mt-speed", "laser.speed", "100", plain("mm/min"), Some(("iv", iv_on))),
            numrow(INTERVAL, "mt-interval", "laser.interval", "0.01", plain("mm"), Some(("sp", sp_on))),
            numrow(PASSES, "mt-passes", "laser.passes", "1", plain("×"), None),
            numrow(CELL, "mt-cell", "mt.cell", "1", plain("mm"), None),
            numrow(GAP, "mt-gap", "mt.gap", "0.5", plain("mm"), None),
        );
        let lab_rows = (
            numrow(TEXTH, "mt-texth", "mt.textH", "0.5", plain("mm"), Some(("lab", lab_on))),
            numrow(LPOWER, "mt-lpower", "mt.labelPower", "1", plain("%"), Some(("lab", lab_on))),
            numrow(LSPEED, "mt-lspeed", "mt.labelSpeed", "100", plain("mm/min"), Some(("lab", lab_on))),
        );
        let not_laser = (!laser).then(|| view! { <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{t("mt.notLaser")}</div> });
        view! {
            <div id="mt-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { close.with_value(|c| c()); }
                    if ev.key() == "Enter" { ok.with_value(|f| f()); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close.with_value(|c| c()); } }>
                <div class="dlg-box" role="dialog" style="width:600px;">
                    <h3>"🧪 "{t("mt.title")}</h3>
                    <div class="dlg-hint">{t("mt.desc")}</div>
                    {not_laser}
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="dlg-row"><span>{t("mt.mode")}</span>
                                <select id="mt-mode" style="width:150px;" node_ref=mode_in on:input=pv>
                                    <option value="fill">{t("laser.mode.fill")}</option>
                                    <option value="line">{t("laser.mode.line")}</option>
                                </select></label>
                            <label class="dlg-row" data-fill="1" style:display=move || if fill.get() { "" } else { "none" }><span>{t("mt.rowVar")}</span>
                                <select id="mt-rowvar" style="width:150px;" node_ref=rowvar_in on:input=pv>
                                    <option value="speed">{t("laser.speed")}</option>
                                    <option value="interval">{t("laser.interval")}</option>
                                </select></label>
                            {rows}
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("mt.labels")}</span>
                                <input id="mt-labels" type="checkbox" checked=o2.labels style="width:auto;" node_ref=labels_in on:input=pv/></label>
                            {lab_rows}
                        </div>
                        <div class="box-prev"><svg id="mt-svg" viewBox=move || vb.get() inner_html=move || svg.get()></svg>
                            <div id="mt-info" class="dlg-hint">{move || info.get()}</div></div>
                    </div>
                    <div class="dlg-hint">{t("mt.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="mt-cancel" class="btn-secondary" on:click=move |_| close.with_value(|c| c())>{t("dlg.cancel")}</button>
                        <button id="mt-ok" class="btn-primary" prop:disabled=move || off.get() on:click=move |_| ok.with_value(|f| f())>"✔ "{t("mt.create")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    if let Some(e) = mode_in.get_untracked() {
        e.set_value(&o.mode);
    }
    if let Some(e) = rowvar_in.get_untracked() {
        e.set_value(&o.row_var);
    }
    preview.with_value(|p| p());
    Ok(())
}
