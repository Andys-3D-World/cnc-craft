//! PRÜFUNGEN VOR DEM START – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/limitGuard.ts` und `src/ui/magazineStart.ts`:
//! Maschinengrenzen (nur GRBL-Familie) und Werkzeugmagazin. Gestartet wird hier nie: die Antwort ist nur „darf“ (true)
//! oder „darf nicht“ (false); der Start selbst bleibt ein eigener Klick in machineStream.ts.
//! - Grenzen: Eingaben (Lage, $130–$132, $22/$23/$27, Drehachse) liest Rust hier; die Rechnung ist src-wasm/softlimits
//!   (über `host.softLimits`, prüft die Antwort). Ohne gültige Antwort: Start gesperrt. Über der Grenze: rote Meldung
//!   und „Trotzdem starten“ nur bewusst im Fenster.
//! - Magazin: Werkzeugnummern und Plätze rechnet src-wasm/magazine (`host.magStart`); ohne gültige Antwort: gesperrt.
//!   Was in der Spindel steckt (sicher bestätigt), bleibt im TypeScript (`host.confirmSpindle`, `spindleKnown`).
//! Alles, was sendet oder fährt (`$$`, Werkzeug holen), ruft weiterhin das TypeScript über `host`.
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::Cell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

thread_local! {
    /// Fenster „Trotzdem starten?“ ist offen – ein zweiter Start wartet nicht, er wird abgelehnt
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        global_fn("Object").call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
/// String(v) wie im TypeScript
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn num(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
fn arr(items: Vec<JsValue>) -> JsValue {
    items.into_iter().collect::<Array>().into()
}
fn mtry(o: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return Ok(JsValue::UNDEFINED);
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a)
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}
/// x | 0 (ToInt32) wie in JavaScript
fn int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}
fn is_int(v: &JsValue) -> bool {
    js_sys::Number::is_integer(v)
}
fn list_of(v: &JsValue) -> Option<Array> {
    if Array::is_array(v) {
        Some(v.clone().unchecked_into())
    } else {
        None
    }
}
/// Array.isArray(v) && v.every(x => typeof x === "string")
fn str_list(v: &JsValue) -> bool {
    list_of(v).is_some_and(|a| a.iter().all(|x| x.is_string()))
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn grbl(&self) -> bool {
        get(&self.m(), "protocol") == JsValue::from_str("grbl")
    }
    /// askChoice(title, text, choices, danger) -> gewählter Schlüssel
    async fn ask(&self, title: &str, text: &str, choices: Vec<JsValue>, danger: bool) -> String {
        let p = self.call("askChoice", &[title.into(), text.into(), arr(choices), danger.into()]);
        jstr(&wait(p).await.unwrap_or(JsValue::UNDEFINED))
    }
}
fn choice(key: &str, label: &str, cancel: bool, primary: bool) -> JsValue {
    let mut p: Vec<(&str, JsValue)> = vec![("key", key.into()), ("label", label.into())];
    if cancel {
        p.push(("cancel", true.into()));
    }
    if primary {
        p.push(("primary", true.into()));
    }
    obj(&p)
}

// ---------------------------------------------------------------------------------------------------------------------
// Maschinengrenzen

fn fmt2(v: &JsValue) -> String {
    jstr(&mtry(v, "toFixed", &[JsValue::from_f64(2.0)]).unwrap_or(JsValue::UNDEFINED))
}
fn over_text(h: &Host, o: &JsValue) -> String {
    let axis = get(o, "axis");
    let by = fmt2(&get(o, "by"));
    let kind = get(o, "kind");
    if kind == JsValue::from_str("span") {
        return h.tv("lim.span", &[("axis", axis), ("by", by.into())]);
    }
    let dir = if kind == JsValue::from_str("+") { "+" } else { "−" };
    h.tv("lim.over", &[("axis", axis), ("by", by.into()), ("dir", dir.into())])
}

/// Eingaben für die Prüfung (Lage, Einstellungen der Steuerung) – ohne die Rechnung
fn inputs(h: &Host) -> (JsValue, JsValue) {
    let m = h.m();
    let settings = get(&m, "settings");
    let snum = |k: &str| {
        let v = mtry(&settings, "get", &[k.into()]).unwrap_or(JsValue::UNDEFINED);
        let v = if v.is_null() || v.is_undefined() { String::new() } else { jstr(&v) };
        js_sys::parse_float(&v)
    };
    let status = get(&m, "status");
    let mpos = get(&status, "mpos");
    let wpos = get(&status, "wpos");
    let wco = arr((0..3)
        .map(|i| JsValue::from_f64(num(&get(&mpos, &i.to_string())) - num(&get(&wpos, &i.to_string()))))
        .collect());
    let start = obj(&[("wpos", wpos.clone()), ("wco", wco), ("activeWcs", get(&m, "wcs"))]);
    // Referenziert? $22 aus: Zählerstand ohne Bezug. Nach Alarm/$X auch nicht. Sonst ($22 an, kein Alarm seit Verbinden): ja.
    let homed = (int32(snum("$22")) & 1) == 1 && get(&m, "homeState") != JsValue::from_str("lost");
    let rot = get(&h.0, "rotary");
    let skip = if get(&rot, "on").is_truthy()
        && get(&rot, "axis") != JsValue::from_str("a")
        && !h.call("isPlasma", &[]).is_truthy()
        && !h.call("isLathe", &[]).is_truthy()
    {
        arr(vec![JsValue::from_f64(if get(&rot, "along") == JsValue::from_str("y") {
            0.0
        } else {
            1.0
        })])
    } else {
        arr(vec![])
    };
    let env = obj(&[
        ("travel", arr(vec![snum("$130").into(), snum("$131").into(), snum("$132").into()])),
        ("homeDirMask", JsValue::from_f64(int32(snum("$23")) as f64)),
        ("pulloff", snum("$27").into()),
        ("homed", homed.into()),
        ("mpos", mpos),
        ("wpos", wpos),
        ("skip", skip),
    ]);
    (start, env)
}

/// Prüfung: nur Rust (softlimits.rs über host.softLimits) – nur ein vollständiges Ergebnis gilt, sonst ein Fehler
fn evaluate(h: &Host, lines: &JsValue) -> Result<(JsValue, JsValue), JsValue> {
    let (start, env) = inputs(h);
    let text = mtry(lines, "join", &["\n".into()])?;
    let x = mtry(&h.0, "softLimits", &[obj(&[("text", text), ("start", start), ("env", env)])])?;
    let res = get(&x, "res");
    let ext = get(&x, "ext");
    let over_ok = list_of(&get(&res, "over")).is_some_and(|a| {
        a.iter()
            .all(|o| get(&o, "axis").is_string() && js_sys::Number::is_finite(&get(&o, "by")))
    });
    let ok = res.is_truthy()
        && ext.is_truthy()
        && over_ok
        && Array::is_array(&get(&res, "zLaterOver"))
        && str_list(&get(&res, "unknownAxes"))
        && str_list(&get(&res, "noSettings"))
        && get(&res, "notHomed").as_bool().is_some()
        && str_list(&get(&ext, "notes"));
    if !ok {
        return Err("softLimits".into());
    }
    Ok((ext, res))
}

fn joined(h: &Host, v: &JsValue) -> Vec<String> {
    list_of(v).map(|a| a.iter().map(|o| over_text(h, &o)).collect()).unwrap_or_default()
}
fn join_strs(v: &JsValue) -> String {
    jstr(&mtry(v, "join", &[", ".into()]).unwrap_or(JsValue::UNDEFINED))
}

/// Für das Einrichteblatt: nur die sicheren Überschreitungen als Text (keine Maschine: nichts)
/// host = { t, machine, rotary, isLathe, isPlasma, softLimits }
#[wasm_bindgen]
pub fn limit_report(host: JsValue, lines: JsValue) -> JsValue {
    let h = Host(host);
    if !get(&h.m(), "connected").is_truthy() || !h.grbl() {
        return arr(vec![]);
    }
    let Ok((_, res)) = evaluate(&h, &lines) else {
        return arr(vec![h.t("lim.noRust").into()]);
    };
    let over = joined(&h, &get(&res, "over"));
    if over.is_empty() {
        return arr(vec![]);
    }
    arr(vec![h.tv("sheet.limitOver", &[("list", over.join(", ").into())]).into()])
}

/// Darf der Job starten? (Promise<boolean>)
/// host = { t, log, machine, rotary, isLathe, isPlasma, softLimits, sendAndWait, askChoice }
#[wasm_bindgen]
pub fn limits_allow_start(host: JsValue, lines: JsValue) -> Promise {
    future_to_promise(async move {
        let h = Host(host);
        Ok(limits_allow(&h, &lines).await.into())
    })
}

async fn limits_allow(h: &Host, lines: &JsValue) -> bool {
    if !h.grbl() {
        return true;
    }
    if ASKING.with(|a| a.get()) {
        return false;
    }
    let m = h.m();
    let has130 = mtry(&get(&m, "settings"), "has", &["$130".into()])
        .unwrap_or(JsValue::FALSE)
        .is_truthy();
    if !has130 && get(&get(&m, "status"), "state") == JsValue::from_str("Idle") {
        // Fehler egal: unten kommt die Warnung „Einstellungen fehlen“
        if let Ok(p) = mtry(&h.0, "sendAndWait", &["$$".into(), JsValue::from_f64(5000.0), true.into()]) {
            let _ = wait(p).await;
        }
    }
    // ungeprüft fährt nichts los: ohne Antwort von Rust ist der Start gesperrt
    let Ok((ext, res)) = evaluate(h, lines) else {
        h.log(&format!("⛔ {}", h.t("lim.noRust")));
        return false;
    };
    if get(&res, "notHomed").is_truthy() {
        h.log(&format!("⚠ {}", h.t("lim.notHomed")));
    }
    let no_settings = get(&res, "noSettings");
    if num(&get(&no_settings, "length")) > 0.0 {
        h.log(&format!(
            "⚠ {}",
            h.tv("lim.noSettings", &[("axes", join_strs(&no_settings).into())])
        ));
    }
    let unknown = get(&res, "unknownAxes");
    if num(&get(&unknown, "length")) > 0.0 {
        h.log(&format!("⚠ {}", h.tv("lim.unknownPos", &[("axes", join_strs(&unknown).into())])));
    }
    if let Some(notes) = list_of(&get(&ext, "notes")) {
        for n in notes.iter() {
            h.log(&format!("⚠ {}", h.t(&format!("lim.note.{}", jstr(&n)))));
        }
    }
    let z_later = joined(h, &get(&res, "zLaterOver"));
    if !z_later.is_empty() {
        h.log(&format!("⚠ {}", h.tv("lim.zLater", &[("list", z_later.join(", ").into())])));
    }
    let list = joined(h, &get(&res, "over"));
    if list.is_empty() {
        return true;
    }
    h.log(&format!("⛔ {}", h.tv("lim.blocked", &[("list", list.join(", ").into())])));
    ASKING.with(|a| a.set(true));
    let pick = h
        .ask(
            &h.t("lim.title"),
            &format!("{}\n\n{}", list.join("\n"), h.t("lim.hint")),
            vec![
                choice("force", &h.t("lim.force"), false, false),
                choice("cancel", &h.t("lim.cancel"), true, true),
            ],
            true,
        )
        .await;
    ASKING.with(|a| a.set(false));
    if pick != "force" {
        return false;
    }
    h.log(&format!("⚠ {}", h.t("lim.forced")));
    true
}

// ---------------------------------------------------------------------------------------------------------------------
// Werkzeugmagazin

/// Darf der Job mit dem Magazin starten? (Promise<boolean>)
/// host = { t, log, machine, rackOn, magazine, getTools, magStart, atcBlocked, atcManual, confirmSpindle, spindleText,
///          spindleKnown, askChoice }
#[wasm_bindgen]
pub fn magazine_allows_start(host: JsValue, lines: JsValue, first_tool: JsValue, resume: bool) -> Promise {
    future_to_promise(async move {
        let h = Host(host);
        Ok(magazine_allows(&h, &lines, &first_tool, resume).await.into())
    })
}

async fn magazine_allows(h: &Host, lines: &JsValue, first_tool: &JsValue, resume: bool) -> bool {
    if !h.call("rackOn", &[]).is_truthy() || !h.grbl() {
        return true;
    }
    let m = h.call("magazine", &[]);
    let tools = h.call("getTools", &[]);
    let tool_list = list_of(&tools).unwrap_or_default();
    // nur Rust liest die Werkzeugnummern und sucht die Plätze (magazine.rs); ohne Antwort startet der Job nicht
    let ids = arr(tool_list.iter().map(|x| get(&x, "id")).collect());
    let find: JsValue = if !resume && first_tool.is_truthy() {
        first_tool.clone()
    } else {
        "".into()
    };
    let text = mtry(lines, "join", &["\n".into()]).unwrap_or(JsValue::UNDEFINED);
    let r = h.call(
        "magStart",
        &[obj(&[("m", m.clone()), ("text", text), ("first", find), ("ids", ids)])],
    );
    let nums = list_of(&get(&r, "nums"));
    let slots = list_of(&get(&r, "slots"));
    let first = get(&r, "first");
    let valid = r.is_truthy()
        && nums.as_ref().is_some_and(|a| a.iter().all(|n| is_int(&n) && num(&n) >= 0.0))
        && (first.is_null() || is_int(&first))
        && slots.as_ref().zip(nums.as_ref()).is_some_and(|(s, n)| s.length() == n.length());
    if !valid {
        h.log(&format!("⛔ {}", h.t("mag.err.noRust")));
        return false;
    }
    let (nums, slots) = (nums.unwrap(), slots.unwrap());
    let in_spindle = get(&m, "inSpindle");
    if nums.length() == 0 && (first.is_null() || first == in_spindle) {
        return true;
    }
    let tool_at = |n: f64| -> JsValue { tool_list.get((n - 1.0) as u32) };
    let ask_hand = |text: String| async move {
        h.ask(
            &h.t("mag.title"),
            &text,
            vec![
                choice("no", &h.t("dlg.cancel"), true, true),
                choice("hand", &h.t("mag.byHand"), false, false),
            ],
            false,
        )
        .await
            == "hand"
    };
    let missing: Vec<f64> = nums
        .iter()
        .enumerate()
        .filter(|(i, n)| !n.is_truthy() || slots.get(*i as u32).is_null())
        .map(|(_, n)| num(&n))
        .collect();
    if !missing.is_empty() {
        let list: Vec<String> = missing
            .iter()
            .map(|&n| {
                if n != 0.0 {
                    let t = if n >= 1.0 { tool_at(n) } else { JsValue::UNDEFINED };
                    let name = if t.is_truthy() {
                        format!(" {}", jstr(&get(&t, "name")))
                    } else {
                        String::new()
                    };
                    format!("T{}{}", jstr(&JsValue::from_f64(n)), name)
                } else {
                    "T?".to_string()
                }
            })
            .collect();
        return ask_hand(h.tv("mag.missing", &[("list", list.join(", ").into())])).await;
    }
    let b = h.call("atcBlocked", &[]);
    let why = get(&b, "why");
    if why.is_truthy() {
        return ask_hand(h.tv(&format!("mag.why.{}", jstr(&why)), &[("n", get(&b, "n"))])).await;
    }
    let sure = wait(h.call("confirmSpindle", &[])).await.unwrap_or(JsValue::FALSE);
    if !sure.is_truthy() {
        h.log(&h.t("mag.why.spindle"));
        return false;
    }
    let now_in = get(&h.call("magazine", &[]), "inSpindle");
    if !first.is_null() && first != now_in {
        let name = tool_list
            .iter()
            .find(|x| get(x, "id") == *first_tool)
            .map(|x| get(&x, "name"))
            .unwrap_or(JsValue::UNDEFINED);
        let name = if name.is_truthy() { name } else { "?".into() };
        let pick = h
            .ask(
                &h.t("mag.title"),
                &h.tv(
                    "mag.firstAsk",
                    &[("tool", name), ("n", first.clone()), ("now", h.call("spindleText", &[]))],
                ),
                vec![
                    choice("no", &h.t("dlg.cancel"), true, false),
                    choice("get", &h.t("mag.firstGet"), false, true),
                ],
                false,
            )
            .await;
        if pick == "get" {
            let ok = wait(h.call("atcManual", &["get".into(), first.clone()]))
                .await
                .unwrap_or(JsValue::FALSE);
            if ok.is_truthy() {
                h.call("spindleKnown", &[]);
                h.log(&h.t("mag.firstDone"));
            }
        }
        return false; // Start ist immer ein eigener Klick
    }
    true
}
