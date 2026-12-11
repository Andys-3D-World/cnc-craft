//! EIGENSCHAFTEN-FELDER (rechte Seite) IN RUST – vorher src/uiInputs.ts: Position, Größe, Drehung, Frästiefe,
//! Schlichtgang, Haltestege, Fräsrichtung, An-/Wegfahren, Trochoidal, Flöte und Zwiebelhaut der Auswahl.
//!
//! - X-Mitte / Y-Mitte: Mittelpunkt der Auswahl in mm
//! - Breite / Höhe:     Größe der Auswahl in mm (mit Schloss = Seitenverhältnis bleibt)
//! - Drehen um (°):     dreht die Auswahl um ihren Mittelpunkt (positiv = gegen den Uhrzeigersinn)
//!
//! Werte werden übernommen, sobald man Enter drückt oder das Feld verlässt. Die Formen gehören dem Fenster
//! (window.cncState); verschoben, gedreht und skaliert wird mit den Funktionen der Hülle (shapeTransform.ts), damit alle
//! Formen-Arten gleich behandelt werden. Eigenschaften werden in derselben Reihenfolge gesetzt und gelöscht wie früher
//! (die Reihenfolge landet in der Projektdatei). Nur Werte an den Formen – an die Maschine geht von hier nichts.
use crate::fixw::get;
use crate::gglue::*;
use js_sys::{Math, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

struct Host {
    g: G,
    redraw: JsValue,
}

thread_local! {
    static HOST: RefCell<Option<Rc<Host>>> = const { RefCell::new(None) };
}

fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn el(id: &str) -> Option<JsValue> {
    doc().get_element_by_id(id).map(Into::into)
}
fn prop(e: &JsValue, k: &str) -> JsValue {
    get(e, k)
}
fn put(e: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(e, &k.into(), &v.into());
}
fn del(o: &JsValue, k: &str) {
    let _ = Reflect::delete_property(o.unchecked_ref::<js_sys::Object>(), &k.into());
}
/// `el.value` als Text (fehlt das Feld: "")
fn value(id: &str) -> String {
    el(id).map(|e| crate::edcmd::jstr(&prop(&e, "value"))).unwrap_or_default()
}
/// `parseFloat(el?.value || "")`
fn field(id: &str) -> f64 {
    js_sys::parse_float(&value(id))
}
/// `el?.checked === true`
fn checked(id: &str) -> bool {
    el(id).is_some_and(|e| prop(&e, "checked") == JsValue::TRUE)
}
fn num(v: &JsValue) -> f64 {
    crate::edcmd::jnum(v)
}
/// `String(v)`
fn text(v: &JsValue) -> String {
    crate::edcmd::jstr(v)
}
fn clamp(lo: f64, hi: f64, v: f64) -> f64 {
    Math::max(lo, Math::min(hi, v))
}
/// `Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : d`
fn between(v: f64, d: JsValue, lo: f64, hi: f64) -> JsValue {
    if v.is_finite() {
        clamp(lo, hi, v).into()
    } else {
        d
    }
}

fn state() -> JsValue {
    web_sys::window().map(|w| get(&w, "cncState")).unwrap_or(JsValue::UNDEFINED)
}
fn no_state(st: &JsValue) -> bool {
    !st.is_truthy()
}
/// ausgewählte Formen in der Reihenfolge der Zeichnung
fn selected(st: &JsValue) -> R<Vec<JsValue>> {
    let ids = js_sys::Set::new(&get(st, "selectedShapeIds"));
    Ok(items(&get(st, "shapes"))?.iter().filter(|s| ids.has(&get(s, "id"))).collect())
}
fn arr(v: &[JsValue]) -> JsValue {
    v.iter().collect::<js_sys::Array>().into()
}

impl Host {
    fn redraw(&self) -> R<()> {
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw").map(|_| ())
    }
    fn k(&self, name: &str) -> f64 {
        num(&self.g.v(name))
    }
    fn fits(&self, f: &str, s: &JsValue) -> R<bool> {
        Ok(self.g.c(f, &[s.clone()])?.is_truthy())
    }

    /// Haltestege: Automatisch / selbst gesetzt – beim Wechsel auf „selbst“ werden die automatischen Stellen übernommen
    fn tab_mode(&self) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let mode = value("dim-tab-mode");
        for s in selected(&st)? {
            if mode == "manual" && get(&s, "tabMode") != JsValue::from("manual") {
                // Math.round(Number(s.tabN) || 0)
                let v = num(&get(&s, "tabN"));
                let n = Math::round(if v.is_nan() || v == 0.0 { 0.0 } else { v });
                put(&s, "tabPts", self.g.c("autoFractions", &[n.into()])?);
            }
            put(&s, "tabMode", mode.clone());
            if !(num(&get(&s, "tabLen")) > 0.0) {
                let v = field("dim-tab-w");
                put(&s, "tabLen", if v.is_nan() || v == 0.0 { 5.0 } else { v });
            }
            if !(num(&get(&s, "tabH")) > 0.0) {
                let v = field("dim-tab-h");
                put(&s, "tabH", if v.is_nan() || v == 0.0 { 1.5 } else { v });
            }
        }
        self.redraw()
    }

    /// Wert aus einem der Maß-Felder übernehmen
    fn apply(&self, id: &str) -> R<()> {
        let st = state();
        if no_state(&st) || len(&get(&st, "selectedShapeIds"))? == 0.0 {
            return Ok(());
        }
        let Some(input) = el(id) else { return Ok(()) };
        let value = js_sys::parse_float(&text(&prop(&input, "value")));
        if !value.is_finite() {
            return self.update();
        }
        let shapes = selected(&st)?;
        let b = self.g.c("groupBounds", &[arr(&shapes)])?;
        if !b.is_truthy() {
            return Ok(());
        }
        let (min_x, min_y, max_x, max_y) = (num(&get(&b, "minX")), num(&get(&b, "minY")), num(&get(&b, "maxX")), num(&get(&b, "maxY")));
        let (cur_w, cur_h) = (max_x - min_x, max_y - min_y);
        let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        let px = self.k("MM_TO_PIXEL");
        match id {
            "dim-x" => {
                let dx = value * px - cx;
                for s in &shapes {
                    self.g.c("translateShape", &[s.clone(), dx.into(), 0.into()])?;
                }
            }
            "dim-y" => {
                let dy = value * px - cy;
                for s in &shapes {
                    self.g.c("translateShape", &[s.clone(), 0.into(), dy.into()])?;
                }
            }
            "dim-w" | "dim-h" => {
                if value <= 0.0 {
                    return self.update();
                }
                let locked = el("dim-lock-ratio").map_or(true, |e| prop(&e, "checked").is_truthy());
                let (sx, sy);
                if id == "dim-w" {
                    if cur_w <= 1e-9 {
                        return Ok(());
                    }
                    sx = (value * px) / cur_w;
                    sy = if locked { sx } else { 1.0 };
                } else {
                    if cur_h <= 1e-9 {
                        return Ok(());
                    }
                    sy = (value * px) / cur_h;
                    sx = if locked { sy } else { 1.0 };
                }
                // Skalieren von der linken unteren Ecke aus -> das Teil bleibt auf dem Bett
                for s in &shapes {
                    self.g.c("scaleShape", &[s.clone(), min_x.into(), min_y.into(), sx.into(), sy.into()])?;
                }
            }
            "dim-angle" => {
                if value != 0.0 {
                    for s in &shapes {
                        self.g.c("rotateShape", &[s.clone(), cx.into(), cy.into(), ((value * std::f64::consts::PI) / 180.0).into()])?;
                    }
                }
                put(&input, "value", "0");
            }
            "dim-depth" => {
                for s in &shapes {
                    put(s, "millingDepth", value);
                }
            }
            "dim-finish" => {
                // Schlichtgang: Aufmaß in mm, 0 = aus
                let a = clamp(0.0, 5.0, value);
                for s in &shapes {
                    if a > 0.0 {
                        put(s, "finishAllow", a);
                    } else {
                        del(s, "finishAllow");
                    }
                }
            }
            _ => {
                // Haltestege: alle drei Werte zusammen an die Auswahl (Anzahl 0 = keine Stege)
                let n_of = |f: &str, d: f64| {
                    let v = field(f);
                    if v.is_finite() && v >= 0.0 {
                        v
                    } else {
                        d
                    }
                };
                let (n, l, h) = (Math::round(n_of("dim-tab-n", 0.0)), n_of("dim-tab-w", 5.0), n_of("dim-tab-h", 1.5));
                for s in &shapes {
                    put(s, "tabLen", l);
                    put(s, "tabH", h);
                    // eine neue Anzahl heißt: wieder automatisch verteilen
                    if id == "dim-tab-n" {
                        put(s, "tabN", n);
                        put(s, "tabMode", "auto");
                    } else if get(s, "tabMode") != JsValue::from("manual") {
                        put(s, "tabN", n);
                    }
                }
            }
        }
        self.update()?;
        self.redraw()
    }

    /// Fräsrichtung je Form (leer = Standard, wie bisher)
    fn mill_dir(&self, v: JsValue) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let v = self.g.c("cleanMillDir", &[v])?;
        for s in selected(&st)? {
            if v.is_truthy() {
                put(&s, "millDir", v.clone());
            } else {
                del(&s, "millDir");
            }
        }
        self.redraw()
    }

    /// Starthöhe je Form: oben (keine Angabe), Boden der Tasche ("pocket") oder eigene Tiefe in mm
    fn start(&self) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let kind = value("dim-start");
        let mm = field("dim-start-mm");
        let mm = if mm > 0.0 && mm.is_finite() { clamp(0.05, 500.0, mm) } else { 2.0 };
        for s in selected(&st)? {
            match kind.as_str() {
                "pocket" => put(&s, "millStart", "pocket"),
                "own" => put(&s, "millStart", mm),
                _ => del(&s, "millStart"),
            }
        }
        self.update()?;
        self.redraw()
    }

    /// An-/Wegfahren je Form (beides aus = keine Angaben an der Form, alles wie bisher)
    fn lead(&self) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let ty = if el("dim-lead-type").is_some() && value("dim-lead-type") == "line" { "line" } else { "arc" };
        let n = field("dim-lead-len");
        let l = if n.is_finite() && n > 0.0 { clamp(self.k("LEAD_MIN"), self.k("LEAD_MAX"), n).into() } else { self.g.v("LEAD_DEFAULT_LEN") };
        let (lin, lout) = (checked("dim-lead-in"), checked("dim-lead-out"));
        for s in selected(&st)? {
            if lin {
                put(&s, "leadIn", true);
            } else {
                del(&s, "leadIn");
            }
            if lout {
                put(&s, "leadOut", true);
            } else {
                del(&s, "leadOut");
            }
            if get(&s, "leadIn").is_truthy() || get(&s, "leadOut").is_truthy() {
                put(&s, "leadType", ty);
                put(&s, "leadLen", l.clone());
            } else {
                del(&s, "leadType");
                del(&s, "leadLen");
            }
        }
        self.update()?;
        self.redraw()
    }

    /// Trochoidal je Form (trochoid.ts): nur geschlossene Formen außen/innen; ohne Häkchen keine Angaben an der Form
    fn tro(&self) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let Some(on) = el("dim-tro").map(|e| prop(&e, "checked").is_truthy()) else { return Err(terr("dim-tro")) };
        let down = field("dim-tro-down");
        let d = self.g.v("TRO_DEFAULT");
        for s in selected(&st)? {
            for k in ["tro", "troW", "troStep", "troDown"] {
                del(&s, k);
            }
            if !on || !self.fits("troFits", &s)? {
                continue;
            }
            put(&s, "tro", true);
            put(&s, "troW", between(field("dim-tro-w"), get(&d, "w"), self.k("TRO_W_MIN"), self.k("TRO_W_MAX")));
            put(&s, "troStep", between(field("dim-tro-step"), get(&d, "step"), self.k("TRO_STEP_MIN"), self.k("TRO_STEP_MAX")));
            if down > 0.0 {
                put(&s, "troDown", between(down, 1.into(), 0.05, 200.0));
            }
        }
        self.update()?;
        self.redraw()
    }

    /// Flöte je Form (fluting.ts): nur offene Linien „auf Linie“
    fn flute(&self) -> R<()> {
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let Some(on) = el("dim-flute").map(|e| prop(&e, "checked").is_truthy()) else { return Err(terr("dim-flute")) };
        let Some(ease) = el("dim-flute-ease") else { return Err(terr("dim-flute-ease")) };
        let linear = text(&prop(&ease, "value")) == "linear";
        let d = self.g.v("FLUTE_DEFAULT");
        for s in selected(&st)? {
            for k in ["flute", "fluteIn", "fluteOut", "fluteStart", "fluteEnd", "fluteEase"] {
                del(&s, k);
            }
            if !on || !self.fits("fluteFits", &s)? {
                continue;
            }
            put(&s, "flute", true);
            put(&s, "fluteIn", between(field("dim-flute-in"), get(&d, "in"), 0.0, 5000.0));
            put(&s, "fluteOut", between(field("dim-flute-out"), get(&d, "out"), 0.0, 5000.0));
            put(&s, "fluteStart", between(field("dim-flute-start"), get(&d, "start"), 0.0, 100.0));
            put(&s, "fluteEnd", between(field("dim-flute-end"), get(&d, "end"), 0.0, 100.0));
            if linear {
                put(&s, "fluteEase", "linear");
            }
        }
        self.update()?;
        self.redraw()
    }

    /// Zwiebelhaut je Form (onionSkin.ts): ohne Häkchen keine Angaben an der Form, alles wie bisher. Gesetzt wird sie
    /// nur an Formen, bei denen sie wirken kann (geschlossen, außen/innen) – die anderen bleiben, wie sie sind.
    fn skin(&self, from_h: bool) -> R<()> {
        let st = state();
        let (Some(on_el), Some(h_el)) = (el("dim-skin-on"), el("dim-skin-h")) else { return Ok(()) };
        if no_state(&st) {
            return Ok(());
        }
        let h = js_sys::parse_float(&text(&prop(&h_el, "value")));
        // Dicke 0 (oder leer) heißt: keine Haut
        let on = prop(&on_el, "checked").is_truthy() && (!from_h || h > 0.0);
        let thick: JsValue = if h > 0.0 { clamp(self.k("SKIN_MIN"), self.k("SKIN_MAX"), h).into() } else { self.g.v("SKIN_DEFAULT") };
        let feed = field("dim-skin-feed");
        let sel = selected(&st)?;
        let facts = self.g.c("skinFacts", &[arr(&sel)])?;
        for (i, s) in sel.iter().enumerate() {
            let fits = if facts.is_truthy() {
                let f = Reflect::get_u32(&facts, i as u32)?;
                if f.is_null() || f.is_undefined() {
                    return Err(terr("skinFacts"));
                }
                get(&f, "fits").is_truthy()
            } else {
                false
            };
            if !on || !fits {
                for k in ["skinH", "skinCut", "skinFeed"] {
                    del(s, k);
                }
                continue;
            }
            put(s, "skinH", thick.clone());
            if el("dim-skin-cut").is_some_and(|e| prop(&e, "checked").is_truthy()) {
                put(s, "skinCut", true);
            } else {
                del(s, "skinCut");
            }
            if get(s, "skinCut").is_truthy() && feed > 0.0 {
                put(s, "skinFeed", Math::max(self.k("SKIN_FEED_MIN"), feed));
            } else {
                del(s, "skinFeed");
            }
        }
        self.update()?;
        self.redraw()
    }

    /// Trägt die echten Millimeter-Maße und Einstellungen der aktuellen Auswahl in die Felder ein
    fn update(&self) -> R<()> {
        let (Some(dx), Some(dy), Some(dw), Some(dh)) = (el("dim-x"), el("dim-y"), el("dim-w"), el("dim-h")) else { return Ok(()) };
        let st = state();
        if no_state(&st) {
            return Ok(());
        }
        let shapes = selected(&st)?;
        let b = self.g.c("groupBounds", &[arr(&shapes)])?;
        if !b.is_truthy() {
            for e in [&dx, &dy, &dw, &dh] {
                put(e, "value", "");
            }
            return Ok(());
        }
        let (min_x, min_y, max_x, max_y) = (num(&get(&b, "minX")), num(&get(&b, "minY")), num(&get(&b, "maxX")), num(&get(&b, "maxY")));
        let px = self.k("MM_TO_PIXEL");
        let fix2 = |v: f64| mc(&v.into(), "toFixed", &[2.into()]);
        put(&dx, "value", fix2(((min_x + max_x) / 2.0) / px)?);
        put(&dy, "value", fix2(((min_y + max_y) / 2.0) / px)?);
        put(&dw, "value", fix2((max_x - min_x) / px)?);
        put(&dh, "value", fix2((max_y - min_y) / px)?);
        let s0 = shapes.first().cloned();
        if let (Some(e), Some(s)) = (el("dim-depth"), &s0) {
            let d = get(s, "millingDepth");
            if d.as_f64().is_some() {
                put(&e, "value", text(&d));
            }
        }
        if let (Some(e), Some(s)) = (el("dim-start"), &s0) {
            let v = get(s, "millStart");
            let own = v.as_f64().filter(|n| *n > 0.0);
            put(&e, "value", if own.is_some() { "own" } else if v == JsValue::from("pocket") { "pocket" } else { "" });
            if let (Some(n), Some(i)) = (own, el("dim-start-mm")) {
                put(&i, "value", text(&n.into()));
            }
            if let Some(r) = doc().get_element_by_id("dim-start-row") {
                let _ = r.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if own.is_some() { "" } else { "none" });
            }
        }
        if let (Some(e), Some(s)) = (el("dim-finish"), &s0) {
            let f = get(s, "finishAllow");
            put(&e, "value", if num(&f) > 0.0 { text(&f) } else { "0".into() });
        }
        if let (Some(e), Some(s)) = (el("dim-mill-dir"), &s0) {
            put(&e, "value", text(&self.g.c("cleanMillDir", &[get(s, "millDir")])?));
        }
        if let Some(s) = &s0 {
            let lo = self.g.c("leadOptions", &[s.clone()])?;
            let has = lo.is_truthy();
            for (id, k) in [("dim-lead-in", "in"), ("dim-lead-out", "out")] {
                if let Some(e) = el(id) {
                    put(&e, "checked", has && get(&lo, k).is_truthy());
                }
            }
            if has {
                let (Some(t), Some(l)) = (el("dim-lead-type"), el("dim-lead-len")) else { return Err(terr("dim-lead")) };
                put(&t, "value", text(&get(&lo, "type")));
                put(&l, "value", text(&get(&lo, "len")));
            }
        }
        // Trochoidal und Flöte: die erste passende Form der Auswahl; passt keine, ist das Häkchen gesperrt
        let opt = |id: &str, fits: &str, on: bool| -> R<()> {
            let mut any = false;
            for s in &shapes {
                if self.fits(fits, s)? {
                    any = true;
                    break;
                }
            }
            if let Some(e) = el(id) {
                put(&e, "checked", on);
                put(&e, "disabled", !any);
            }
            if let Some(b) = doc().get_element_by_id(&format!("{id}-opts")) {
                let _ = b.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if on { "" } else { "none" });
            }
            Ok(())
        };
        let put_id = |id: &str, v: JsValue| {
            if let Some(e) = el(id) {
                put(&e, "value", text(&v));
            }
        };
        let first = |fits: &str, settings: &str| -> R<JsValue> {
            for s in &shapes {
                if self.fits(fits, s)? && self.g.c(settings, &[s.clone()])?.is_truthy() {
                    return self.g.c(settings, &[s.clone()]);
                }
            }
            self.g.c(settings, &[JsValue::UNDEFINED])
        };
        let tro = first("troFits", "troSettings")?;
        opt("dim-tro", "troFits", tro.is_truthy())?;
        if tro.is_truthy() {
            put_id("dim-tro-w", get(&tro, "w"));
            put_id("dim-tro-step", get(&tro, "step"));
            let d = get(&tro, "down");
            put_id("dim-tro-down", if num(&d) > 0.0 { d } else { "".into() });
        }
        let fl = first("fluteFits", "fluteSettings")?;
        opt("dim-flute", "fluteFits", fl.is_truthy())?;
        if fl.is_truthy() {
            put_id("dim-flute-in", get(&fl, "in"));
            put_id("dim-flute-out", get(&fl, "out"));
            put_id("dim-flute-start", get(&fl, "start"));
            put_id("dim-flute-end", get(&fl, "end"));
            put_id("dim-flute-ease", (if get(&fl, "linear").is_truthy() { "linear" } else { "smooth" }).into());
        }
        // Haltestege der ersten Form zeigen (ohne eigene Werte: keine Stege, Länge/Höhe bleiben stehen)
        if let Some(s0) = &s0 {
            let set_n = |id: &str, v: JsValue| {
                if let (Some(e), true) = (el(id), v.as_f64().is_some()) {
                    put(&e, "value", text(&v));
                }
            };
            let manual = get(s0, "tabMode") == JsValue::from("manual");
            let n = if manual {
                let p = get(s0, "tabPts");
                let p = if p.is_truthy() { p } else { js_sys::Array::new().into() };
                get(&p, "length")
            } else {
                let n = get(s0, "tabN");
                if n.is_null() || n.is_undefined() {
                    0.into()
                } else {
                    n
                }
            };
            set_n("dim-tab-n", n);
            set_n("dim-tab-w", get(s0, "tabLen"));
            set_n("dim-tab-h", get(s0, "tabH"));
            if let Some(m) = el("dim-tab-mode") {
                put(&m, "value", if manual { "manual" } else { "auto" });
            }
        }
        // Zwiebelhaut: die erste Form der Auswahl, die eine hat (sonst aus; die zuletzt getippte Dicke bleibt stehen)
        if let Some(on_el) = el("dim-skin-on") {
            // nur Rust (onionSkin.ts → onionskin.rs); ohne Antwort passt nichts und das Häkchen bleibt gesperrt
            let facts = self.g.c("skinFacts", &[arr(&shapes)])?;
            let facts: Vec<JsValue> = if facts.is_null() || facts.is_undefined() { Vec::new() } else { items(&facts)?.iter().collect() };
            let sk = facts
                .iter()
                .find(|f| get(f, "fits").is_truthy() && get(f, "settings").is_truthy())
                .map(|f| get(f, "settings"))
                .filter(|v| !(v.is_null() || v.is_undefined()))
                .unwrap_or(JsValue::NULL);
            let on = sk.is_truthy();
            put(&on_el, "checked", on);
            // an offenen Linien, Taschen, Bohrungen … gibt es nichts auszuschneiden: Häkchen gesperrt
            let off = !facts.iter().any(|f| get(f, "fits").is_truthy());
            put(&on_el, "disabled", off);
            if let Some(h) = el("dim-skin-h") {
                if on {
                    put(&h, "value", text(&get(&sk, "h")));
                } else if !(js_sys::parse_float(&text(&prop(&h, "value"))) > 0.0) {
                    put(&h, "value", text(&self.g.v("SKIN_DEFAULT")));
                }
                put(&h, "disabled", prop(&on_el, "disabled"));
            }
            let cut = on && get(&sk, "cut").is_truthy();
            if let Some(c) = el("dim-skin-cut") {
                put(&c, "checked", cut);
            }
            if let Some(f) = el("dim-skin-feed") {
                let feed = get(&sk, "feed");
                put(&f, "value", if cut && num(&feed) > 0.0 { text(&feed) } else { String::new() });
            }
            let show = |id: &str, on: bool| {
                if let Some(e) = doc().get_element_by_id(id) {
                    let _ = e.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if on { "" } else { "none" });
                }
            };
            show("dim-skin-cut-row", on);
            show("dim-skin-feed-row", cut);
        }
        Ok(())
    }
}

fn host() -> Option<Rc<Host>> {
    HOST.with(|h| h.borrow().clone())
}
/// Fehler wie früher in der Konsole des Fensters zeigen (ein Wurf in einem Ereignis-Abhörer)
fn report(r: R<()>) {
    if let Err(e) = r {
        web_sys::console::error_1(&e);
    }
}
fn on(id: &str, ev: &str, f: impl Fn(web_sys::Event) + 'static) {
    if let Some(e) = doc().get_element_by_id(id) {
        let c = Closure::<dyn Fn(web_sys::Event)>::new(f);
        let _ = e.add_event_listener_with_callback(ev, c.as_ref().unchecked_ref());
        c.forget();
    }
}

/// Felder anmelden (einmal beim Start). host: Funktionen und Grenzwerte aus TypeScript (shapeTransform, tabs, millDir,
/// millLead, trochoid, fluting, onionSkin), redraw: Zeichnung neu malen
#[wasm_bindgen]
pub fn prop_inputs_setup(host: JsValue, redraw: JsValue) {
    let h = Rc::new(Host { g: G(host), redraw });
    HOST.with(|x| *x.borrow_mut() = Some(h.clone()));
    let x = h.clone();
    on("dim-tab-mode", "change", move |_| report(x.tab_mode()));
    let x = h.clone();
    on("dim-mill-dir", "change", move |e| {
        let v = e.target().map(|t| get(&t.into(), "value")).unwrap_or(JsValue::UNDEFINED);
        report(x.mill_dir(v))
    });
    for id in ["dim-start", "dim-start-mm"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.start()));
    }
    for id in ["dim-lead-in", "dim-lead-out", "dim-lead-type", "dim-lead-len"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.lead()));
    }
    for id in ["dim-tro", "dim-tro-w", "dim-tro-step", "dim-tro-down"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.tro()));
    }
    for id in ["dim-flute", "dim-flute-in", "dim-flute-out", "dim-flute-start", "dim-flute-end", "dim-flute-ease"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.flute()));
    }
    for id in ["dim-skin-on", "dim-skin-h", "dim-skin-cut", "dim-skin-feed"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.skin(id == "dim-skin-h")));
    }
    for id in ["dim-x", "dim-y", "dim-w", "dim-h", "dim-angle", "dim-depth", "dim-finish", "dim-tab-n", "dim-tab-w", "dim-tab-h"] {
        let x = h.clone();
        on(id, "change", move |_| report(x.apply(id)));
        let x = h.clone();
        on(id, "keydown", move |e| {
            if get(&e, "key") == JsValue::from("Enter") {
                report(x.apply(id));
                if let Some(t) = doc().get_element_by_id(id) {
                    let _ = t.unchecked_ref::<web_sys::HtmlElement>().blur();
                }
            }
        });
    }
}

/// Maße und Einstellungen der Auswahl in die Felder schreiben (nach jeder Änderung der Auswahl)
#[wasm_bindgen]
pub fn prop_inputs_update() {
    if let Some(h) = host() {
        report(h.update());
    }
}
