//! FLÄCHENMUSTER im Probestück (Extras → „Flächenmuster“) – wie open_texture / Tex in src-ui/decoh.rs:
//! die ausgewählten geschlossenen Formen füllt deco.rs (make_texture, unverändert eingebunden) mit Linien oder Punkten;
//! eingefügt werden normale Formen in einer Gruppe (Fräse: Tiefe, Werkzeug, auf Wunsch weich ein-/austauchen).
use crate::deco::{self, Pt as DPt, Texture, TextureOpts};
use crate::jsmath::{self, to_fixed};
use crate::project::MM_TO_PX;
use crate::shapes::{self, shape_to_paths, Pt};
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, RichText};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_texture";
const MM: f64 = MM_TO_PX;
/// TEXTURE_KINDS in src/deco/texture.ts
pub const KINDS: [&str; 13] = ["lines", "cross", "diamond", "waves", "zigzag", "brick", "hex", "scales", "basket", "rays", "rings", "dots", "hammer"];
const TOOL_TYPES: [&str; 6] = ["vbit", "ball", "endmill", "bullnose", "taper", "chamfer"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub spacing: f64,
    pub angle: f64,
    pub inset: f64,
    pub depth: f64,
    pub tool: String,
    pub soft: bool,
    pub seed: f64,
}

impl Opts {
    fn json(&self) -> Value {
        json!({ "kind": self.kind, "spacing": self.spacing, "angle": self.angle, "inset": self.inset, "depth": self.depth, "tool": self.tool, "soft": self.soft, "seed": self.seed })
    }
    fn tex_in(&self) -> TextureOpts {
        TextureOpts { kind: self.kind.clone(), spacing: self.spacing, angle: self.angle, inset: self.inset, seed: self.seed }
    }
}

/// Vorgaben, darüber die gemerkten Werte gleicher Art (dialog in decoh.rs: nur gleiche Art, Zahlen nur endlich)
pub fn load(raw: Option<&str>, first_tool: &str) -> Opts {
    let mut o = json!({ "kind": "lines", "spacing": 4, "angle": 45, "inset": 2, "depth": 1, "tool": first_tool, "soft": false, "seed": 1 });
    if let Some(s) = raw.filter(|r| !r.is_empty()).and_then(|r| serde_json::from_str::<Value>(r).ok()).filter(|v| v.is_object()) {
        let keys: Vec<String> = o.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        for k in keys {
            let (Some(v), ov) = (s.get(&k), &o[&k]) else { continue };
            let same = match (v, ov) {
                (Value::Number(n), Value::Number(_)) => n.as_f64().is_some_and(f64::is_finite),
                (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => true,
                _ => false,
            };
            if same {
                o[&k] = v.clone();
            }
        }
    }
    let f = |k: &str| o[k].as_f64().unwrap_or(f64::NAN);
    let st = |k: &str| o[k].as_str().unwrap_or("").to_string();
    let mut kind = st("kind");
    if !KINDS.contains(&kind.as_str()) {
        kind = "lines".into();
    }
    Opts { kind, spacing: f("spacing"), angle: f("angle"), inset: f("inset"), depth: f("depth"), tool: st("tool"), soft: o["soft"] == true, seed: f("seed") }
}

/// Breite der Nut eines V-Stichels in dieser Tiefe (cut_width in pcbjob.rs), sonst Ø
fn cut_width(tool: &Value, depth: f64) -> f64 {
    let n = |k: &str| crate::jobtext::js_number(tool.get(k));
    match tool.get("type").and_then(Value::as_str) {
        Some("vbit" | "chamfer" | "countersink") => {
            n("diameter").min(0f64.max(n("tipDia")) + 2.0 * depth.abs() * jsmath::with_window(|| jsmath::tan(1f64.max(170f64.min(n("angle"))) * std::f64::consts::PI / 360.0)))
        }
        _ => n("diameter"),
    }
}

/// Breite der Linie in mm (Laser 0,3)
pub fn width(tool: Option<&Value>, mill: bool, depth: f64) -> f64 {
    let Some(x) = tool.filter(|_| mill) else { return 0.3 };
    let n = |k: &str| x.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    match x.get("type").and_then(Value::as_str) {
        Some("ball") => {
            let dia = n("diameter");
            2.0 * (0f64.max(depth * (dia - depth.min(dia / 2.0)))).sqrt()
        }
        Some("taper") => 0.1f64.max(n("tipDia")),
        _ => cut_width(x, depth),
    }
}

/// Konturen der Auswahl in mm (selection in decoh.rs, nur geschlossene)
pub fn loops(all: &[Value], sel: &[usize]) -> Vec<Vec<DPt>> {
    let mut out = vec![];
    for &i in sel {
        let Some(s) = all.get(i) else { continue };
        if s["type"] == "image" || shapes::truthy(s.get("keepOut")) {
            continue;
        }
        for p in shape_to_paths(s) {
            if p.pts.len() <= 1 {
                continue;
            }
            let closed = p.closed && (s["type"] == "circle" || s["type"] == "rect" || (s["type"] == "polyline" && shapes::truthy(s.get("closed"))));
            if closed {
                out.push(p.pts.iter().map(|q| DPt { x: q.x / MM, y: q.y / MM }).collect());
            }
        }
    }
    out
}

/// Formen zum Einfügen (Tex::ok)
pub fn make_shapes(tex: &Texture, o: &Opts, tool: Option<&Value>, mill: bool, seed: &mut u64) -> Vec<Value> {
    let group = format!("tex-{}", crate::edit::new_id(seed));
    let px = |p: &DPt| Pt { x: p.x * MM, y: p.y * MM };
    let mut out = vec![];
    for l in &tex.lines {
        let pts: Vec<Pt> = l.pts.iter().map(px).collect();
        out.push(crate::edit::polyline(seed, &pts, l.closed, "on-line"));
    }
    for p in &tex.dots {
        let q = px(p);
        let r = match tool.filter(|_| mill) {
            Some(t) => t.get("diameter").and_then(Value::as_f64).unwrap_or(f64::NAN) / 2.0,
            None => o.spacing * 0.15,
        };
        let mut c = crate::edit::circle(seed, q.x, q.y, r * MM);
        c["millingMode"] = json!(if mill { "drill" } else { "on-line" });
        out.push(c);
    }
    for s in out.iter_mut() {
        s["groupId"] = json!(group);
        if !mill {
            continue;
        }
        s["millingDepth"] = json!(-o.depth);
        if let Some(t) = tool {
            s["toolId"] = t["id"].clone();
        }
        if o.soft && s["type"] == "polyline" && s["closed"] != true {
            let p = s["points"].as_array().cloned().unwrap_or_default();
            let mut l = 0.0;
            for i in 1..p.len() {
                l += (p[i]["x"].as_f64().unwrap_or(0.0) - p[i - 1]["x"].as_f64().unwrap_or(0.0)).hypot(p[i]["y"].as_f64().unwrap_or(0.0) - p[i - 1]["y"].as_f64().unwrap_or(0.0));
            }
            l /= MM;
            let v: f64 = to_fixed((l / 2.0).min(o.spacing * 2.0), 2).parse().unwrap_or(f64::NAN);
            s["flute"] = json!(true);
            s["fluteOut"] = json!(v);
            s["fluteIn"] = json!(v);
            s["fluteEnd"] = json!(0);
            s["fluteStart"] = json!(0);
        }
    }
    out
}

pub struct TexWin {
    pub o: Opts,
    pub loops: Vec<Vec<DPt>>,
    pub mill: bool,
    pub tools: Vec<Value>,
    f: [String; 4],
    last: Option<(Opts, Texture)>,
    /// Zufallsquelle für 🎲
    rnd: u64,
    /// zuletzt gemerkter Text der Werte
    pub saved: String,
}

pub enum Act {
    None,
    Close,
    Insert,
}

impl TexWin {
    pub fn new(o: Opts, loops: Vec<Vec<DPt>>, mill: bool, tools: Vec<Value>) -> Self {
        let f = [o.spacing, o.angle, o.inset, o.depth].map(jsmath::js_num);
        let rnd = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        let saved = o.json().to_string();
        TexWin { o, loops, mill, tools, f, last: None, rnd, saved }
    }
    pub fn stored(&self) -> String {
        self.o.json().to_string()
    }
    pub fn tool(&self) -> Option<&Value> {
        self.tools.iter().find(|t| t["id"].as_str() == Some(self.o.tool.as_str()))
    }
    /// Muster zu den jetzigen Werten (nur neu rechnen, wenn sich etwas geändert hat)
    pub fn texture(&mut self) -> &Texture {
        let fresh = self.last.as_ref().is_none_or(|(o, _)| o.tex_in_eq(&self.o));
        if fresh {
            let t = std::thread::Builder::new().stack_size(64 << 20).spawn({
                let (l, o) = (self.loops.clone(), self.o.tex_in());
                move || deco::make_texture(&l, &o).unwrap_or_default()
            });
            let t = t.ok().and_then(|h| h.join().ok()).unwrap_or_default();
            self.last = Some((self.o.clone(), t));
        }
        &self.last.as_ref().unwrap().1
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let mut act = Act::None;
        let mut open = true;
        let w = width(self.tool(), self.mill, self.o.depth);
        crate::theme::window(tx.t("deco.texture")).id(egui::Id::unique("native-texture")).open(&mut open).collapsible(false).resizable(true).default_width(620.0).show(ctx, |ui| {
            let mut can = false;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(240.0);
                    egui::Grid::new("tex-grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label(tx.t("deco.pattern"));
                        crate::controls::combo("tex-kind").selected_text(tx.t(&format!("deco.tx.{}", self.o.kind))).show_ui(ui, |ui| {
                            for k in KINDS {
                                ui.selectable_value(&mut self.o.kind, k.to_string(), tx.t(&format!("deco.tx.{k}")));
                            }
                        });
                        ui.end_row();
                        let num = |ui: &mut egui::Ui, buf: &mut String, label: String, tip: Option<String>, lo: f64, hi: f64| -> Option<f64> {
                            let r = ui.label(label);
                            if let Some(t) = tip {
                                r.on_hover_text(t);
                            }
                            let r = ui.add(crate::theme::line(buf).desired_width(80.0));
                            let v = crate::calcnum::live(buf, &r);
                            ui.end_row();
                            v.map(|t| crate::rpanel::parse_float(&t)).filter(|v| v.is_finite() && *v >= lo && *v <= hi)
                        };
                        if let Some(v) = num(ui, &mut self.f[0], format!("{} (mm)", tx.t("deco.spacing")), None, 0.2, 200.0) {
                            self.o.spacing = v;
                        }
                        if let Some(v) = num(ui, &mut self.f[1], format!("{} (°)", tx.t("deco.angle")), None, -360.0, 360.0) {
                            self.o.angle = v;
                        }
                        if let Some(v) = num(ui, &mut self.f[2], format!("{} (mm)", tx.t("deco.inset")), Some(tx.t("deco.insetTip")), 0.0, 100.0) {
                            self.o.inset = v;
                        }
                        if self.mill {
                            ui.label(tx.t("pcb.tool"));
                            let name = |t: &Value| format!("{} · Ø{}", t["name"].as_str().unwrap_or(""), crate::jobtext::js_string(&t["diameter"]));
                            let cur = self.tool().map(name).unwrap_or_default();
                            crate::controls::combo("tex-tool").selected_text(cur).width(150.0).show_ui(ui, |ui| {
                                for t in &self.tools {
                                    let id = t["id"].as_str().unwrap_or("").to_string();
                                    ui.selectable_value(&mut self.o.tool, id, name(t));
                                }
                            });
                            ui.end_row();
                            if let Some(v) = num(ui, &mut self.f[3], format!("{} (mm)", tx.t("deco.depth")), None, 0.02, 30.0) {
                                self.o.depth = v;
                            }
                        }
                    });
                    let dots = self.o.kind == "dots" || self.o.kind == "hammer";
                    if self.mill && !(dots || self.o.kind == "rings") {
                        crate::controls::check(ui, &mut self.o.soft, tx.t("deco.soft")).on_hover_text(tx.t("deco.softTip"));
                    }
                    if self.o.kind == "hammer" && ui.button(format!("↻ {}", tx.t("deco.seed"))).clicked() {
                        // 1 + floor(random · 1e6)
                        self.rnd ^= self.rnd << 13;
                        self.rnd ^= self.rnd >> 7;
                        self.rnd ^= self.rnd << 17;
                        self.o.seed = 1.0 + (self.rnd % 1_000_000) as f64;
                    }
                });
                let (spacing, inset, mill) = (self.o.spacing, self.o.inset, self.mill);
                let loops = self.loops.clone();
                let tex = self.texture().clone();
                ui.vertical(|ui| {
                    let (r, p) = ui.allocate_painter(egui::vec2(340.0, 260.0), egui::Sense::hover());
                    draw(&p, r.rect, &loops, &tex, w);
                    let cnt = tex.lines.len() + tex.dots.len();
                    ui.label(tx.tv("deco.txInfo", &[("n", cnt.to_string())]));
                    let mut warn = vec![];
                    if tex.too_many {
                        warn.push(tx.t("deco.tooMany"));
                    }
                    if mill && inset < w / 2.0 - 1e-6 {
                        warn.push(tx.tv("deco.warnInset", &[("w", to_fixed(w / 2.0, 2))]));
                    }
                    if mill && w > spacing * 0.95 {
                        warn.push(tx.tv("deco.warnOverlap", &[("w", to_fixed(w, 2))]));
                    }
                    for m in warn {
                        ui.label(RichText::new(format!("⚠ {m}")).color(theme::WARNING));
                    }
                    can = cnt > 0 && !tex.too_many;
                });
            });
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("deco.insert")), can, |_| {});
            if c || k {
                act = if k { Act::Insert } else { Act::Close };
            }
        });
        if !open {
            act = Act::Close;
        }
        act
    }
}

trait SameTex {
    fn tex_in_eq(&self, o: &Opts) -> bool;
}
impl SameTex for Opts {
    /// true = anders (neu rechnen)
    fn tex_in_eq(&self, o: &Opts) -> bool {
        self.kind != o.kind || self.spacing != o.spacing || self.angle != o.angle || self.inset != o.inset || self.seed != o.seed
    }
}

/// Vorschau wie Tex::draw: Fläche hell, Muster dunkel
fn draw(p: &egui::Painter, r: egui::Rect, loops: &[Vec<DPt>], tex: &Texture, w: f64) {
    let all: Vec<&DPt> = loops.iter().flatten().collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in &all {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    let (cw, ch) = (r.width() as f64, r.height() as f64);
    let k = ((cw - 40.0) / (x1 - x0).max(1e-6)).min((ch - 40.0) / (y1 - y0).max(1e-6));
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let at = |q: &DPt| egui::pos2((r.min.x as f64 + cw / 2.0 + (q.x - mx) * k) as f32, (r.min.y as f64 + ch / 2.0 - (q.y - my) * k) as f32);
    p.rect_filled(r, 4, theme::BG_INPUT);
    let wood = egui::Color32::from_rgb(0xe6, 0xd2, 0xb0);
    let dark = egui::Color32::from_rgb(0x4a, 0x33, 0x20);
    for l in loops {
        let pts: Vec<egui::Pos2> = l.iter().map(at).collect();
        p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.5, wood)));
    }
    let lw = (w * k).max(1.0) as f32;
    for l in &tex.lines {
        let pts: Vec<egui::Pos2> = l.pts.iter().map(at).collect();
        p.add(if l.closed { egui::Shape::closed_line(pts, egui::Stroke::new(lw, dark)) } else { egui::Shape::line(pts, egui::Stroke::new(lw, dark)) });
    }
    for q in &tex.dots {
        p.circle_filled(at(q), (w / 2.0 * k).max(1.5) as f32, dark);
    }
}

/// Werkzeuge, die Muster fräsen können, und das erste (V-Stichel zuerst)
pub fn usable_tools(tools: &[Value]) -> (Vec<Value>, String) {
    let tl: Vec<Value> = tools.iter().filter(|t| TOOL_TYPES.contains(&t["type"].as_str().unwrap_or(""))).cloned().collect();
    let first = tl.iter().find(|t| t["type"] == "vbit").or(tl.first()).and_then(|t| t["id"].as_str()).unwrap_or("").to_string();
    (tl, first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn options_like_the_app() {
        let o = load(None, "t1");
        assert_eq!((o.kind.as_str(), o.spacing, o.angle, o.inset, o.depth, o.tool.as_str(), o.soft, o.seed), ("lines", 4.0, 45.0, 2.0, 1.0, "t1", false, 1.0));
        let o = load(Some(r#"{"kind":"nope","spacing":"7","angle":30,"soft":true,"tool":5}"#), "t1");
        assert_eq!((o.kind.as_str(), o.spacing, o.angle, o.soft, o.tool.as_str()), ("lines", 4.0, 30.0, true, "t1"));
        let back = load(Some(&TexWin::new(o.clone(), vec![], true, vec![]).stored()), "x");
        assert_eq!(back, o);
        let ball = json!({ "type": "ball", "diameter": 6 });
        assert!((width(Some(&ball), true, 1.0) - 2.0 * 5.0f64.sqrt()).abs() < 1e-12);
        assert_eq!(width(Some(&ball), false, 1.0), 0.3);
        let v = json!({ "type": "vbit", "diameter": 6, "angle": 90, "tipDia": 0.2 });
        assert!((width(Some(&v), true, 1.0) - 2.2).abs() < 1e-9);
        let (tl, first) = usable_tools(&[json!({ "id": "a", "type": "drill" }), json!({ "id": "b", "type": "endmill" }), json!({ "id": "c", "type": "vbit" })]);
        assert_eq!((tl.len(), first.as_str()), (2, "c"));
    }

    /// Fälle der App (tests/fixtures/deco-cases.json.gz, „texture“) über die eingebundene Rechnung
    #[test]
    fn texture_like_the_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/deco-cases.json.gz");
        let mut s = String::new();
        GzDecoder::new(std::fs::File::open(path).unwrap()).read_to_string(&mut s).unwrap();
        let v: Value = serde_json::from_str(&s).unwrap();
        let cases = v["textures"].as_array().cloned().unwrap_or_default();
        assert!(cases.len() >= 25);
        for c in &cases {
            // wie das Fenster: die Konturen in mm aus loops(), die Werte aus Opts
            let loops: Vec<Vec<DPt>> = serde_json::from_value(c["loops"].clone()).unwrap();
            let o: TextureOpts = serde_json::from_value(c["o"].clone()).unwrap();
            let got = deco::make_texture(&loops, &o).map(|t| json!(t)).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(crate::ornament::exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        // eingefügte Formen: Gruppe, Tiefe, Werkzeug, weiches Eintauchen
        let sq = vec![vec![DPt { x: 0.0, y: 0.0 }, DPt { x: 40.0, y: 0.0 }, DPt { x: 40.0, y: 30.0 }, DPt { x: 0.0, y: 30.0 }]];
        let o = Opts { soft: true, ..load(None, "v") };
        let t = deco::make_texture(&sq, &o.tex_in()).unwrap();
        let tool = json!({ "id": "v", "type": "vbit", "diameter": 6, "angle": 90 });
        let mut seed = 1;
        let out = make_shapes(&t, &o, Some(&tool), true, &mut seed);
        assert_eq!(out.len(), t.lines.len());
        let g = out[0]["groupId"].clone();
        assert!(g.as_str().unwrap().starts_with("tex-"));
        assert!(out.iter().all(|s| s["groupId"] == g && s["millingDepth"] == -1.0 && s["toolId"] == "v" && s["millingMode"] == "on-line"));
        assert!(out.iter().any(|s| s["flute"] == true));
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let tx = Texts::new(l);
            for k in ["deco.texture", "deco.pattern", "deco.spacing", "deco.angle", "deco.inset", "deco.insetTip", "deco.depth", "deco.soft", "deco.softTip", "deco.seed", "deco.insert", "deco.tooMany", "deco.warnInset", "deco.warnOverlap", "deco.txInfo", "deco.txDone", "deco.needClosed", "deco.notPlasma", "face.noTool", "pcb.tool"] {
                assert!(tx.has(k), "{l}: {k}");
            }
            for k in KINDS {
                assert!(tx.has(&format!("deco.tx.{k}")), "{l}: {k}");
            }
        }
    }
}
