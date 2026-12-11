//! 3D-MODELL REPARIEREN UND BEARBEITEN – Fenster aus dem 3D-Import (stlw.rs): Lücken schließen, drehen, spiegeln, in zwei
//! Teile schneiden, einen Körper oder ein zweites Modell anfügen, abziehen oder die Schnittmenge nehmen, als STL speichern.
//! Gerechnet wird in src-tauri/src/meshfix.rs. „Übernehmen“ öffnet das Import-Fenster mit dem neuen Modell.
use crate::dlg;
use crate::edcmd::{aw, go, jnum, jstr};
use crate::fixw::{arr, get, obj};
use crate::gglue::{mc, set, G, R};
use crate::meshfix::{self as mf, Op, T, V};
use js_sys::{Array, Float32Array, Float64Array, Function, Reflect, Uint8Array};
use leptos::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

const SLOT: &str = "meshedit";
const UNDO: usize = 12;

struct Ed {
    cur: Vec<T>,
    undo: Vec<Vec<T>>,
    /// zweites Modell aus einer Datei (Mitte unten auf 0/0/0)
    file2: Option<Vec<T>>,
    viewer: JsValue,
    first: bool,
}

/// was rechts im Formular steht
#[derive(Clone, Copy)]
struct Form {
    axis: RwSignal<usize>,
    at: RwSignal<f64>,
    keep: RwSignal<String>,
    plane: RwSignal<bool>,
    kind: RwSignal<String>,
    a: RwSignal<f64>,
    b: RwSignal<f64>,
    h: RwSignal<f64>,
    x: RwSignal<f64>,
    y: RwSignal<f64>,
    z: RwSignal<f64>,
    op: RwSignal<String>,
    angle: RwSignal<f64>,
    name2: RwSignal<String>,
    /// steht die Vorschau des zweiten Körpers im Bild?
    ghost: RwSignal<bool>,
}

fn mesh_js(t: &[T], color: [f64; 3]) -> JsValue {
    let (mut p, mut n) = (Vec::with_capacity(t.len() * 9), Vec::with_capacity(t.len() * 9));
    for x in t {
        let u = [x[1][0] - x[0][0], x[1][1] - x[0][1], x[1][2] - x[0][2]];
        let v = [x[2][0] - x[0][0], x[2][1] - x[0][1], x[2][2] - x[0][2]];
        let c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt().max(1e-12);
        for q in x {
            p.extend_from_slice(q);
            n.extend(c.iter().map(|k| (k / l) as f32));
        }
    }
    obj(&[
        ("pos", Float64Array::from(&p[..]).into()),
        ("nrm", Float32Array::from(&n[..]).into()),
        ("color", color.iter().map(|c| JsValue::from(*c)).collect::<Array>().into()),
    ])
}
/// Linien (Paare von Punkten) für den Betrachter
fn lines_js(p: &[V], color: [f64; 3]) -> JsValue {
    let pos: Vec<f64> = p.iter().flatten().copied().collect();
    let nrm = vec![0f32; pos.len()];
    obj(&[
        ("pos", Float64Array::from(&pos[..]).into()),
        ("nrm", Float32Array::from(&nrm[..]).into()),
        ("color", color.iter().map(|c| JsValue::from(*c)).collect::<Array>().into()),
        ("lines", true.into()),
        ("ghost", true.into()),
    ])
}

/// zweiter Körper an seinem Platz (Maße und Lage aus dem Formular)
fn second(ed: &Ed, f: &Form) -> Vec<T> {
    let kind = f.kind.get_untracked();
    let mut t = if kind == "file" {
        ed.file2.clone().unwrap_or_default()
    } else {
        mf::body(&kind, f.a.get_untracked(), f.b.get_untracked(), f.h.get_untracked())
    };
    let lo = mf::bounds(&ed.cur).0;
    if lo[0].is_finite() {
        mf::shift(&mut t, [lo[0] + f.x.get_untracked(), lo[1] + f.y.get_untracked(), lo[2] + f.z.get_untracked()]);
    }
    t
}

fn draw(ed: &mut Ed, f: &Form) -> R<()> {
    if ed.viewer.is_null() || !get(&ed.viewer, "ok").is_truthy() {
        return Ok(());
    }
    let list = Array::of1(&mesh_js(&ed.cur, [0.55, 0.62, 0.72]));
    if f.ghost.get_untracked() {
        let t = second(ed, f);
        if !t.is_empty() {
            list.push(&mesh_js(&t, if f.op.get_untracked() == "cut" { [0.95, 0.45, 0.3] } else { [0.95, 0.75, 0.25] }));
        }
    }
    if f.plane.get_untracked() && !ed.cur.is_empty() {
        let (lo, hi) = mf::bounds(&ed.cur);
        let ax = f.axis.get_untracked();
        let (i, j) = ((ax + 1) % 3, (ax + 2) % 3);
        let pad = 3.0;
        let c = |u: f64, v: f64| {
            let mut p = [0.0; 3];
            p[ax] = lo[ax] + f.at.get_untracked();
            p[i] = u;
            p[j] = v;
            p
        };
        let r = [c(lo[i] - pad, lo[j] - pad), c(hi[i] + pad, lo[j] - pad), c(hi[i] + pad, hi[j] + pad), c(lo[i] - pad, hi[j] + pad)];
        let l: Vec<V> = (0..4).flat_map(|k| [r[k], r[(k + 1) % 4]]).collect();
        list.push(&lines_js(&l, [1.0, 0.35, 0.35]));
    }
    mc(&ed.viewer, "setMeshes", &[list.into(), (!ed.first).into()])?;
    if ed.first {
        // schmales Bild: so weit weg, dass das Modell auch in der Breite hineinpasst
        let cv = get(&ed.viewer, "canvas");
        let k = jnum(&get(&cv, "clientHeight")) / jnum(&get(&cv, "clientWidth"));
        if k.is_finite() {
            set(&ed.viewer, "dist", jnum(&get(&ed.viewer, "dist")) * (1.15 * k).clamp(1.0, 2.5));
        }
    }
    ed.first = false;
    Ok(())
}

/// Datei wählen und lesen – Dreiecke mit Mitte unten auf 0/0/0 (None = abgebrochen)
async fn pick(g: &G) -> R<Option<(String, Vec<T>)>> {
    let filters = Array::of1(&obj(&[("name", g.t("stl.dlgFilter")?), ("extensions", g.v("MODEL_EXTENSIONS"))]));
    let o = obj(&[("multiple", false.into()), ("directory", false.into()), ("title", g.t("stl.dlgTitle")?), ("filters", filters.into())]);
    let sel = aw(g.c("open", &[o])?).await?;
    if !sel.is_truthy() {
        return Ok(None);
    }
    let path = if sel.is_object() { get(&sel, "path") } else { sel };
    let name = jstr(&path).rsplit(['\\', '/']).next().unwrap_or("").to_string();
    let bytes = aw(g.c("readFile", &[path])?).await?;
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let mesh = match ext.as_str() {
        "3mf" | "obj" => aw(g.c("meshInRust", &[ext.as_str().into(), bytes])?).await?,
        "step" | "stp" => aw(g.c("parseStep", &[bytes])?).await?,
        _ => {
            let b: Uint8Array = bytes.unchecked_into();
            g.c("parseStl", &[b.slice(0, b.length()).buffer().into()])?
        }
    };
    let pos = get(&mesh, "positions");
    let pos: Vec<f32> = match pos.dyn_ref::<Float32Array>() {
        Some(a) => a.to_vec(),
        None => arr(&pos).iter().map(|v| jnum(v) as f32).collect(),
    };
    let mut t = mf::tris_of(&pos);
    if t.is_empty() {
        return Err(g.t("stl.errNoTriangles")?);
    }
    if !mf::check(&t).clean() {
        t = mf::repair(&t);
    }
    let (lo, hi) = mf::bounds(&t);
    mf::shift(&mut t, [-(lo[0] + hi[0]) / 2.0, -(lo[1] + hi[1]) / 2.0, -lo[2]]);
    Ok(Some((name, t)))
}

/// Fenster öffnen. host = Hülle aus src/stlInteraction.ts, pos = Dreiecke (9 Zahlen je Dreieck, mm), done = schließt das
/// Import-Fenster darunter (bei „Übernehmen“)
pub fn open(host: JsValue, file: JsValue, pos: Vec<f32>, done: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let tx = {
        let g = g.clone();
        move |k: &str| g.t(k).ok().map(|v| jstr(&v)).unwrap_or_else(|| k.to_string())
    };
    let cur = mf::tris_of(&pos);
    let (lo, hi) = mf::bounds(&cur);
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    let f = Form {
        axis: RwSignal::new(2),
        at: RwSignal::new(r2(size[2] / 2.0)),
        keep: RwSignal::new("low".into()),
        plane: RwSignal::new(false),
        kind: RwSignal::new("cyl".into()),
        a: RwSignal::new(10.0),
        b: RwSignal::new(10.0),
        h: RwSignal::new(r2(size[2].max(1.0))),
        x: RwSignal::new(r2(size[0] / 2.0)),
        y: RwSignal::new(r2(size[1] / 2.0)),
        z: RwSignal::new(0.0),
        op: RwSignal::new("cut".into()),
        angle: RwSignal::new(90.0),
        name2: RwSignal::new(String::new()),
        ghost: RwSignal::new(false),
    };
    let (info, state, tight, note, undo_n) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(true),
        RwSignal::new(String::new()),
        RwSignal::new(0usize),
    );
    let ed = StoredValue::new_local(Rc::new(RefCell::new(Ed { cur, undo: vec![], file2: None, viewer: JsValue::NULL, first: true })));
    let gs = StoredValue::new_local(g.clone());
    let files = StoredValue::new_local(file);
    let dones = StoredValue::new_local(done);
    let t1 = move |k: &str| gs.with_value(|g| g.t(k)).ok().map(|v| jstr(&v)).unwrap_or_else(|| k.to_string());
    let tv = move |k: &str, kv: &[(&str, JsValue)]| gs.with_value(|g| g.tw(k, kv)).map(|v| jstr(&v)).unwrap_or_default();
    let with = move |fun: &mut dyn FnMut(&mut Ed)| {
        if let Some(e) = ed.try_get_value() {
            if let Ok(mut e) = e.try_borrow_mut() {
                fun(&mut e);
            }
        }
    };
    let redraw = move || {
        with(&mut |e| {
            if let Err(x) = draw(e, &f) {
                note.set(jstr(&x));
            }
        })
    };
    // Zustand neu anzeigen: Größe, dicht?, Bild
    let refresh = move || {
        with(&mut |e| {
            let c = mf::check(&e.cur);
            let (lo, hi) = mf::bounds(&e.cur);
            let mm = |k: usize| format!("{:.1}", if lo[k].is_finite() { hi[k] - lo[k] } else { 0.0 });
            info.set(tv("mesh.info", &[("x", mm(0).into()), ("y", mm(1).into()), ("z", mm(2).into()), ("n", (c.triangles as f64).into())]));
            tight.set(c.clean());
            state.set(if c.clean() {
                t1("mesh.tight")
            } else {
                tv("mesh.leaky", &[("h", (c.holes as f64).into()), ("e", ((c.open + c.crowded + c.flipped + c.bad) as f64).into())])
            });
            undo_n.set(e.undo.len());
        });
        redraw();
    };
    // Änderung mit „Rückgängig“: erst „rechnet“ zeigen, dann rechnen. Leeres Ergebnis wird nicht übernommen
    let change = move |fun: Box<dyn FnOnce(&Ed) -> Vec<T>>, done: Option<&'static str>| {
        note.set(t1("mesh.busy"));
        set_timeout(
            move || {
                let mut fun = Some(fun);
                let mut msg = String::new();
                with(&mut |e| {
                    let Some(fun) = fun.take() else { return };
                    let new = fun(e);
                    if new.is_empty() {
                        msg = t1("mesh.empty");
                        return;
                    }
                    // rechnerische Splitter an den Schnittkanten: war das Modell dicht, soll es das auch bleiben
                    let mut new = new;
                    if done.is_some() && mf::check(&e.cur).clean() && !mf::check(&new).clean() {
                        let fixed = mf::repair(&new);
                        if mf::check(&fixed).clean() {
                            new = fixed;
                        }
                    }
                    let old = std::mem::replace(&mut e.cur, new);
                    e.undo.push(old);
                    if e.undo.len() > UNDO {
                        e.undo.remove(0);
                    }
                    if let Some(k) = done {
                        msg = t1(k);
                    }
                });
                note.set(msg);
                refresh();
            },
            std::time::Duration::from_millis(30),
        );
    };
    let place = move |what: &'static str, axis: usize| {
        change(
            Box::new(move |e| {
                let mut t = e.cur.clone();
                match what {
                    "turn" => {
                        let w = f.angle.get_untracked();
                        // Vierteldrehungen ohne Rundung
                        if (w / 90.0).fract() == 0.0 {
                            mf::turn(&mut t, axis, (w / 90.0) as i32);
                        } else {
                            mf::rotate(&mut t, axis, w);
                        }
                    }
                    "mirror" => mf::mirror(&mut t, axis),
                    _ => {}
                }
                mf::to_origin(&mut t);
                t
            }),
            None,
        );
    };
    let cut = move |_| {
        f.plane.set(true);
        let (ax, at, keep) = (f.axis.get_untracked(), f.at.get_untracked(), f.keep.get_untracked());
        change(
            Box::new(move |e| {
                let lo = mf::bounds(&e.cur).0;
                let (low, mut high) = mf::cut(&e.cur, ax, lo[ax] + at);
                match keep.as_str() {
                    "low" => low,
                    "high" => {
                        mf::to_origin(&mut high);
                        high
                    }
                    _ => {
                        if low.is_empty() || high.is_empty() {
                            return vec![];
                        }
                        let (a, b) = (mf::bounds(&low), mf::bounds(&high));
                        mf::shift(&mut high, [a.1[0] + 10.0 - b.0[0], a.0[1] - b.0[1], a.0[2] - b.0[2]]);
                        [low, high].concat()
                    }
                }
            }),
            Some("mesh.cutDone"),
        );
    };
    let combine = move |_| {
        let Some(op) = Op::parse(&f.op.get_untracked()) else { return };
        change(
            Box::new(move |e| {
                let b = second(e, &f);
                let b = if f.kind.get_untracked() == "file" { mf::repair(&b) } else { b };
                let a = if mf::check(&e.cur).clean() { e.cur.clone() } else { mf::repair(&e.cur) };
                mf::boolean(&a, &b, op)
            }),
            Some("mesh.opDone"),
        );
        f.ghost.set(false);
    };
    let undo = move |_| {
        with(&mut |e| {
            if let Some(o) = e.undo.pop() {
                e.cur = o;
            }
        });
        note.set(String::new());
        refresh();
    };
    let choose = move |_| {
        go(async move {
            let Some(g) = gs.try_get_value() else { return Ok(()) };
            match pick(&g).await {
                Ok(Some((name, t))) => {
                    with(&mut |e| e.file2 = Some(t.clone()));
                    f.name2.set(name);
                    f.ghost.set(true);
                    redraw();
                }
                Ok(None) => {}
                Err(e) => note.set(jstr(&e)),
            }
            Ok(())
        });
    };
    let save = move |_| {
        go(async move {
            let Some(g) = gs.try_get_value() else { return Ok(()) };
            let mut data = vec![];
            with(&mut |e| data = mf::stl(&e.cur));
            let run = async {
                let filters = Array::of1(&obj(&[("name", "STL".into()), ("extensions", Array::of1(&"stl".into()).into())]));
                let o = obj(&[("title", g.t("stl.saveTitle")?), ("defaultPath", "cnc-craft.stl".into()), ("filters", filters.into())]);
                let p = aw(g.c("save", &[o])?).await?;
                if !p.is_truthy() {
                    return Ok::<(), JsValue>(());
                }
                aw(g.c("writeFile", &[p.clone(), Uint8Array::from(&data[..]).into()])?).await?;
                note.set(jstr(&g.tw("stl.saved", &[("n", ((data.len() - 84) as f64 / 50.0).into()), ("p", p)])?));
                Ok(())
            };
            if let Err(e) = run.await {
                note.set(jstr(&e));
            }
            Ok(())
        });
    };
    let close = move || {
        with(&mut |e| {
            if !e.viewer.is_null() {
                let _ = mc(&e.viewer, "destroy", &[]);
                e.viewer = JsValue::NULL;
            }
        });
        dlg::close_slot(SLOT);
    };
    let apply = move |_| {
        let mut pos = vec![];
        with(&mut |e| pos = mf::pos_of(&e.cur));
        let (Some(g), Some(file)) = (gs.try_get_value(), files.try_get_value()) else { return };
        close();
        if let Some(d) = dones.try_get_value() {
            if let Some(f) = d.dyn_ref::<js_sys::Function>() {
                let _ = f.call0(&JsValue::NULL);
            }
        }
        if let Err(e) = crate::stlins::reopen(&g.0, &file, &pos) {
            let _ = g.c("log", &[jstr(&e).into()]);
        }
    };

    let nval = |ev: &leptos::ev::Event| -> f64 {
        let e: web_sys::Element = event_target(ev);
        jnum(&Reflect::get(&e, &"value".into()).unwrap_or_default())
    };
    let field = move |sig: RwSignal<f64>, id: &'static str, label: String, min: f64, ghost: bool| {
        view! {
            <div class="dlg-row"><span>{label}</span><span class="dlg-num"><input id=id type="number" step="0.5" class="prop-input"
                prop:value=move || { let v = sig.get(); ((v * 1000.0).round() / 1000.0).to_string() }
                on:change=move |ev| {
                    let v = nval(&ev);
                    if v.is_finite() { sig.set(v.max(min)); }
                    if ghost { f.ghost.set(true); } else { f.plane.set(true); }
                    redraw();
                }/><em>"mm"</em></span></div>
        }
    };
    let select = move |id: &'static str, sig: RwSignal<String>, opts: Vec<(&'static str, String)>, ghost: bool| {
        let opts = opts.into_iter().map(|(v, l)| view! { <option value=v selected=sig.get_untracked() == v>{l}</option> }).collect_view();
        view! { <select id=id class="prop-input" style="width:auto;max-width:60%;" on:change=move |ev| {
            sig.set(event_target_value(&ev));
            if ghost { f.ghost.set(true); }
            redraw();
        }>{opts}</select> }
    };
    let btn = move |id: String, label: String, what: &'static str, axis: usize| view! { <button id=id class="btn-secondary" style="flex:1;padding:6px 4px;" on:click=move |_| place(what, axis)>{label}</button> };
    let axes = ["X", "Y", "Z"];
    let turn_row = (0..3).map(|k| btn(format!("mesh-turn-{k}"), format!("{} {}", tx("mesh.turn"), axes[k]), "turn", k)).collect_view();
    let mirror_row = (0..3).map(|k| btn(format!("mesh-mirror-{k}"), format!("{} {}", tx("mesh.mirror"), axes[k]), "mirror", k)).collect_view();
    let is = move |k: &'static str| move || f.kind.get() == k;
    let kinds = vec![
        ("cyl", tx("mesh.kind.cyl")),
        ("box", tx("mesh.kind.box")),
        ("cone", tx("mesh.kind.cone")),
        ("ball", tx("mesh.kind.ball")),
        ("file", tx("mesh.kind.file")),
    ];
    let name = files.with_value(jstr);
    let sec = "margin-top:10px;border-top:1px solid var(--border-color);padding-top:8px;";
    dlg::open_slot(SLOT, move || {
        view! {
            <div id="mesh-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(1060px, calc(100vw - 32px));">
                    <h3>{tx("mesh.title")}" "<span class="dlg-hint" style="font-weight:400;">{name}</span></h3>
                    <div class="c3d-grid">
                        <div class="c3d-form">
                            <div class="dlg-hint" id="mesh-info">{move || info.get()}</div>
                            <div class="dlg-hint" id="mesh-state" style:color=move || if tight.get() { "var(--lt-green, #7ddc8a)" } else { "var(--lt-amber, #ffb454)" }>{move || state.get()}</div>
                            <button id="mesh-repair" class="btn-secondary" style="width:100%;" style:display=move || if tight.get() { "none" } else { "" }
                                on:click=move |_| change(Box::new(|e| mf::repair(&e.cur)), Some("mesh.repaired"))>{tx("mesh.repair")}</button>

                            <div style=sec><b>{tx("mesh.place")}</b></div>
                            <div class="dlg-row"><span>{tx("mesh.angle")}</span><span class="dlg-num"><input id="mesh-angle" type="number" step="5" class="prop-input"
                                prop:value=move || f.angle.get().to_string()
                                on:change=move |ev| { let v = nval(&ev); if v.is_finite() { f.angle.set(v.clamp(-360.0, 360.0)); } }/><em>"°"</em></span></div>
                            <div style="display:flex;gap:6px;margin-top:6px;">{turn_row}</div>
                            <div style="display:flex;gap:6px;margin-top:6px;">{mirror_row}</div>

                            <div style=sec><b>{tx("mesh.split")}</b></div>
                            <div class="dlg-row"><span>{tx("mesh.axis")}</span><select id="mesh-axis" class="prop-input" style="width:auto;" on:change=move |ev| {
                                let k = match event_target_value(&ev).as_str() { "0" => 0, "1" => 1, _ => 2 };
                                f.axis.set(k);
                                f.plane.set(true);
                                with(&mut |e| { let (lo, hi) = mf::bounds(&e.cur); if lo[k].is_finite() { f.at.set(((hi[k] - lo[k]) * 50.0).round() / 100.0); } });
                                redraw();
                            }><option value="2">{tx("mesh.axisZ")}</option><option value="0">{tx("mesh.axisX")}</option><option value="1">{tx("mesh.axisY")}</option></select></div>
                            {field(f.at, "mesh-at", tx("mesh.at"), 0.0, false)}
                            <div class="dlg-row"><span>{tx("mesh.keep")}</span>{select("mesh-keep", f.keep, vec![("low", tx("mesh.keep.low")), ("high", tx("mesh.keep.high")), ("both", tx("mesh.keep.both"))], false)}</div>
                            <button id="mesh-cut" class="btn-secondary" style="width:100%;" on:click=cut>{tx("mesh.doCut")}</button>

                            <div style=sec><b>{tx("mesh.second")}</b></div>
                            <div class="dlg-row"><span>{tx("mesh.kind")}</span>{select("mesh-kind", f.kind, kinds, true)}</div>
                            <div style:display=move || if is("file")() { "" } else { "none" }>
                                <button id="mesh-file" class="btn-secondary" style="width:100%;" on:click=choose>{tx("mesh.pick")}</button>
                                <div class="dlg-hint">{move || f.name2.get()}</div>
                            </div>
                            <div style:display=move || if is("file")() { "none" } else { "" }>
                                {field(f.a, "mesh-a", tx("mesh.wide"), 0.1, true)}
                                <div style:display=move || if is("box")() { "" } else { "none" }>{field(f.b, "mesh-b", tx("mesh.deep"), 0.1, true)}</div>
                                <div style:display=move || if is("ball")() { "none" } else { "" }>{field(f.h, "mesh-h", tx("mesh.high"), 0.1, true)}</div>
                            </div>
                            {field(f.x, "mesh-x", tx("mesh.posX"), f64::NEG_INFINITY, true)}{field(f.y, "mesh-y", tx("mesh.posY"), f64::NEG_INFINITY, true)}{field(f.z, "mesh-z", tx("mesh.posZ"), f64::NEG_INFINITY, true)}
                            <div class="dlg-row"><span>{tx("mesh.op")}</span>{select("mesh-op", f.op, vec![("cut", tx("mesh.op.cut")), ("join", tx("mesh.op.join")), ("common", tx("mesh.op.common"))], true)}</div>
                            <button id="mesh-go" class="btn-secondary" style="width:100%;" on:click=combine>{tx("mesh.apply")}</button>
                        </div>
                        <div class="c3d-view">
                            <canvas id="mesh-cv"></canvas>
                            <div class="dlg-hint" id="mesh-note" style="min-height:1.2em;">{move || note.get()}</div>
                            <div class="dlg-hint">{tx("mesh.hint")}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="mesh-use" class="btn-primary" on:click=apply>{tx("mesh.use")}</button>
                        <button id="mesh-undo" class="btn-secondary" disabled=move || undo_n.get() == 0 on:click=undo>{tx("mesh.undo")}</button>
                        <button id="mesh-save" class="btn-secondary" on:click=save>{tx("mesh.save")}</button>
                        <button id="mesh-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| close()>{tx("dlg.cancel")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    let cv = document().get_element_by_id("mesh-cv").ok_or("mesh-cv")?;
    let ctor: Function = g.v("Viewer3D").dyn_into()?;
    let viewer = Reflect::construct(&ctor, &Array::of1(&cv))?;
    if !get(&viewer, "ok").is_truthy() {
        note.set(t1("v3d.noGl"));
    }
    with(&mut |e| e.viewer = viewer.clone());
    refresh();
    Ok(())
}
