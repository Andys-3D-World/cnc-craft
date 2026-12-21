//! FENSTER „3D-OBERFLÄCHENMUSTER“ (Extras → Zier-Fräsen): Muster wählen (Bildkarten), Abstand, Drehung,
//! Unregelmäßigkeit, Zufallszahl, Größe und Tiefe einstellen; die Vorschau ist schattiert wie von schräg oben beleuchtet.
//! „Weiter“ gibt das Höhenbild (surfpat.rs) an das Relief-Fenster: dort 3D-Vorschau und weiter zum 3D-Fräsen.
use crate::surfpat::{self, Opts, KINDS};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BORDER, MUTED, TEXT, W};
use crate::App;
use eframe::egui::{self, vec2, Color32, ColorImage, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_surfpat";

pub enum Act {
    None,
    Close,
    Next,
}

pub struct SurfWin {
    pub o: Opts,
    pub depth: f64,
    pub saved: String,
    prev: Option<(Opts, TextureHandle)>,
    thumbs: Option<(f64, u32, Vec<TextureHandle>)>,
}

/// gespeicherte Werte lesen (fehlt etwas: Standard)
pub fn load(stored: Option<&str>) -> (Opts, f64) {
    let d = Opts::default();
    let v: Value = stored.and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    let n = |k: &str, def: f64, lo: f64, hi: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(def).clamp(lo, hi);
    let kind = v["kind"].as_str().filter(|k| KINDS.contains(k)).unwrap_or("waves").to_string();
    let o = Opts {
        kind,
        period: n("period", d.period, 2.0, 200.0),
        angle: n("angle", d.angle, 0.0, 180.0),
        vary: n("vary", d.vary, 0.0, 1.0),
        seed: n("seed", 1.0, 1.0, 9999.0) as u32,
        w: n("w", d.w, 10.0, 3000.0),
        h: n("h", d.h, 10.0, 3000.0),
    };
    (o, n("depth", 3.0, 0.2, 50.0))
}

/// schattiertes Bild: Holzfarbe, Licht von links oben – so sieht man die Wölbung
fn shaded(o: &Opts, depth: f64, pw: usize, ph: usize) -> ColorImage {
    let z = surfpat::render(o, pw, ph);
    let (sx, sy) = (o.w / (pw - 1) as f64, o.h / (ph - 1) as f64);
    let mut px = Vec::with_capacity(pw * ph);
    for j in 0..ph {
        for i in 0..pw {
            let at = |a: usize, b: usize| z[b.min(ph - 1) * pw + a.min(pw - 1)] as f64 * depth;
            let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (2.0 * sx);
            let dy = (at(i, j.saturating_sub(1)) - at(i, j + 1)) / (2.0 * sy);
            // Normale (−dx, −dy, 1), Licht aus (−1, 1, 1.4)
            let len = (dx * dx + dy * dy + 1.0).sqrt();
            let light = ((dx - dy + 1.4) / (len * 1.99)).clamp(0.0, 1.0);
            let k = 0.35 + 0.65 * light * (0.75 + 0.25 * z[j * pw + i] as f64);
            px.push(Color32::from_rgb((222.0 * k) as u8, (178.0 * k) as u8, (124.0 * k) as u8));
        }
    }
    ColorImage::new([pw, ph], px)
}

impl SurfWin {
    pub fn new(stored: Option<&str>) -> Self {
        let (o, depth) = load(stored);
        SurfWin { o, depth, saved: String::new(), prev: None, thumbs: None }
    }

    pub fn stored(&self) -> String {
        json!({ "kind": self.o.kind, "period": self.o.period, "angle": self.o.angle, "vary": self.o.vary, "seed": self.o.seed,
                "w": self.o.w, "h": self.o.h, "depth": self.depth })
        .to_string()
    }

    fn preview(&mut self, ctx: &egui::Context) -> TextureHandle {
        if let Some((o, t)) = &self.prev {
            if *o == self.o {
                return t.clone();
            }
        }
        let k = 420.0 / self.o.w.max(self.o.h);
        let (pw, ph) = (((self.o.w * k) as usize).max(2), ((self.o.h * k) as usize).max(2));
        let t = ctx.load_texture("surfpat-prev", shaded(&self.o, self.depth.max(1.5), pw, ph), TextureOptions::LINEAR);
        self.prev = Some((self.o.clone(), t.clone()));
        t
    }

    fn thumbs(&mut self, ctx: &egui::Context) -> Vec<TextureHandle> {
        if let Some((v, s, t)) = &self.thumbs {
            if *v == self.o.vary && *s == self.o.seed {
                return t.clone();
            }
        }
        let t: Vec<TextureHandle> = KINDS
            .iter()
            .map(|k| {
                let o = Opts { kind: k.to_string(), period: 22.0, angle: 0.0, w: 60.0, h: 60.0, ..self.o.clone() };
                ctx.load_texture(format!("surfpat-{k}"), shaded(&o, 2.5, 72, 72), TextureOptions::LINEAR)
            })
            .collect();
        self.thumbs = Some((self.o.vary, self.o.seed, t.clone()));
        t
    }

    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts) -> Act {
        let mut act = Act::None;
        let mut open = true;
        let thumbs = self.thumbs(ctx);
        let prev = self.preview(ctx);
        crate::theme::window(tx.t("surf.title")).id(egui::Id::unique("surfpat")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    // Bildkarten der Muster
                    ui.label(RichText::new(tx.t("sp.kind")).font(theme::font(10.4, W::Bold)).color(MUTED));
                    egui::Grid::new("sp-kinds").spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                        for (n, k) in KINDS.iter().enumerate() {
                            let on = self.o.kind == *k;
                            let (r, resp) = ui.allocate_exact_size(vec2(92.0, 104.0), Sense::click());
                            let p = ui.painter();
                            let img = egui::Rect::from_min_size(r.min + vec2(10.0, 6.0), vec2(72.0, 72.0));
                            p.image(thumbs[n].id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            let col = if on { ACCENT } else if resp.hovered() { MUTED } else { BORDER };
                            p.rect_stroke(r, 6, Stroke::new(if on { 2.0 } else { 1.0 }, col), StrokeKind::Inside);
                            p.text(egui::pos2(r.center().x, r.max.y - 13.0), egui::Align2::CENTER_CENTER, tx.t(&format!("sp.k.{k}")), theme::font(9.8, if on { W::Bold } else { W::Regular }), if on { TEXT } else { MUTED });
                            if resp.on_hover_text(tx.t(&format!("sp.k.{k}Tip"))).clicked() {
                                self.o.kind = k.to_string();
                            }
                            if n % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                    ui.add_space(8.0);
                    let row = |ui: &mut egui::Ui, key: &str, w: &mut f64, range: std::ops::RangeInclusive<f64>, unit: &str, step: f64| {
                        ui.label(RichText::new(tx.t(key)).font(theme::font(10.4, W::Regular)));
                        ui.scope(|ui| {
                            crate::rpsect::slider_look(ui, 200.0);
                            ui.add(egui::Slider::new(w, range).suffix(unit).step_by(step).clamping(egui::SliderClamping::Always).trailing_fill(true)).on_hover_text(tx.t(&format!("{key}Tip")));
                        });
                    };
                    row(ui, "sp.period", &mut self.o.period, 2.0..=200.0, " mm", 0.5);
                    row(ui, "sp.angle", &mut self.o.angle, 0.0..=180.0, "°", 1.0);
                    let mut pct = self.o.vary * 100.0;
                    row(ui, "sp.vary", &mut pct, 0.0..=100.0, " %", 1.0);
                    self.o.vary = pct / 100.0;
                    ui.label(RichText::new(tx.t("sp.seed")).font(theme::font(10.4, W::Regular)));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.o.seed).range(1..=9999));
                        if ui.button(tx.t("deco.seed")).clicked() {
                            self.o.seed = self.o.seed % 9999 + 1 + (ui.input(|i| i.time * 1000.0) as u32 % 97);
                            self.o.seed = self.o.seed.clamp(1, 9999);
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new(tx.t("sp.size")).font(theme::font(10.4, W::Bold)).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.o.w).range(10.0..=3000.0).suffix(" mm").speed(1.0));
                        ui.label("×");
                        ui.add(egui::DragValue::new(&mut self.o.h).range(10.0..=3000.0).suffix(" mm").speed(1.0));
                    });
                    row(ui, "sp.depth", &mut self.depth, 0.2..=50.0, " mm", 0.1);
                });
                ui.add_space(14.0);
                // Vorschau, schattiert
                ui.vertical(|ui| {
                    ui.set_width(420.0);
                    let s = prev.resolution_vec2();
                    let k = (420.0 / s.x.max(s.y)).min(1.0);
                    ui.add(egui::Image::new(&prev).fit_to_exact_size(s * k).corner_radius(4));
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(tx.t("sp.hint")).font(theme::font(9.6, W::Regular)).color(MUTED)).wrap());
                });
            });
            // Hauptknopf mit eigenem Hinweistext: bleibt als „extra“, damit der Hinweis erhalten bleibt
            let mut next = false;
            let (c, _) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), "", false, |ui| {
                next = crate::pagelook::button(ui, &tx.t("sp.next"), true, false, true).on_hover_text(tx.t("sp.nextTip")).clicked();
            });
            if c {
                act = Act::Close;
            }
            if next {
                act = Act::Next;
            }
        });
        if !open {
            act = Act::Close;
        }
        act
    }
}

impl App {
    /// Befehl „3D-Oberflächenmuster“ (nur Fräse: gefräst wird wie ein Relief)
    pub(crate) fn surf_open(&mut self) {
        if self.project.bed_mode(self.project.active) != "mill" {
            return self.log(self.tx.t("rlf.onlyMill"));
        }
        let st = crate::settings::Settings::load();
        let mut w = SurfWin::new(st.get(KEY).as_deref());
        w.saved = w.stored();
        self.ex.surf = Some(w);
    }

    pub(crate) fn surf_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.surf.take() else { return };
        let act = w.ui(ctx, &self.tx);
        let txt = w.stored();
        if w.saved != txt {
            let mut own = crate::natstore::Store::load();
            own.set(KEY, txt.clone());
            let _ = own.save();
            w.saved = txt;
        }
        match act {
            Act::None => self.ex.surf = Some(w),
            Act::Close => {}
            Act::Next => {
                let (pw, ph) = surfpat::pixels(&w.o, 1200);
                let gray = surfpat::render(&w.o, pw, ph);
                let name = self.tx.t(&format!("sp.k.{}", w.o.kind));
                self.iw.relief = Some(crate::reliefwin::ReliefWin::from_heights(name, gray, (pw, ph), [w.o.w, w.o.h, w.depth], ("surf.title", "sp.reliefHint")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// stored values come back; broken or missing ones fall back to safe values
    #[test]
    fn values_are_kept_and_checked() {
        let mut w = SurfWin::new(None);
        w.o.kind = "lakes".into();
        w.o.seed = 42;
        w.depth = 4.5;
        let (o, d) = load(Some(&w.stored()));
        assert_eq!((o.kind.as_str(), o.seed, d), ("lakes", 42, 4.5));
        let (o, d) = load(Some(r#"{"kind":"evil","period":-5,"depth":999,"w":"x"}"#));
        assert_eq!((o.kind.as_str(), o.period, d, o.w), ("waves", 2.0, 50.0, 200.0));
    }

    /// the shaded preview has the asked size
    #[test]
    fn preview_picture() {
        let img = shaded(&Opts::default(), 3.0, 40, 30);
        assert_eq!(img.width() * img.height(), 40 * 30);
    }
}
