//! SERIENNUMMERN / VARIABLER TEXT ALS RUST-FENSTER (Schalter „Rust“, Extras → Seriennummern / CSV). Gleiches Fenster wie
//! `openSerialDialog` in `src/editor/serial.ts` (Kennungen, Klassen): Rust liest die Einstellungen, sucht die Platzhalter,
//! liest die CSV, rechnet die Vorschau (`serialtext.rs`, dieselbe Rechnung wie bisher) und merkt sich die Werte. Das Fenster
//! (host) zeigt den Datei-Dialog, liest die Datei und baut am Ende die Kopien (Schrift nachzeichnen, QR-Codes).
//! Platzhalter, Dateinamen und CSV-Inhalte stammen vom Nutzer: nur als Text.
use crate::dlg::{self, Texts};
use crate::jsmath::{js_num, js_round};
use crate::serialtext::{fill_in, names, parse_csv, vars_for, Csv};
use js_sys::{Function, Promise, Reflect};
use leptos::html::Input;
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const SLOT: &str = "serial";
const KEY: &str = "cnc_craft_serial";
const MAX_COPIES: f64 = 500.0;

#[derive(Clone, Copy)]
struct Opts {
    start: f64,
    step: f64,
    digits: f64,
    count: f64,
    cols: f64,
    gap: f64,
}

impl Opts {
    fn json(&self) -> String {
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

fn call(host: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = Reflect::get(host, &name.into())?.dyn_into()?;
    f.apply(host, &args.iter().collect::<js_sys::Array>())
}

/// String(e) wie im Fenster
fn js_str(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        return s;
    }
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}

/// gespeicherte Werte über die Vorgaben legen (`{ ...DEF, ...JSON.parse(…) }`); angezeigt wie `String(v)`
fn stored() -> Vec<(&'static str, String)> {
    let def = [
        ("start", "1"),
        ("step", "1"),
        ("digits", "3"),
        ("count", "10"),
        ("cols", "5"),
        ("gap", "5"),
    ];
    let raw = web_sys::window()
        .unwrap()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(KEY).ok().flatten());
    let saved: Option<serde_json::Map<String, Value>> = match raw.as_deref() {
        None | Some("") => None,
        Some(r) => match serde_json::from_str::<Value>(r) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        },
    };
    def.iter()
        .map(|(k, d)| {
            let v = match saved.as_ref().and_then(|m| m.get(*k)) {
                Some(Value::Number(n)) => n.as_f64().map(js_num).unwrap_or_else(|| d.to_string()),
                Some(Value::String(s)) => s.clone(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(Value::Null) => "null".to_string(),
                _ => d.to_string(),
            };
            (*k, v)
        })
        .collect()
}

/// `parseFloat(v)`, sonst Vorgabe
fn num(v: &str, d: f64) -> f64 {
    let x = js_sys::parse_float(v);
    if x.is_finite() {
        x
    } else {
        d
    }
}

/// Fenster öffnen. texts: Texte bzw. QR-Inhalte der Auswahl (Reihenfolge der Auswahl), shapes: Anzahl gewählter Formen,
/// tx: Schlüssel → Text (ser.…, dlg.cancel), host: {log(text), pickCsv() → Promise<Pfad|null>, read(Pfad) → Promise<Text>,
/// create(werte, csv|null, n)}. false = keine Vorlage mit Platzhalter (Meldung schon im Protokoll)
#[wasm_bindgen]
pub fn serial_open(texts: JsValue, shapes: u32, tx: &str, host: JsValue) -> Result<bool, JsValue> {
    let texts: Vec<String> = js_sys::Array::from(&texts).iter().filter_map(|v| v.as_string()).collect();
    let ph = names(&texts.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let tx_map: std::collections::HashMap<String, String> = serde_json::from_str(tx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    if shapes == 0 || ph.is_empty() {
        let msg = tx_map.get("ser.needTemplate").cloned().unwrap_or_else(|| "ser.needTemplate".into());
        let _ = call(&host, "log", &[JsValue::from_str(&msg)]);
        return Ok(false);
    }
    // Vorschau: jeder Text einmal
    let mut uniq: Vec<String> = Vec::new();
    for x in &texts {
        if !uniq.contains(x) {
            uniq.push(x.clone());
        }
    }
    let vals = stored();
    let tx = tx.to_string();
    dlg::open_slot(SLOT, move || {
        let tr = Texts::parse(&tx).unwrap_or_else(|_| Texts::parse("{}").unwrap());
        view(tr, ph, uniq, vals, host)
    })?;
    Ok(true)
}

fn view(tr: Texts, ph: Vec<String>, txts: Vec<String>, vals: Vec<(&'static str, String)>, host: JsValue) -> impl IntoView {
    let host = StoredValue::new_local(host);
    let ph = StoredValue::new(ph);
    let txts = StoredValue::new(txts);
    let csv = StoredValue::new(None::<Csv>);
    let csv_name = RwSignal::new(String::new());
    // CSV geladen: „Anzahl“ ausblenden; ✕ erscheint nach dem Laden und geht erst mit ✕ wieder weg (wie bisher)
    let csv_set = RwSignal::new(false);
    let clear_shown = RwSignal::new(false);
    let preview_text = RwSignal::new(String::new());
    let ok_off = RwSignal::new(false);
    let refs: [NodeRef<Input>; 6] = std::array::from_fn(|_| NodeRef::new());
    let val = |k: &str| vals.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();

    let read = move || {
        let v = |i: usize, d: f64| refs[i].get_untracked().map(|e| num(&e.value(), d)).unwrap_or(d);
        Opts {
            start: js_round(v(0, 1.0)),
            step: js_round(v(1, 1.0)),
            digits: js_round(v(2, 0.0)).min(12.0).max(0.0),
            count: js_round(v(3, 1.0)).min(MAX_COPIES).max(1.0),
            cols: js_round(v(4, 1.0)).min(100.0).max(1.0),
            gap: v(5, 0.0).max(0.0),
        }
    };
    let total = move || {
        csv.with_value(|c| c.as_ref().map(|c| (c.rows.len() as f64).min(MAX_COPIES)))
            .unwrap_or_else(|| read().count)
    };
    let preview = move || {
        let m = read();
        let n = total();
        let ni = n as i64;
        let mut idx: Vec<i64> = Vec::new();
        for i in [0, 1, ni - 1] {
            if i >= 0 && i < ni && !idx.contains(&i) {
                idx.push(i);
            }
        }
        let mut lines: Vec<String> = csv.with_value(|c| {
            idx.iter()
                .map(|&i| {
                    let (header, row) = match c {
                        Some(c) => (c.header.clone(), c.rows.get(i as usize).cloned()),
                        None => (Vec::new(), None),
                    };
                    let vars = vars_for(i as f64, m.start, m.step, m.digits as usize, &header, row.as_deref());
                    let ex: Vec<String> = txts.with_value(|t| t.iter().map(|x| fill_in(x, &vars).replace('\n', " ⏎ ")).collect());
                    format!("{}: {}", i + 1, ex.join("  |  "))
                })
                .collect()
        });
        if n > 3.0 {
            lines.insert(2, "…".into());
        }
        let missing: Vec<String> = csv.with_value(|c| match c {
            Some(c) => ph.with_value(|p| {
                p.iter()
                    .filter(|p| {
                        p.as_str() != "n"
                            && !c.header.iter().any(|h| h.to_lowercase() == p.to_lowercase())
                            && !(!p.is_empty() && p.chars().all(|x| x.is_ascii_digit()))
                    })
                    .cloned()
                    .collect()
            }),
            None => Vec::new(),
        });
        let mut s = format!("{}\n{}", tr.tv("ser.total", &[("n", js_num(n))]), lines.join("\n"));
        if !missing.is_empty() {
            s.push_str(&format!("\n⚠ {}", tr.tv("ser.missing", &[("list", missing.join(", "))])));
        }
        preview_text.set(s);
        ok_off.set(n < 1.0);
    };
    let set_csv = move |c: Option<Csv>| {
        let on = c.is_some();
        csv.set_value(c);
        csv_set.set(on);
    };

    let close = move || dlg::close_slot(SLOT);
    let pick_csv = move |_| {
        let Some(p) = host
            .with_value(|h| call(h, "pickCsv", &[]).ok())
            .and_then(|p| p.dyn_into::<Promise>().ok())
        else {
            return;
        };
        spawn_local(async move {
            let path = match JsFuture::from(p).await {
                Ok(v) if !v.is_null() && !v.is_undefined() => js_str(&v),
                _ => return,
            };
            let res = match host
                .with_value(|h| call(h, "read", &[JsValue::from_str(&path)]))
                .and_then(|p| p.dyn_into::<Promise>().map_err(JsValue::from))
            {
                Ok(p) => JsFuture::from(p).await.map(|v| v.as_string().unwrap_or_default()),
                Err(e) => Err(e),
            };
            match res {
                Ok(text) => {
                    let c = parse_csv(&text);
                    let file = path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                    let info = tr.tv(
                        "ser.csvInfo",
                        &[("file", file), ("n", c.rows.len().to_string()), ("cols", c.header.join(", "))],
                    );
                    set_csv(Some(c));
                    let _ = csv_name.try_set(info);
                    let _ = clear_shown.try_set(true);
                }
                Err(e) => {
                    set_csv(None);
                    let _ = csv_name.try_set(tr.tv("ser.csvError", &[("e", js_str(&e))]));
                }
            }
            preview();
        });
    };
    let clear_csv = move |_| {
        set_csv(None);
        csv_name.set(String::new());
        clear_shown.set(false);
        preview();
    };
    let create = move |_| {
        let m = read();
        if let Some(s) = web_sys::window().unwrap().local_storage().ok().flatten() {
            let _ = s.set_item(KEY, &m.json());
        }
        let n = total();
        close();
        let opts = js_sys::JSON::parse(&m.json()).unwrap_or(JsValue::NULL);
        let c = csv.with_value(|c| {
            c.as_ref().map(|c| {
                let o = js_sys::Object::new();
                let arr = |v: &[String]| v.iter().map(|x| JsValue::from_str(x)).collect::<js_sys::Array>();
                let _ = Reflect::set(&o, &"header".into(), &arr(&c.header));
                let _ = Reflect::set(
                    &o,
                    &"rows".into(),
                    &c.rows.iter().map(|r| JsValue::from(arr(r))).collect::<js_sys::Array>(),
                );
                JsValue::from(o)
            })
        });
        host.with_value(|h| {
            let _ = call(h, "create", &[opts, c.unwrap_or(JsValue::NULL), JsValue::from_f64(n)]);
        });
    };

    let ov = NodeRef::<leptos::html::Div>::new();
    // nur für Tests ohne Dateidialog (Vorschau im Browser): wie setCsv im bisherigen Fenster
    Effect::new(move |_| {
        let Some(el) = ov.get() else { return };
        let f = Closure::<dyn Fn(String)>::new(move |text: String| {
            set_csv(Some(parse_csv(&text)));
            preview();
        })
        .into_js_value();
        let _ = Reflect::set(&el, &"setCsv".into(), &f);
        preview();
    });

    let row = move |i: usize, id: &'static str, key: &'static str, v: String, step: &'static str, unit: &'static str| {
        let node = refs[i];
        view! {
            <label class="dlg-row" id=if id == "ser-count" { Some("ser-count-row") } else { None }
                style=move || (id == "ser-count").then(|| if csv_set.get() { "display: none;" } else { "" })>
                <span>{tr.t(key)}</span>
                <span class="dlg-num">
                    <input id=id type="number" value=v step=step node_ref=node on:input=move |_| preview() />
                    <em>{unit}</em>
                </span>
            </label>
        }
    };
    let found = tr.tv(
        "ser.found",
        &[(
            "list",
            ph.with_value(|p| p.iter().map(|x| format!("{{{x}}}")).collect::<Vec<_>>().join(" ")),
        )],
    );
    view! {
        <div
            id="ser-dialog-overlay"
            class="dlg-overlay"
            node_ref=ov
            on:keydown=move |e: web_sys::KeyboardEvent| {
                e.stop_propagation();
                if e.key() == "Escape" {
                    close();
                }
            }
            on:mousedown=move |e: web_sys::MouseEvent| {
                let me = ov.get_untracked().map(|o| JsValue::from(o));
                if e.target().map(JsValue::from) == me {
                    close();
                }
            }
        >
            <div class="dlg-box" role="dialog" style="width:520px;">
                <h3>{format!("#️⃣ {}", tr.t("ser.title"))}</h3>
                <div class="dlg-hint">{tr.t("ser.desc")}</div>
                <div class="dlg-hint" id="ser-found">{found}</div>
                {row(0, "ser-start", "ser.start", val("start"), "1", "")}
                {row(1, "ser-step", "ser.step", val("step"), "1", "")}
                {row(2, "ser-digits", "ser.digits", val("digits"), "1", "")}
                {row(3, "ser-count", "ser.count", val("count"), "1", "")}
                <div class="dlg-row">
                    <span>{tr.t("ser.csv")}</span>
                    <span style="display:flex;gap:6px;align-items:center;">
                        <span id="ser-csv-name" class="dlg-hint">{move || csv_name.get()}</span>
                        <button id="ser-csv" class="btn-secondary" type="button" on:click=pick_csv>
                            {format!("📄 {}", tr.t("ser.csvLoad"))}
                        </button>
                        <button id="ser-csv-clear" class="btn-secondary" type="button" hidden=move || !clear_shown.get() on:click=clear_csv>
                            "✕"
                        </button>
                    </span>
                </div>
                {row(4, "ser-cols", "ser.cols", val("cols"), "1", "")}
                {row(5, "ser-gap", "ser.gap", val("gap"), "0.5", "mm")}
                <div id="ser-preview" class="dlg-hint" style="font-family:monospace;white-space:pre-wrap;max-height:120px;overflow:auto;">
                    {move || preview_text.get()}
                </div>
                <div class="dlg-hint">{tr.t("ser.hint")}</div>
                <div class="dlg-buttons">
                    <button id="ser-cancel" class="btn-secondary" on:click=move |_| close()>{tr.t("dlg.cancel")}</button>
                    <button id="ser-ok" class="btn-primary" disabled=move || ok_off.get() on:click=create>
                        {format!("✔ {}", tr.t("ser.create"))}
                    </button>
                </div>
            </div>
        </div>
    }
}
