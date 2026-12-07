//! RECHTSKLICK-MENÜ AUF DER ZEICHENFLÄCHE – Ablauf in Rust, vorher src/ui/contextMenu.ts.
//!
//! Auf einer Form (bzw. in der Auswahl): Ausschneiden, Kopieren, Einfügen, … Auswahl exportieren. Auf leerer Fläche:
//! Einfügen, Importieren, Alles auswählen, Alles exportieren, Alles zeigen. Die Einträge rufen dieselben Befehle wie
//! die Knöpfe (commands, data-cmd) – keine eigene Logik. Die Zeilen zeichnet menuw.rs; Ebenen-Namen nur als Text.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

type Run = Rc<dyn Fn() -> R<()>>;
type Hook = Closure<dyn Fn(JsValue) -> Result<(), JsValue>>;
#[allow(dead_code)]
struct Hooks(Hook, Hook);
#[derive(Clone)]
enum Entry {
    Sep,
    Item(Rc<Item>),
}
#[derive(Default)]
struct Item {
    label: JsValue,
    key: Option<String>,
    ico: Option<&'static str>,
    swatch: Option<JsValue>,
    disabled: bool,
    run: Option<Run>,
    sub: Option<Vec<Entry>>,
}
fn it(label: JsValue, ico: &'static str) -> Item {
    Item {
        label,
        ico: Some(ico),
        ..Default::default()
    }
}

struct Lst {
    outside: JsValue,
    key: JsValue,
    close: JsValue,
    prevent: JsValue,
}
thread_local! {
    /// offene Menüs (Haupt- + Untermenüs)
    static OPEN: RefCell<Vec<HtmlElement>> = const { RefCell::new(Vec::new()) };
    static REDRAW: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    static LOG: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    /// Rückrufe je Menü-Ebene: eine neue Ebene gibt die alten frei (die alte Ebene ist dann schon zu)
    static HOSTS: RefCell<Vec<Hooks>> = const { RefCell::new(Vec::new()) };
    static LST: Lst = Lst {
        outside: Closure::<dyn Fn(web_sys::MouseEvent)>::new(on_outside).into_js_value(),
        key: Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(on_key).into_js_value(),
        close: Closure::<dyn Fn()>::new(close_menus).into_js_value(),
        prevent: Closure::<dyn Fn(web_sys::Event)>::new(|e: web_sys::Event| e.prevent_default()).into_js_value(),
    };
}

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
fn is_mac() -> bool {
    let nav = win().navigator();
    let p = nav.platform().unwrap_or_default();
    let s = if p.is_empty() { nav.user_agent().unwrap_or_default() } else { p };
    s.contains("Mac") || s.contains("iPhone") || s.contains("iPad")
}
fn ctrl(k: &str) -> String {
    if is_mac() {
        format!("⌘{k}")
    } else {
        format!("Ctrl+{k}")
    }
}
fn open_len() -> usize {
    OPEN.with(|o| o.borrow().len())
}
fn pop_remove() -> Option<HtmlElement> {
    let m = OPEN.with(|o| o.borrow_mut().pop());
    if let Some(m) = &m {
        m.remove();
    }
    m
}
fn last_open() -> Option<HtmlElement> {
    OPEN.with(|o| o.borrow().last().cloned())
}
fn focus_quiet(e: &JsValue) {
    let _ = mc(e, "focus", &[obj(&[("preventScroll", true.into())])]);
}
fn redraw() {
    let f = REDRAW.with(|r| r.borrow().clone());
    if f.is_function() {
        let _ = fcall(&f, &JsValue::NULL, &[], "redraw");
    }
}

// =====================================================================
// MENÜ ANZEIGEN
// =====================================================================

/// alle Menüs zu
#[wasm_bindgen]
pub fn ctx_close_menus() {
    close_menus();
}
fn close_menus() {
    while pop_remove().is_some() {}
    let w = win();
    LST.with(|l| {
        let _ = w.remove_event_listener_with_callback_and_bool("mousedown", l.outside.unchecked_ref(), true);
        let _ = w.remove_event_listener_with_callback_and_bool("keydown", l.key.unchecked_ref(), true);
        let _ = w.remove_event_listener_with_callback("blur", l.close.unchecked_ref());
        let _ = w.remove_event_listener_with_callback("resize", l.close.unchecked_ref());
        let _ = w.remove_event_listener_with_callback_and_bool("wheel", l.close.unchecked_ref(), true);
    });
}
fn on_outside(e: web_sys::MouseEvent) {
    let t = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
    let inside = OPEN.with(|o| o.borrow().iter().any(|m| m.contains(t.as_ref())));
    if !inside {
        close_menus();
    }
}
fn back_one() {
    pop_remove();
    if let Some(m) = last_open() {
        if let Ok(Some(e)) = m.query_selector(".ctx-item.open") {
            let _ = e.unchecked_ref::<HtmlElement>().focus();
        }
    }
}
fn on_key(e: web_sys::KeyboardEvent) {
    let Some(menu) = last_open() else {
        return;
    };
    let items: Vec<HtmlElement> = match menu.query_selector_all("button.ctx-item:not(:disabled)") {
        Ok(l) => (0..l.length()).filter_map(|i| l.item(i)).map(|n| n.unchecked_into::<HtmlElement>()).collect(),
        Err(_) => vec![],
    };
    let active = doc().active_element();
    let at: i64 = items
        .iter()
        .position(|b| active.as_ref().is_some_and(|a| a == b.unchecked_ref::<Element>()))
        .map(|p| p as i64)
        .unwrap_or(-1);
    let n = items.len() as i64;
    let get_i = |i: i64| if n == 0 || i < 0 { None } else { items.get(i as usize) };
    let mut handled = true;
    match e.key().as_str() {
        "Escape" => {
            if open_len() > 1 {
                back_one();
            } else {
                close_menus();
            }
        }
        "ArrowDown" => {
            if n > 0 {
                if let Some(b) = get_i((at + 1) % n) {
                    let _ = b.focus();
                }
            }
        }
        "ArrowUp" => {
            if n > 0 {
                if let Some(b) = get_i((at - 1 + n) % n) {
                    let _ = b.focus();
                }
            }
        }
        "ArrowRight" if at >= 0 && items[at as usize].class_list().contains("has-sub") => items[at as usize].click(),
        "ArrowLeft" if open_len() > 1 => back_one(),
        "Enter" if at >= 0 => items[at as usize].click(),
        _ => handled = false,
    }
    if handled {
        e.prevent_default();
        e.stop_propagation();
    }
}

fn show_menu(g: &G, entries: Vec<Entry>, x: f64, y: f64) -> R<()> {
    close_menus();
    let m = build_menu(g, Rc::new(entries), 0)?;
    place(&m, x, y, x)?;
    let w = win();
    LST.with(|l| -> R<()> {
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_capture(true);
        w.add_event_listener_with_callback_and_add_event_listener_options("mousedown", l.outside.unchecked_ref(), &opts)?;
        w.add_event_listener_with_callback_and_add_event_listener_options("keydown", l.key.unchecked_ref(), &opts)?;
        w.add_event_listener_with_callback("blur", l.close.unchecked_ref())?;
        w.add_event_listener_with_callback("resize", l.close.unchecked_ref())?;
        w.add_event_listener_with_callback_and_add_event_listener_options("wheel", l.close.unchecked_ref(), &opts)?;
        Ok(())
    })
}

/// Menü bei (x, y) zeigen; passt es nicht nach rechts/unten, nach links (bis altX) bzw. oben schieben
fn place(m: &HtmlElement, x: f64, y: f64, alt_x: f64) -> R<()> {
    doc().body().unwrap().append_child(m)?;
    OPEN.with(|o| o.borrow_mut().push(m.clone()));
    let r = m.get_bounding_client_rect();
    let w = jnum(&win().inner_width()?);
    let h = jnum(&win().inner_height()?);
    let (mut left, mut top) = (x, y);
    if left + r.width() > w - 4.0 {
        left = js_sys::Math::max(4.0, alt_x - r.width());
    }
    if top + r.height() > h - 4.0 {
        top = js_sys::Math::max(4.0, h - 4.0 - r.height());
    }
    let st = m.style();
    st.set_property("left", &format!("{}px", jstr(&left.into())))?;
    st.set_property("top", &format!("{}px", jstr(&top.into())))?;
    Ok(())
}

fn off(e: &Item) -> bool {
    e.disabled || e.sub.as_ref().is_some_and(|s| !s.iter().any(|x| matches!(x, Entry::Item(i) if !i.disabled)))
}

fn build_menu(g: &G, entries: Rc<Vec<Entry>>, level: usize) -> R<HtmlElement> {
    let m: HtmlElement = doc().create_element("div")?.unchecked_into();
    m.set_class_name("ctx-menu");
    m.set_attribute("role", "menu")?;
    LST.with(|l| m.add_event_listener_with_callback("contextmenu", l.prevent.unchecked_ref()))?;
    // überflüssige Trennlinien weglassen (am Anfang, am Ende, doppelt)
    let n = entries.len();
    let list: Rc<Vec<Entry>> = Rc::new(
        entries
            .iter()
            .enumerate()
            .filter(|(i, e)| !matches!(e, Entry::Sep) || (*i > 0 && *i < n - 1 && !matches!(entries[i - 1], Entry::Sep)))
            .map(|(_, e)| e.clone())
            .collect(),
    );
    let data = Array::new();
    for e in list.iter() {
        match e {
            Entry::Sep => {
                data.push(&obj(&[("sep", true.into())]));
            }
            Entry::Item(e) => {
                let ico: JsValue = match (&e.swatch, e.ico) {
                    (None, Some(i)) => g.c("icon", &[i.into(), 16.into()])?,
                    _ => "".into(),
                };
                let o = obj(&[("label", e.label.clone()), ("key", e.key.clone().unwrap_or_default().into()), ("ico", ico)]);
                if let Some(s) = e.swatch.as_ref().filter(|s| s.is_truthy()) {
                    set(&o, "swatch", s.clone());
                }
                set(&o, "disabled", off(e));
                set(&o, "sub", e.sub.is_some());
                data.push(&o);
            }
        }
    }
    let host = js_sys::Object::new();
    let at = {
        let m = m.clone();
        move |i: usize| -> Option<HtmlElement> { m.children().item(i as u32).map(|e| e.unchecked_into()) }
    };
    let close_deeper = {
        let m = m.clone();
        move || {
            while open_len() > level + 1 {
                pop_remove();
            }
            if let Ok(l) = m.query_selector_all(".ctx-item.open") {
                for i in 0..l.length() {
                    if let Some(o) = l.item(i) {
                        let _ = o.unchecked_ref::<Element>().class_list().remove_1("open");
                    }
                }
            }
        }
    };
    let open_sub = {
        let (g, cd) = (G(g.0.clone()), close_deeper.clone());
        Rc::new(move |e: &Item, b: &HtmlElement| -> R<()> {
            // Untermenüs dieser Ebene und tiefer schließen
            cd();
            let disabled = b.unchecked_ref::<web_sys::HtmlButtonElement>().disabled();
            let Some(sub) = e.sub.as_ref().filter(|_| !disabled) else {
                return Ok(());
            };
            b.class_list().add_1("open")?;
            let r = b.get_bounding_client_rect();
            let sm = build_menu(&g, Rc::new(sub.clone()), level + 1)?;
            place(&sm, r.right() - 2.0, r.top() - 4.0, r.left() + 2.0)?;
            if let Ok(Some(f)) = sm.query_selector("button.ctx-item:not(:disabled)") {
                focus_quiet(&f);
            }
            Ok(())
        })
    };
    let enter = {
        let (list, at, os, cd) = (list.clone(), at.clone(), open_sub.clone(), close_deeper.clone());
        let enter: Hook = Closure::new(move |i: JsValue| {
            let Some(Entry::Item(e)) = list.get(jnum(&i) as usize) else {
                return Ok(());
            };
            if e.sub.is_some() {
                match at(jnum(&i) as usize) {
                    Some(b) => os(e, &b),
                    None => Err(terr("ctx menu: no button")),
                }
            } else {
                cd();
                Ok(())
            }
        });
        Reflect::set(&host, &"enter".into(), enter.as_ref())?;
        enter
    };
    let click = {
        let (list, at, os) = (list.clone(), at.clone(), open_sub.clone());
        let click: Hook = Closure::new(move |i: JsValue| {
            let Some(Entry::Item(e)) = list.get(jnum(&i) as usize) else {
                return Ok(());
            };
            let Some(b) = at(jnum(&i) as usize) else {
                return Err(terr("ctx menu: no button"));
            };
            if b.unchecked_ref::<web_sys::HtmlButtonElement>().disabled() {
                return Ok(());
            }
            if e.sub.is_some() {
                return os(e, &b);
            }
            close_menus();
            match &e.run {
                Some(r) => r(),
                None => Ok(()),
            }
        });
        Reflect::set(&host, &"click".into(), click.as_ref())?;
        click
    };
    HOSTS.with(|h| {
        let mut h = h.borrow_mut();
        h.truncate(level);
        h.push(Hooks(enter, click));
    });
    // Platz für Rust (je Ebene einer), danach wieder ohne Kennung wie bisher
    m.set_id(&format!("ctx-menu-{level}"));
    let r = crate::menuw::mount_ctx_menu(m.clone(), &stringify(&data.into())?, host.into());
    m.remove_attribute("id")?;
    r?;
    Ok(m)
}

// =====================================================================
// INHALT
// =====================================================================

/// Befehl wie über den Knopf ausführen (mit Rückgängig-Punkt)
fn cmd(g: &G, name: &'static str) -> Option<Run> {
    let g = G(g.0.clone());
    Some(Rc::new(move || {
        let cmds = g.v("commands");
        let f = get(&cmds, name);
        if !f.is_null() && !f.is_undefined() {
            fcall(&f, &cmds, &[], name)?;
        }
        g.c("checkpoint", &[])?;
        Ok(())
    }))
}
fn item(label: JsValue, ico: &'static str, key: Option<String>, run: Option<Run>, disabled: bool) -> Entry {
    Entry::Item(Rc::new(Item {
        label,
        key,
        ico: Some(ico),
        run,
        disabled,
        ..Default::default()
    }))
}
fn sub(label: JsValue, ico: &'static str, sub: Vec<Entry>, disabled: bool) -> Entry {
    Entry::Item(Rc::new(Item {
        sub: Some(sub),
        disabled,
        ..it(label, ico)
    }))
}

fn export_entries(g: &G, all: bool) -> R<Vec<Entry>> {
    let mut out = vec![];
    for f in items(&g.v("EXPORT_FORMATS"))?.iter() {
        let label = g.c("formatLabel", &[f.clone()])?;
        let g2 = G(g.0.clone());
        let run: Run = Rc::new(move || {
            let log = LOG.with(|l| l.borrow().clone());
            g2.c("exportDrawing", &[f.clone(), all.into(), log])?;
            Ok(())
        });
        out.push(Entry::Item(Rc::new(Item {
            label,
            run: Some(run),
            ..Default::default()
        })));
    }
    Ok(out)
}

fn layer_entries(g: &G) -> R<Vec<Entry>> {
    if g.c("isPlasma", &[])?.is_truthy() {
        return Ok(vec![]);
    }
    let sel: Vec<JsValue> = items(&g.c("selectedShapes", &[])?)?.iter().collect();
    if g.c("isLaser", &[])?.is_truthy() {
        let layers = g.c("getLayers", &[])?;
        let one = js_sys::Set::new(&JsValue::UNDEFINED);
        for s in &sel {
            one.add(&get(s, "laserLayerId"));
        }
        let mut subs = vec![];
        for l in items(&layers)?.iter() {
            let id = get(&l, "id");
            let mark = one.size() == 1 && one.has(&id);
            let label = format!("{}{}", jstr(&get(&l, "name")), if mark { "  ✓" } else { "" });
            let (g2, sel2) = (G(g.0.clone()), sel.clone());
            let run: Run = Rc::new(move || {
                for s in &sel2 {
                    set(s, "laserLayerId", id.clone());
                }
                g2.c("refreshLaserPanel", &[true.into()])?;
                redraw();
                g2.c("checkpoint", &[])?;
                Ok(())
            });
            subs.push(Entry::Item(Rc::new(Item {
                label: label.into(),
                swatch: Some(get(&l, "color")),
                run: Some(run),
                ..Default::default()
            })));
        }
        return Ok(vec![sub(g.t("cm.layer")?, "layers", subs, false)]);
    }
    // Fräse: die Knöpfe „Bahn-Korrektur“ im rechten Panel (offsetModes.ts) auslösen
    let modes: Vec<&str> = ["part", "hole", "engrave", "pocket", "vcarve", "drill", "face"]
        .into_iter()
        .filter(|m| doc().get_element_by_id(&format!("cam-mode-{m}")).is_some())
        .collect();
    if modes.is_empty() {
        return Ok(vec![]);
    }
    let mut subs = vec![];
    for m in modes {
        let g2 = G(g.0.clone());
        let run: Run = Rc::new(move || {
            if let Some(e) = doc().get_element_by_id(&format!("cam-mode-{m}")) {
                e.unchecked_ref::<HtmlElement>().click();
            }
            g2.c("checkpoint", &[])?;
            Ok(())
        });
        subs.push(Entry::Item(Rc::new(Item {
            label: g.c("t", &[format!("mode.{m}").into()])?,
            run: Some(run),
            ..Default::default()
        })));
    }
    Ok(vec![sub(g.t("cm.milling")?, "endmill", subs, false)])
}

fn shape_menu(g: &G) -> R<Vec<Entry>> {
    let t = |k: &str| g.t(k);
    let sel_js = g.c("selectedShapes", &[])?;
    let sel: Vec<JsValue> = items(&sel_js)?.iter().collect();
    let n = sel.len();
    let units = {
        let s = js_sys::Set::new(&JsValue::UNDEFINED);
        for x in &sel {
            let gid = get(x, "groupId");
            s.add(&if gid.is_truthy() { gid } else { get(x, "id") });
        }
        s.size()
    };
    let grouped = sel.iter().any(|s| get(s, "groupId").is_truthy());
    let ty = |s: &JsValue| jstr(&get(s, "type"));
    let convertible = sel.iter().any(|s| ty(s) != "polyline" && ty(s) != "image");
    let run = g.c("runInSelection", &[sel_js.clone()])?;
    let links = g.c("linkState", &[sel_js.clone()])?;
    let copies = get(&links, "copies").is_truthy();
    let originals = get(&links, "originals").is_truthy();
    let mut out: Vec<Entry> = vec![];
    if run.is_truthy() || sel.iter().any(|s| get(s, "qrData").is_truthy()) {
        out.push(item(t("gen.edit")?, "node", None, cmd(g, "editGenerator"), false));
        if run.is_truthy() && get(&run, "type") == JsValue::from("testCard") {
            out.push(item(t("tcard.readTitle")?, "materialTest", None, cmd(g, "testCardRead"), false));
        }
        out.push(Entry::Sep);
    }
    let alt_d = format!("{}{}", if is_mac() { "⌥" } else { "Alt+" }, ctrl("D"));
    out.extend([
        item(t("cm.cut")?, "cut", Some(ctrl("X")), cmd(g, "cut"), false),
        item(t("cm.copy")?, "copy", Some(ctrl("C")), cmd(g, "copy"), false),
        item(
            t("cm.paste")?,
            "paste",
            Some(ctrl("V")),
            cmd(g, "paste"),
            !g.c("hasClipboard", &[])?.is_truthy(),
        ),
        item(t("cm.duplicate")?, "duplicate", Some(ctrl("D")), cmd(g, "duplicate"), false),
        item(t("cm.array")?, "array", None, cmd(g, "array"), false),
        sub(
            t("cm.linked")?,
            "duplicate",
            vec![
                item(t("cm.dupLinked")?, "duplicate", Some(alt_d), cmd(g, "duplicateLinked"), false),
                item(t("cm.selectOriginal")?, "selectSim", None, cmd(g, "selectOriginal"), !copies),
                item(t("cm.selectLinked")?, "selectSim", None, cmd(g, "selectLinked"), !copies && !originals),
                item(t("cm.unlink")?, "ungroup", None, cmd(g, "unlink"), !copies),
            ],
            false,
        ),
        item(t("cm.delete")?, "delete", Some(jstr(&t("cm.keyDel")?)), cmd(g, "delete"), false),
        sub(
            t("cm.selectSim")?,
            "selectSim",
            vec![
                item(t("cm.selectOpen")?, "selectOpen", None, cmd(g, "selectOpen"), false),
                item(t("cm.selectSameLayer")?, "layers", None, cmd(g, "selectSameLayer"), false),
                item(t("cm.selectSameSize")?, "selectSameSize", None, cmd(g, "selectSameSize"), false),
            ],
            false,
        ),
        Entry::Sep,
        item(t("cm.group")?, "group", Some(ctrl("G")), cmd(g, "group"), n < 2),
        item(t("cm.ungroup")?, "ungroup", Some(ctrl("U")), cmd(g, "ungroup"), !grouped),
    ]);
    let mut can_re = false;
    for s in &sel {
        if g.c("canReimport", &[s.clone()])?.is_truthy() {
            can_re = true;
            break;
        }
    }
    if can_re {
        let g2 = G(g.0.clone());
        let r: Run = Rc::new(move || {
            let cmds = g2.v("commands");
            fcall(&pget(&cmds, "reimport")?, &cmds, &[], "reimport")?;
            Ok(())
        });
        out.push(item(t("cm.reimport")?, "reimport", None, Some(r), false));
    }
    out.push(item(t("cm.heal")?, "heal", None, cmd(g, "heal"), false));
    if g.c("isMill", &[])?.is_truthy() {
        out.push(item(t("cm.relief")?, "relief", None, cmd(g, "relief"), false));
    }
    if !g.c("isPlasma", &[])?.is_truthy() {
        let mut d = vec![item(t("deco.texture")?, "texture", None, cmd(g, "texture"), false)];
        if !g.c("isLaser", &[])?.is_truthy() {
            d.push(item(t("deco.ridge")?, "ridge", None, cmd(g, "ridge"), false));
            d.push(item(t("deco.moulding")?, "moulding", None, cmd(g, "moulding"), false));
        }
        out.push(sub(t("cm.deco")?, "texture", d, false));
    }
    out.extend([
        item(t("cm.keepOut")?, "keepOut", None, cmd(g, "keepOut"), false),
        item(t("cm.front")?, "toFront", None, cmd(g, "toFront"), false),
        item(t("cm.back")?, "toBack", None, cmd(g, "toBack"), false),
        Entry::Sep,
        sub(
            t("cm.transform")?,
            "rotateLeft",
            vec![
                item(t("cm.rotateLeft")?, "rotateLeft", None, cmd(g, "rotateLeft"), false),
                item(t("cm.rotateRight")?, "rotateRight", None, cmd(g, "rotateRight"), false),
                item(t("cm.mirrorH")?, "mirrorH", None, cmd(g, "mirrorH"), false),
                item(t("cm.mirrorV")?, "mirrorV", None, cmd(g, "mirrorV"), false),
                item(t("cm.shear")?, "shear", None, cmd(g, "shear"), false),
            ],
            false,
        ),
        // ein Teil allein wird am Bett ausgerichtet, mehrere aneinander
        sub(
            if units > 1 { t("cm.align")? } else { t("cm.alignBed")? },
            "alignCenterH",
            vec![
                item(t("cm.alignLeft")?, "alignLeft", None, cmd(g, "alignLeft"), false),
                item(t("cm.alignCenterH")?, "alignCenterH", None, cmd(g, "alignCenterH"), false),
                item(t("cm.alignRight")?, "alignRight", None, cmd(g, "alignRight"), false),
                item(t("cm.alignTop")?, "alignTop", None, cmd(g, "alignTop"), false),
                item(t("cm.alignCenterV")?, "alignCenterV", None, cmd(g, "alignCenterV"), false),
                item(t("cm.alignBottom")?, "alignBottom", None, cmd(g, "alignBottom"), false),
                Entry::Sep,
                item(t("cm.distributeH")?, "distributeH", None, cmd(g, "distributeH"), units < 3),
                item(t("cm.distributeV")?, "distributeV", None, cmd(g, "distributeV"), units < 3),
            ],
            false,
        ),
        sub(
            t("cm.combine")?,
            "boolUnion",
            vec![
                item(t("cm.union")?, "boolUnion", None, cmd(g, "boolUnion"), n < 2),
                item(t("cm.subtract")?, "boolSubtract", None, cmd(g, "boolSubtract"), n < 2),
                item(t("cm.intersect")?, "boolIntersect", None, cmd(g, "boolIntersect"), n < 2),
                Entry::Sep,
                item(t("cm.offset")?, "offset", None, cmd(g, "offset"), false),
            ],
            false,
        ),
        item(t("cm.toPath")?, "node", None, cmd(g, "toPath"), !convertible),
        item(t("cm.toImage")?, "toImage", None, cmd(g, "toImage"), !sel.iter().any(|s| ty(s) != "image")),
        item(t("cm.textOnPath")?, "textOnPath", None, cmd(g, "textOnPath"), n < 1),
        item(
            t("cm.simplify")?,
            "simplify",
            None,
            cmd(g, "simplify"),
            !sel.iter().any(|s| ty(s) == "polyline"),
        ),
        item(t("cm.dedupe")?, "dedupe", None, cmd(g, "dedupe"), false),
        item(t("cm.cutStart")?, "cutStart", None, cmd(g, "cutStart"), false),
        item(t("cm.reverseDir")?, "reverseDir", None, cmd(g, "reverseDir"), false),
    ]);
    out.extend(layer_entries(g)?);
    out.push(Entry::Sep);
    out.push(sub(g.tw("cm.exportSel", &[("n", n.into())])?, "export", export_entries(g, false)?, false));
    Ok(out)
}

fn canvas_menu(g: &G) -> R<Vec<Entry>> {
    let t = |k: &str| g.t(k);
    let any = len(&pget(&g.c("app", &[])?, "shapes")?)? > 0.0;
    let g2 = G(g.0.clone());
    let re: Run = Rc::new(move || {
        let cmds = g2.v("commands");
        fcall(&pget(&cmds, "reimport")?, &cmds, &[], "reimport")?;
        Ok(())
    });
    let known = len(&g.c("knownSources", &[])?)? > 0.0;
    Ok(vec![
        item(
            t("cm.paste")?,
            "paste",
            Some(ctrl("V")),
            cmd(g, "paste"),
            !g.c("hasClipboard", &[])?.is_truthy(),
        ),
        item(t("cm.import")?, "import", Some(ctrl("I")), cmd(g, "importFile"), false),
        item(t("cm.reimport")?, "reimport", None, Some(re), !known),
        Entry::Sep,
        item(t("cm.selectAll")?, "selectAll", Some(ctrl("A")), cmd(g, "selectAll"), !any),
        item(t("cm.dedupe")?, "dedupe", None, cmd(g, "dedupe"), !any),
        item(t("cm.selectOpen")?, "selectOpen", None, cmd(g, "selectOpen"), !any),
        sub(t("cm.exportAll")?, "export", export_entries(g, true)?, !any),
        Entry::Sep,
        item(t("cm.zoomFit")?, "zoomFit", Some("F".into()), cmd(g, "zoomFit"), false),
    ])
}

/// Zeichenfläche und Protokoll merken. host: siehe src/ui/contextMenu.ts
#[wasm_bindgen]
pub fn ctx_init(redraw: JsValue, log: JsValue) {
    REDRAW.with(|r| *r.borrow_mut() = redraw);
    LOG.with(|l| *l.borrow_mut() = log);
}

/// Rechtsklick auf der Zeichenfläche: Form unter der Maus auswählen (falls noch nicht ausgewählt) und das passende Menü
/// zeigen. sx/sy = Canvas-Pixel, wx/wy = Welt-Pixel
#[wasm_bindgen]
pub fn ctx_canvas_menu(host: JsValue, client_x: f64, client_y: f64, sx: f64, sy: f64, wx: f64, wy: f64) -> Result<(), JsValue> {
    let g = G(host);
    let st = g.c("app", &[])?;
    let hit = g.c("hitTest", &[wx.into(), wy.into()])?;
    let ids = pget(&st, "selectedShapeIds")?;
    if hit.is_truthy() && !mc(&ids, "includes", &[pget(&hit, "id")?])?.is_truthy() {
        g.c("clickSelect", &[hit.clone(), false.into(), false.into()])?;
        redraw();
    }
    let ids = pget(&st, "selectedShapeIds")?;
    let on_sel = hit.is_truthy() || (len(&ids)? > 0.0 && g.c("insideSelectionBox", &[sx.into(), sy.into()])?.is_truthy());
    let entries = if on_sel { shape_menu(&g)? } else { canvas_menu(&g)? };
    show_menu(&g, entries, client_x, client_y)
}

/// Export-Formate unter einem Knopf zeigen (Datei-Leiste, Strg+E)
#[wasm_bindgen]
pub fn ctx_export_menu(host: JsValue, anchor: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let n = len(&g.c("selectedShapes", &[])?)?;
    let r = if anchor.is_null() || anchor.is_undefined() {
        None
    } else {
        Some(anchor.unchecked_ref::<Element>().get_bounding_client_rect())
    };
    let entries = if n > 0.0 {
        let mut e = export_entries(&g, false)?;
        e.push(Entry::Sep);
        e.push(sub(g.t("cm.exportAll")?, "export", export_entries(&g, true)?, false));
        e
    } else {
        export_entries(&g, true)?
    };
    let (x, y) = match &r {
        Some(r) => (r.left(), r.bottom() + 2.0),
        None => (jnum(&win().inner_width()?) / 2.0, jnum(&win().inner_height()?) / 3.0),
    };
    show_menu(&g, entries, x, y)?;
    let first = OPEN.with(|o| o.borrow().first().cloned());
    if let Some(m) = first {
        if let Ok(Some(f)) = m.query_selector("button.ctx-item:not(:disabled)") {
            focus_quiet(&f);
        }
    }
    Ok(())
}
