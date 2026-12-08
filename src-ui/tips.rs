//! HINWEIS-TEXTE (Tooltips) FÜR ALLE ELEMENTE MIT data-tip="…" – vorher src/tooltips.ts.
//!
//! - erscheinen nach kurzer Verzögerung direkt am Element
//!   (linke Werkzeugleiste: rechts daneben, sonst darunter bzw. darüber)
//! - bleiben immer im sichtbaren Fenster
//! - funktionieren auch für Elemente, die später erst eingefügt werden (Dialoge usw.)
//! - Tastenkürzel in Klammern, z. B. „(Strg+Z)“, werden hervorgehoben
//!
//! Der Text kommt aus den Sprachdateien und wird vor dem Einsetzen maskiert (& < >). Nur Anzeige.
use js_sys::Math;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const CSS: &str = r#"
    #app-tooltip {
      position: fixed; z-index: 10000; pointer-events: none;
      max-width: 280px; padding: 6px 9px; border-radius: 6px;
      background: #0d0d11; color: #e6e6ee; border: 1px solid #3a3a46;
      box-shadow: 0 6px 20px rgba(0,0,0,0.5);
      font: 500 12px/1.35 var(--font-ui, sans-serif);
      opacity: 0; transform: translateY(2px); transition: opacity 0.12s, transform 0.12s;
      white-space: normal;
    }
    #app-tooltip.visible { opacity: 1; transform: none; }
    #app-tooltip kbd {
      display: inline-block; margin-left: 4px; padding: 0 5px; border-radius: 4px;
      background: #26262f; border: 1px solid #3a3a46; color: #b9a8ff;
      font: 600 11px/16px var(--font-mono, monospace);
    }
  "#;

/// & < > maskieren (wie früher; Anführungszeichen kommen nur in Text, nicht in Attribute)
fn escape(s: &[u16]) -> String {
    let mut out = String::new();
    for ch in char::decode_utf16(s.iter().copied()).map(|r| r.unwrap_or('\u{FFFD}')) {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// \s von JavaScript (je UTF-16-Einheit)
fn is_s(u: u16) -> bool {
    matches!(u, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}
/// Zeilenende: `.` von JavaScript passt hier nicht
fn is_lt(u: u16) -> bool {
    matches!(u, 0x0A | 0x0D | 0x2028 | 0x2029)
}

/// Tastenkürzel am Ende eines Hinweises finden – genau wie
/// `/^(.*?)\s*\(((?:Strg|Shift|Alt|Entf|Leertaste|[A-Z])(?:[^()]*))\)(.*)$/`:
/// (Text davor, Kürzel, Rest) als Grenzen in s
fn shortcut(s: &[u16]) -> Option<(usize, usize, usize, usize)> {
    let n = s.len();
    // (.*?) so kurz wie möglich, aber ohne Zeilenende
    let mut a = 0;
    loop {
        let mut w = a;
        while w < n && is_s(s[w]) {
            w += 1;
        }
        // nach \s* muss „(“ kommen; alle Namen der Auswahl beginnen mit einem Großbuchstaben, [^()]* läuft bis zur
        // nächsten Klammer – welcher Name passt, ändert das Ende nicht
        if w + 1 < n && s[w] == b'(' as u16 && (b'A' as u16..=b'Z' as u16).contains(&s[w + 1]) {
            let mut e = w + 2;
            while e < n && s[e] != b'(' as u16 && s[e] != b')' as u16 {
                e += 1;
            }
            // \) und dann (.*)$: der Rest ohne Zeilenende bis zum Schluss
            if e < n && s[e] == b')' as u16 && !s[e + 1..].iter().any(|&u| is_lt(u)) {
                return Some((a, w + 1, e, e + 1));
            }
        }
        if a >= n || is_lt(s[a]) {
            return None;
        }
        a += 1;
    }
}

/// „Rückgängig (Strg+Z)“ → Text + hervorgehobenes Tastenkürzel (HTML, maskiert)
#[wasm_bindgen]
pub fn tooltip_format(text: &str) -> String {
    let s: Vec<u16> = text.encode_utf16().collect();
    if let Some((a, k0, k1, r)) = shortcut(&s) {
        if k1 - k0 <= 22 {
            return format!("{}<kbd>{}</kbd>{}", escape(&s[..a]), escape(&s[k0..k1]), escape(&s[r..]));
        }
    }
    escape(&s)
}

struct State {
    tip: HtmlElement,
    current: Option<Element>,
    timer: i32,
}
thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
    /// ein fester Zeitgeber-Abruf: zeigt den Hinweis des Elements unter der Maus. Jeder Wechsel des Elements bricht den
    /// alten Zeitgeber ab (hide), darum ist `current` beim Auslösen immer das Element, für das er gestellt wurde
    static FIRE: JsValue = Closure::<dyn Fn()>::new(|| {
        ST.with(|s| {
            if let Some(s) = s.borrow().as_ref() {
                if let Some(el) = &s.current {
                    show(&s.tip, el);
                }
            }
        })
    })
    .into_js_value();
}

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn px(v: f64) -> String {
    format!("{}px", Math::round(v) as i64)
}

/// Platz neben/unter/über dem Element, immer im Fenster
fn place(tip: &HtmlElement, el: &Element) {
    let r = el.get_bounding_client_rect();
    let t = tip.get_bounding_client_rect();
    let gap = 8.0;
    let num = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (vw, vh) = (num(win().inner_width()), num(win().inner_height()));
    let (mut x, mut y);
    let closest = |sel: &str| el.closest(sel).ok().flatten();
    if closest(".tool-strip").is_some() || closest(".fly-menu").is_some() {
        // rechts neben dem Knopf
        // (in der Generatoren-Tafel neben der ganzen Tafel, sonst läge er über der nächsten Spalte)
        x = closest(".fly-board").map_or(r.right(), |b| b.get_bounding_client_rect().right()) + gap;
        y = r.top() + r.height() / 2.0 - t.height() / 2.0;
    } else {
        // unter dem Element, sonst darüber
        x = r.left() + r.width() / 2.0 - t.width() / 2.0;
        y = r.bottom() + gap;
        if y + t.height() > vh - 4.0 {
            y = r.top() - gap - t.height();
        }
    }
    x = Math::max(4.0, Math::min(x, vw - t.width() - 4.0));
    y = Math::max(4.0, Math::min(y, vh - t.height() - 4.0));
    let st = tip.style();
    let _ = st.set_property("left", &px(x));
    let _ = st.set_property("top", &px(y));
}

fn show(tip: &HtmlElement, el: &Element) {
    let Some(text) = el.get_attribute("data-tip").filter(|t| !t.is_empty()) else { return };
    // Gruppen-Knopf mit aufgeklappter Liste: kein Hinweis (er würde über der Liste liegen, die Namen stehen ja schon da)
    if el.has_attribute("data-fly-btn") && el.closest(".fly.open").ok().flatten().is_some() {
        return;
    }
    tip.set_inner_html(&tooltip_format(&text));
    let st = tip.style();
    let _ = st.set_property("left", "-9999px");
    let _ = st.set_property("top", "0px");
    let _ = tip.class_list().add_1("visible");
    place(tip, el);
}

fn hide() {
    ST.with(|s| {
        if let Some(s) = s.borrow_mut().as_mut() {
            win().clear_timeout_with_handle(s.timer);
            s.current = None;
            let _ = s.tip.class_list().remove_1("visible");
        }
    });
}

fn listen(target: &web_sys::EventTarget, ev: &str, f: impl Fn(web_sys::Event) + 'static, opts: Option<(bool, bool)>) {
    let c = Closure::<dyn Fn(web_sys::Event)>::new(f);
    let _ = match opts {
        None => target.add_event_listener_with_callback(ev, c.as_ref().unchecked_ref()),
        Some((capture, passive)) => {
            let o = web_sys::AddEventListenerOptions::new();
            o.set_capture(capture);
            if passive {
                o.set_passive(true);
            }
            target.add_event_listener_with_callback_and_add_event_listener_options(ev, c.as_ref().unchecked_ref(), &o)
        }
    };
    c.forget();
}

/// Hinweise einschalten (einmal beim Start)
#[wasm_bindgen]
pub fn tooltips_init() {
    let doc = win().document().unwrap();
    if doc.get_element_by_id("app-tooltip").is_some() {
        return;
    }
    let style = doc.create_element("style").unwrap();
    style.set_text_content(Some(CSS));
    if let Some(h) = doc.head() {
        let _ = h.append_child(&style);
    }
    let tip: HtmlElement = doc.create_element("div").unwrap().unchecked_into();
    tip.set_id("app-tooltip");
    if let Some(b) = doc.body() {
        let _ = b.append_child(&tip);
    }
    ST.with(|s| *s.borrow_mut() = Some(State { tip, current: None, timer: 0 }));

    listen(
        &doc,
        "mouseover",
        |e| {
            // Ziel ohne closest (kein Element): wie früher immer verbergen; Element ohne Hinweis: nur, wenn einer offen ist
            let el: Option<Option<Element>> = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .map(|t| t.closest("[data-tip]").ok().flatten());
            let same = ST.with(|s| s.borrow().as_ref().is_some_and(|s| matches!(&el, Some(x) if x.as_ref() == s.current.as_ref())));
            if same {
                return;
            }
            hide();
            let Some(Some(el)) = el else { return };
            let timer = FIRE.with(|f| win().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 350).unwrap_or(0));
            ST.with(|s| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.current = Some(el);
                    s.timer = timer;
                }
            });
        },
        None,
    );
    listen(&doc, "mousedown", |_| hide(), Some((true, false)));
    listen(&doc, "wheel", |_| hide(), Some((true, true)));
    listen(&win(), "blur", |_| hide(), None);
}
