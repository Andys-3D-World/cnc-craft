//! AXES A, B, C (part of connw.rs): when the controller reports more than three axes, they appear below the jog arrows –
//! position, one step back, one step forward, set to 0. One click is one step (same step width and speed as the arrows);
//! how far an axis may turn is up to the controller. Nothing is shown with three axes.
use super::*;

// last reported axis names ("" = none)
thread_local! { static NAMES: RefCell<String> = const { RefCell::new(String::new()) }; }

/// Called with every status report
pub(super) fn show(ext: &JsValue) {
    let names = if ext.is_truthy() { jstr(&get(ext, "names")) } else { String::new() };
    let names: String = names.chars().filter(|c| c.is_ascii_uppercase()).take(3).collect();
    let bx = byid("jog-ext");
    if !bx.is_truthy() {
        return;
    }
    if NAMES.with(|n| *n.borrow() != names) {
        NAMES.with(|n| *n.borrow_mut() = names.clone());
        mcall(&bx, "replaceChildren", &[]);
        for c in names.chars() {
            mcall(&bx, "appendChild", &[row(c)]);
        }
        display(&bx, if names.is_empty() { "none" } else { "" });
    }
    for (i, c) in names.chars().enumerate() {
        let el = byid(&format!("jog-ext-{c}"));
        let v = |k: &str| fixed(jnum(&at(&get(ext, k), i as u32)), 3);
        if el.is_truthy() {
            sv(&el, "textContent", format!("{c} {}", v("wpos")));
            sv(&el, "title", tv("m.extPos", &[("axis", c.to_string().into()), ("v", v("mpos").into())]));
        }
    }
}

fn make(tag: &str, class: &str, text: &str) -> JsValue {
    let e = mcall(&get(&win(), "document"), "createElement", &[tag.into()]);
    sv(&e, "className", class);
    sv(&e, "textContent", text);
    e
}

fn row(c: char) -> JsValue {
    let r = make("div", "jog-ext-row", "");
    let pos = make("span", "jog-ext-pos", &c.to_string());
    sv(&pos, "id", format!("jog-ext-{c}"));
    mcall(&r, "appendChild", &[pos]);
    for (text, sign) in [(format!("{c}−"), -1.0), (format!("{c}+"), 1.0)] {
        let b = make("button", "btn-secondary btn-compact", &text);
        sv(&b, "title", t("m.extJogTip"));
        listen(&b, "click", move |_| run_now(jog(c, sign)));
        mcall(&r, "appendChild", &[b]);
    }
    let z = make("button", "btn-secondary btn-compact", &format!("{c}=0"));
    sv(&z, "title", t("m.extZeroTip"));
    let mut zero = no_probe(move || async move { send(&jstr(&hc("zeroCommand", &[c.to_string().into()]))).await });
    listen(&z, "click", move |e| zero(e));
    mcall(&r, "appendChild", &[z]);
    r
}

/// Same checks as a click on an arrow (jog_click)
async fn jog(c: char, sign: f64) {
    if !connected() {
        return;
    }
    if !hb("canCommand") {
        log(&t("m.why.job running"));
        return;
    }
    if hb("probeRunning") {
        log(&t("pr.running"));
        return;
    }
    let state = jstr(&get(&status(), "state"));
    if state == "Alarm" {
        log(&t("m.unlockFirst"));
        return;
    }
    if state != "Idle" && state != "Jog" {
        log(&tv("m.jogNotIdle", &[("s", state.into())]));
        return;
    }
    let d = jnum(&distance()) * sign;
    if !d.is_finite() || d == 0.0 {
        return;
    }
    if let Err(e) = send(&format!("$J=G21 G91 {c}{} F{}", fixed(d, 3), jstr(&feed()))).await {
        log(&format!("{} {}", t("log.error"), jstr(&e)));
    }
}
