//! SCHRIFTAUSWAHL ALS RUST-TEIL (Schalter „Rust“). Gleiche Teile und Klassen wie `src/editor/fontPicker.ts`: Knopf mit
//! dem Namen der Schrift (in der Schrift selbst geschrieben), Klick öffnet die Liste mit Suchfeld und den Gruppen
//! Favoriten, Mitgeliefert, Eigene Dateien und System. Rust hält den Zustand, sucht, gruppiert, sortiert die
//! Systemschriften (localeCompare wie bisher) und wertet Klicks und Tasten aus. Das Fenster (host) liefert nur, was im
//! Browser bzw. in Tauri liegt: eigene Schriften und Favoriten, den Vorschau-Namen einer Schrift, die Systemschriften,
//! den Datei-Dialog und das Einlesen. Schriftnamen kommen aus dem System oder aus Dateinamen: nur als Text.
use js_sys::{Array, Function, Object, Promise, Reflect};
use leptos::html::{Button, Input, Span};
use leptos::prelude::*;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

#[derive(Deserialize, Clone)]
struct Bundled {
    family: String,
    cat: String,
}

#[derive(Deserialize)]
struct Init {
    initial: String,
    bundled: Vec<Bundled>,
}

thread_local! {
    /// gebaute Auswahlen (Element → Leptos-Griff). Ist das Element nicht mehr auf der Seite (Fenster zu), wird der Griff
    /// beim nächsten Bauen freigegeben
    static PICKERS: RefCell<Vec<(web_sys::Element, Box<dyn std::any::Any>)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, PartialEq)]
enum Src {
    Bundled,
    System,
    Custom,
}

impl Src {
    fn name(self) -> &'static str {
        match self {
            Src::Bundled => "bundled",
            Src::System => "system",
            Src::Custom => "custom",
        }
    }
}

fn call(host: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = Reflect::get(host, &name.into())?.dyn_into()?;
    f.apply(host, &args.iter().collect::<Array>())
}

/// Liste oder Menge aus dem Fenster als Texte (Array.from: Reihenfolge wie dort)
fn strings(v: &JsValue) -> Vec<String> {
    if v.is_null() || v.is_undefined() {
        return Vec::new();
    }
    Array::from(v).iter().filter_map(|x| x.as_string()).collect()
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

/// sortiert wie `a.localeCompare(b)` im Fenster
fn sort_locale(names: &mut [String]) {
    let (loc, opt) = (Array::new(), Object::new());
    names.sort_by(|a, b| js_sys::JsString::from(a.as_str()).locale_compare(b, &loc, &opt).cmp(&0));
}

/// Schriftauswahl in `el` bauen. init: {initial, bundled: [{family, cat}]}, texts: Schlüssel → Text (text.font…, text.cat.…,
/// ft.favs), host: {custom(), favs(), preview(family, source), loadUser(family) → Promise|null, system(refresh) → Promise<Namen>,
/// choose() → Promise<Pfade|null>, add(Pfade) → Promise<Namen>, change(family)}. Gibt {get(), setMissing(bool)} zurück.
#[wasm_bindgen]
pub fn font_picker(el: web_sys::HtmlElement, init: &str, texts: &str, host: JsValue) -> Result<JsValue, JsValue> {
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let tx: HashMap<String, String> = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let root: web_sys::Element = el.clone().into();
    // alte Auswahl in diesem Element und Auswahlen geschlossener Fenster freigeben
    let old: Vec<Box<dyn std::any::Any>> = PICKERS.with(|p| {
        let mut p = p.borrow_mut();
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for (e, h) in p.drain(..) {
            if e == root || !e.is_connected() {
                out.push(h);
            } else {
                keep.push((e, h));
            }
        }
        *p = keep;
        out
    });
    drop(old);
    el.class_list().add_1("fp")?;
    el.set_inner_html("");

    type Out = (RwSignal<String>, RwSignal<Option<bool>>);
    let out: Rc<RefCell<Option<Out>>> = Rc::default();
    let out2 = out.clone();
    let root2 = root.clone();
    let handle = leptos::mount::mount_to(el, move || view(init, tx, host, root2, out2));
    PICKERS.with(|p| p.borrow_mut().push((root, Box::new(handle))));

    let (value, missing) = (*out.borrow()).ok_or("font picker")?;
    let res = Object::new();
    let get = Closure::<dyn Fn() -> String>::new(move || value.try_get_untracked().unwrap_or_default()).into_js_value();
    let set_missing = Closure::<dyn Fn(bool)>::new(move |m: bool| {
        let _ = missing.try_set(Some(m));
    })
    .into_js_value();
    Reflect::set(&res, &"get".into(), &get)?;
    Reflect::set(&res, &"setMissing".into(), &set_missing)?;
    Ok(res.into())
}

fn view(
    init: Init,
    tx: HashMap<String, String>,
    host: JsValue,
    root: web_sys::Element,
    out: Rc<RefCell<Option<(RwSignal<String>, RwSignal<Option<bool>>)>>>,
) -> impl IntoView {
    let host = StoredValue::new_local(host);
    let root = StoredValue::new_local(root);
    let tx = StoredValue::new(tx);
    let bundled = StoredValue::new(init.bundled);
    let t = move |k: &str| tx.with_value(|m| m.get(k).cloned().unwrap_or_else(|| k.to_string()));

    let value = RwSignal::new(init.initial);
    let missing = RwSignal::new(None::<bool>);
    *out.borrow_mut() = Some((value, missing));
    let open = RwSignal::new(false);
    // die Liste entsteht erst beim ersten Öffnen (vorher lädt die WebView keine Vorschau-Schriften)
    let shown = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let sys = RwSignal::new(None::<Vec<String>>);
    // neu zeichnen beim Öffnen (eigene Schriften und Favoriten können sich geändert haben)
    let tick = RwSignal::new(0u32);
    let hint = RwSignal::new(None::<String>);
    let listener = StoredValue::new_local(None::<Function>);
    let btn = NodeRef::<Button>::new();
    let search = NodeRef::<Input>::new();

    let custom = move || host.with_value(|h| call(h, "custom", &[]).map(|v| strings(&v)).unwrap_or_default());
    let is_bundled = move |f: &str| bundled.with_value(|b| b.iter().any(|x| x.family == f));
    let source_of = move |f: &str, custom: &[String]| {
        if is_bundled(f) {
            Src::Bundled
        } else if custom.iter().any(|c| c == f) {
            Src::Custom
        } else {
            Src::System
        }
    };
    let preview = move |f: &str, s: Src| {
        host.with_value(|h| {
            call(h, "preview", &[JsValue::from_str(f), JsValue::from_str(s.name())])
                .ok()
                .and_then(|v| v.as_string())
        })
        .unwrap_or_default()
    };

    let close = move || {
        let _ = open.try_set(false);
        if let Some(f) = listener.get_value() {
            let _ = web_sys::window()
                .unwrap()
                .document()
                .unwrap()
                .remove_event_listener_with_callback_and_bool("mousedown", &f, true);
        }
    };
    let pick = move |f: String| {
        let _ = value.try_set(f.clone());
        close();
        host.with_value(|h| {
            let _ = call(h, "change", &[JsValue::from_str(&f)]);
        });
    };
    let on_outside = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
        let node = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
        if !root.with_value(|r| r.contains(node.as_ref())) {
            close();
        }
    })
    .into_js_value()
    .unchecked_into::<Function>();
    listener.set_value(Some(on_outside));

    let load_system = move |refresh: bool| {
        sys.set(None);
        let p = host.with_value(|h| call(h, "system", &[JsValue::from_bool(refresh)]).ok());
        if let Some(p) = p.and_then(|p| p.dyn_into::<Promise>().ok()) {
            spawn_local(async move {
                if let Ok(v) = JsFuture::from(p).await {
                    let mut names = strings(&v);
                    sort_locale(&mut names);
                    let _ = sys.try_set(Some(names));
                }
            });
        }
    };
    let open_panel = move || {
        open.set(true);
        shown.set(true);
        query.set(String::new());
        if sys.get_untracked().is_none() {
            load_system(false);
        }
        tick.update(|n| *n += 1);
        if let Some(f) = listener.get_value() {
            let _ = web_sys::window()
                .unwrap()
                .document()
                .unwrap()
                .add_event_listener_with_callback_and_bool("mousedown", &f, true);
        }
        // erst nach dem Zeichnen (vorher ist das Feld noch versteckt)
        spawn_local(async move {
            if let Some(s) = search.get_untracked() {
                let _ = s.focus();
            }
        });
    };

    // gewählte Schrift in der Liste sichtbar machen (nach dem Zeichnen)
    Effect::new(move |_| {
        tick.track();
        query.track();
        sys.track();
        value.track();
        if !shown.get() {
            return;
        }
        spawn_local(async move {
            if let Some(el) = root.with_value(|r| r.query_selector(".fp-sel").ok().flatten()) {
                let o = web_sys::ScrollIntoViewOptions::new();
                o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                el.scroll_into_view_with_scroll_into_view_options(&o);
            }
        });
    });

    // Systemschriften schon im Hintergrund suchen, damit die Liste beim Öffnen bereit ist
    if let Some(p) = host
        .with_value(|h| call(h, "system", &[JsValue::FALSE]).ok())
        .and_then(|p| p.dyn_into::<Promise>().ok())
    {
        spawn_local(async move {
            if let Ok(v) = JsFuture::from(p).await {
                let mut names = strings(&v);
                sort_locale(&mut names);
                let _ = sys.try_set(Some(names));
            }
        });
    }

    let item = move |family: String, src: Src, tag: Option<String>| {
        let sel = family == value.get_untracked();
        let name = NodeRef::<Span>::new();
        let style = preview(&family, src);
        if src == Src::Custom {
            let p = host.with_value(|h| call(h, "loadUser", &[JsValue::from_str(&family)]).ok());
            if let Some(p) = p.and_then(|p| p.dyn_into::<Promise>().ok()) {
                let fam = family.clone();
                spawn_local(async move {
                    if JsFuture::from(p).await.is_ok() {
                        if let Some(n) = name.get_untracked() {
                            let n: &web_sys::HtmlElement = n.unchecked_ref();
                            let _ = n.style().set_property("font-family", &preview(&fam, Src::Custom));
                        }
                    }
                });
            }
        }
        let f2 = family.clone();
        view! {
            <div class=if sel { "fp-item fp-sel" } else { "fp-item" } on:click=move |_| pick(f2.clone())>
                <span class="fp-iname" node_ref=name style:font-family=style>{family}</span>
                {tag.map(|g| view! { <span class="fp-tag">{g}</span> })}
            </div>
        }
        .into_any()
    };
    let heading = |text: String| view! { <div class="fp-group">{text}</div> }.into_any();
    let empty = |text: String| view! { <div class="fp-empty">{text}</div> }.into_any();

    // wie bisher: neu gezeichnet beim Öffnen, Suchen und wenn die Systemschriften da sind (nicht nach einer Wahl – die
    // Liste ist dann zu)
    let list = move || {
        tick.track();
        if !shown.get() {
            return Vec::new();
        }
        let q = query.get().trim().to_lowercase();
        let matches = |f: &str| q.is_empty() || f.to_lowercase().contains(&q);
        let sys_names = sys.get();
        let cust = custom();
        let favs = host.with_value(|h| call(h, "favs", &[]).map(|v| strings(&v)).unwrap_or_default());
        let mut rows: Vec<AnyView> = Vec::new();
        let mut count = 0;
        let fav: Vec<String> = favs
            .into_iter()
            .filter(|f| matches(f) && (is_bundled(f) || cust.contains(f) || sys_names.as_ref().is_some_and(|s| s.contains(f))))
            .collect();
        if !fav.is_empty() {
            rows.push(heading(format!("★ {}", t("ft.favs"))));
            for f in fav {
                let s = source_of(&f, &cust);
                rows.push(item(f, s, None));
                count += 1;
            }
        }
        let bund: Vec<Bundled> = bundled.with_value(|b| {
            b.iter()
                .filter(|b| matches(&b.family) || matches(&t(&format!("text.cat.{}", b.cat))))
                .cloned()
                .collect()
        });
        if !bund.is_empty() {
            rows.push(heading(t("text.fontBundled")));
            for b in bund {
                let tag = t(&format!("text.cat.{}", b.cat));
                rows.push(item(b.family, Src::Bundled, Some(tag)));
                count += 1;
            }
        }
        let own: Vec<String> = cust.iter().filter(|f| matches(f)).cloned().collect();
        if !own.is_empty() {
            rows.push(heading(t("text.fontCustom")));
            for f in own {
                rows.push(item(f, Src::Custom, None));
                count += 1;
            }
        }
        match sys_names {
            None => {
                rows.push(heading(t("text.fontSystem")));
                rows.push(empty(t("text.fontLoading")));
            }
            Some(names) => {
                let found: Vec<String> = names.into_iter().filter(|f| matches(f)).collect();
                if !found.is_empty() {
                    rows.push(heading(format!("{} ({})", t("text.fontSystem"), found.len())));
                    for f in found {
                        rows.push(item(f, Src::System, None));
                        count += 1;
                    }
                }
                if count == 0 {
                    rows.push(empty(t("text.fontNone")));
                }
            }
        }
        rows
    };

    let on_key = move |e: web_sys::KeyboardEvent| match e.key().as_str() {
        "Escape" => {
            e.stop_propagation();
            close();
            if let Some(b) = btn.get_untracked() {
                let _ = b.focus();
            }
        }
        "Enter" => {
            e.prevent_default();
            let first = root
                .with_value(|r| r.query_selector(".fp-iname").ok().flatten())
                .and_then(|n| n.text_content());
            if let Some(f) = first.filter(|f| !f.is_empty()) {
                pick(f);
            }
        }
        _ => {}
    };
    let on_file = move |_| {
        let Some(p) = host
            .with_value(|h| call(h, "choose", &[]).ok())
            .and_then(|p| p.dyn_into::<Promise>().ok())
        else {
            return;
        };
        spawn_local(async move {
            let sel = match JsFuture::from(p).await {
                Ok(v) if !v.is_null() && !v.is_undefined() => v,
                Ok(_) => return,
                Err(e) => {
                    web_sys::console::warn_2(&"font dialog".into(), &e);
                    return;
                }
            };
            let added = match host
                .with_value(|h| call(h, "add", &[sel]))
                .and_then(|p| p.dyn_into::<Promise>().map_err(JsValue::from))
            {
                Ok(p) => JsFuture::from(p).await.map(|v| strings(&v)).map_err(|e| js_str(&e)),
                Err(e) => Err(js_str(&e)),
            };
            match added {
                Ok(names) if !names.is_empty() => pick(names[0].clone()),
                Ok(_) => {
                    let _ = hint.try_set(Some(t("text.fontLoadError").replace("{e}", "Error: no-font")));
                }
                Err(e) => {
                    let _ = hint.try_set(Some(t("text.fontLoadError").replace("{e}", &e)));
                }
            }
        });
    };

    let name_style = move || {
        let v = value.get();
        let cust = custom();
        preview(&v, source_of(&v, &cust))
    };
    view! {
        <button
            type="button"
            class="fp-btn"
            class:fp-missing=move || missing.get() == Some(true)
            node_ref=btn
            title=move || missing.get().map(|m| if m { t("text.fontMissingShort") } else { String::new() })
            on:click=move |_| if open.get_untracked() { close() } else { open_panel() }
        >
            <span class="fp-name" style:font-family=name_style>{move || value.get()}</span>
            <span class="fp-arrow">"▾"</span>
        </button>
        <div class="fp-panel" hidden=move || !open.get()>
            <div class="fp-top">
                <input
                    class="fp-search"
                    type="search"
                    placeholder=t("text.fontSearch")
                    node_ref=search
                    prop:value=move || query.get()
                    on:input=move |e| query.set(event_target_value(&e))
                    on:keydown=on_key
                />
                <button type="button" class="fp-refresh" title=t("text.fontRefresh") on:click=move |_| load_system(true)>
                    "↻"
                </button>
            </div>
            <div class="fp-list">{list}</div>
            <div class="fp-foot">
                <button type="button" class="fp-file" on:click=on_file>
                    {format!("📂 {}", t("text.fontLoadFile"))}
                </button>
                <div class="fp-hint">{move || hint.get().unwrap_or_else(|| t("text.fontInstallHint"))}</div>
            </div>
        </div>
    }
}
