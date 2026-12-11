//! TEILE UND EIGENE GENERATOREN – ein Fenster für alles, was als Vorlage geschrieben ist (parttpl.rs): die eingebauten
//! Teile (Lochkreis, Riemenform, Rohrschelle …) und die eigenen Vorlagen. Regler links, Vorschau rechts; „Vorlage
//! bearbeiten“ zeigt den Text, jede Änderung ist sofort zu sehen. Eigene Vorlagen liegen in cnc_craft_own_parts und lassen
//! sich als Datei (.ccpart, reiner Text) weitergeben.
//! Vorlagen können fremd sein: Namen, Titel und Meldungen kommen nur als Text ins Fenster; die Vorschau besteht nur aus
//! Zahlen. Nur Zeichnen – nichts geht an die Maschine.
use crate::dlg;
use crate::edcmd::{aw, jstr};
use crate::fixw::get;
use crate::gglue::*;
use crate::parttpl::{self, Out, PARTS};
use js_sys::Array;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

/// zuletzt benutzt (auch die Einstellungen in der Zeichnung, zum späteren Bearbeiten)
const KEY: &str = "cnc_craft_parttpl";
const OWN_KEY: &str = "cnc_craft_own_parts";
const MAX_OWN: usize = 60;
const MAX_NAME: usize = 60;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Own {
    name: String,
    src: String,
}
/// Einstellungen: eingebautes Teil (id) oder eigene Vorlage (Zeilen liegen bei, damit sie auf jedem Rechner geht)
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    id: String,
    name: String,
    lines: Vec<String>,
    v: HashMap<String, f64>,
}

fn t(k: &str) -> String {
    dlg::tr(k, &[])
}
/// Beschriftung aus einer Vorlage: "@tpl.…" ist ein übersetzter Text, alles andere steht so da.
/// "@tpl.key|a=84|i=6" setzt Zahlen aus der Vorlage in den Text ein (angezeigt wird immer als Text, nie als HTML)
fn label(s: &str) -> String {
    match s.strip_prefix('@') {
        Some(k) if k.starts_with("tpl.") => {
            let mut parts = k.split('|');
            let key = parts.next().unwrap_or_default();
            let vars: Vec<(&str, String)> = parts.take(8).filter_map(|p| p.split_once('=')).map(|(n, v)| (n, v.chars().take(24).collect())).collect();
            dlg::tr(key, &vars)
        }
        _ => s.to_string(),
    }
}
fn short(s: &str) -> String {
    s.trim().chars().take(MAX_NAME).collect()
}
fn builtin(id: &str) -> Option<&'static str> {
    PARTS.iter().find(|p| p.0 == id).map(|p| p.1)
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
fn owns() -> Vec<Own> {
    let raw = storage().and_then(|s| s.get_item(OWN_KEY).ok().flatten()).unwrap_or_default();
    let v: Vec<Own> = serde_json::from_str(&raw).unwrap_or_default();
    v.into_iter().map(|o| Own { name: short(&o.name), src: o.src }).filter(|o| !o.name.is_empty() && o.src.len() <= parttpl::MAX_TEXT).take(MAX_OWN).collect()
}
fn keep(v: &[Own]) -> bool {
    match (storage(), serde_json::to_string(v)) {
        (Some(s), Ok(j)) => s.set_item(OWN_KEY, &j).is_ok(),
        _ => false,
    }
}

/// Wie weit der Schieber geht: bis zum Vierfachen der Vorgabe (tippen darf man bis zur Grenze der Vorlage)
fn reach(s: &parttpl::Slider) -> f64 {
    if s.def > s.min && s.def > 0.0 {
        s.max.min((s.def * 4.0).max(s.value))
    } else {
        s.max
    }
}

/// Vorschau: geschnittene Flächen grau (Löcher frei), Linien und Gravur farbig – nur Zahlen im Text
fn svg(o: &Out) -> String {
    let Some(b) = parttpl::bounds(&o.shapes) else { return String::new() };
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let pad = w.max(h) * 0.04 + 1.0;
    let path = |p: &[[f64; 2]], closed: bool| {
        let mut s = String::new();
        for (i, q) in p.iter().enumerate() {
            s.push_str(&format!("{}{:.2},{:.2}", if i > 0 { "L" } else { "M" }, q[0] - b[0] + pad, b[3] - q[1] + pad));
        }
        if closed {
            s.push('Z');
        }
        s
    };
    let of = |f: &dyn Fn(&parttpl::Shape) -> bool| -> String { o.shapes.iter().filter(|s| f(s)).map(|s| path(&s.pts, s.closed)).collect() };
    let cut = of(&|s| s.mode == "outside" || s.mode == "inside");
    let line = of(&|s| s.mode == "on-line");
    let eng = of(&|s| s.mode == "engrave");
    let solid = o.shapes.iter().any(|s| s.mode == "outside");
    format!(
        r##"<svg viewBox="0 0 {:.2} {:.2}"><path d="{cut}" fill="{}" fill-rule="evenodd" stroke="#d0d4dc" stroke-width="1" vector-effect="non-scaling-stroke"/><path d="{line}" fill="none" stroke="#d0d4dc" stroke-width="1.5" vector-effect="non-scaling-stroke"/><path d="{eng}" fill="none" stroke="#ffb454" stroke-width="1" vector-effect="non-scaling-stroke"/></svg>"##,
        w + 2.0 * pad,
        h + 2.0 * pad,
        if solid { "#8a8f9c" } else { "none" },
    )
}

const STARTER: &str = "title \"\"\nslider w = 100, 10, 500, 1, \"W\"\nslider h = 60, 10, 500, 1, \"H\"\nslider d = 5, 1, 50, 0.1, \"D\"\n\noutside rect 0, 0, w, h, 4\nfor x = -1 to 1 step 2\n  inside circle x * (w / 2 - 10), 0, d\nend\n";

fn open(saved: Saved, files: G, done: js_sys::Function) -> Result<(), JsValue> {
    // was ist gewählt: „b:kennung“, „o:name“ oder „“ (Vorlage aus der Zeichnung oder einer Datei, hier nicht gespeichert)
    let lines = saved.lines.join("\n");
    let first = if builtin(&saved.id).is_some() {
        format!("b:{}", saved.id)
    } else if lines.trim().is_empty() {
        format!("b:{}", PARTS[0].0)
    } else if owns().iter().any(|o| o.src == lines && o.name == saved.name) {
        format!("o:{}", saved.name)
    } else {
        String::new()
    };
    let text0 = match first.strip_prefix("b:") {
        Some(id) => builtin(id).unwrap_or_default().to_string(),
        None => lines,
    };
    let (list, set_list) = signal(owns());
    let (sel, set_sel) = signal(first);
    let (src, set_src) = signal(text0);
    let (name, set_name) = signal(short(&saved.name));
    let vals = RwSignal::new(saved.v);
    let (edit, set_edit) = signal(false);
    let (msg, set_msg) = signal(String::new());
    // beim Tippen ist der Text oft kurz falsch: dann bleiben Regler und Vorschau vom letzten richtigen Stand stehen
    let out = Memo::new(move |before: Option<&Out>| {
        let o = src.with(|s| vals.with(|v| parttpl::run(s, v, &parttpl::line_font)));
        match before {
            Some(b) if o.fault.is_some() => Out { fault: o.fault, warnings: vec![], ..b.clone() },
            _ => o,
        }
    });
    let usable = move || out.with(|o| o.fault.is_none() && !o.shapes.is_empty());

    let take = move |key: String, text: String, n: String| {
        vals.set(HashMap::new());
        set_name.set(n);
        set_src.set(text);
        set_sel.set(key);
        set_msg.set(String::new());
    };
    let choose = move |key: String| {
        if let Some(s) = key.strip_prefix("b:").and_then(builtin) {
            take(key, s.to_string(), String::new());
        } else if let Some(o) = key.strip_prefix("o:").and_then(|n| owns().into_iter().find(|o| o.name == n)) {
            take(key, o.src, o.name);
        }
    };
    let save = move || {
        let n = short(&name.get_untracked());
        if n.is_empty() {
            return set_msg.set(t("tpl.needName"));
        }
        let s = src.get_untracked();
        let mut v = owns();
        if s.len() > parttpl::MAX_TEXT {
            return set_msg.set(t("tpl.tooLong"));
        }
        match v.iter().position(|o| o.name == n) {
            Some(i) => v[i].src = s,
            None if v.len() >= MAX_OWN => return set_msg.set(t("tpl.full")),
            None => v.push(Own { name: n.clone(), src: s }),
        }
        if !keep(&v) {
            return set_msg.set(t("tpl.full"));
        }
        set_list.set(v);
        set_sel.set(format!("o:{n}"));
        set_msg.set(dlg::tr("tpl.saved", &[("n", n)]));
    };
    let remove = move || {
        if let Some(n) = sel.get_untracked().strip_prefix("o:") {
            let v: Vec<Own> = owns().into_iter().filter(|o| o.name != n).collect();
            keep(&v);
            set_list.set(v);
            choose(format!("b:{}", PARTS[0].0));
        }
    };
    let files = StoredValue::new_local(files);
    let to_file = move || {
        let n = short(&name.get_untracked());
        let o = out.get_untracked();
        let n = if n.is_empty() { label(&o.title) } else { n };
        let args = [JsValue::from(n), JsValue::from(src.get_untracked())];
        let g = files.get_value();
        spawn_local(async move {
            match async { aw(g.c("savePart", &args)?).await }.await {
                Ok(v) if v.is_truthy() => set_msg.set(dlg::tr("tpl.fileSaved", &[("f", jstr(&v))])),
                Ok(_) => {}
                Err(e) => set_msg.set(dlg::tr("tpl.fileBad", &[("e", jstr(&e))])),
            }
        });
    };
    let from_file = move || {
        let g = files.get_value();
        spawn_local(async move {
            match async { aw(g.c("openPart", &[])?).await }.await {
                Ok(v) if v.is_null() || v.is_undefined() => {}
                Ok(v) => {
                    let s = jstr(&get(&v, "text"));
                    if s.len() > parttpl::MAX_TEXT {
                        return set_msg.set(t("tpl.tooLong"));
                    }
                    take(String::new(), s, short(&jstr(&get(&v, "name"))));
                }
                Err(e) => set_msg.set(dlg::tr("tpl.fileBad", &[("e", jstr(&e))])),
            }
        });
    };
    let done = StoredValue::new_local(done);
    let place = move || {
        let o = out.get_untracked();
        if o.fault.is_some() || o.shapes.is_empty() {
            return;
        }
        let key = sel.get_untracked();
        let s = src.get_untracked();
        let id = key.strip_prefix("b:").filter(|id| builtin(id) == Some(s.as_str())).unwrap_or_default().to_string();
        let v = o.sliders.iter().map(|x| (x.name.clone(), x.value)).collect();
        let lines = if id.is_empty() { s.lines().map(String::from).collect() } else { vec![] };
        let n = short(&name.get_untracked());
        let title = [label(&o.title), n.clone()].into_iter().find(|x| !x.trim().is_empty()).unwrap_or_else(|| t("tpl.title"));
        let saved = Saved { id, name: n, lines, v };
        let j = serde_json::json!({ "o": saved, "r": { "shapes": o.shapes, "title": title } }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&j)));
        dlg::close();
    };

    let row = move |nm: String| {
        let n2 = nm.clone();
        let one = Memo::new(move |_| out.with(|o| o.sliders.iter().find(|s| s.name == n2).cloned()));
        let field = NodeRef::<leptos::html::Input>::new();
        let range = NodeRef::<leptos::html::Input>::new();
        Effect::new(move |_| {
            let Some(s) = one.get() else { return };
            let text = crate::calc::field_text(s.value);
            for el in [range.get(), field.get()].into_iter().flatten() {
                // nicht ins Feld schreiben, solange dort dieselbe Zahl steht (sonst springt der Cursor)
                let typing = el.value().parse::<f64>().ok() == Some(s.value);
                let here = web_sys::window().and_then(|w| w.document()).and_then(|d| d.active_element()).is_some_and(|a| a.is_same_node(Some(&el)));
                if !typing && !(here && el.type_() != "range") {
                    el.set_value(&text);
                }
            }
        });
        let put = {
            let nm = nm.clone();
            move |v: f64| {
                if v.is_finite() {
                    vals.update(|m| {
                        m.insert(nm.clone(), v);
                    });
                }
            }
        };
        let g = move |f: fn(&parttpl::Slider) -> f64| move || one.get().map(|s| f(&s)).unwrap_or(0.0).to_string();
        let sw = one.get_untracked().is_some_and(|s| s.switch);
        let cap = move || label(&one.get().map(|s| s.label).unwrap_or_default());
        if sw {
            let put = put.clone();
            view! {
                <label class="dlg-row" style="cursor:pointer;"><span>{cap}</span>
                    <input id=format!("own-v-{nm}") type="checkbox" style="width:auto;" prop:checked=move || one.get().is_some_and(|s| s.value != 0.0)
                        on:change=move |ev| put(if event_target_checked(&ev) { 1.0 } else { 0.0 }) /></label>
            }
            .into_any()
        } else {
            let (p1, p2) = (put.clone(), put.clone());
            // Feld verlassen: der Wert, der wirklich gilt (in den Grenzen)
            let p3 = move || {
                if let (Some(s), Some(f)) = (one.get_untracked(), field.get_untracked()) {
                    f.set_value(&crate::calc::field_text(s.value));
                    put(s.value);
                }
            };
            view! {
                <label class="dlg-row own-row"><span>{cap}</span>
                    <input class="own-range" type="range" node_ref=range min=g(|s| s.min) max=g(reach) step=g(|s| s.step)
                        on:input=move |ev| p1(event_target_value(&ev).parse().unwrap_or(f64::NAN)) />
                    <input id=format!("own-v-{nm}") class="own-num" type="number" data-unit="none" node_ref=field min=g(|s| s.min) max=g(|s| s.max) step=g(|s| s.step)
                        on:input=move |ev| p2(event_target_value(&ev).parse().unwrap_or(f64::NAN))
                        on:change=move |_| p3() />
                </label>
            }
            .into_any()
        }
    };

    let sliders = move || -> Vec<(String, bool)> { out.with(|o| o.sliders.iter().map(|s| (s.name.clone(), s.switch)).collect()) };
    dlg::open(move || {
        view! {
            <div id="own-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    let tag = event_target::<web_sys::Element>(&ev).tag_name();
                    let button = event_target::<web_sys::Element>(&ev).get_attribute("type").is_some_and(|x| x == "checkbox");
                    if ev.key() == "Escape" { ev.prevent_default(); dlg::close(); }
                    else if ev.key() == "Enter" && tag == "INPUT" && !button { ev.prevent_default(); place(); }
                }>
                <div class="dlg-box gen-dlg own-dlg" role="dialog">
                    <h3>{t("tpl.title")}</h3>
                    <div class="dlg-hint">{t("tpl.desc")}</div>
                    <div class="gen-body">
                        <div class="gen-left box-fields">
                            <label class="dlg-row"><span>{t("tpl.which")}</span>
                                <select id="own-sel" on:change=move |ev| choose(event_target_value(&ev))>
                                    <optgroup label=t("tpl.builtin")>
                                        {PARTS.iter().map(|(id, _)| { let k = format!("b:{id}"); let k2 = k.clone();
                                            view! { <option value=k selected=move || sel.get() == k2>{t(&format!("tpl.part.{id}"))}</option> } }).collect_view()}
                                    </optgroup>
                                    <optgroup label=t("tpl.own")>
                                        {move || list.get().into_iter().map(|o| { let k = format!("o:{}", o.name); let k2 = k.clone();
                                            view! { <option value=k selected=move || sel.get() == k2>{o.name}</option> } }).collect_view()}
                                        {move || sel.get().is_empty().then(|| view! { <option value="" selected>{move || { let n = name.get(); if n.is_empty() { t("tpl.unsaved") } else { n } }}</option> })}
                                    </optgroup>
                                </select>
                            </label>
                            <For each=sliders key=|k| k.clone() children=move |(n, _)| row(n) />
                            <div class="own-btns">
                                <button id="own-edit" class="btn-secondary" on:click=move |_| set_edit.update(|e| *e = !*e)>{move || t(if edit.get() { "tpl.editHide" } else { "tpl.edit" })}</button>
                                <button id="own-new" class="btn-secondary" on:click=move |_| { take(String::new(), STARTER.to_string(), String::new()); set_edit.set(true); }>{t("tpl.new")}</button>
                                <button id="own-load" class="btn-secondary" on:click=move |_| from_file()>{t("tpl.fileOpen")}</button>
                            </div>
                            <div class="dlg-hint own-msg">{move || msg.get()}</div>
                        </div>
                        <div class="gen-right">
                            <div class="own-editor" style=move || if edit.get() { "" } else { "display:none" }>
                                <textarea id="own-src" class="macro-code" spellcheck="false" autocomplete="off" rows="12" prop:value=move || src.get()
                                    on:input=move |ev| set_src.set(event_target_value(&ev))></textarea>
                                <div class="own-btns">
                                    <input id="own-name" type="text" maxlength="60" placeholder=t("tpl.name") prop:value=move || name.get() on:input=move |ev| set_name.set(event_target_value(&ev)) />
                                    <button id="own-save" class="btn-secondary" on:click=move |_| save()>{t("tpl.save")}</button>
                                    <button id="own-file" class="btn-secondary" on:click=move |_| to_file()>{t("tpl.fileSave")}</button>
                                    <button id="own-del" class="btn-secondary" style=move || if sel.get().starts_with("o:") { "" } else { "display:none" } on:click=move |_| remove()>{t("tpl.delete")}</button>
                                </div>
                                <details class="own-help"><summary>{t("tpl.help")}</summary><pre>{t("tpl.helpText")}</pre></details>
                            </div>
                            <div class="box-prev">
                                <div id="own-svg" class="gen-stage" style:opacity=move || if out.with(|o| o.fault.is_some()) { "0.35" } else { "1" } inner_html=move || svg(&out.get())></div>
                                <div id="own-info" class="dlg-hint">{move || {
                                    let o = out.get();
                                    let b = parttpl::bounds(&o.shapes).unwrap_or_default();
                                    dlg::tr("tpl.info", &[("w", dlg::fix(b[2] - b[0], 1)), ("h", dlg::fix(b[3] - b[1], 1)), ("n", o.shapes.len().to_string())])
                                }}</div>
                                <div id="own-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                    let o = out.get();
                                    let mut w: Vec<String> = o.warnings.iter().map(|s| label(s)).collect();
                                    if let Some(f) = o.fault {
                                        let what = dlg::tr(&format!("tpl.err.{}", f.code), &[("w", f.what)]);
                                        w.push(dlg::tr("tpl.err", &[("n", f.line.to_string()), ("e", what)]));
                                    }
                                    w.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                                }}</div>
                            </div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="own-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="own-ok" class="btn-primary" prop:disabled=move || !usable() on:click=move |_| place()>{format!("✔ {}", t("vent.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}

/// In die Bettmitte legen: alles eine Gruppe, Gravur auf die schwächste Linien-Ebene
fn insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let v = js_sys::JSON::parse(json)?;
    let (o, r) = (pget(&v, "o")?, pget(&v, "r")?);
    g.save(KEY, &o)?;
    g.c("app", &[])?;
    let shapes: Vec<(Vec<[f64; 2]>, bool, String)> = items(&pget(&r, "shapes")?)?
        .iter()
        .map(|s| -> R<_> {
            let pts = items(&pget(&s, "pts")?)?.iter().map(|q| pxy(&q).map(|(x, y)| [x, y])).collect::<R<Vec<_>>>()?;
            Ok((pts, pget(&s, "closed")?.is_truthy(), jstr(&pget(&s, "mode")?)))
        })
        .collect::<R<Vec<_>>>()?;
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in shapes.iter().flat_map(|s| &s.0) {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    let (bw, bh) = g.bed()?;
    let k = g.mm();
    let (dx, dy) = (bw / 2.0 - (b[0] + b[2]) / 2.0, bh / 2.0 - (b[1] + b[3]) / 2.0);
    let title: String = jstr(&pget(&r, "title")?).chars().take(40).collect();
    let gid = JsValue::from(format!("own-{}", g.new_id()?));
    let cut = extra(&g.cut_layer()?, &[("groupId", gid.clone()), ("source", title.clone().into())]);
    let mark = extra(&g.line_layers(false)?.get(0), &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid), ("source", title.clone().into())]);
    let made = Array::new();
    // erst gravieren, dann die Löcher, dann die Umrisse – sonst fällt das Teil heraus, bevor es fertig ist
    let rank = |m: &str| match m {
        "engrave" => 0,
        "outside" => 2,
        _ => 1,
    };
    for step in 0..3 {
        for (pts, closed, mode) in shapes.iter().filter(|s| rank(&s.2) == step) {
            let p: Array = pts.iter().map(|q| pt((q[0] + dx) * k, (q[1] + dy) * k)).collect();
            let (m, ex) = if mode == "engrave" { ("on-line", &mark) } else { (mode.as_str(), &cut) };
            made.push(&g.poly(p.into(), (*closed).into(), m, ex)?);
        }
    }
    g.commit(&made)?;
    let n = made.length();
    fcall(lg, &JsValue::NULL, &[g.tw("tpl.done", &[("n", n.into()), ("name", title.into())])?], "log")?;
    fcall(dn, &JsValue::NULL, &[], "done").map(|_| ())
}

#[wasm_bindgen]
pub fn own_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let raw = g.raw(KEY)?;
    // aus einer Zeichnung kann alles Mögliche kommen: was nicht passt, ist die Vorgabe
    let mut saved: Saved = serde_json::from_str(&stringify(&raw)?).unwrap_or_default();
    saved.v.retain(|_, v| v.is_finite());
    let g2 = g.clone();
    let done = func(move |j: String| insert(&g2, &j, &lg, &dn));
    open(saved, g, done)
}
