//! BEFEHLSZEILE (wie in AutoCAD) ALS RUST-TEIL – vorher src/editor/cmdLine.ts. Enter auf der leeren Zeichenfläche oder der
//! Knopf in der Werkzeugleiste öffnet sie. Befehl tippen (L, REC, C, M …), dann Punkte tippen oder klicken.
//!
//!   Zeichnen (L, REC, EL, POL, STAR, SLOT, RING, A, ARCC, T, DI)   schaltet das Werkzeug ein, getippte Punkte wirken wie Klicks
//!   Kreis (C)          Mittelpunkt, dann Radius, D… = Durchmesser, oder ein Punkt auf dem Kreis
//!   Verschieben (M), Kopieren (CO)   Basispunkt, Zielpunkt – für die Auswahl
//!   Drehen (RO)        Drehpunkt, Winkel – für die Auswahl
//!   Strecken (S), Skalieren (SC, auch mit Bezug R)
//!   E, U, REDO, O, F, TR, MI, Z, V   löschen, rückgängig, wiederholen, Versatz, Verrunden, Stutzen, Spiegeln, Alles zeigen, Auswahl
//!   ?                  alle Befehle
//!
//! Enter auf leerer Zeile: Linie fertig bzw. Befehl beenden, ohne Befehl den letzten wiederholen. Esc: abbrechen, dann schließen.
//! Hier: die Zeile selbst, was gerade gefragt wird, das Lesen der Eingabe (inputs.rs direkt) und die Meldungen. Beim Aufrufer
//! (host) bleiben die Zeichenwerkzeuge (Werkzeug, Punkte, Maus-Fang über pick) und das Verändern der Formen.
use crate::fixw::{get, js_str, obj, Host};
use crate::inputs;
use js_sys::{Function, JsString, Math, Promise, RegExp};
use serde_json::{json, Value};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, KeyboardEvent, MouseEvent};

/// Welt-Pixel je Millimeter (MM_TO_PIXEL in shapeTransform.ts)
const MM: f64 = 2.0;

type Pt = (f64, f64);

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Factor,
    Ref1,
    Ref2,
    New,
}

#[derive(Clone)]
enum Mode {
    None,
    /// began: es wurde schon etwas angefangen (danach fertig = Befehl aus)
    Draw {
        tool: String,
        began: bool,
    },
    Circle {
        c: Option<Pt>,
    },
    /// Werkzeug „Ecke“: getippte Zahl = neuer Radius
    Corner,
    Move {
        copy: bool,
        base: Option<Pt>,
    },
    Rotate {
        base: Option<Pt>,
    },
    /// Strecken: Rechteck (zwei Ecken), Basispunkt, Zielpunkt
    Stretch {
        c1: Option<Pt>,
        c2: Option<Pt>,
        base: Option<Pt>,
    },
    /// ref_len 0 = noch keine Bezugslänge
    Scale {
        base: Option<Pt>,
        step: Step,
        ref_a: Option<Pt>,
        ref_len: f64,
    },
}

struct Bar {
    bar: HtmlElement,
    input: HtmlInputElement,
    prompt: HtmlElement,
    msg: HtmlElement,
}

struct State {
    h: Host,
    mode: Mode,
    last_cmd: Option<String>,
    /// zuletzt gesetzter Punkt (Welt-Pixel) – Bezug für „@“
    last_pt: Option<Pt>,
    bar: Option<Bar>,
}

thread_local! {
    static S: RefCell<State> = RefCell::new(State {
        h: Host(JsValue::UNDEFINED),
        mode: Mode::None,
        last_cmd: None,
        last_pt: None,
        bar: None,
    });
}

fn h() -> Host {
    S.with(|s| s.borrow().h.clone())
}
fn mode() -> Mode {
    S.with(|s| s.borrow().mode.clone())
}
fn set_mode(m: Mode) {
    S.with(|s| s.borrow_mut().mode = m);
}
fn last_pt() -> Option<Pt> {
    S.with(|s| s.borrow().last_pt)
}
fn set_last_pt(p: Pt) {
    S.with(|s| s.borrow_mut().last_pt = Some(p));
}
fn set_last_cmd(c: Option<String>) {
    S.with(|s| s.borrow_mut().last_cmd = c);
}
/// (Leiste, Eingabe, Frage, Meldung) der offenen Zeile
fn els() -> Option<(HtmlElement, HtmlInputElement, HtmlElement, HtmlElement)> {
    S.with(|s| {
        s.borrow()
            .bar
            .as_ref()
            .map(|b| (b.bar.clone(), b.input.clone(), b.prompt.clone(), b.msg.clone()))
    })
}

fn doc() -> Option<web_sys::Document> {
    web_sys::window()?.document()
}
fn t(k: &str) -> String {
    h().t(k)
}
fn tv(k: &str, vars: &[(&str, JsValue)]) -> String {
    h().tv(k, vars)
}
fn pt_js(p: Pt) -> JsValue {
    obj(&[("x", p.0.into()), ("y", p.1.into())])
}
fn pt_of(v: &JsValue) -> Option<Pt> {
    v.is_truthy()
        .then(|| (get(v, "x").as_f64().unwrap_or(f64::NAN), get(v, "y").as_f64().unwrap_or(f64::NAN)))
}

// ---------------------------------------------------------------------
// Zeichenwerkzeuge (beim Aufrufer)
// ---------------------------------------------------------------------

fn tool() -> String {
    h().call("tool", &[]).as_string().unwrap_or_default()
}
/// Startpunkt der laufenden Zeichnung (drawingBase), None = keiner
fn drawing_base() -> Option<Pt> {
    pt_of(&h().call("base", &[]))
}
fn live_n() -> f64 {
    h().call("liveN", &[]).as_f64().unwrap_or(0.0)
}
fn inch() -> bool {
    h().call("inch", &[]).is_truthy()
}
fn fmt_len_u(v: JsValue) -> String {
    h().call("fmtLenU", &[v]).as_string().unwrap_or_default()
}
fn redraw() {
    h().call("redraw", &[]);
}
fn set_tool(name: &str) {
    h().call("setTool", &[name.into()]);
}
fn cancel_current() {
    h().call("cancel", &[]);
}
fn sel_n() -> f64 {
    h().call("selN", &[]).as_f64().unwrap_or(0.0)
}
fn opt(k: &str) -> JsValue {
    h().call("opt", &[k.into()])
}
fn set_opt(k: &str, v: JsValue) {
    h().call("setOpt", &[k.into(), v]);
}

fn drawing() -> bool {
    drawing_base().is_some() || (tool() == "line" && live_n() > 0.0)
}

// ---------------------------------------------------------------------
// Eingabe lesen (inputs.rs)
// ---------------------------------------------------------------------

/// Alles, was aus einer Zeile gelesen wird – wie der Auftrag „cmdLine“ (last in mm)
fn read_line(text: &str, last: Option<Pt>, mouse_dir: Option<f64>, inch: bool) -> Value {
    let job =
        json!({ "op": "cmdLine", "text": text, "last": last.map(|p| json!({ "x": p.0, "y": p.1 })), "mouseDir": mouse_dir, "inch": inch });
    match serde_json::from_value::<inputs::Job>(job) {
        Ok(j) => inputs::run(&j),
        Err(_) => Value::Null,
    }
}
fn typed_len(v: &str, inch: bool) -> f64 {
    inputs::typed_len(v, inch)
}

/// Punkt lesen: Bezug base (Welt-Pixel), Richtung für reine Längen zur Maus
fn read_point(v: &str, base: Option<Pt>) -> Option<Pt> {
    let b = base.map(|p| (p.0 / MM, p.1 / MM));
    let w = pt_of(&h().call("world", &[])).unwrap_or((0.0, 0.0));
    let dir = match base {
        Some(bp) if w.0 != bp.0 || w.1 != bp.1 => Some(Math::atan2(w.1 - bp.1, w.0 - bp.0)),
        Some(_) => Some(0.0),
        None => None,
    };
    let s = read_line(v, b, dir, inch());
    let p = s.get("point")?;
    let (x, y) = (p.get("x")?.as_f64()?, p.get("y")?.as_f64()?);
    Some((x * MM, y * MM))
}

// ---------------------------------------------------------------------
// Zeile, Frage, Meldung
// ---------------------------------------------------------------------

/// Unten über der Zeichenfläche, über der Statuszeile
fn place() {
    let Some((bar, ..)) = els() else { return };
    let Some(c) = doc().and_then(|d| d.get_element_by_id("cnc-canvas")) else {
        return;
    };
    let r = c.get_bounding_client_rect();
    let st = bar.style();
    let _ = st.set_property("left", &format!("{}px", js_str(r.left() + 8.0)));
    let _ = st.set_property(
        "width",
        &format!("{}px", js_str(Math::max(260.0, Math::min(620.0, r.width() - 16.0)))),
    );
    let _ = st.set_property("top", &format!("{}px", js_str(r.bottom() - 26.0 - bar.offset_height() as f64)));
}

fn say(text: &str) {
    let Some((.., msg)) = els() else { return };
    msg.set_text_content(Some(text));
    place();
}

/// Mit der Maus angefangen, während die Zeile offen ist: dann gilt sie als Zeichenbefehl
fn adopt() {
    if matches!(mode(), Mode::None) && drawing() {
        set_mode(Mode::Draw { tool: tool(), began: true });
    }
}

fn prompt() -> String {
    adopt();
    let pick = |c: bool, a: &str, b: &str| t(if c { a } else { b });
    match mode() {
        Mode::Circle { c } => pick(c.is_some(), "cl.radius", "cl.center"),
        Mode::Corner => tv(
            if opt("cornerChamfer").is_truthy() {
                "cl.chamferLen"
            } else {
                "cl.cornerR"
            },
            &[("r", fmt_len_u(opt("cornerSize")).into())],
        ),
        Mode::Move { base, .. } => pick(base.is_some(), "cl.target", "cl.base"),
        Mode::Rotate { base } => pick(base.is_some(), "cl.angle", "cl.pivot"),
        Mode::Stretch { c1, c2, base } => t(if c1.is_none() {
            "cl.stretch1"
        } else if c2.is_none() {
            "cl.stretch2"
        } else if base.is_some() {
            "cl.target"
        } else {
            "cl.base"
        }),
        Mode::Scale { base, step, .. } => {
            if base.is_none() {
                return t("cl.base");
            }
            t(match step {
                Step::Factor => "cl.scaleFactor",
                Step::Ref1 => "cl.refLen",
                Step::Ref2 => "cl.refLen2",
                Step::New => "cl.newLen",
            })
        }
        Mode::Draw { .. } => {
            let (tool, n, started) = (tool(), live_n(), drawing_base().is_some());
            match tool.as_str() {
                "line" => pick(n != 0.0 && !n.is_nan(), "cl.nextLine", "cl.start"),
                "rect" | "ellipse" | "slot" => pick(started, "cl.corner2", "cl.corner1"),
                "polygon" | "star" | "ring" => pick(started, "cl.edge", "cl.center"),
                "arc" => t(if n == 0.0 {
                    "cl.start"
                } else if n == 1.0 {
                    "cl.arcEnd"
                } else {
                    "cl.arcMid"
                }),
                "arcCenter" => t(if n == 0.0 {
                    "cl.center"
                } else if n == 1.0 {
                    "cl.start"
                } else {
                    "cl.arcEnd"
                }),
                "measure" => pick(started, "cl.point2", "cl.point1"),
                "text" => t("cl.textPos"),
                _ => t("cl.cmd"),
            }
        }
        Mode::None => t("cl.cmd"),
    }
}

fn refresh() {
    let Some((_, _, prompt_el, _)) = els() else { return };
    // Zeichnung fertig (auch per Maus) oder anderes Werkzeug gewählt: wieder Befehl
    if matches!(mode(), Mode::Corner) && tool() != "corner" {
        set_mode(Mode::None);
    }
    if let Mode::Draw { tool: mt, began } = mode() {
        if tool() != mt {
            set_mode(Mode::None);
        } else if drawing() {
            set_mode(Mode::Draw { tool: mt, began: true });
        } else if began {
            set_mode(Mode::None);
        }
    }
    prompt_el.set_text_content(Some(&prompt()));
    place();
}

fn end_command() {
    if !matches!(mode(), Mode::None | Mode::Draw { .. }) {
        h().call(
            "pick",
            &[obj(&[
                ("hook", JsValue::NULL),
                ("from", JsValue::NULL),
                ("move", JsValue::NULL),
                ("lines", JsValue::NULL),
            ])],
        );
    }
    set_mode(Mode::None);
}

// ---------------------------------------------------------------------
// Öffnen, schließen
// ---------------------------------------------------------------------

fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(el: &web_sys::EventTarget, ev: &str, f: impl Fn(E) + 'static) {
    let cb = Closure::<dyn Fn(E)>::new(f).into_js_value();
    let _ = el.add_event_listener_with_callback(ev, cb.unchecked_ref());
}

fn open() {
    if let Some((_, input, ..)) = els() {
        let _ = input.focus();
        return;
    }
    let Some(d) = doc() else { return };
    let mk = |tag: &str| d.create_element(tag).ok().and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let (Some(bar), Some(msg), Some(row), Some(prompt_el), Some(input), Some(close)) =
        (mk("div"), mk("div"), mk("label"), mk("span"), mk("input"), mk("button"))
    else {
        return;
    };
    let Ok(input) = input.dyn_into::<HtmlInputElement>() else { return };
    bar.set_class_name("cmd-line");
    bar.set_title(&t("cl.tip"));
    msg.set_class_name("cmd-line-msg");
    row.set_class_name("cmd-line-row");
    prompt_el.set_class_name("cmd-line-prompt");
    input.set_type("text");
    input.set_autocomplete("off");
    input.set_spellcheck(false);
    input.set_placeholder(&t("cl.placeholder"));
    let _ = close.set_attribute("type", "button");
    close.set_class_name("cmd-line-x");
    close.set_text_content(Some("×"));
    close.set_title(&t("cl.close"));
    listen::<MouseEvent>(&close, "click", |_| close_line());
    let _ = row.append_with_node_3(&prompt_el, &input, &close);
    let _ = bar.append_with_node_2(&msg, &row);
    if let Some(body) = d.body() {
        let _ = body.append_child(&bar);
    }
    listen::<KeyboardEvent>(&input, "keydown", on_key);
    S.with(|s| {
        s.borrow_mut().bar = Some(Bar {
            bar,
            input: input.clone(),
            prompt: prompt_el,
            msg,
        })
    });
    refresh();
    place();
    let _ = input.focus();
}

fn close_line() {
    end_command();
    if let Some(b) = S.with(|s| s.borrow_mut().bar.take()) {
        b.bar.remove();
    }
    redraw();
}

// ---------------------------------------------------------------------
// Eingabe
// ---------------------------------------------------------------------

fn on_key(e: KeyboardEvent) {
    e.stop_propagation(); // keine Tastenkürzel der Zeichenfläche
    let Some((_, input, ..)) = els() else { return };
    if e.key() == "Escape" {
        e.prevent_default();
        if !input.value().is_empty() {
            input.set_value("");
            return;
        }
        if !matches!(mode(), Mode::None) || drawing() {
            cancel_current();
            end_command();
            say(&t("cl.cancelled"));
            refresh();
            redraw();
        } else {
            close_line();
        }
        return;
    }
    if e.key() != "Enter" {
        return;
    }
    e.prevent_default();
    let v = String::from(JsString::from(input.value()).trim());
    input.set_value("");
    run(&v);
    refresh();
    redraw();
}

fn run(v: &str) {
    adopt();

    if v.is_empty() {
        match mode() {
            Mode::Draw { .. } => {
                if tool() == "line" && live_n() >= 2.0 {
                    h().call("finishLine", &[false.into()]);
                } else {
                    cancel_current();
                }
                end_command();
            }
            Mode::None => {
                if let Some(c) = S.with(|s| s.borrow().last_cmd.clone()) {
                    start_command(&c);
                }
            }
            _ => end_command(), // Enter = Befehl normal beenden (z. B. Kopieren)
        }
        return;
    }

    match mode() {
        Mode::None => {
            let sum = read_line(v, None, None, inch());
            let Some(cmd) = sum.get("command").and_then(Value::as_str).map(str::to_string) else {
                if let Some(ck) = sum.get("con").and_then(Value::as_str) {
                    // Bedingung: Werkzeug mit dieser Art einschalten
                    set_opt("conKind", ck.into());
                    if let Some(sel) = doc().and_then(|d| d.get_element_by_id("opt-con-kind")) {
                        let _ = js_sys::Reflect::set(&sel, &"value".into(), &ck.into());
                    }
                    set_tool("constrain");
                    say(&t(&format!("con.k.{ck}")));
                    return;
                }
                say(&tv("cl.unknown", &[("w", v.into())]));
                return;
            };
            start_command(&cmd);
        }
        Mode::Draw { .. } => draw_input(v),
        Mode::Corner => {
            // Werkzeug „Ecke“ wartet nur auf Klicks: ein Befehlswort startet gleich den nächsten Befehl
            if let Some(cmd) = inputs::parse_command(v) {
                if !typed_len(v, inch()).is_finite() {
                    start_command(cmd);
                    return;
                }
            }
            if !mode_value(v) {
                say(&tv("cl.badNumber", &[("w", v.into())]));
            }
        }
        _ => {
            if !mode_value(v) {
                say(&tv("cl.badPoint", &[("w", v.into())]));
            }
        }
    }
}

fn draw_input(v: &str) {
    let tool = tool();
    let low = String::from(JsString::from(v).to_lower_case());
    if tool == "line" && (low == "c" || low == "close") {
        h().call("finishLine", &[true.into()]);
        end_command();
        return;
    }
    if tool == "line" && (low == "u" || low == "undo") {
        h().call("linePop", &[]);
        return;
    }
    let Some(p) = read_point(v, drawing_base().or_else(last_pt)) else {
        say(&tv("cl.badPoint", &[("w", v.into())]));
        return;
    };
    set_last_pt(p);
    h().call("place", &[p.0.into(), p.1.into()]);
}

/// Zeichenbefehle: Werkzeug
fn draw_tool(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "line" => "line",
        "rect" => "rect",
        "ellipse" => "ellipse",
        "polygon" => "polygon",
        "star" => "star",
        "slot" => "slot",
        "ring" => "ring",
        "arc" => "arc",
        "arcCenter" => "arcCenter",
        "text" => "text",
        "measure" => "measure",
        _ => return None,
    })
}
/// Befehle, die einfach einen vorhandenen Knopf-Befehl auslösen
fn simple(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "erase" => "delete",
        "undo" => "undo",
        "redo" => "redo",
        "offset" => "offset",
        "mirror" => "mirrorH",
        "zoom" => "zoomFit",
        "extrude" => "extrude",
        "body" => "body3d",
        "join" => "joinLines",
        "explode" => "explode",
        "ortho" => "ortho",
        _ => return None,
    })
}

fn start_command(cmd: &str) {
    set_last_cmd(Some(cmd.to_string()));
    end_command();
    if let Some(tool) = draw_tool(cmd) {
        set_tool(tool);
        set_mode(Mode::Draw {
            tool: tool.to_string(),
            began: false,
        });
        say(&tv("cl.started", &[("c", inputs::first_alias(cmd).unwrap_or_default().into())]));
        return;
    }
    if let Some(s) = simple(cmd) {
        set_last_cmd(None);
        h().call("command", &[s.into()]);
        say("");
        return;
    }
    let need_sel = || {
        if sel_n() == 0.0 {
            say(&t("cl.selectFirst"));
            set_last_cmd(None);
            return false;
        }
        true
    };
    match cmd {
        "trim" => {
            set_tool("trim");
            say("");
            return;
        }
        "extend" => {
            set_tool("extend");
            say(&t("hint.extend"));
            return;
        }
        "corner" | "chamfer" => {
            let ch = cmd == "chamfer";
            set_opt("cornerChamfer", ch.into());
            if let Some(b) = doc()
                .and_then(|d| d.get_element_by_id("opt-corner-chamfer"))
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                b.set_checked(opt("cornerChamfer").is_truthy());
            }
            set_tool("corner");
            set_mode(Mode::Corner);
            say(&t("hint.corner"));
            return;
        }
        "select" => {
            set_tool("select");
            say("");
            return;
        }
        "help" => {
            set_last_cmd(None);
            say(&t("cl.help"));
            return;
        }
        "circle" => {
            cancel_current();
            set_mode(Mode::Circle { c: None });
        }
        "move" | "copy" | "rotate" => {
            if !need_sel() {
                return;
            }
            cancel_current();
            set_mode(if cmd == "rotate" {
                Mode::Rotate { base: None }
            } else {
                Mode::Move {
                    copy: cmd == "copy",
                    base: None,
                }
            });
        }
        "scale" => {
            if !need_sel() {
                return;
            }
            cancel_current();
            set_mode(Mode::Scale {
                base: None,
                step: Step::Factor,
                ref_a: None,
                ref_len: 0.0,
            });
        }
        "stretch" => {
            cancel_current();
            set_mode(Mode::Stretch {
                c1: None,
                c2: None,
                base: None,
            });
        }
        _ => {}
    }
    let hook = Closure::<dyn Fn(f64, f64)>::new(|x: f64, y: f64| {
        mode_point((x, y));
        refresh();
        redraw();
    })
    .into_js_value();
    h().call("pick", &[obj(&[("from", JsValue::NULL)])]);
    h().call("pick", &[obj(&[("hook", hook)])]);
    say("");
}

/// refFactor (joinExplode.ts): neue Länge / Bezugslänge, None = nicht brauchbar
fn ref_factor(ref_len: f64, new_len: f64) -> Option<f64> {
    (ref_len > 1e-12 && new_len > 0.0 && ref_len.is_finite() && new_len.is_finite()).then(|| new_len / ref_len)
}
/// JS-Wahrheitswert einer Zahl
fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn test_re(re: &str, flags: &str, v: &str) -> Option<Vec<String>> {
    let m = RegExp::new(re, flags).exec(v)?;
    Some(m.iter().map(|x| x.as_string().unwrap_or_default()).collect())
}

/// Getippter Wert in Ecke/Kreis/Verschieben/Kopieren/Drehen/Skalieren; false = nicht lesbar
fn mode_value(v: &str) -> bool {
    let inch = inch();
    if let Mode::Scale {
        base: Some(base),
        step,
        ref_a,
        ref_len,
    } = mode()
    {
        if step == Step::Factor {
            if test_re("^r(ef(erence)?)?$", "i", v).is_some() {
                set_mode(Mode::Scale {
                    base: Some(base),
                    step: Step::Ref1,
                    ref_a,
                    ref_len,
                });
                return true;
            }
            let f = inputs::calc(v);
            if !(f > 0.0) {
                return false;
            }
            do_scale(base, f);
            return true;
        }
        let len = typed_len(v, inch);
        if step == Step::Ref1 && len > 0.0 {
            set_mode(Mode::Scale {
                base: Some(base),
                step: Step::New,
                ref_a,
                ref_len: len * MM,
            });
            return true;
        }
        if step == Step::New && len > 0.0 && truthy(ref_len) {
            if let Some(f) = ref_factor(ref_len, len * MM).filter(|f| truthy(*f)) {
                do_scale(base, f);
                return true;
            }
        }
        if step == Step::Ref1 || step == Step::New {
            return false;
        }
    }
    if matches!(mode(), Mode::Corner) {
        let r = typed_len(v, inch);
        if !(r > 0.0) {
            return false;
        }
        set_opt("cornerSize", r.into());
        if let Some(f) = doc()
            .and_then(|d| d.get_element_by_id("opt-corner-size"))
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            f.set_value(&js_str(r));
        }
        say("");
        return true;
    }
    if let Mode::Circle { c: Some(c) } = mode() {
        let r = match test_re(r"^[dø⌀]\s*(.+)$", "i", v) {
            Some(m) => typed_len(m.get(1).map(String::as_str).unwrap_or(""), inch) / 2.0,
            None => typed_len(v, inch),
        };
        if r.is_finite() && !v.contains([',', ';', '<', '@']) {
            if r <= 0.0 {
                return false;
            }
            make_circle(c, r * MM);
            return true;
        }
    }
    if let Mode::Rotate { base: Some(base) } = mode() {
        let a = inputs::typed_angle(v);
        if a.is_finite() {
            do_rotate(base, a);
            return true;
        }
    }
    let base = match mode() {
        Mode::Circle { c } => c,
        Mode::Move { base, .. } | Mode::Rotate { base } | Mode::Stretch { base, .. } | Mode::Scale { base, .. } => base,
        _ => None,
    };
    let Some(p) = read_point(v, base.or_else(last_pt)) else {
        return false;
    };
    mode_point(p);
    true
}

/// Punkt (getippt oder geklickt) in Kreis/Verschieben/Kopieren/Drehen/Strecken/Skalieren
fn mode_point(p: Pt) {
    set_last_pt(p);
    let from = |q: Pt| {
        h().call("pick", &[obj(&[("from", pt_js(q))])]);
    };
    match mode() {
        Mode::Circle { c } => {
            let Some(c) = c else {
                set_mode(Mode::Circle { c: Some(p) });
                from(p);
                return;
            };
            make_circle(c, Math::hypot(p.0 - c.0, p.1 - c.1));
        }
        Mode::Move { copy, base } => {
            let Some(b) = base else {
                set_mode(Mode::Move { copy, base: Some(p) });
                from(p);
                return;
            };
            do_move(copy, p.0 - b.0, p.1 - b.1);
        }
        Mode::Rotate { base } => {
            let Some(b) = base else {
                set_mode(Mode::Rotate { base: Some(p) });
                from(p);
                return;
            };
            do_rotate(b, (Math::atan2(p.1 - b.1, p.0 - b.0) * 180.0) / std::f64::consts::PI);
        }
        Mode::Stretch { c1, c2, base } => {
            let Some(a) = c1 else {
                set_mode(Mode::Stretch { c1: Some(p), c2, base });
                // Rechteck als Vorschau, bis die zweite Ecke gesetzt ist
                let a = p;
                let mv = Closure::<dyn Fn(f64, f64) -> JsValue>::new(move |x: f64, y: f64| {
                    let ring = [a, (x, a.1), (x, y), (a.0, y), a].map(pt_js);
                    let line: js_sys::Array = ring.iter().collect();
                    js_sys::Array::of1(&line).into()
                })
                .into_js_value();
                h().call("pick", &[obj(&[("move", mv)])]);
                return;
            };
            let Some(c2) = c2 else {
                set_mode(Mode::Stretch { c1, c2: Some(p), base });
                h().call("pick", &[obj(&[("move", JsValue::NULL)])]);
                return;
            };
            let Some(b) = base else {
                set_mode(Mode::Stretch {
                    c1,
                    c2: Some(c2),
                    base: Some(p),
                });
                from(p);
                return;
            };
            do_stretch((a.0, a.1, c2.0, c2.1), p.0 - b.0, p.1 - b.1);
        }
        Mode::Scale {
            base,
            step,
            ref_a,
            ref_len,
        } => {
            let Some(b) = base else {
                set_mode(Mode::Scale {
                    base: Some(p),
                    step,
                    ref_a,
                    ref_len,
                });
                from(p);
                return;
            };
            if step == Step::Ref1 {
                set_mode(Mode::Scale {
                    base,
                    step: Step::Ref2,
                    ref_a: Some(p),
                    ref_len,
                });
                from(p);
                return;
            }
            if step == Step::Ref2 {
                if let Some(a) = ref_a {
                    set_mode(Mode::Scale {
                        base,
                        step: Step::New,
                        ref_a,
                        ref_len: Math::hypot(p.0 - a.0, p.1 - a.1),
                    });
                    from(b);
                    return;
                }
            }
            if step == Step::New && truthy(ref_len) {
                if let Some(f) = ref_factor(ref_len, Math::hypot(p.0 - b.0, p.1 - b.1)).filter(|f| truthy(*f)) {
                    do_scale(b, f);
                }
                return;
            }
            say(&t("cl.scaleFactor"));
        }
        Mode::None | Mode::Draw { .. } | Mode::Corner => {
            h().call("place", &[p.0.into(), p.1.into()]);
        }
    }
}

fn make_circle(c: Pt, r_px: f64) {
    if !(r_px > 0.0) {
        say(&tv("cl.badPoint", &[("w", "0".into())]));
        return;
    }
    h().call("circle", &[c.0.into(), c.1.into(), r_px.into()]);
    say(&tv("cl.circleDone", &[("d", fmt_len_u(((r_px * 2.0) / MM).into()).into())]));
    end_command();
}

/// false = nichts ausgewählt (Meldung, Befehl aus)
fn has_selection() -> bool {
    if sel_n() == 0.0 {
        say(&t("cl.selectFirst"));
        end_command();
        return false;
    }
    true
}

fn do_move(copy: bool, dx: f64, dy: f64) {
    if !has_selection() {
        return;
    }
    h().call("move", &[copy.into(), dx.into(), dy.into()]);
    let vars = [("x", fmt_len_u((dx / MM).into()).into()), ("y", fmt_len_u((dy / MM).into()).into())];
    if copy {
        // Kopieren bleibt aktiv: weitere Zielpunkte vom selben Basispunkt (wie in CAD), Enter beendet
        say(&tv("cl.copied", &vars));
        return;
    }
    say(&tv("cl.moved", &vars));
    end_command();
}

/// `+x.toFixed(d)`
fn rounded(x: f64, d: u8) -> JsValue {
    js_sys::parse_float(&crate::fixw::fixed(x, d)).into()
}

fn do_scale(c: Pt, f: f64) {
    if !has_selection() {
        return;
    }
    h().call("scale", &[c.0.into(), c.1.into(), f.into()]);
    say(&tv("cl.scaled", &[("f", rounded(f, 6))]));
    end_command();
}

fn do_rotate(c: Pt, deg: f64) {
    if !has_selection() {
        return;
    }
    h().call("rotate", &[c.0.into(), c.1.into(), deg.into()]);
    say(&tv("cl.rotated", &[("a", rounded(deg, 3))]));
    end_command();
}

/// Strecken: alle Punkte im Rechteck wandern um (dx, dy) – das macht der Aufrufer (Antwort: Anzahl, bei Linienzügen erst später)
fn do_stretch(b: (f64, f64, f64, f64), dx: f64, dy: f64) {
    let r = h().call(
        "stretch",
        &[
            obj(&[("x0", b.0.into()), ("y0", b.1.into()), ("x1", b.2.into()), ("y1", b.3.into())]),
            dx.into(),
            dy.into(),
        ],
    );
    let done = |n: JsValue| {
        say(&tv("cl.stretched", &[("n", n)]));
        end_command();
    };
    match r.dyn_into::<Promise>() {
        Ok(p) => wasm_bindgen_futures::spawn_local(async move {
            if let Ok(n) = wasm_bindgen_futures::JsFuture::from(p).await {
                done(n);
            }
        }),
        Err(n) => done(n),
    }
}

// ---------------------------------------------------------------------
// Aufrufe von außen
// ---------------------------------------------------------------------

/// Einmal beim Start. host: { t, redraw, tool(), base() → Punkt|null, liveN(), world(), linePop(), setTool(n), cancel(),
///   finishLine(closed), place(x, y), pick({ hook?, from?, move?, lines? }), selN(), inch(), fmtLenU(v), opt(k), setOpt(k, v),
///   command(name), circle(x, y, r), move(copy, dx, dy), scale(x, y, f), rotate(x, y, deg), stretch(box, dx, dy) → n | Promise<n> }
#[wasm_bindgen]
pub fn cmdl_init(host: JsValue) {
    S.with(|s| s.borrow_mut().h = Host(host));
    let Some(w) = web_sys::window() else { return };
    listen::<web_sys::Event>(&w, "resize", |_| place());
    listen::<web_sys::Event>(&w, "cnc-tool-changed", |_| later(refresh));
    // Nach einem Klick auf die Zeichenfläche: Anzeige nachführen und die Zeile wieder bereit zum Tippen
    let cb = Closure::<dyn Fn(MouseEvent)>::new(|e: MouseEvent| {
        if els().is_none() {
            return;
        }
        let on_canvas = e
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .is_some_and(|t| t.id() == "cnc-canvas");
        later(move || {
            refresh();
            let a = doc().and_then(|d| d.active_element());
            let body = doc().and_then(|d| d.body());
            let free = match &a {
                None => true,
                Some(a) => body.as_ref().is_some_and(|b| a == b.unchecked_ref::<Element>()) || a.id() == "cnc-canvas",
            };
            if on_canvas && free {
                if let Some((_, input, ..)) = els() {
                    let _ = input.focus();
                }
            }
        });
    })
    .into_js_value();
    let _ = w.add_event_listener_with_callback_and_bool("mouseup", cb.unchecked_ref(), true);
}

/// setTimeout(f, 0)
fn later(f: impl FnOnce() + 'static) {
    let cb = Closure::once_into_js(f);
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref::<Function>(), 0);
    }
}

#[wasm_bindgen]
pub fn cmdl_open() {
    open();
}
#[wasm_bindgen]
pub fn cmdl_close() {
    close_line();
}
#[wasm_bindgen]
pub fn cmdl_toggle() {
    if els().is_some() {
        close_line();
    } else {
        open();
    }
}
/// Befehl von einem Knopf aus starten (Befehlszeile öffnet sich und fragt nach den Punkten)
#[wasm_bindgen]
pub fn cmdl_run(cmd: String) {
    open();
    start_command(&cmd);
    refresh();
    redraw();
}
#[wasm_bindgen]
pub fn cmdl_is_open() -> bool {
    els().is_some()
}
