//! DRIVING WITH THE KEYBOARD (part of connw.rs): arrow keys = X/Y, Page Up/Down = Z. A key does the same as the button with
//! that arrow on the screen – one step, or driving while it is held ("drive while held", holdJog.ts).
//!
//! Safety: off at every start, off again when the connection is gone. Keys only count while the arrows are visible, CNC
//! Craft is the active window, no dialog is open and the cursor is in no input field. Letting go, any second key, a click
//! into a field, another tab of the panel or losing the focus stops at once. A stopped drive needs a new key press: key repeat never starts one.
use super::*;

thread_local! {
    static ON: RefCell<bool> = const { RefCell::new(false) };
    /// the key that is held down
    static HELD: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Which button belongs to which key
fn button(key: &str) -> Option<&'static str> {
    Some(match key {
        "ArrowLeft" => "#jog-x-minus",
        "ArrowRight" => "#jog-x-plus",
        "ArrowUp" => "#jog-y-plus",
        "ArrowDown" => "#jog-y-minus",
        "PageUp" => ".btn-z[data-cmd=\"Z1\"]",
        "PageDown" => ".btn-z[data-cmd=\"Z-1\"]",
        _ => return None,
    })
}

fn visible(el: &JsValue) -> bool {
    el.is_truthy() && jnum(&get(&mcall(el, "getClientRects", &[]), "length")) > 0.0
}
/// Does the element take keys itself?
fn editable(el: &JsValue) -> bool {
    if !el.is_truthy() {
        return false;
    }
    match jstr(&get(el, "tagName")).as_str() {
        "INPUT" => !matches!(jstr(&get(el, "type")).as_str(), "checkbox" | "radio" | "button"),
        "TEXTAREA" | "SELECT" => true,
        _ => get(el, "isContentEditable").is_truthy(),
    }
}
fn ready() -> bool {
    let doc = get(&win(), "document");
    ON.with(|o| *o.borrow())
        && connected()
        && !get(&doc, "hidden").is_truthy()
        && mcall(&doc, "hasFocus", &[]).is_truthy()
        && !crate::hjog::dialog_open()
        && !editable(&get(&doc, "activeElement"))
        && visible(&byid("jog-pad"))
}
fn release() {
    if HELD.with(|h| h.borrow_mut().take()).is_some() {
        hc("holdRelease", &[]);
    }
}
fn swallow(e: &JsValue) {
    mcall(e, "preventDefault", &[]);
    mcall(e, "stopImmediatePropagation", &[]);
}

fn key_down(e: &JsValue) {
    if !ON.with(|o| *o.borrow()) {
        return;
    }
    let key = jstr(&get(e, "key"));
    let sel = button(&key);
    let held = HELD.with(|h| h.borrow().clone());
    if let Some(h) = &held {
        if *h == key {
            swallow(e); // repeat
            return;
        }
        // a second key: stop, and the first one has to be pressed anew
        hc("holdRelease", &[]);
    }
    let modified = ["metaKey", "ctrlKey", "altKey", "shiftKey"].iter().any(|k| get(e, k).is_truthy());
    let (Some(sel), false, true) = (sel, modified, ready()) else { return };
    swallow(e);
    if held.is_some() || get(e, "repeat").is_truthy() {
        return;
    }
    let btn = mcall(&get(&win(), "document"), "querySelector", &[sel.into()]);
    if !visible(&btn) {
        return;
    }
    HELD.with(|h| *h.borrow_mut() = Some(key));
    if prefs_hold() {
        press(&btn);
    } else {
        run_now(jog_click(btn));
    }
}

fn switch(on: bool) {
    release();
    ON.with(|o| *o.borrow_mut() = on);
    let cb = byid("jog-keys");
    if cb.is_truthy() {
        sv(&cb, "checked", on);
    }
    toggle(&byid("jog-pad"), "jog-keys-on", on.into());
}

pub(super) fn init() {
    let cb = byid("jog-keys");
    if !cb.is_truthy() {
        return;
    }
    switch(false);
    let c2 = cb.clone();
    listen(&cb, "change", move |_| {
        let on = get(&c2, "checked").is_truthy();
        switch(on);
        mcall(&c2, "blur", &[]);
        if on {
            log(&t("hj.keysOn"));
        }
    });
    let w = win();
    let down = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| key_down(&e));
    mcall(&w, "addEventListener", &["keydown".into(), down.as_ref().clone(), true.into()]);
    down.forget();
    let up = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        let key = jstr(&get(&e, "key"));
        if HELD.with(|h| h.borrow().as_deref() == Some(key.as_str())) {
            release();
        }
    });
    mcall(&w, "addEventListener", &["keyup".into(), up.as_ref().clone(), true.into()]);
    up.forget();
    listen(&w, "blur", |_| release());
    listen(&w, crate::rpsub::EVENT, |_| release());
    listen(&get(&w, "document"), "focusin", |e| {
        if editable(&get(&e, "target")) {
            release();
        }
    });
    let ev = jstr(&get(&host().0, "MACHINE_EVENT"));
    listen(&w, &ev, |e| {
        if get(&get(&e, "detail"), "type") == "disconnected" {
            switch(false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::button;
    #[test]
    fn keys() {
        assert_eq!(button("ArrowLeft"), Some("#jog-x-minus"));
        assert_eq!(button("PageDown"), Some(".btn-z[data-cmd=\"Z-1\"]"));
        for k in ["a", "Enter", " ", "Escape", "Home", "End"] {
            assert_eq!(button(k), None);
        }
    }
}
