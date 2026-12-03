//! MATERIAL-DATENBANK + „MEINE FRÄS-PROFILE“ ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie
//! `src/ui/materialDbDialog.ts` (Kennungen, Klassen, Tabellen). Die Daten und Regeln bleiben im Fenster (toolLibrary.ts,
//! millProfiles.ts): host.data() liefert alles schon als Text (Zahlen wie String(v) im Fenster, Beispiel-Spalte fertig),
//! jede Eingabe geht unverändert an host.* und danach wird neu gezeichnet – wie render() im bisherigen Fenster.
//! Namen aus Bibliotheken kommen nur als Text in die Oberfläche (Leptos setzt sie nie als HTML).
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default, PartialEq)]
struct Mat {
    id: String,
    custom: bool,
    /// eigener Name (Feld) bzw. übersetzter Name (eingebaut)
    name: String,
    edited: bool,
    cur: bool,
    vc: String,
    #[serde(rename = "fzK")]
    fz_k: String,
    #[serde(rename = "fzMax")]
    fz_max: String,
    ap: String,
    ex: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Prof {
    id: String,
    name: String,
    #[serde(rename = "toolId")]
    tool_id: String,
    diameter: String,
    feedrate: String,
    rpm: String,
    #[serde(rename = "stepZ")]
    step_z: String,
    #[serde(rename = "plungeFeed")]
    plunge_feed: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Tool {
    id: String,
    label: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Data {
    materials: Vec<Mat>,
    profiles: Vec<Prof>,
    tools: Vec<Tool>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// neues Namensfeld zeigen, Fokus und markieren (nach dem Neuzeichnen)
fn focus_new(sel: String) {
    set_timeout(
        move || {
            let Some(el) = document().query_selector(&sel).ok().flatten() else { return };
            el.scroll_into_view_with_bool(false);
            if let Ok(inp) = el.dyn_into::<web_sys::HtmlInputElement>() {
                let _ = inp.focus();
                inp.select();
            }
        },
        std::time::Duration::ZERO,
    );
}

/// Fenster öffnen. host: data() -> JSON; setMat(id,k,v), resetMat(id), delMat(id) (fragt selbst), addMat() -> id;
/// setProf(id,k,v), delProf(id) (fragt selbst), addProf() -> id oder null
#[wasm_bindgen]
pub fn open_material_db(texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[&str]| -> JsValue {
        host.with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            let a: Vec<JsValue> = args.iter().map(|s| JsValue::from_str(s)).collect();
            f.apply(&JsValue::NULL, &a.into_iter().collect::<js_sys::Array>()).unwrap_or(JsValue::UNDEFINED)
        })
    };
    let read = move || -> Data { call("data", &[]).as_string().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() };
    // (Durchgang, Daten): jede Änderung zeichnet alle Zeilen NEU (wie innerHTML im bisherigen Fenster) – sonst
    // blieben abgelehnte Eingaben (z. B. leere Drehzahl) im Feld stehen und der Fokus bliebe in der alten Zeile
    let data = RwSignal::new((0u32, read()));
    let refresh = move || {
        data.update(|(g, d)| {
            *g += 1;
            *d = read();
        })
    };

    let mat_rows = move || {
        let (g, d) = data.get();
        d.materials.into_iter().enumerate().map(move |(i, m)| (g, i, m)).collect::<Vec<_>>()
    };
    let mat_row = move |(_, _, m): (u32, usize, Mat)| {
        let cell = |k: &'static str, v: String, step: &'static str| {
            let id = m.id.clone();
            view! { <td><input type="number" class="prop-input matdb-in" data-id=m.id.clone() data-k=k step=step min="0" value=v
            on:change=move |ev| { call("setMat", &[&id, k, &event_target_value(&ev)]); refresh(); }/></td> }
        };
        let name_cell = if m.custom {
            let id = m.id.clone();
            view! { <td><input type="text" class="prop-input matdb-name" data-id=m.id.clone() value=m.name.clone()
            on:change=move |ev| { call("setMat", &[&id, "name", &event_target_value(&ev)]); refresh(); }/></td> }
            .into_any()
        } else {
            view! { <td>{m.name.clone()}{m.edited.then(|| view! { " "<span class="tool-scope">{t("matdb.edited")}</span> })}</td> }.into_any()
        };
        let act = if m.custom {
            let id = m.id.clone();
            view! { <td><button class="btn-secondary btn-icon" data-del=m.id.clone() data-tip=t("matdb.delTip")
            on:click=move |_| { if call("delMat", &[&id]).as_bool() == Some(true) { refresh(); } }>"🗑"</button></td> }
            .into_any()
        } else if m.edited {
            let id = m.id.clone();
            view! { <td><button class="btn-secondary btn-icon" data-reset=m.id.clone() data-tip=t("matdb.resetTip")
            on:click=move |_| { call("resetMat", &[&id]); refresh(); }>"↺"</button></td> }
            .into_any()
        } else {
            view! { <td></td> }.into_any()
        };
        view! {
            <tr class=m.cur.then_some("matdb-cur")>
                {name_cell}
                {cell("vc", m.vc.clone(), "10")}{cell("fzK", m.fz_k.clone(), "0.001")}{cell("fzMax", m.fz_max.clone(), "0.005")}{cell("ap", m.ap.clone(), "0.05")}
                <td class="matdb-ex">{m.ex.clone()}</td>
                {act}
            </tr>
        }
    };
    let prof_rows = move || {
        let (g, d) = data.get();
        d.profiles.into_iter().enumerate().map(move |(i, p)| (g, i, p)).collect::<Vec<_>>()
    };
    let prof_row = move |(_, _, p): (u32, usize, Prof)| {
        let tools = data.with_untracked(|(_, d)| d.tools.clone());
        let num = |k: &'static str, v: String, step: &'static str, ph: Option<String>| {
            let id = p.id.clone();
            view! { <td><input type="number" class="prop-input matdb-in" data-p=p.id.clone() data-k=k min="0" step=step value=v placeholder=ph
            on:change=move |ev| { call("setProf", &[&id, k, &event_target_value(&ev)]); refresh(); }/></td> }
        };
        let (id_n, id_t, id_d) = (p.id.clone(), p.id.clone(), p.id.clone());
        let opts = tools
            .iter()
            .map(|tl| view! { <option value=tl.id.clone() selected=tl.id == p.tool_id>{tl.label.clone()}</option> })
            .collect_view();
        view! {
            <tr>
                <td><input type="text" class="prop-input matdb-name" data-p=p.id.clone() data-k="name" maxlength="60" value=p.name.clone()
                    on:change=move |ev| { call("setProf", &[&id_n, "name", &event_target_value(&ev)]); refresh(); }/></td>
                <td><select class="prop-input" style="width:120px;" data-p=p.id.clone() data-k="toolId"
                    on:change=move |ev| { call("setProf", &[&id_t, "toolId", &event_target_value(&ev)]); refresh(); }>
                    <option value="">"–"</option>
                    {opts}
                </select></td>
                {num("diameter", p.diameter.clone(), "0.5", Some("–".into()))}{num("feedrate", p.feedrate.clone(), "50", None)}{num("rpm", p.rpm.clone(), "500", None)}
                {num("stepZ", p.step_z.clone(), "0.1", None)}{num("plungeFeed", p.plunge_feed.clone(), "50", Some(t("mprof.auto")))}
                <td><button class="btn-secondary btn-icon" data-pdel=p.id.clone() data-tip=t("mprof.delTip")
                    on:click=move |_| { if call("delProf", &[&id_d]).as_bool() == Some(true) { refresh(); } }>"🗑"</button></td>
            </tr>
        }
    };
    let add_mat = move || {
        let id = call("addMat", &[]).as_string().unwrap_or_default();
        refresh();
        focus_new(format!(".matdb-name[data-id=\"{id}\"]"));
    };
    let add_prof = move || {
        let Some(id) = call("addProf", &[]).as_string() else { return };
        refresh();
        focus_new(format!(".matdb-name[data-p=\"{id}\"]"));
    };
    dlg::open(move || {
        view! {
            <div id="matdb-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3>{format!("📚 {}", t("matdb.title"))}</h3>
                    <h4 style="margin:10px 0 2px;">{t("mprof.own")}</h4>
                    <div class="dlg-hint">{t("mprof.dbDesc")}</div>
                    <div class="matdb-wrap" style="max-height:26vh;"><table class="matdb">
                        <thead><tr>
                            <th>{t("mprof.name")}</th>
                            <th data-tip=t("mprof.toolTip")>{t("mprof.tool")}</th>
                            <th data-tip=t("mprof.diaTip")>"Ø"<br/><small>"mm"</small></th>
                            <th>{t("mprof.feed")}<br/><small>"mm/min"</small></th>
                            <th>{t("mprof.rpm")}<br/><small>{t("unit.rpm")}</small></th>
                            <th>{t("matdb.ap")}<br/><small>"mm"</small></th>
                            <th data-tip=t("mprof.plungeTip")>{t("mprof.plunge")}<br/><small>"mm/min"</small></th>
                            <th></th>
                        </tr></thead>
                        <tbody id="mprof-body"><For each=prof_rows key=|(g, i, _)| (*g, *i) children=prof_row/></tbody>
                    </table></div>
                    <div class="dlg-buttons"><button id="mprof-add" class="btn-secondary" data-tip=t("mprof.addTip") on:click=move |_| add_prof()>{format!("＋ {}", t("mprof.add"))}</button></div>
                    <h4 style="margin:10px 0 2px;">{t("matdb.title")}</h4>
                    <div class="dlg-hint">{t("matdb.desc")}</div>
                    <div class="matdb-wrap" style="max-height:30vh;"><table class="matdb">
                        <thead><tr>
                            <th>{t("matdb.name")}</th>
                            <th data-tip=t("matdb.vcTip")>"vc"<br/><small>"m/min"</small></th>
                            <th data-tip=t("matdb.fzKTip")>"fz"<br/><small>"× Ø"</small></th>
                            <th data-tip=t("matdb.fzMaxTip")>"fz max"<br/><small>"mm"</small></th>
                            <th data-tip=t("matdb.apTip")>{t("matdb.ap")}<br/><small>"× Ø"</small></th>
                            <th data-tip=t("matdb.exTip")>{t("matdb.ex")}<br/><small>"Ø6 · Z2"</small></th>
                            <th></th>
                        </tr></thead>
                        <tbody id="matdb-body"><For each=mat_rows key=|(g, i, _)| (*g, *i) children=mat_row/></tbody>
                    </table></div>
                    <div class="dlg-hint">{t("matdb.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="matdb-add" class="btn-secondary" on:click=move |_| add_mat()>{format!("＋ {}", t("matdb.add"))}</button>
                        <button id="matdb-close" class="btn-primary" style="margin-left:auto;" on:click=move |_| dlg::close()>{t("dlg.close")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
