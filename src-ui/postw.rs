//! POST-PROZESSOR-AUSWAHL ALS RUST-TEIL (Schalter „Rust“) – wie `initPostPanel` in `src/ui/postPanel.ts`:
//! Zeilen unter „G-Code speichern“ (nur Fräse): Steuerung, Einheit, Werkzeugwechsel (Pause; Werkzeugtabelle nur wenn die
//! Steuerung eine kennt; eine Datei je Werkzeug – toolsplit.rs) und die Hinweise daneben (was nicht an einer echten
//! Maschine lief). Rust ändert die Einstellung (postSetting.ts) direkt und merkt sie (cnc_craft_post); das Speichern der
//! Datei liest sie wie bisher.
use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlSelectElement};

const KEY: &str = "cnc_craft_post";

fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}

#[derive(Clone)]
struct Ctx {
    id: HtmlSelectElement,
    unit: HtmlSelectElement,
    tools: HtmlSelectElement,
    tools_row: HtmlElement,
    note: HtmlElement,
    /// POSTS aus posts.ts (Liste der Steuerungen)
    posts: Array,
    /// postSetting aus postSetting.ts {id, inch, toolTable, split}
    setting: JsValue,
    /// t(key, vars?) → Text
    t: Function,
}

impl Ctx {
    /// postById: die Steuerung mit dieser Kennung, sonst die erste (GRBL)
    fn by_id(&self, id: &str) -> JsValue {
        self.posts
            .iter()
            .find(|p| get(p, "id").as_string().as_deref() == Some(id))
            .unwrap_or_else(|| self.posts.get(0))
    }
    fn tr(&self, key: &str, vars: Option<&Object>) -> String {
        let r = match vars {
            Some(v) => self.t.call2(&JsValue::NULL, &key.into(), v),
            None => self.t.call1(&JsValue::NULL, &key.into()),
        };
        r.ok().and_then(|v| v.as_string()).unwrap_or_default()
    }
    fn flag(&self, k: &str) -> bool {
        get(&self.setting, k).is_truthy()
    }
    fn save(&self) {
        if let (Some(s), Some(json)) = (
            web_sys::window().unwrap().local_storage().ok().flatten(),
            js_sys::JSON::stringify(&self.setting).ok().and_then(|s| s.as_string()),
        ) {
            let _ = s.set_item(KEY, &json);
        }
    }
    fn show(&self) {
        let def = self.by_id(&get(&self.setting, "id").as_string().unwrap_or_default());
        let rewrite = get(&def, "rewrite").is_truthy();
        let has_table = get(&def, "hasToolTable").is_truthy();
        let (inch, table, split) = (self.flag("inch"), self.flag("toolTable"), self.flag("split"));
        self.id.set_value(&get(&def, "id").as_string().unwrap_or_default());
        self.unit.set_value(if inch { "inch" } else { "mm" });
        // „Werkzeugtabelle“ nur bei Steuerungen, die eine kennen; „eine Datei je Werkzeug“ bei allen
        // (Safari zeigt versteckte Einträge mitunter trotzdem – darum auch gesperrt)
        if let Some(o) = self.tools.query_selector("option[value=table]").ok().flatten() {
            o.unchecked_ref::<HtmlElement>().set_hidden(!has_table);
            let _ = if has_table { o.remove_attribute("disabled") } else { o.set_attribute("disabled", "") };
        }
        self.tools.set_value(if split { "files" } else if table && has_table { "table" } else { "pause" });
        let _ = self.tools_row.style().set_property("display", "");
        let mut lines: Vec<String> = Vec::new();
        if !rewrite && !inch {
            lines.push(self.tr("post.note.grbl", None));
            if split {
                lines.push(self.tr("post.note.files", None));
            }
        } else {
            let vars = |k: &str, v: JsValue| {
                let o = Object::new();
                let _ = Reflect::set(&o, &k.into(), &v);
                o
            };
            lines.push(self.tr("post.note.fileOnly", Some(&vars("ext", get(&def, "ext")))));
            let notes: Array = get(&def, "notes").dyn_into().unwrap_or_default();
            for k in notes.iter() {
                lines.push(self.tr(&k.as_string().unwrap_or_default(), Some(&vars("name", get(&def, "name")))));
            }
            if !rewrite {
                lines.push(self.tr("post.note.grblInch", None));
            }
            if split {
                lines.push(self.tr("post.note.files", None));
            } else if has_table {
                lines.push(self.tr(if table { "post.note.table" } else { "post.note.pause" }, None));
            }
        }
        // nur als Text
        let doc = web_sys::window().unwrap().document().unwrap();
        let kids = Array::new();
        for l in &lines {
            if let Ok(d) = doc.create_element("div") {
                d.set_text_content(Some(l));
                kids.push(&d);
            }
        }
        let _ = self.note.replace_children_with_node(&kids);
        let _ = self.note.class_list().toggle_with_force("warn", rewrite || inch);
    }
}

fn select(root: &Element, sel: &str) -> Option<HtmlSelectElement> {
    root.query_selector(sel).ok().flatten().and_then(|e| e.dyn_into().ok())
}

/// Verdrahten (die Einstellung ist schon geladen). host: {posts (POSTS), setting (postSetting), t(key, vars?)}
#[wasm_bindgen]
pub fn post_panel_init(root: HtmlElement, host: JsValue) -> Result<(), JsValue> {
    let r: &Element = root.as_ref();
    // „Eigene G-Code-Zeilen“ (alle Maschinen-Arten mit G-Code)
    if let Some(b) = r.query_selector("#btn-own-lines").ok().flatten() {
        let h = host.clone();
        on(&b, "click", move |_: web_sys::Event| crate::ownlines::open(h.clone()));
    }
    let (Some(id), Some(unit), Some(tools)) = (select(r, "#post-id"), select(r, "#post-unit"), select(r, "#post-tools")) else {
        return Ok(());
    };
    let el = |sel: &str| r.query_selector(sel).ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let (Some(tools_row), Some(note)) = (el("#post-tools-row"), el("#post-note")) else {
        return Ok(());
    };
    let ctx = Ctx {
        id,
        unit,
        tools,
        tools_row,
        note,
        posts: get(&host, "posts").dyn_into()?,
        setting: get(&host, "setting"),
        t: get(&host, "t").dyn_into()?,
    };
    {
        let c = ctx.clone();
        on(&ctx.id, "change", move |_: web_sys::Event| {
            let def = c.by_id(&c.id.value());
            let _ = Reflect::set(&c.setting, &"id".into(), &get(&def, "id"));
            c.save();
            c.show();
        });
    }
    {
        let c = ctx.clone();
        on(&ctx.unit, "change", move |_: web_sys::Event| {
            let _ = Reflect::set(&c.setting, &"inch".into(), &JsValue::from_bool(c.unit.value() == "inch"));
            c.save();
            c.show();
        });
    }
    {
        let c = ctx.clone();
        on(&ctx.tools, "change", move |_: web_sys::Event| {
            // Pause / Werkzeugtabelle / eine Datei je Werkzeug. Die Wahl Tabelle/Pause gilt nur bei Steuerungen mit
            // Werkzeugtabelle (sonst bleibt sie, wie sie war); „eine Datei je Werkzeug“ schaltet die Tabelle in
            // activePost (postSetting.ts) ab – jede Datei hat nur ein Werkzeug
            let v = c.tools.value();
            let has_table = get(&c.by_id(&get(&c.setting, "id").as_string().unwrap_or_default()), "hasToolTable").is_truthy();
            if v == "table" || (v == "pause" && has_table) {
                let _ = Reflect::set(&c.setting, &"toolTable".into(), &JsValue::from_bool(v == "table"));
            }
            let _ = Reflect::set(&c.setting, &"split".into(), &JsValue::from_bool(v == "files"));
            c.save();
            c.show();
        });
    }
    {
        let c = ctx.clone();
        on(&web_sys::window().unwrap(), "cnc-language-changed", move |_: web_sys::Event| {
            c.show()
        });
    }
    ctx.show();
    Ok(())
}
