//! BEFEHLSSUCHE (Strg+K / Cmd+K) ALS RUST-FENSTER – vorher openCommandPalette in src/ui/commandPalette.ts, die Suche in
//! src/commandSearch.ts und labelOf in src/ui/flyout.ts. Die Liste kommt aus den vorhandenen Knöpfen der Leisten;
//! ausgeführt wird per Klick auf den Knopf, also genau das, was der Knopf sonst auch tut. Die Trefferliste zeichnet
//! weiter mount_cmdk_rows (menuw.rs). Texte, Großschreibung, Akzente und Sortierung gehen über dieselben
//! Browser-Funktionen wie vorher (toLowerCase, normalize, localeCompare, dieselben Muster), damit es genau gleich sucht.
use crate::fixw::Host;
use js_sys::{Array, JsString, Object, Reflect, RegExp};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement};

/// Wichtige Knöpfe außerhalb der Leisten: Selektor + Name
const EXTRAS: &[(&str, &str)] = &[
    ("#btn-to-machine", "rp.toMachine"),
    ("#btn-simulate", "rp.simulate"),
    ("#btn-cost", "cost.button"),
    ("#btn-save-gcode", "rp.saveGcode"),
    ("#btn-load-gcode", "rp.loadGcode"),
    (".mw-open", "mw.open"),
    (r#".tab-navigation [data-tab="tab-sim"]"#, "nav.sim"),
    (r#".tab-navigation [data-tab="tab-program"]"#, "nav.library"),
    (r#".tab-navigation [data-tab="tab-calibrate"]"#, "nav.calibrate"),
    (r#".tab-navigation [data-tab="tab-flash"]"#, "nav.flash"),
    (r#".tab-navigation [data-tab="tab-wiring"]"#, "nav.wiring"),
];

struct Entry {
    el: HtmlElement,
    name: String,
    key: String,
    more: String,
}

fn doc() -> Option<web_sys::Document> {
    web_sys::window().and_then(|w| w.document())
}
fn qs(sel: &str) -> Option<HtmlElement> {
    doc()?.query_selector(sel).ok().flatten()?.dyn_into().ok()
}

/// Name und Tastenkürzel aus dem Hinweistext eines Knopfs (wie labelOf in src/ui/flyout.ts):
/// nur echte Tastenkürzel – einzelner Buchstabe, F-Taste oder Strg/Shift/Alt+… (nicht „(Fase)“)
pub(crate) fn label_of(tip: &str) -> (String, String) {
    let re = RegExp::new(r"\(((?:Strg|Ctrl|Cmd|Shift|Alt)\+[^()]{1,16}|[A-Z]|F\d{1,2}|Entf|Del)\)", "");
    let key = re.exec(tip).map(|m| m.get(1)).and_then(|v| v.as_string()).unwrap_or_default();
    let parts = JsString::from(tip).split_by_pattern(&RegExp::new(r"\s+[–—-]\s+|:\s|\s\(", ""));
    let name = String::from(JsString::from(parts.get(0)).trim());
    (if name.is_empty() { tip.to_string() } else { name }, key)
}

/// Kleinschreibung, ohne Akzente: „Fräsen“ = „frasen“, „Łuk“ = „luk“ (wie foldText in src/commandSearch.ts)
pub(crate) fn fold_text(s: &str) -> String {
    let f = JsString::from(s)
        .to_lower_case()
        .replace_all("ß", "ss")
        .replace_all("ł", "l")
        .normalize("NFD");
    String::from(f).chars().filter(|c| !('\u{0300}'..='\u{036f}').contains(c)).collect()
}

/// steht w in name am Anfang oder hinter einem Zeichen, das kein a-z / 0-9 ist?
fn word_start(name: &str, w: &str) -> bool {
    let mut prev: Option<char> = None;
    for (i, c) in name.char_indices() {
        if name[i..].starts_with(w) && !prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
            return true;
        }
        prev = Some(c);
    }
    false
}

/// Punkte für einen Treffer, 0 = kein Treffer. Alle Suchwörter müssen vorkommen
pub(crate) fn score_item(name: &str, more: &str, query: &str) -> u32 {
    let words: Vec<String> = JsString::from(fold_text(query))
        .split_by_pattern(&RegExp::new(r"\s+", ""))
        .iter()
        .filter_map(|w| w.as_string())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return 1;
    }
    let (name, more) = (fold_text(name), fold_text(more));
    let mut total = 0;
    for w in &words {
        if name.starts_with(w.as_str()) {
            total += 100;
        } else if word_start(&name, w) {
            total += 60;
        } else if name.contains(w.as_str()) {
            total += 30;
        } else if more.contains(w.as_str()) {
            total += 10;
        } else {
            return 0;
        }
    }
    total
}

/// Treffer (Nummern), die besten zuerst; bei gleichen Punkten nach Namen. Leere Suche: alles nach Namen
fn search(all: &[Entry], query: &str) -> Vec<usize> {
    let mut hits: Vec<(usize, u32)> = all
        .iter()
        .enumerate()
        .map(|(i, e)| (i, score_item(&e.name, &e.more, query)))
        .filter(|x| x.1 > 0)
        .collect();
    hits.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| {
            JsString::from(all[a.0].name.as_str())
                .locale_compare(&all[b.0].name, &Array::new(), &Object::new())
                .cmp(&0)
        })
    });
    hits.into_iter().map(|x| x.0).collect()
}

fn collect(h: &Host) -> Vec<Entry> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    let Some(d) = doc() else { return out };
    if let Ok(list) = d.query_selector_all("#dynamic-cam-panel [data-tool], #dynamic-cam-panel [data-cmd], #editor-toolbar [data-cmd]") {
        for i in 0..list.length() {
            let Some(el) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            if el.has_attribute("data-fly-btn") {
                continue; // Gruppen-Knopf: der Eintrag steht in seiner Liste
            }
            let id = match el.dataset().get("cmd").filter(|c| !c.is_empty()) {
                Some(c) => format!("c:{c}"),
                None => format!("t:{}", el.dataset().get("tool").unwrap_or_else(|| "undefined".into())),
            };
            if !seen.insert(id) {
                continue;
            }
            let tip = el.get_attribute("data-tip").unwrap_or_default();
            let (name, key) = label_of(&tip);
            out.push(Entry { el, name, key, more: tip });
        }
    }
    for (sel, key) in EXTRAS {
        if let Some(el) = qs(sel) {
            out.push(Entry {
                el,
                name: h.t(key),
                key: String::new(),
                more: String::new(),
            });
        }
    }
    out
}

fn run(el: &HtmlElement) {
    // Knöpfe auf der Zeichenfläche und rechts: erst in den Entwurf wechseln
    if doc()
        .and_then(|d| d.get_element_by_id("tab-cam"))
        .is_some_and(|c| c.contains(Some(el)))
    {
        if let Some(b) = qs(r#".tab-navigation [data-tab="tab-cam"]"#) {
            b.click();
        }
        if let Some(page) = el.closest(".rp-page").ok().flatten() {
            if let Some(b) = qs(&format!(r#".rp-tab[data-rp="{}"]"#, page.id())) {
                b.click();
            }
        }
    }
    el.click();
}

struct St {
    all: Vec<Entry>,
    shown: RefCell<Vec<usize>>,
    cur: Cell<usize>,
    ov: Element,
    input: HtmlInputElement,
    list: HtmlElement,
    rows_host: RefCell<JsValue>,
}

impl St {
    fn mark(&self) {
        if let Ok(rows) = self.list.query_selector_all(".cmdk-row") {
            for i in 0..rows.length() {
                let Some(r) = rows.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let on = i as usize == self.cur.get();
                let _ = r.class_list().toggle_with_force("active", on);
                if on {
                    let o = web_sys::ScrollIntoViewOptions::new();
                    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    r.scroll_into_view_with_scroll_into_view_options(&o);
                }
            }
        }
    }
    fn close(&self) {
        self.ov.remove();
    }
    fn go(&self, i: usize) {
        let Some(&n) = self.shown.borrow().get(i) else { return };
        self.close();
        run(&self.all[n].el);
    }
    fn render(&self, texts: &Host) {
        *self.shown.borrow_mut() = search(&self.all, &self.input.value());
        self.cur.set(0);
        let rows: Vec<serde_json::Value> = self
            .shown
            .borrow()
            .iter()
            .map(|&n| serde_json::json!({ "name": self.all[n].name, "key": self.all[n].key }))
            .collect();
        let data = serde_json::json!({ "rows": rows, "none": texts.t("cmdk.none") }).to_string();
        // die Trefferliste zeichnet menuw.rs; Platz für Rust, danach ohne Kennung wie bisher
        self.list.set_id("cmdk-list");
        let _ = crate::menuw::mount_cmdk_rows(self.list.clone(), &data, self.rows_host.borrow().clone());
        self.list.remove_attribute("id").ok();
        self.mark();
    }
}

/// Befehlssuche öffnen. host: { t }
#[wasm_bindgen]
pub fn cmdk_open(host: JsValue) -> Result<(), JsValue> {
    let d = doc().ok_or_else(|| JsValue::from_str("no document"))?;
    if d.get_element_by_id("cmd-palette").is_some() {
        return Ok(());
    }
    let h = Host(host);
    let all = collect(&h);
    let ov = d.create_element("div")?;
    ov.set_id("cmd-palette");
    ov.set_class_name("cmdk-overlay");
    ov.set_inner_html(
        r#"<div class="cmdk-box" role="dialog"><input class="cmdk-input" type="search" autocomplete="off" spellcheck="false"><div class="cmdk-list" role="listbox"></div></div>"#,
    );
    let input: HtmlInputElement = ov.query_selector(".cmdk-input")?.ok_or("cmdk")?.dyn_into()?;
    let list: HtmlElement = ov.query_selector(".cmdk-list")?.ok_or("cmdk")?.dyn_into()?;
    input.set_placeholder(&h.t("cmdk.placeholder"));
    d.body().ok_or("no body")?.append_child(&ov)?;

    let st = Rc::new(St {
        all,
        shown: RefCell::new(vec![]),
        cur: Cell::new(0),
        ov: ov.clone(),
        input: input.clone(),
        list,
        rows_host: RefCell::new(JsValue::UNDEFINED),
    });
    // Klicks und Mausbewegung in der Trefferliste
    {
        let rows_host = Object::new();
        let s = st.clone();
        let go = Closure::<dyn Fn(JsValue)>::new(move |i: JsValue| s.go(i.as_f64().unwrap_or(-1.0) as usize));
        let s = st.clone();
        let hover = Closure::<dyn Fn(JsValue)>::new(move |i: JsValue| {
            let i = i.as_f64().unwrap_or(-1.0) as usize;
            if s.cur.get() != i {
                s.cur.set(i);
                s.mark();
            }
        });
        Reflect::set(&rows_host, &"go".into(), go.as_ref())?;
        Reflect::set(&rows_host, &"hover".into(), hover.as_ref())?;
        go.forget();
        hover.forget();
        *st.rows_host.borrow_mut() = rows_host.into();
    }
    {
        let (s, h) = (st.clone(), h.clone());
        let cb = Closure::<dyn Fn()>::new(move || s.render(&h));
        input.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    {
        let s = st.clone();
        let cb = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            e.stop_propagation(); // Tastenkürzel der Zeichenfläche nicht auslösen
            let n = s.shown.borrow().len();
            match e.key().as_str() {
                "Escape" => {
                    e.prevent_default();
                    s.close();
                }
                "Enter" => {
                    e.prevent_default();
                    s.go(s.cur.get());
                }
                "ArrowDown" if n > 0 => {
                    e.prevent_default();
                    s.cur.set((s.cur.get() + 1) % n);
                    s.mark();
                }
                "ArrowUp" if n > 0 => {
                    e.prevent_default();
                    s.cur.set((s.cur.get() + n - 1) % n);
                    s.mark();
                }
                _ => {}
            }
        });
        ov.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    {
        let s = st.clone();
        let cb = Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            if e.target().is_some_and(|t| t == *s.ov.unchecked_ref::<web_sys::EventTarget>()) {
                s.close();
            }
        });
        ov.add_event_listener_with_callback("mousedown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    st.render(&h);
    let _ = input.focus();
    Ok(())
}
