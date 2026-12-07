//! BRÜCKE ZUR RUST-ZEICHNUNG DES ENTWURFS IN 3D – vorher die Klasse Design3dRust in src/editor/design3dRust.ts.
//!
//! d3.rs zeichnet und rechnet Bett, Rohteil-Block, Wände, Backen und Werkzeug-Reihe selbst. Hier werden fertige Netze
//! (Fräsergebnis, 3D-Körper) gepackt (je Ecke 8 Werte: Lage, Normale, Bild) und ihre Bilder und Material-Kacheln je
//! einmal hochgeladen; was keine Ebene mehr braucht, wird freigegeben. Nur Anzeige.
use crate::d3::Design3d;
use crate::edcmd::{jnum, jstr};
use crate::fixw::get;
use crate::gglue::*;
use js_sys::{Array, Float32Array, Object, Reflect, Uint32Array, WeakMap, JSON};
use std::cell::Cell;
use std::collections::HashSet;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

thread_local! {
    /// Schlüssel je Bild (über alle Ansichten, wie vorher)
    static TEX_KEYS: WeakMap = WeakMap::new();
    static NEXT_KEY: Cell<u32> = const { Cell::new(1) };
}

#[wasm_bindgen]
pub struct D3Rs {
    r: Option<Design3d>,
    ok: bool,
    /// Bilder je Ebene (zum Freigeben, was keine Ebene mehr braucht)
    used: Vec<(String, Vec<u32>)>,
    sent: Vec<u32>,
    tiles: HashSet<u32>,
}

fn canvas(v: &JsValue) -> R<HtmlCanvasElement> {
    v.clone().dyn_into().map_err(|_| terr("not a canvas"))
}
fn f32s(v: &JsValue) -> Vec<f32> {
    match v.dyn_ref::<Float32Array>() {
        Some(a) => a.to_vec(),
        None => Float32Array::new(v).to_vec(),
    }
}
/// `a?.[i] ?? d`
fn at_or(a: &JsValue, i: u32, d: f64) -> f64 {
    if a.is_null() || a.is_undefined() {
        return d;
    }
    let v = Reflect::get(a, &i.into()).unwrap_or(JsValue::UNDEFINED);
    if v.is_null() || v.is_undefined() { d } else { jnum(&v) }
}

impl D3Rs {
    /// Material-Kachel einmal hochladen, Aussehen als Wert zurück
    fn look_of(&mut self, host: &G, look: &JsValue) -> R<JsValue> {
        let r = self.r.as_mut().ok_or_else(|| terr("gone"))?;
        let mat = pget(look, "mat")?;
        let k = jnum(&host.c("tileKey", &[mat.clone()])?) as u32;
        if !self.tiles.contains(&k) {
            r.put_tile(k, &canvas(&host.c("tileOf", &[mat])?)?)?;
            self.tiles.insert(k);
        }
        JSON::parse(&jstr(&host.c("lookJson", &[look.clone()])?))
    }
}

#[wasm_bindgen]
impl D3Rs {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> D3Rs {
        let r = match Design3d::new(canvas) {
            Ok(r) => Some(r),
            Err(e) => {
                web_sys::console::warn_2(&"Rust 3D design view not available:".into(), &e);
                None
            }
        };
        D3Rs { ok: r.is_some(), r, used: Vec::new(), sent: Vec::new(), tiles: HashSet::new() }
    }
    #[wasm_bindgen(getter)]
    pub fn ok(&self) -> bool {
        self.ok
    }
    pub fn bed(&mut self, w: f64, h: f64, t: f64, light: bool) -> Result<(), JsValue> {
        match self.r.as_mut() {
            Some(r) => r.bed(w, h, t, light),
            None => Ok(()),
        }
    }
    /// look: Material-Aussehen wie das Fräsergebnis (Kachel wird hier hochgeladen)
    pub fn block(&mut self, info: JsValue, host: JsValue) -> Result<(), JsValue> {
        if self.r.is_none() {
            return Ok(());
        }
        let l = get(&info, "look");
        let look = if l.is_truthy() { self.look_of(&G(host), &l)? } else { JsValue::UNDEFINED };
        let o = Object::assign(&Object::new(), info.unchecked_ref());
        Reflect::set(&o, &"look".into(), &look)?;
        let s = stringify(&o.into())?;
        self.r.as_mut().map_or(Ok(()), |r| r.block(&s))
    }
    pub fn walls(&mut self, info: JsValue) -> Result<(), JsValue> {
        if self.r.is_none() {
            return Ok(());
        }
        let s = stringify(&info)?;
        self.r.as_mut().map_or(Ok(()), |r| r.walls(&s))
    }

    /// Fertige Netze einer Ebene ("carve", "body")
    pub fn set(&mut self, layer: String, meshes: JsValue, host: JsValue) -> Result<(), JsValue> {
        if self.r.is_none() {
            return Ok(());
        }
        let host = G(host);
        let (mut all, mut ix): (Vec<f32>, Vec<u32>) = (Vec::new(), Vec::new());
        let (meta, mut keys) = (Array::new(), Vec::<u32>::new());
        for m in items(&meshes)?.iter() {
            let data_v = get(&m, "data");
            let n = if data_v.is_truthy() {
                jnum(&pget(&data_v, "length")?) / 8.0
            } else {
                jnum(&pget(&pget(&m, "pos")?, "length")?) / 3.0
            };
            if n == 0.0 || n.is_nan() {
                continue;
            }
            let data: Vec<f32> = if data_v.is_truthy() {
                f32s(&data_v)
            } else {
                let (pos, nrm, uv) = (pget(&m, "pos")?, pget(&m, "nrm")?, get(&m, "uv"));
                let cnt = n as u32;
                let mut d = Vec::with_capacity(cnt as usize * 8);
                for i in 0..cnt {
                    let v = [
                        at_or(&pos, i * 3, f64::NAN),
                        at_or(&pos, i * 3 + 1, f64::NAN),
                        at_or(&pos, i * 3 + 2, f64::NAN),
                        at_or(&nrm, i * 3, 0.0),
                        at_or(&nrm, i * 3 + 1, 0.0),
                        at_or(&nrm, i * 3 + 2, 1.0),
                        at_or(&uv, i * 2, 0.0),
                        at_or(&uv, i * 2 + 1, 0.0),
                    ];
                    d.extend(v.iter().map(|&x| x as f32));
                }
                d
            };
            let tex_v = get(&m, "tex");
            let mut tex = JsValue::UNDEFINED;
            if tex_v.is_truthy() {
                let key = TEX_KEYS.with(|w| {
                    let k = w.get(tex_v.unchecked_ref());
                    if k.is_undefined() {
                        let k = NEXT_KEY.with(|c| {
                            let k = c.get();
                            c.set(k + 1);
                            k
                        });
                        w.set(tex_v.unchecked_ref(), &k.into());
                        k
                    } else {
                        jnum(&k) as u32
                    }
                });
                if !self.sent.contains(&key) {
                    if let Some(r) = self.r.as_mut() {
                        r.put_texture(key, &canvas(&tex_v)?)?;
                    }
                    self.sent.push(key);
                }
                keys.push(key);
                tex = key.into();
            }
            let l = get(&m, "look");
            let look = if l.is_truthy() { self.look_of(&host, &l)? } else { JsValue::UNDEFINED };
            all.extend_from_slice(&data);
            let index = get(&m, "index");
            let ni = if index.is_truthy() {
                let v = match index.dyn_ref::<Uint32Array>() {
                    Some(a) => a.to_vec(),
                    None => Uint32Array::new(&index).to_vec(),
                };
                ix.extend_from_slice(&v);
                pget(&index, "length")?
            } else {
                0.into()
            };
            let o = Object::new();
            for (k, v) in [
                ("n", JsValue::from(n)),
                ("ni", ni),
                ("color", get(&m, "color")),
                ("alpha", get(&m, "alpha")),
                ("lines", get(&m, "lines").is_truthy().into()),
                ("flat", get(&m, "flat").is_truthy().into()),
                ("offset", get(&m, "offset")),
                ("tex", tex),
                ("look", look),
            ] {
                Reflect::set(&o, &k.into(), &v)?;
            }
            meta.push(&o);
        }
        let meta = stringify(&meta.into())?;
        if let Some(r) = self.r.as_mut() {
            r.meshes(&layer, &all, &ix, &meta)?;
        }
        match self.used.iter_mut().find(|(n, _)| *n == layer) {
            Some(e) => e.1 = keys,
            None => self.used.push((layer, keys)),
        }
        let live: HashSet<u32> = self.used.iter().flat_map(|(_, k)| k.iter().copied()).collect();
        self.sent.retain(|k| live.contains(k));
        let keep: Vec<u32> = live.into_iter().collect();
        if let Some(r) = self.r.as_mut() {
            r.keep_textures(&keep);
        }
        Ok(())
    }

    pub fn sheet(&mut self, src: HtmlCanvasElement, b: JsValue, z: f64) -> Result<(), JsValue> {
        let n = |k: &str| jnum(&get(&b, k));
        match self.r.as_mut() {
            Some(r) => r.sheet(&src, n("x0"), n("y0"), n("x1"), n("y1"), z),
            None => Ok(()),
        }
    }

    pub fn draw(&mut self, w: u32, h: u32, cam: JsValue, size: f64, bg: JsValue) {
        let c = |k: &str| jnum(&get(&cam, k));
        let b = |i: u32| at_or(&bg, i, f64::NAN) as f32;
        if let Some(r) = self.r.as_mut() {
            r.draw(w, h, c("tx"), c("ty"), c("dist"), c("yaw"), c("el"), size, b(0), b(1), b(2));
        }
    }

    pub fn destroy(&mut self) {
        if let Some(mut r) = self.r.take() {
            r.destroy();
        }
        self.ok = false;
    }
}
