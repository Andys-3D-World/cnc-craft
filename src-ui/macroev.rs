//! MACROS AT EVENTS (part of macroh.rs): a macro after connecting, after homing or after a finished job.
//!
//! Nothing starts moving by itself: only a macro whose lines neither move nor switch anything on (macrocalc::harmless,
//! e.g. `G54`, `M9`) runs at once. Every other one is shown and asked for – each time. A stopped or aborted job starts
//! nothing, and neither does switching between machines.
use super::*;
use crate::macrocalc;

const KEY_EV: &str = "cnc_craft_macro_events";
/// (name in the settings, text key)
const EVENTS: [(&str, &str); 3] = [("connect", "macro.ev.connect"), ("homed", "macro.ev.homed"), ("done", "macro.ev.done")];
/// how long an event waits for the machine to stand still and for open dialogs
const WAIT_MS: f64 = 60000.0;

thread_local! {
    /// a newer event replaces a waiting one
    static TURN: RefCell<u32> = const { RefCell::new(0) };
    /// last seen (machine, homing state)
    static HOME: RefCell<(String, String)> = RefCell::new(Default::default());
}

fn chosen() -> JsValue {
    storage()
        .and_then(|s| s.get_item(KEY_EV).ok().flatten())
        .and_then(|s| JSON::parse(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| Object::new().into())
}
fn find(c: &Ctx, id: &str) -> Option<JsValue> {
    if id.is_empty() {
        return None;
    }
    load(c).iter().find(|m| pget(m, "id").map(|v| jstr(&v)).as_deref() == Ok(id))
}
fn el(tag: &str, class: &str, text: &str) -> R<JsValue> {
    let e = mc(&doc(), "createElement", &[tag.into()])?;
    set(&e, "className", class);
    set(&e, "textContent", text);
    Ok(e)
}
fn add(to: &JsValue, what: &JsValue) -> R<()> {
    mc(to, "appendChild", &[what.clone()]).map(|_| ())
}

/// The three lists below the buttons (nothing as long as there are no macros)
pub(super) fn render(c: &Rc<Ctx>) -> R<()> {
    let bx = by_id("macro-events");
    if !bx.is_truthy() {
        return Ok(());
    }
    mc(&bx, "replaceChildren", &[])?;
    let list = load(c);
    if list.length() == 0 {
        return Ok(());
    }
    let have = chosen();
    let head = el("div", "tool-scope", &jstr(&c.g.t("macro.ev.title")?))?;
    set(&head, "title", c.g.t("macro.ev.tip")?);
    add(&bx, &head)?;
    for (ev, key) in EVENTS {
        let row = el("label", "prop-row", "")?;
        set(&row, "title", c.g.t("macro.ev.tip")?);
        add(&row, &el("span", "", &jstr(&c.g.t(key)?))?)?;
        let sel = el("select", "prop-input macro-ev", "")?;
        set(&sel, "id", format!("macro-ev-{ev}"));
        let none = el("option", "", &jstr(&c.g.t("macro.ev.none")?))?;
        set(&none, "value", "");
        add(&sel, &none)?;
        for m in list.iter() {
            let o = el("option", "", &jstr(&pget(&m, "name")?))?;
            set(&o, "value", pget(&m, "id")?);
            add(&sel, &o)?;
        }
        let id = jstr(&pget(&have, ev)?);
        // a deleted macro: nothing chosen
        set(&sel, "value", if find(c, &id).is_some() { id } else { String::new() });
        let s2 = sel.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let o = chosen();
            set(&o, ev, pget(&s2, "value").unwrap_or(JsValue::UNDEFINED));
            if let (Some(st), Ok(s)) = (storage(), stringify(&o)) {
                let _ = st.set_item(KEY_EV, &s);
            }
        })
        .into_js_value();
        mc(&sel, "addEventListener", &["change".into(), cb])?;
        add(&row, &sel)?;
        add(&bx, &row)?;
    }
    Ok(())
}

/// Every event of the machine
pub(super) fn on_machine(c: &Rc<Ctx>, ev: &JsValue) -> R<()> {
    let d = pget(ev, "detail")?;
    if !some(&d) {
        return Ok(());
    }
    let data = pget(&d, "data")?;
    let flag = |k: &str| some(&data) && pget(&data, k).is_ok_and(|v| v.is_truthy());
    match jstr(&pget(&d, "type")?).as_str() {
        "connected" if !flag("switched") => fire(c, 0),
        // a check run in the controller ($C, "check") is no finished job
        "job-done" if !flag("aborted") && !flag("check") => fire(c, 2),
        // "homing": $H was sent – classic GRBL then reports nothing until it is done
        "status" | "homing" => {
            let m = c.g.v("machine");
            let now = (jstr(&c.g.c("activeMachineId", &[])?), jstr(&pget(&m, "homeState")?));
            let before = HOME.with(|h| h.replace(now.clone()));
            if before.0 == now.0 && before.1 == "pending" && now.1 == "homed" {
                fire(c, 1);
            }
        }
        "disconnected" => TURN.with(|t| *t.borrow_mut() += 1), // whatever waits: no more
        _ => {}
    }
    Ok(())
}

fn fire(c: &Rc<Ctx>, which: usize) {
    let (ev, _) = EVENTS[which];
    let id = pget(&chosen(), ev).map(|v| jstr(&v)).unwrap_or_default();
    if find(c, &id).is_none() {
        return;
    }
    let turn = TURN.with(|t| {
        *t.borrow_mut() += 1;
        *t.borrow()
    });
    let c = c.clone();
    let _ = crate::edcmd::go(async move { run(c, which, id, turn).await });
}

async fn run(c: Rc<Ctx>, which: usize, id: String, turn: u32) -> R<()> {
    let t0 = js_sys::Date::now();
    let conn = c.g.c("activeMachineId", &[])?;
    let still_wanted = |c: &Ctx| -> R<bool> { Ok(TURN.with(|t| *t.borrow()) == turn && c.g.c("activeMachineId", &[])? == conn) };
    // right after connecting the state is not known yet
    loop {
        crate::macrun::pause(300).await;
        if !still_wanted(&c)? || js_sys::Date::now() - t0 > WAIT_MS {
            return Ok(());
        }
        let state = jstr(&pget(&pget(&c.g.v("machine"), "status")?, "state")?);
        if state == "Idle" && !blocked(&c)?.is_truthy() && !crate::hjog::dialog_open() {
            break;
        }
    }
    let Some(m) = find(&c, &id) else { return Ok(()) };
    let lines = c.g.c("macroLines", &[pget(&m, "gcode")?])?;
    let safe = items(&lines)?.iter().all(|l| macrocalc::harmless(&jstr(&l)));
    if !safe {
        let when = c.g.t(EVENTS[which].1)?;
        let title = c.g.tw("macro.confirmTitle", &[("name", pget(&m, "name")?)])?;
        let text = format!("{}\n\n{}", jstr(&c.g.tw("macro.ev.ask", &[("when", when)])?), jstr(&mc(&lines, "join", &["\n".into()])?));
        let choices = Array::of2(
            // this question comes up by itself, maybe while typing: Enter must not start anything
            &obj(&[("key", "cancel".into()), ("label", c.g.t("dlg.cancel")?), ("cancel", true.into()), ("primary", true.into())]),
            &obj(&[("key", "run".into()), ("label", c.g.t("macro.confirmRun")?)]),
        );
        if aw(c.g.c("askChoice", &[title, text.into(), choices.into()])?).await? != JsValue::from("run") {
            return Ok(());
        }
        // a lot can have changed while the question was open
        if !still_wanted(&c)? {
            return Ok(());
        }
        let why = blocked(&c)?;
        if why.is_truthy() {
            return lg(&c, c.g.t(&format!("macro.block.{}", jstr(&why)))?);
        }
    }
    aw(c.g.c("runMacro", &[m, c.log.clone(), update_fn(&c)])?).await?;
    Ok(())
}
