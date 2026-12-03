//! SCHRIFTEN-FENSTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/fontTester.ts` (Kennungen,
//! Klassen): Leiste mit Text, Suche, Größe, Spalten, gefüllt; links Filter, „Passt der Fräser?“, eigene Schriften;
//! rechts die Kacheln. Schriften sammeln, filtern, laden, messen und wählen macht das Fenster (host) – Rust zeichnet,
//! meldet Eingaben und zeigt, was zurückkommt. Schriftnamen kommen aus dem System oder aus Dateien: nur als Text.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct FBtn {
    v: String,
    label: String,
    n: u32,
    on: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Groups {
    show: Vec<FBtn>,
    cat: Vec<FBtn>,
    src: Vec<FBtn>,
}
#[derive(Deserialize, Clone)]
struct Tile {
    family: String,
    sub: String,
    fav: bool,
    del: bool,
}
#[derive(Deserialize)]
struct Render {
    gen: u32,
    groups: Groups,
    sample: String,
    count: String,
    tiles: Vec<Tile>,
}
#[derive(Deserialize)]
struct TileUpd {
    gen: u32,
    i: usize,
    font: Option<String>,
    fit: Option<String>,
    cls: Option<String>,
    gone: Option<bool>,
    fav: Option<bool>,
}
#[derive(Deserialize, Default)]
struct Tell {
    render: Option<Render>,
    tile: Option<TileUpd>,
    groups: Option<Groups>,
    count: Option<String>,
    search: Option<String>,
}
#[derive(Deserialize)]
struct Init {
    text: String,
    cols: u32,
    size: u32,
    filled: bool,
    d: String,
    h: String,
    head: String,
}

/// Signale einer Kachel (Schrift geladen, Fräser-Prüfung, weg, Favorit)
#[derive(Clone, Copy)]
struct TileSig {
    font: RwSignal<String>,
    fit: RwSignal<(String, String)>,
    gone: RwSignal<bool>,
    fav: RwSignal<bool>,
}
thread_local! {
    /// (Zeichnung, Kachel) → ihre Signale, solange die Kachel im Fenster ist
    static TILES: RefCell<HashMap<(u32, usize), TileSig>> = RefCell::new(HashMap::new());
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = document().get_element_by_id(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_font_tester() {
    dlg::close();
}

/// Fenster öffnen. init: {text, cols, size, filled, d, h, head}. host: bind(cb), start(), text(v), search(v), cols(v), size(v),
/// fill(on), pl(on), fit(on), num(k,v), filter(key,v), star(i), del(i), pick(i), add(), close()
#[wasm_bindgen]
pub fn open_font_tester(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    let cols = RwSignal::new(init.cols);
    let size = RwSignal::new(init.size);
    let filled = RwSignal::new(init.filled);
    // Listen mit Zähler: jede neue Liste zeichnet alles neu (wie im bisherigen Fenster)
    let groups = RwSignal::new((0u32, Groups::default()));
    let tiles = RwSignal::new((0u32, Vec::<Tile>::new()));
    let sample = RwSignal::new(String::new());
    let count = RwSignal::new(String::new());

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(r) = m.render {
            let _ = sample.try_set(r.sample);
            let _ = count.try_set(r.count);
            let _ = groups.try_update(|(n, g)| {
                *n += 1;
                *g = r.groups;
            });
            let _ = tiles.try_set((r.gen, r.tiles));
        }
        if let Some(g) = m.groups {
            let _ = groups.try_update(|(n, x)| {
                *n += 1;
                *x = g;
            });
        }
        if let Some(c) = m.count {
            let _ = count.try_set(c);
        }
        if let Some(u) = m.tile {
            if let Some(sig) = TILES.with(|x| x.borrow().get(&(u.gen, u.i)).copied()) {
                if let Some(f) = u.font {
                    let _ = sig.font.try_set(f);
                }
                if let Some(f) = u.fit {
                    let _ = sig.fit.try_set((f, u.cls.unwrap_or_default()));
                }
                if let Some(g) = u.gone {
                    let _ = sig.gone.try_set(g);
                }
                if let Some(f) = u.fav {
                    let _ = sig.fav.try_set(f);
                }
            }
        }
        if let Some(v) = m.search {
            set_prop("ft-search", "value", &s(&v));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let tile_view = move |gen: u32, i: usize, f: Tile| {
        let sig = TileSig {
            font: RwSignal::new(String::new()),
            fit: RwSignal::new((String::new(), String::new())),
            gone: RwSignal::new(false),
            fav: RwSignal::new(f.fav),
        };
        TILES.with(|x| x.borrow_mut().insert((gen, i), sig));
        on_cleanup(move || {
            TILES.with(|x| x.borrow_mut().remove(&(gen, i)));
        });
        let idx = JsValue::from_f64(i as f64);
        let (i1, i2, i3, i4) = (idx.clone(), idx.clone(), idx.clone(), idx);
        let has_del = f.del;
        let family = f.family.clone();
        let txt = sample.get_untracked();
        view! {
            <Show when=move || !sig.gone.get()>
                <div class="ft-tile" tabindex="0" role="button" aria-label=family.clone()
                    on:click={ let i = i1.clone(); move |_| { call("pick", &[i.clone()]); } }
                    on:keydown={ let i = i4.clone(); move |ev: web_sys::KeyboardEvent| {
                        if ev.target() == ev.current_target() && (ev.key() == "Enter" || ev.key() == " ") { ev.prevent_default(); call("pick", &[i.clone()]); }
                    } }>
                    <span class=move || if filled.get() { "ft-sample" } else { "ft-sample ft-outline" }
                        style:font-size=move || format!("{}px", size.get())
                        style:font-family=move || sig.font.get()>{txt.clone()}</span>
                    <small><b>{family.clone()}</b><span>{f.sub.clone()}</span>
                        <span class=move || sig.fit.with(|x| x.1.clone()) prop:textContent=move || sig.fit.with(|x| x.0.clone())></span></small>
                    <button type="button" class=move || if sig.fav.get() { "ft-star on" } else { "ft-star" } aria-label=t("ft.favs")
                        on:click={ let i = i2.clone(); move |ev| { ev.stop_propagation(); call("star", &[i.clone()]); } }
                        prop:textContent=move || if sig.fav.get() { "★" } else { "☆" }></button>
                    {has_del.then(|| { let i = i3.clone(); view! {
                        <button type="button" class="ft-del" aria-label=t("lathe.remove")
                            on:click=move |ev| { ev.stop_propagation(); call("del", &[i.clone()]); }>"🗑"</button>
                    } })}
                </div>
            </Show>
        }
    };
    let fbtns = move |key: &'static str, pick: fn(&Groups) -> Vec<FBtn>| {
        view! {
            <For each=move || { let (n, g) = groups.get(); pick(&g).into_iter().enumerate().map(move |(i, b)| (n, i, b)).collect::<Vec<_>>() }
                key=|(n, i, _)| (*n, *i)
                children=move |(_, _, b)| view! {
                    <button type="button" class=if b.on { "ft-fbtn on" } else { "ft-fbtn" }
                        on:click={ let v = b.v.clone(); move |_| { call("filter", &[s(key), s(&v)]); } }><span>{b.label}</span><small>{b.n.to_string()}</small></button>
                }/>
        }
    };
    let head = init.head.clone();

    dlg::open(move || {
        let grid = view! {
            <For each=move || { let (n, v) = tiles.get(); v.into_iter().enumerate().map(move |(i, r)| (n, i, r)).collect::<Vec<_>>() }
                key=|(n, i, _)| (*n, *i) children=move |(n, i, r)| tile_view(n, i, r)/>
        };
        view! {
            <div id="font-test-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box ft-box" role="dialog">
                    <h3 inner_html=head></h3>
                    <div class="dlg-hint">{t("ft.desc")}</div>
                    <div class="ft-bar">
                        <input id="ft-text" type="text" maxlength="60" aria-label=t("ft.sampleLabel")
                            on:input=move |ev| { call("text", &[s(&event_target_value(&ev))]); }/>
                        <input id="ft-search" class="prop-input" type="search" placeholder=t("text.fontSearch")
                            on:input=move |ev| { call("search", &[s(&event_target_value(&ev))]); }/>
                        <label>{format!("{} ", t("ft.size"))}<input id="ft-size" type="range" min="14" max="90" step="1"
                            on:input=move |ev| { let v = event_target_value(&ev); if let Ok(x) = v.parse() { size.set(x); } call("size", &[s(&v)]); }/></label>
                        <label>{format!("{} ", t("ft.cols"))}<input id="ft-cols" type="range" min="1" max="6" step="1"
                            on:input=move |ev| { let v = event_target_value(&ev); if let Ok(x) = v.parse() { cols.set(x); } call("cols", &[s(&v)]); }/></label>
                        <label><input id="ft-fill" type="checkbox" style="width:auto;"
                            on:change=move |ev| { let on = event_target_checked(&ev); filled.set(on); call("fill", &[JsValue::from_bool(on)]); }/>{format!(" {}", t("ft.filled"))}</label>
                    </div>
                    <div class="ft-main">
                        <div class="ft-side">
                            <div class="c3d-sec">{t("ft.show")}</div><div id="ft-f-show" class="ft-filter">{fbtns("show", |g| g.show.clone())}</div>
                            <div class="c3d-sec">{t("ft.kind")}</div><div id="ft-f-cat" class="ft-filter">{fbtns("cat", |g| g.cat.clone())}</div>
                            <div class="c3d-sec">{t("ft.source")}</div><div id="ft-f-src" class="ft-filter">{fbtns("src", |g| g.src.clone())}</div>
                            <label class="ft-check"><input id="ft-pl" type="checkbox"
                                on:change=move |ev| { call("pl", &[JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t("ft.polish"))}</label>
                            <div class="c3d-sec">{t("ft.fitTitle")}</div>
                            <label class="ft-check" data-tip=t("ft.fitTip")><input id="ft-fit" type="checkbox"
                                on:change=move |ev| { call("fit", &[JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t("ft.fitOnly"))}</label>
                            <div class="dlg-row"><span>{t("ft.fitD")}</span><span class="dlg-num"><input id="ft-d" type="number" min="0.1" max="30" step="0.1" class="prop-input"
                                on:input=move |ev| { call("num", &[s("d"), s(&event_target_value(&ev))]); }/><em>"mm"</em></span></div>
                            <div class="dlg-row"><span>{t("ft.fitH")}</span><span class="dlg-num"><input id="ft-h" type="number" min="1" max="2000" step="1" class="prop-input"
                                on:input=move |ev| { call("num", &[s("h"), s(&event_target_value(&ev))]); }/><em>"mm"</em></span></div>
                            <button id="ft-add" class="btn-primary btn-compact" style="margin-top:10px;" data-tip=t("ft.addTip")
                                on:click=move |_| { call("add", &[]); }>{format!("＋ {}", t("ft.add"))}</button>
                            <div class="dlg-hint">{t("ft.licHint")}</div>
                        </div>
                        <div style="display:flex;flex-direction:column;min-width:0;min-height:0;">
                            <div id="ft-count" class="dlg-hint" prop:textContent=move || count.get()></div>
                            <div class="ft-grid" id="ft-grid" style:grid-template-columns=move || format!("repeat({}, minmax(0, 1fr))", cols.get())>{grid}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons" style="justify-content:flex-end;"><button id="ft-close" class="btn-secondary" on:click=move |_| { call("close", &[]); }>{t("upd.close")}</button></div>
                </div>
            </div>
        }
    })?;
    // Startwerte wie bisher über .value/.checked
    set_prop("ft-text", "value", &s(&init.text));
    set_prop("ft-cols", "value", &s(&init.cols.to_string()));
    set_prop("ft-size", "value", &s(&init.size.to_string()));
    set_prop("ft-fill", "checked", &JsValue::from_bool(init.filled));
    set_prop("ft-d", "value", &s(&init.d));
    set_prop("ft-h", "value", &s(&init.h));
    call("start", &[]);
    if let Some(e) = document()
        .get_element_by_id("ft-text")
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        let _ = e.focus();
        e.select();
    }
    Ok(())
}
