//! USB-SUCHE: ABLAUF IN RUST – vorher src/ui/portScanDialog.ts.
//!
//! Sucht GRBL-Steuerungen an den USB-Ports. Startet erst nach dem Klick im Fenster (mit Hinweis): das Öffnen eines
//! Ports setzt viele Boards zurück. Schließen während der Suche bricht sie ab. Portnamen kommen vom Gerät und gehen nur
//! als Text ins Fenster (port.rs zeichnet es).
use crate::edcmd::{go, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1};
use js_sys::{Array, Object, Promise, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}

struct Ps {
    g: G,
    bauds: JsValue,
    log: JsValue,
    use_f: JsValue,
    running: Cell<bool>,
    hits: Array,
    unlisten: RefCell<Vec<JsValue>>,
    cb: RefCell<JsValue>,
}
impl Ps {
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(&m)?.into()], "cb").map(|_| ())
    }
    fn status(&self, text: JsValue) -> R<()> {
        self.tell(obj(&[("status", text)]))
    }
    fn running_out(&self, on: bool) -> R<()> {
        self.tell(obj(&[("running", on.into())]))
    }
    /// `void portScanCancel().catch(() => {})`
    fn cancel_scan(&self) -> R<()> {
        let p = self.g.c("portScanCancel", &[])?;
        mc(&p, "catch", &[Closure::<dyn Fn(JsValue)>::new(|_| {}).into_js_value()])?;
        Ok(())
    }
    fn stop_listening(&self) -> R<()> {
        let list: Vec<JsValue> = self.unlisten.borrow_mut().drain(..).collect();
        for u in list {
            fcall(&u, &JsValue::UNDEFINED, &[], "unlisten")?;
        }
        Ok(())
    }
    fn close(&self) -> R<()> {
        if self.running.get() {
            self.cancel_scan()?;
        }
        self.stop_listening()?;
        crate::port::close_port_scan();
        Ok(())
    }
    fn add_hit(&self, h: JsValue) -> R<()> {
        self.hits.push(&h);
        let fw = get(&h, "firmware");
        let text = format!(
            "{} · {} Baud{}",
            jstr(&pget(&h, "port")?),
            jstr(&get(&h, "baud")),
            if fw.is_truthy() { format!(" · {}", jstr(&fw)) } else { String::new() }
        );
        self.tell(obj(&[("hit", text.into())]))
    }
}

fn start(ps: Rc<Ps>) -> JsValue {
    go(async move {
        let g = &ps.g;
        ps.running.set(true);
        ps.running_out(true)?;
        ps.hits.set_length(0);
        ps.tell(obj(&[("clear", true.into())]))?;
        ps.status(g.t("usb.searching")?)?;
        let res: R<JsValue> = async {
            let p1 = ps.clone();
            let on_scan = fr1(move |e| {
                let p = pget(&e, "payload")?;
                let idx = get(&p, "index");
                let i: JsValue = match idx.as_f64() {
                    Some(x) => (x + 1.0).into(),
                    None => format!("{}1", jstr(&idx)).into(),
                };
                let k = if get(&p, "skipped").is_truthy() { "usb.skip" } else { "usb.trying" };
                p1.status(p1.g.tw(k, &[("port", get(&p, "port")), ("i", i), ("n", get(&p, "total"))])?)?;
                Ok(JsValue::UNDEFINED)
            });
            let u = aw(g.c("listen", &["port-scan".into(), on_scan])?).await?;
            ps.unlisten.borrow_mut().push(u);
            let p2 = ps.clone();
            let on_found = fr1(move |e| {
                p2.add_hit(pget(&e, "payload")?)?;
                Ok(JsValue::UNDEFINED)
            });
            let u = aw(g.c("listen", &["port-scan-found".into(), on_found])?).await?;
            ps.unlisten.borrow_mut().push(u);
            let found = aw(g.c("portScan", &[ps.bauds.clone()])?).await?;
            let n = pget(&found, "length")?;
            if n.is_truthy() {
                g.tw("usb.foundN", &[("n", n)])
            } else {
                g.t("usb.none")
            }
        }
        .await;
        let text = match res {
            Ok(t) => t,
            Err(e) => {
                let es = jstr(&e);
                let k = format!("usb.err.{es}");
                let tk = g.t(&k)?;
                if tk != JsValue::from(k.as_str()) {
                    g.t(&k)?
                } else {
                    g.tw("usb.failed", &[("e", es.into())])?
                }
            }
        };
        ps.status(text.clone())?;
        fcall(&ps.log, &JsValue::NULL, &[text], "log")?;
        ps.running.set(false);
        ps.stop_listening()?;
        ps.running_out(false)
    })
}

/// Fenster öffnen; gesucht wird erst nach dem Klick auf „Suchen“
#[wasm_bindgen]
pub fn port_scan_open(host: JsValue, bauds: JsValue, log: JsValue, use_f: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    if let Some(e) = web_sys::window().unwrap().document().unwrap().get_element_by_id("usb-find-overlay") {
        e.remove();
    }
    let texts: JsValue = Object::new().into();
    for k in items(&g.c("keysWithPrefix", &["usb.".into()])?)?.iter() {
        let v = g.c("t", &[k.clone()])?;
        let _ = Reflect::set(&texts, &k, &v);
    }
    let ps = Rc::new(Ps {
        g,
        bauds,
        log,
        use_f,
        running: Cell::new(false),
        hits: Array::new(),
        unlisten: RefCell::new(vec![]),
        cb: RefCell::new(JsValue::NULL),
    });
    let p = ps.clone();
    let bind = fr1(move |f| {
        *p.cb.borrow_mut() = f;
        Ok(JsValue::UNDEFINED)
    });
    let p = ps.clone();
    let start_f = fr0(move || {
        start(p.clone());
        Ok(JsValue::UNDEFINED)
    });
    let p = ps.clone();
    let use_hit = fr1(move |i| {
        let h = Reflect::get(&p.hits, &i).unwrap_or(JsValue::UNDEFINED);
        if p.running.get() || !h.is_truthy() {
            return Ok(JsValue::UNDEFINED);
        }
        p.close()?;
        fcall(&p.use_f, &JsValue::NULL, &[h], "use")?;
        Ok(JsValue::UNDEFINED)
    });
    let p = ps.clone();
    let cancel = fr0(move || {
        if p.running.get() {
            p.cancel_scan()?;
        } else {
            p.close()?;
        }
        Ok(JsValue::UNDEFINED)
    });
    let p = ps.clone();
    let close = fr0(move || {
        p.close()?;
        Ok(JsValue::UNDEFINED)
    });
    let host = obj(&[("bind", bind), ("start", start_f), ("use", use_hit), ("cancel", cancel), ("close", close)]);
    crate::port::open_port_scan(&stringify(&texts)?, host)
}
