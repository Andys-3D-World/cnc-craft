//! KAMERA-TECHNIK IN RUST (Schalter „Rust“): Bild der USB-Kamera und der IP-Kamera, Foto, Video-Aufnahme, Quelle wählen,
//! Fenster öffnen und schließen – wie bisher in src/camera/camera.ts (dort bleibt die alte Fassung als Ersatz).
//! Die Einstellungen sind dasselbe Objekt `cam` wie im Programm: Rust liest und schreibt seine Felder direkt.
//! Beim Programm bleiben (Rust ruft sie über host): Bild auf der Arbeitsfläche (Entzerren, cameraWarp.ts), Ausrichten,
//! Material, das Fadenkreuz-Feld (cameraZero.ts – fährt die Maschine, bleibt unverändert), der Speichern-Dialog und der
//! Abruf eines Bildes der IP-Kamera über Tauri.
use crate::camw;
use crate::dlg::Texts;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

type Timer = (i32, Closure<dyn FnMut()>);

struct Eng {
    /// die Einstellungen (Objekt `cam` des Programms)
    cam: JsValue,
    /// saveCam, log, save, snapshot, zero, html, machine/burn (Ausrichten: Laser-Kreuze), usedArea/plate (Material-Platte),
    /// underlay (Bild unter der Zeichnung, cameraOverlay.ts)
    host: JsValue,
    tx: Texts,
    tx_json: String,
    stream: Option<web_sys::MediaStream>,
    /// verstecktes Video – Quelle für Überlagerung und Fotos
    video: Option<web_sys::HtmlVideoElement>,
    recorder: Option<web_sys::MediaRecorder>,
    rec_data: Option<Closure<dyn FnMut(web_sys::BlobEvent)>>,
    rec_start: f64,
    rec_timer: Option<Timer>,
    ip_refresh: Option<Timer>,
    /// Bild im Fenster und seine Ereignisse (onload …), damit sie nach dem Entfernen nicht mehr kommen
    view: Option<(web_sys::HtmlElement, Vec<Closure<dyn FnMut()>>)>,
    /// Klicks aus dem Fenster (camw.rs → host.act)
    act: Option<Closure<dyn FnMut(JsValue, JsValue)>>,
    /// nächstes Bild auf der Arbeitsfläche (setTimeout)
    overlay_timer: Option<i32>,
    warper: Option<std::rc::Rc<crate::camwarp::Warper>>,
}

thread_local! {
    static ENG: RefCell<Option<Eng>> = const { RefCell::new(None) };
    static CHUNKS: RefCell<Vec<web_sys::Blob>> = const { RefCell::new(Vec::new()) };
}

/// kurz an den Zustand (nie während eines Aufrufs ins Programm halten)
fn eng<R>(f: impl FnOnce(&mut Eng) -> R) -> Option<R> {
    ENG.with(|e| e.borrow_mut().as_mut().map(f))
}
fn cam() -> JsValue {
    eng(|e| e.cam.clone()).unwrap_or(JsValue::UNDEFINED)
}
pub(crate) fn get(k: &str) -> JsValue {
    let c = cam();
    if !c.is_object() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(&c, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
pub(crate) fn set(k: &str, v: &JsValue) {
    let c = cam();
    if c.is_object() {
        let _ = Reflect::set(&c, &k.into(), v);
    }
}
/// cam.source === s
fn src_is(s: &str) -> bool {
    get("source").as_string().as_deref() == Some(s)
}
pub(crate) fn t(k: &str) -> String {
    eng(|e| e.tx)
        .map(|x| x.t(k))
        .unwrap_or_else(|| k.to_string())
}
pub(crate) fn tv(k: &str, vars: &[(&str, String)]) -> String {
    eng(|e| e.tx)
        .map(|x| x.tv(k, vars))
        .unwrap_or_else(|| k.to_string())
}
/// String(v) wie in JavaScript
pub(crate) fn js_str(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        return s;
    }
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
pub(crate) fn host_call(name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let h = eng(|e| e.host.clone()).unwrap_or(JsValue::UNDEFINED);
    let f: Function = Reflect::get(&h, &name.into())?.dyn_into()?;
    f.apply(&h, &args.iter().collect::<Array>())
}
pub(crate) fn save_cam() {
    let _ = host_call("saveCam", &[]);
}
pub(crate) fn log(s: &str) {
    let _ = host_call("log", &[s.into()]);
}
/// Fadenkreuz-Feld (cameraZero.ts): position, sync, stopAdjust, wire
fn zero(cmd: &str) {
    let _ = host_call("zero", &[cmd.into()]);
}
/// Bild auf der Arbeitsfläche: start, stop, render, toggle, opacity
fn overlay(cmd: &str) {
    match cmd {
        "start" => start_overlay_loop(),
        "stop" => stop_overlay_loop(),
        "render" => spawn_local(async {
            render_overlay(None).await;
        }),
        "toggle" => set_overlay(!get("overlay").is_truthy()),
        "opacity" => underlay_set("opacity", &get("opacity")),
        _ => {}
    }
}
pub(crate) fn status(text: String, warn: bool) {
    camw::camera_window_status(text, warn);
}
pub(crate) fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}
pub(crate) fn document() -> web_sys::Document {
    window().document().expect("document")
}
fn redraw() {
    if let Ok(ev) = web_sys::Event::new("cnc-redraw") {
        let _ = window().dispatch_event(&ev);
    }
}
fn hidden(el: &web_sys::HtmlElement) -> bool {
    el.style().get_property_value("display").ok().as_deref() == Some("none")
}
fn has_stream() -> bool {
    eng(|e| e.stream.is_some()).unwrap_or(false)
}
fn recording() -> bool {
    eng(|e| e.recorder.is_some()).unwrap_or(false)
}
fn clear_timer(t: Option<Timer>) {
    if let Some((id, _cb)) = t {
        window().clear_interval_with_handle(id);
    }
}
fn interval(ms: i32, f: impl FnMut() + 'static) -> Option<Timer> {
    let cb = Closure::<dyn FnMut()>::new(f);
    let id = window()
        .set_interval_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms)
        .ok()?;
    Some((id, cb))
}

// ---------------------------------------------------------------------
// Quellen
// ---------------------------------------------------------------------

fn media_devices() -> JsValue {
    Reflect::get(&window().navigator(), &"mediaDevices".into()).unwrap_or(JsValue::UNDEFINED)
}

/// alle Kameras (Kennung, Name); geht das nicht: keine
async fn list_cameras() -> Vec<(JsValue, JsValue)> {
    let run = async {
        let md = media_devices();
        let f: Function = Reflect::get(&md, &"enumerateDevices".into())?.dyn_into()?;
        let all = JsFuture::from(f.call0(&md)?.dyn_into::<Promise>()?).await?;
        let mut out = Vec::new();
        for d in Array::from(&all).iter() {
            if Reflect::get(&d, &"kind".into())?.as_string().as_deref() == Some("videoinput") {
                out.push((
                    Reflect::get(&d, &"deviceId".into())?,
                    Reflect::get(&d, &"label".into())?,
                ));
            }
        }
        Ok::<_, JsValue>(out)
    };
    run.await.unwrap_or_default()
}

fn stop_stream() {
    stop_recording(false);
    let (s, v) = eng(|e| (e.stream.take(), e.video.clone())).unwrap_or((None, None));
    if let Some(s) = s {
        for tr in s.get_tracks().iter() {
            if let Ok(tr) = tr.dyn_into::<web_sys::MediaStreamTrack>() {
                tr.stop();
            }
        }
    }
    if let Some(v) = v {
        v.set_src_object(None);
    }
}

fn obj(pairs: &[(&str, JsValue)]) -> Object {
    let o = Object::new();
    for (k, v) in pairs {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o
}

async fn start_device(device_id: String) -> Result<(), JsValue> {
    stop_stream();
    let md = media_devices();
    let gum = if md.is_object() {
        Reflect::get(&md, &"getUserMedia".into())?
    } else {
        JsValue::UNDEFINED
    };
    let Ok(gum) = gum.dyn_into::<Function>() else {
        return Err(obj(&[("name", "unsupported".into())]).into());
    };
    let want = obj(&[
        ("width", obj(&[("ideal", 1920.into())]).into()),
        ("height", obj(&[("ideal", 1080.into())]).into()),
    ]);
    if !device_id.is_empty() {
        let _ = Reflect::set(
            &want,
            &"deviceId".into(),
            &obj(&[("exact", device_id.clone().into())]),
        );
    }
    let c = obj(&[("video", want.into()), ("audio", false.into())]);
    let stream: web_sys::MediaStream = JsFuture::from(gum.call1(&md, &c)?.dyn_into::<Promise>()?)
        .await?
        .dyn_into()?;
    eng(|e| e.stream = Some(stream.clone()));
    let video = match eng(|e| e.video.clone()).flatten() {
        Some(v) => v,
        None => {
            let v: web_sys::HtmlVideoElement = document().create_element("video")?.dyn_into()?;
            v.set_muted(true);
            let _ = Reflect::set(&v, &"playsInline".into(), &true.into());
            v.set_autoplay(true);
            v.style().set_css_text("position:fixed;left:-9999px;top:0;width:2px;height:2px;opacity:0;pointer-events:none;");
            if let Some(b) = document().body() {
                let _ = b.append_child(&v);
            }
            eng(|e| e.video = Some(v.clone()));
            v
        }
    };
    video.set_src_object(Some(&stream));
    if let Ok(p) = video.play() {
        let _ = JsFuture::from(p).await; // startet sonst von selbst
    }
    if let Ok(tr) = stream
        .get_video_tracks()
        .get(0)
        .dyn_into::<web_sys::MediaStreamTrack>()
    {
        let got = Reflect::get(&tr, &"getSettings".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call0(&tr).ok())
            .and_then(|s| Reflect::get(&s, &"deviceId".into()).ok())
            .unwrap_or(JsValue::UNDEFINED);
        set(
            "deviceId",
            &if got.is_truthy() {
                got
            } else {
                device_id.into()
            },
        );
    }
    Ok(())
}

/// Fehlertext für den Nutzer
fn cam_error(e: &JsValue) -> String {
    let field = |k: &str| {
        if e.is_object() {
            Reflect::get(e, &k.into()).unwrap_or(JsValue::UNDEFINED)
        } else {
            JsValue::UNDEFINED
        }
    };
    let (name, msg) = (field("name"), field("message"));
    let n = js_str(if name.is_truthy() {
        &name
    } else if msg.is_truthy() {
        &msg
    } else {
        e
    });
    match n.as_str() {
        "NotAllowedError" | "SecurityError" => return t("cam.err.denied"),
        "NotFoundError" | "OverconstrainedError" => return t("cam.err.notFound"),
        "NotReadableError" => return t("cam.err.busy"),
        "unsupported" => return t("cam.err.unsupported"),
        _ => {}
    }
    let k = format!("cam.err.{n}");
    let s = t(&k);
    if s != k {
        s
    } else {
        tv("cam.err.other", &[("e", n)])
    }
}

// ---------------------------------------------------------------------
// Foto & Video
// ---------------------------------------------------------------------

fn stamp() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{}-{:02}-{:02}-{:02}{:02}{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
        d.get_seconds()
    )
}

/// Speichern-Dialog und Datei schreiben macht das Programm (Tauri); host.save gibt den Pfad oder null
async fn save_bytes(
    bytes: Uint8Array,
    name: String,
    ext: &str,
    title: String,
) -> Result<(), JsValue> {
    let p: Promise = host_call(
        "save",
        &[bytes.into(), name.into(), ext.into(), title.into()],
    )?
    .dyn_into()?;
    let path = JsFuture::from(p).await?;
    if path.is_truthy() {
        log(&tv("cam.saved", &[("p", js_str(&path))]));
    }
    Ok(())
}

fn url_now() -> String {
    crate::camcalc::norm_url(&js_str(&get("url")))
}

async fn take_photo() {
    let run = async {
        if src_is("ip") {
            let p: Promise = host_call("snapshot", &[url_now().into()])?.dyn_into()?;
            let buf = JsFuture::from(p).await?;
            return save_bytes(
                Uint8Array::new(&buf),
                format!("cnc-craft-foto-{}.jpg", stamp()),
                "jpg",
                t("cam.photo"),
            )
            .await;
        }
        let video = eng(|e| e.video.clone())
            .flatten()
            .filter(|v| v.video_width() > 0);
        let Some(video) = video else {
            status(t("cam.noImage"), true);
            return Ok(());
        };
        let c: web_sys::HtmlCanvasElement = document().create_element("canvas")?.dyn_into()?;
        c.set_width(video.video_width());
        c.set_height(video.video_height());
        let g: web_sys::CanvasRenderingContext2d = c.get_context("2d")?.ok_or("2d")?.dyn_into()?;
        // wie angezeigt: 180° = Spiegeln in X und Y, dazu ggf. noch in X spiegeln
        let (w, h) = (c.width() as f64, c.height() as f64);
        let (rot, mir) = (get("rot180").is_truthy(), get("mirror").is_truthy());
        g.translate(w / 2.0, h / 2.0)?;
        g.scale(
            if rot { -1.0 } else { 1.0 } * if mir { -1.0 } else { 1.0 },
            if rot { -1.0 } else { 1.0 },
        )?;
        g.draw_image_with_html_video_element(&video, -w / 2.0, -h / 2.0)?;
        let blob = JsFuture::from(Promise::new(&mut |res, rej| {
            let rej2 = rej.clone();
            let cb = Closure::once_into_js(move |b: JsValue| {
                if b.is_null() || b.is_undefined() {
                    let _ = rej2.call1(&JsValue::NULL, &js_sys::Error::new("png"));
                } else {
                    let _ = res.call1(&JsValue::NULL, &b);
                }
            });
            if let Err(e) = c.to_blob_with_type(cb.unchecked_ref::<Function>(), "image/png") {
                let _ = rej.call1(&JsValue::NULL, &e);
            }
        }))
        .await?;
        let buf = JsFuture::from(blob.dyn_into::<web_sys::Blob>()?.array_buffer()).await?;
        save_bytes(
            Uint8Array::new(&buf),
            format!("cnc-craft-foto-{}.png", stamp()),
            "png",
            t("cam.photo"),
        )
        .await
    };
    if let Err(e) = run.await {
        log(&format!("{} {}", t("log.error"), js_str(&e)));
    }
}

/// erste Videoart, die das Fenster aufnehmen kann ("" = Standard)
fn rec_mime() -> String {
    let mr = Reflect::get(&js_sys::global(), &"MediaRecorder".into()).unwrap_or(JsValue::UNDEFINED);
    if mr.is_undefined() || mr.is_null() {
        return String::new();
    }
    let Ok(f) = Reflect::get(&mr, &"isTypeSupported".into())
        .and_then(|f| f.dyn_into::<Function>().map_err(JsValue::from))
    else {
        return String::new();
    };
    for m in [
        "video/mp4;codecs=avc1",
        "video/mp4",
        "video/webm;codecs=vp9",
        "video/webm;codecs=vp8",
        "video/webm",
    ] {
        match f.call1(&mr, &m.into()) {
            Ok(v) if v.is_truthy() => return m.to_string(),
            Ok(_) => {}
            Err(_) => return String::new(),
        }
    }
    String::new()
}

fn start_recording() {
    let Some(stream) = eng(|e| {
        if e.recorder.is_some() {
            None
        } else {
            e.stream.clone()
        }
    })
    .flatten() else {
        return;
    };
    let mime = rec_mime();
    let r = if mime.is_empty() {
        web_sys::MediaRecorder::new_with_media_stream(&stream)
    } else {
        let o = web_sys::MediaRecorderOptions::new();
        o.set_mime_type(&mime);
        web_sys::MediaRecorder::new_with_media_stream_and_media_recorder_options(&stream, &o)
    };
    let r = match r {
        Ok(r) => r,
        Err(e) => {
            log(&tv("cam.recFailed", &[("e", js_str(&e))]));
            return;
        }
    };
    CHUNKS.with(|c| c.borrow_mut().clear());
    let data = Closure::<dyn FnMut(web_sys::BlobEvent)>::new(|ev: web_sys::BlobEvent| {
        if let Some(d) = ev.data() {
            if d.size() > 0.0 {
                CHUNKS.with(|c| c.borrow_mut().push(d));
            }
        }
    });
    r.set_ondataavailable(Some(data.as_ref().unchecked_ref()));
    let _ = r.start_with_time_slice(1000);
    let timer = interval(500, sync_rec);
    eng(|e| {
        e.recorder = Some(r);
        e.rec_data = Some(data);
        e.rec_start = js_sys::Date::now();
        e.rec_timer = timer;
    });
    log(&t("cam.recStarted"));
    sync_window();
}

/// Aufnahme beenden; keep = Datei speichern
fn stop_recording(keep: bool) {
    let Some((r, data, timer)) = eng(|e| {
        e.recorder
            .take()
            .map(|r| (r, e.rec_data.take(), e.rec_timer.take()))
    })
    .flatten() else {
        return;
    };
    clear_timer(timer);
    let ty = match r.mime_type() {
        m if m.is_empty() => "video/webm".to_string(),
        m => m,
    };
    let onstop = Closure::once_into_js(move || {
        drop(data); // die letzten Stücke kamen vor „stop“
        let chunks = CHUNKS.with(|c| c.borrow().clone());
        if !keep || chunks.is_empty() {
            return;
        }
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(&ty);
        let Ok(blob) = web_sys::Blob::new_with_blob_sequence_and_options(
            &chunks.iter().collect::<Array>(),
            &opts,
        ) else {
            return;
        };
        CHUNKS.with(|c| c.borrow_mut().clear());
        let ext = if ty.contains("mp4") { "mp4" } else { "webm" };
        spawn_local(async move {
            let run = async {
                let buf = JsFuture::from(blob.array_buffer()).await?;
                save_bytes(
                    Uint8Array::new(&buf),
                    format!("cnc-craft-video-{}.{ext}", stamp()),
                    ext,
                    t("cam.video"),
                )
                .await
            };
            if let Err(e) = run.await {
                log(&format!("{} {}", t("log.error"), js_str(&e)));
            }
        });
    });
    r.set_onstop(Some(onstop.unchecked_ref()));
    let _ = r.stop(); // schon gestoppt: egal
    sync_window();
}

fn sync_rec() {
    let secs = eng(|e| {
        e.recorder
            .as_ref()
            .map(|_| ((js_sys::Date::now() - e.rec_start) / 1000.0).floor())
    })
    .flatten();
    camw::camera_window_rec(secs.unwrap_or(-1.0));
}

// ---------------------------------------------------------------------
// Fenster
// ---------------------------------------------------------------------

pub(crate) fn calib_text() -> String {
    let c = get("calib");
    if !c.is_truthy() {
        return t("cam.notAligned");
    }
    let d = js_sys::Date::new(&Reflect::get(&c, &"date".into()).unwrap_or(JsValue::UNDEFINED));
    let s = Reflect::get(&d, &"toLocaleDateString".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call0(&d).ok())
        .map(|s| js_str(&s))
        .unwrap_or_default();
    tv("cam.aligned", &[("d", s)])
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn fill_sources() {
    let Some(sel) = document().get_element_by_id("cam-src") else {
        return;
    };
    let cams = list_cameras().await;
    let mut h = format!(r#"<option value="">{}</option>"#, esc(&t("cam.choose")));
    for (i, (id, label)) in cams.iter().enumerate() {
        let label = if label.is_truthy() {
            js_str(label)
        } else {
            tv("cam.cameraN", &[("n", (i + 1).to_string())])
        };
        h.push_str(&format!(
            r#"<option value="dev:{}">🎥 {}</option>"#,
            esc(&js_str(id)),
            esc(&label)
        ));
    }
    h.push_str(&format!(
        r#"<option value="ip">🌐 {}</option>"#,
        esc(&t("cam.ipCam"))
    ));
    sel.set_inner_html(&h);
    let want = if src_is("ip") {
        "ip".to_string()
    } else if src_is("device") {
        format!("dev:{}", js_str(&get("deviceId")))
    } else {
        String::new()
    };
    let _ = Reflect::set(&sel, &"value".into(), &want.into());
    let now = Reflect::get(&sel, &"value".into())
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    if src_is("device") && now.is_empty() {
        if let Some((id, _)) = cams.first() {
            let _ = Reflect::set(&sel, &"value".into(), &format!("dev:{}", js_str(id)).into());
        }
    }
}

/// Bild im Fenster entfernen (und seine Ereignisse lösen), Neuladen der IP-Kamera anhalten
fn clear_view(scope: &web_sys::Element) {
    clear_timer(eng(|e| e.ip_refresh.take()).flatten());
    if let Ok(list) = scope.query_selector_all("video, img") {
        for i in 0..list.length() {
            if let Some(n) = list
                .item(i)
                .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
            {
                n.remove();
            }
        }
    }
    if let Some((el, _cbs)) = eng(|e| e.view.take()).flatten() {
        for k in ["onload", "onerror", "onloadedmetadata"] {
            let _ = Reflect::set(&el, &k.into(), &JsValue::NULL);
        }
    }
}

/// Anzeige im Fenster passend zur Quelle
fn show_view() {
    let Some(bx) = document().get_element_by_id("cam-view") else {
        return;
    };
    clear_view(&bx);
    let tf = format!(
        "{}{}",
        if get("rot180").is_truthy() {
            "rotate(180deg) "
        } else {
            ""
        },
        if get("mirror").is_truthy() {
            "scaleX(-1)"
        } else {
            ""
        }
    )
    .trim()
    .to_string();
    let stream = eng(|e| e.stream.clone()).flatten();
    let url = get("url");
    if let (true, Some(stream)) = (src_is("device"), stream.clone()) {
        let Ok(v) = document().create_element("video").and_then(|v| {
            v.dyn_into::<web_sys::HtmlVideoElement>()
                .map_err(JsValue::from)
        }) else {
            return;
        };
        v.set_muted(true);
        let _ = Reflect::set(&v, &"playsInline".into(), &true.into());
        v.set_autoplay(true);
        v.set_src_object(Some(&stream));
        let _ = v.style().set_property("transform", &tf);
        let meta = Closure::<dyn FnMut()>::new(|| zero("position"));
        v.set_onloadedmetadata(Some(meta.as_ref().unchecked_ref()));
        let _ = bx.prepend_with_node_1(&v);
        if let Ok(p) = v.play() {
            spawn_local(async move {
                let _ = JsFuture::from(p).await; // Fehler egal
            });
        }
        camw::camera_window_empty(false, None);
        eng(|e| e.view = Some((v.into(), vec![meta])));
    } else if src_is("ip") && url.is_truthy() {
        let Ok(img) = document().create_element("img").and_then(|v| {
            v.dyn_into::<web_sys::HtmlImageElement>()
                .map_err(JsValue::from)
        }) else {
            return;
        };
        let url = url_now();
        let _ = img.style().set_property("transform", &tf);
        img.set_alt("");
        let err = Closure::<dyn FnMut()>::new(|| {
            camw::camera_window_empty(true, Some(t("cam.ipNoView")))
        });
        let load = Closure::<dyn FnMut()>::new(|| {
            camw::camera_window_empty(false, None);
            zero("position");
        });
        img.set_onerror(Some(err.as_ref().unchecked_ref()));
        img.set_onload(Some(load.as_ref().unchecked_ref()));
        img.set_src(&url);
        if !crate::camcalc::is_stream_url(&url) {
            // Einzelbild-Adresse: regelmäßig neu laden
            let (i2, u2) = (img.clone(), url.clone());
            let timer = interval(700, move || {
                let sep = if u2.contains('?') { "&" } else { "?" };
                i2.set_src(&format!(
                    "{u2}{sep}_t={}",
                    crate::jsmath::js_num(js_sys::Date::now())
                ));
            });
            eng(|e| e.ip_refresh = timer);
        }
        let _ = bx.prepend_with_node_1(&img);
        eng(|e| e.view = Some((img.into(), vec![err, load])));
    } else {
        camw::camera_window_empty(true, Some(t("cam.pickSource")));
    }
    zero("position");
}

async fn select_source(val: String) {
    overlay("stop");
    if val == "ip" {
        stop_stream();
        set("source", &"ip".into());
        save_cam();
        sync_window();
        show_view();
        status(
            if get("url").is_truthy() {
                calib_text()
            } else {
                t("cam.ipHint")
            },
            false,
        );
    } else if let Some(id) = val.strip_prefix("dev:") {
        set("source", &"device".into());
        sync_window();
        status(t("cam.starting"), false);
        match start_device(id.to_string()).await {
            Ok(()) => {
                save_cam();
                show_view();
                status(calib_text(), false);
                // nach der Erlaubnis kennt der Browser die Namen der Kameras
                spawn_local(fill_sources());
            }
            Err(e) => {
                stop_stream();
                show_view();
                status(cam_error(&e), true);
            }
        }
    } else {
        stop_stream();
        set("source", &"".into());
        save_cam();
        sync_window();
        show_view();
        status(t("cam.pickSource"), false);
    }
    if get("overlay").is_truthy() {
        overlay("start");
    }
    sync_window();
}

/// Knöpfe und Anzeigen an den Zustand anpassen (welche gehen, rechnet src-wasm/camwin.rs)
fn sync_window() {
    let Some(root) = camw::root_el() else { return };
    let c = cam();
    let mut s = serde_json::Map::new();
    for k in [
        "rot180", "mirror", "overlay", "xh", "live", "opacity", "source", "url",
    ] {
        if let Some(v) = crate::jsval::field(&c, k) {
            s.insert(k.into(), v);
        }
    }
    s.insert("stream".into(), has_stream().into());
    s.insert("rec".into(), recording().into());
    camw::sync_view(&serde_json::Value::Object(s));
    if let Some(b) = document().get_element_by_id("camera-btn") {
        let _ = b.class_list().toggle_with_force("active", !hidden(&root));
    }
    sync_rec();
    zero("sync");
}

fn place() {
    camw::camera_window_place(get("win"));
}

fn apply_url(v: JsValue) {
    set("url", &v);
    save_cam();
    show_view();
    status(
        if get("url").is_truthy() {
            calib_text()
        } else {
            t("cam.ipHint")
        },
        false,
    );
    sync_window();
    if get("overlay").is_truthy() {
        overlay("start");
    }
}

fn flip(k: &str) {
    set(k, &(!get(k).is_truthy()).into());
    save_cam();
    show_view();
    sync_window();
    if get("overlay").is_truthy() {
        overlay("render");
    }
}

/// Klicks aus dem Fenster (camw.rs)
fn on_act(name: String, v: JsValue) {
    match name.as_str() {
        "close" => close(),
        "src" => spawn_local(select_source(v.as_string().unwrap_or_default())),
        "url" => apply_url(v),
        "photo" => spawn_local(take_photo()),
        "rec" => {
            if recording() {
                stop_recording(true)
            } else {
                start_recording()
            }
        }
        "rot" => flip("rot180"),
        "mir" => flip("mirror"),
        "ovl" => overlay("toggle"),
        "align" => {
            crate::camalign::open();
        }
        "mat" => {
            crate::matw::open();
        }
        "opacity" => {
            set("opacity", &v);
            overlay("opacity");
            save_cam();
            redraw();
        }
        "live" => {
            set("live", &(!get("live").is_truthy()).into());
            save_cam();
            sync_window();
            overlay(if get("live").is_truthy() {
                "start"
            } else {
                "stop"
            });
        }
        "refresh" => overlay("render"),
        "win" => {
            set("win", &v);
            save_cam();
        }
        _ => {}
    }
}

fn build() -> Result<(), JsValue> {
    let html = host_call("html", &[])?;
    let (zero_html, xh_html) = (
        js_str(&Reflect::get(&html, &0.into())?),
        js_str(&Reflect::get(&html, &1.into())?),
    );
    let (texts, act) = eng(|e| {
        (
            e.tx_json.clone(),
            e.act.as_ref().map(|a| a.as_ref().clone()),
        )
    })
    .ok_or("camera_init")?;
    let host = obj(&[("act", act.unwrap_or(JsValue::UNDEFINED))]);
    camw::open_camera_window(&texts, get("url"), zero_html, xh_html, host.into())?;
    zero("wire");
    Ok(())
}

async fn open() {
    if camw::root_el().is_none() && build().is_err() {
        return;
    }
    let Some(root) = camw::root_el() else { return };
    let _ = root.style().set_property("display", "");
    place();
    fill_sources().await;
    let sel = document()
        .get_element_by_id("cam-src")
        .and_then(|s| Reflect::get(&s, &"value".into()).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    if src_is("ip") {
        show_view();
        status(
            if get("url").is_truthy() {
                calib_text()
            } else {
                t("cam.ipHint")
            },
            false,
        );
    } else if src_is("device") && !has_stream() && !sel.is_empty() {
        select_source(sel).await;
    } else {
        show_view();
        status(
            if has_stream() {
                calib_text()
            } else {
                t("cam.pickSource")
            },
            false,
        );
    }
    sync_window();
}

/// Fenster zu. Läuft die Überlagerung, bleibt die Kamera an (Bild auf der Arbeitsfläche).
fn close() {
    let Some(root) = camw::root_el() else { return };
    if recording() {
        stop_recording(true);
    }
    let _ = root.style().set_property("display", "none");
    zero("stopAdjust");
    clear_view(&root);
    if !get("overlay").is_truthy() {
        stop_stream();
    }
    sync_window();
}

// ---------------------------------------------------------------------
// Bild auf der Arbeitsfläche
// ---------------------------------------------------------------------

/// Bild der Quelle (für Überlagerung und Standbild)
#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) src: JsValue,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// Number(v) wie in JavaScript
pub(crate) fn jnum(v: &JsValue) -> f64 {
    if let Some(n) = v.as_f64() {
        return n;
    }
    Reflect::get(&js_sys::global(), &"Number".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|n| n.as_f64())
        .unwrap_or(f64::NAN)
}
pub(crate) fn field(o: &JsValue, k: &str) -> JsValue {
    if o.is_object() {
        Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
    } else {
        JsValue::UNDEFINED
    }
}
fn underlay_set(k: &str, v: &JsValue) {
    let u = field(
        &eng(|e| e.host.clone()).unwrap_or(JsValue::UNDEFINED),
        "underlay",
    );
    if u.is_object() {
        let _ = Reflect::set(&u, &k.into(), v);
    }
}

/// Fehlertext der IP-Kamera
fn ip_err(e: &JsValue) -> String {
    let m = js_str(e);
    let k = format!("cam.ipErr.{m}");
    let s = t(&k);
    if s != k {
        s
    } else {
        m
    }
}

/// Aktuelles Bild der Quelle. None = noch keins
async fn current_frame() -> Option<Frame> {
    if src_is("device") {
        let v = camera_video();
        if v.is_null() {
            return None;
        }
        let v: web_sys::HtmlVideoElement = v.unchecked_into();
        let (w, h) = (v.video_width() as f64, v.video_height() as f64);
        return Some(Frame {
            src: v.into(),
            w,
            h,
        });
    }
    if src_is("ip") && get("url").is_truthy() {
        let run = async {
            let p: Promise = host_call("snapshot", &[url_now().into()])?.dyn_into()?;
            let buf = JsFuture::from(p).await?;
            let opts = web_sys::BlobPropertyBag::new();
            opts.set_type("image/jpeg");
            let blob = web_sys::Blob::new_with_buffer_source_sequence_and_options(
                &Array::of1(&buf),
                &opts,
            )?;
            let cib: Function =
                Reflect::get(&js_sys::global(), &"createImageBitmap".into())?.dyn_into()?;
            let bmp =
                JsFuture::from(cib.call1(&JsValue::NULL, &blob)?.dyn_into::<Promise>()?).await?;
            let (w, h) = (jnum(&field(&bmp, "width")), jnum(&field(&bmp, "height")));
            Ok::<_, JsValue>(Frame { src: bmp, w, h })
        };
        return match run.await {
            Ok(f) => Some(f),
            Err(e) => {
                status(tv("cam.err.ip", &[("e", ip_err(&e))]), true);
                None
            }
        };
    }
    None
}

/// Standbild (eigene Kopie, ändert sich nicht mehr) – für Ausrichten und Material
pub(crate) async fn grab_still() -> Option<Frame> {
    let f = current_frame().await?;
    if let Some(v) = f.src.dyn_ref::<web_sys::HtmlVideoElement>() {
        let c: web_sys::HtmlCanvasElement =
            document().create_element("canvas").ok()?.dyn_into().ok()?;
        c.set_width(f.w as u32);
        c.set_height(f.h as u32);
        let g: web_sys::CanvasRenderingContext2d = c.get_context("2d").ok()??.dyn_into().ok()?;
        let _ = g.draw_image_with_html_video_element(v, 0.0, 0.0);
        return Some(Frame {
            src: c.into(),
            w: f.w,
            h: f.h,
        });
    }
    Some(f)
}

/// Bettgröße aus den Feldern (wie angezeigt, in mm)
pub(crate) fn bed_size() -> (f64, f64) {
    let one = |id: &str| {
        let v = document()
            .get_element_by_id(id)
            .and_then(|e| Reflect::get(&e, &"value".into()).ok())
            .map(|v| js_str(&v))
            .unwrap_or_default();
        let n = js_sys::parse_float(&v);
        if n != 0.0 && !n.is_nan() {
            n
        } else {
            300.0
        }
    };
    (one("bed-w"), one("bed-h"))
}

fn warper() -> Option<std::rc::Rc<crate::camwarp::Warper>> {
    if let Some(w) = eng(|e| e.warper.clone()).flatten() {
        return Some(w);
    }
    let w = std::rc::Rc::new(crate::camwarp::Warper::new().ok()?);
    eng(|e| e.warper = Some(w.clone()));
    Some(w)
}

/// Ein Bild entzerrt auf das Bett rechnen und anzeigen
async fn render_overlay(frame: Option<Frame>) -> bool {
    let c = get("calib");
    if !c.is_truthy() {
        return false;
    }
    let f = match frame {
        Some(f) => f,
        None => match current_frame().await {
            Some(f) => f,
            None => return false,
        },
    };
    // anderes Bildformat als beim Ausrichten (andere Kamera/Auflösung) -> passt nicht mehr
    let (sw, sh) = (jnum(&field(&c, "srcW")), jnum(&field(&c, "srcH")));
    if (f.w / f.h - sw / sh).abs() > 0.02 {
        status(t("cam.formatChanged"), true);
        return false;
    }
    let (bw, bh) = bed_size();
    let long = 1400.0;
    let round = crate::jsmath::js_round;
    let out_w = if bw >= bh {
        long
    } else {
        (64f64).max(round(long * bw / bh))
    };
    let out_h = if bw >= bh {
        (64f64).max(round(long * bh / bw))
    } else {
        long
    };
    let hv = field(&c, "H");
    let h = if hv.is_truthy() {
        let mut m = [0.0; 9];
        for (i, x) in m.iter_mut().enumerate() {
            *x = jnum(&Reflect::get(&hv, &(i as u32).into()).unwrap_or(JsValue::UNDEFINED));
        }
        Some(m)
    } else {
        None
    };
    let o = crate::camwarp::WarpOptions {
        bed: true,
        k1: jnum(&field(&c, "k1")),
        rot180: get("rot180").is_truthy(),
        mirror: get("mirror").is_truthy(),
        h,
        bed_w: bw,
        bed_h: bh,
        out_w: out_w as u32,
        out_h: out_h as u32,
    };
    let Some(w) = warper() else { return false };
    if !w.render(&f.src, f.w, f.h, &o) {
        return false;
    }
    underlay_set("image", &w.canvas);
    redraw();
    true
}

fn stop_overlay_loop() {
    if let Some(id) = eng(|e| e.overlay_timer.take()).flatten() {
        window().clear_timeout_with_handle(id);
    }
}

fn start_overlay_loop() {
    stop_overlay_loop();
    if !get("overlay").is_truthy() || !get("calib").is_truthy() {
        return;
    }
    spawn_local(overlay_tick());
}

async fn overlay_tick() {
    eng(|e| e.overlay_timer = None);
    if !get("overlay").is_truthy() {
        return;
    }
    render_overlay(None).await;
    if get("overlay").is_truthy() && get("live").is_truthy() {
        let ms = if src_is("ip") { 900 } else { 120 };
        let cb = Closure::once_into_js(|| spawn_local(overlay_tick()));
        if let Ok(id) =
            window().set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms)
        {
            eng(|e| e.overlay_timer = Some(id));
        }
    }
}

pub(crate) fn set_overlay(on: bool) {
    if on && !get("calib").is_truthy() {
        log(&t("cam.needAlign"));
        crate::camalign::open();
        return;
    }
    set("overlay", &on.into());
    underlay_set("on", &on.into());
    underlay_set("opacity", &get("opacity"));
    save_cam();
    if on {
        start_overlay_loop();
    } else {
        stop_overlay_loop();
        redraw();
    }
    sync_window();
}

fn frame_obj(f: Option<Frame>) -> JsValue {
    match f {
        Some(f) => obj(&[("src", f.src), ("w", f.w.into()), ("h", f.h.into())]).into(),
        None => JsValue::NULL,
    }
}

// ---------------------------------------------------------------------
// Aufrufe aus dem Programm (src/camera/camera.ts)
// ---------------------------------------------------------------------

/// Einmal beim ersten Gebrauch: cam = Einstellungs-Objekt, texts = JSON der Texte, host = Rückrufe des Programms
#[wasm_bindgen]
pub fn camera_init(cam: JsValue, texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    if eng(|e| {
        e.cam = cam.clone();
        e.host = host.clone();
        e.tx = tx;
        e.tx_json = texts.to_string();
    })
    .is_some()
    {
        return Ok(());
    }
    let act = Closure::<dyn FnMut(JsValue, JsValue)>::new(|n: JsValue, v: JsValue| {
        on_act(n.as_string().unwrap_or_default(), v)
    });
    ENG.with(|e| {
        *e.borrow_mut() = Some(Eng {
            cam,
            host,
            tx,
            tx_json: texts.to_string(),
            stream: None,
            video: None,
            recorder: None,
            rec_data: None,
            rec_start: 0.0,
            rec_timer: None,
            ip_refresh: None,
            view: None,
            act: Some(act),
            overlay_timer: None,
            warper: None,
        })
    });
    Ok(())
}

/// Knopf 📷: offen → zu, sonst öffnen
#[wasm_bindgen]
pub fn camera_toggle() {
    match camw::root_el() {
        Some(r) if !hidden(&r) => close(),
        _ => spawn_local(open()),
    }
}

/// Fenster öffnen (oder nach vorne holen)
#[wasm_bindgen]
pub fn camera_open() {
    spawn_local(open());
}

/// Zustand neu zeigen (z. B. nachdem die Überlagerung an/aus ging)
#[wasm_bindgen]
pub fn camera_sync() {
    sync_window();
}

/// Programmfenster hat die Größe geändert
#[wasm_bindgen]
pub fn camera_place() {
    if camw::root_el().is_some_and(|r| !hidden(&r)) {
        place();
    }
}

/// Sprache gewechselt: Texte neu, Fenster neu aufbauen (Kamera läuft weiter)
#[wasm_bindgen]
pub fn camera_rebuild(texts: &str) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    eng(|e| {
        e.tx = tx;
        e.tx_json = texts.to_string();
    });
    let Some(root) = camw::root_el() else {
        return Ok(());
    };
    let open_now = !hidden(&root);
    camw::camera_window_drop();
    if open_now {
        spawn_local(open());
    }
    Ok(())
}

/// USB-Kamera starten (beim Start, wenn das Bild auf der Arbeitsfläche beim letzten Mal an war)
#[wasm_bindgen]
pub fn camera_start_device(id: String) -> Promise {
    wasm_bindgen_futures::future_to_promise(async move {
        start_device(id).await.map(|_| JsValue::UNDEFINED)
    })
}

/// Aktuelles Bild der USB-Kamera (verstecktes Video) für Überlagerung und Ausrichten; null = noch keins
#[wasm_bindgen]
pub fn camera_video() -> JsValue {
    eng(|e| match (&e.video, &e.stream) {
        (Some(v), Some(_)) if v.ready_state() >= 2 && v.video_width() > 0 => {
            JsValue::from(v.clone())
        }
        _ => JsValue::NULL,
    })
    .unwrap_or(JsValue::NULL)
}

/// Gibt es ein Bild? (USB: Kamera läuft, IP: Adresse da)
#[wasm_bindgen]
pub fn camera_has_source() -> bool {
    if src_is("device") {
        has_stream()
    } else {
        src_is("ip") && get("url").is_truthy()
    }
}

/// Bild auf der Arbeitsfläche an/aus (Knopf, nach dem Ausrichten)
#[wasm_bindgen]
pub fn camera_set_overlay(on: bool) {
    set_overlay(on);
}

/// Bild auf der Arbeitsfläche: "start", "stop", "render" (z. B. Bettgröße geändert)
#[wasm_bindgen]
pub fn camera_overlay(cmd: &str) {
    overlay(cmd);
}

/// Standbild {src, w, h} oder null – für Ausrichten und Material
#[wasm_bindgen]
pub fn camera_grab_still() -> Promise {
    wasm_bindgen_futures::future_to_promise(async { Ok(frame_obj(grab_still().await)) })
}

/// Beim Start: war das Bild auf der Arbeitsfläche beim letzten Mal an, Kamera wieder starten (USB still versuchen)
#[wasm_bindgen]
pub fn camera_restore() {
    if !get("overlay").is_truthy() || !get("calib").is_truthy() {
        return;
    }
    underlay_set("on", &true.into());
    if src_is("device") {
        let id = js_str(&get("deviceId"));
        spawn_local(async move {
            if start_device(id).await.is_ok() {
                start_overlay_loop();
            } else {
                underlay_set("on", &false.into());
                set("overlay", &false.into());
                save_cam();
            }
        });
    } else if src_is("ip") {
        start_overlay_loop();
    }
}
