//! REITER „EINSTELLUNGEN ($$)“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleicher Reiter wie `renderTs` in
//! `src/ui/settingsPage.ts` (Kennungen, Klassen, data-key/-kind/-bit an den Feldern): Kopf mit Knöpfen, Board-Info,
//! Achsen-Tabelle, Schritte/mm-Rechner, Gruppen mit Einstellungen. Dazu das Fenster „Werkseinstellung“.
//! Rust zeichnet nur. Lesen ($$), Schreiben, Sichern, Wiederherstellen, die Rechner-Fahrt und das Zurücksetzen macht der
//! Reiter (host) – auch die Prüfung eines geänderten Feldes (host.change bekommt das Feld selbst, wie im bisherigen Reiter).
//! Texte vom Board (Namen, Beschreibungen, Werte) kommen nur als Text in die Oberfläche; als HTML stehen nur die Texte
//! aus den Sprachpaketen da (eigene Pakete laufen durch safeText) und Texte, die der Reiter schon maskiert hat.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const AXIS_BASE: [u32; 4] = [100, 110, 120, 130];
const AXIS_UNITS: [&str; 4] = ["steps/mm", "mm/min", "mm/s²", "mm"];
const AXES: [&str; 6] = ["X", "Y", "Z", "A", "B", "C"];

#[derive(Deserialize, Clone)]
struct Bx {
    i: u32,
    label: String,
    on: bool,
}
#[derive(Deserialize, Clone)]
struct Opt {
    v: String,
    label: String,
    sel: bool,
}
/// Eingabefeld (gleiche Fälle wie inputFor im Reiter)
#[derive(Deserialize, Clone)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Field {
    Na,
    Bits {
        key: String,
        v: String,
        changed: bool,
        boxes: Vec<Bx>,
    },
    Mask {
        key: String,
        v: String,
        changed: bool,
        boxes: Vec<Bx>,
    },
    Select {
        key: String,
        changed: bool,
        opts: Vec<Opt>,
        extra: Option<String>,
    },
    Text {
        key: String,
        v: String,
        changed: bool,
        secret: bool,
    },
    Bool {
        key: String,
        changed: bool,
        on: bool,
        label: String,
    },
    Num {
        key: String,
        v: String,
        changed: bool,
        kind: String,
    },
}
#[derive(Deserialize, Clone)]
struct Row {
    key: String,
    changed: bool,
    /// Name und Erklärung als HTML (Sprachpaket oder vom Reiter maskiert)
    name: String,
    desc: Option<String>,
    /// englische Erklärung vom Board (Text, Zeilen mit \n)
    en: Option<String>,
    range: Option<String>,
    reboot: Option<String>,
    f: Field,
    unit: Option<String>,
}
#[derive(Deserialize, Clone)]
struct Item {
    key: String,
    changed: bool,
    f: Field,
}
#[derive(Deserialize, Clone)]
struct Other {
    desc: String,
    items: Vec<Item>,
}
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Section {
    title_key: Option<String>,
    title: Option<String>,
    count: Option<u32>,
    rows: Vec<Row>,
    other: Option<Other>,
}
#[derive(Deserialize, Clone)]
struct BoardRow {
    label: String,
    value: String,
}
#[derive(Deserialize, Clone)]
struct Board {
    rows: Vec<BoardRow>,
    opts: Option<String>,
    raw: Vec<String>,
}
#[derive(Deserialize, Clone)]
struct Cell {
    key: String,
    f: Field,
}
#[derive(Deserialize, Clone)]
struct AxisRow {
    a: String,
    cells: Vec<Cell>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    mode: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    connected: bool,
    #[serde(default)]
    busy: bool,
    #[serde(default)]
    have_data: bool,
    #[serde(default)]
    edits: u32,
    #[serde(default)]
    write: String,
    #[serde(default)]
    status: String,
    board: Option<Board>,
    #[serde(default)]
    fluid: bool,
    hal_note: Option<String>,
    empty: Option<String>,
    #[serde(default)]
    axes: Vec<AxisRow>,
    #[serde(default)]
    calc_axes: Vec<String>,
    #[serde(default)]
    steps: HashMap<String, String>,
    #[serde(default)]
    sections: Vec<Section>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
/// host.name(args…) aufrufen
fn caller(host: JsValue) -> impl Fn(&str, &[JsValue]) + Copy + 'static {
    let host = StoredValue::new_local(host);
    move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    }
}

/// Zahl wie parseFloat im Reiter (keine Zahl → NaN)
fn parse_float(v: &str) -> f64 {
    dlg::num(v, f64::NAN, f64::NEG_INFINITY, f64::INFINITY)
}

/// T(key) im Reiter: übersetzter Text in einem span mit data-i18n
fn tspan(tx: Texts, key: String) -> impl IntoView {
    let text = tx.t(&key);
    view! { <span data-i18n=key>{text}</span> }
}

/// Eingabefeld zeichnen; jede Änderung geht mit dem Feld selbst an host.change (prüft und übernimmt wie bisher)
fn field(f: Field, tx: Texts, call: impl Fn(&str, &[JsValue]) + Copy + 'static) -> AnyView {
    let change = move |ev: web_sys::Event| {
        if let Some(el) = ev.current_target() {
            call("change", &[el.into()]);
        }
    };
    let ch = |c: bool| if c { " sp-changed" } else { "" };
    let boxes = move |key: &str, boxes: Vec<Bx>| {
        boxes
            .into_iter()
            .map(|b| {
                view! { <label><input type="checkbox" data-key=key.to_string() data-kind="mask" data-bit=b.i.to_string() checked=b.on on:change=change/>{b.label}</label> }
            })
            .collect_view()
    };
    let raw = move |key: &str, v: String| {
        view! {
            <input type="text" inputmode="numeric" class="sp-input sp-raw" data-key=key.to_string() data-kind="int" value=v
                data-i18n-tip="sp.rawTip" data-tip=tx.t("sp.rawTip") on:change=change/>
        }
    };
    match f {
        Field::Na => view! { <span class="sp-na">"–"</span> }.into_any(),
        Field::Bits { key, v, changed, boxes: b } => {
            view! { <span class=format!("sp-mask sp-bits{}", ch(changed))>{boxes(&key, b)}{raw(&key, v)}</span> }.into_any()
        }
        Field::Mask { key, v, changed, boxes: b } => view! { <span class=format!("sp-mask{}", ch(changed))>{boxes(&key, b)}{raw(&key, v)}</span> }.into_any(),
        Field::Select { key, changed, opts, extra } => {
            let opts = opts.into_iter().map(|o| view! { <option value=o.v selected=o.sel>{o.label}</option> }).collect_view();
            let extra = extra.map(|x| { let v = x.clone(); view! { <option value=v selected=true>{x}</option> } });
            view! { <select class=format!("sp-input sp-select{}", ch(changed)) data-key=key data-kind="enum" on:change=change>{opts}{extra}</select> }.into_any()
        }
        Field::Text { key, v, changed, secret } => view! {
            <input type=if secret { "password" } else { "text" } class=format!("sp-input sp-text{}", ch(changed)) data-key=key data-kind="text" value=v
                spellcheck="false" autocomplete="off" on:change=change/>
        }
        .into_any(),
        Field::Bool { key, changed, on, label } => view! {
            <label class=format!("sp-bool{}", ch(changed))><input type="checkbox" data-key=key data-kind="bool" checked=on on:change=change/>{format!(" {label}")}</label>
        }
        .into_any(),
        Field::Num { key, v, changed, kind } => view! {
            <input type="text" inputmode="decimal" class=format!("sp-input{}", ch(changed)) data-key=key data-kind=kind value=v on:change=change/>
        }
        .into_any(),
    }
}

/// eine Einstellung: Kennung, Name, Erklärung, Feld, Einheit
fn row(r: Row, tx: Texts, call: impl Fn(&str, &[JsValue]) + Copy + 'static) -> impl IntoView {
    let Row {
        key,
        changed,
        name,
        desc,
        en,
        range,
        reboot,
        f,
        unit,
    } = r;
    let en = en.map(|e| {
        let lines: Vec<String> = e.split('\n').map(str::to_string).collect();
        let n = lines.len();
        let parts = lines
            .into_iter()
            .enumerate()
            .map(|(i, l)| view! { {l}{(i + 1 < n).then(|| view! { <br/> })} })
            .collect_view();
        view! { <div class="sp-desc"><span class="sp-en">{parts}</span></div> }
    });
    view! {
        <div class=if changed { "sp-row sp-row-changed" } else { "sp-row" }>
            <div class="sp-key">{key}</div>
            <div class="sp-main">
                <div class="sp-name" inner_html=name></div>
                {desc.map(|d| view! { <div class="sp-desc" inner_html=d></div> })}
                {en}
                {range.map(|x| view! { <small class="sp-range">{x}</small> })}
                {reboot.map(|x| view! { <small class="sp-reboot">{x}</small> })}
            </div>
            <div class="sp-val">{field(f, tx, call)}{unit.map(|u| view! { <span class="sp-unit">{u}</span> })}</div>
        </div>
    }
}

fn section(sec: Section, tx: Texts, call: impl Fn(&str, &[JsValue]) + Copy + 'static) -> impl IntoView {
    let Section {
        title_key,
        title,
        count,
        rows,
        other,
    } = sec;
    let head = match title_key {
        Some(k) => tspan(tx, k).into_any(),
        None => title.unwrap_or_default().into_any(),
    };
    let count = count.map(|n| view! { " "<small>{format!("({n})")}</small> });
    let other = other.map(|o| {
        let items = o
            .items
            .into_iter()
            .map(|it| {
                view! {
                    <label class=if it.changed { "sp-other-item sp-row-changed" } else { "sp-other-item" }>
                        <span class="sp-key">{it.key}</span>{field(it.f, tx, call)}
                    </label>
                }
            })
            .collect_view();
        view! { <p class="sp-desc" inner_html=o.desc></p><div class="sp-other">{items}</div> }
    });
    let rows = rows.into_iter().map(|r| row(r, tx, call)).collect_view();
    view! { <section class="sp-card"><h3>{head}{count}</h3>{other}{rows}</section> }
}

fn board(b: Board, tx: Texts) -> impl IntoView {
    let rows = b
        .rows
        .into_iter()
        .map(|r| view! { <div><span inner_html=r.label></span><b>{r.value}</b></div> })
        .collect_view();
    let opts = b
        .opts
        .map(|o| view! { <div class="fl-wide"><span inner_html=tx.t("sp.board.options")></span><b>{o}</b></div> });
    let raw = (!b.raw.is_empty()).then(|| {
        view! { <details class="fl-help"><summary inner_html=tx.t("sp.board.raw")></summary><div class="sp-raw">{b.raw.join("\n")}</div></details> }
    });
    view! {
        <section class="sp-card sp-board">
            <h3>"🧩 "{tspan(tx, "sp.board.title".into())}</h3>
            <div class="fl-info">{rows}{opts}</div>
            {raw}
        </section>
    }
}

/// Schritte/mm-Rechner: neuer Wert = alt · Soll / Ist (auf 3 Stellen), Übernehmen und Fahren macht der Reiter
fn calc(axes: Vec<String>, steps: HashMap<String, String>, connected: bool, tx: Texts, call: impl Fn(&str, &[JsValue]) + Copy + 'static) -> impl IntoView {
    let axis = RwSignal::new(axes.first().cloned().unwrap_or_else(|| "X".into()));
    let target = RwSignal::new("100".to_string());
    let measured = RwSignal::new(String::new());
    let steps = StoredValue::new(steps);
    // (Kennung, alter Wert, neuer Wert) oder nichts
    let result = Memo::new(move |_| {
        let a = axis.get();
        let i = AXES.iter().position(|x| *x == a).map(|i| i as i64).unwrap_or(-1);
        let key = format!("${}", 100 + i);
        let old = steps.with_value(|m| m.get(&a).map(|v| parse_float(v))).unwrap_or(f64::NAN);
        let (soll, ist) = (parse_float(&target.get()), parse_float(&measured.get()));
        (old > 0.0 && soll > 0.0 && ist > 0.0).then(|| (key, old, ((old * soll / ist) * 1000.0 + 0.5).floor() / 1000.0))
    });
    let text = move || {
        result.get().map(|(key, old, v)| {
            tx.tv(
                "sp.calc.result",
                &[("key", key), ("old", crate::jsmath::to_fixed(old, 3)), ("v", crate::jsmath::to_fixed(v, 3))],
            )
        })
    };
    let opts = axes.into_iter().map(|a| view! { <option>{a}</option> }).collect_view();
    view! {
        <section class="sp-card">
            <h3>"📏 "{tspan(tx, "sp.calc.title".into())}</h3>
            <p class="sp-desc" inner_html=tx.t("sp.calc.desc")></p>
            <div class="sp-calc">
                <label>{tspan(tx, "sp.calc.axis".into())}<select id="sp-calc-axis" on:input=move |ev| axis.set(event_target_value(&ev))>{opts}</select></label>
                <label>{tspan(tx, "sp.calc.target".into())}<input id="sp-calc-target" type="number" value="100" step="1"
                    on:input=move |ev| target.set(event_target_value(&ev))/>" mm"</label>
                <button id="sp-calc-move" class="btn-secondary" data-i18n-tip="sp.calc.moveTip" data-tip=tx.t("sp.calc.moveTip") disabled=!connected
                    on:click=move |_| call("calcMove", &[s(&axis.get_untracked()), s(&target.get_untracked())])>"➜ "{tspan(tx, "sp.calc.move".into())}</button>
                <label>{tspan(tx, "sp.calc.measured".into())}<input id="sp-calc-measured" type="number" step="0.01" placeholder="mm"
                    on:input=move |ev| measured.set(event_target_value(&ev))/>" mm"</label>
                <span id="sp-calc-result" class="sp-calc-result">{text}</span>
                <button id="sp-calc-apply" class="btn-primary" disabled=move || result.with(|r| r.is_none())
                    on:click=move |_| {
                        if let Some((key, _, v)) = result.get_untracked() {
                            if v > 0.0 {
                                call("calcApply", &[s(&key), JsValue::from_f64(v)]);
                            }
                        }
                    }>"✔ "{tspan(tx, "sp.calc.apply".into())}</button>
            </div>
        </section>
    }
}

/// Reiter zeichnen (bei jeder Änderung neu, wie der bisherige Reiter). host: change(el), read(), write(), discard(),
/// backup(), restore(), factory(), m503(), calcApply(key, v), calcMove(axis, target)
#[wasm_bindgen]
pub fn mount_settings_page(page: web_sys::HtmlElement, texts: &str, data: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let d: Page = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    dlg::mount_page(page, move || {
        let t = move |k: &str| tx.t(k);
        if d.mode != "grbl" {
            // K40, Marlin, Ruida: keine $$-Werte – nur Erklärung (Marlin: M503 zeigen)
            let (icon, p) = match d.mode.as_str() {
                "k40" => ("🔥 ", "sp.k40"),
                "marlin" => ("🖨️ ", "sp.marlin"),
                _ => ("🔥 ", "sp.ruida"),
            };
            let m503 = (d.mode == "marlin").then(|| {
                view! {
                    <button id="sp-m503" class="btn-secondary" style="margin-top:8px;" on:click=move |_| call("m503", &[])>
                        "📋 "{tspan(tx, "sp.marlin.show".into())}</button>
                }
            });
            return view! {
                <section class="sp-card sp-ruida">
                    <h3>{icon}{tspan(tx, format!("{p}.title"))}</h3>
                    <div inner_html=d.text></div>
                    <ul><li inner_html=t(&format!("{p}.li1"))></li><li inner_html=t(&format!("{p}.li2"))></li><li inner_html=t(&format!("{p}.li3"))></li></ul>
                    {m503}
                </section>
            }
            .into_any();
        }
        let Page {
            connected,
            busy,
            have_data,
            edits,
            write,
            status,
            board: b,
            fluid,
            hal_note,
            empty,
            axes,
            calc_axes,
            steps,
            sections,
            ..
        } = d;
        let read_label = if busy {
            format!("⟳ {}", t("sp.reading")).into_any()
        } else {
            view! { "⟳ "{tspan(tx, "sp.read".into())} }.into_any()
        };
        let btn_tip = move |k: &'static str| (k, t(k));
        let (rt, rtt) = btn_tip("sp.readTip");
        let (wt, wtt) = btn_tip("sp.writeTip");
        let (bt, btt) = btn_tip("sp.backupTip");
        let (st, stt) = btn_tip("sp.restoreTip");
        let (ft, ftt) = btn_tip("sp.rst.tip");
        let body = match empty {
            Some(e) => view! { <div class="sp-empty" inner_html=e></div> }.into_any(),
            None => {
                let heads = AXIS_BASE
                    .iter()
                    .zip(AXIS_UNITS)
                    .map(|(b, u)| {
                        let k = format!("sp.axis.{b}");
                        view! { <th data-i18n-tip=k.clone() data-tip=t(&k)>{tspan(tx, k.clone())}<small>{u}</small></th> }
                    })
                    .collect_view();
                let rows = axes
                    .into_iter()
                    .map(|r| {
                        let cells = r
                            .cells
                            .into_iter()
                            .map(|c| view! { <td>{field(c.f, tx, call)}<small class="sp-key">{c.key}</small></td> })
                            .collect_view();
                        view! { <tr><th>{r.a}</th>{cells}</tr> }
                    })
                    .collect_view();
                let help = AXIS_BASE
                    .iter()
                    .map(|b| view! { <p inner_html=format!("<b>{}</b> (${b}…): {}", t(&format!("sp.axis.{b}")), t(&format!("sp.axisHelp.{b}")))></p> })
                    .collect_view();
                let secs = sections.into_iter().map(|x| section(x, tx, call)).collect_view();
                view! {
                    <section class="sp-card">
                        <h3>{tspan(tx, "sp.group.axes".into())}</h3>
                        <table class="sp-axes">
                            <thead><tr><th></th>{heads}</tr></thead>
                            <tbody>{rows}</tbody>
                        </table>
                        <div class="sp-axis-help">{help}</div>
                    </section>
                    {calc(calc_axes, steps, connected, tx, call)}
                    {secs}
                }
                .into_any()
            }
        };
        view! {
            <div class="sp-head">
                <div>
                    <h2>"⚙️ "{tspan(tx, "sp.title".into())}</h2>
                    <p class="panel-desc">{tspan(tx, "sp.desc".into())}</p>
                </div>
                <div class="sp-actions">
                    <button id="sp-read" class="btn-secondary" data-i18n-tip=rt data-tip=rtt disabled=!(connected && !busy) on:click=move |_| call("read", &[])>{read_label}</button>
                    <button id="sp-write" class="btn-primary" data-i18n-tip=wt data-tip=wtt disabled=!(connected && edits > 0 && !busy)
                        on:click=move |_| call("write", &[])>{format!("💾 {write}")}</button>
                    <button id="sp-discard" class="btn-secondary" disabled=!(edits > 0 && !busy) on:click=move |_| call("discard", &[])>"✕ "{tspan(tx, "sp.discard".into())}</button>
                    <button id="sp-backup" class="btn-secondary" data-i18n-tip=bt data-tip=btt disabled=!have_data on:click=move |_| call("backup", &[])>"⬇ "{tspan(tx, "sp.backup".into())}</button>
                    <button id="sp-restore" class="btn-secondary" data-i18n-tip=st data-tip=stt disabled=!have_data on:click=move |_| call("restore", &[])>"⬆ "{tspan(tx, "sp.restore".into())}</button>
                    <button id="sp-factory" class="btn-secondary sp-factory" data-i18n-tip=ft data-tip=ftt disabled=!(connected && !busy)
                        on:click=move |_| call("factory", &[])>"🏭 "{tspan(tx, "sp.rst.btn".into())}</button>
                </div>
            </div>
            <div class="sp-status" inner_html=status></div>
            {b.map(|b| board(b, tx))}
            {fluid.then(|| view! { <div class="sp-warn" inner_html=t("sp.fluidnc")></div> })}
            {hal_note.map(|h| view! { <div class="sp-hal-note" inner_html=h></div> })}
            {body}
        }
        .into_any()
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rst {
    esp: bool,
    via_wifi: bool,
    have_data: bool,
    fluid: bool,
}

/// Fenster „Werkseinstellung“ schließen (der Reiter ruft es, wenn er nach Rückfrage und Sicherung zurücksetzt)
#[wasm_bindgen]
pub fn close_sp_reset() {
    dlg::close();
}

/// Fenster „Werkseinstellung“: $RST=$ / # / * wählen, vorher sichern. texts: sp.rst.*, data: {esp, viaWifi, haveData, fluid}.
/// host: go(kind, backup) – fragt nach, sichert, schließt (close_sp_reset) und setzt zurück
#[wasm_bindgen]
pub fn open_sp_reset(texts: &str, data: &str, host: JsValue) -> Result<(), JsValue> {
    let Rst {
        esp,
        via_wifi,
        have_data,
        fluid,
    } = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    let texts = texts.to_string();
    dlg::open(move || {
        let Ok(tx) = Texts::parse(&texts) else { return ().into_any() };
        let t = move |k: &str| tx.t(k);
        let kind = RwSignal::new("$");
        let backup = NodeRef::<leptos::html::Input>::new();
        let opt = |k: &'static str, n: &str| {
            let checked = k == "$";
            let wifi = if k == "*" && esp { format!(" {}", t("sp.rst.wifi")) } else { String::new() };
            view! {
                <label class="sp-rst-opt">
                    <input type="radio" name="sp-rst" value=k checked=checked on:change=move |_| kind.set(k)/>
                    <span><b>{t(&format!("sp.rst.o{n}"))}</b>" "<code>{format!("$RST={k}")}</code><br/>
                    <small>{format!("{}{wifi}", t(&format!("sp.rst.d{n}")))}</small></span>
                </label>
            }
        };
        let wifi_style = move || if kind.get() == "*" && esp && via_wifi { "" } else { "display:none;" };
        view! {
            <div id="sp-rst-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box sp-rst-box" role="dialog">
                    <h3>{format!("🏭 {}", t("sp.rst.title"))}</h3>
                    <div class="dlg-hint">{t("sp.rst.intro")}</div>
                    {opt("$", "1")}{opt("#", "2")}{opt("*", "3")}
                    {fluid.then(|| view! { <div class="sp-rst-warn">{t("sp.rst.fluid")}</div> })}
                    <div class="sp-rst-warn" id="sp-rst-wifiwarn" style=wifi_style>{t("sp.rst.viaWifi")}</div>
                    <label class="sp-rst-opt"><input type="checkbox" id="sp-rst-backup" node_ref=backup checked=have_data disabled=!have_data/>
                        <span>{t("sp.rst.backup")}</span></label>
                    <div class="dlg-hint">{t("sp.rst.after")}</div>
                    <div class="dlg-buttons">
                        <button type="button" id="sp-rst-cancel" class="btn-secondary" style="flex:1;" on:click=move |_| dlg::close()>{t("sp.rst.cancel")}</button>
                        <button type="button" id="sp-rst-go" class="btn-primary sp-rst-go" style="flex:1;"
                            on:click=move |_| {
                                let b = backup.get_untracked().map(|e| e.checked()).unwrap_or(false);
                                call("go", &[s(kind.get_untracked()), JsValue::from_bool(b)]);
                            }>{format!("🏭 {}", t("sp.rst.go"))}</button>
                    </div>
                </div>
            </div>
        }
        .into_any()
    })
}
